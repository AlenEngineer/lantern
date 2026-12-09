//! How long each video and sound file in the library plays, measured once
//! and kept.
//!
//! A file's length is only known once something opens it, and filling a
//! section to its time needs the length of every file it could pick. So
//! each is opened once, off to the side and silently, and what it says is
//! kept in `lengths` in the data folder, by path and by when the file was
//! last changed. One is measured at a time: this must never get in the
//! way of what is on the projector. What a view asks for is measured
//! first; the rest of the library is warmed behind it once it is indexed
//! ([`Lengths::warm`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use gstreamer as gst;
use gstreamer::prelude::*;
use lantern_engine::Resource;

use super::queue::{self, Lane, Queue};
use crate::stage;

/// How long a file may take to say its length before it is given up on.
const PATIENCE: gst::ClockTime = gst::ClockTime::from_seconds(10);

/// A file's length, good for as long as the file isn't changed: seconds
/// since the epoch of its last change, and its length. A file that can't
/// say is kept too, as `None`, so it isn't asked again.
type Known = HashMap<PathBuf, (u64, Option<Duration>)>;

/// The lengths known so far, and the thread that measures the rest. A
/// clone is the same lengths.
#[derive(Clone)]
pub struct Lengths {
    known: Arc<Mutex<Known>>,
    /// Files waiting to be measured, or being measured.
    asked: Arc<Queue<PathBuf>>,
}

/// When `path` was last changed, in seconds since the epoch.
pub(crate) fn changed(path: &Path) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(
        modified
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()?
            .as_secs(),
    )
}

/// The file `resource` plays sound from, when it is one: a video or a
/// sound file on disk.
pub(crate) fn measured_file(resource: &Resource) -> Option<PathBuf> {
    if !stage::has_sound(resource) {
        return None;
    }
    match stage::needs(resource) {
        Ok(stage::Needs::File(path)) => Some(path),
        _ => None,
    }
}

/// One kept length as a line: path, when changed, milliseconds or `-`.
fn line(path: &Path, changed: u64, length: Option<Duration>) -> String {
    let length = length.map_or("-".to_string(), |length| length.as_millis().to_string());
    format!("{}\t{changed}\t{length}\n", path.display())
}

/// Reads the kept lengths. A line that doesn't read is passed over.
fn read(text: &str) -> Known {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.rsplitn(3, '\t');
            let length = parts.next()?;
            let changed = parts.next()?.parse().ok()?;
            let path = PathBuf::from(parts.next()?);
            let length = match length {
                "-" => None,
                millis => Some(Duration::from_millis(millis.parse().ok()?)),
            };
            Some((path, (changed, length)))
        })
        .collect()
}

impl Lengths {
    /// Reads what is kept in `data` and starts the thread that measures.
    pub fn start(data: &Path) -> Lengths {
        Lengths::start_with(data, measure)
    }

    /// [`start`](Self::start), measuring with `measure`.
    fn start_with(
        data: &Path,
        measure: impl Fn(&Path) -> Option<Duration> + Send + 'static,
    ) -> Lengths {
        let file = data.join("lengths");
        let known = Arc::new(Mutex::new(read(
            &std::fs::read_to_string(&file).unwrap_or_default(),
        )));
        let asked = Queue::new(1);
        let keep = known.clone();
        queue::spawn(&asked, move |path: &PathBuf, _| {
            let Some(changed) = changed(path) else {
                return;
            };
            // Warmed while a view had it measured already.
            let fresh = keep
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(path)
                .is_some_and(|(then, _)| *then == changed);
            if fresh {
                return;
            }
            let length = measure(path);
            keep.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(path.clone(), (changed, length));
            // Added to the end: the last line for a path is the one.
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let kept = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&file)
                .and_then(|mut file| {
                    std::io::Write::write_all(&mut file, line(path, changed, length).as_bytes())
                });
            if let Err(error) = kept {
                crate::log(format!("lengths: not kept: {error}"));
            }
        });
        Lengths { known, asked }
    }

    /// What is known of `path` as it was last `changed`: `Some` with its
    /// length, or with `None` for a file that couldn't say; `None` when it
    /// has not been measured since.
    fn kept(&self, path: &Path, changed: u64) -> Option<Option<Duration>> {
        let known = self
            .known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(path)
            .copied();
        match known {
            Some((then, length)) if then == changed => Some(length),
            _ => None,
        }
    }

    /// How long `path` plays, if that is known for the file as it is now.
    /// Unknown, it is asked for ahead of what is being warmed: a later
    /// call may have it.
    pub fn of(&self, path: &Path) -> Option<Duration> {
        match self.kept(path, changed(path)?) {
            Some(length) => length,
            None => {
                self.asked.ask(path.to_path_buf(), Lane::Now);
                None
            }
        }
    }

    /// Holds warming while something may be on the projector, or lets
    /// it go on: what a view waits on is still done.
    pub fn hold_warming(&self, hold: bool) {
        self.asked.hold_ahead(hold);
    }

    /// Asks for every one of `resources` that plays sound from a file and
    /// isn't measured as it is now, behind whatever a view is waiting on.
    /// Returns how many were asked for.
    pub fn warm<'a>(&self, resources: impl IntoIterator<Item = &'a Resource>) -> usize {
        resources
            .into_iter()
            .filter_map(measured_file)
            .filter(|path| changed(path).is_some_and(|now| self.kept(path, now).is_none()))
            .filter(|path| self.asked.ask(path.clone(), Lane::Ahead))
            .count()
    }
}

/// Opens `path` far enough to say how long it plays, with its picture
/// and its sound going nowhere.
fn measure(path: &Path) -> Option<Duration> {
    gst::init().ok()?;
    let uri = url::Url::from_file_path(path).ok()?;
    let nowhere = || gst::ElementFactory::make("fakesink").build().ok();
    let player = gst::ElementFactory::make("playbin")
        .property("uri", uri.as_str())
        .property("mute", true)
        .property("video-sink", nowhere()?)
        .property("audio-sink", nowhere()?)
        .build()
        .ok()?;
    let length = player
        .set_state(gst::State::Paused)
        .ok()
        .filter(|_| player.state(PATIENCE).0.is_ok())
        .and_then(|_| player.query_duration::<gst::ClockTime>())
        .map(|length| Duration::from_nanos(length.nseconds()))
        .filter(|length| !length.is_zero());
    let _ = player.set_state(gst::State::Null);
    length
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_lengths_read_back_and_the_last_line_for_a_file_is_the_one() {
        let hymn = Path::new("/music/Himno 99\t(tab).mp4");
        let text = [
            line(hymn, 100, Some(Duration::from_millis(187_250))),
            line(Path::new("/music/broken.mp4"), 7, None),
            "not a line\n".to_string(),
            line(hymn, 200, Some(Duration::from_secs(190))),
        ]
        .concat();
        let known = read(&text);
        assert_eq!(known.len(), 2);
        assert_eq!(known[hymn], (200, Some(Duration::from_secs(190))));
        assert_eq!(known[Path::new("/music/broken.mp4")], (7, None));
    }

    fn sound(path: &Path) -> Resource {
        let source = lantern_engine::SourceId::new("test").unwrap();
        Resource::new(
            lantern_engine::ResourceId::new(&source, &path.display().to_string()),
            "Sound",
            lantern_engine::Kind::Audio,
            lantern_engine::Location::File(path.to_path_buf()),
        )
    }

    fn eventually(found: impl Fn() -> bool) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            if found() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        found()
    }

    #[test]
    fn the_library_is_warmed_once_and_a_changed_file_is_measured_again() {
        let dir = tempfile::tempdir().unwrap();
        let hymn = dir.path().join("hymn.mp3");
        std::fs::write(&hymn, b"not really sound").unwrap();
        let picture = dir.path().join("picture.png");
        std::fs::write(&picture, b"no sound at all").unwrap();
        let measured = Arc::new(Mutex::new(Vec::new()));
        let log = measured.clone();
        let lengths = Lengths::start_with(dir.path(), move |path| {
            log.lock().unwrap().push(path.to_path_buf());
            Some(Duration::from_secs(187))
        });
        let library = [sound(&hymn), sound(&hymn), {
            let mut picture = sound(&picture);
            picture.kind = lantern_engine::Kind::Image;
            picture
        }];
        assert_eq!(lengths.warm(&library), 1, "one sound file, asked once");
        assert!(eventually(|| lengths.of(&hymn).is_some()));
        assert_eq!(lengths.of(&hymn), Some(Duration::from_secs(187)));
        assert!(eventually(|| !lengths.asked.holds(&hymn)), "done with");
        assert_eq!(lengths.warm(&library), 0, "measured: not asked again");
        assert_eq!(measured.lock().unwrap().len(), 1);

        // Changed since: measured again, by a view or by warming.
        let later = SystemTime::now() + Duration::from_secs(120);
        std::fs::File::options()
            .write(true)
            .open(&hymn)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_eq!(lengths.of(&hymn), None, "a guess while it is measured");
        assert!(eventually(|| lengths.of(&hymn).is_some()));
        assert!(
            eventually(|| !lengths.asked.holds(&hymn)),
            "written to disk"
        );
        assert_eq!(measured.lock().unwrap().len(), 2);
        // Kept for the next start.
        let again = Lengths::start_with(dir.path(), |_| panic!("kept, not measured"));
        assert_eq!(again.of(&hymn), Some(Duration::from_secs(187)));
    }

    /// Run by hand against a real file:
    /// `LANTERN_TEST_MEDIA=/path/to/file cargo test -p lantern-app measures -- --ignored`
    #[test]
    #[ignore = "needs a media file named by LANTERN_TEST_MEDIA"]
    fn measures_a_real_file_and_keeps_it() {
        let media = PathBuf::from(std::env::var("LANTERN_TEST_MEDIA").unwrap());
        let length = measure(&media).expect("it says how long it plays");
        assert!(length > Duration::from_secs(1), "{length:?}");
        // Asked through the cache: unknown at first, then kept.
        let dir = tempfile::tempdir().unwrap();
        let lengths = Lengths::start(dir.path());
        assert_eq!(lengths.of(&media), None);
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while lengths.of(&media).is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(lengths.of(&media), Some(length));
        let kept = std::fs::read_to_string(dir.path().join("lengths")).unwrap();
        assert_eq!(read(&kept)[&media].1, Some(length));
        println!("{} plays {length:?}", media.display());
    }
}
