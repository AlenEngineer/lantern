//! What runs: the plan as prepared, and the show being performed, from
//! whose log the place, the way back and the service's copy of the plan
//! are all folded.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use lantern_orchestrator::{
    Action, EventKind, Opening, Origin, Plan, PlanCommand, PlanDelta, PlanRef, Position,
    ReadReport, Recording, Refused, Session, Show, ShowError, ShowId, ShowStore, Spot, Step,
    StepId,
};
use lantern_resource::{Kind, Resource};
use lantern_showman::{Frames, Playback, Scene, SceneId, Showman, Timed, frame_number};

/// The plan as prepared, and the show being performed.
///
/// There is always a show. Between [`start`](Run::start) (or
/// [`resume`](Run::resume)) and [`end`](Run::end) it is a service: it has
/// a copy of its plan, which mid-service edits change, and it is kept in
/// a file where a [`ShowStore`] is set. Otherwise it is an idle show, in
/// memory only, of what the stage does while planning, which runs no plan
/// of its own: the plan as prepared is walked.
pub(crate) struct Run {
    /// The plan as prepared, with its edits kept for undo: its file's.
    /// No service changes it.
    pub(crate) prepared: Session,
    /// The show being performed.
    show: Recording,
    /// While a service runs: its copy of the plan as a session, for the
    /// undo of its edits. Its plan is
    /// the show's copy, set from it after every edit recorded.
    copy: Option<Session>,
    /// Where services are kept; `None` keeps them in memory.
    store: Option<ShowStore>,
    /// Added to the revisions counted, so that they only go up when a
    /// service starts or ends and the plan run changes.
    base: u64,
    /// Why the service's log is missing something: its file stopped being
    /// written, or it refused what the stage did.
    pub(crate) trouble: Option<String>,
    /// A service taken up again after a crash waits, with nothing on
    /// stage, until the operator picks it up or does anything else but
    /// line something up in preview.
    pub(crate) held: bool,
    /// Steps edits removed that the show still names (its place, its way
    /// back), and the step left that stands for each
    /// ([`Plan::kept_before`]): `None` for back before the start.
    moved: HashMap<StepId, Option<StepId>>,
    slides: Slides,
    /// When the latest event was recorded, by the clock that only goes
    /// on: a playing timeline's point is written after [`BEAT`] quiet.
    recorded: Instant,
    /// The time of day, as time since midnight, as the app last told it.
    pub(crate) of_day: Option<Duration>,
}

/// The slides of each text the show took, by its take ([`Spot::take`]), as
/// its scene had them: in memory alone, so after a crash there are none.
pub(crate) type Slides = HashMap<usize, Vec<Vec<String>>>;

/// What a change to the plan that runs goes in a service's log as.
pub(crate) enum Logged {
    /// The command that made it.
    Command(PlanCommand),
    /// The plan it put back: an undo or a redo.
    PutBack,
    /// Nothing: a change made some other way, refused during a service.
    Not,
}

/// An idle show: in memory, running no plan of its own.
fn idle() -> Recording {
    // A show with no plan always starts: only a plan can fail to.
    let show = Show::new(SystemTime::now(), None).unwrap_or_else(|_| unreachable!());
    Recording::unkept(show)
}

/// Where going back to the plan goes in `show`, running `plan`: its way
/// back, while `plan` still has that step. `None` without a detour, or
/// where an edit removed its step: then going back is going to the step
/// that stands for it, as the plan has it now.
pub(crate) fn way_back<'a>(show: &'a Show, plan: &Plan) -> Option<&'a Spot> {
    show.return_point()
        .filter(|back| back.step.is_none_or(|step| plan.get(step).is_some()))
}

/// The step that stands for `step` in `plan`, following the steps
/// `moved` on; `None` where the walk was before the start.
fn stand_in_for(
    moved: &HashMap<StepId, Option<StepId>>,
    mut step: StepId,
    plan: &Plan,
) -> Option<StepId> {
    // Each edit maps a step to one the plan had after it, so the chain is
    // no longer than the edits made.
    for _ in 0..=moved.len() {
        if plan.get(step).is_some() {
            return Some(step);
        }
        step = (*moved.get(&step)?)?;
    }
    None
}

/// The one rule for a step the show names, `step`, across one change of
/// the plan from `before` to `after`: what stood for it in `before`, where
/// `after` lost that, moves on to the step left before it there
/// ([`Plan::kept_before`]). Edits during a service and their replay after
/// a crash both go through it, a command at a time, so they agree.
fn move_on(moved: &mut HashMap<StepId, Option<StepId>>, step: StepId, before: &Plan, after: &Plan) {
    let Some(stood) = stand_in_for(moved, step, before) else {
        return;
    };
    if after.get(stood).is_none() {
        moved.insert(stood, before.kept_before(stood, after));
    }
}

/// What an operator action does, as far as the show's log cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Doing {
    /// Moves along the plan: what comes on is the step's.
    Plan,
    /// Shows or changes something off the plan: what comes on was taken
    /// from `Origin`.
    Off(Origin),
    /// Goes back to the plan's place a detour left.
    Back,
    /// Puts back what was on before the latest take.
    Undo,
    /// Puts the place the show holds back on stage after a restart: the
    /// log has it already.
    PickUp,
}

/// What is on stage, as far as a show's log cares: the scene on program,
/// the program's frame, its timeline, and blackout.
#[derive(Debug, Clone)]
pub(crate) struct Seen {
    program: Option<SceneId>,
    frame: usize,
    timed: Option<Timed>,
    black: bool,
}

impl Seen {
    pub(crate) fn of(stage: &Showman) -> Seen {
        let state = stage.state();
        Seen {
            program: state.program.as_ref().map(|scene| scene.id),
            // The program's own: a picture turned under a sound isn't
            // the show's place, which is the sound.
            frame: state.program.as_ref().map_or(0, Scene::frame),
            timed: state.program.as_ref().and_then(Scene::timed).copied(),
            black: state.blackout,
        }
    }
}

/// How far apart the stage's playhead and the show's may be before a
/// detour sets the show's to the stage's: under it, the show's clock is
/// the better guess, as the stage's is only as fresh as its last report.
const DRIFT: Duration = Duration::from_secs(1);

/// How long audio or video plays with nothing in the log before the point
/// it has reached is written down: what a crash can lose of where it was.
const BEAT: Duration = Duration::from_secs(5);

impl Run {
    pub(crate) fn new(plan: Plan) -> Run {
        Run {
            prepared: Session::new(plan),
            show: idle(),
            copy: None,
            store: None,
            base: 0,
            trouble: None,
            held: false,
            moved: HashMap::new(),
            slides: HashMap::new(),
            recorded: Instant::now(),
            of_day: None,
        }
    }

    /// The show being performed.
    pub(crate) fn show(&self) -> &Show {
        self.show.show()
    }

    /// Whether a service runs, kept in a file or not.
    pub(crate) fn in_service(&self) -> bool {
        self.copy.is_some()
    }

    /// The service's file, while one is kept.
    pub(crate) fn file(&self) -> Option<&std::path::Path> {
        self.copy.as_ref().and(self.show.path())
    }

    pub(crate) fn set_store(&mut self, store: Option<ShowStore>) {
        self.store = store;
    }

    pub(crate) fn store(&self) -> Option<&ShowStore> {
        self.store.as_ref()
    }

    /// The session of the plan that runs: the service's copy, else the
    /// plan as prepared.
    pub(crate) fn session(&self) -> &Session {
        self.copy.as_ref().unwrap_or(&self.prepared)
    }

    /// The plan that runs.
    pub(crate) fn plan(&self) -> &Plan {
        self.session().plan()
    }

    /// Whether the service runs a plan someone made: one with steps when
    /// it started. A service with none grows one as things are shown.
    pub(crate) fn runs_a_plan(&self) -> bool {
        self.in_service() && !self.grows()
    }

    /// Whether the service started with no steps, so each thing shown
    /// off a step becomes one.
    pub(crate) fn grows(&self) -> bool {
        self.in_service() && self.show().grows()
    }

    /// The step the service is at on its plan: where it is, or, on a
    /// detour, where the way back goes.
    pub(crate) fn at(&self) -> Option<StepId> {
        let show = self.show();
        let at = show
            .place()
            .step
            .or_else(|| show.return_point().and_then(|back| back.step))?;
        self.stand_in(at)
    }

    /// The step of the plan that runs standing for `step`, which the
    /// show names: itself while the plan has it; for one an edit removed,
    /// the step left before it, or `None`, back before the start.
    pub(crate) fn stand_in(&self, step: StepId) -> Option<StepId> {
        stand_in_for(&self.moved, step, self.plan())
    }

    /// The steps the show names: its place's and its way back's.
    fn named(&self) -> Vec<StepId> {
        let show = self.show();
        [
            show.place().step,
            show.return_point().and_then(|back| back.step),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Where the place's own step was removed, the show is at its
    /// stand-in from now on, so its log never names a step its copy
    /// hasn't.
    fn stand_at_stand_in(&mut self) {
        if let Some(step) = self.show().place().step
            && self.plan().get(step).is_none()
            && let Some(kept) = self.stand_in(step)
        {
            self.note(EventKind::Reached { step: kept });
        }
    }

    /// The step the service is at, from the plan that runs.
    pub(crate) fn current(&self) -> Option<&Step> {
        self.plan().get(self.at()?)
    }

    /// The session of the plan that runs, standing at the service's
    /// place: to work out where it goes from there.
    pub(crate) fn walker(&mut self) -> &mut Session {
        let at = self.at();
        let session = self.copy.as_mut().unwrap_or(&mut self.prepared);
        session.stand_at(at);
        session
    }

    /// The walker, the show and the slides kept of what it took, apart, for
    /// an action that needs them all.
    pub(crate) fn walker_and_show(&mut self) -> (&mut Session, &Show, &Slides) {
        let at = self.at();
        let session = self.copy.as_mut().unwrap_or(&mut self.prepared);
        session.stand_at(at);
        (session, self.show.show(), &self.slides)
    }

    /// A count that only goes up, each time the plan that runs changes.
    pub(crate) fn revision(&self) -> u64 {
        self.prepared.revision() + self.base + self.copy.as_ref().map_or(0, Session::revision)
    }

    // ----- Services ------------------------------------------------------

    /// Starts a service, whose plan's file is `path` if it has one: of the
    /// plan as prepared, or of `plan` (an empty, unnamed one grows). The
    /// one running is ended first. Its log starts from `opening`, what is
    /// on stage. A store that can't make its file leaves it in memory, and
    /// says why.
    pub(crate) fn start(
        &mut self,
        path: Option<PathBuf>,
        plan: Option<Plan>,
        opening: Opening,
    ) -> Result<ShowId, ShowError> {
        let plan = plan.unwrap_or_else(|| self.prepared.plan().clone());
        let (at, plan) = (SystemTime::now(), Some(PlanRef::new(path, plan)));
        // What is on may be what no log can hold: the service starts all
        // the same, and says so.
        let (show, unheld) = match Show::over(at, plan.clone(), opening) {
            Ok(show) => (show, None),
            Err(refused) => (Show::new(at, plan)?, Some(refused.to_string())),
        };
        // A service that can't be kept still runs, in memory, and says so.
        let (recording, trouble) = match &self.store {
            Some(store) => match store.create(show.clone()) {
                Ok(recording) => (recording, None),
                Err(error) => (Recording::unkept(show), Some(error.to_string())),
            },
            None => (Recording::unkept(show), None),
        };
        self.end();
        self.begin(recording);
        self.trouble = trouble.or(unheld);
        Ok(self.show().id().clone())
    }

    /// Goes on recording the show `id` from the store, as after a
    /// crash. The one running is ended first. A timeline that was playing
    /// is held where it was last known to be: the downtime is no play. Says
    /// what reading the log passed over.
    pub(crate) fn resume(&mut self, id: &ShowId) -> Result<ReadReport, ShowError> {
        let store = self
            .store
            .as_ref()
            .ok_or_else(|| ShowError::NotKept(id.clone()))?;
        let (recording, report) = store.resume(id)?;
        self.end();
        self.begin(recording);
        self.held = true;
        self.replay_removed();
        let show = self.show();
        let last = show
            .events()
            .last()
            .map_or(show.started(), |event| event.at);
        let place = show.place();
        if place.playback() == Some(Playback::Playing)
            && let Some(was) = place.media_at(last)
        {
            self.note(EventKind::Paused);
            self.note(EventKind::Moved {
                to: Position::Media(was),
            });
        }
        Ok(report)
    }

    fn begin(&mut self, recording: Recording) {
        let copy = recording
            .show()
            .plan()
            .cloned()
            .unwrap_or_else(|| Plan::new(""));
        self.show = recording;
        self.copy = Some(Session::new(copy));
        self.trouble = None;
        self.held = false;
        self.moved.clear();
        self.slides.clear();
        self.base += 1;
    }

    /// Ends the service running, if one is: `Ended` goes in its log, and
    /// an idle show takes its place. The plan as prepared runs again,
    /// as it was before the service.
    pub(crate) fn end(&mut self) {
        if !self.in_service() {
            return;
        }
        self.note(EventKind::Ended);
        let copy = self.copy.take();
        self.held = false;
        self.base += copy.map_or(0, |copy| copy.revision()) + 1;
        self.restart();
    }

    /// A fresh idle show, outside a service: nothing of it is kept.
    pub(crate) fn restart(&mut self) {
        if !self.in_service() {
            self.show = idle();
            self.prepared.reset();
            self.moved.clear();
            self.slides.clear();
        }
    }

    // ----- Recording -----------------------------------------------------

    /// Records `kind` now. Where the file can't be written, the service
    /// goes on in memory and says why ([`trouble`](Self::trouble)). An
    /// event the show refuses is not kept.
    pub(crate) fn record(&mut self, kind: EventKind) -> Result<(), Refused> {
        debug_assert!(
            !matches!(kind, EventKind::Edited { .. }),
            "an edit is recorded with record_edit"
        );
        self.write(|show, at| show.record(at, kind.clone()).map(drop))
    }

    /// Records `kind`, which the stage or the walk already did: nobody
    /// asked the log for it, so where it is refused the service's
    /// [`trouble`](Self::trouble) says so.
    fn note(&mut self, kind: EventKind) {
        let kept = self.record(kind);
        self.trouble_from(kept);
    }

    /// What `kept` holds, or `None` with its refusal as the service's
    /// [`trouble`](Self::trouble). An idle show's log is nobody's to miss.
    fn trouble_from<T>(&mut self, kept: Result<T, Refused>) -> Option<T> {
        kept.map_err(|refused| {
            if self.in_service() {
                self.trouble.get_or_insert(refused.to_string());
            }
        })
        .ok()
    }

    /// Keeps what `keep` writes in the show, now: in its file, or, where
    /// that can't be written, in memory from then on. What the show
    /// refuses is kept in neither.
    fn write(
        &mut self,
        keep: impl Fn(&mut Recording, SystemTime) -> Result<(), ShowError>,
    ) -> Result<(), Refused> {
        let at = SystemTime::now();
        self.recorded = Instant::now();
        let mut kept = keep(&mut self.show, at);
        if let Err(error) = &kept
            && !matches!(error, ShowError::Refused(_))
        {
            self.trouble = Some(error.to_string());
            let show = std::mem::replace(&mut self.show, idle());
            self.show = show.into_unkept();
            kept = keep(&mut self.show, at);
        }
        match kept {
            Err(ShowError::Refused(refused)) => Err(refused),
            // In memory, only a refusal can fail.
            _ => Ok(()),
        }
    }

    /// Makes `command` on the plan that runs, kept for undo by the name it
    /// gives ([`PlanCommand::edit`]); while a service runs, it goes in the
    /// log as itself. One refused changes nothing.
    pub(crate) fn apply(&mut self, command: PlanCommand) -> Result<PlanDelta, Refused> {
        let edit = command.edit();
        let logged = Logged::Command(command.clone());
        self.edit(logged, |session| {
            session.edit_as(&edit, |plan| plan.apply_command(command))
        })?
        .map_err(Refused::from)
    }

    /// Records an edit of the service's copy, has its session follow, and
    /// says what it did. It isn't kept for undo.
    fn record_edit(&mut self, command: PlanCommand) -> Result<PlanDelta, Refused> {
        let delta = self.plan().clone().apply_command(command.clone())?;
        self.write(|show, at| show.edit(at, command.clone()).map(drop))?;
        self.follow_the_copy();
        Ok(delta)
    }

    /// Has the service's session follow its copy of the plan, as the log
    /// has it.
    fn follow_the_copy(&mut self) {
        let copy = self.show.show().plan().cloned();
        if let (Some(session), Some(copy)) = (self.copy.as_mut(), copy) {
            session.follow_plan(&copy);
        }
    }

    /// Changes the plan that runs with `f`. While a service runs, the
    /// change goes to its copy only, and into its log as `logged` says.
    /// One the log refuses, or that is logged as nothing, is returned as
    /// refused, with the copy and its undo left as they were. A place
    /// whose step is taken away goes to the step before it.
    pub(crate) fn edit<R>(
        &mut self,
        logged: Logged,
        f: impl FnOnce(&mut Session) -> R,
    ) -> Result<R, Refused> {
        let place = self.at();
        // The service's session takes the change only once the log has it.
        let mut scratch = self.copy.clone();
        let session = scratch.as_mut().unwrap_or(&mut self.prepared);
        session.stand_at(place);
        let before = session.plan().clone();
        let result = f(session);
        let after = session.plan().clone();
        if scratch.is_some() && after != before {
            match logged {
                Logged::Command(command) => {
                    self.write(|show, at| show.edit(at, command.clone()).map(drop))?;
                }
                Logged::PutBack => {
                    self.write(|show, at| show.restore(at, after.clone()).map(drop))?;
                }
                Logged::Not => return Err(Refused::NoCommand),
            }
        }
        self.copy = scratch;
        if after == before {
            return Ok(result);
        }
        self.follow_the_copy();
        // One change, one event in the log: as a restart replays it.
        for step in self.named() {
            move_on(&mut self.moved, step, &before, &after);
        }
        self.stand_at_stand_in();
        Ok(result)
    }

    /// After a crash: a way back to a step an edit removed before it is
    /// found again from the log, through the plan each edit made, one at
    /// a time, with the rule each edit followed when made ([`move_on`]).
    /// Once, so a press never replays it.
    fn replay_removed(&mut self) {
        let show = self.show.show();
        let Some(step) = show
            .return_point()
            .and_then(|back| back.step)
            .filter(|_| way_back(show, self.plan()).is_none())
        else {
            return;
        };
        let Some(mut was) = show.plan_ref().map(|plan| &plan.plan) else {
            return;
        };
        let mut moved = HashMap::new();
        for event in show.events() {
            if let EventKind::Edited { plan, .. } = &event.kind {
                move_on(&mut moved, step, was, plan);
                was = plan;
            }
        }
        self.moved = moved;
    }

    // ----- What the stage did --------------------------------------------

    /// Keeps the slides of the text on program, for the take that put it on.
    pub(crate) fn keep_slides(&mut self, stage: &Showman) {
        if let Some(on) = stage.program().filter(|on| !on.slides.is_empty()) {
            let take = self.show().place().take;
            self.slides.insert(take, on.slides.clone());
        }
    }

    /// Records what an action `doing` did, the stage having been `before`
    /// and the plan's walk at `was_at`: what it put on, moved, played,
    /// paused, blacked out or cleared, and the step it reached.
    pub(crate) fn derive(
        &mut self,
        doing: Doing,
        before: &Seen,
        was_at: Option<StepId>,
        stage: &Showman,
    ) {
        if doing == Doing::PickUp {
            return;
        }
        // With no detour to go back from, going back is going to the step.
        let doing = match doing {
            // Nowhere to go back to, or a way back to a step since
            // removed: going back is going to the step that stands for it.
            Doing::Back if way_back(self.show(), self.plan()).is_none() => Doing::Plan,
            doing => doing,
        };
        let now_at = self.session().current().map(|step| step.id);
        let state = stage.state();
        let program = state.program.as_ref();
        let fresh = program.map(|scene| scene.id) != before.program;
        let mut took = None;
        if doing == Doing::Back && self.show().return_point().is_some() {
            self.note(EventKind::BackToPlan);
        }
        if fresh && doing != Doing::Back {
            match program {
                None => self.note(EventKind::Cleared),
                Some(scene) => {
                    let step = match doing {
                        Doing::Plan => now_at,
                        // Put back for a step since removed, it is off
                        // the plan.
                        Doing::Undo => self
                            .show()
                            .before_last_take()
                            .and_then(|spot| spot.step)
                            .filter(|step| self.plan().get(*step).is_some()),
                        Doing::Off(_) => self.slot_for(&scene.resource),
                        Doing::Back | Doing::PickUp => None,
                    };
                    if step.is_none() {
                        self.hold_the_playhead(before);
                    }
                    let from = match doing {
                        Doing::Plan => Origin::Plan,
                        Doing::Off(from) => from,
                        _ => Origin::History,
                    };
                    took = step;
                    self.note(EventKind::Took {
                        resource: (*scene.resource).clone(),
                        step,
                        from,
                        frame: scene.frame(),
                    });
                }
            }
        }
        if doing == Doing::Plan
            && now_at != was_at
            && took != now_at
            && let Some(step) = now_at
        {
            self.note(EventKind::Reached { step });
        }
        if !fresh {
            let frame = program.map_or(0, Scene::frame);
            if frame != before.frame && program.is_some() {
                self.note(EventKind::Moved {
                    to: Position::Frame(frame),
                });
            }
            let timed = program.and_then(Scene::timed);
            if let (Some(was), Some(now)) = (before.timed, timed) {
                let replayed = was.playback == Playback::Ended && now.playback == Playback::Playing;
                if now.position != was.position && !replayed {
                    self.note(EventKind::Moved {
                        to: Position::Media(now.position),
                    });
                }
                match (was.playback, now.playback) {
                    (from, Playback::Playing) if from != Playback::Playing => {
                        self.note(EventKind::Played);
                    }
                    (Playback::Playing, Playback::Paused) => self.note(EventKind::Paused),
                    _ => {}
                }
            }
        }
        if matches!(doing, Doing::Back | Doing::Undo) {
            self.follow_the_stage(stage);
        }
        if state.blackout != before.black {
            self.note(EventKind::Black { on: state.blackout });
        }
    }

    /// The step something taken off the plan is shown for: the live slot
    /// the service is at; in a service that grows, a step made for it,
    /// or the one it is at if that shows it already; else none, a detour.
    fn slot_for(&mut self, resource: &Resource) -> Option<StepId> {
        let current = self.current().cloned();
        if let Some(step) = &current
            && matches!(step.action, Action::Live { .. })
        {
            return Some(step.id);
        }
        if !self.grows() {
            return None;
        }
        if let Some(step) = current.filter(|step| step.shows(resource)) {
            return Some(step.id);
        }
        let index = self
            .at()
            .and_then(|at| self.plan().position(at))
            .map_or(self.plan().len(), |at| at + 1);
        let step = Step::new(
            resource.title.clone(),
            Action::Show {
                resource: resource.clone(),
            },
        );
        let made = self.record_edit(PlanCommand::InsertSteps {
            steps: vec![step],
            at: index,
        });
        self.trouble_from(made)?.created.first().copied()
    }

    /// Before a detour, sets the show's playhead to the stage's where
    /// they have drifted apart, so the way back finds it where it was.
    fn hold_the_playhead(&mut self, before: &Seen) {
        let place = self.show().place();
        let (Some(stage), Some(show)) = (before.timed, place.media_at(SystemTime::now())) else {
            return;
        };
        if place.on_plan() && stage.position.abs_diff(show) >= DRIFT {
            self.note(EventKind::Moved {
                to: Position::Media(stage.position),
            });
        }
    }

    /// After something was put back held still, the show's timeline
    /// follows the stage's: paused where the stage paused it.
    fn follow_the_stage(&mut self, stage: &Showman) {
        let Some(timed) = stage.program().and_then(Scene::timed).copied() else {
            return;
        };
        let place = self.show().place();
        let (Some(playback), Some(at)) = (place.playback(), place.media_at(SystemTime::now()))
        else {
            return;
        };
        if playback == Playback::Playing && timed.playback != Playback::Playing {
            self.note(EventKind::Paused);
        }
        let ended = playback == Playback::Ended && timed.playback != Playback::Ended;
        if ended || at != timed.position {
            self.note(EventKind::Moved {
                to: Position::Media(timed.position),
            });
        }
    }

    /// The stage counted the pages of what is on program and brought its
    /// frame back to one there is, or found a timeline in it, or the end
    /// of it: what a renderer's report changed, `before` it. A playing
    /// timeline's point is [`beat`](Self::beat) apart.
    pub(crate) fn derive_report(&mut self, before: Option<&Scene>, after: Option<&Scene>) {
        let (Some(before), Some(after)) = (before, after) else {
            return;
        };
        if before.id != after.id {
            return;
        }
        // What failed is at no frame, which is no turn to the first.
        if let Some(now) = after.position()
            && before.position().map(Frames::current) != Some(now.current())
        {
            self.note(EventKind::Moved {
                to: Position::Frame(now.current()),
            });
        }
        let (was, now) = (before.timed(), after.timed());
        if let Some(now) = now
            && was.is_none_or(|was| was.duration != now.duration)
        {
            self.note(EventKind::Timeline {
                duration: now.duration,
            });
        }
        if let Some(now) = now
            && now.playback == Playback::Ended
            && was.is_none_or(|was| was.playback != Playback::Ended)
        {
            self.note(EventKind::Finished);
        }
    }

    /// While what is on program plays, in a service, the point it has
    /// reached goes in the log once [`BEAT`] passed with nothing written:
    /// a crash knows where it was up to a beat before, not only where it
    /// was last sought or paused. A `Moved` that says where the stage was
    /// found, no operator's seek.
    pub(crate) fn beat(&mut self, on: Option<&Scene>) {
        let Some(now) = on.and_then(Scene::timed) else {
            return;
        };
        if now.playback == Playback::Playing
            && self.in_service()
            && self.recorded.elapsed() >= BEAT
            && self.show().place().playback() == Some(Playback::Playing)
        {
            self.note(EventKind::Moved {
                to: Position::Media(now.position),
            });
        }
    }
}

/// What undoing the latest take puts back, said as the operator would:
/// "page 2 of Sermon Notes", "10,000 Reasons at 3:12", "an empty stage".
pub(crate) fn describe(spot: &Spot, now: SystemTime) -> String {
    let Some(resource) = &spot.resource else {
        return "an empty stage".to_owned();
    };
    let title = &resource.title;
    if let Some(at) = spot.media_at(now) {
        return format!("{title} at {}", clock(at));
    }
    let unit = match resource.kind {
        // A page out of its file is one frame, and its title says which page.
        _ if resource.page_of().is_some() => return title.clone(),
        Kind::Document => "page",
        Kind::Presentation | Kind::Text => "slide",
        _ => return title.clone(),
    };
    format!("{unit} {} of {title}", frame_number(spot.frame))
}

/// A time on a timeline as a clock reads it: 3:12, or 1:03:12.
fn clock(at: Duration) -> String {
    let secs = at.as_secs();
    match secs / 3600 {
        0 => format!("{}:{:02}", secs / 60, secs % 60),
        hours => format!("{hours}:{:02}:{:02}", secs / 60 % 60, secs % 60),
    }
}
