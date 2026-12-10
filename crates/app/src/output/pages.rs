//! The pages of a PDF or a deck, made ready before the stage cuts to them.
//!
//! The stage hands iced a page as its file (a PNG `pdftoppm` made), and
//! iced 0.14 decodes such a picture on a thread of its own the first time
//! it is drawn, drawing nothing there until it has: half a second of black
//! on the projector at every page turn. So the pages the stage may show
//! next are decoded here ahead, on worker threads, and the stage shows what
//! was on, where it may stand in, until the page turned to is ready
//! ([`Pages::face`]): a moment, the time a page takes to decode. A PDF
//! still being turned into pages holds nothing up: the stage shows its
//! background meanwhile, as before.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use iced::widget::image::Handle;
use lantern_engine::SceneId;

use crate::media::pixels::{bytes, decode_image};

/// What the stage has on, as far as readying pages goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    /// Nothing still: an empty stage, text, a player, or what is still
    /// loading.
    Nothing,
    /// A picture.
    Picture(SceneId, Handle),
    /// A paged file at page `at`, with the pages either side of it.
    /// `alone`: it fills the stage, laid out with nothing else, so what was
    /// on before it may stand in for its page while that is decoded; in a
    /// layout, it would stand beside the wrong thing.
    Page {
        scene: SceneId,
        at: Handle,
        after: Option<Handle>,
        before: Option<Handle>,
        alone: bool,
    },
}

/// How many pages shown lately stay decoded besides those wanted: going
/// back to a PDF after a text slide shows its page at once, as it did when
/// iced kept it.
const RECENT: usize = 4;

/// A page decoded on a worker thread.
#[derive(Debug, Clone)]
pub struct PageReady {
    file: PathBuf,
    pixels: Result<Handle, String>,
}

/// The pages decoded ahead, and what the stage shows of its still.
#[derive(Default)]
pub struct Pages {
    /// The pages wanted, by file: decoded, or, for one that couldn't be,
    /// its file, which iced reads as it did before.
    pixels: HashMap<PathBuf, Handle>,
    /// Those being decoded now.
    decoding: HashSet<PathBuf>,
    /// The pages shown lately, the latest last: [`RECENT`] of them stay
    /// decoded while they aren't wanted.
    recent: VecDeque<PathBuf>,
    /// The first pages of the paged files up next since the program last
    /// changed. They stay wanted until it does, so the page about to go on
    /// isn't let go of when what's up next changes first, as it does on a
    /// cut: the step after it becomes the next one before the stage takes
    /// the one cut to.
    up_next: HashSet<PathBuf>,
    /// The pages turned to while what was on stayed on, the latest last,
    /// each with its scene. Turned faster than pages decode, as holding a
    /// key down does, the stage would wait for the latest the whole time;
    /// instead each that decodes goes on, never one turned to before it.
    passed: Vec<(PathBuf, SceneId)>,
    /// The still the stage shows: the picture or page on, or, while the
    /// page turned to is still being decoded, the one that was on, or one
    /// turned past since that has decoded; nothing, when nothing that was
    /// on may stand in for it ([`may_stand_in`]). A page turned past may
    /// no longer be wanted: it is kept here only, outside the memory
    /// budget, one page at most.
    face: Option<Face>,
}

/// A still on the stage: its pixels, the scene it is shown for, and the
/// scene it came from (another, while it stands in for a page).
#[derive(Debug, Clone)]
struct Face {
    picture: Handle,
    on: SceneId,
    from: SceneId,
}

impl Face {
    fn of(scene: SceneId, picture: &Handle) -> Self {
        Face {
            picture: picture.clone(),
            on: scene,
            from: scene,
        }
    }
}

impl Pages {
    /// The memory the decoded pages take.
    pub fn bytes(&self) -> usize {
        self.pixels.values().map(bytes).sum()
    }

    /// The pages wanted, the one on stage first (`true`), then the ones
    /// either side of it, then the first page of each in `next`, then
    /// those up next earlier since the program last changed.
    fn wanted(&mut self, shown: &Shown, next: &[Handle]) -> Vec<(PathBuf, bool)> {
        self.up_next
            .extend(next.iter().filter_map(file).map(Path::to_path_buf));
        let mut wanted: Vec<(PathBuf, bool)> = Vec::new();
        let mut want = |page: Option<&Handle>, now: bool| {
            if let Some(file) = page.and_then(file)
                && !wanted.iter().any(|(had, _)| had == file)
            {
                wanted.push((file.to_path_buf(), now));
            }
        };
        if let Shown::Page {
            at, after, before, ..
        } = shown
        {
            want(Some(at), true);
            want(after.as_ref(), false);
            want(before.as_ref(), false);
        }
        for first in next {
            want(Some(first), false);
        }
        let mut earlier: Vec<&PathBuf> = self.up_next.iter().collect();
        earlier.sort();
        for first in earlier {
            if !wanted.iter().any(|(had, _)| had == first) {
                wanted.push((first.clone(), false));
            }
        }
        wanted
    }

    /// The program changed: the pages up next before it are wanted no
    /// longer, unless they still are.
    pub fn cut(&mut self) {
        self.up_next.clear();
    }

    /// Follows what is on: the picture, or the page once it's decoded.
    /// While the page is being decoded, or waits for pages turned past
    /// to be, and only then, what was on stays
    /// on: of the same scene, or of any for a page laid out alone. With
    /// nothing to stay on, nothing is drawn meanwhile rather than its
    /// file, which iced would decode a second time, alongside the decode
    /// running, and so later (#413). A page turned to meanwhile that
    /// decodes goes on in its place ([`Pages::decoded`]) and stays on.
    /// Gives the same face however often it is called.
    pub fn sync(&mut self, shown: &Shown) {
        let held = self.face.take();
        let mut holding = false;
        self.face = match shown {
            Shown::Nothing => None,
            Shown::Picture(scene, picture) => Some(Face::of(*scene, picture)),
            Shown::Page {
                scene, at, alone, ..
            } => match file(at) {
                Some(file) => match self.pixels.get(file) {
                    Some(page) => Some(Face::of(*scene, page)),
                    None if self.decoding.contains(file) || self.passing() => {
                        holding = true;
                        if self
                            .passed
                            .last()
                            .is_none_or(|(last, of)| last != file || of != scene)
                        {
                            self.passed.push((file.to_path_buf(), *scene));
                        }
                        held.filter(|held| may_stand_in(held.from, *scene, *alone))
                            .map(|held| Face { on: *scene, ..held })
                    }
                    // Not being decoded: drawn from its file, as before.
                    None => Some(Face::of(*scene, at)),
                },
                None => Some(Face::of(*scene, at)),
            },
        };
        if !holding {
            self.passed.clear();
        }
    }

    /// Whether pages turned past are still decoding while the stage waits:
    /// the page on stage waits for them to be decoded ([`Pages::ready`]),
    /// and what was on stays on meanwhile, as while it is decoded itself.
    fn passing(&self) -> bool {
        !self.passed.is_empty() && !self.decoding.is_empty()
    }

    /// Notes that the page in `file` was shown: the latest of those
    /// shown lately.
    fn seen(&mut self, file: &Path) {
        if self.recent.back().is_some_and(|last| last == file) {
            return;
        }
        self.recent.retain(|seen| seen != file);
        self.recent.push_back(file.to_path_buf());
        if self.recent.len() > RECENT {
            self.recent.pop_front();
        }
    }

    /// Readies the pages the stage may show next: decodes the page on
    /// stage, then, once it is decoded and with room in the memory
    /// budget, those either side of it and the first of each paged file
    /// in `next`, so the one the stage waits for never shares the
    /// processor with them. Turned to while pages turned past are still
    /// decoding, as holding a key down does, the page on stage waits for
    /// the decode running: one at a time, each goes on as it decodes,
    /// rather than all at once on a crowded processor, none in time
    /// (#412's review). Lets go of the pages no longer wanted, but for the
    /// few shown lately. `room` says whether one more page fits beside the
    /// memory the decoded pages take.
    pub fn ready(
        &mut self,
        shown: &Shown,
        next: &[Handle],
        room: impl FnOnce(usize) -> bool,
    ) -> iced::Task<PageReady> {
        let room = room(self.bytes());
        let wanted = self.wanted(shown, next);
        if let Shown::Page { at, .. } = shown
            && let Some(file) = file(at).filter(|file| self.pixels.contains_key(*file))
        {
            self.seen(file);
        }
        let recent = &self.recent;
        self.pixels.retain(|file, _| {
            wanted.iter().any(|(want, _)| want == file) || (room && recent.contains(file))
        });
        let waiting = wanted
            .iter()
            .any(|(file, now)| *now && !self.pixels.contains_key(file));
        let passing = self.passing();
        let mut tasks = Vec::new();
        for (file, now) in wanted {
            if self.pixels.contains_key(&file)
                || self.decoding.contains(&file)
                || !(now || (room && !waiting))
                || (now && passing)
            {
                continue;
            }
            self.decoding.insert(file.clone());
            tasks.push(decode(file));
        }
        iced::Task::batch(tasks)
    }

    /// A page was decoded: kept if it is still wanted. One that couldn't
    /// be is drawn from its file, as before: iced says why it can't. One
    /// turned to while what was on stayed on goes on, wanted or not, if
    /// the stage still waits in its scene and nothing turned to after it
    /// has gone on; for a page turned to more than once, after its last
    /// turn. Then readies what waited for it ([`Pages::ready`], which
    /// `room` is for).
    pub fn decoded(
        &mut self,
        page: PageReady,
        shown: &Shown,
        next: &[Handle],
        room: impl FnOnce(usize) -> bool,
    ) -> iced::Task<PageReady> {
        self.decoding.remove(&page.file);
        let ok = page.pixels.is_ok();
        let pixels = page.pixels.unwrap_or_else(|err| {
            crate::log(format!("stage: can't decode a page: {err}"));
            Handle::from_path(&page.file)
        });
        if self
            .wanted(shown, next)
            .iter()
            .any(|(file, _)| *file == page.file)
        {
            self.pixels.insert(page.file.clone(), pixels.clone());
        }
        if ok
            && let Shown::Page { scene, .. } = shown
            && let Some(at) = self
                .passed
                .iter()
                .rposition(|(file, of)| *file == page.file && of == scene)
        {
            self.passed.drain(..=at);
            self.face = Some(Face::of(*scene, &pixels));
        }
        self.ready(shown, next, room)
    }

    /// What the stage shows of `scene`, a picture or a paged file: its
    /// picture, the page it's at, or, while that is being decoded, what
    /// was on before, or a page turned past since, where it may stand in,
    /// and nothing where it may not.
    pub fn face(&self, scene: SceneId) -> Option<&Handle> {
        self.face
            .as_ref()
            .filter(|face| face.on == scene)
            .map(|face| &face.picture)
    }

    /// The pages decoded ahead, to put on the graphics card before they
    /// are turned to ([`crate::output::resident`]).
    pub fn ahead(&self) -> impl Iterator<Item = &Handle> {
        self.pixels.values()
    }

    #[cfg(test)]
    pub fn decoding(&self, file: &Path) -> bool {
        self.decoding.contains(file)
    }

    #[cfg(test)]
    pub fn has(&self, file: &Path) -> bool {
        self.pixels.contains_key(file)
    }
}

/// Whether a still of scene `from` may stay on while the still of scene
/// `to` is readied: one of the same scene, or of any for a still laid out
/// `alone`, filling the stage. In a layout, it would stand beside the
/// wrong thing. [`crate::output::still`] holds by the same rule while the
/// still goes onto the graphics card.
pub fn may_stand_in(from: SceneId, to: SceneId, alone: bool) -> bool {
    from == to || alone
}

/// The file a page is drawn from, while it isn't decoded.
fn file(page: &Handle) -> Option<&Path> {
    match page {
        Handle::Path(_, path) => Some(path),
        Handle::Rgba { .. } | Handle::Bytes(..) => None,
    }
}

/// Decodes the page in `file` on a worker thread.
fn decode(file: PathBuf) -> iced::Task<PageReady> {
    let path = file.clone();
    iced::Task::future(crate::in_thread(move || decode_image(&path))).map(move |pixels| PageReady {
        file: file.clone(),
        pixels,
    })
}

#[cfg(test)]
impl PageReady {
    /// `file` decoded into `pixels`, or not, as a worker would send it.
    pub fn of(file: &Path, pixels: Result<Handle, String>) -> Self {
        PageReady {
            file: file.to_path_buf(),
            pixels,
        }
    }
}
