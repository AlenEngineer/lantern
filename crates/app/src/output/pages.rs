//! The pages of a PDF or a deck, made ready before the stage cuts to them.
//!
//! The stage hands iced a page as its file (a PNG `pdftoppm` made), and
//! iced 0.14 decodes such a picture on a thread of its own the first time
//! it is drawn, drawing nothing there until it has: half a second of black
//! on the projector at every page turn. So the pages the stage may show
//! next are decoded here ahead, on worker threads, and the stage shows what
//! was on until the page turned to is ready ([`Pages::face`]).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use iced::widget::image::Handle;
use lantern_engine::SceneId;

/// What the stage has on, as far as readying pages goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    /// Nothing still: an empty stage, text, a player.
    Nothing,
    /// A picture or a paged file still loading: what was on stays on.
    Loading(SceneId),
    /// A picture.
    Picture(SceneId, Handle),
    /// A paged file at page `at`, with the pages either side of it.
    Page {
        scene: SceneId,
        at: Handle,
        after: Option<Handle>,
        before: Option<Handle>,
    },
}

impl Shown {
    fn scene(&self) -> Option<SceneId> {
        match self {
            Shown::Nothing => None,
            Shown::Loading(scene) | Shown::Picture(scene, _) | Shown::Page { scene, .. } => {
                Some(*scene)
            }
        }
    }
}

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
    /// The still the stage shows, and the scene it is shown for: the
    /// picture or page on, or, while the page turned to is still being
    /// decoded, the one that was on, so the stage never shows black in
    /// between.
    face: Option<(SceneId, Handle)>,
}

impl Pages {
    /// The memory the decoded pages take.
    pub fn bytes(&self) -> usize {
        self.pixels.values().map(crate::stage::bytes).sum()
    }

    /// The pages wanted, the one on stage first (`true`), then the ones
    /// either side of it, then the first page of each in `next`.
    fn wanted(shown: &Shown, next: &[Handle]) -> Vec<(PathBuf, bool)> {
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
        wanted
    }

    /// Follows what is on: the picture, or the page once it's decoded.
    pub fn sync(&mut self, shown: &Shown) {
        let held = self.face.take().map(|(_, face)| face);
        let face = match shown {
            Shown::Nothing => None,
            Shown::Picture(_, picture) => Some(picture.clone()),
            Shown::Page { at, .. } => match file(at) {
                Some(file) => self.pixels.get(file).cloned().or(held),
                None => Some(at.clone()),
            },
            Shown::Loading(_) => held,
        };
        self.face = shown.scene().zip(face);
    }

    /// Readies the pages the stage may show next: decodes the page on
    /// stage, then, with `room` in the memory budget, those either side of
    /// it and the first of each paged file in `next`. Lets go of the pages
    /// no longer wanted.
    pub fn ready(&mut self, shown: &Shown, next: &[Handle], room: bool) -> iced::Task<PageReady> {
        let wanted = Self::wanted(shown, next);
        self.pixels
            .retain(|file, _| wanted.iter().any(|(want, _)| want == file));
        self.sync(shown);
        let mut tasks = Vec::new();
        for (file, now) in wanted {
            if self.pixels.contains_key(&file) || self.decoding.contains(&file) || !(now || room) {
                continue;
            }
            self.decoding.insert(file.clone());
            tasks.push(decode(file));
        }
        iced::Task::batch(tasks)
    }

    /// A page was decoded: kept if it is still wanted, and shown if the
    /// stage is at it. One that couldn't be is drawn from its file, as
    /// before: iced says why it can't.
    pub fn decoded(&mut self, page: PageReady, shown: &Shown, next: &[Handle]) {
        self.decoding.remove(&page.file);
        let pixels = page.pixels.unwrap_or_else(|err| {
            crate::log(format!("stage: can't decode a page: {err}"));
            Handle::from_path(&page.file)
        });
        if Self::wanted(shown, next)
            .iter()
            .any(|(file, _)| *file == page.file)
        {
            self.pixels.insert(page.file, pixels);
        }
        self.sync(shown);
    }

    /// What the stage shows of `scene`, a picture or a paged file: its
    /// picture, the page it's at, or, while that is being readied, what
    /// was on before.
    pub fn face(&self, scene: SceneId) -> Option<&Handle> {
        self.face
            .as_ref()
            .filter(|(shown, _)| *shown == scene)
            .map(|(_, face)| face)
    }

    /// The pictures the stage window keeps on its graphics card
    /// ([`crate::output::resident`]): what it shows and the pages readied.
    pub fn resident(&self) -> impl Iterator<Item = &Handle> {
        self.face
            .iter()
            .map(|(_, face)| face)
            .chain(self.pixels.values())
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
    iced::Task::future(crate::in_thread(move || crate::stage::decode_image(&path))).map(
        move |pixels| PageReady {
            file: file.clone(),
            pixels,
        },
    )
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
