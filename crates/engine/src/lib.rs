//! The lantern engine.
//!
//! One [`Engine`] owns the [`Searcher`] (sources and index), the plan,
//! the [`Show`] being performed and the stage, and keeps them consistent:
//! moving through the plan puts things on stage, and everything the stage
//! does goes in the show's log, from which the service's place, its way
//! back and its copy of the plan are folded. The engine is the only way
//! to change the stage.
//!
//! The engine is `Send + Sync`. Share it behind an `Arc` between the UI
//! thread, the dashboard and the stage window. Every method returns quickly,
//! but for one disk write: while a service runs, what changes is written
//! to its log and flushed before the method returns. The only slow
//! operations are scanning and live searches, which run on worker threads.
//!
//! ```
//! use lantern_engine::{Engine, Moved, Plan};
//!
//! let engine = Engine::new();
//! engine.load_plan(Plan::new("Sunday service"));
//! let feed = engine.subscribe(); // the stage window starts from feed.state
//! assert_eq!(engine.next(), Moved::Nothing); // empty plan
//! # drop(feed);
//! ```

mod run;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use run::{Doing, Run, Seen};

pub use lantern_orchestrator::timing::{
    self, Basis, Estimate, Pace, Phase, Schedule, SectionTiming, TimeOfDay, Timing,
};
pub use lantern_orchestrator::{
    Action, BracketError, COLORS, CURRENT_SCHEMA_VERSION, Carried, Carry, CarryError, Coming,
    DEEPEST, DepthClamped, Drawn, DroppedSpan, Edit, Ending, Fade, Flow, FlowOf, History,
    LEGACY_SCHEMA_VERSION, LastCleared, Layout, Looped, Meets, Merge, Note, NoteId, NoteOn, Over,
    Picture, Place, Plan, PlanCommand, PlanCommandError, PlanDelta, PlanEffect, PlanError,
    Rehearsal, Repeat, Session, SettleReport, Span, SpanDropped, SpanError, SpanId, Step, StepId,
    StepSound, UNDO_DEPTH, fill,
};
pub use lantern_orchestrator::{
    Answer, EventKind, Listed, Origin as TakenFrom, PlanRef, Position, ReadReport,
    SHOW_FORMAT_VERSION, Show, ShowEntry, ShowError, ShowEvent, ShowId, ShowStore, Spot, Take,
};
pub use lantern_resource::{
    Capabilities, FolderPath, Hit, Kind, Location, Query, Resource, ResourceId, Source,
    SourceError, SourceId,
};
pub use lantern_searcher::{
    Bang, FolderSummary, Origin, Parsed, Polled, ReindexReport, Scope, SearchError, SearchEvent,
    SearchStream, Searcher, fold, folder_order, natural, tokens,
};
use lantern_showman::Showman;
pub use lantern_showman::{
    FadeOut, FadeTime, Look, LookChange, Media, MediaReport, Playback, Rgb, Scene, SceneId,
    StageEvent, StageFeed, StageState, Timed, fit_frames, fit_stanzas, slide_labels,
};

/// Errors from the engine.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// Registering, finding or scanning a source failed.
    #[error(transparent)]
    Search(#[from] SearchError),
    /// Loading or saving a plan failed.
    #[error(transparent)]
    Plan(#[from] PlanError),
    /// No step with that id in the current plan.
    #[error("no step {0} in the plan")]
    UnknownStep(StepId),
    /// A service's log couldn't be made, found or read.
    #[error(transparent)]
    Show(#[from] ShowError),
}

/// What [`Engine::next`] or [`Engine::prev`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// Moved within what's on stage (next stanza, next slide).
    Frame(usize),
    /// Moved to another step of the plan.
    Step(StepId),
    /// The step that is on started fading out over this long; the plan
    /// goes on once the stage says it has ([`Engine::faded`]).
    FadingOut(FadeTime),
    /// The stage was black: the press lifted the black, onto what was
    /// behind it, and moved nothing.
    Lifted,
    /// Already at the edge; nothing changed.
    Nothing,
}

/// What Enter on a search result does where the service is
/// ([`Engine::on_enter`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enter {
    /// Puts it straight on stage: no plan is running, or the step is a
    /// slot for searching.
    Show,
    /// Puts it in the preview, so a second Enter shows it: a plan someone
    /// made is running, and one stray key shouldn't break it.
    LineUp,
}

/// The engine. See the [crate docs](crate).
pub struct Engine {
    searcher: Searcher,
    // Lock order, whenever both are needed: `run`, then `stage`.
    run: Mutex<Run>,
    stage: Mutex<Showman>,
    /// The sound the current step is playing over what it shows
    /// ([`StepSound`]), while it is on program. Locked last.
    accompanying: Mutex<Accompanying>,
    /// How the stage looks where the plan doesn't say. Locked last, and
    /// never together with `accompanying`.
    default_look: Mutex<DefaultLook>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// No sources, an empty untitled plan, an empty stage, and no
    /// service: services are kept in memory until
    /// [`keep_shows`](Self::keep_shows) says where to keep them.
    pub fn new() -> Self {
        Self {
            searcher: Searcher::new(),
            run: Mutex::new(Run::new(Plan::default())),
            stage: Mutex::new(Showman::new()),
            accompanying: Mutex::default(),
            default_look: Mutex::default(),
        }
    }

    // ----- Sources and search -------------------------------------------

    /// Registers a source. Call [`reindex`](Self::reindex) afterwards to scan it.
    pub fn add_source(&self, source: impl Source + 'static) -> Result<(), EngineError> {
        self.add_shared_source(Arc::new(source))
    }

    /// Registers a source you keep a handle to.
    pub fn add_shared_source(&self, source: Arc<dyn Source>) -> Result<(), EngineError> {
        Ok(self.searcher.register(source)?)
    }

    /// The searcher, for anything not wrapped here (unregistering, single-source reindex...).
    pub fn searcher(&self) -> &Searcher {
        &self.searcher
    }

    /// Re-scans every indexed source in parallel. Blocks until done, so call
    /// it from a worker thread in a UI.
    pub fn reindex(&self) -> Vec<ReindexReport> {
        self.searcher.reindex_all()
    }

    /// Searches only the in-memory index. Instant: use it on every keystroke.
    pub fn search_index(&self, query: &Query) -> Vec<Hit> {
        self.searcher.search_index(query)
    }

    /// Searches the index and live sources. See [`Searcher::search`].
    pub fn search(&self, query: Query) -> SearchStream {
        self.searcher.search(query)
    }

    /// Every folder the indexed sources have, a folder right before its
    /// sub-folders. See [`Searcher::folders`].
    pub fn folders(&self) -> Vec<FolderSummary> {
        self.searcher.folders()
    }

    /// Every indexed resource in `folder` or one of its sub-folders, in
    /// the order the folder tree reads: each one a snapshot, ready to be
    /// a step of the plan. See [`Searcher::folder_resources`].
    pub fn folder_resources(&self, folder: &FolderPath) -> Vec<Resource> {
        self.searcher
            .folder_resources(folder)
            .into_iter()
            .map(|resource| (*resource).clone())
            .collect()
    }

    // ----- Plan ----------------------------------------------------------
    //
    // "The plan" is the plan that runs: while a service runs, its copy in
    // the show; otherwise the plan as prepared. Saving is always of the
    // plan as prepared, which no service changes.

    /// A copy of the plan that runs.
    pub fn plan(&self) -> Plan {
        lock(&self.run).plan().clone()
    }

    /// Whether the plan has no steps, asked without copying it.
    pub fn plan_is_empty(&self) -> bool {
        lock(&self.run).plan().is_empty()
    }

    /// A count that goes up each time the plan that runs changes
    /// ([`Session::revision`]), and as a service starts or ends: asked
    /// to see whether it has, without copying it.
    pub fn plan_revision(&self) -> u64 {
        lock(&self.run).revision()
    }

    /// Edits the plan in place, even while running, kept for undo as
    /// "Edit". See [`Session::edit`]. What is on stage follows: its look,
    /// and how it is laid out. An edit with a name of its own goes
    /// through [`edit_plan_as`](Self::edit_plan_as) or
    /// [`apply_command`](Self::apply_command).
    ///
    /// While a service runs, the edit changes its copy of the plan only,
    /// and goes in its log as the commands that make it
    /// ([`Plan::commands_to`]); the plan's file is left as it was. An
    /// edit no command makes (see there) is refused
    /// then, with the copy left as it was: [`refused_edit`](Self::refused_edit)
    /// says so.
    pub fn edit_plan<R>(&self, f: impl FnOnce(&mut Plan) -> R) -> R {
        self.revise(|session| session.edit(f))
    }

    /// Edits the plan in place, kept for undo as `edit` says. See
    /// [`Session::edit_as`] and [`edit_plan`](Self::edit_plan).
    pub fn edit_plan_as<R>(&self, edit: Edit, f: impl FnOnce(&mut Plan) -> R) -> R {
        self.revise(|session| session.edit_as(&edit, f))
    }

    /// Why the latest edit was refused while a service ran, once: an
    /// edit no command makes can't go into the service's copy.
    pub fn refused_edit(&self) -> Option<&'static str> {
        lock(&self.run).refused.take()
    }

    /// A look at the plan as prepared, without copying it: the one saved,
    /// which a service doesn't change.
    pub fn read_prepared<R>(&self, f: impl FnOnce(&Plan) -> R) -> R {
        f(lock(&self.run).prepared.plan())
    }

    /// A look at the plan, without copying it: `f` can't change it.
    pub fn read_plan<R>(&self, f: impl FnOnce(&Plan) -> R) -> R {
        f(lock(&self.run).plan())
    }

    /// Changes the plan without it being an edit: not kept for undo, and
    /// a saved plan stays counted as saved. See [`Session::amend`].
    pub fn amend_plan<R>(&self, f: impl Fn(&mut Plan) -> R) -> R {
        self.revise(|session| session.amend(f))
    }

    /// Takes the newest edit of the plan back. Returns its name, or
    /// `None` with nothing to undo. See [`Session::undo`]. While a
    /// service runs, of the edits made to its copy.
    pub fn undo(&self) -> Option<String> {
        self.revise(|session| session.undo().map(Into::into))
    }

    /// Does the newest edit undone again. Returns its name, or `None`
    /// with nothing to redo.
    pub fn redo(&self) -> Option<String> {
        self.revise(|session| session.redo().map(Into::into))
    }

    /// What an undo would take back, by name.
    pub fn undo_label(&self) -> Option<String> {
        lock(&self.run)
            .session()
            .history()
            .undo_label()
            .map(Into::into)
    }

    /// What a redo would do again, by name.
    pub fn redo_label(&self) -> Option<String> {
        lock(&self.run)
            .session()
            .history()
            .redo_label()
            .map(Into::into)
    }

    /// The plan before its newest edit: what an undo goes back to.
    pub fn plan_before_edit(&self) -> Option<Plan> {
        lock(&self.run).session().history().before_last().cloned()
    }

    /// A count that goes up with every edit of the plan, one undone
    /// together with the one before it too ([`History::edits`]).
    pub fn plan_edits(&self) -> u64 {
        lock(&self.run).session().history().edits()
    }

    /// Ends a run of edits undone together: the next is undone by itself.
    pub fn seal_edit(&self) {
        lock(&self.run).edit(Session::seal);
    }

    /// The newest edit runs together with the next ones that have
    /// `merge`: a note made, then written in, is undone as one.
    pub fn continue_edit(&self, merge: Merge) {
        lock(&self.run).edit(|session| session.continue_as(merge));
    }

    /// Whether the plan as prepared is other than the one last saved or
    /// opened: its revision isn't the saved one ([`Session::is_dirty`]).
    /// A service never makes it so.
    pub fn plan_is_dirty(&self) -> bool {
        lock(&self.run).prepared.is_dirty()
    }

    /// The plan as prepared, as it is now, is saved, somewhere the engine
    /// doesn't write itself.
    pub fn mark_plan_saved(&self) {
        lock(&self.run).prepared.mark_saved();
    }

    /// The plan as prepared, as it was at `revision`, is saved: written
    /// out from a copy taken then
    /// ([`plan_and_revision`](Self::plan_and_revision)). An edit since
    /// keeps it dirty.
    pub fn mark_plan_saved_at(&self, revision: u64) {
        lock(&self.run).prepared.mark_saved_at(revision);
    }

    /// The plan as prepared's own revision, as
    /// [`plan_and_revision`](Self::plan_and_revision) gives it: it goes up
    /// with each edit before a service, never during one.
    pub fn prepared_revision(&self) -> u64 {
        lock(&self.run).prepared.revision()
    }

    /// A copy of the plan as prepared and its revision, taken together:
    /// to save it and then say which revision was saved. The revision is
    /// the prepared plan's own, which a service never moves: not
    /// [`plan_revision`](Self::plan_revision)'s count.
    pub fn plan_and_revision(&self) -> (Plan, u64) {
        let run = lock(&self.run);
        (run.prepared.plan().clone(), run.prepared.revision())
    }

    /// What a command would do to the plan, with the plan left as it
    /// is: where its rows land, the ids it would give, the spans it would
    /// change. See [`Plan::preview_command`].
    pub fn preview_command(&self, command: &PlanCommand) -> Result<PlanEffect, PlanCommandError> {
        lock(&self.run).plan().preview_command(command)
    }

    /// Makes a command on the plan, whole or not at all, even while
    /// running, and says what it did. See [`Plan::apply_command`]. It is
    /// kept for undo by the name it gives ([`PlanCommand::edit`]); one
    /// refused is not. What is on stage follows, as after
    /// [`edit_plan`](Self::edit_plan).
    pub fn apply_command(&self, command: PlanCommand) -> Result<PlanDelta, PlanCommandError> {
        let edit = command.edit();
        self.edit_plan_as(edit, |plan| plan.apply_command(command))
    }

    /// Carries steps of the plan to `to`. See [`Plan::carry`].
    pub fn carry(&self, steps: &[StepId], to: Place, how: Carry) -> Result<Carried, CarryError> {
        self.edit_plan_as(Edit::new("Move steps"), |plan| plan.carry(steps, to, how))
    }

    /// Puts a new section round the rows from `a` to `b`. See
    /// [`Plan::bracket_over`].
    pub fn bracket_over(
        &self,
        a: StepId,
        b: StepId,
        label: impl Into<String>,
    ) -> Result<StepId, BracketError> {
        self.edit_plan_as(Edit::new("Make section"), |plan| {
            plan.bracket_over(a, b, label)
        })
    }

    /// Takes a section away and leaves its steps where they are. See
    /// [`Plan::unbracket`].
    pub fn unbracket(&self, section: StepId) -> bool {
        self.edit_plan_as(Edit::new("Remove section"), |plan| plan.unbracket(section))
    }

    /// Has a section end at a row, or run on. See [`Plan::reach_section`].
    pub fn reach_section(&self, section: StepId, last: Option<StepId>) -> Result<(), BracketError> {
        self.edit_plan_as(Edit::new("End section"), |plan| {
            plan.reach_section(section, last)
        })
    }

    /// Replaces the plan as prepared. The edits of the plan before are
    /// forgotten, and the new one counts as saved. Outside a service the
    /// place goes back to the start; a service goes on with its copy.
    /// The stage is left alone: what is on keeps the look it went up
    /// with until something else goes on, or the default look is set
    /// again. With nothing on, the stage takes the new plan's look.
    pub fn load_plan(&self, plan: Plan) {
        let mut run = lock(&self.run);
        run.prepared.replace_plan(plan);
        run.restart();
        let mut stage = lock(&self.stage);
        lock(&self.default_look).held = stage.program().is_some();
        self.follow(run.walker(), &mut stage, false);
    }

    /// Sets how the stage looks where the plan doesn't say: the look for
    /// all plans, which a plan's own replaces and its sections and steps
    /// change ([`Plan::look_at`]). The stage takes it at once, even where
    /// it kept an earlier plan's look ([`load_plan`](Self::load_plan)).
    pub fn set_default_look(&self, look: Look) {
        self.revise(|_| {
            *lock(&self.default_look) = DefaultLook { look, held: false };
        });
    }

    /// Loads a plan from a JSON file.
    pub fn open_plan(&self, path: impl AsRef<Path>) -> Result<(), EngineError> {
        self.open_plan_reported(path).map(|_| ())
    }

    /// Loads a plan from a JSON file, with what had to be changed to
    /// read it: empty for a file this version saved. See
    /// [`Plan::from_json_reported`].
    pub fn open_plan_reported(&self, path: impl AsRef<Path>) -> Result<SettleReport, EngineError> {
        let (plan, report) = Plan::load_reported(path)?;
        self.load_plan(plan);
        Ok(report)
    }

    /// Saves the plan as prepared: it is the one saved now. A service's
    /// copy is never saved here ([`show_copy`](Self::show_copy)).
    pub fn save_plan(&self, path: impl AsRef<Path>) -> Result<(), EngineError> {
        let (plan, revision) = self.plan_and_revision();
        plan.save(path)?;
        self.mark_plan_saved_at(revision);
        Ok(())
    }

    /// The step the service is at: where it is on the plan, or on a
    /// detour, the step the way back goes to.
    pub fn current_step(&self) -> Option<Step> {
        lock(&self.run).current().cloned()
    }

    /// The plan's current step, while the stage shows something that
    /// isn't it: a result shown on the fly in the middle of the plan. A
    /// step that blanks the stage is off as long as anything is on. A
    /// live slot or a note has nothing of its own on stage, so it's never
    /// off. Under a sound, what counts is the picture it plays over,
    /// unless the sound is the step's own: a planned sound is on the plan
    /// over whatever picture it found on, an earlier step's or one shown
    /// on the fly.
    pub fn off_plan(&self) -> Option<Step> {
        let run = lock(&self.run);
        let step = run.current()?;
        let stage = lock(&self.stage);
        let state = stage.state();
        let seen = state.picture().or(state.program.as_ref())?;
        let own = state
            .program
            .as_ref()
            .is_some_and(|program| of_step(step, program));
        let off = match &step.action {
            Action::Show { .. } => !own && !step.shows(&seen.resource),
            Action::Blank => true,
            Action::Live { .. } | Action::Note | Action::Section { .. } => false,
        };
        off.then(|| step.clone())
    }

    /// Whether the current step goes on by itself when done: a join
    /// holds it ([`Plan::goes_on`]).
    pub fn goes_on(&self) -> bool {
        goes_on(&lock(&self.run))
    }

    /// When the service began: when its first step was reached, as its
    /// log says, so a service picked up after a crash keeps its clock.
    pub fn started(&self) -> Option<SystemTime> {
        lock(&self.run).show().reached().first().map(|(_, at)| *at)
    }

    /// Which time round a repeating step, span or plan is on: 0 the
    /// first time. A section's heading says it for the span attached to
    /// the section.
    pub fn round_of(&self, of: impl Into<FlowOf>) -> u16 {
        lock(&self.run).session().round_of(of)
    }

    /// Whether the service has reached step `id` yet.
    pub fn reached(&self, id: StepId) -> bool {
        lock(&self.run).show().entered(id).is_some()
    }

    /// The steps that have come already this round of each shuffled span
    /// the step that is on is in.
    pub fn drawn_before(&self) -> Vec<StepId> {
        lock(&self.run).walker().drawn_before()
    }

    /// The road ahead: what comes after the step that is on, in the
    /// order the service will reach it, and when ([`Session::ahead`]).
    pub fn ahead(
        &self,
        length: impl Fn(&Step) -> Duration,
        left: Duration,
        most: usize,
    ) -> Vec<lantern_orchestrator::Coming> {
        let mut run = lock(&self.run);
        let (walker, show) = run.walker_and_show();
        walker.ahead_by(
            &|id| show.entered(id),
            length,
            left,
            SystemTime::now(),
            most,
        )
    }

    /// What going on from the step that is on goes back round: the step
    /// itself, a span or the plan. `None` when it goes forward.
    pub fn follows_back(&self) -> Option<FlowOf> {
        lock(&self.run).walker().follows_back()
    }

    /// Which time round `of` is on, from 0, and of how many: `None` for
    /// one with no number to it.
    pub fn rounds(&self, of: impl Into<FlowOf>) -> (u16, Option<u16>) {
        lock(&self.run).session().rounds(of)
    }

    /// Whether what is on should be cut off now: it is in something
    /// that comes again until a time of day and ends there and then, and
    /// the time has come. Going on then leaves it, fading it out first
    /// where its step fades out; while it fades, it is being cut.
    pub fn cut_now(&self) -> bool {
        let mut run = lock(&self.run);
        run.walker().cut_now() && lock(&self.stage).state().fading_out.is_none()
    }

    /// The time of day, as time since midnight, for a repeat that ends
    /// at one.
    pub fn tell_time(&self, since_midnight: Duration) {
        lock(&self.run).tell_time(since_midnight);
    }

    /// The step that [`next`](Self::next) would move to.
    pub fn up_next(&self) -> Option<Step> {
        lock(&self.run).walker().peek_next().cloned()
    }

    /// How each section of the plan is keeping to its budget, now. `loaded`
    /// gives a step's media length once the app has loaded it. While the
    /// current step's video plays, what's left of it is exact.
    pub fn timing(&self, loaded: &dyn Fn(&Step) -> Option<Duration>) -> Timing {
        let run = lock(&self.run);
        let current = run.current().cloned();
        let current_left = current.as_ref().and_then(|step| {
            let Action::Show { resource } = &step.action else {
                return None;
            };
            let stage = lock(&self.stage);
            let scene = stage
                .program()
                .filter(|scene| scene.resource.shows_same(resource))?;
            let timed = scene.timed()?;
            Some(timed.duration?.saturating_sub(timed.position))
        });
        let show = run.show();
        let entered = |id| show.entered(id);
        timing::timing(
            run.plan(),
            &timing::Clock {
                now: SystemTime::now(),
                current: current.map(|step| step.id),
                entered: &entered,
                current_left,
                loaded,
                of_day: run.session().time_of_day(),
            },
        )
    }

    // ----- The service -----------------------------------------------------

    /// Keeps each service from now on as a file in `store`
    /// (`<data>/lantern/shows/` in the app), so one cut short can be
    /// picked up ([`resume_show`](Self::resume_show)).
    pub fn keep_shows(&self, store: ShowStore) {
        lock(&self.run).set_store(Some(store));
    }

    /// Where services are kept, if they are.
    pub fn show_store(&self) -> Option<ShowStore> {
        lock(&self.run).store().cloned()
    }

    /// Starts a service of the plan as prepared, whose file is `path` if
    /// it has one: a show is recorded from here on, and edits go to its
    /// copy of the plan. A service running is ended first. Nothing goes
    /// on stage: the service waits at its start.
    pub fn start_show(&self, path: Option<PathBuf>) -> Result<ShowId, EngineError> {
        let mut run = lock(&self.run);
        let id = run.start(path, None)?;
        self.follow(run.walker(), &mut lock(&self.stage), false);
        Ok(id)
    }

    /// Starts a service with no plan: an unnamed one grows in its copy,
    /// a step for each thing shown ([`Engine::show_copy`]). A service
    /// running is ended first.
    pub fn start_show_without_plan(&self) -> Result<ShowId, EngineError> {
        let mut run = lock(&self.run);
        let id = run.start(None, Some(Plan::new("")))?;
        self.follow(run.walker(), &mut lock(&self.stage), false);
        Ok(id)
    }

    /// The newest service that never ended, as a crash leaves it, kept
    /// where services are ([`keep_shows`](Self::keep_shows)). Refused
    /// where their folder can't be read, and with [`ShowError::Newer`]
    /// where the newest that may not have ended was kept by a newer
    /// version: it can't be picked up here, and no older one is offered
    /// in its place.
    pub fn unfinished_show(&self) -> Result<Option<Show>, ShowError> {
        let Some(store) = self.show_store() else {
            return Ok(None);
        };
        let running = self.show_id();
        let found = store.latest_unfinished()?.map(|(show, _)| show);
        Ok(found.filter(|show| Some(show.id()) != running.as_ref()))
    }

    /// Whether a service of a plan someone made runs: not one with no
    /// plan, that grows one ([`start_show_without_plan`](Self::start_show_without_plan)).
    pub fn runs_a_plan(&self) -> bool {
        lock(&self.run).runs_a_plan()
    }

    /// Goes on with the service `id`, as after a crash: its place, its
    /// way back, its copy of the plan and its clock are as its log left
    /// them. Audio or video that was playing is held where it was last
    /// known to be. Nothing goes on stage until
    /// [`pick_up`](Self::pick_up). A service running is ended first.
    pub fn resume_show(&self, id: &ShowId) -> Result<(), EngineError> {
        let mut run = lock(&self.run);
        run.resume(id)?;
        self.follow(run.walker(), &mut lock(&self.stage), false);
        Ok(())
    }

    /// Ends the service: `Ended` goes in its log, and the plan as
    /// prepared runs again, as it was before the service. Its copy, with
    /// the edits made during it, stays in its log ([`Show::plan`]), and
    /// whether to keep them is answered later
    /// ([`answer_show`](Self::answer_show)). The stage is left alone.
    pub fn end_show(&self) {
        let mut run = lock(&self.run);
        run.end();
        self.follow(run.walker(), &mut lock(&self.stage), false);
    }

    /// Records the operator's `answer` about the changes the show `id`
    /// made to its copy of the plan: in the service running, if it is
    /// that show (a plan grown kept during it), as every event of a
    /// service is (kept in memory if its file can no longer be written,
    /// which [`show_trouble`](Self::show_trouble) says); else at the end
    /// of the show's file, refused if it can't be written there. The
    /// show, with it.
    pub fn answer_show(&self, id: &ShowId, answer: Answer) -> Result<Show, EngineError> {
        let mut run = lock(&self.run);
        if run.in_service() && run.show().id() == id {
            run.record(answer.into());
            return Ok(run.show().clone());
        }
        let store = run
            .store()
            .cloned()
            .ok_or_else(|| ShowError::NotAShow("no shows are kept".to_owned()))?;
        drop(run);
        Ok(store.answer(id, SystemTime::now(), answer)?)
    }

    /// The shows that ended with changes to their plan not answered yet
    /// ([`Show::waits_for_answer`]), newest first, kept where services
    /// are ([`keep_shows`](Self::keep_shows)).
    pub fn shows_waiting(&self) -> Vec<Show> {
        self.show_store()
            .and_then(|store| store.waiting().ok())
            .unwrap_or_default()
    }

    /// The service's copy of its plan, with every edit made during it.
    /// `None` outside a service.
    pub fn show_copy(&self) -> Option<Plan> {
        let run = lock(&self.run);
        run.in_service().then(|| run.plan().clone())
    }

    /// The service running, or the idle show outside one: its log and
    /// everything folded from it.
    pub fn show(&self) -> Show {
        lock(&self.run).show().clone()
    }

    /// The id of the service running, if one is.
    pub fn show_id(&self) -> Option<ShowId> {
        let run = lock(&self.run);
        run.in_service().then(|| run.show().id().clone())
    }

    /// The file the service is kept in, while it is.
    pub fn show_file(&self) -> Option<PathBuf> {
        lock(&self.run).file().map(Path::to_path_buf)
    }

    /// Why the service's file stopped being written, if it did: the
    /// service goes on, kept in memory only from then on.
    pub fn show_trouble(&self) -> Option<String> {
        lock(&self.run).trouble.clone()
    }

    /// How long the service has run, by its log: a service picked up
    /// after a crash counts from when it started. Zero outside one.
    pub fn elapsed(&self) -> Duration {
        let run = lock(&self.run);
        match run.in_service() {
            true => run.show().elapsed(SystemTime::now()),
            false => Duration::ZERO,
        }
    }

    /// Everything taken onto the stage in the show, oldest first, with
    /// the step it was shown for: what was shown, for usage reports and
    /// the list of what Live showed.
    pub fn takes(&self) -> Vec<Shown> {
        lock(&self.run)
            .show()
            .takes()
            .map(|take| Shown {
                at: take.at,
                resource: take.resource.clone(),
                step: take.step,
                from: take.from,
            })
            .collect()
    }

    /// How many things were taken onto the stage for `step` in the show
    /// ([`takes`](Self::takes)): what a live slot has shown.
    pub fn shown_in(&self, step: StepId) -> usize {
        let run = lock(&self.run);
        run.show()
            .takes()
            .filter(|take| take.step == Some(step))
            .count()
    }

    /// What Enter on a search result does here: shows it at once where
    /// no plan someone made is running, or the step is a slot for
    /// searching; else lines it up, for a second Enter to show.
    pub fn on_enter(&self) -> Enter {
        let run = lock(&self.run);
        let slot = run
            .current()
            .is_some_and(|step| matches!(step.action, Action::Live { .. }));
        match run.runs_a_plan() && !slot {
            true => Enter::LineUp,
            false => Enter::Show,
        }
    }

    /// Whether a service taken up again ([`resume_show`](Self::resume_show))
    /// still waits to be picked up: nothing was done since, and nothing
    /// is on stage.
    pub fn waits_to_pick_up(&self) -> bool {
        lock(&self.run).held
    }

    /// Where the show is: the step, what is on and where in it. Outside a
    /// service, the idle show's.
    pub fn place(&self) -> Spot {
        lock(&self.run).show().place().clone()
    }

    /// Where "back to the plan" goes, held as it was left: the step,
    /// what was on and where it was. `None` while on the plan.
    pub fn return_point(&self) -> Option<Spot> {
        lock(&self.run).show().return_point().cloned()
    }

    // ----- Running the plan ----------------------------------------------

    /// The "next" button: the next frame of what's on stage if there is one,
    /// otherwise the next step of the plan. Under a sound, the frames are
    /// those of the picture it plays over.
    ///
    /// While the stage is black it only lifts the black, onto the same
    /// picture: nothing moves on behind the black ([`Moved::Lifted`]).
    ///
    /// A step that fades out ([`Fade::fade_out`]) and still has something
    /// on stage fades it out first: the plan goes on once the stage says
    /// it has faded ([`faded`](Self::faded)). Pressed again while it
    /// fades, it goes on at once.
    pub fn next(&self) -> Moved {
        self.step_on(true)
    }

    /// The plan going on by itself, a step's time up, its own sound or
    /// video ended ([`report`](Self::report)) or a repeat cut off at its
    /// time of day: as [`next`](Self::next), except that a document whose
    /// pages the stage hasn't counted yet is one page, the one its step's
    /// time was given to. It goes on, rather than turn to a page that may
    /// not be there and couldn't show yet (#471).
    pub fn go_on_by_itself(&self) -> Moved {
        self.step_on(false)
    }

    /// [`next`](Self::next); `uncounted`: whether it turns a page of a
    /// document the stage hasn't counted yet.
    fn step_on(&self, uncounted: bool) -> Moved {
        self.operate(Doing::Plan, |act, stage| {
            if lift(stage) {
                return Moved::Lifted;
            }
            let turns = uncounted || stage.state().picture().is_none_or(|on| !on.uncounted());
            if turns && stage.next_frame() {
                return Moved::Frame(current_frame(stage));
            }
            if stage.state().fading_out.is_none()
                && let Some(fade) = act
                    .session
                    .current()
                    .and_then(|step| how_it_fades_out(step, stage.state()))
            {
                stage.fade_out(fade);
                return Moved::FadingOut(fade.over);
            }
            self.go_on(act.session, stage)
        })
    }

    /// The stage has faded out what was on, `scene` on program, as it was
    /// told to: that comes off, and the plan goes on from the step that
    /// put it there. Where the operator went to another step meanwhile,
    /// one that leaves the stage as it is, the plan stays there. Ignored,
    /// returning `false`, when that scene isn't on program or isn't
    /// fading out any more: something else was put on.
    pub fn faded(&self, scene: SceneId) -> bool {
        self.operate(Doing::Plan, |act, stage| {
            let state = stage.state();
            let due = state.fading_out.is_some()
                && stage.program().is_some_and(|program| program.id == scene);
            if !due {
                return false;
            }
            let from_here = act.session.current().is_some_and(|step| {
                [state.program.as_ref(), state.under.as_ref()]
                    .into_iter()
                    .flatten()
                    .any(|scene| of_step(step, scene))
            });
            match from_here {
                true => {
                    self.go_on(act.session, stage);
                }
                false => take_off(stage),
            }
            true
        })
    }

    /// The "back" button: the previous frame, otherwise the previous
    /// step. While the stage is black it only lifts the black, as
    /// [`next`](Self::next) does.
    pub fn prev(&self) -> Moved {
        self.operate(Doing::Plan, |act, stage| {
            if lift(stage) {
                return Moved::Lifted;
            }
            if stage.prev_frame() {
                return Moved::Frame(current_frame(stage));
            }
            match act.session.prev().cloned() {
                Some(step) => {
                    self.perform(act.session, stage, &step);
                    Moved::Step(step.id)
                }
                None => Moved::Nothing,
            }
        })
    }

    /// Jumps to a step and performs it.
    pub fn go_to(&self, id: StepId) -> Result<(), EngineError> {
        self.operate(Doing::Plan, |act, stage| {
            let step = act
                .session
                .goto(id)
                .cloned()
                .ok_or(EngineError::UnknownStep(id))?;
            self.perform(act.session, stage, &step);
            Ok(())
        })
    }

    /// Back to the plan after showing things on the fly: to exactly
    /// where the detour left it ([`Show::return_point`]), the step, the
    /// frame, and the point on its timeline. Audio or video comes back
    /// paused there, for the operator to play on. Where the stage had
    /// been cleared before the detour, it comes back cleared. With no
    /// detour, the step that is on is shown again as the plan has it,
    /// from its start; so is the step left before the detour's own, where
    /// an edit removed that. Returns the step, or `None` before the plan
    /// has started, with nothing changed.
    pub fn back_to_plan(&self) -> Option<StepId> {
        self.operate(Doing::Back, |act, stage| {
            // The session stands at the step that stands for the way back.
            let Some(back) = run::way_back(act.show, act.session.plan()).cloned() else {
                // No detour, or its step is gone: the step that is on,
                // shown again as the plan has it now, as after its words
                // were changed.
                let step = act.session.current().cloned()?;
                self.perform(act.session, stage, &step);
                return Some(step.id);
            };
            let step = back.step?;
            let at = back.media_at(SystemTime::now()).unwrap_or_default();
            match &back.resource {
                Some(resource) => {
                    let of = act.session.plan().get(step).cloned();
                    self.show_held(act.session, stage, of.as_ref(), resource, back.frame, at);
                }
                None => stage.clear(),
            }
            Some(step)
        })
    }

    /// After a restart, puts back on stage what the service's log says
    /// was on: the same frame, audio or video paused where it was, and
    /// black if it was. Nothing new goes in the log: it says so already.
    /// Returns whether anything was put back.
    pub fn pick_up(&self) -> bool {
        self.operate(Doing::PickUp, |act, stage| {
            // Only once, before anything else is done: after that the
            // stage is the operator's, and the log says what it shows.
            if !act.held {
                return false;
            }
            let place = act.show.place().clone();
            let black = act.show.is_black();
            let Some(resource) = &place.resource else {
                stage.set_blackout(black);
                return false;
            };
            let at = place.media_at(SystemTime::now()).unwrap_or_default();
            let of = place
                .step
                .and_then(|step| act.session.plan().get(step).cloned());
            self.show_held(act.session, stage, of.as_ref(), resource, place.frame, at);
            stage.set_blackout(black);
            true
        })
    }

    /// Undoes the latest take: puts back what was on stage before it,
    /// held as it was then, at its frame, audio or video paused where it
    /// was ([`Show::before_last_take`]). It is a take itself, from what
    /// was shown earlier, so undoing again puts back what it took off;
    /// but putting back an empty stage clears it, which is no take: after
    /// any emptied stage there is nothing more to undo.
    /// Returns what it put back, as [`undo_take_label`](Self::undo_take_label)
    /// said; `None` with nothing taken yet, or since the stage was emptied.
    pub fn undo_take(&self) -> Option<String> {
        self.operate(Doing::Undo, |act, stage| {
            let before = act.show.before_last_take()?.clone();
            let label = run::describe(&before, SystemTime::now());
            match &before.resource {
                Some(resource) => {
                    let at = before.media_at(SystemTime::now()).unwrap_or_default();
                    let of = before
                        .step
                        .and_then(|step| act.session.plan().get(step).cloned());
                    self.show_held(act.session, stage, of.as_ref(), resource, before.frame, at);
                }
                None => stage.clear(),
            }
            Some(label)
        })
    }

    /// What [`undo_take`](Self::undo_take) would put back, said as the
    /// operator would: "page 1 of Sermon Notes", "10,000 Reasons at
    /// 3:12", "an empty stage". `None` with nothing taken yet, or since
    /// the stage was emptied.
    pub fn undo_take_label(&self) -> Option<String> {
        let run = lock(&self.run);
        let before = run.show().before_last_take()?;
        Some(run::describe(before, SystemTime::now()))
    }

    /// Rewinds the plan to "not started", outside a service. Nothing
    /// goes on or off stage. A service keeps its place: end it first.
    pub fn rewind(&self) {
        let mut run = lock(&self.run);
        run.restart();
        self.follow(run.walker(), &mut lock(&self.stage), false);
    }

    /// Adds a step to the plan right after `after`, or, without one, after
    /// the current step (at the end before the service starts).
    pub fn add(&self, after: Option<StepId>, label: impl Into<String>, action: Action) -> StepId {
        self.revise(|session| session.insert_after(after, label, action))
    }

    /// Adds a step showing each of `resources`, one after another from
    /// where [`add`](Self::add) puts one, as one edit. Returns their ids.
    pub fn add_resources(&self, after: Option<StepId>, resources: &[Resource]) -> Vec<StepId> {
        let steps = resources
            .iter()
            .map(|resource| {
                let action = Action::Show {
                    resource: resource.clone(),
                };
                (resource.title.clone(), action)
            })
            .collect();
        self.revise(|session| session.insert_all_after(after, steps))
    }

    /// Adds a step showing `resource`, titled after it. See [`add`](Self::add).
    pub fn add_resource(&self, after: Option<StepId>, resource: &Resource) -> StepId {
        let action = Action::Show {
            resource: resource.clone(),
        };
        self.add(after, resource.title.clone(), action)
    }

    // ----- The stage, operator side --------------------------------------

    /// Lines a resource up in preview (dashboard only).
    pub fn preview(&self, resource: Arc<Resource>) {
        self.control(|stage| stage.preview(resource));
    }

    /// Lines a resource up in preview at one of its frames.
    pub fn preview_at(&self, resource: Arc<Resource>, frame: usize) {
        self.control(|stage| stage.preview_at(resource, frame));
    }

    /// Empties the preview.
    pub fn clear_preview(&self) {
        self.control(Showman::clear_preview);
    }

    /// Puts the preview on stage, as found by a search. Returns `false`
    /// if the preview was empty.
    pub fn take(&self) -> bool {
        self.take_from(TakenFrom::Search)
    }

    /// Puts the preview on stage, taken from `from`. Returns `false` if
    /// the preview was empty.
    pub fn take_from(&self, from: TakenFrom) -> bool {
        self.operate(Doing::Off(from), |_, stage| stage.take())
    }

    /// Puts a resource on stage right away, off-plan. Your place in the
    /// plan is kept. In a live slot it is shown for the slot; in a
    /// service with no plan, it is a step of the plan that grows.
    pub fn show_now(&self, resource: Arc<Resource>) {
        self.show_now_from(resource, 0, TakenFrom::Search);
    }

    /// [`show_now`](Self::show_now), starting at `frame` of something
    /// shown in frames.
    pub fn show_now_at(&self, resource: Arc<Resource>, frame: usize) {
        self.show_now_from(resource, frame, TakenFrom::Search);
    }

    /// [`show_now_at`](Self::show_now_at), taken from `from`.
    pub fn show_now_from(&self, resource: Arc<Resource>, frame: usize, from: TakenFrom) {
        self.operate(Doing::Off(from), |_, stage| stage.show_at(resource, frame));
    }

    /// Empties the stage. The plan cursor doesn't move.
    pub fn clear(&self) {
        self.control(Showman::clear);
    }

    /// Turns blackout on or off. Pressing it twice stays black.
    pub fn set_blackout(&self, on: bool) {
        self.control(|stage| stage.set_blackout(on));
    }

    /// Flips blackout. Returns the new value.
    pub fn toggle_blackout(&self) -> bool {
        self.control(Showman::toggle_blackout)
    }

    /// Jumps to a stanza, page or slide. Returns `false` if it doesn't
    /// exist; any page may while a document's pages are still being
    /// counted, and the count brings one past the end back to the last.
    /// While the stage is black, it lifts the black onto it: what the
    /// audience sees next is what was just chosen.
    pub fn goto_frame(&self, frame: usize) -> bool {
        self.control(|stage| {
            let went = stage.goto_frame(frame);
            if went {
                stage.set_blackout(false);
            }
            went
        })
    }

    /// Turns to the next stanza, page or slide of what is seen, and
    /// leaves the plan where it is. Returns `false` at the last one, and
    /// for something with none. While the stage is black it only lifts
    /// the black, onto the same slide, as [`next`](Self::next) does.
    pub fn next_frame(&self) -> bool {
        self.control(|stage| lift(stage) || stage.next_frame())
    }

    /// Turns back one stanza, page or slide of what is seen, and leaves
    /// the plan where it is. Returns `false` at the first one. While the
    /// stage is black it only lifts the black.
    pub fn prev_frame(&self) -> bool {
        self.control(|stage| lift(stage) || stage.prev_frame())
    }

    /// Plays the program; from the end, replays it. Returns `false` if the
    /// program has no timeline.
    pub fn play(&self) -> bool {
        self.control(Showman::play)
    }

    /// Pauses the program. Returns `false` if it has no timeline.
    pub fn pause(&self) -> bool {
        self.control(Showman::pause)
    }

    /// The play/pause button. Returns `false` if the program has no timeline.
    pub fn toggle_playback(&self) -> bool {
        self.control(Showman::toggle_playback)
    }

    /// Jumps the program's timeline, clamped to its duration when known.
    /// Returns `false` if it has no timeline.
    pub fn seek(&self, position: Duration) -> bool {
        self.control(|stage| stage.seek(position))
    }

    // ----- The stage, window side ----------------------------------------

    /// A snapshot of the stage, for a one-off read. To follow the stage, use
    /// [`subscribe`](Self::subscribe).
    pub fn stage(&self) -> StageState {
        lock(&self.stage).state().clone()
    }

    /// The stage now and every change after it, taken under one lock. Start
    /// from `feed.state` and apply each event from `feed.events` with
    /// [`StageState::apply`].
    pub fn subscribe(&self) -> StageFeed {
        lock(&self.stage).subscribe()
    }

    /// What a renderer learned about a scene: page count, timeline,
    /// position, end, failure. Ignored, returning `false`, if the scene has
    /// left the stage or the report doesn't apply to it. A timeline found
    /// in what is on program, or its end, goes in the show's log; a
    /// position doesn't, as the log runs its own clock.
    ///
    /// When the current step's video ends and the step goes on by itself
    /// ([`Plan::goes_on`]), the plan moves to its next step, with no
    /// fade: it is over. So does the end of the step's own sound playing
    /// apart, under a picture with no end of its own. Not while the stage
    /// is black: nothing moves on behind the black.
    pub fn report(&self, scene: SceneId, report: MediaReport) -> bool {
        let ended = report == MediaReport::Ended;
        let mut run = lock(&self.run);
        let mut stage = lock(&self.stage);
        let before = stage.program().filter(|on| on.id == scene).cloned();
        let applied = stage.report(scene, report);
        if !applied {
            return false;
        }
        run.derive_report(before.as_ref(), stage.program());
        run.beat(stage.program());
        let go_on = ended && !stage.state().blackout && self.goes_on_after(&run, &stage, scene);
        drop(stage);
        drop(run);
        if go_on {
            self.go_on_by_itself();
        }
        true
    }

    /// Whether `scene` is what the current step plays, and that step goes
    /// on by itself: its own on program, or its sound apart from the
    /// program while what is seen has no end of its own.
    fn goes_on_after(&self, run: &Run, stage: &Showman, scene: SceneId) -> bool {
        let Some(step) = run.current().filter(|_| goes_on(run)) else {
            return false;
        };
        let Action::Show { resource } = &step.action else {
            return false;
        };
        let accompanying = *lock(&self.accompanying);
        let apart = [accompanying.bed, accompanying.track].contains(&Some((scene, step.id)));
        match stage.program() {
            Some(program) if program.id == scene => program.resource.shows_same(resource),
            Some(program) => apart && program.timed().is_none(),
            None => apart,
        }
    }

    /// The sound playing apart from the program that the plan put on, and
    /// the step it is of: the current step's own, or one an earlier step
    /// set that keeps going under it.
    pub fn plays_apart(&self) -> Option<(SceneId, StepId)> {
        lock(&self.accompanying).bed
    }

    /// The background track the plan put on, and the step that set it
    /// ([`StepSound::is_background`]).
    pub fn background(&self) -> Option<(SceneId, StepId)> {
        lock(&self.accompanying).track
    }

    // ----- The one door --------------------------------------------------

    /// Runs an operator action with both locks, the run first. This is
    /// the only place both are taken for an action, so the lock order
    /// lives here.
    ///
    /// The show's log is derived, not called. What `f` did to the stage
    /// goes in it as what `doing` says it is ([`Run::derive`]): a scene on
    /// program that wasn't there before (by id, so showing the same
    /// resource again counts) is a take, of the step the plan moved to or
    /// off the plan; a frame, a play, a pause, a seek, black or a clear
    /// is what it is; a step reached that put nothing new on is reached.
    fn operate<R>(&self, doing: Doing, f: impl FnOnce(&mut Act<'_>, &mut Showman) -> R) -> R {
        let mut run = lock(&self.run);
        let mut stage = lock(&self.stage);
        let held = std::mem::take(&mut run.held);
        let before = Seen::of(&stage);
        let was_at = run.at();
        let program = stage.program().map(|scene| scene.id);
        let (session, show) = run.walker_and_show();
        let result = f(
            &mut Act {
                session,
                show,
                held,
            },
            &mut stage,
        );
        let fresh = stage.program().map(|scene| scene.id) != program;
        run.derive(doing, &before, was_at, &stage);
        let walker = run.walker();
        self.follow(walker, &mut stage, fresh);
        let mut accompanying = lock(&self.accompanying);
        accompany(walker, &mut stage, &mut accompanying.bed);
        accompany_track(walker, &mut stage, &mut accompanying.track);
        mute(walker, &mut stage, &accompanying);
        result
    }

    /// An off-plan operator action on the stage alone. Anything it puts on
    /// program is a take found by a search.
    fn control<R>(&self, f: impl FnOnce(&mut Showman) -> R) -> R {
        self.operate(Doing::Off(TakenFrom::Search), |_, stage| f(stage))
    }

    /// Changes the plan, or the place in it, without putting anything on
    /// stage ([`Run::edit`]). What is on follows: its look, and how it is
    /// laid out.
    fn revise<R>(&self, f: impl FnOnce(&mut Session) -> R) -> R {
        let mut run = lock(&self.run);
        let result = run.edit(f);
        self.follow(run.walker(), &mut lock(&self.stage), false);
        result
    }

    /// Has what is on stage follow the plan after a change to either:
    /// its look, and how it is laid out. `fresh`: something else is on.
    fn follow(&self, session: &Session, stage: &mut Showman, fresh: bool) {
        self.dress(session, stage, fresh);
        lay_out(session, stage);
    }

    /// Keeps the stage's look with the plan: that of the step the session
    /// is at ([`Plan::look_at`]), or before it starts the plan's own. A
    /// look held for what was on when another plan was opened stays,
    /// until `fresh` says something else is on or about to be.
    fn dress(&self, session: &Session, stage: &mut Showman, fresh: bool) {
        let mut default = lock(&self.default_look);
        default.held &= !fresh;
        if default.held {
            return;
        }
        let plan = session.plan();
        stage.set_look(match session.current_index() {
            Some(at) => plan.look_at(at, &default.look),
            None => plan.look.clone().unwrap_or_else(|| default.look.clone()),
        });
    }

    /// Makes a step take effect on stage.
    fn perform(&self, session: &Session, stage: &mut Showman, step: &Step) {
        match &step.action {
            Action::Show { resource } => match &step.picture {
                Picture::Own => self.put_on(session, stage, step, resource, 0),
                // Another picture in its place; its own sound plays apart.
                Picture::File(picture) => self.put_on(session, stage, step, picture, 0),
                Picture::Keep => {}
                Picture::Black => stage.blank(),
            },
            Action::Blank => stage.clear(),
            // Live slots and notes leave the stage as the operator left it, and
            // the session never stops on a section marker.
            Action::Live { .. } | Action::Note | Action::Section { .. } => {}
        }
    }

    /// Puts what the current step `step` shows on stage at `frame`, laid
    /// out as the step says. The step's look goes first, so a stage never
    /// fits what comes on to the look of what was on before it.
    fn put_on(
        &self,
        session: &Session,
        stage: &mut Showman,
        step: &Step,
        resource: &Resource,
        frame: usize,
    ) {
        self.dress(session, stage, true);
        stage.show_with_layout(
            Arc::new(resource.clone()),
            frame,
            step.fade.fade_in,
            step.layout.clone(),
        );
    }

    /// Puts `resource` back on stage held still, at `frame`, its
    /// timeline paused `at`: laid out, and coming up, as `step` says
    /// where it is the step's own, else alone and at once.
    fn show_held(
        &self,
        session: &Session,
        stage: &mut Showman,
        step: Option<&Step>,
        resource: &Resource,
        frame: usize,
        at: Duration,
    ) {
        self.dress(session, stage, true);
        let own = step.filter(|step| step.shows(resource));
        let layout = own.map_or(Layout::One, |step| step.layout.clone());
        let fade_in = own.and_then(|step| step.fade.fade_in);
        stage.show_held(Arc::new(resource.clone()), frame, at, fade_in, layout);
    }

    /// Moves the session to its next step and performs it. What was fading
    /// out comes off first, so a step that leaves the stage as it is (a
    /// note, a live slot) doesn't bring it back.
    fn go_on(&self, session: &mut Session, stage: &mut Showman) -> Moved {
        take_off(stage);
        match session.next().cloned() {
            Some(step) => {
                self.perform(session, stage, &step);
                Moved::Step(step.id)
            }
            None => Moved::Nothing,
        }
    }
}

/// What an operator action gets to work with: the plan's walk, standing
/// at the service's place, and the show as it was before the action.
struct Act<'a> {
    session: &'a mut Session,
    show: &'a Show,
    /// The service was taken up again and waited to be picked up.
    held: bool,
}

/// Something taken onto the stage during the show, with the step it was
/// shown for ([`Engine::takes`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// When.
    pub at: SystemTime,
    /// What.
    pub resource: Resource,
    /// The step it was shown for; `None` off the plan.
    pub step: Option<StepId>,
    /// Where it was taken from.
    pub from: TakenFrom,
}

/// Lifts the black, if the stage is black: whether it was.
fn lift(stage: &mut Showman) -> bool {
    let black = stage.state().blackout;
    if black {
        stage.set_blackout(false);
    }
    black
}

/// Whether the service's current step goes on by itself when done.
fn goes_on(run: &Run) -> bool {
    run.at()
        .and_then(|at| run.plan().position(at))
        .is_some_and(|at| run.plan().goes_on(at))
}

/// How the stage looks where the plan doesn't say, and whether what is
/// on stage keeps the look it went up with instead.
#[derive(Debug, Default)]
struct DefaultLook {
    /// The look for all plans: a plan's own replaces it.
    look: Look,
    /// Another plan was opened with something on stage: what is there
    /// keeps its look until something else goes on.
    held: bool,
}

/// Keeps how what is seen is laid out with the plan: as the current step
/// says ([`Layout`]) while it is what that step shows, and alone
/// otherwise, so something shown off the plan is never laid out.
fn lay_out(session: &Session, stage: &mut Showman) {
    let Some(seen) = stage.state().picture() else {
        return;
    };
    let layout = session
        .current()
        .filter(|step| step.shows(&seen.resource))
        .map_or(Layout::One, |step| step.layout.clone());
    let id = seen.id;
    stage.set_layout(id, layout);
}

/// Takes off what was fading out, if anything was: the picture with what
/// plays over it, or the sound alone, leaving the picture under it.
fn take_off(stage: &mut Showman) {
    match stage.state().fading_out.map(|fade| fade.picture) {
        Some(true) => stage.clear(),
        Some(false) => {
            stage.lift_sound();
        }
        None => {}
    }
}

/// Whether `scene` is what `step` shows, or the sound it plays with that:
/// as the step has it now, so a text shown before its words were changed
/// is not ([`Resource::shows_same`]).
fn of_step(step: &Step, scene: &Scene) -> bool {
    match &step.action {
        Action::Show { resource } => {
            resource.shows_same(&scene.resource)
                || step
                    .sound
                    .as_ref()
                    .is_some_and(|sound| sound.resource.shows_same(&scene.resource))
        }
        _ => false,
    }
}

/// How what `step` has on stage fades out as the plan goes on from it:
/// its picture with what plays over it, or its sound alone over another
/// step's picture. `None` where it goes at once: it doesn't fade out,
/// nothing of it is on stage, or what is on has ended or failed.
fn how_it_fades_out(step: &Step, stage: &StageState) -> Option<FadeOut> {
    let over = step.fade.fade_out?;
    let Action::Show { resource } = &step.action else {
        return None;
    };
    // What it shows: its own, or another picture in its place.
    let shows = match &step.picture {
        Picture::Own => Some(resource),
        Picture::File(picture) => Some(picture),
        Picture::Keep | Picture::Black => None,
    };
    let picture = shows.is_some_and(|shows| {
        stage
            .picture()
            .is_some_and(|seen| seen.resource.shows_same(shows) && still_on(seen))
    });
    let sound = stage
        .program
        .as_ref()
        .is_some_and(|on| on.sounds_only() && of_step(step, on) && still_on(on));
    // Or what it plays apart from the program.
    let apart = stage.bed.as_ref().is_some_and(|bed| {
        still_on(bed)
            && (bed.resource.shows_same(resource)
                || step
                    .sound
                    .as_ref()
                    .is_some_and(|sound| sound.resource.shows_same(&bed.resource)))
    });
    (picture || sound || apart).then_some(FadeOut { over, picture })
}

/// Whether a scene still shows or plays something: not one that has
/// failed, nor a timeline that has ended.
fn still_on(scene: &Scene) -> bool {
    match &scene.media {
        Media::Timed(timed) => timed.playback != Playback::Ended,
        Media::Failed { .. } => false,
        Media::Frames { .. } => true,
    }
}

/// The sound `step` plays apart from the program, when it is due: its
/// own sound set to another file, from the slide it starts at; or, with
/// another picture in place of its own, its own sound. `None` with
/// neither, or before that slide.
fn sound_of(step: &Step, stage: &Showman) -> Option<Resource> {
    let Action::Show { resource } = &step.action else {
        return None;
    };
    match (&step.sound, &step.picture) {
        // A background track plays as one ([`accompany_track`]).
        (Some(sound), _) if sound.is_background() => None,
        // Over its own picture, from its slide; not over what the
        // operator put on instead.
        (Some(sound), Picture::Own) => {
            let program = stage.program()?;
            let due = program.resource.shows_same(resource) && program.frame() >= sound.from;
            due.then(|| sound.resource.clone())
        }
        (Some(sound), _) => Some(sound.resource.clone()),
        (None, Picture::Own) => None,
        (None, _) => (!step.silent && has_sound(resource)).then(|| resource.clone()),
    }
}

/// Whether `resource` has a sound of its own: a video or a sound.
fn has_sound(resource: &Resource) -> bool {
    matches!(resource.kind, Kind::Video | Kind::Audio)
}

/// Whether `step` makes a sound of its own as it goes on: a video or a
/// sound, heard, or a sound set in place of its own.
fn sounds(step: &Step) -> bool {
    match &step.action {
        Action::Show { resource } => step.sound.is_some() || (!step.silent && has_sound(resource)),
        _ => false,
    }
}

/// How long a sound that keeps going takes to fade out under a step with
/// a sound of its own, in seconds.
const MEETS_FADE: u64 = 2;

/// Keeps what plays apart from the program with the plan, after anything
/// the operator did ([`StepSound`], [`Picture`]):
///
/// - the current step's sound apart, when it has one ([`sound_of`]), in
///   place of the sound of what it shows, coming up with its fade in;
/// - else one an earlier step started that keeps going to here
///   ([`StepSound::until`]): under a step with a sound of its own, as it
///   says ([`Meets`]);
/// - else none: it goes, over the program's fade out when there is one.
///
/// `playing` is the sound this put on, and the step it is of. Going on
/// from that step to one that leaves the stage as it is, what it showed
/// stays as it was, silent; back before the slide the sound starts from,
/// the step's own sound is heard again.
fn accompany(session: &Session, stage: &mut Showman, playing: &mut Option<(SceneId, StepId)>) {
    let bed = stage.state().bed.as_ref().map(|scene| scene.id);
    if playing.is_some_and(|(sound, _)| Some(sound) != bed) {
        *playing = None;
    }
    let Some(current) = session.current() else {
        if playing.take().is_some() {
            stage.lift_bed(None);
        }
        return;
    };
    let plan = session.plan();
    // The current step's own, or one that keeps going to here. With a fade
    // of its own it goes as soon as what is seen begins to fade out.
    let fading = stage.state().fading_out.is_some();
    let own = sound_of(current, stage)
        .filter(|_| !(fading && current.sound_fade.is_some()))
        .map(|sound| (sound, current.id));
    let kept = playing.and_then(|(_, owner)| {
        let from = plan.get(owner)?;
        let sound = from.sound.as_ref()?;
        let (at, here, until) = (
            plan.position(owner)?,
            plan.position(current.id)?,
            plan.position(sound.until?)?,
        );
        (at < here && here <= until).then_some((from, sound))
    });
    let wanted = match (own, kept) {
        (Some(own), _) => Some(own),
        (None, Some((from, sound))) => {
            (!sounds(current)).then(|| (sound.resource.clone(), from.id))
        }
        (None, None) => None,
    };
    // It goes over its own fade out, else as what it played with goes,
    // or as the step it meets says.
    let meets_fade = kept
        .filter(|(_, sound)| sound.meets == Meets::Fade)
        .and_then(|_| FadeTime::from_secs(MEETS_FADE));
    let own_fade = playing
        .and_then(|(_, owner)| plan.get(owner))
        .and_then(|owner| owner.sound_fade);
    let going = match own_fade {
        Some(fade) => fade.fade_out.or(meets_fade),
        None => stage
            .state()
            .fading_out
            .map(|fade| fade.over)
            .or(meets_fade),
    };
    match (wanted, *playing) {
        (Some((_, owner)), Some((_, of))) if owner == of => {}
        (Some((sound, owner)), _) => {
            let fade_in = (owner == current.id)
                .then(|| current.sound_fade.unwrap_or(current.fade).fade_in)
                .flatten();
            stage.bed(Arc::new(sound), fade_in, going);
            *playing = stage.state().bed.as_ref().map(|scene| (scene.id, owner));
        }
        (None, Some((_, owner))) => {
            stage.lift_bed(going);
            // Back before the slide it starts from, its own is heard
            // again; not while it fades out.
            if current.id == owner && current.picture.is_own() && !fading {
                stage.set_muted(false);
            }
            *playing = None;
        }
        (None, None) => {}
    }
}

/// What plays apart from the program that the plan put on: in the bed,
/// and as the background track; each with the step it is of.
#[derive(Debug, Default, Clone, Copy)]
struct Accompanying {
    bed: Option<(SceneId, StepId)>,
    track: Option<(SceneId, StepId)>,
}

/// Keeps the background track with the plan ([`StepSound::is_background`]):
/// the current step's own, from the slide it starts at, coming up with
/// its fade in; else the one playing while the plan is still within the
/// steps it keeps going under; else none, going out over its own fade
/// out or [`MEETS_FADE`]. It is lowered while anything else is heard: a
/// step with a sound of its own, or a sound apart from the program.
fn accompany_track(
    session: &Session,
    stage: &mut Showman,
    playing: &mut Option<(SceneId, StepId)>,
) {
    let track = stage.state().track.as_ref().map(|scene| scene.id);
    if playing.is_some_and(|(sound, _)| Some(sound) != track) {
        *playing = None;
    }
    let plan = session.plan();
    let going = |owner: StepId| {
        plan.get(owner)
            .and_then(|step| step.sound_fade)
            .and_then(|fade| fade.fade_out)
            .or_else(|| FadeTime::from_secs(MEETS_FADE))
    };
    let Some(current) = session.current() else {
        if let Some((_, owner)) = playing.take() {
            stage.lift_track(going(owner));
            stage.set_lowered(false);
        }
        return;
    };
    // Its own, over its own picture from its slide.
    let own = current
        .sound
        .as_ref()
        .filter(|sound| sound.is_background())
        .filter(|sound| match (&current.action, &current.picture) {
            (Action::Show { resource }, Picture::Own) => stage.program().is_some_and(|program| {
                program.resource.shows_same(resource) && program.frame() >= sound.from
            }),
            _ => true,
        });
    let kept = playing.and_then(|(_, owner)| {
        let sound = plan.get(owner)?.sound.as_ref()?;
        let (at, here, until) = (
            plan.position(owner)?,
            plan.position(current.id)?,
            plan.position(sound.until?)?,
        );
        (at <= here && here <= until).then_some(owner)
    });
    let wanted = match (own, kept) {
        (Some(_), Some(owner)) if owner == current.id => Some(owner),
        (Some(sound), _) => {
            let fade_in = current.sound_fade.unwrap_or(current.fade).fade_in;
            let before = playing.map(|(_, owner)| going(owner)).flatten();
            stage.track(Arc::new(sound.resource.clone()), fade_in, before);
            *playing = stage
                .state()
                .track
                .as_ref()
                .map(|scene| (scene.id, current.id));
            Some(current.id)
        }
        (None, Some(owner)) => Some(owner),
        (None, None) => {
            if let Some((_, owner)) = playing.take() {
                stage.lift_track(going(owner));
            }
            None
        }
    };
    // Under anything else heard, it goes down.
    let lowered = wanted.is_some_and(|owner| {
        stage.state().bed.is_some() || (owner != current.id && sounds(current))
    });
    stage.set_lowered(lowered);
}

/// What the current step shows is silent while its sound plays apart, as
/// its sound in the bed or as its background track, or it is set to be;
/// a picture kept from before is silent too.
fn mute(session: &Session, stage: &mut Showman, playing: &Accompanying) {
    let Some(current) = session.current() else {
        return;
    };
    let Action::Show { .. } = current.action else {
        return;
    };
    let ours = |of: Option<(SceneId, StepId)>| of.is_some_and(|(_, owner)| owner == current.id);
    let silent = match &current.picture {
        Picture::Own => current.silent || ours(playing.bed) || ours(playing.track),
        Picture::Keep => true,
        Picture::File(_) | Picture::Black => false,
    };
    if silent {
        stage.set_muted(true);
    }
}

fn current_frame(stage: &Showman) -> usize {
    stage.state().picture().map_or(0, Scene::frame)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_is_shareable_between_threads() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Engine>();
    }

    #[test]
    fn the_plan_revision_goes_up_with_each_change_to_the_plan() {
        let engine = Engine::new();
        let start = engine.plan_revision();
        engine.edit_plan(|plan| plan.len());
        assert_eq!(engine.plan_revision(), start, "a look changes nothing");

        let mut plan = Plan::new("Sunday");
        plan.live("Worship", None);
        engine.load_plan(plan);
        assert_eq!(engine.plan_revision(), start + 1);
        engine.add(None, "Prayer", Action::Blank);
        assert_eq!(engine.plan_revision(), start + 2);
        engine.edit_plan(|plan| plan.title = "Sabbath".into());
        assert_eq!(engine.plan_revision(), start + 3);

        // Moving leaves the plan alone, and so does showing something in
        // a live slot: the show keeps what was shown, not the plan.
        engine.next();
        assert_eq!(engine.plan_revision(), start + 3);
        let source = SourceId::new("test").unwrap();
        let song = Resource::new(
            ResourceId::new(&source, "song"),
            "Song",
            Kind::Image,
            Location::Url("song".into()),
        );
        engine.show_now(Arc::new(song));
        assert_eq!(engine.plan_revision(), start + 3);
    }

    fn note(label: &str) -> Step {
        Step::new(label, Action::Note)
    }

    #[test]
    fn a_command_previewed_changes_nothing_and_applied_does_what_it_said() {
        let engine = Engine::new();
        let mut plan = Plan::new("Sunday");
        for label in ["x", "y"] {
            plan.push(label, Action::Note);
        }
        engine.load_plan(plan);
        let start = engine.plan_revision();
        let before = engine.plan();
        let command = PlanCommand::CreateSectionWithSteps {
            name: "Music".into(),
            steps: vec![note("a"), note("b")],
            at: Place {
                index: 1,
                section: None,
            },
        };
        let effect = engine.preview_command(&command).unwrap();
        assert_eq!(engine.plan(), before);
        assert_eq!(engine.plan_revision(), start, "a preview changes nothing");
        assert_eq!(effect.lands, 1..4);

        let delta = engine.apply_command(command).unwrap();
        assert_eq!(delta, effect.delta, "the same ids, the same changes");
        assert_eq!(engine.plan_revision(), start + 1);
        let plan = engine.plan();
        let section = delta.section.unwrap();
        let at = plan.position(section).unwrap();
        let held: Vec<StepId> = plan.steps()[at + 1..plan.group_end(at)]
            .iter()
            .map(|step| step.id)
            .collect();
        assert_eq!(held, delta.created);
        let y = plan.steps().iter().position(|s| s.label == "y").unwrap();
        assert!(plan.within(y).is_empty(), "the row after it stays out");
    }

    #[test]
    fn a_refused_command_leaves_the_plan_and_its_revision_alone() {
        let engine = Engine::new();
        let mut plan = Plan::new("Sunday");
        let x = plan.push("x", Action::Note);
        engine.load_plan(plan);
        let start = engine.plan_revision();
        let before = engine.plan();
        let command = PlanCommand::MoveSection {
            section: x,
            to: Place {
                index: 0,
                section: None,
            },
        };
        assert_eq!(
            engine.preview_command(&command),
            Err(PlanCommandError::NotSection(x))
        );
        assert_eq!(
            engine.apply_command(command),
            Err(PlanCommandError::NotSection(x))
        );
        assert_eq!(engine.plan(), before);
        assert_eq!(engine.plan_revision(), start);
        // The old way of editing still works beside it.
        engine.edit_plan(|plan| plan.push("y", Action::Note));
        assert_eq!(engine.plan().len(), 2);
    }

    #[test]
    fn moving_steps_and_sections_goes_through_the_engine() {
        let engine = Engine::new();
        let mut plan = Plan::new("Sunday");
        let music = plan.section("Music", None);
        let a = plan.push("a", Action::Note);
        let sermon = plan.section("Sermon", None);
        plan.push("b", Action::Note);
        engine.load_plan(plan);
        // a to the end of Sermon: among the rows without it, index 3.
        let delta = engine
            .apply_command(PlanCommand::MoveSteps {
                ids: vec![a],
                to: Place {
                    index: 3,
                    section: Some(sermon),
                },
                how: Carry::Whole,
            })
            .unwrap();
        assert_eq!(delta.moved, [a]);
        let plan = engine.plan();
        assert_eq!(plan.within(plan.position(a).unwrap()), [sermon]);
        // Music, now empty, after Sermon at the plan's level.
        let delta = engine
            .apply_command(PlanCommand::MoveSection {
                section: music,
                to: Place {
                    index: 3,
                    section: None,
                },
            })
            .unwrap();
        assert_eq!(delta.moved, [music]);
        assert_eq!(engine.plan().position(music), Some(3));
    }

    #[test]
    fn every_edit_through_the_engine_is_undone_by_its_name() {
        let engine = Engine::new();
        let mut plan = Plan::new("Sunday");
        let welcome = plan.push("Welcome", Action::Note);
        engine.load_plan(plan);
        let start = engine.plan();
        assert_eq!(engine.undo_label(), None, "a plan opened has no edits");
        assert!(!engine.plan_is_dirty());

        engine
            .apply_command(PlanCommand::SetStarts {
                starts: TimeOfDay::parse("10:30"),
            })
            .unwrap();
        engine
            .apply_command(PlanCommand::SetTarget {
                target: Some(Duration::from_secs(5400)),
            })
            .unwrap();
        engine
            .apply_command(PlanCommand::SetTemplate { template: true })
            .unwrap();
        engine.add(None, "Prayer", Action::Blank);
        // Even the plain door is kept: no edit can skip undo.
        engine.edit_plan(|plan| plan.title = "Sabbath".into());
        engine
            .apply_command(PlanCommand::RemoveSteps { ids: vec![welcome] })
            .unwrap();
        assert!(engine.plan_is_dirty());
        assert_eq!(engine.undo_label().as_deref(), Some("Remove step"));

        let mut undone = Vec::new();
        while let Some(label) = engine.undo() {
            undone.push(label);
        }
        assert_eq!(
            undone,
            [
                "Remove step",
                "Edit",
                "Add step",
                "Make template",
                "Set target",
                "Set start time"
            ]
        );
        assert_eq!(engine.plan(), start);
        assert!(!engine.plan_is_dirty(), "undone back to what was opened");
        assert_eq!(engine.redo().as_deref(), Some("Set start time"));
        assert!(engine.plan().starts.is_some());
        assert!(engine.plan_is_dirty());
    }

    #[test]
    fn undo_moves_the_revision_on_and_a_refused_command_keeps_nothing() {
        let engine = Engine::new();
        let mut plan = Plan::new("Sunday");
        let a = plan.push("a", Action::Note);
        engine.load_plan(plan);
        let start = engine.plan_revision();
        let edits = engine.plan_edits();
        engine
            .apply_command(PlanCommand::RenameStep {
                id: a,
                label: "b".into(),
            })
            .unwrap();
        assert_eq!(engine.plan_revision(), start + 1);
        assert_eq!(engine.plan_edits(), edits + 1);
        assert_eq!(
            engine
                .plan_before_edit()
                .map(|plan| plan.steps()[0].label.clone()),
            Some("a".into())
        );
        engine.undo();
        assert_eq!(
            engine.plan_revision(),
            start + 2,
            "what was worked out goes"
        );
        assert_eq!(engine.plan_edits(), edits + 1, "an undo is no edit");

        let refused = PlanCommand::RemoveNote {
            id: engine.plan().add_note(&[NoteOn::Step(a)], "").unwrap(),
        };
        assert!(engine.apply_command(refused).is_err());
        assert_eq!(
            engine.redo_label().as_deref(),
            Some("Rename"),
            "a refused command leaves redo as it was"
        );
        assert_eq!(engine.plan_edits(), edits + 1);
    }

    #[test]
    fn saving_marks_the_revision_saved_and_an_amend_keeps_it_so() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plan.json");
        let engine = Engine::new();
        engine.add(None, "a", Action::Note);
        assert!(engine.plan_is_dirty());
        engine.save_plan(&path).unwrap();
        assert!(!engine.plan_is_dirty());
        engine.amend_plan(|plan| plan.title = "Fetched".into());
        assert!(!engine.plan_is_dirty(), "not an edit");
        assert_eq!(engine.undo_label().as_deref(), Some("Add step"));

        // Saved from a copy: an edit made meanwhile is still to save.
        let (_, revision) = engine.plan_and_revision();
        engine.add(None, "b", Action::Note);
        engine.mark_plan_saved_at(revision);
        assert!(engine.plan_is_dirty());

        engine.open_plan(&path).unwrap();
        assert!(!engine.plan_is_dirty(), "as it was read");
        assert_eq!(engine.undo_label(), None);
    }

    #[test]
    fn steps_put_in_together_undo_together() {
        let engine = Engine::new();
        let source = SourceId::new("test").unwrap();
        let songs: Vec<Resource> = ["one", "two", "three"]
            .into_iter()
            .map(|name| {
                Resource::new(
                    ResourceId::new(&source, name),
                    name,
                    Kind::Image,
                    Location::Url(name.into()),
                )
            })
            .collect();
        let ids = engine.add_resources(None, &songs);
        assert_eq!(ids.len(), 3);
        let labels: Vec<String> = engine
            .plan()
            .steps()
            .iter()
            .map(|s| s.label.clone())
            .collect();
        assert_eq!(labels, ["one", "two", "three"]);
        assert_eq!(engine.undo().as_deref(), Some("Add 3 steps"));
        assert!(engine.plan_is_empty());
    }

    #[test]
    fn opening_a_plan_says_its_version_and_what_reading_it_fixed() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new();

        let legacy = dir.path().join("legacy.json");
        std::fs::write(
            &legacy,
            r#"{"title": "Old", "steps": [
                {"id": 0, "label": "Deep", "action": {"type": "section", "depth": 2}}
            ]}"#,
        )
        .unwrap();
        let report = engine.open_plan_reported(&legacy).unwrap();
        assert_eq!(report.depths.len(), 1, "{report:?}");
        assert_eq!(engine.plan().title, "Old");
        assert_eq!(engine.plan().schema_version(), CURRENT_SCHEMA_VERSION);

        let current = dir.path().join("current.json");
        engine.save_plan(&current).unwrap();
        let saved = std::fs::read_to_string(&current).unwrap();
        assert!(
            saved.contains(&format!("\"schema_version\": {CURRENT_SCHEMA_VERSION}")),
            "{saved}"
        );
        assert!(engine.open_plan_reported(&current).unwrap().is_empty());

        let future = dir.path().join("future.json");
        std::fs::write(
            &future,
            r#"{"schema_version": 999, "title": "New", "steps": []}"#,
        )
        .unwrap();
        let error = engine.open_plan(&future).unwrap_err();
        assert!(
            matches!(
                error,
                EngineError::Plan(PlanError::UnknownVersion { found: 999, .. })
            ),
            "{error:?}"
        );
        assert!(error.to_string().contains("999"), "{error}");
        assert_eq!(engine.plan().title, "Old", "the open plan stays");
    }

    /// A source with its whole catalog in folders.
    struct Folders(SourceId, Vec<Resource>);

    impl Source for Folders {
        fn id(&self) -> &SourceId {
            &self.0
        }
        fn name(&self) -> &str {
            "folders"
        }
        fn capabilities(&self) -> Capabilities {
            Capabilities::INDEXED
        }
        fn scan(&self) -> Result<Vec<Resource>, SourceError> {
            Ok(self.1.clone())
        }
    }

    #[test]
    fn the_engine_lists_the_folders_and_what_is_in_each() {
        let source = SourceId::new("local").unwrap();
        let filed = |title: &str, folder: FolderPath| {
            Resource::new(
                ResourceId::new(&source, title),
                title,
                Kind::Audio,
                Location::File(format!("/media/{title}.mp3").into()),
            )
            .with_folder(folder)
        };
        let music = FolderPath::new("Música");
        let hymns = music.clone().child("Himnos");
        let engine = Engine::new();
        assert!(engine.folders().is_empty(), "nothing is indexed yet");
        engine
            .add_source(Folders(
                source.clone(),
                vec![
                    filed("Himno 40", hymns.clone()),
                    filed("Himno 4", hymns.clone()),
                    filed("Intro", music.clone()),
                    filed("Bienvenida", FolderPath::new("Videos")),
                ],
            ))
            .unwrap();
        engine.reindex();

        let folders = engine.folders();
        let listed: Vec<(String, usize, usize)> = folders
            .iter()
            .map(|summary| (summary.folder.to_string(), summary.own, summary.total))
            .collect();
        assert_eq!(
            listed,
            [
                ("Música".to_string(), 1, 3),
                ("Música / Himnos".to_string(), 2, 2),
                ("Videos".to_string(), 1, 1),
            ],
            "a folder right before the folders inside it"
        );
        let mut sorted: Vec<FolderPath> = folders.into_iter().map(|s| s.folder).collect();
        sorted.reverse();
        sorted.sort_by(folder_order);
        assert_eq!(
            sorted,
            [music.clone(), hymns.clone(), FolderPath::new("Videos")]
        );

        let titles = |folder: &FolderPath| -> Vec<String> {
            let found = engine.folder_resources(folder);
            found.into_iter().map(|resource| resource.title).collect()
        };
        assert_eq!(
            titles(&music),
            ["Intro", "Himno 4", "Himno 40"],
            "its own, then what is inside it, numbers counted as numbers"
        );
        assert_eq!(titles(&hymns), ["Himno 4", "Himno 40"]);
        assert!(titles(&FolderPath::new("Nowhere")).is_empty());
    }
}
