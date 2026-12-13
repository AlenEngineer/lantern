//! The library, beside the plan while planning: Lantern's own sources and
//! steps, then the media folders as a tree, to build a plan by browsing as
//! well as by searching. A source opens the search on it. A click looks
//! at a file, on this screen only; a double click or Enter adds it to the
//! plan, after the step that is selected. A file pulled into the plan is
//! a step where it is let go; a folder pulled in is a section named for
//! it, holding its files.
//!
//! The keyboard walks the tree too, once the arrows are given to it: ↑ ↓
//! move through the rows in sight, → and ← open and close folders.
//!
//! Each folder lays out its files as a list, as a grid of even tiles, or
//! as tiles at their pictures' own shapes ([`Layout`]); the arrows walk
//! the tiles in their order as they walk rows.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::widget::{
    Space, button, column, container, mouse_area, operation, responsive, row, scrollable, sensor,
    stack, text, text_input, tooltip,
};
use iced::{Alignment, Color, Element, Fill, Length, Padding, Task};
use lantern_engine::{
    Action, Bang, FolderPath, Location, Query, Resource, ResourceId, folder_order,
};

use crate::dashboard::{SCROLL_FOOT, bang_about};
use crate::handlers::{PlanEditMsg, PointerMsg};
use crate::library::gallery;
use crate::library::search::SearchMsg;
use crate::own::OWN_SOURCES;
use crate::plan::drag::{Carry, DragPayload, DragSource};
use crate::plan::edit::NewStep;
use crate::plan::pane::{Known, Thumb, kind_word};
use crate::plan::track::{self, Key};
use crate::popover::{PopoverMsg, TextGoes};
use crate::ui::look::{self, BODY, BOLD, Icon, MEDIUM, META, Tone};
use crate::ui::palette::Palette;
use crate::ui::widgets::{caption, hinted, pill, scrolling, single_line};
use crate::{App, Clicked, Message};

/// The library pane's own state: its tree, what is typed in its filter,
/// what is picked, held and under the pointer, and how far it is scrolled.
pub(crate) struct ShelfState {
    /// The library's folders and their files, for its tree, and the
    /// state of the index they were read at.
    pub(crate) folders: Vec<Folder>,
    pub(crate) read: Option<u64>,
    /// The folders of the tree that are open.
    pub(crate) open: HashSet<String>,
    /// What is typed in the library's filter.
    pub(crate) filter: String,
    /// What of the library is under the pointer, and the one it holds.
    pub(crate) hover: Option<Grip>,
    /// The folder of the library the keyboard is on, when it is on one
    /// and not on a file.
    pub(crate) folder: Option<String>,
    /// The arrows are the library's, not the plan's.
    pub(crate) in_library: bool,
    /// The last press on the library or a search result was pulled far
    /// enough to be carried: let go, it was no click on its row. See
    /// [`ShelfState::clicked`].
    pulled: bool,
    /// The file being looked at.
    pub(crate) pick: Option<ResourceId>,
    /// Files of the library picked together, in its order.
    pub(crate) many: Vec<ResourceId>,
    /// The library's files whose rows have come near sight: only theirs
    /// have their pictures and lengths asked for.
    pub(crate) seen: HashSet<ResourceId>,
    /// How each folder of the library lays out its files.
    pub(crate) layouts: Layouts,
    /// How far down the library's rows are scrolled.
    pub(crate) scrolled: f32,
}

/// What is done to the library pane.
#[derive(Debug, Clone)]
pub(crate) enum ShelfMsg {
    /// The library's rows were scrolled this far down.
    Scrolled(f32),
    /// A folder's row of the library tree was pressed and let go: it
    /// opens, or closes, unless the press was pulled into a carry.
    Fold(String),
    /// What is typed in the library's filter.
    Filter(String),
    /// The pointer came onto this of the library.
    Hover(Grip),
    /// The pointer left this of the library. When it has come onto
    /// another already, that one stays.
    Left(Grip),
    /// Lays out the library's open folder ([`App::shelf_here`]) so.
    Layout(Layout),
    /// A step the library always has was pressed and let go on its row:
    /// it is added, unless the press was pulled into a carry.
    Add(NewStep),
    /// A file's row of the library came near sight.
    Seen(ResourceId),
}

impl ShelfState {
    pub(crate) fn new(layouts: Layouts) -> Self {
        ShelfState {
            folders: Vec::new(),
            read: None,
            open: HashSet::new(),
            filter: String::new(),
            hover: None,
            folder: None,
            in_library: false,
            pulled: false,
            pick: None,
            many: Vec::new(),
            seen: HashSet::new(),
            layouts,
            scrolled: 0.0,
        }
    }

    /// Opens a folder of the tree, or closes it. The arrows go on from
    /// where the click was: the keyboard is on that folder, in the library.
    pub(crate) fn fold(&mut self, folder: String) {
        if !self.open.remove(&folder) {
            self.open.insert(folder.clone());
        }
        self.folder = Some(folder);
        self.pick = None;
        self.in_library = true;
    }

    /// The pointer left `grip`. When it has come onto another already,
    /// that one stays.
    pub(crate) fn left(&mut self, grip: &Grip) {
        if self.hover.as_ref() == Some(grip) {
            self.hover = None;
        }
    }

    /// The button went down: what the last press was pulled into is
    /// over. What it holds, if anything, is the app's to carry
    /// ([`App::held_press`]); until it is pulled past its slop it is
    /// still a click.
    pub(crate) fn press(&mut self) {
        self.pulled = false;
    }

    /// The button came up on `held`, carried from the library or a
    /// search. What was carried, where it was pulled far enough to be:
    /// then its row's click, whenever that is told, is none.
    pub(crate) fn let_go(&mut self, held: Option<Carry>) -> Option<Carry> {
        let carried = held.filter(|held| held.moving);
        self.pulled = carried.is_some();
        carried
    }

    /// Whether a click told by a row of the library or a search result
    /// is one, with `held` carried still: not when the press was pulled
    /// into a carry, whether the button's coming up is told before the
    /// click or after it. Asked once for each click.
    pub(crate) fn clicked(&mut self, held: Option<&Carry>) -> bool {
        let carrying = held.is_some_and(|held| held.moving);
        !(std::mem::take(&mut self.pulled) || carrying)
    }
}

/// The most rows the tree draws at once. A folder of six hundred hymns
/// is all there, a filter away; past this many, the filter is the way.
const MOST: usize = 1000;

/// How wide a file's picture is: a little under a plan step's.
const PICTURE: f32 = 52.0;
/// How far out of sight a file's row may be when its picture is asked for.
const SIGHT: f32 = 400.0;

/// The names over the library's own two groups: what each one's press
/// does. The first is not the find box over it, which filters what is
/// here: its press opens the search.
const SEARCHES: &str = "OPEN A SEARCH";
const ADDS: &str = "ADD A STEP";

/// The id of the library's filter box, to focus it.
pub const FILTER: &str = "library-filter";

/// The id of the tree's rows, to scroll them.
pub const ROWS: &str = "library-rows";

/// The folder a file of the library is in: the one it was found in
/// ([`Resource::folder`]). One kept before folders were recorded says it
/// by its tags alone, its library folder's label first; that is read
/// only where it has no folder of its own.
pub(crate) fn folder_of(file: &Resource) -> Option<FolderPath> {
    file.folder.clone().or_else(|| {
        let (root, inside) = file.tags.split_first()?;
        Some(FolderPath::new(root.clone()).join(inside.iter().cloned()))
    })
}

/// The folders between a file and its library folder, as a path:
/// `Hymns/Kids`. Empty for a file right in the folder.
fn within(file: &Resource) -> String {
    folder_of(file).map_or_else(String::new, |folder| folder.within())
}

/// What a folder of the tree goes by where it is kept open or closed:
/// its names from its library folder's label down, `Music/Hymns/Kids`.
pub(crate) fn folder_key(folder: &FolderPath) -> String {
    folder.segments().collect::<Vec<_>>().join("/")
}

/// What of the library the pointer is over: one of its files, one of
/// the steps it always has, or a folder of its tree; or a result of the
/// search.
#[derive(Debug, Clone, PartialEq)]
pub enum Grip {
    File(ResourceId),
    New(NewStep),
    Folder(FolderPath),
    Result(ResourceId),
}

/// The icon of what is carried in from the library or a search: a file's
/// kind, a step's own, or a folder.
pub fn held_icon(payload: &DragPayload) -> Icon {
    match payload {
        DragPayload::Resources(files) => files
            .first()
            .map_or(Icon::Document, |file| Icon::of(&file.kind)),
        DragPayload::NewStep(new) => new_icon(*new),
        DragPayload::Folder { .. } => Icon::Folder,
        DragPayload::PlanRows(_) | DragPayload::PlanSection(_) => Icon::Document,
    }
}

impl App {
    /// What a press on `grip` would carry, and from where: a file, with
    /// the others picked together with it in their order; a step the
    /// library always has; a folder with its files, as its row counts
    /// them, but none with no files; a result of the search that can be
    /// shown, with the others picked together with it. None while the
    /// search covers the plan in a run, nor where the grip is gone.
    pub(crate) fn held_payload(&self, grip: &Grip) -> Option<(DragPayload, DragSource)> {
        let together = |pressed: &Arc<Resource>, all: Vec<Arc<Resource>>| match all.len() > 1
            && all.iter().any(|file| file.id == pressed.id)
        {
            true => all,
            false => vec![pressed.clone()],
        };
        match grip {
            Grip::File(id) => {
                let file = self.shelf_file(id)?;
                let many = self
                    .shelf
                    .many
                    .iter()
                    .filter_map(|id| self.shelf_file(id))
                    .collect();
                let files = together(&file, many);
                Some((DragPayload::Resources(files), DragSource::Library))
            }
            Grip::New(new) => Some((DragPayload::NewStep(*new), DragSource::Library)),
            Grip::Folder(folder) => {
                let items = self.shelf_folder_files(folder);
                let folder = folder.clone();
                (!items.is_empty())
                    .then_some((DragPayload::Folder { folder, items }, DragSource::Library))
            }
            Grip::Result(id) => {
                let search = &self.searching.search;
                let open = self.searching.open && !self.plays_a_plan();
                let result = search
                    .groups()
                    .iter()
                    .flat_map(|group| &group.hits)
                    .find(|hit| &hit.id == id && crate::library::search::supported(hit))
                    .filter(|_| open)?
                    .clone();
                let files = together(&result, search.together());
                Some((DragPayload::Resources(files), DragSource::Search))
            }
        }
    }

    /// The button went down over what of the library or the search the
    /// pointer is on, or over nothing of them: what it holds may be
    /// carried into the plan, and until then it is a click.
    pub(crate) fn held_press(&mut self, held: Option<(DragPayload, DragSource)>) {
        self.shelf.press();
        let plan = self.engine.0.plan();
        self.carry = held.map(|(payload, source)| Carry::new(payload, source, &plan));
    }

    /// The button came up on what was carried in from the library or the
    /// search: what of it was pulled into a carry.
    pub(crate) fn held_let_go(&mut self) -> Option<Carry> {
        let held = self.carry.take_if(|carry| !carry.is_rows());
        self.shelf.let_go(held)
    }

    /// Whether a click told by a row of the library or a result of the
    /// search is one: see [`ShelfState::clicked`].
    pub(crate) fn held_clicked(&mut self) -> bool {
        let held = self.carry.as_ref().filter(|carry| !carry.is_rows());
        self.shelf.clicked(held)
    }
}

/// The icon of a step the library always has.
fn new_icon(new: NewStep) -> Icon {
    match new {
        NewStep::LiveSlot => Icon::Screen,
        NewStep::BlackScreen => Icon::ScreenOff,
        NewStep::Section => Icon::Plus,
    }
}

/// A row of the library's own group, before the folders.
pub(crate) struct Own {
    icon: Icon,
    name: &'static str,
    /// What it says quietly on the right: which Bibles.
    detail: String,
    /// What its tip says.
    about: String,
    does: Does,
}

/// What a press on a row of the library's own group does.
pub(crate) enum Does {
    /// The search opens on the bang, as typing it would.
    Search(String),
    /// The step is added after the selected one. Pressed and pulled past
    /// its slop, it is carried into the plan like a file, and letting go
    /// adds nothing more.
    Add(NewStep),
    /// A box opens to write a text slide in, which goes after the
    /// `selected` step once written. It is not carried: there is nothing
    /// to carry until it is written.
    Write,
}

impl Own {
    /// What a press does, with `selected` the step selected.
    fn press(&self, selected: Option<lantern_engine::StepId>) -> Message {
        match &self.does {
            Does::Search(bang) => Message::Search(SearchMsg::Bang(bang.clone())),
            Does::Add(new) => Message::PlanEdit(PlanEditMsg::AddStep(*new)),
            Does::Write => Message::Popover(PopoverMsg::OpenText(TextGoes::NewAfter(selected))),
        }
    }

    /// Whether it puts a step into the plan, rather than opening a search.
    fn adds(&self) -> bool {
        matches!(self.does, Does::Add(_) | Does::Write)
    }

    /// Whether `typed`, folded, is in its name or in what answers it, or
    /// is its bang.
    fn has(&self, typed: &str) -> bool {
        let bang = match &self.does {
            Does::Search(bang) => typed.trim_start_matches('!') == bang,
            Does::Add(_) | Does::Write => false,
        };
        bang || lantern_engine::fold(self.name).contains(typed)
            || lantern_engine::fold(&self.detail).contains(typed)
    }
}

/// Those of the library's own `rows` that have what is typed in its
/// `filter`: all of them while nothing is. The ones left out are not in
/// the way of the folders' files that have it.
fn own_matching(rows: Vec<Own>, filter: &str) -> Vec<Own> {
    let typed = lantern_engine::fold(filter.trim());
    rows.into_iter()
        .filter(|own| typed.is_empty() || own.has(&typed))
        .collect()
}

/// Lantern's own sources among `bangs`, the searcher's, in their order.
/// The folders' own source is left out: the folders have a group of
/// their own.
fn own_sources(bangs: &[Bang]) -> Vec<Own> {
    OWN_SOURCES
        .iter()
        .filter(|own| !own.is_folder_group)
        .filter_map(|own| {
            let (bang, icon, name) = (own.bang, own.icon, own.label);
            let found = bangs.iter().find(|found| found.bang == bang)?;
            // A source named for what it is says nothing more ("Images
            // (Brave)" under Web images); a Bible is named for its
            // translation, worth saying.
            let says_more = |source: &String| {
                let source = lantern_engine::fold(source);
                !name
                    .split_whitespace()
                    .any(|word| source.starts_with(&lantern_engine::fold(word)))
            };
            let detail = found
                .sources
                .iter()
                .filter(|source| says_more(source))
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            Some(Own {
                icon,
                name,
                detail,
                about: bang_about(found),
                does: Does::Search(bang.to_string()),
            })
        })
        .collect()
}

/// The steps the library always has to add: a live slot, a black
/// screen and a text slide written here.
fn own_steps() -> [Own; 3] {
    let steps = [
        (
            NewStep::LiveSlot,
            "Live",
            "Adds a live slot: show anything as it comes",
        ),
        (
            NewStep::BlackScreen,
            "Black screen",
            "Adds a black screen: nothing on the projector",
        ),
    ]
    .map(|(new, name, about)| Own {
        icon: new_icon(new),
        name,
        detail: String::new(),
        about: about.to_string(),
        does: Does::Add(new),
    });
    let [live, black] = steps;
    let text = Own {
        icon: Icon::Pencil,
        name: "Text slide",
        detail: String::new(),
        about: "Write words to show, a blank line before each new slide".to_string(),
        does: Does::Write,
    };
    [live, black, text]
}

/// A row of the library tree, as it is drawn.
pub(crate) enum ShelfRow {
    Folder {
        /// Its name, and its path from the library folder: what opens it.
        label: String,
        key: String,
        /// Which folder it is: what is carried when it is pulled into
        /// the plan.
        path: FolderPath,
        /// How many files are under it.
        count: usize,
        depth: usize,
        open: bool,
    },
    File {
        file: Arc<Resource>,
        depth: usize,
        /// Where in its folder it is, while filtering.
        note: String,
    },
}

impl ShelfRow {
    fn depth(&self) -> usize {
        match self {
            ShelfRow::Folder { depth, .. } | ShelfRow::File { depth, .. } => *depth,
        }
    }

    fn is(&self, at: &ShelfAt) -> bool {
        match (self, at) {
            (ShelfRow::Folder { key, .. }, ShelfAt::Folder(folder)) => key == folder,
            (ShelfRow::File { file, .. }, ShelfAt::File(id)) => &file.id == id,
            _ => false,
        }
    }

    fn name(&self) -> &str {
        match self {
            ShelfRow::Folder { label, .. } => label,
            ShelfRow::File { file, .. } => &file.title,
        }
    }

    /// What a press on it does: a folder opens or closes, a file is
    /// looked at. Pulled past its slop instead, either is carried into
    /// the plan, and the press does neither.
    fn press(&self) -> Message {
        match self {
            ShelfRow::Folder { key, .. } => Message::Shelf(ShelfMsg::Fold(key.clone())),
            ShelfRow::File { file, .. } => {
                Message::Pointer(PointerMsg::Click(Clicked::Shelf(file.id.clone())))
            }
        }
    }
}

/// Where the keyboard is in the library.
enum ShelfAt {
    Folder(String),
    File(lantern_engine::ResourceId),
}

/// Where the arrows, Home and End take a list's selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Go {
    Next,
    Prev,
    First,
    Last,
}

impl Go {
    /// The row to be on, of `len`, from row `at`. The arrows go round.
    pub(crate) fn from(self, at: Option<usize>, len: usize) -> Option<usize> {
        match (at, self) {
            _ if len == 0 => None,
            (_, Go::First) | (None, Go::Next) => Some(0),
            (_, Go::Last) | (None, Go::Prev) => Some(len - 1),
            (Some(at), Go::Next) => Some((at + 1) % len),
            (Some(at), Go::Prev) => Some((at + len - 1) % len),
        }
    }
}

/// One folder of the library and the files in it.
pub struct Folder {
    /// Its label, as in Settings.
    pub label: String,
    pub files: Vec<Arc<Resource>>,
}

/// A file of a library folder, with the folder it is right in.
type Placed<'a> = (FolderPath, &'a Arc<Resource>);

impl Folder {
    /// Where it is in the tree: a library folder itself.
    fn root(&self) -> FolderPath {
        FolderPath::new(self.label.as_str())
    }

    /// Each of its files with the folder it is right in: the library
    /// folder itself for one that says no other.
    fn placed(&self) -> Vec<Placed<'_>> {
        let root = self.root();
        let own = |file: &Resource| folder_of(file).filter(|at| root.contains(at));
        self.files
            .iter()
            .map(|file| (own(file).unwrap_or_else(|| root.clone()), file))
            .collect()
    }

    /// The files under `folder`, a folder of its tree, in the tree's
    /// order: folder by folder as [`inside`] has them, the files right
    /// in the library folder last, as its rows are.
    fn under(&self, folder: &FolderPath) -> Vec<Arc<Resource>> {
        let placed = self.placed();
        let root = self.root();
        inside(&placed)
            .iter()
            .chain(std::iter::once(&root))
            .filter(|at| folder.contains(at))
            .flat_map(|at| right_in(&placed, at))
            .cloned()
            .collect()
    }

    /// Its files that have `filter`, folded, in their name or in where
    /// they are in it.
    fn having<'a>(&'a self, filter: &'a str) -> impl Iterator<Item = &'a Arc<Resource>> {
        self.files.iter().filter(move |file| {
            lantern_engine::fold(&file.title).contains(filter)
                || lantern_engine::fold(&within(file)).contains(filter)
        })
    }
}

/// The folders inside the library folder whose files are `placed`, each
/// right before the folders inside it, in the order a person reads a
/// tree ([`folder_order`]). Every folder on the way to a file is a
/// folder too.
fn inside(placed: &[Placed<'_>]) -> Vec<FolderPath> {
    let mut inside: Vec<FolderPath> = placed
        .iter()
        .flat_map(|(at, _)| at.ancestors().skip(1))
        .collect();
    inside.sort_by(folder_order);
    inside.dedup();
    inside
}

/// Those of `placed` right in `folder`, not in a folder inside it.
fn right_in<'a, 'b>(
    placed: &'b [Placed<'a>],
    folder: &'b FolderPath,
) -> impl Iterator<Item = &'a Arc<Resource>> + 'b {
    placed
        .iter()
        .filter(move |(at, _)| at == folder)
        .map(|(_, file)| *file)
}

/// How a folder of the library lays out its files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Layout {
    /// A row each: its picture, its name and a line of what it is.
    #[default]
    List,
    /// Even 16:9 tiles, two to a row, each with its name and its line
    /// under it.
    Grid,
    /// Each tile at its picture's own shape, the rows packed edge to edge.
    Shapes,
}

impl Layout {
    const ALL: [Layout; 3] = [Layout::List, Layout::Grid, Layout::Shapes];

    /// What it is called in a script and in the file it is kept in.
    fn word(self) -> &'static str {
        match self {
            Layout::List => "list",
            Layout::Grid => "grid",
            Layout::Shapes => "shapes",
        }
    }

    /// The layout called `word`.
    pub fn named(word: &str) -> Option<Layout> {
        let word = word.trim().to_lowercase();
        Layout::ALL.into_iter().find(|layout| layout.word() == word)
    }

    fn icon(self) -> Icon {
        match self {
            Layout::List => Icon::ViewList,
            Layout::Grid => Icon::ViewGrid,
            Layout::Shapes => Icon::ViewShapes,
        }
    }

    /// What its switch's tip says, laying out `folder`.
    fn about(self, folder: &str) -> String {
        match self {
            Layout::List => format!("List: {folder}, a row for each file"),
            Layout::Grid => format!("Grid: {folder} in even tiles, two to a row"),
            Layout::Shapes => format!("Shapes: {folder}, each picture at its own shape"),
        }
    }
}

/// The layout each folder of the library was given, by its label. A
/// folder given none is a list. They are kept for the next start in a
/// file beside the saved plans, a line each: the label, a tab, and the
/// layout's word.
pub struct Layouts {
    file: PathBuf,
    given: BTreeMap<String, Layout>,
}

impl Layouts {
    /// The layouts kept in the data folder `data`. A line that can't be
    /// read is left out.
    pub fn read(data: &Path) -> Layouts {
        let file = data.join("library-layouts");
        let given = std::fs::read_to_string(&file)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .filter_map(|(folder, word)| Some((folder.to_string(), Layout::named(word)?)))
            .collect();
        Layouts { file, given }
    }

    /// How the folder labelled `folder` lays out its files.
    pub fn of(&self, folder: &str) -> Layout {
        self.given.get(folder).copied().unwrap_or_default()
    }

    /// Lays out `folder` as `layout`, and keeps that for the next start.
    pub fn set(&mut self, folder: &str, layout: Layout) -> std::io::Result<()> {
        match layout {
            Layout::List => self.given.remove(folder),
            layout => self.given.insert(folder.to_string(), layout),
        };
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let lines: String = self
            .given
            .iter()
            .map(|(folder, layout)| format!("{folder}\t{}\n", layout.word()))
            .collect();
        std::fs::write(&self.file, lines)
    }
}

/// The folder of the library, among `rows`, that the layout switch is
/// for: the open one holding the row the keyboard or the pointer is
/// `at`, else the last one open. None while every folder is closed.
fn here(rows: &[ShelfRow], at: Option<&ShelfAt>) -> Option<String> {
    let open = |row: &&ShelfRow| {
        matches!(
            row,
            ShelfRow::Folder {
                depth: 0,
                open: true,
                ..
            }
        )
    };
    let at = at.and_then(|at| rows.iter().position(|row| row.is(at)));
    let holding = at
        .and_then(|at| rows[..=at].iter().rfind(|row| row.depth() == 0))
        .filter(open);
    match holding.or_else(|| rows.iter().rfind(open))? {
        ShelfRow::Folder { key, .. } => Some(key.clone()),
        ShelfRow::File { .. } => None,
    }
}

/// What a file of the library says of itself, the same in every layout.
struct Facts {
    /// It is picked, alone or with others.
    picked: bool,
    /// The arrow keys are on it: the one that Enter or Space acts on.
    keys: bool,
    /// What is known of it, once it has come near sight.
    known: Option<Known>,
    /// The plan shows it, whole or a page of it.
    in_plan: bool,
    /// The quiet line under its name, and its colour.
    under: String,
    colour: Color,
}

impl Facts {
    /// Its picture's facts: what it is of, its size and its state. Only
    /// its kind's icon until it comes near sight.
    fn thumb<'a>(&self, file: &'a Resource) -> Thumb<'a> {
        match self.known {
            Some(known) => Thumb::of(file, known),
            None => Thumb::kind(Icon::of(&file.kind)),
        }
    }
}

/// A file of the library drawn as a tile: its place among the tree's
/// rows, and what it says of itself.
struct Tile {
    at: usize,
    file: Arc<Resource>,
    facts: Facts,
}

/// How far apart the Grid's tiles are, and the room round a tile's
/// picture and words, which its fill shows in when picked or hovered.
const GRID_GAP: f32 = 2.0;
const TILE_ROOM: f32 = 4.0;
/// How far apart the pictures of the Shapes are.
const SHAPES_GAP: f32 = 4.0;

impl App {
    /// Reads the folders again when the index has changed, while they
    /// are in sight.
    pub(crate) fn sync_shelf(&mut self) {
        if self.service.mode != crate::mode::Mode::Plan {
            return;
        }
        let changes = self.library.0.changes();
        if self.shelf.read == Some(changes) {
            return;
        }
        self.shelf.read = Some(changes);
        // Everything on disk, by the library folder it is in: the root
        // of the folder it was found in.
        let all = Query::new("").with_limit(usize::MAX);
        let files = self
            .engine
            .0
            .search_index(&all)
            .into_iter()
            .map(|hit| hit.resource)
            .filter(|resource| matches!(resource.location, Location::File(_)));
        self.shelf.folders = by_folder(files);
    }

    /// The files under the folder `folder` of the tree, as its row
    /// counts them and in the tree's order: what pulling it into the
    /// plan carries. With something typed in the filter, those of them
    /// that have it.
    pub(crate) fn shelf_folder_files(&self, folder: &FolderPath) -> Vec<Arc<Resource>> {
        let filter = lantern_engine::fold(self.shelf.filter.trim());
        let Some(library) = self
            .shelf
            .folders
            .iter()
            .find(|library| library.label == folder.root)
        else {
            return Vec::new();
        };
        if filter.is_empty() {
            return library.under(folder);
        }
        library
            .having(&filter)
            .filter(|file| folder_of(file).is_none_or(|at| folder.contains(&at)))
            .cloned()
            .collect()
    }

    /// The file of the library with this id.
    pub(crate) fn shelf_file(&self, id: &lantern_engine::ResourceId) -> Option<Arc<Resource>> {
        self.shelf
            .folders
            .iter()
            .flat_map(|folder| &folder.files)
            .find(|file| &file.id == id)
            .cloned()
    }

    /// The rows of the library tree that are in sight, top to bottom,
    /// and how many files were left out for being too many. With
    /// something typed in the filter, the files whose name or folder has
    /// it, flat under their folder.
    pub(crate) fn shelf_rows(&self) -> (Vec<ShelfRow>, usize) {
        let filter = lantern_engine::fold(self.shelf.filter.trim());
        let mut rows = Vec::new();
        let mut drawn = 0;
        let mut left_out = 0;
        let mut file = |rows: &mut Vec<ShelfRow>, file: &Arc<Resource>, depth, note| {
            if drawn >= MOST {
                left_out += 1;
                return;
            }
            drawn += 1;
            rows.push(ShelfRow::File {
                file: file.clone(),
                depth,
                note,
            });
        };
        for folder in &self.shelf.folders {
            let root = folder.root();
            // Filtering: the files that have it, flat under their folder,
            // each saying where in it they are.
            if !filter.is_empty() {
                let found: Vec<&Arc<Resource>> = folder.having(&filter).collect();
                if found.is_empty() {
                    continue;
                }
                rows.push(ShelfRow::Folder {
                    label: folder.label.clone(),
                    key: folder_key(&root),
                    path: root,
                    count: found.len(),
                    depth: 0,
                    open: true,
                });
                for found in found {
                    file(&mut rows, found, 1, within(found));
                }
                continue;
            }
            let open = self.shelf.open.contains(&folder.label);
            rows.push(ShelfRow::Folder {
                label: folder.label.clone(),
                key: folder_key(&root),
                path: root.clone(),
                count: folder.files.len(),
                depth: 0,
                open,
            });
            if !open {
                continue;
            }
            // The folders inside it, each with what is under it, in the
            // order a tree reads; then the files right in it.
            let placed = folder.placed();
            for sub in inside(&placed) {
                // In sight only if every folder above it is open.
                let above_open = sub
                    .ancestors()
                    .skip(1)
                    .take(sub.depth() - 1)
                    .all(|above| self.shelf.open.contains(&folder_key(&above)));
                if !above_open {
                    continue;
                }
                let key = folder_key(&sub);
                let depth = sub.depth();
                let open = self.shelf.open.contains(&key);
                rows.push(ShelfRow::Folder {
                    label: sub.name().to_string(),
                    key,
                    count: placed.iter().filter(|(at, _)| sub.contains(at)).count(),
                    depth,
                    open,
                    path: sub.clone(),
                });
                if !open {
                    continue;
                }
                for found in right_in(&placed, &sub) {
                    file(&mut rows, found, depth + 1, String::new());
                }
            }
            for found in right_in(&placed, &root) {
                file(&mut rows, found, 1, String::new());
            }
        }
        (rows, left_out)
    }

    /// Whether the arrows are the library's: it was gone to, it is in
    /// sight, and nothing open over the dashboard owns the keyboard.
    pub(crate) fn keys_in_library(&self) -> bool {
        self.shelf.in_library
            && self.service.mode == crate::mode::Mode::Plan
            && self.input_scope() == crate::input::InputScope::Workspace
    }

    /// Where the keyboard is in the library: a folder, or the file that
    /// is picked.
    fn shelf_at(&self) -> Option<ShelfAt> {
        match &self.shelf.folder {
            Some(folder) => Some(ShelfAt::Folder(folder.clone())),
            None => self.shelf.pick.clone().map(ShelfAt::File),
        }
    }

    /// Gives the arrows to the library, or back to the plan. Coming in
    /// with nothing picked, they start on its first row.
    pub(crate) fn switch_pane(&mut self) -> Task<Message> {
        self.shelf.in_library = !self.shelf.in_library;
        // The library is one lens of the side panel: the arrows can only
        // go to it while it is the one in sight.
        if self.shelf.in_library {
            self.side_panel.show_library();
        }
        if self.shelf.in_library && self.shelf_at().is_none() {
            return self.shelf_move(Go::First);
        }
        Task::none()
    }

    /// Moves through the library's rows.
    pub(crate) fn shelf_move(&mut self, go: Go) -> Task<Message> {
        let (rows, _) = self.shelf_rows();
        let at = self
            .shelf_at()
            .and_then(|at| rows.iter().position(|row| row.is(&at)));
        match go.from(at, rows.len()) {
            Some(to) => self.shelf_go(&rows, to),
            None => Task::none(),
        }
    }

    /// → and ← in the library, as in any tree: → opens a folder and then
    /// steps into it; ← closes it, and from inside goes up to it.
    pub(crate) fn shelf_side(&mut self, into: bool) -> Task<Message> {
        let (rows, _) = self.shelf_rows();
        let Some(at) = self
            .shelf_at()
            .and_then(|at| rows.iter().position(|row| row.is(&at)))
        else {
            return self.shelf_move(Go::First);
        };
        // Filtered, every folder is open and stays so.
        let folds = self.shelf.filter.trim().is_empty();
        let above = rows[..at]
            .iter()
            .rposition(|row| row.depth() < rows[at].depth());
        match &rows[at] {
            ShelfRow::Folder { key, open, .. } if into != *open && folds => {
                if !self.shelf.open.remove(key) {
                    self.shelf.open.insert(key.clone());
                }
                Task::none()
            }
            ShelfRow::Folder { depth, .. } if into => match rows.get(at + 1) {
                Some(inside) if inside.depth() > *depth => self.shelf_go(&rows, at + 1),
                _ => Task::none(),
            },
            _ if into => Task::none(),
            _ => match above {
                Some(above) => self.shelf_go(&rows, above),
                None => Task::none(),
            },
        }
    }

    /// Files of the library picked together, in the tree's order: a
    /// press with Ctrl adds one or drops it, with Shift takes all from the
    /// one picked to it; with neither, they are let go.
    pub(crate) fn shelf_pick_many(&mut self, id: &ResourceId, ctrl: bool, shift: bool) {
        if !ctrl && !shift {
            self.shelf.many.clear();
            return;
        }
        let (rows, _) = self.shelf_rows();
        let order: Vec<ResourceId> = rows
            .iter()
            .filter_map(|row| match row {
                ShelfRow::File { file, .. } => Some(file.id.clone()),
                ShelfRow::Folder { .. } => None,
            })
            .collect();
        if shift {
            let at = |want: &ResourceId| order.iter().position(|id| id == want);
            if let (Some(from), Some(to)) = (self.shelf.pick.as_ref().and_then(at), at(id)) {
                self.shelf.many = order[from.min(to)..=from.max(to)].to_vec();
            }
        } else {
            if self.shelf.many.is_empty()
                && let Some(first) = self.shelf.pick.clone()
            {
                self.shelf.many.push(first);
            }
            match self.shelf.many.iter().position(|picked| picked == id) {
                Some(at) => {
                    self.shelf.many.remove(at);
                }
                None => self.shelf.many.push(id.clone()),
            }
            self.shelf
                .many
                .sort_by_key(|picked| order.iter().position(|id| id == picked));
        }
    }

    /// Enter on a folder of the library opens or closes it.
    pub(crate) fn shelf_enter(&mut self) -> bool {
        let Some(folder) = self.shelf.folder.clone() else {
            return false;
        };
        if !self.shelf.open.remove(&folder) {
            self.shelf.open.insert(folder);
        }
        true
    }

    /// Puts the keyboard on row `to`: a file is looked at, as a click
    /// would; a folder only lights up. The tree scrolls to keep it in
    /// sight.
    fn shelf_go(&mut self, rows: &[ShelfRow], to: usize) -> Task<Message> {
        let looked = match &rows[to] {
            ShelfRow::Folder { key, .. } => {
                self.shelf.folder = Some(key.clone());
                self.shelf.pick = None;
                Task::none()
            }
            ShelfRow::File { file, .. } => {
                self.shelf.folder = None;
                self.searching.search.unpick();
                self.shelf.pick = Some(file.id.clone());
                self.engine.0.preview(file.clone());
                self.preload()
            }
        };
        let along = match rows.len() {
            0 | 1 => 0.0,
            len => to as f32 / (len - 1) as f32,
        };
        Task::batch([
            looked,
            operation::snap_to(
                ROWS,
                scrollable::RelativeOffset {
                    x: None,
                    y: Some(along),
                },
            ),
        ])
    }

    /// The library: what Lantern searches and the steps it always has,
    /// each a small group of its own so one is not taken for the other
    /// and the folders start near the top; then the folders as a tree,
    /// each with the folders inside it and its files, laid out as the
    /// folder they are in is. What is typed in the filter narrows all of
    /// it.
    pub(crate) fn shelf_pane(&self) -> Element<'_, Message> {
        let p = self.palette;
        let keys = self.keys_in_library();
        let (tree, left_out) = self.shelf_rows();
        // A small grey name over each group, and space above it. The
        // folders' is lit while the arrows walk them.
        let group = |words: &'static str, top: f32, lit: bool| {
            container(caption(p, words).color(match lit {
                true => p.primary,
                false => p.on_surface_variant,
            }))
            .padding(Padding::default().top(top).left(8.0).bottom(4.0))
        };
        // Lantern's own: what opens a search, then what adds a step,
        // apart and each under its name. A few to a line, so the folders
        // are in sight under them on a small screen.
        let own = own_matching(self.own_rows(), &self.shelf.filter);
        let any_own = !own.is_empty();
        let (adds, searches): (Vec<Own>, Vec<Own>) = own.into_iter().partition(Own::adds);
        let mut rows = column![].spacing(2);
        let mut top = 2.0;
        for (words, group_rows) in [(SEARCHES, searches), (ADDS, adds)] {
            if group_rows.is_empty() {
                continue;
            }
            rows = rows.push(group(words, top, false));
            rows = rows.push(
                container(
                    iced::widget::Row::with_children(
                        group_rows.into_iter().map(|own| self.own_chip(own)),
                    )
                    .spacing(4)
                    .wrap()
                    .vertical_spacing(4),
                )
                .padding([0, 8]),
            );
            top = 10.0;
        }
        let folders_top = if any_own { 14.0 } else { 6.0 };
        let folders = group("YOUR FOLDERS", folders_top, keys).width(Fill);
        if self.shelf.folders.is_empty() {
            rows = rows.push(folders);
            rows = rows.push(
                container(
                    column![
                        text("No media folders yet. Add one, and its pictures, videos and sounds show here to drag into the plan.")
                            .size(BODY)
                            .color(p.on_surface_variant),
                        pill(
                            p,
                            "Add a folder in Settings",
                            Tone::Selected,
                            look::PILL_SMALL,
                            Some(Message::Key {
                                op: crate::keys::Op::Settings,
                                waits: crate::keys::Waits::No,
                            }),
                        ),
                    ]
                    .spacing(10),
                )
                .padding([4, 8]),
            );
        } else {
            // Laid over the heading, centred on its words: the heading is
            // no taller for it.
            let switch = container(self.layout_switch(here(&tree, self.shelf_at().as_ref())))
                .align_right(Fill)
                .center_y(Fill)
                .padding(Padding::default().top(folders_top - 4.0).right(8.0));
            rows = rows.push(stack![folders, switch]);
        }
        // A file the plan shows, whole or a page of it, says so.
        let plan = self.engine.0.plan();
        let planned: HashSet<&Path> = plan
            .steps()
            .iter()
            .filter_map(|step| match &step.action {
                Action::Show { resource } => match &resource.location {
                    Location::File(path) => Some(path.as_path()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        // A row of the tree: a folder with how many files are under it,
        // or a file as a plan step's row is, its picture with its size, its
        // name, and one quiet line of what it is.
        let tree_row = |row: &ShelfRow| -> Element<'_, Message> {
            let indent = Padding::default()
                .left(8.0 + 18.0 * row.depth() as f32)
                .right(8.0);
            match row {
                ShelfRow::Folder {
                    label,
                    key,
                    path,
                    count,
                    open,
                    ..
                } => {
                    let at = keys && self.shelf.folder.as_ref() == Some(key);
                    let fill = match (at, open) {
                        (true, _) => look::row_fill(p, Tone::Selected),
                        (false, true) => look::pill_colours(p, Tone::Plain).0,
                        (false, false) => Color::TRANSPARENT,
                    };
                    let pressed = button(
                        row![
                            look::icon(Icon::Folder, 16.0, p.on_surface_variant),
                            container(
                                single_line(label.clone())
                                    .size(BODY)
                                    .font(if at { BOLD } else { MEDIUM })
                                    .color(if at { p.primary } else { p.on_surface }),
                            )
                            .width(Fill)
                            .clip(true),
                            text(count.to_string())
                                .size(META)
                                .color(p.on_surface_variant),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .width(Fill)
                    .padding(indent.top(8.0).bottom(8.0))
                    .on_press(row.press())
                    .style(look::row_filled(p, fill));
                    self.held_folder(path, pressed)
                }
                ShelfRow::File { file, note, .. } => {
                    let facts = self.facts(file, note, &planned);
                    let picture =
                        self.near_sight(file, self.row_picture(&facts.thumb(file), PICTURE));
                    let line = row![
                        picture,
                        column![
                            single_line(file.title.clone())
                                .size(BODY)
                                .font(if facts.picked { BOLD } else { MEDIUM })
                                .color(if facts.picked {
                                    p.primary
                                } else {
                                    p.on_surface
                                }),
                            single_line(facts.under).size(META).color(facts.colour),
                        ]
                        .spacing(1),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center);
                    self.held(
                        file,
                        button(container(line).clip(true))
                            .width(Fill)
                            .padding(indent.top(4.0).bottom(4.0))
                            .on_press(row.press())
                            .style(look::ringed(
                                p,
                                facts.keys,
                                look::row(p, picked_tone(facts.picked)),
                            )),
                    )
                }
            }
        };
        let files = tree
            .iter()
            .filter(|row| matches!(row, ShelfRow::File { .. }))
            .count();
        // The rows in their order; the files right in a folder side by
        // side where its library folder is laid out so.
        let mut library = None;
        let mut at = 0;
        while at < tree.len() {
            if let ShelfRow::Folder { depth: 0, key, .. } = &tree[at] {
                library = Some(key.as_str());
            }
            let layout = library.map_or(Layout::List, |folder| self.shelf.layouts.of(folder));
            let run = tree[at..]
                .iter()
                .take_while(|row| matches!(row, ShelfRow::File { .. }))
                .count();
            let tiles = || self.tiles(&tree, at..at + run, &planned);
            let (drawn, next) = match (layout, run) {
                (Layout::List, _) | (_, 0) => (
                    track::seen(Key::Shelf(at), &self.rail.places, tree_row(&tree[at])),
                    at + 1,
                ),
                (Layout::Grid, _) => (self.grid(tiles(), tree[at].depth()), at + run),
                (Layout::Shapes, _) => (self.shapes(tiles(), tree[at].depth()), at + run),
            };
            rows = rows.push(drawn);
            at = next;
        }
        if !self.shelf.filter.trim().is_empty()
            && files == 0
            && !any_own
            && !self.shelf.folders.is_empty()
        {
            rows = rows.push(
                container(
                    text(format!(
                        "Nothing in the library has “{}”.",
                        self.shelf.filter.trim()
                    ))
                    .size(BODY)
                    .color(p.on_surface_variant),
                )
                .padding([4, 8]),
            );
        }
        if left_out > 0 {
            rows = rows.push(
                container(
                    text(format!("and {left_out} more: type above to narrow it"))
                        .size(META)
                        .color(p.on_surface_variant),
                )
                .padding([4, 8]),
            );
        }
        let rows = rows.padding(Padding::default().bottom(SCROLL_FOOT));
        let rows = scrolling(track::seen(Key::ShelfRows, &self.rail.places, rows))
            .id(ROWS)
            .on_scroll(|seen| Message::Shelf(ShelfMsg::Scrolled(seen.absolute_offset().y)));
        column![
            track::seen(Key::ShelfView, &self.rail.places, rows),
            Space::new().height(4)
        ]
        .spacing(8)
        .width(Fill)
        .height(Fill)
        .into()
    }

    /// The folder of the library that the layout switch is for (see
    /// [`here`]).
    pub(crate) fn shelf_here(&self) -> Option<String> {
        let (rows, _) = self.shelf_rows();
        here(&rows, self.shelf_at().as_ref())
    }

    /// The three small icons on the folders' heading that lay out
    /// `folder`, the one in use lit in the next tint; dim, and pressing
    /// them does nothing, while no folder is open.
    fn layout_switch(&self, folder: Option<String>) -> Element<'_, Message> {
        let p = self.palette;
        let lit = folder
            .as_deref()
            .map(|folder| self.shelf.layouts.of(folder));
        row(Layout::ALL.map(|layout| {
            let on = lit == Some(layout);
            let ink = match (on, &folder) {
                (true, _) => p.primary,
                (false, Some(_)) => p.outline,
                (false, None) => Palette::tint(p.outline, 0.38),
            };
            let tone = picked_tone(on);
            let pressed = button(
                container(look::icon(layout.icon(), 13.0, ink))
                    .center_x(Fill)
                    .center_y(Fill),
            )
            .width(22)
            .height(20)
            .padding(0)
            .on_press_maybe(
                folder
                    .as_ref()
                    .map(|_| Message::Shelf(ShelfMsg::Layout(layout))),
            )
            .style(move |theme, status| {
                let mut style = look::row(p, tone)(theme, status);
                style.border.radius = look::THUMB_RADIUS.into();
                style
            });
            let about = match &folder {
                Some(folder) => layout.about(folder),
                None => "Open a folder to choose how it shows".to_string(),
            };
            hinted(p, pressed, about, tooltip::Position::Bottom)
        }))
        .spacing(2)
        .into()
    }

    /// What `file`, at `note` in its folder, says of itself.
    fn facts(&self, file: &Resource, note: &str, planned: &HashSet<&Path>) -> Facts {
        let picked =
            self.shelf.pick.as_ref() == Some(&file.id) || self.shelf.many.contains(&file.id);
        let known = self
            .shelf
            .seen
            .contains(&file.id)
            .then(|| self.known_of(file));
        let in_plan = matches!(
            &file.location,
            Location::File(path) if planned.contains(path.as_path())
        );
        let p = self.palette;
        // That it would look soft on the stage's screen is the ⚠ on its
        // picture: the line stays what it is.
        let (under, colour) = match in_plan {
            true => ("○ in the plan".to_string(), p.primary),
            false => (
                Some(note)
                    .filter(|note| !note.is_empty())
                    .into_iter()
                    .chain(kind_word(file))
                    .collect::<Vec<_>>()
                    .join(" · "),
                p.on_surface_variant,
            ),
        };
        Facts {
            picked,
            keys: self.shelf.pick.as_ref() == Some(&file.id),
            known,
            in_plan,
            under,
            colour,
        }
    }

    /// `picture` of `file`. Its picture and its length are asked for only
    /// once it comes near sight: an open folder of six hundred files asks
    /// for none of those far out of it.
    fn near_sight<'a>(
        &self,
        file: &Resource,
        picture: Element<'a, Message>,
    ) -> Element<'a, Message> {
        if self.shelf.seen.contains(&file.id) {
            return picture;
        }
        let id = file.id.clone();
        sensor(picture)
            .key(file.id.clone())
            .anticipate(SIGHT)
            .on_show(move |_| Message::Shelf(ShelfMsg::Seen(id.clone())))
            .into()
    }

    /// `file`, `pressed`: pulled, it is carried into the plan, and the
    /// pointer says it can be.
    fn held<'a>(
        &self,
        file: &Resource,
        pressed: button::Button<'a, Message>,
    ) -> Element<'a, Message> {
        mouse_area(pressed)
            .on_enter(Message::Shelf(ShelfMsg::Hover(Grip::File(file.id.clone()))))
            .on_exit(Message::Shelf(ShelfMsg::Left(Grip::File(file.id.clone()))))
            .interaction(iced::mouse::Interaction::Grab)
            .into()
    }

    /// The row of `folder`, `pressed`: let go where it went down it
    /// opens or closes, and pulled it is carried into the plan, to be a
    /// section of its own. The pointer says it can be while the plan can
    /// change.
    fn held_folder<'a>(
        &self,
        folder: &FolderPath,
        pressed: button::Button<'a, Message>,
    ) -> Element<'a, Message> {
        let held = mouse_area(pressed)
            .on_enter(Message::Shelf(ShelfMsg::Hover(Grip::Folder(
                folder.clone(),
            ))))
            .on_exit(Message::Shelf(ShelfMsg::Left(Grip::Folder(folder.clone()))));
        match self.can_edit() {
            true => held.interaction(iced::mouse::Interaction::Grab).into(),
            false => held.into(),
        }
    }

    /// The files at `run` of `tree`, as tiles.
    fn tiles(
        &self,
        tree: &[ShelfRow],
        run: std::ops::Range<usize>,
        planned: &HashSet<&Path>,
    ) -> Vec<Tile> {
        run.filter_map(|at| match &tree[at] {
            ShelfRow::File { file, note, .. } => Some(Tile {
                at,
                file: file.clone(),
                facts: self.facts(file, note, planned),
            }),
            ShelfRow::Folder { .. } => None,
        })
        .collect()
    }

    /// `tiles` `depth` folders in, as a grid: [`gallery::COLUMNS`] even
    /// 16:9 tiles to a row as wide as the library, each with its name and
    /// its line under its picture.
    fn grid(&self, tiles: Vec<Tile>, depth: usize) -> Element<'_, Message> {
        let p = self.palette;
        let grid = responsive(move |room| {
            let columns = gallery::COLUMNS as f32;
            let wide = (room.width - GRID_GAP * (columns - 1.0)) / columns;
            let lines = tiles.chunks(gallery::COLUMNS).map(|line| {
                row(line.iter().map(|tile| {
                    let Tile { at, file, facts } = tile;
                    let picture = self.row_picture(&facts.thumb(file), wide - 2.0 * TILE_ROOM);
                    let words = column![
                        single_line(file.title.clone())
                            .size(BODY)
                            .font(if facts.picked { BOLD } else { MEDIUM })
                            .color(if facts.picked {
                                p.primary
                            } else {
                                p.on_surface
                            }),
                        single_line(facts.under.clone())
                            .size(META)
                            .color(facts.colour),
                    ]
                    .spacing(1);
                    let pressed = button(
                        container(column![self.near_sight(file, picture), words].spacing(4))
                            .clip(true),
                    )
                    .width(wide)
                    .padding(TILE_ROOM)
                    .on_press(Message::Pointer(PointerMsg::Click(Clicked::Shelf(
                        file.id.clone(),
                    ))))
                    .style(look::ringed(
                        p,
                        facts.keys,
                        look::row(p, picked_tone(facts.picked)),
                    ));
                    track::seen(Key::Shelf(*at), &self.rail.places, self.held(file, pressed))
                }))
                .spacing(GRID_GAP)
                .into()
            });
            column(lines).spacing(GRID_GAP).into()
        })
        .height(Length::Shrink);
        // Each picture where a row's would be: the tiles' fills reach
        // round them.
        container(grid)
            .padding(
                Padding::default()
                    .left(8.0 + 18.0 * depth as f32 - TILE_ROOM)
                    .right(8.0 - TILE_ROOM),
            )
            .into()
    }

    /// `tiles` `depth` folders in, at their own shapes: rows as wide as
    /// the library, packed edge to edge, about [`gallery::ROW`] tall. A
    /// file's shape is its picture's, once that is made; 16:9 till then.
    fn shapes(&self, tiles: Vec<Tile>, depth: usize) -> Element<'_, Message> {
        let p = self.palette;
        let shapes = responsive(move |room| {
            let shapes: Vec<f32> = tiles
                .iter()
                .map(|Tile { file, facts, .. }| {
                    facts
                        .known
                        .and_then(|_| self.thumbs.whole(file))
                        // A sliver too thin to press is cut to a quarter.
                        .map_or(16.0 / 9.0, |(_, shape)| shape.clamp(0.25, 4.0))
                })
                .collect();
            let lines = gallery::pack(&shapes, room.width, gallery::ROW, SHAPES_GAP)
                .into_iter()
                .map(|line| {
                    row(line.tiles.map(|n| {
                        let Tile { at, file, facts } = &tiles[n];
                        let size = (shapes[n] * line.height, line.height);
                        let picture =
                            self.tile_picture(&facts.thumb(file), size, &file.title, facts.in_plan);
                        let hovered = matches!(
                            &self.shelf.hover,
                            Some(Grip::File(id)) if *id == file.id
                        );
                        let ring = match (facts.picked, hovered) {
                            (true, _) => Some(p.primary),
                            (false, true) => Some(Palette::tint(p.on_surface, 0.5)),
                            (false, false) => None,
                        };
                        let picture = match ring {
                            Some(ring) => stack![
                                picture,
                                container(Space::new())
                                    .width(Fill)
                                    .height(Fill)
                                    .style(move |_| container::Style {
                                        border: iced::Border {
                                            color: ring,
                                            width: 2.0,
                                            radius: look::THUMB_RADIUS.into(),
                                        },
                                        ..container::Style::default()
                                    }),
                            ]
                            .into(),
                            None => picture,
                        };
                        let pressed = button(self.near_sight(file, picture))
                            .width(size.0)
                            .height(size.1)
                            .padding(0)
                            .on_press(Message::Pointer(PointerMsg::Click(Clicked::Shelf(
                                file.id.clone(),
                            ))))
                            .style(|_, _| button::Style::default());
                        track::seen(Key::Shelf(*at), &self.rail.places, self.held(file, pressed))
                    }))
                    .spacing(SHAPES_GAP)
                    .into()
                });
            column(lines).spacing(SHAPES_GAP).into()
        })
        .height(Length::Shrink);
        container(shapes)
            .padding(
                Padding::default()
                    .left(8.0 + 18.0 * depth as f32)
                    .right(8.0),
            )
            .into()
    }
}

/// `files` by the library folder each is in, the folders in the order
/// a tree reads ([`folder_order`]): what the tree is made of. A file
/// that says no folder ([`folder_of`]) is in none of them.
fn by_folder(files: impl IntoIterator<Item = Arc<Resource>>) -> Vec<Folder> {
    let mut folders: Vec<Folder> = Vec::new();
    for file in files {
        let Some(at) = folder_of(&file) else {
            continue;
        };
        match folders.iter_mut().find(|folder| folder.label == at.root) {
            Some(folder) => folder.files.push(file),
            None => folders.push(Folder {
                label: at.root,
                files: vec![file],
            }),
        }
    }
    folders.sort_by(|a, b| folder_order(&a.root(), &b.root()));
    folders
}

/// A row or tile picked, or a switch lit, is in the next tint.
fn picked_tone(picked: bool) -> Tone {
    match picked {
        true => Tone::Selected,
        false => Tone::Plain,
    }
}

impl App {
    /// The library's find box, over the library and the other lenses, in
    /// a panel `wide`: what is typed in it filters the library, which it
    /// brings back. Its whole hint only where it fits beside the lenses:
    /// a panel as wide as the library is at a laptop's width.
    pub(crate) fn find_box(&self, wide: f32) -> Element<'_, Message> {
        let p = self.palette;
        let hint = match wide >= 260.0 {
            true => "Find something to add…",
            false => "Find something…",
        };
        iced::widget::stack![
            crate::ui::typing::keeps_its_keys(
                !self.shelf.filter.is_empty(),
                text_input(hint, &self.shelf.filter)
                    .id(FILTER)
                    .on_input(|typed| Message::Shelf(ShelfMsg::Filter(typed)))
                    .size(META)
                    .padding(Padding::from([8, 12]).left(36.0))
                    .style(look::find(p)),
            ),
            container(look::icon(Icon::Search, 15.0, p.on_surface_variant))
                .padding(Padding::default().left(13.0))
                .center_y(Fill),
        ]
        .into()
    }

    /// The library's own: Lantern's sources the searcher has, then a
    /// live slot and a black screen.
    pub(crate) fn own_rows(&self) -> Vec<Own> {
        let mut rows = own_sources(&self.engine.0.searcher().bangs());
        rows.extend(own_steps());
        rows
    }

    /// What a press on the library's row named `name` does, as a hand's
    /// would: its own group's first, then the tree's rows in sight.
    pub(crate) fn library_press(&self, name: &str) -> Option<Message> {
        let own = self
            .own_rows()
            .into_iter()
            .find(|own| own.name.eq_ignore_ascii_case(name))
            .map(|own| own.press(self.selected));
        own.or_else(|| {
            let (tree, _) = self.shelf_rows();
            tree.iter()
                .find(|row| row.name().eq_ignore_ascii_case(name))
                .map(ShelfRow::press)
        })
    }

    /// One of the library's own, small: its picture and its name. One
    /// that adds a step at a press says so with a + before it, and can
    /// be pulled into the plan; one that opens a box to write in has no
    /// +, and … after its name as a menu's would, as it can't be pulled;
    /// one that searches has its picture alone. What answers a search is
    /// in its tip.
    fn own_chip(&self, own: Own) -> Element<'_, Message> {
        let p = self.palette;
        let can = match own.does {
            Does::Search(_) => true,
            Does::Add(_) | Does::Write => self.can_edit(),
        };
        // A step's row can be pulled into the plan as well as pressed: its
        // click goes by the shelf, which knows whether it was pulled.
        let press = can.then(|| match own.does {
            Does::Search(_) | Does::Write => own.press(self.selected),
            Does::Add(new) => Message::Shelf(ShelfMsg::Add(new)),
        });
        let mut line = row![].spacing(5).align_y(Alignment::Center);
        if matches!(own.does, Does::Add(_)) {
            line = line.push(look::icon(Icon::Plus, 12.0, p.on_surface_variant));
        }
        let name = match own.does {
            Does::Write => format!("{}…", own.name),
            Does::Search(_) | Does::Add(_) => own.name.to_string(),
        };
        let line = line.push(look::icon(own.icon, 14.0, p.primary)).push(
            text(name)
                .size(META)
                .font(MEDIUM)
                .wrapping(iced::widget::text::Wrapping::None),
        );
        let pressed = button(line)
            .padding([5, 9])
            .on_press_maybe(press)
            .style(look::pill(p, Tone::Plain));
        let about = match &own.does {
            Does::Search(_) => format!("Opens the search on {}", own.about),
            Does::Add(_) => format!("{}. Press it, or pull it into the plan", own.about),
            Does::Write => format!(
                "{}. Press it to write: it can't be pulled into the plan",
                own.about
            ),
        };
        let tipped = hinted(p, pressed, about, tooltip::Position::Bottom);
        let Does::Add(new) = own.does else {
            return tipped;
        };
        let held = mouse_area(tipped)
            .on_enter(Message::Shelf(ShelfMsg::Hover(Grip::New(new))))
            .on_exit(Message::Shelf(ShelfMsg::Left(Grip::New(new))));
        match can {
            true => held.interaction(iced::mouse::Interaction::Grab).into(),
            false => held.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use lantern_engine::{
        Action, Bang, FolderPath, Kind, Location, Resource, ResourceId, SourceId,
    };

    use super::{
        Go, Grip, Layout, Layouts, ShelfAt, ShelfRow, ShelfState, by_folder, folder_key, folder_of,
        held_icon, here, own_matching, own_sources, own_steps,
    };
    use crate::Message;
    use crate::library::search::SearchMsg;
    use crate::plan::drag::{Carry, DragPayload, DragSource};
    use crate::plan::edit::NewStep;

    fn file(title: &str) -> Arc<Resource> {
        let source = SourceId::new("test").unwrap();
        Arc::new(Resource::new(
            ResourceId::new(&source, title),
            title,
            Kind::Image,
            Location::Url(title.into()),
        ))
    }

    #[test]
    fn files_let_go_are_each_shown_in_their_order() {
        let plan = lantern_engine::Plan::new("Sunday");
        let carried = DragPayload::Resources(vec![file("Psalm 23"), file("Amazing Grace")]);
        let steps = carried.steps();
        let titles: Vec<_> = steps.iter().map(|step| step.label.as_str()).collect();
        assert_eq!(titles, ["Psalm 23", "Amazing Grace"]);
        assert!(
            matches!(&steps[1].action, Action::Show { resource } if resource.title == "Amazing Grace")
        );
        assert_eq!(carried.title(&plan), "Psalm 23");
        assert_eq!(carried.rows(), 2);
        assert_eq!(held_icon(&carried), crate::ui::look::Icon::Image);
    }

    #[test]
    fn a_step_the_library_always_has_lets_go_as_that_step() {
        let plan = lantern_engine::Plan::new("Sunday");
        let carried = DragPayload::NewStep(NewStep::BlackScreen);
        let steps = carried.steps();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].label, "Black screen");
        assert!(matches!(steps[0].action, Action::Blank));
        assert_eq!(carried.title(&plan), "Black screen");
        assert!(carried.sound().is_none(), "no sound to play with a step");

        let live = DragPayload::NewStep(NewStep::LiveSlot);
        assert!(matches!(live.steps()[0].action, Action::Live { .. }));
    }

    #[test]
    fn the_library_lists_lantern_s_sources_there_are_in_its_order() {
        let bang = |bang: &str, sources: &[&str]| Bang {
            bang: bang.into(),
            sources: sources.iter().map(|source| source.to_string()).collect(),
            on_request: false,
        };
        // As the searcher gives them, by bang, a folder's own among them.
        let bangs = [
            bang("b", &["RV1909", "KJV"]),
            bang("f", &["Local folders"]),
            bang("gi", &["Images (Brave)"]),
            bang("h", &["Hymns"]),
            bang("t", &["Time"]),
            bang("x", &["Text"]),
            bang("yt", &["YouTube"]),
        ];
        let rows = own_sources(&bangs);
        let names: Vec<&str> = rows.iter().map(|own| own.name).collect();
        assert_eq!(names, ["Bible", "YouTube", "Web images", "Text", "Time"]);
        assert_eq!(
            rows[2].icon,
            crate::ui::look::Icon::Web,
            "from the web, not this computer's pictures"
        );
        assert_eq!(rows[0].detail, "RV1909, KJV", "a Bible says which");
        assert!(
            rows[1..].iter().all(|own| own.detail.is_empty()),
            "the others are named for what they are"
        );
        assert!(
            matches!(rows[0].press(None), Message::Search(SearchMsg::Bang(b)) if b == "b"),
            "it opens the search on its bang"
        );
        let without_a_bible = own_sources(&bangs[1..]);
        assert!(without_a_bible.iter().all(|own| own.name != "Bible"));
    }

    #[test]
    fn the_filter_narrows_lantern_s_own_as_it_does_the_folders() {
        let bang = |bang: &str, sources: &[&str]| Bang {
            bang: bang.into(),
            sources: sources.iter().map(|source| source.to_string()).collect(),
            on_request: false,
        };
        let own = || {
            let mut rows = own_sources(&[
                bang("b", &["RV1909", "KJV"]),
                bang("gi", &["Images (Brave)"]),
                bang("t", &["Time"]),
                bang("x", &["Text"]),
                bang("yt", &["YouTube"]),
            ]);
            rows.extend(own_steps());
            rows
        };
        let left = |filter: &str| -> Vec<&'static str> {
            own_matching(own(), filter)
                .iter()
                .map(|own| own.name)
                .collect()
        };
        assert_eq!(
            left("  "),
            [
                "Bible",
                "YouTube",
                "Web images",
                "Text",
                "Time",
                "Live",
                "Black screen",
                "Text slide"
            ],
            "nothing typed, all of them"
        );
        // Typed for a folder's file, none of Lantern's own is above what
        // the folders have of it.
        assert!(left("himno 245").is_empty());
        assert_eq!(left("WEB"), ["Web images"], "whatever its case");
        assert_eq!(left("ima"), ["Web images"]);
        assert_eq!(left("kjv"), ["Bible"], "by what answers it");
        assert_eq!(left("!yt"), ["YouTube"], "by its bang");
        assert_eq!(left("black"), ["Black screen"]);
        assert_eq!(
            left("t"),
            ["YouTube", "Text", "Time", "Text slide"],
            "a bang or a name"
        );
        assert_eq!(left("slide"), ["Text slide"]);
        // What adds a step is told from what opens a search.
        let (adds, searches): (Vec<_>, Vec<_>) = own().into_iter().partition(|own| own.adds());
        let names = |rows: &[super::Own]| rows.iter().map(|own| own.name).collect::<Vec<_>>();
        assert_eq!(names(&adds), ["Live", "Black screen", "Text slide"]);
        // A text slide opens its box after the selected step; it is
        // written there, not carried.
        let text = own_steps().into_iter().last().unwrap();
        assert!(matches!(
            text.press(None),
            Message::Popover(crate::popover::PopoverMsg::OpenText(
                crate::popover::TextGoes::NewAfter(None)
            ))
        ));
        assert_eq!(
            names(&searches),
            ["Bible", "YouTube", "Web images", "Text", "Time"]
        );
    }

    #[test]
    fn the_layout_switch_is_for_the_open_folder_in_use() {
        let folder = |key: &str, depth: usize, open: bool| ShelfRow::Folder {
            label: key.rsplit('/').next().unwrap_or(key).to_string(),
            key: key.to_string(),
            path: {
                let mut names = key.split('/');
                FolderPath::new(names.next().unwrap_or(key)).join(names)
            },
            count: 1,
            depth,
            open,
        };
        let item = |title: &str, depth: usize| ShelfRow::File {
            file: file(title),
            depth,
            note: String::new(),
        };
        let rows = [
            folder("Hymns", 0, true),
            folder("Hymns/Kids", 1, true),
            item("Jesus loves me", 2),
            item("Amazing Grace", 1),
            folder("Pictures", 0, true),
            item("Easter", 1),
            folder("Videos", 0, false),
        ];
        let on = |title: &str| Some(ShelfAt::File(file(title).id.clone()));
        let in_use = |at: Option<ShelfAt>| here(&rows, at.as_ref());
        assert_eq!(
            in_use(on("Jesus loves me")),
            Some("Hymns".into()),
            "a file deeper in"
        );
        assert_eq!(in_use(on("Easter")), Some("Pictures".into()));
        assert_eq!(
            in_use(Some(ShelfAt::Folder("Hymns/Kids".into()))),
            Some("Hymns".into()),
            "a folder inside one"
        );
        assert_eq!(
            in_use(None),
            Some("Pictures".into()),
            "with nothing picked, the last one open"
        );
        assert_eq!(
            in_use(Some(ShelfAt::Folder("Videos".into()))),
            Some("Pictures".into()),
            "a closed folder has nothing to lay out"
        );
        assert_eq!(here(&rows[6..], None), None, "every folder is closed");
    }

    #[test]
    fn each_folder_keeps_its_layout_for_the_next_start() {
        let data = tempfile::tempdir().unwrap();
        let mut layouts = Layouts::read(data.path());
        assert_eq!(
            layouts.of("Pictures"),
            Layout::List,
            "a list till given another"
        );
        layouts.set("Pictures", Layout::Shapes).unwrap();
        layouts.set("Hymns", Layout::Grid).unwrap();
        layouts.set("Hymns", Layout::List).unwrap();
        let again = Layouts::read(data.path());
        assert_eq!(
            (again.of("Pictures"), again.of("Hymns")),
            (Layout::Shapes, Layout::List)
        );
        std::fs::write(
            data.path().join("library-layouts"),
            "Pictures\tgrid\nnonsense\nVideos\ttiles\n",
        )
        .unwrap();
        let read = Layouts::read(data.path());
        assert_eq!(
            (read.of("Pictures"), read.of("Videos")),
            (Layout::Grid, Layout::List),
            "a line that can't be read is left out"
        );
    }

    #[test]
    fn the_arrows_go_round_and_home_and_end_go_to_the_ends() {
        assert_eq!(Go::Next.from(None, 3), Some(0));
        assert_eq!(Go::Prev.from(None, 3), Some(2));
        assert_eq!(Go::Next.from(Some(2), 3), Some(0), "round to the top");
        assert_eq!(Go::Prev.from(Some(0), 3), Some(2), "round to the end");
        assert_eq!(Go::First.from(Some(2), 3), Some(0));
        assert_eq!(Go::Last.from(Some(0), 3), Some(2));
        assert_eq!(Go::Last.from(None, 0), None, "nothing to be on");
    }

    #[test]
    fn a_folder_clicked_opens_or_closes_and_takes_the_arrows() {
        let data = tempfile::tempdir().unwrap();
        let mut shelf = ShelfState::new(Layouts::read(data.path()));
        shelf.pick = Some(file("a.jpg").id.clone());
        shelf.fold("Hymns".into());
        assert!(shelf.open.contains("Hymns"), "a closed folder opens");
        assert_eq!(shelf.folder.as_deref(), Some("Hymns"));
        assert_eq!(
            shelf.pick, None,
            "the keyboard leaves the file for the folder"
        );
        assert!(shelf.in_library, "the arrows are the library's");
        shelf.in_library = false;
        shelf.fold("Hymns".into());
        assert!(!shelf.open.contains("Hymns"), "an open folder closes");
        assert_eq!(shelf.folder.as_deref(), Some("Hymns"));
        assert!(shelf.in_library);
    }

    #[test]
    fn leaving_a_row_keeps_the_hover_the_next_row_took() {
        let data = tempfile::tempdir().unwrap();
        let mut shelf = ShelfState::new(Layouts::read(data.path()));
        let (first, next) = (Grip::New(NewStep::Section), Grip::New(NewStep::BlackScreen));
        shelf.hover = Some(next.clone());
        shelf.left(&first);
        assert_eq!(
            shelf.hover,
            Some(next.clone()),
            "entering the next came first"
        );
        shelf.left(&next);
        assert_eq!(shelf.hover, None);
    }

    /// A library with nothing in it, kept nowhere.
    fn empty_shelf() -> ShelfState {
        let data = tempfile::tempdir().unwrap();
        ShelfState::new(Layouts::read(data.path()))
    }

    /// `payload` pressed on, pulled as far as `pulled` from where it went
    /// down: what the hand holds.
    fn holding(shelf: &mut ShelfState, payload: DragPayload, pulled: f32) -> Option<Carry> {
        let plan = lantern_engine::Plan::new("Sunday");
        let mut held = Carry::new(payload, DragSource::Library, &plan);
        held.to(iced::Point::new(40.0, 300.0));
        held.to(iced::Point::new(40.0 + pulled, 300.0));
        shelf.press();
        Some(held)
    }

    /// A press on Black screen, pulled as far as `pulled`.
    fn pressed(shelf: &mut ShelfState, pulled: f32) -> Option<Carry> {
        holding(shelf, DragPayload::NewStep(NewStep::BlackScreen), pulled)
    }

    #[test]
    fn a_press_let_go_before_its_slop_is_a_click() {
        let mut shelf = empty_shelf();
        // The row's click is told first, then the button's coming up.
        let held = pressed(&mut shelf, 3.0);
        assert!(shelf.clicked(held.as_ref()), "a shaky click is a click");
        assert!(shelf.let_go(held).is_none(), "and nothing is carried in");
        // Or the other way about.
        let held = pressed(&mut shelf, 0.0);
        assert!(shelf.let_go(held).is_none());
        assert!(shelf.clicked(None));
    }

    #[test]
    fn a_press_pulled_past_its_slop_is_a_carry_and_no_click() {
        let mut shelf = empty_shelf();
        // Let go on its own row, the row tells a click: first the click,
        // then the button's coming up.
        let held = pressed(&mut shelf, 20.0);
        assert!(!shelf.clicked(held.as_ref()), "it was pulled");
        assert!(shelf.let_go(held).is_some(), "and is let go as carried");
        // Or the button's coming up first, then the click.
        let held = pressed(&mut shelf, 20.0);
        assert!(shelf.let_go(held).is_some());
        assert!(!shelf.clicked(None), "still no click");
        // Each click is asked about once: the next is one again.
        assert!(shelf.clicked(None));
    }

    #[test]
    fn the_press_after_a_carry_is_a_click_again() {
        let mut shelf = empty_shelf();
        let held = pressed(&mut shelf, 20.0);
        assert!(!shelf.clicked(held.as_ref()));
        assert!(shelf.let_go(held).is_some());
        // A press anywhere, on the library or off it, starts over.
        shelf.press();
        assert!(shelf.clicked(None));
        let held = pressed(&mut shelf, 20.0);
        assert!(shelf.let_go(held).is_some());
        let held = pressed(&mut shelf, 2.0);
        assert!(shelf.clicked(held.as_ref()));
    }

    /// A file of the library on disk, found in `folder` or, kept before
    /// folders were recorded, saying where it is by `tags` alone.
    fn on_disk(title: &str, folder: Option<FolderPath>, tags: &[&str]) -> Arc<Resource> {
        let source = SourceId::new("local").unwrap();
        let mut found = Resource::new(
            ResourceId::new(&source, title),
            title,
            Kind::Audio,
            Location::File(format!("/media/{title}.mp3").into()),
        );
        found.folder = folder;
        found.tags = tags.iter().map(|tag| tag.to_string()).collect();
        Arc::new(found)
    }

    #[test]
    fn a_file_is_in_the_folder_it_was_found_in_and_by_its_tags_only_without_one() {
        let hymns = FolderPath::new("Música").child("Himnos");
        // Found in a folder: that one, whatever its tags say.
        let found = on_disk("Himno 4", Some(hymns.clone()), &["Other", "Words"]);
        assert_eq!(folder_of(&found), Some(hymns.clone()));
        // Kept before folders were recorded: its tags, the label first.
        let old = on_disk("Himno 5", None, &["Música", "Himnos"]);
        assert_eq!(folder_of(&old), Some(hymns.clone()));
        let loose = on_disk("Intro", None, &["Música"]);
        assert_eq!(folder_of(&loose), Some(FolderPath::new("Música")));
        assert_eq!(folder_of(&on_disk("Nowhere", None, &[])), None);
        assert_eq!(folder_key(&hymns), "Música/Himnos", "what opens it");
        assert_eq!(folder_key(&FolderPath::new("Música")), "Música");
    }

    #[test]
    fn the_tree_groups_files_by_their_folder_in_the_order_a_tree_reads() {
        let music = FolderPath::new("Música");
        let hymns = music.clone().child("Himnos");
        let kids = hymns.clone().child("Niños");
        let folders = by_folder([
            on_disk("Bienvenida", Some(FolderPath::new("videos")), &[]),
            on_disk("Himno 40", Some(hymns.clone()), &[]),
            on_disk("Intro", Some(music.clone()), &[]),
            on_disk("Cristo me ama", Some(kids.clone()), &[]),
            // One kept before folders were recorded, in the same folder.
            on_disk("Himno 4", None, &["Música", "Himnos"]),
            on_disk("Aviso", Some(FolderPath::new("Anuncios")), &[]),
            on_disk("In no folder", None, &[]),
        ]);
        let labels: Vec<&str> = folders.iter().map(|folder| folder.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Anuncios", "Música", "videos"],
            "whatever their case and accents; a file in no folder is in none"
        );
        let titles = |files: Vec<Arc<Resource>>| -> Vec<String> {
            files.iter().map(|file| file.title.clone()).collect()
        };
        let musica = &folders[1];
        assert_eq!(musica.files.len(), 4);
        // As its rows are: the folders inside it, each before those
        // inside it, then the files right in it.
        assert_eq!(
            titles(musica.under(&music)),
            ["Himno 40", "Himno 4", "Cristo me ama", "Intro"]
        );
        assert_eq!(
            titles(musica.under(&hymns)),
            ["Himno 40", "Himno 4", "Cristo me ama"]
        );
        assert_eq!(titles(musica.under(&kids)), ["Cristo me ama"]);
        assert!(musica.under(&FolderPath::new("videos")).is_empty());
    }

    #[test]
    fn a_folder_held_says_its_name_and_how_many_files_come_with_it() {
        let plan = lantern_engine::Plan::new("Sunday");
        let folder = FolderPath::new("Música").child("Sem-Consagración");
        let items: Vec<Arc<Resource>> = (1..=7).map(|n| file(&format!("Himno {n}"))).collect();
        let carried = DragPayload::Folder { folder, items };
        assert_eq!(carried.title(&plan), "Sem-Consagración (7)");
        assert_eq!(held_icon(&carried), crate::ui::look::Icon::Folder);
        assert!(carried.sound().is_none(), "no one sound to play");
        assert_eq!(carried.rows(), 8, "its heading and its files");
        // Its files, each in its order; the heading is the section the
        // command puts them in.
        let steps = carried.steps();
        assert_eq!(steps.len(), 7);
        assert!(
            matches!(&steps[6].action, Action::Show { resource } if resource.title == "Himno 7"),
            "then each file, in its order"
        );
    }

    #[test]
    fn a_folder_pressed_is_a_click_until_it_is_pulled_past_its_slop() {
        let mut shelf = empty_shelf();
        let folder = || DragPayload::Folder {
            folder: FolderPath::new("Hymns"),
            items: vec![file("Psalm 23")],
        };
        // Let go where it went down: its row's click, and it opens.
        let held = holding(&mut shelf, folder(), 2.0);
        assert!(shelf.clicked(held.as_ref()));
        shelf.fold("Hymns".into());
        assert!(shelf.let_go(held).is_none(), "nothing is carried in");
        assert!(shelf.open.contains("Hymns"));
        // Pulled: carried, and no click to close it again.
        let held = holding(&mut shelf, folder(), 30.0);
        assert!(!shelf.clicked(held.as_ref()), "it was pulled");
        let carried = shelf.let_go(held).expect("it is carried");
        assert!(matches!(carried.payload, DragPayload::Folder { .. }));
        assert!(shelf.open.contains("Hymns"), "still open");
    }
}
