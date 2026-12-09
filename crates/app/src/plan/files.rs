//! Plan files: the folder plans are saved in, which file the open plan
//! belongs to, and whether it has changes that aren't on disk.
//!
//! Plans live in `plans/` under [`config::xdg_dir`](crate::config::xdg_dir)
//! for `XDG_DATA_HOME` (`~/.local/share/lantern`), named after their title.
//! `last-plan` next to it holds the path of the plan last opened or saved,
//! which the app reopens at startup.
//!
//! The open plan is saved as it is edited: a moment after a change
//! ([`SAVE_AFTER`]), before another plan takes its place, and when Lantern
//! closes ([`Plans::keep`], [`Plans::flush`]). A new plan gets its file
//! once it is anything but blank. Opening a plan writes nothing, and
//! neither does reopening it at startup; whether the open plan has changes
//! that aren't on disk is the engine's to say ([`Engine::plan_is_dirty`]).
//! Only a write that fails leaves changes unsaved: Save shows then, and
//! replacing the plan asks before they're lost. A file changed or removed
//! outside Lantern since it was read or written is never overwritten by
//! itself: that write fails, and Save (or Try again) replaces it.
//!
//! A plan saved before it had a name is in a file named after the default
//! title (`untitled.json`); named later, its file takes the new name. A
//! file named any other way keeps its name.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use lantern_engine::{Engine, Plan};

/// The open plan's file and the plans around it: the list and its pick,
/// an import or export under way, a delete asked once, and the files the
/// plan opened into pages that changed.
pub(crate) struct PlanFilesState {
    pub(crate) plans: Plans,
    /// The saved plan the arrows are on in the list of plans, for Enter.
    pub(crate) list_pick: Option<PathBuf>,
    /// "Import a plan" is open in the list of plans: the path typed, and
    /// the exported plans found lying about.
    pub(crate) importing: Option<(String, Vec<PathBuf>)>,
    /// An export or import is copying files.
    pub(crate) copying: bool,
    /// Delete was pressed once in the plan's settings: again deletes.
    pub(crate) deleting_plan: bool,
    /// The files the plan opened into pages that changed since: each as
    /// it is now, with its new stamp ([`crate::stage::STAMP`]).
    pub(crate) files_changed: Vec<lantern_engine::Resource>,
    /// The changed file being read again, to take it in.
    pub(crate) taking_in: Option<lantern_engine::ResourceId>,
}

/// What is done to plan files: opening, naming, templates, copies,
/// export and import, delete, and the files the plan opened into pages.
#[derive(Debug, Clone)]
pub(crate) enum PlanFilesMsg {
    /// A saved plan in the open list was clicked.
    Open(PathBuf),
    /// The operator agreed to lose the unsaved plan.
    Discard,
    /// Save the plan's changes first, then go on to what was asked.
    SaveFirst,
    /// Yes, replace the plan that's running.
    Leave,
    /// Start a new plan from the template saved here.
    FromTemplate(PathBuf),
    /// Make the saved plan here a template, or a plan again.
    SetTemplate(PathBuf, bool),
    /// Back to the steps from the name editor, the open list or the question.
    Close,
    EditName,
    Name(String),
    SubmitName,
    /// Open the settings on this plan: its name, look, template, copy, delete.
    Settings,
    /// Makes the open plan a template, or a plan again.
    Template(bool),
    /// Saves the open plan as a copy with its own file, and opens the copy.
    Duplicate,
    /// Writes the open plan and its media to one file to take along.
    Export,
    /// The export finished: where it went, or why it didn't.
    Exported(Result<String, String>),
    /// Opens or closes "Import a plan" in the list of plans.
    ToggleImport,
    /// The path typed for the plan to import.
    ImportPath(String),
    /// Imports the exported plan in this file; `None` for the one typed.
    Import(Option<PathBuf>),
    /// The import finished: the new plan's file, or why there's none.
    Imported(Result<PathBuf, String>),
    /// Deletes the open plan; the first press asks, the second does.
    Delete,
    /// Copies what a step shows, a file outside the media folders, to
    /// where Lantern keeps plans' media, so the plan has it from then on.
    KeepCopy(lantern_engine::StepId),
    /// The copy is made, and where; or why it couldn't be.
    KeptCopy(lantern_engine::StepId, Result<PathBuf, String>),
    /// Time to see whether a file the plan opened into pages changed.
    CheckFiles,
    /// The file with this id, opened into pages, is taken in as it is now.
    TakeIn(lantern_engine::ResourceId),
    /// It was read again: how many pages it has now, or why it can't be.
    TookIn(lantern_engine::ResourceId, Result<usize, String>),
    /// The plan's changes are due to be written, at [`Plans::due`]: the
    /// write is [`Plans::keep`]'s, which runs after every message.
    SaveDue,
}

impl PlanFilesState {
    pub(crate) fn new(plans: Plans) -> Self {
        PlanFilesState {
            plans,
            list_pick: None,
            importing: None,
            copying: false,
            deleting_plan: false,
            files_changed: Vec::new(),
            taking_in: None,
        }
    }
}

/// The data folder: where plans are saved and the last one is remembered.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
    last: PathBuf,
    /// Where the side panes' widths are kept.
    layout: PathBuf,
    /// Where the media of imported plans is kept, a folder each.
    bundles: PathBuf,
    /// Where a running service's place is kept.
    running: PathBuf,
}

/// Where a service is: kept while it runs, so that one cut short by a
/// crash or a restart can be picked up.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Running {
    /// The plan's file.
    pub plan: PathBuf,
    /// The step it is at, and the slide of that step.
    pub step: lantern_engine::StepId,
    pub frame: usize,
}

/// A saved plan, as the open list shows it.
#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub modified: SystemTime,
    /// What the plan is, or why the file can't be read.
    pub summary: Result<Summary, String>,
}

/// A saved plan, as the list shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub title: String,
    /// Its steps, not counting section headings: what the plan's header
    /// counts once it's open.
    pub steps: usize,
    /// It's an order of service to start new plans from.
    pub template: bool,
    /// The plan itself, to tell how long it takes by what has been
    /// measured of its media.
    pub plan: Plan,
}

impl Store {
    pub fn new(data: &Path) -> Store {
        Store {
            dir: data.join("plans"),
            last: data.join("last-plan"),
            layout: data.join("layout"),
            bundles: data.join("bundles"),
            running: data.join("running"),
        }
    }

    /// The folder all of this is kept in.
    pub fn data(&self) -> PathBuf {
        self.layout
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    /// Where a service was, if one was running when Lantern last stopped.
    pub fn running(&self) -> Option<Running> {
        serde_json::from_str(&std::fs::read_to_string(&self.running).ok()?).ok()
    }

    /// Keeps where the service is, or with `None` forgets it: the service
    /// ended.
    pub fn set_running(&self, running: Option<&Running>) -> io::Result<()> {
        match running {
            Some(running) => {
                if let Some(dir) = self.running.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let text = serde_json::to_string(running).map_err(io::Error::other)?;
                std::fs::write(&self.running, text)
            }
            None => match std::fs::remove_file(&self.running) {
                Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
                _ => Ok(()),
            },
        }
    }

    /// The side panes' widths as the operator dragged them, by the name
    /// each pane keeps its width under. One left as it comes isn't there.
    pub fn layout(&self) -> BTreeMap<String, f32> {
        parse_layout(&std::fs::read_to_string(&self.layout).unwrap_or_default())
    }

    /// Keeps the side panes' widths for the next start.
    pub fn set_layout(&self, widths: &BTreeMap<String, f32>) -> io::Result<()> {
        if let Some(dir) = self.layout.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let lines: String = widths
            .iter()
            .map(|(name, width)| format!("{name}={}\n", width.round()))
            .collect();
        std::fs::write(&self.layout, lines)
    }

    /// Every `.json` file in the folder, newest first. A missing folder is empty.
    pub fn list(&self) -> io::Result<Vec<Entry>> {
        let files = match std::fs::read_dir(&self.dir) {
            Ok(files) => files,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err),
        };
        let mut entries = Vec::new();
        for file in files {
            let path = file?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                entries.push(Entry {
                    modified: std::fs::metadata(&path)?.modified()?,
                    summary: Plan::load(&path)
                        .map(|plan| Summary {
                            title: plan.title.clone(),
                            steps: plan.steps().iter().filter(|s| !s.is_section()).count(),
                            template: plan.template,
                            plan,
                        })
                        .map_err(|err| err.to_string()),
                    path,
                });
            }
        }
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.modified));
        Ok(entries)
    }

    /// Where the media of imported plans is kept, a folder each.
    pub fn bundles(&self) -> &Path {
        &self.bundles
    }

    /// Saves `plan`, which came from elsewhere, to a new file of its own.
    /// With a saved plan of the same name already here, it's named apart
    /// ("Domingo (imported)", then "Domingo (imported 2)"), so the two can
    /// be told from each other in the list.
    pub fn adopt(&self, mut plan: Plan) -> io::Result<PathBuf> {
        let taken: Vec<String> = self
            .list()?
            .into_iter()
            .filter_map(|entry| entry.summary.ok())
            .map(|summary| summary.title.to_lowercase())
            .collect();
        let title = plan.title.clone();
        plan.title = (0..)
            .map(|n| match n {
                0 => title.clone(),
                1 => format!("{title} (imported)"),
                n => format!("{title} (imported {n})"),
            })
            .find(|name| !taken.contains(&name.to_lowercase()))
            .expect("some numbered name is free");
        let path = self.free_path(&plan.title);
        self.write(&path, &plan)?;
        Ok(path)
    }

    /// Removes the media of imported plans that no saved plan uses any
    /// more. Done when the app starts, not when a plan is deleted: the
    /// delete can still be taken back, and an import may be copying.
    fn sweep_media(&self) {
        let Ok(folders) = std::fs::read_dir(&self.bundles) else {
            return;
        };
        // A plan that can't be read may still use its media: leave it all.
        let Ok(entries) = self.list() else {
            return;
        };
        let mut used: Vec<PathBuf> = Vec::new();
        for entry in &entries {
            let Ok(plan) = Plan::load(&entry.path) else {
                return;
            };
            used.extend(
                crate::plan::bundle::media(&plan)
                    .iter()
                    .filter_map(|path| path.strip_prefix(&self.bundles).ok()?.components().next())
                    .map(|folder| self.bundles.join(folder)),
            );
        }
        for folder in folders.flatten().map(|entry| entry.path()) {
            if folder.is_dir() && !used.contains(&folder) {
                let _ = std::fs::remove_dir_all(&folder);
            }
        }
    }

    /// Makes the saved plan at `path` a template, or not. Never the open
    /// plan's file: [`Plans::set_template`] sees to that.
    fn set_template(&self, path: &Path, template: bool) -> io::Result<()> {
        let mut plan = Plan::load(path).map_err(io::Error::other)?;
        plan.template = template;
        self.write(path, &plan).map(|_| ())
    }

    /// A file for a new plan with this title that no other plan uses:
    /// `slug.json`, else `slug-2.json`, `slug-3.json`...
    fn free_path(&self, title: &str) -> PathBuf {
        let slug = slug(title);
        (1..)
            .map(|n| self.dir.join(format!("{}.json", numbered(&slug, n))))
            .find(|path| !path.exists())
            .expect("some numbered name is free")
    }

    /// Renames the plan's file at `path`, just written, after `title`
    /// while it is still named after the default title and the plan has
    /// another; returns where the file is now. A file named any other way
    /// keeps its name, and so does one that can't be renamed: the plan is
    /// saved all the same, and the next write tries again.
    ///
    /// Where a file's name came from is told by the name alone, the one
    /// record that outlives a restart: a plan the operator titled
    /// "Untitled 2" keeps `untitled-2.json` while it keeps that title, and
    /// renamed later, its file takes the new name too.
    fn rename_after_title(&self, path: PathBuf, title: &str) -> PathBuf {
        if path.parent() != Some(self.dir.as_path())
            || !named_like(&path, &slug(&Plan::default().title))
            || named_like(&path, &slug(title))
        {
            return path;
        }
        let to = self.free_path(title);
        match std::fs::rename(&path, &to) {
            Ok(()) => to,
            Err(err) => {
                crate::log(format!(
                    "plans: couldn't rename {} after its plan: {err}",
                    path.display()
                ));
                path
            }
        }
    }

    /// Writes beside the file and renames over it, so a crash mid-write
    /// never leaves half a plan. Returns the file as written, taken
    /// before the rename (which keeps it), so nothing written after it is
    /// taken for Lantern's.
    fn write(&self, path: &Path, plan: &Plan) -> io::Result<Option<Stamp>> {
        std::fs::create_dir_all(&self.dir)?;
        let partial = path.with_extension("json.partial");
        std::fs::write(&partial, plan.to_json())?;
        let stamp = Stamp::of(&partial).ok();
        std::fs::rename(&partial, path)?;
        Ok(stamp)
    }

    /// Makes the folder plans are saved in unwritable, on any system and
    /// for any user: it is moved aside and a file takes its place. False
    /// puts it back.
    #[cfg(test)]
    pub(crate) fn jam(&self, jammed: bool) {
        let aside = self.dir.with_extension("aside");
        if jammed {
            std::fs::create_dir_all(&self.dir).unwrap();
            std::fs::rename(&self.dir, &aside).unwrap();
            std::fs::write(&self.dir, "").unwrap();
        } else {
            std::fs::remove_file(&self.dir).unwrap();
            std::fs::rename(&aside, &self.dir).unwrap();
        }
    }

    /// Only called for a file in the folder, so the data folder exists.
    fn remember(&self, path: &Path) -> io::Result<()> {
        std::fs::write(&self.last, path.as_os_str().as_encoded_bytes())
    }

    fn last(&self) -> Option<PathBuf> {
        let path = std::fs::read_to_string(&self.last).ok()?;
        Some(PathBuf::from(path.trim_end_matches('\n')))
    }
}

/// `plan=320` lines, a pane's name and its width each; anything else is
/// skipped.
fn parse_layout(text: &str) -> BTreeMap<String, f32> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .filter_map(|(name, value)| {
            let width = value.trim().parse::<f32>().ok()?;
            let name = name.trim();
            (!name.is_empty() && width.is_finite() && width > 0.0)
                .then(|| (name.to_string(), width))
        })
        .collect()
}

/// Today's date, `2026-11-15`, in local time.
pub fn today() -> String {
    chrono::Local::now().format("%F").to_string()
}

/// A file name from a title: lowercase letters and digits, dashes between
/// words. Accented letters stay.
pub fn slug(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.is_empty() {
        "plan".into()
    } else {
        words.join("-")
    }
}

/// What replaces the open plan.
#[derive(Debug)]
pub enum Switch {
    New,
    Open(PathBuf),
    /// A new plan from the template saved at this path.
    FromTemplate(PathBuf),
}

/// How long after a change the plan is written: a run of edits, a name
/// typed into a step, is one write.
pub const SAVE_AFTER: Duration = Duration::from_millis(800);

/// A file as Lantern last read or wrote it: when it was modified, and
/// how long it was. Different now, something else changed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    modified: SystemTime,
    len: u64,
}

impl Stamp {
    fn of(path: &Path) -> io::Result<Stamp> {
        let meta = std::fs::metadata(path)?;
        Ok(Stamp {
            modified: meta.modified()?,
            len: meta.len(),
        })
    }
}

/// The open plan's file, and how it was when Lantern last read or wrote
/// it.
struct PlanFile {
    path: PathBuf,
    /// `None` where it couldn't be told: then nothing is compared.
    seen: Option<Stamp>,
}

impl PlanFile {
    /// The file as it is now, taken to be what Lantern is about to read.
    fn at(path: PathBuf) -> PlanFile {
        let seen = Stamp::of(&path).ok();
        PlanFile { path, seen }
    }

    /// Why the file isn't as Lantern left it, if it isn't: changed,
    /// moved or deleted by something else since.
    fn changed_outside(&self) -> Option<&'static str> {
        let seen = self.seen?;
        match Stamp::of(&self.path) {
            Ok(now) if now == seen => None,
            Ok(_) => Some("it changed outside Lantern; Save replaces it"),
            Err(_) => Some("it was moved or deleted outside Lantern; Save writes it again"),
        }
    }
}

/// Whether the file at `path` has a name [`Store::free_path`] gives a
/// title with this slug: `slug.json`, `slug-2.json`, `slug-3.json`...
fn named_like(path: &Path, slug: &str) -> bool {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| {
            let n = match stem.strip_prefix(slug) {
                Some("") => 1,
                Some(rest) => match rest.strip_prefix('-').and_then(|n| n.parse().ok()) {
                    Some(n) => n,
                    None => return false,
                },
                None => return false,
            };
            // Read back exactly as written: never `-0`, `-02` or `-+2`.
            n >= 1 && stem == numbered(slug, n)
        })
}

/// The `n`th file name for a title with this slug, without `.json`:
/// `slug`, then `slug-2`, `slug-3`...
fn numbered(slug: &str, n: u32) -> String {
    match n {
        1 => slug.to_string(),
        n => format!("{slug}-{n}"),
    }
}

/// What the plan panel shows besides the steps.
#[derive(Debug)]
pub enum Mode {
    Steps,
    /// The name is being edited; the draft so far.
    Renaming(String),
    /// The list of saved plans to open.
    Browsing(Vec<Entry>),
    /// The plan's changes couldn't be saved; asks before discarding
    /// them, and offers to try saving them again first.
    Confirm(Switch),
    /// The plan is running; asks before another takes its place.
    Leaving(Switch),
}

/// The outcome of the last save, open or startup, for the operator.
#[derive(Debug, PartialEq, Eq)]
pub enum Notice {
    Done(String),
    Failed(String),
}

impl Notice {
    fn couldnt(verb: &str, path: &Path, err: impl std::fmt::Display) -> Notice {
        Notice::Failed(format!("Couldn't {verb} {}: {err}", path.display()))
    }
}

/// The open plan's file. The engine holds the plan itself, and knows
/// whether it is as it was saved.
pub struct Plans {
    store: Store,
    file: Option<PlanFile>,
    pub mode: Mode,
    pub notice: Option<Notice>,
    /// The plan just deleted and the file it had, until another plan is
    /// opened: what Ctrl+Z brings back.
    deleted: Option<(PathBuf, Plan)>,
    /// When the plan's changes are written, a moment after the first.
    due: Option<Instant>,
    /// The revision whose write failed: it isn't tried again until the
    /// plan changes or the operator saves, and Save shows meanwhile.
    failed_at: Option<u64>,
}

impl Plans {
    /// Reopens the plan last opened or saved. If it can't, the engine's
    /// plan stays and the notice says why. Nothing is written: `last-plan`
    /// already names it.
    pub fn start(store: Store, engine: &Engine) -> Plans {
        let mut plans = Plans {
            store,
            file: None,
            mode: Mode::Steps,
            notice: None,
            deleted: None,
            due: None,
            failed_at: None,
        };
        // Media of imported plans that no saved plan uses any more: a
        // deleted plan's, once the chance to bring it back has passed.
        plans.store.sweep_media();
        match plans.store.last() {
            Some(path) => {
                plans.load(engine, Switch::Open(path), false);
            }
            // Nothing to reopen: the pane starts on the list of plans.
            None => plans.browse(),
        }
        plans
    }

    /// Whether there's a plan to go back to from the list: one with a file,
    /// or with anything in it.
    pub fn has_plan(&self, plan: &Plan) -> bool {
        self.file.is_some() || !plan.is_empty()
    }

    /// The saved plans in the order the list shows them: templates, then
    /// the rest, without the plan that's open (it has its own row).
    pub fn listed<'a>(&self, entries: &'a [Entry]) -> Vec<&'a Entry> {
        let template = |entry: &&Entry| entry.summary.as_ref().is_ok_and(|s| s.template);
        let templates = entries.iter().filter(template);
        let plans = entries
            .iter()
            .filter(|entry| !template(entry) && Some(entry.path.as_path()) != self.file());
        templates.chain(plans).collect()
    }

    /// The open plan's file, once it has one.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_ref().map(|file| file.path.as_path())
    }

    /// Whether `plan` is a new one nobody has touched: it gets a name first.
    pub fn is_blank(&self, plan: &Plan) -> bool {
        self.file.is_none() && *plan == Plan::default()
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Whether the engine's plan differs from what was last saved or
    /// opened.
    pub fn is_dirty(&self, engine: &Engine) -> bool {
        engine.plan_is_dirty()
    }

    /// Whether the last write of the plan's changes failed and none has
    /// worked since: they're unsaved until one does.
    fn save_failed(&self) -> bool {
        self.failed_at.is_some()
    }

    /// When the plan's changes are next written, if they're waiting.
    pub fn due(&self) -> Option<Instant> {
        self.due
    }

    /// Saves the plan's changes once [`SAVE_AFTER`] has passed since
    /// the first, as it is `now`. Called after everything the app does.
    /// A blank plan is left unwritten, and a revision that failed isn't
    /// tried again by itself.
    pub fn keep(&mut self, engine: &Engine, now: Instant) {
        if !self.has_changes(engine) || self.failed_at == Some(engine.prepared_revision()) {
            self.due = None;
            return;
        }
        match self.due {
            None => self.due = Some(now + SAVE_AFTER),
            Some(due) if now >= due => {
                // What was opened or saved is past: the plan has moved
                // on. Cleared first, so what the write says stays.
                if matches!(self.notice, Some(Notice::Done(_))) {
                    self.notice = None;
                }
                self.write_out(engine, false);
            }
            Some(_) => {}
        }
    }

    /// Saves the plan's changes now, if there are any: before another
    /// plan takes its place, and before Lantern closes. A name still being
    /// typed isn't taken in; it is the operator's to finish. Returns
    /// whether nothing is left unsaved.
    pub fn flush(&mut self, engine: &Engine) -> bool {
        !self.has_changes(engine) || self.write_out(engine, false)
    }

    /// Whether the plan has changes a write would keep: it differs from
    /// its file, and isn't a new plan nobody has touched.
    fn has_changes(&self, engine: &Engine) -> bool {
        // A plan with a file is never blank: no need to copy it to ask.
        self.is_dirty(engine) && (self.file.is_some() || !self.is_blank(&engine.plan()))
    }

    /// Whether the plan has changes that couldn't be saved: the last
    /// write failed, and none has worked since. What shows Save.
    pub fn unsaved(&self, engine: &Engine) -> bool {
        self.save_failed() && self.is_dirty(engine)
    }

    /// Saves to the plan's file, or to a new one named after its title,
    /// and says so. A name being edited is applied first. The operator
    /// asked: a file changed outside Lantern is replaced. Returns whether
    /// it saved.
    pub fn save(&mut self, engine: &Engine) -> bool {
        self.submit_name(engine);
        if !self.write_out(engine, true) {
            return false;
        }
        // The plan's name, not its file's: errors are where a path helps.
        self.notice = Some(Notice::Done(format!("Saved “{}”", engine.plan().title)));
        true
    }

    /// Writes the plan to its file, or to a new one named after its
    /// title, which is then the one reopened at the next start. Its file
    /// changed outside Lantern is left alone unless `overwrite`. A failure
    /// is in the notice. Returns whether it saved.
    ///
    /// On the UI thread: a plan is small, and the write is over before the
    /// next frame on a local drive.
    fn write_out(&mut self, engine: &Engine, overwrite: bool) -> bool {
        self.due = None;
        let (plan, revision) = engine.plan_and_revision();
        let was = self.file().map(Path::to_path_buf);
        let path = was
            .clone()
            .unwrap_or_else(|| self.store.free_path(&plan.title));
        let outside = match &self.file {
            Some(file) if !overwrite => file.changed_outside(),
            _ => None,
        };
        let written = match outside {
            Some(why) => Err(io::Error::other(why)),
            None => self.store.write(&path, &plan),
        };
        let seen = match written {
            Ok(seen) => seen,
            Err(err) => {
                self.notice = Some(Notice::couldnt("save", &path, err));
                self.failed_at = Some(revision);
                return false;
            }
        };
        let path = self.store.rename_after_title(path, &plan.title);
        // A new file is the one the next start reopens.
        let forgotten = match was.as_ref() == Some(&path) {
            true => None,
            false => self.unremembered(&path, &format!("Saved “{}”", plan.title)),
        };
        if forgotten.is_some() {
            self.notice = forgotten;
        } else if self.failed_at.is_some() {
            // The failure is put right.
            self.notice = None;
        }
        self.failed_at = None;
        self.file = Some(PlanFile { path, seen });
        engine.mark_plan_saved_at(revision);
        true
    }

    /// Makes the saved plan at `path` a template, or a plan again. The
    /// open plan's own file is changed as an edit of the plan: written
    /// behind its back, it would look changed outside Lantern. It is
    /// saved at once, so the list read next shows it starred or not; a
    /// write that fails is in the notice, as any.
    pub fn set_template(&mut self, engine: &Engine, path: &Path, template: bool) -> io::Result<()> {
        if self.file() == Some(path) {
            let _ = engine.apply_command(lantern_engine::PlanCommand::SetTemplate { template });
            self.flush(engine);
            return Ok(());
        }
        self.store.set_template(path, template)
    }

    /// Reads the list of saved plans again, when it's showing.
    pub fn refresh(&mut self) {
        if matches!(self.mode, Mode::Browsing(_)) {
            match self.store.list() {
                Ok(entries) => self.mode = Mode::Browsing(entries),
                Err(err) => self.notice = Some(Notice::couldnt("list", &self.store.dir, err)),
            }
        }
    }

    /// Shows the list of saved plans, or hides it.
    pub fn browse(&mut self) {
        if matches!(self.mode, Mode::Browsing(_)) {
            self.mode = Mode::Steps;
            return;
        }
        match self.store.list() {
            Ok(entries) => self.mode = Mode::Browsing(entries),
            Err(err) => self.notice = Some(Notice::couldnt("list", &self.store.dir, err)),
        }
    }

    /// Replaces the plan, its changes saved first. Changes that can't be
    /// saved are never lost without asking: the plan stays, and
    /// [`Mode::Confirm`] asks whether to [`save_first`](Self::save_first)
    /// again or [`discard`](Self::discard). Returns whether the engine got
    /// a new plan.
    pub fn switch(&mut self, engine: &Engine, to: Switch) -> bool {
        if !self.flush(engine) {
            self.mode = Mode::Confirm(to);
            return false;
        }
        self.load(engine, to, true)
    }

    /// The saved plan with this title or file name, or why the saved
    /// plans can't be listed.
    pub fn find(&self, name: &str) -> io::Result<Option<PathBuf>> {
        Ok(self.store.list()?.into_iter().find_map(|entry| {
            let named = entry.path.file_stem().is_some_and(|stem| stem == name)
                || entry
                    .summary
                    .as_ref()
                    .is_ok_and(|summary| summary.title.eq_ignore_ascii_case(name));
            named.then_some(entry.path)
        }))
    }

    /// Opens the saved plan with this title or file name.
    pub fn open_named(&mut self, engine: &Engine, name: &str) -> bool {
        match self.find(name) {
            Ok(Some(path)) => self.switch(engine, Switch::Open(path)),
            Ok(None) => {
                self.notice = Some(Notice::Failed(format!("No saved plan named “{name}”")));
                false
            }
            Err(err) => {
                self.notice = Some(Notice::couldnt("list", &self.store.dir, err));
                false
            }
        }
    }

    /// Makes the open plan a copy of itself, as it is now: given a new
    /// name and a file of its own. The plan's own file takes its changes
    /// first, a name being typed among them. Returns whether the copy was
    /// saved.
    pub fn duplicate(&mut self, engine: &Engine) -> bool {
        // The name being typed is the original's: the copy is named
        // after it, never given it over its own.
        self.submit_name(engine);
        // The plan's own file takes its changes first, as before any
        // other plan takes its place.
        if !self.flush(engine) {
            return false;
        }
        self.file = None;
        engine.edit_plan_as(lantern_engine::Edit::new("Copy plan"), |plan| {
            plan.title = format!("{} copy", plan.title);
            plan.template = false;
        });
        self.save(engine)
    }

    /// Deletes the open plan, file and all, and goes to the list of plans
    /// with an empty plan open. Returns whether it's gone.
    pub fn delete(&mut self, engine: &Engine) -> bool {
        let gone = engine.plan();
        let title = gone.title.clone();
        let file = self.file().map(Path::to_path_buf);
        if let Some(path) = &file {
            if let Err(err) = std::fs::remove_file(path) {
                self.notice = Some(Notice::couldnt("delete", path, err));
                return false;
            }
            // Nothing to reopen at the next start.
            let _ = std::fs::remove_file(&self.store.last);
        }
        self.load(engine, Switch::New, false);
        self.browse();
        // Kept until another plan is opened; an imported plan's
        // media stays until the next start, in case it comes back.
        self.deleted = file.map(|path| (path, gone));
        self.notice = Some(Notice::Done(match &self.deleted {
            Some(_) => format!(
                "Deleted “{title}”. {} brings it back.",
                crate::keys::label(crate::keys::Op::Undo)
            ),
            None => format!("Deleted “{title}”"),
        }));
        true
    }

    /// Brings back the plan just deleted, to the file it had, and opens
    /// it. False when there's none to bring back. A plan begun since and
    /// undone back to nothing goes with the file it was saved to.
    pub fn undelete(&mut self, engine: &Engine) -> bool {
        // Only over a plan with nothing in it: never one being made.
        if !engine.plan_is_empty() {
            return false;
        }
        let Some((path, plan)) = self.deleted.take() else {
            return false;
        };
        // Any file the open plan has was made since the delete: another
        // plan opened would have put the deleted one past bringing back.
        if let Some(begun) = self.file.take() {
            let _ = std::fs::remove_file(begun.path);
        }
        // Its name may have been taken since.
        let path = if path.exists() {
            self.store.free_path(&plan.title)
        } else {
            path
        };
        if let Err(err) = self.store.write(&path, &plan) {
            self.notice = Some(Notice::couldnt("bring back", &path, err));
            self.deleted = Some((path, plan));
            return false;
        }
        let title = plan.title.clone();
        let opened = self.load(engine, Switch::Open(path), true);
        if opened {
            self.notice = Some(Notice::Done(format!("“{title}” is back")));
        }
        opened
    }

    /// Asks before `to` replaces a plan that's running: one key mid-service
    /// would otherwise take the plan away.
    pub fn ask_to_leave(&mut self, to: Switch) {
        self.mode = Mode::Leaving(to);
    }

    /// Goes ahead with the switch that was waiting on [`Mode::Leaving`],
    /// as [`switch`](Self::switch) does.
    pub fn leave(&mut self, engine: &Engine) -> bool {
        match std::mem::replace(&mut self.mode, Mode::Steps) {
            Mode::Leaving(to) => self.switch(engine, to),
            _ => false,
        }
    }

    /// Goes ahead with the switch that was waiting on [`Mode::Confirm`],
    /// the changes lost.
    pub fn discard(&mut self, engine: &Engine) -> bool {
        match std::mem::replace(&mut self.mode, Mode::Steps) {
            Mode::Confirm(to) => self.load(engine, to, true),
            _ => false,
        }
    }

    /// Saves the plan, then goes ahead with the switch that was waiting
    /// on [`Mode::Confirm`]. Where it can't be saved, the plan stays and
    /// the notice says why.
    pub fn save_first(&mut self, engine: &Engine) -> bool {
        let Mode::Confirm(to) = std::mem::replace(&mut self.mode, Mode::Steps) else {
            return false;
        };
        if !self.save(engine) {
            return false;
        }
        self.load(engine, to, true)
    }

    pub fn edit_name(&mut self, engine: &Engine) {
        self.mode = Mode::Renaming(engine.plan().title);
    }

    pub fn type_name(&mut self, text: String) {
        if let Mode::Renaming(draft) = &mut self.mode {
            *draft = text;
        }
    }

    /// Applies the name being edited, if any, and closes the editor.
    pub fn submit_name(&mut self, engine: &Engine) {
        if let Mode::Renaming(draft) = std::mem::replace(&mut self.mode, Mode::Steps) {
            let name = draft.trim();
            if !name.is_empty() {
                let title = name.to_string();
                let _ = engine.apply_command(lantern_engine::PlanCommand::SetTitle { title });
            }
        }
    }

    pub fn cancel(&mut self) {
        self.mode = Mode::Steps;
    }

    /// Puts `to` in the engine. `remember`: the operator chose it, so
    /// `last-plan` names it for the next start; reopened at startup, or
    /// the empty plan after a delete, it is left alone.
    fn load(&mut self, engine: &Engine, to: Switch, remember: bool) -> bool {
        self.mode = Mode::Steps;
        // Another plan is coming: the deleted one is past bringing back.
        self.deleted = None;
        let (file, plan, notice) = match to {
            Switch::New => (None, Plan::default(), None),
            // Saved nowhere yet, and nothing to save until it is edited:
            // then it gets its own file, as any change does. One opened
            // and left untouched leaves nothing.
            Switch::FromTemplate(path) => match Plan::load(&path) {
                Ok(template) => {
                    let plan = template.from_template(format!("{} {}", template.title, today()));
                    let notice = Notice::Done(format!("New plan from {}", template.title));
                    (None, plan, Some(notice))
                }
                Err(err) => {
                    self.notice = Some(Notice::couldnt("open", &path, err));
                    return false;
                }
            },
            // Seen before it is read: a change made in between shows as
            // one at the next write, never goes unnoticed.
            Switch::Open(path) => match (PlanFile::at(path.clone()), Plan::load(&path)) {
                (file, Ok(plan)) => {
                    let done = format!("Opened “{}”", plan.title);
                    let notice = match remember {
                        true => self
                            .unremembered(&path, &done)
                            .unwrap_or(Notice::Done(done)),
                        false => Notice::Done(done),
                    };
                    (Some(file), plan, Some(notice))
                }
                (_, Err(err)) => {
                    self.notice = Some(Notice::couldnt("open", &path, err));
                    return false;
                }
            },
        };
        // What was read is what is saved; the last plan's writes are
        // behind it.
        engine.load_plan(plan);
        self.file = file;
        self.notice = notice;
        self.due = None;
        self.failed_at = None;
        true
    }

    /// Remembers `path` for the next start; if it can't, says that `done`
    /// happened all the same, and why it isn't remembered.
    fn unremembered(&self, path: &Path, done: &str) -> Option<Notice> {
        let err = self.store.remember(path).err()?;
        Some(Notice::Failed(format!(
            "{done}, but couldn't remember it: {err}"
        )))
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use lantern_engine::Action;

    use super::*;

    fn setup() -> (tempfile::TempDir, Store, Engine) {
        let data = tempfile::tempdir().unwrap();
        let store = Store::new(data.path());
        (data, store, Engine::new())
    }

    fn rename(plans: &mut Plans, engine: &Engine, name: &str) {
        plans.edit_name(engine);
        plans.type_name(name.into());
        plans.submit_name(engine);
    }

    fn add_step(engine: &Engine) {
        engine.edit_plan(|plan| plan.push("Prayer", Action::Blank));
    }

    #[test]
    fn a_plan_is_copied_to_its_own_file_and_deleted_with_it() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        plans.load(&engine, Switch::New, true);
        rename(&mut plans, &engine, "Domingo");
        add_step(&engine);
        assert!(plans.save(&engine));
        let original = plans.file().unwrap().to_path_buf();

        add_step(&engine);
        assert!(plans.duplicate(&engine));
        let copy = plans.file().unwrap().to_path_buf();
        assert_ne!(copy, original);
        assert_eq!(engine.plan().title, "Domingo copy");
        assert_eq!(
            Plan::load(&original).unwrap().len(),
            2,
            "the original took its changes before it was copied"
        );
        assert_eq!(
            Plan::load(&copy).unwrap().len(),
            2,
            "the copy is the plan as it is"
        );
        assert!(!plans.is_dirty(&engine));

        assert!(plans.delete(&engine));
        assert!(!copy.exists() && original.exists());
        assert!(engine.plan().is_empty());
        assert!(matches!(plans.mode, Mode::Browsing(_)));
        assert!(store.last().is_none(), "nothing to reopen");
    }

    #[test]
    fn an_imported_plans_media_goes_with_the_last_plan_that_uses_it() {
        let (_data, store, engine) = setup();
        let media = store.bundles().join("campaña");
        std::fs::create_dir_all(media.join("folders/dia 1")).unwrap();
        let other = store.bundles().join("otro");
        std::fs::create_dir_all(&other).unwrap();
        let mut plan = Plan::new("Campaña");
        plan.folders = vec![media.join("folders/dia 1")];
        let original = store.adopt(plan.clone()).unwrap();
        assert_eq!(Plan::load(&original).unwrap(), plan);
        // The same plan brought in again is named apart from the first.
        let twin = store.adopt(plan.clone()).unwrap();
        assert_eq!(Plan::load(&twin).unwrap().title, "Campaña (imported)");
        let third = store.adopt(plan.clone()).unwrap();
        assert_eq!(Plan::load(&third).unwrap().title, "Campaña (imported 2)");
        std::fs::remove_file(twin).unwrap();
        std::fs::remove_file(third).unwrap();

        // Another saved plan uses the other folder.
        let mut keeper = Plan::new("Otro");
        keeper.folders = vec![other.clone()];
        store.adopt(keeper).unwrap();

        let mut plans = Plans::start(store.clone(), &engine);
        assert!(media.is_dir() && other.is_dir(), "both are in use");
        assert!(plans.switch(&engine, Switch::Open(original.clone())));
        assert!(plans.duplicate(&engine));
        // The copy goes; the plan it was copied from still shows the media.
        assert!(plans.delete(&engine));
        let mut plans = Plans::start(store.clone(), &engine);
        assert!(media.is_dir());

        // Deleted, the plan can come back, so its media waits.
        assert!(plans.switch(&engine, Switch::Open(original.clone())));
        assert!(plans.delete(&engine));
        assert!(!original.exists() && media.is_dir());
        assert!(plans.undelete(&engine));
        assert_eq!(engine.plan(), plan);
        assert!(original.exists(), "to the file it had");
        assert!(!plans.undelete(&engine), "once");

        // Deleted and left deleted, it goes at the next start.
        assert!(plans.delete(&engine));
        plans.load(&engine, Switch::New, true);
        assert!(!plans.undelete(&engine), "another plan came since");
        Plans::start(store.clone(), &engine);
        assert!(!media.exists(), "nothing uses it now");
        assert!(other.is_dir(), "another plan's media is left alone");
    }

    #[test]
    fn dragged_pane_widths_are_kept_for_the_next_start() {
        let (_data, store, _engine) = setup();
        let widths = |kept: &[(&str, f32)]| -> BTreeMap<String, f32> {
            kept.iter()
                .map(|(name, w)| (name.to_string(), *w))
                .collect()
        };
        assert_eq!(store.layout(), widths(&[]));
        store.set_layout(&widths(&[("plan", 300.4)])).unwrap();
        assert_eq!(store.layout(), widths(&[("plan", 300.0)]));
        let each = widths(&[("library", 250.0), ("plan", 260.0), ("stage", 312.0)]);
        store.set_layout(&each).unwrap();
        assert_eq!(store.layout(), each, "each pane keeps its own");
        assert_eq!(
            parse_layout("stage = 280\nnonsense\nplan=-4\n=30"),
            widths(&[("stage", 280.0)])
        );
    }

    #[test]
    fn slugs_keep_words_and_letters() {
        assert_eq!(slug("Sunday service, March 3"), "sunday-service-march-3");
        assert_eq!(slug("  Oración del Día "), "oración-del-día");
        assert_eq!(slug("!!!"), "plan");
    }

    #[test]
    fn a_template_starts_an_unsaved_plan_dated_today() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        rename(&mut plans, &engine, "Domingo");
        engine.edit_plan(|plan| plan.section("Alabanza", None));
        add_step(&engine);
        assert!(plans.save(&engine));
        let path = plans.file().unwrap().to_path_buf();

        store.set_template(&path, true).unwrap();
        let listed = store.list().unwrap();
        assert!(listed[0].summary.as_ref().unwrap().template);
        assert_eq!(
            listed[0].summary.as_ref().unwrap().steps,
            1,
            "a section heading isn't a step, as in the plan's header"
        );

        assert!(plans.switch(&engine, Switch::FromTemplate(path.clone())));
        let plan = engine.plan();
        assert_eq!(plan.title, format!("Domingo {}", today()));
        assert!(!plan.template);
        assert_eq!(plan.len(), 2, "the section and the step");
        assert!(
            !plans.is_dirty(&engine),
            "untouched, it has nothing to write"
        );
        assert!(plans.switch(&engine, Switch::FromTemplate(path.clone())));
        assert_eq!(store.list().unwrap().len(), 1, "nor did it leave a copy");
        add_step(&engine);
        assert!(
            plans.is_dirty(&engine),
            "edited, it is written to a file of its own"
        );
        assert_eq!(
            plans.file(),
            None,
            "saving makes a new file, never the template"
        );
        assert!(
            Plan::load(&path).unwrap().template,
            "the template is untouched"
        );
        assert_eq!(today().len(), 10);
    }

    #[test]
    fn a_new_plan_never_overwrites_another_with_the_same_name() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        let mut saved = Vec::new();
        for _ in 0..3 {
            plans.load(&engine, Switch::New, true);
            rename(&mut plans, &engine, "Sunday service");
            add_step(&engine);
            assert!(plans.save(&engine));
            saved.push(plans.file().unwrap().to_path_buf());
        }
        let names: Vec<_> = saved.iter().map(|path| file_name(path)).collect();
        assert_eq!(
            names,
            [
                "sunday-service.json",
                "sunday-service-2.json",
                "sunday-service-3.json"
            ]
        );

        add_step(&engine);
        assert!(
            plans.save(&engine),
            "an opened plan saves over its own file"
        );
        assert_eq!(store.list().unwrap().len(), 3);
    }

    #[test]
    fn an_amend_leaves_a_saved_plan_saved_and_never_writes_its_file() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        add_step(&engine);
        plans.save(&engine);
        let file = plans.file().unwrap().to_path_buf();
        let on_disk = std::fs::read_to_string(&file).unwrap();
        // As any amend, it reaches the plans kept for undo too: the one
        // before the step was put in has none.
        let retitle = |plan: &mut Plan| {
            let Some(id) = plan.steps().first().map(|step| step.id) else {
                return false;
            };
            let step = plan.get_mut(id).unwrap();
            let changed = step.label != "Prayer (fetched)";
            step.label = "Prayer (fetched)".into();
            changed
        };
        assert!(engine.amend_plan(retitle));
        assert!(!plans.is_dirty(&engine), "nobody edited it");
        assert_eq!(engine.plan().steps()[0].label, "Prayer (fetched)");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            on_disk,
            "its file is left as the operator saved it"
        );
        assert!(!engine.amend_plan(retitle), "nothing more to change");
        assert_eq!(
            engine.undo_label().as_deref(),
            Some("Edit"),
            "nothing new to undo: the step put in is the newest edit"
        );

        engine.edit_plan(|plan| plan.push("Offering", Action::Blank));
        engine.amend_plan(|plan: &mut Plan| {
            if let Some(id) = plan.steps().first().map(|step| step.id) {
                plan.get_mut(id).unwrap().label = "Prayer".into();
            }
        });
        assert!(
            plans.is_dirty(&engine),
            "the operator's edit is still to save"
        );
        assert!(engine.undo().is_some());
        assert_eq!(
            engine.plan().steps()[0].label,
            "Prayer",
            "the plan the undo went back to took the amend too"
        );
        assert!(!plans.is_dirty(&engine), "back to what was saved");
    }

    #[test]
    fn edits_are_unsaved_until_written() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store, &engine);
        assert!(!plans.is_dirty(&engine), "a fresh plan has nothing to lose");
        add_step(&engine);
        assert!(plans.is_dirty(&engine));
        plans.save(&engine);
        assert!(!plans.is_dirty(&engine));
        rename(&mut plans, &engine, "  ");
        assert!(!plans.is_dirty(&engine), "a blank name is ignored");
        rename(&mut plans, &engine, "Evening");
        assert_eq!(engine.plan().title, "Evening");
        assert!(plans.is_dirty(&engine));
    }

    #[test]
    fn an_edit_is_saved_a_moment_after_it_is_made() {
        let (data, store, engine) = setup();
        let mut plans = Plans::start(store, &engine);
        plans.load(&engine, Switch::New, true);
        let now = Instant::now();
        plans.keep(&engine, now);
        assert_eq!(plans.due(), None, "a blank plan is never written");
        rename(&mut plans, &engine, "Domingo");
        add_step(&engine);
        plans.keep(&engine, now);
        assert_eq!(plans.due(), Some(now + SAVE_AFTER));
        add_step(&engine);
        plans.keep(&engine, now + SAVE_AFTER / 2);
        assert!(plans.file().is_none(), "not yet");
        assert_eq!(
            plans.due(),
            Some(now + SAVE_AFTER),
            "the first edit sets when"
        );
        plans.keep(&engine, now + SAVE_AFTER);
        let file = plans.file().expect("written once it was due").to_path_buf();
        assert_eq!(
            Plan::load(&file).unwrap().len(),
            2,
            "both edits, in one write"
        );
        assert!(!plans.is_dirty(&engine));
        assert_eq!(plans.due(), None);
        assert_eq!(
            std::fs::read_to_string(data.path().join("last-plan")).unwrap(),
            file.to_string_lossy(),
            "and it is the plan the next start reopens"
        );
        assert_eq!(plans.notice, None, "saving as it goes says nothing");
    }

    #[test]
    fn a_deleted_plan_comes_back_after_the_new_one_is_undone() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        rename(&mut plans, &engine, "Alpha");
        add_step(&engine);
        assert!(plans.flush(&engine));
        assert!(plans.delete(&engine));
        // Begun on the blank plan, saved as it goes, then undone.
        add_step(&engine);
        assert!(plans.flush(&engine));
        assert!(engine.undo().is_some());
        assert!(plans.flush(&engine));
        assert!(plans.undelete(&engine), "the delete is still Ctrl+Z's");
        assert_eq!(engine.plan().title, "Alpha");
        let titles: Vec<String> = store
            .list()
            .unwrap()
            .into_iter()
            .map(|entry| entry.summary.unwrap().title)
            .collect();
        assert_eq!(titles, ["Alpha"], "the plan undone to nothing left no file");
    }

    #[test]
    fn switching_from_an_edited_plan_saves_it_first() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store, &engine);
        rename(&mut plans, &engine, "Domingo");
        add_step(&engine);
        assert!(plans.switch(&engine, Switch::New), "nothing to ask");
        let file = plans.store.list().unwrap()[0].path.clone();
        assert_eq!(Plan::load(&file).unwrap().len(), 1, "saved before it went");
        assert!(engine.plan().is_empty());

        // An undo back to what was saved is saved: nothing to write.
        assert!(plans.switch(&engine, Switch::Open(file.clone())));
        add_step(&engine);
        assert!(engine.undo().is_some());
        assert!(!plans.is_dirty(&engine));
        assert!(plans.switch(&engine, Switch::New));
    }

    #[test]
    fn changes_that_cant_be_saved_are_never_lost_without_asking() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        rename(&mut plans, &engine, "Domingo");
        add_step(&engine);
        assert!(plans.flush(&engine));
        let file = plans.file().unwrap().to_path_buf();
        add_step(&engine);
        store.jam(true);

        // Saving as it goes fails once, says why, and waits for a change.
        let now = Instant::now();
        plans.keep(&engine, now);
        plans.keep(&engine, now + SAVE_AFTER);
        assert!(plans.save_failed());
        assert!(matches!(plans.notice, Some(Notice::Failed(_))));
        plans.keep(&engine, now + SAVE_AFTER * 2);
        assert_eq!(plans.due(), None, "the same changes aren't tried again");

        // Replacing the plan asks, and asking replaces nothing.
        assert!(!plans.switch(&engine, Switch::New));
        assert!(matches!(plans.mode, Mode::Confirm(Switch::New)));
        assert_eq!(engine.plan().len(), 2);
        assert!(!plans.save_first(&engine), "trying again fails again");
        assert_eq!(engine.plan().len(), 2, "and the plan stays");
        assert!(!plans.switch(&engine, Switch::New));
        plans.ask_to_leave(Switch::New);
        assert!(
            !plans.leave(&engine),
            "a running plan that can't save still asks"
        );
        assert!(matches!(plans.mode, Mode::Confirm(Switch::New)));
        plans.cancel();
        assert_eq!(engine.plan().len(), 2, "kept, as it was");

        // Writable again, trying again saves and goes on.
        store.jam(false);
        assert!(plans.switch(&engine, Switch::New));
        assert!(!plans.save_failed());
        assert_eq!(Plan::load(&file).unwrap().len(), 2, "saved, at last");
        assert!(engine.plan().is_empty());

        // Discard drops them, when asked.
        plans.load(&engine, Switch::Open(file.clone()), true);
        add_step(&engine);
        store.jam(true);
        assert!(!plans.switch(&engine, Switch::New));
        assert!(plans.discard(&engine));
        store.jam(false);
        assert!(engine.plan().is_empty());
        assert_eq!(
            Plan::load(&file).unwrap().len(),
            2,
            "the file keeps what it had"
        );
    }

    #[test]
    fn opening_and_reopening_a_plan_write_nothing() {
        let (data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        rename(&mut plans, &engine, "Sunday");
        add_step(&engine);
        plans.save(&engine);
        let file = plans.file().unwrap().to_path_buf();
        let last = data.path().join("last-plan");
        // Both files, as they were saved, made old so a write would show.
        let then = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        for path in [&file, &last] {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(then)
                .unwrap();
        }
        let stamp = |path: &Path| std::fs::metadata(path).unwrap().modified().unwrap();
        let text = |path: &Path| std::fs::read(path).unwrap();
        let (plan_was, last_was) = (text(&file), text(&last));

        // Reopened at startup.
        let engine = Engine::new();
        let mut plans = Plans::start(store.clone(), &engine);
        assert_eq!(engine.plan().title, "Sunday");
        assert!(!plans.is_dirty(&engine));
        assert_eq!(stamp(&last), then, "last-plan already names it");
        assert_eq!(stamp(&file), then, "the plan is only read");
        assert_eq!((text(&file), text(&last)), (plan_was, last_was.clone()));

        // Opened by the operator: last-plan names it, the plan is read.
        assert!(plans.switch(&engine, Switch::New));
        assert!(plans.switch(&engine, Switch::Open(file.clone())));
        assert_eq!(stamp(&file), then, "opening never writes the plan");
        assert_eq!(text(&last), last_was, "it names the plan chosen");
    }

    #[test]
    fn a_plan_saved_before_it_had_a_name_takes_its_name_in_its_file() {
        let (data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        add_step(&engine);
        assert!(plans.flush(&engine));
        let untitled = plans.file().unwrap().to_path_buf();
        assert_eq!(file_name(&untitled), "untitled.json");

        rename(&mut plans, &engine, "Domingo");
        assert!(plans.flush(&engine));
        let named = plans.file().unwrap().to_path_buf();
        assert_eq!(
            file_name(&named),
            "domingo.json",
            "named, it takes the name"
        );
        assert!(!untitled.exists(), "one file, renamed");
        assert_eq!(Plan::load(&named).unwrap().title, "Domingo");
        assert_eq!(
            std::fs::read_to_string(data.path().join("last-plan")).unwrap(),
            named.to_string_lossy(),
            "the next start reopens it by its new name"
        );

        // Named once, the file keeps its name while it no longer looks
        // like the default title's: the operator may know it.
        rename(&mut plans, &engine, "Lunes");
        assert!(plans.flush(&engine));
        assert_eq!(plans.file(), Some(named.as_path()));
        assert_eq!(Plan::load(&named).unwrap().title, "Lunes");

        // The next plan saved before its name is untitled.json again.
        assert!(plans.switch(&engine, Switch::New));
        add_step(&engine);
        assert!(plans.flush(&engine));
        assert_eq!(plans.file(), Some(untitled.as_path()));

        // A plan named first never gets the default title's file.
        assert!(plans.switch(&engine, Switch::New));
        rename(&mut plans, &engine, "Alpha");
        add_step(&engine);
        assert!(plans.flush(&engine));
        let alpha = plans.file().unwrap().to_path_buf();
        rename(&mut plans, &engine, "Beta");
        assert!(plans.flush(&engine));
        assert_eq!(plans.file(), Some(alpha.as_path()), "alpha.json stays");
        assert!(named_like(Path::new("untitled-12.json"), "untitled"));
        assert!(!named_like(Path::new("untitled-copy.json"), "untitled"));
        assert!(!named_like(Path::new("untitledness.json"), "untitled"));
        assert!(!named_like(Path::new("untitled-02.json"), "untitled"));
        assert!(!named_like(Path::new("untitled-+2.json"), "untitled"));
        assert!(!named_like(Path::new("untitled-1.json"), "untitled"));
        assert!(!named_like(Path::new("untitled-0.json"), "untitled"));

        // Titled like a numbered default by the operator, a file named
        // after that title is its own while the title stays.
        assert!(plans.switch(&engine, Switch::New));
        rename(&mut plans, &engine, "Untitled 2");
        add_step(&engine);
        assert!(plans.flush(&engine));
        assert_eq!(file_name(plans.file().unwrap()), "untitled-2.json");
        add_step(&engine);
        assert!(plans.flush(&engine));
        assert_eq!(file_name(plans.file().unwrap()), "untitled-2.json", "kept");
    }

    #[test]
    fn a_file_changed_outside_lantern_is_replaced_only_when_asked() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        rename(&mut plans, &engine, "Domingo");
        add_step(&engine);
        assert!(plans.save(&engine));
        let file = plans.file().unwrap().to_path_buf();
        let theirs = Plan::new("Edited by hand").to_json();
        std::fs::write(&file, &theirs).unwrap();

        // Saving as it goes fails, says why, and leaves their file.
        add_step(&engine);
        let now = Instant::now();
        plans.keep(&engine, now);
        plans.keep(&engine, now + SAVE_AFTER);
        assert!(plans.unsaved(&engine), "Save shows");
        assert!(
            matches!(&plans.notice, Some(Notice::Failed(why)) if why.contains("changed outside Lantern")),
            "{:?}",
            plans.notice
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);

        // Replacing the plan asks; Try again replaces their file.
        assert!(!plans.switch(&engine, Switch::New));
        assert!(matches!(plans.mode, Mode::Confirm(Switch::New)));
        assert!(plans.save_first(&engine));
        assert_eq!(
            Plan::load(&file).unwrap().len(),
            2,
            "Try again overwrote it"
        );

        // Unchanged in length, only touched: changed all the same.
        assert!(plans.switch(&engine, Switch::Open(file.clone())));
        let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(then)
            .unwrap();
        add_step(&engine);
        assert!(!plans.flush(&engine));
        assert_eq!(Plan::load(&file).unwrap().len(), 2, "left alone");
        assert!(plans.save(&engine), "Save replaces it");
        assert_eq!(Plan::load(&file).unwrap().len(), 3);

        // Deleted outside Lantern: not written again by itself.
        std::fs::remove_file(&file).unwrap();
        add_step(&engine);
        assert!(!plans.flush(&engine));
        assert!(!file.exists());
        assert!(
            matches!(&plans.notice, Some(Notice::Failed(why)) if why.contains("deleted outside Lantern"))
        );
        assert!(plans.save(&engine));
        assert_eq!(Plan::load(&file).unwrap().len(), 4, "Save writes it again");

        // Lantern's own writes are never taken for someone else's.
        add_step(&engine);
        assert!(plans.flush(&engine));
        plans
            .set_template(&engine, &file, true)
            .expect("the open plan's own star");
        assert!(
            Plan::load(&file).unwrap().template,
            "written at once, for the list read next"
        );
        assert!(!plans.unsaved(&engine), "starred as an edit, saved as one");
        plans.set_template(&engine, &file, false).unwrap();
        assert!(!store.list().unwrap()[0].summary.as_ref().unwrap().template);
    }

    #[test]
    fn a_copy_made_while_the_name_is_typed_is_named_after_it() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        rename(&mut plans, &engine, "Alpha");
        add_step(&engine);
        assert!(plans.save(&engine));
        let original = plans.file().unwrap().to_path_buf();
        plans.edit_name(&engine);
        plans.type_name("Beta".into());

        assert!(plans.duplicate(&engine));
        assert_eq!(engine.plan().title, "Beta copy");
        assert_eq!(
            Plan::load(plans.file().unwrap()).unwrap().title,
            "Beta copy"
        );
        assert_eq!(
            Plan::load(&original).unwrap().title,
            "Beta",
            "the name typed is the original's"
        );
    }

    #[test]
    fn startup_reopens_the_last_plan_or_says_why_not() {
        let (_data, store, engine) = setup();
        let mut plans = Plans::start(store.clone(), &engine);
        assert_eq!(plans.notice, None, "nothing to reopen the first time");
        rename(&mut plans, &engine, "Sunday");
        add_step(&engine);
        plans.save(&engine);

        let engine = Engine::new();
        let mut plans = Plans::start(store.clone(), &engine);
        assert_eq!(engine.plan().title, "Sunday");
        assert!(!plans.is_dirty(&engine));
        assert!(plans.open_named(&engine, "sunday"), "by file name");

        std::fs::write(plans.file().unwrap(), "{ not a plan").unwrap();
        let engine = Engine::new();
        let plans = Plans::start(store, &engine);
        assert_eq!(engine.plan(), Plan::default());
        assert!(
            matches!(&plans.notice, Some(Notice::Failed(why)) if why.contains("invalid plan")),
            "{:?}",
            plans.notice
        );
    }
}
