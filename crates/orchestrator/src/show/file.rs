//! A show kept as a file: one JSON Lines file per show, the header first,
//! then one line per event.

use std::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use crate::plan::newer_schema;
use crate::{Plan, PlanCommand};

use super::{
    Answer, EventKind, Opening, PlanRef, Prepared, Refused, SHOW_FORMAT_VERSION, Show, ShowEvent,
    ShowId,
};

/// The extension of a show's file.
const EXTENSION: &str = "jsonl";

/// Why a show can't be read, written or recorded.
#[derive(Debug, thiserror::Error)]
pub enum ShowError {
    /// The file or its folder couldn't be read or written.
    #[error("could not read or write the show: {0}")]
    Io(#[from] io::Error),
    /// The file is not a show's log: its first line is missing, cut off,
    /// or not a show's header.
    #[error("not a show log: {0}")]
    NotAShow(String),
    /// The file was written by a newer version: the log, or a plan in it
    /// (the header's or an edit's), is in a format this one doesn't know.
    #[error("{found}, newer than this version reads; open it with a newer version")]
    Newer {
        /// The format it says it is in.
        found: Format,
    },
    /// A show with this id already has a file.
    #[error("show {0} already exists")]
    Exists(ShowId),
    /// Another [`Recording`], in this program or another, is writing the
    /// show.
    #[error("show {0} is being recorded elsewhere")]
    Busy(ShowId),
    /// The show can't take the event, or can't be written.
    #[error(transparent)]
    Refused(#[from] Refused),
}

/// A format a show's file is in, as [`ShowError::Newer`] names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// The log's own (`lantern_show`; [`SHOW_FORMAT_VERSION`] here).
    /// Nothing more of a log in a newer one is read, not even whether it
    /// ended.
    Log(u64),
    /// A plan's in the log, the header's or an edit's (`schema_version`;
    /// [`CURRENT_SCHEMA_VERSION`](crate::CURRENT_SCHEMA_VERSION) here).
    /// The log is in a format this version reads, so whether the show
    /// ended can be read.
    Plan(u64),
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Format::Log(found) => write!(f, "the show log is in format {found}"),
            Format::Plan(found) => write!(f, "a plan in the show log is in format {found}"),
        }
    }
}

/// A line of a show's file that was passed over when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadLine {
    /// Its number, from 1 for the header.
    pub line: usize,
    /// Why it was passed over.
    pub why: String,
}

/// What reading a show's file passed over. Empty for a file written whole.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadReport {
    /// Lines that are not an event this show can take: garbled (an edit
    /// whose plan is damaged included), or refused (an event after the
    /// end other than an answer, an edit in a show that runs no plan).
    pub bad: Vec<BadLine>,
    /// Whether the file ended partway through a line, as a crash while
    /// writing leaves it. That part is passed over. A last line that lost
    /// only its newline is whole, and read as the others are.
    pub torn: bool,
}

impl ReadReport {
    /// Whether nothing was passed over.
    pub fn is_clean(&self) -> bool {
        self.bad.is_empty() && !self.torn
    }
}

/// The first line of a show's file, as read.
#[derive(Deserialize)]
struct Header {
    id: ShowId,
    started: SystemTime,
    #[serde(default)]
    plan: Option<PlanRef>,
    /// Not in a log from before it was written: read as an empty stage.
    #[serde(default)]
    stage: Opening,
}

/// The first line of a show's file, as written.
#[derive(Serialize)]
struct HeaderOut<'a> {
    lantern_show: u32,
    id: &'a ShowId,
    started: SystemTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<&'a PlanRef>,
    stage: &'a Opening,
}

impl Show {
    /// Reads a show from the bytes of its file. Lines that are not events
    /// it can take, and a last line cut off partway, are passed over and
    /// reported; only a missing or unreadable header, or a log or a plan
    /// in it a newer version wrote ([`ShowError::Newer`]), fails it.
    pub fn from_jsonl(bytes: &[u8]) -> Result<(Show, ReadReport), ShowError> {
        read(bytes).map(|(show, report, _)| (show, report))
    }

    /// The show as its file holds it: the header, then a line per event.
    pub fn to_jsonl(&self) -> Result<Vec<u8>, ShowError> {
        let mut out = line(&HeaderOut {
            lantern_show: SHOW_FORMAT_VERSION,
            id: self.id(),
            started: self.started(),
            plan: self.plan_ref(),
            stage: &self.opening,
        })
        .map_err(Refused::unwritable)?;
        for event in self.events() {
            out.extend(line(event).map_err(Refused::unwritable)?);
        }
        Ok(out)
    }
}

/// The show in `bytes`, what was passed over, and how many bytes of whole
/// lines there are: the rest is a line cut off partway. A last line that
/// is all there but its newline is whole. Refused where a newer version
/// wrote the log, or a plan in it.
fn read(bytes: &[u8]) -> Result<(Show, ReadReport, usize), ShowError> {
    let ended = bytes
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |at| at + 1);
    let whole = match serde_json::from_slice::<IgnoredAny>(&bytes[ended..]) {
        Ok(_) => bytes.len(),
        Err(_) => ended,
    };
    let mut report = ReadReport {
        torn: whole < bytes.len(),
        ..ReadReport::default()
    };
    let mut lines = bytes[..whole].split(|b| *b == b'\n').enumerate();
    let Some((_, first)) = lines.next().filter(|_| whole > 0) else {
        return Err(ShowError::NotAShow("it has no whole first line".to_owned()));
    };
    let header = parse_header(first)?;
    let mut show = Show::with_id(header.id, header.started, header.plan, header.stage);
    for (index, line) in lines {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let event = serde_json::from_slice::<ShowEvent>(line).map_err(|e| e.to_string());
        if event.is_err()
            && let Some(found) = newer_plan(line)
        {
            return Err(ShowError::Newer {
                found: Format::Plan(found),
            });
        }
        if let Err(why) = event.and_then(|event| show.apply(event).map_err(|e| e.to_string())) {
            report.bad.push(BadLine {
                line: index + 1,
                why,
            });
        }
    }
    Ok((show, report, whole))
}

fn parse_header(line: &[u8]) -> Result<Header, ShowError> {
    let not = |why: String| ShowError::NotAShow(why);
    let value: serde_json::Value = serde_json::from_slice(line).map_err(|e| not(e.to_string()))?;
    let Some(format) = value.get("lantern_show") else {
        return Err(not("its first line is not a show's header".to_owned()));
    };
    let format = format
        .as_u64()
        .ok_or_else(|| not("its format is not a number".to_owned()))?;
    if format == 0 {
        return Err(not("its format is 0, which no show has".to_owned()));
    }
    if format > u64::from(SHOW_FORMAT_VERSION) {
        return Err(ShowError::Newer {
            found: Format::Log(format),
        });
    }
    // A plan a newer version saved, here or in an edit, makes the show a
    // newer version's whatever the log's own format (ADR 11).
    if let Some(found) = value.pointer("/plan/plan").and_then(newer_schema) {
        return Err(ShowError::Newer {
            found: Format::Plan(found),
        });
    }
    serde_json::from_value(value).map_err(|e| not(e.to_string()))
}

/// The version the plan on an event's `line`, an edit's, says it is in,
/// where a newer version saved it: such a line is no garbled one.
fn newer_plan(line: &[u8]) -> Option<u64> {
    let event: serde_json::Value = serde_json::from_slice(line).ok()?;
    newer_schema(event.get("plan")?)
}

/// `value` as one line of JSON, with its newline.
pub(super) fn line(value: &impl Serialize) -> Result<Vec<u8>, serde_json::Error> {
    let mut out = serde_json::to_vec(value)?;
    out.push(b'\n');
    Ok(out)
}

/// A show being recorded to its file: the only way events reach the file.
/// Each event is written as a whole line and flushed to the disk before the
/// show takes it, so the show and its file never disagree. It holds a lock
/// on the show while it lives, so no other recording writes the same show.
///
/// A recording can also be kept in memory only ([`unkept`](Self::unkept)):
/// a run nobody needs to pick up again, such as one before a service
/// starts, or one whose file could no longer be written.
#[derive(Debug)]
pub struct Recording {
    show: Show,
    /// The file, while the show is kept in one.
    kept: Option<Kept>,
}

/// The file a recording writes, and its lock.
#[derive(Debug)]
struct Kept {
    file: File,
    /// The show's lock file, locked while the recording lives.
    _lock: File,
    path: PathBuf,
    /// How long the file is: where the next line goes.
    len: u64,
}

impl Recording {
    /// Records `show` in memory only, with no file: each event is checked
    /// and kept as its line would read back, as one kept in a file is.
    pub fn unkept(show: Show) -> Recording {
        Recording { show, kept: None }
    }

    /// The show, as recorded so far.
    pub fn show(&self) -> &Show {
        &self.show
    }

    /// The file it writes; `None` for one kept in memory only.
    pub fn path(&self) -> Option<&Path> {
        self.kept.as_ref().map(|kept| kept.path.as_path())
    }

    /// Whether it writes a file.
    pub fn is_kept(&self) -> bool {
        self.kept.is_some()
    }

    /// Stops writing the file, and lets go of its lock: what is recorded
    /// from here on is kept in memory only. The file keeps what was
    /// written, as a crash would leave it.
    pub fn into_unkept(self) -> Recording {
        Recording::unkept(self.show)
    }

    /// Records that `kind` happened at `at`: writes it to the end of the
    /// file, flushes it to the disk, and then folds it into the show, as
    /// its line reads back. Refused, with [`ShowError::Refused`], once the
    /// show has ended (but for an answer), for an edit (recorded with [`edit`](Self::edit)
    /// instead), and for what can't be written (a time before 1970). Where
    /// the write fails, the file is cut back to how it was and the show is
    /// unchanged.
    ///
    /// Events are kept in the order recorded, whatever their times say.
    pub fn record(&mut self, at: SystemTime, kind: EventKind) -> Result<&ShowEvent, ShowError> {
        let prepared = self.show.prepare(ShowEvent { at, kind })?;
        self.keep(prepared)
    }

    /// Records that `command` changed the service's copy of the plan at
    /// `at`: an [`EventKind::Edited`] holding the command and the copy it
    /// makes, kept as [`record`](Self::record) keeps an event. Refused
    /// once the show has ended, where it runs no plan, where the copy
    /// refuses the command, and for what can't be written.
    pub fn edit(&mut self, at: SystemTime, command: PlanCommand) -> Result<&ShowEvent, ShowError> {
        let prepared = self.show.prepare_edit(at, command)?;
        self.keep(prepared)
    }

    /// Records that the service's copy of the plan was put back to `plan`
    /// at `at`, by an undo or a redo: an [`EventKind::Edited`] with no
    /// command, kept as [`record`](Self::record) keeps an event. Refused
    /// once the show has ended, where it runs no plan, and for what can't
    /// be written.
    pub fn restore(&mut self, at: SystemTime, plan: Plan) -> Result<&ShowEvent, ShowError> {
        let prepared = self.show.prepare_change(at, None, plan)?;
        self.keep(prepared)
    }

    /// Writes `prepared`'s line to the end of the file, if one is kept,
    /// flushes it to the disk, then folds its event into the show. Where
    /// the write fails, the file is cut back to how it was and the show is
    /// unchanged.
    fn keep(&mut self, Prepared { line, event }: Prepared) -> Result<&ShowEvent, ShowError> {
        if let Some(kept) = &mut self.kept {
            let written = kept
                .file
                .write_all(&line)
                .and_then(|()| kept.file.sync_data());
            if let Err(error) = written {
                let _ = kept.file.set_len(kept.len);
                let _ = kept.file.seek(SeekFrom::Start(kept.len));
                return Err(error.into());
            }
            kept.len += line.len() as u64;
        }
        Ok(self.show.commit(event))
    }
}

/// Locks the show `id` in `dir` for one recording, or says it is busy.
///
/// The lock is on a file of its own beside the show's, `<id>.lock`, never
/// on the show's file: where locks are enforced (Windows), a locked file
/// can't be read, and a show being recorded can still be listed and read.
/// The lock file stays when the recording ends; only its lock goes. It is
/// opened only to read, so one that can't be written still locks.
///
/// A lock just let go can still be held for a moment by a program another
/// thread is starting, until that program starts, so a held lock is tried
/// a few more times before the show is said to be busy.
fn lock(dir: &Path, id: &ShowId) -> Result<File, ShowError> {
    let path = dir.join(format!("{id}.lock"));
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            drop(OpenOptions::new().append(true).create(true).open(&path)?);
            File::open(&path)?
        }
        Err(error) => return Err(error.into()),
    };
    for _ in 0..LOCK_TRIES {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) => std::thread::sleep(LOCK_WAIT),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
    }
    Err(ShowError::Busy(id.clone()))
}

/// How many times a held lock is tried.
const LOCK_TRIES: u32 = 10;
/// How long apart.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

/// A show's file, as [`ShowStore::list`] finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowEntry {
    /// The show.
    pub id: ShowId,
    /// Its file.
    pub path: PathBuf,
    /// What this version reads of it.
    pub read: Listed,
}

/// What [`ShowStore::list`] reads of a show's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listed {
    /// A show this version reads.
    Show {
        /// When it started.
        started: SystemTime,
        /// The title of the plan it ran, if it ran one.
        title: Option<String>,
        /// When it ended; `None` for one still running, or cut off by a
        /// crash.
        ended: Option<SystemTime>,
    },
    /// A show a newer version wrote ([`ShowError::Newer`]): it is there,
    /// but this version can't open it.
    Newer,
}

/// The folder shows are kept in, one file each, named by id:
/// `<folder>/<id>.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowStore {
    dir: PathBuf,
}

impl ShowStore {
    /// Shows kept in `dir`. The folder is made when the first show is.
    pub fn new(dir: impl Into<PathBuf>) -> ShowStore {
        ShowStore { dir: dir.into() }
    }

    /// The folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The file of the show `id`.
    pub fn path_of(&self, id: &ShowId) -> PathBuf {
        self.dir.join(format!("{id}.{EXTENSION}"))
    }

    /// Makes the file of `show`, with its header and any events it has,
    /// and starts recording it. Refused where the show has a file already.
    pub fn create(&self, show: Show) -> Result<Recording, ShowError> {
        let bytes = show.to_jsonl()?;
        std::fs::create_dir_all(&self.dir)?;
        let lock = lock(&self.dir, show.id())?;
        let path = self.path_of(show.id());
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(ShowError::Exists(show.id().clone()));
            }
            Err(error) => return Err(error.into()),
        };
        let written = file
            .write_all(&bytes)
            .and_then(|()| file.sync_all())
            .and_then(|()| sync_dir(&self.dir));
        if let Err(error) = written {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(error.into());
        }
        Ok(Recording {
            show,
            kept: Some(Kept {
                file,
                _lock: lock,
                path,
                len: bytes.len() as u64,
            }),
        })
    }

    /// Reads the show `id`, with what reading it passed over.
    pub fn open(&self, id: &ShowId) -> Result<(Show, ReadReport), ShowError> {
        let (show, report, _) = self.check(id, read(&std::fs::read(self.path_of(id))?)?)?;
        Ok((show, report))
    }

    /// Reads the show `id` to go on recording it, as after a crash. A line
    /// cut off partway at the end of its file is cut away, and the next
    /// event goes after the last whole line, on a line of its own: a last
    /// line that lost only its newline gets it back first. Refused while
    /// another recording has it.
    pub fn resume(&self, id: &ShowId) -> Result<(Recording, ReadReport), ShowError> {
        let path = self.path_of(id);
        let mut file = OpenOptions::new().read(true).write(true).open(&path)?;
        let lock = lock(&self.dir, id)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let (show, report, whole) = self.check(id, read(&bytes)?)?;
        if whole < bytes.len() {
            file.set_len(whole as u64)?;
            file.sync_data()?;
        }
        file.seek(SeekFrom::Start(whole as u64))?;
        let mut len = whole as u64;
        if !bytes[..whole].ends_with(b"\n") {
            file.write_all(b"\n")?;
            file.sync_data()?;
            len += 1;
        }
        let recording = Recording {
            show,
            kept: Some(Kept {
                file,
                _lock: lock,
                path,
                len,
            }),
        };
        Ok((recording, report))
    }

    /// `read`, refused where the file's header names another show.
    fn check<T>(
        &self,
        id: &ShowId,
        read: (Show, ReadReport, T),
    ) -> Result<(Show, ReadReport, T), ShowError> {
        if read.0.id() != id {
            return Err(ShowError::NotAShow(format!(
                "its header names show {}",
                read.0.id()
            )));
        }
        Ok(read)
    }

    /// The ids of the shows in the folder, newest first, by their file
    /// names. Empty where there is no folder yet.
    pub fn ids(&self) -> Result<Vec<ShowId>, ShowError> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let mut ids: Vec<ShowId> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension()? != EXTENSION {
                    return None;
                }
                ShowId::parse(path.file_stem()?.to_str()?)
            })
            .collect();
        ids.sort_unstable_by(|a, b| b.cmp(a));
        Ok(ids)
    }

    /// The shows in the folder, newest first, a show a newer version
    /// wrote among them ([`Listed::Newer`]). Any other file that can't be
    /// read as a show is left out.
    pub fn list(&self) -> Result<Vec<ShowEntry>, ShowError> {
        Ok(self
            .ids()?
            .into_iter()
            .filter_map(|id| {
                let read = match self.open(&id) {
                    Ok((show, _)) => Listed::Show {
                        started: show.started(),
                        title: show.plan_ref().map(|plan| plan.title().to_owned()),
                        ended: show.ended(),
                    },
                    Err(ShowError::Newer { .. }) => Listed::Newer,
                    Err(_) => return None,
                };
                Some(ShowEntry {
                    path: self.path_of(&id),
                    id,
                    read,
                })
            })
            .collect())
    }

    /// Records the operator's `answer` about the changes the show `id`
    /// made to its copy of the plan, at `at`, at the end of its file: for
    /// a show no recording holds, as one that has ended. The show, with
    /// it. Refused while another recording has it.
    pub fn answer(&self, id: &ShowId, at: SystemTime, answer: Answer) -> Result<Show, ShowError> {
        let (mut recording, _) = self.resume(id)?;
        recording.record(at, answer.into())?;
        Ok(recording.show)
    }

    /// The shows that ended with changes to their copy of the plan not
    /// answered yet ([`Show::waits_for_answer`]), newest first. A file
    /// that can't be read as a show is passed over.
    pub fn waiting(&self) -> Result<Vec<Show>, ShowError> {
        Ok(self
            .ids()?
            .iter()
            .filter_map(|id| self.open(id).ok())
            .map(|(show, _)| show)
            .filter(Show::waits_for_answer)
            .collect())
    }

    /// The newest show that hasn't ended, as after a crash, with what
    /// reading it passed over. A file that can't be read as a show is
    /// passed over. It may be old, or still being recorded by another
    /// Lantern ([`resume`](Self::resume) says so): whoever offers to go on
    /// with it decides by when it started.
    ///
    /// Refused with [`ShowError::Newer`] where the newest show that may
    /// not have ended is one a newer version wrote, so no older show is
    /// offered in its place. One whose plans are newer, in a log of a
    /// format this version reads, is passed over once its log says it
    /// ended; one in a newer log format may not have ended, as far as
    /// this version can read.
    pub fn latest_unfinished(&self) -> Result<Option<(Show, ReadReport)>, ShowError> {
        for id in self.ids()? {
            match self.open(&id) {
                Ok((show, report)) if !show.is_ended() => return Ok(Some((show, report))),
                Err(ShowError::Newer {
                    found: Format::Plan(_),
                }) if self.says_ended(&id) => {}
                Err(newer @ ShowError::Newer { .. }) => return Err(newer),
                _ => {}
            }
        }
        Ok(None)
    }

    /// Whether the log of the show `id` says it ended, its lines read as
    /// this version writes events: for a show whose plans a newer version
    /// saved, in a log of a format this version reads, which
    /// [`open`](Self::open) refuses.
    fn says_ended(&self, id: &ShowId) -> bool {
        let Ok(bytes) = std::fs::read(self.path_of(id)) else {
            return false;
        };
        bytes.split(|b| *b == b'\n').skip(1).any(|line| {
            matches!(
                serde_json::from_slice(line),
                Ok(ShowEvent {
                    kind: EventKind::Ended,
                    ..
                })
            )
        })
    }
}

/// Flushes a folder's list of files to the disk, so a file just made in it
/// is there after a power cut. Only where a folder can be opened as a file.
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}
