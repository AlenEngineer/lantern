//! The three things Lantern is used for, kept apart.
//!
//! - **Plan**: making and managing plans. Nothing reaches the projector.
//! - **Run**: a plan in front of people. The plan is locked, unless it is
//!   unlocked for a change to what is still ahead.
//! - **Live**: no plan. What is picked is shown, and what was shown can be
//!   saved as a plan afterwards.
//!
//! The limits are enforced where messages and key operations come in
//! ([`App::refused`], [`App::op_in_mode`]), not by hiding buttons: a key, a
//! script and the phone meet the same wall.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use iced::widget::{Space, button, column, container, row, text, tooltip};
use iced::{Alignment, Element, Fill, Task};
use lantern_engine::{FlowOf, Plan, SceneId, StepId};

use crate::handlers::{PlanEditMsg, RemoteMsg, SidePanelMsg};
use crate::keys::{self, Op};
use crate::output::outputs;
use crate::plan::files::{self, Notice, PlanFilesMsg};
use crate::plan::rail;
use crate::run::road;
use crate::ui::look::{self, BODY, BOLD, Icon, MEDIUM, META, PILL, Tone};
use crate::ui::widgets::{chip, hinted, pill, single_line};
use crate::{App, Message, log};

/// What the mode in force holds: which it is, the service's place and
/// its lock, what Live has shown, and the rehearsal under way.
pub(crate) struct ModeState {
    /// What Lantern is being used for: planning, running a plan, or
    /// showing with none.
    pub(crate) mode: Mode,
    /// The running plan is unlocked for a change, and the step the service
    /// was at when it was: it locks again when the service moves on.
    pub(crate) unlocked: Option<Option<StepId>>,
    /// "End the service" was pressed once, awaiting confirmation.
    pub(crate) ending: lantern_ui::ConfirmState,
    /// The service was asked to start once (the switch's Run, the strip's
    /// Start or their key), awaiting the second ask, so one stray click or
    /// key never starts a service.
    pub(crate) arming_start: lantern_ui::ConfirmState,
    /// The stage window was asked to close once in a run or Live, awaiting
    /// confirmation.
    pub(crate) closing_stage: lantern_ui::ConfirmState,
    /// What the look round found as the service was asked to start: it
    /// starts on the next ask, or not at all.
    pub(crate) starting: Option<Vec<String>>,
    /// Where sound went as the last service started, for each set of
    /// connected screens.
    pub(crate) last_sound: outputs::Memory,
    /// The operator was told the service is no longer kept on disk.
    pub(crate) told_trouble: bool,
    /// The plan step the service was at, to notice arriving at a new one.
    pub(crate) arrived_at: Option<StepId>,
    /// What's on stage (scene and frame) and since when, to move a still
    /// step that goes on by itself after its length.
    pub(crate) shown_since: Option<(Option<SceneId>, usize, Instant)>,
    /// Sections over in this service that the operator opened again.
    pub(crate) opened: HashSet<StepId>,
    /// Run's rail's rows, as they move while the service goes on.
    pub(crate) road_rows: road::Rows,
    /// The rehearsal under way.
    pub(crate) rehearsal: Option<lantern_engine::Rehearsal>,
    /// The rehearsal just over: of what, and how long it took.
    pub(crate) rehearsed: Option<(Option<StepId>, Duration)>,
}

/// The mode switch, the service's start and end, and the rehearsal.
#[derive(Debug, Clone)]
pub(crate) enum ModeMsg {
    /// The Plan or Live button of the mode switch.
    Set(Mode),
    /// Every way into a service: the switch's Run, the strip's Start and
    /// their key. The first ask arms it; a second, while armed, starts it.
    Start,
    /// "Start anyway", once the look round has said what it found: the
    /// start was asked for twice already.
    StartAnyway,
    /// The look round said something, and the service is not started.
    NotYet,
    /// From running back to planning: asked twice.
    End,
    /// Makes a plan of what was shown in Live.
    SaveSession,
    /// Rehearse a section, or the plan (`None`), in the preview; or stop.
    Rehearse(Option<StepId>),
    /// The rehearsal goes on to its next step now.
    RehearseNext,
    /// The rehearsal's clock stops, or runs again.
    RehearsePause,
    /// The rehearsal's clock runs at its next speed.
    RehearseSpeed,
    /// The rehearsal's clock ticked.
    RehearseTick,
}

/// What moves through what is on stage: its slides, what they play or
/// link to, and its timeline. Each reaches the projector, so none is done
/// while planning ([`Does::Shows`]).
#[derive(Debug, Clone)]
pub(crate) enum ShowMsg {
    /// Back to the plan: shows its current step again.
    Resume,
    /// Show slide (verse, stanza, page) N of what's on stage.
    GotoFrame(usize),
    /// Shows what the slide on stage plays or links to: the Nth of them.
    Attachment(usize),
    /// Back to the deck that was left for one of its attachments: at the
    /// slide after the one it was left at, or at that one.
    BackToSlides { next: bool },
    /// The timeline is being dragged to this many seconds.
    Scrub(f64),
    /// The timeline was let go.
    Scrubbed,
}

impl ModeState {
    pub(crate) fn new(last_sound: outputs::Memory) -> Self {
        ModeState {
            mode: Mode::Plan,
            unlocked: None,
            ending: lantern_ui::ConfirmState::default(),
            arming_start: lantern_ui::ConfirmState::default(),
            closing_stage: lantern_ui::ConfirmState::default(),
            starting: None,
            last_sound,
            told_trouble: false,
            arrived_at: None,
            shown_since: None,
            opened: HashSet::new(),
            road_rows: road::Rows::default(),
            rehearsal: None,
            rehearsed: None,
        }
    }
}

/// What Lantern is being used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    Plan,
    Run,
    Live,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Plan, Mode::Run, Mode::Live];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Plan => "Plan",
            Mode::Run => "Run",
            Mode::Live => "Live",
        }
    }

    /// The mode a script or a config names.
    pub fn parse(name: &str) -> Option<Mode> {
        Mode::ALL
            .into_iter()
            .find(|mode| mode.name().eq_ignore_ascii_case(name.trim()))
    }

    /// Its colour on the switch: the plan's own, the stage's, and the
    /// plan's tint for showing with no plan. Never blackout's red: being in
    /// Live is no alarm.
    fn tone(self) -> Tone {
        match self {
            Mode::Plan => Tone::Solid,
            Mode::Run => Tone::Live,
            Mode::Live => Tone::Selected,
        }
    }
}

/// How wide each pill of the switch is, and the room between two. Every
/// pill is as wide as the others, so the lit one under them can slide
/// from one to the next.
const PILL_WIDE: f32 = 62.0;
const PILL_GAP: f32 = 2.0;
/// The way out of a run, and the same armed by a first press.
const END: &str = "End the service";
const AGAIN_TO_END: &str = "Again to end it";
/// What the Run pill's hint says of starting a service, and once it is
/// armed. The strip's own Start button is labelled apart, in the
/// dashboard, where it must fit.
const START_HINT: &str = "Start the service (click twice to confirm)";
const AGAIN_TO_START_HINT: &str = "Click again to start the service";
/// How wide the switch is with every mode on it.
pub(crate) const SWITCH: f32 = Mode::ALL.len() as f32 * (PILL_WIDE + PILL_GAP) - PILL_GAP;

/// What kind of thing a message does, as far as the modes care.
#[derive(Debug, PartialEq, Eq)]
enum Does {
    /// Puts something on the projector, or moves what is there.
    Shows,
    /// Changes a step of the plan.
    EditsStep(StepId),
    /// Changes the plan as a whole, or adds to it.
    EditsPlan,
    /// Opens, makes, deletes or leaves a plan.
    ManagesPlans,
    /// Neither: looking, searching, settings.
    Neither,
}

fn does(message: &Message) -> Does {
    use Message as M;
    match message {
        M::Show(_) => Does::Shows,
        M::PlanEdit(PlanEditMsg::Remove(id))
        | M::PlanEdit(PlanEditMsg::Rename(id, _))
        | M::Rail(
            rail::Act::SetJoined(FlowOf::Step(id), _)
            | rail::Act::SetRepeat(FlowOf::Step(id), _)
            | rail::Act::SetShuffle(FlowOf::Step(id), _)
            | rail::Act::SectionColor(id, _)
            | rail::Act::Unloop(FlowOf::Step(id))
            | rail::Act::Unshuffle(FlowOf::Step(id))
            | rail::Act::Ends(FlowOf::Step(id), _),
        )
        | M::PlanEdit(PlanEditMsg::StepSound(id, _))
        | M::PlanEdit(PlanEditMsg::SetFade(id, ..))
        | M::SidePanel(SidePanelMsg::SoundFade(id, _))
        | M::PlanFiles(PlanFilesMsg::KeepCopy(id))
        | M::PlanEdit(PlanEditMsg::SoundFrom(id, _))
        | M::PlanEdit(PlanEditMsg::SlotSearch(id, _))
        | M::PlanEdit(PlanEditMsg::Length(id, _))
        | M::PlanEdit(PlanEditMsg::Move(id, _))
        | M::PlanEdit(PlanEditMsg::ReplaceStep(id))
        | M::PlanEdit(PlanEditMsg::EditStep(Some((id, _)))) => Does::EditsStep(*id),
        M::PlanEdit(PlanEditMsg::AddStep(_))
        | M::PlanEdit(PlanEditMsg::Unstandby(_))
        | M::PlanEdit(PlanEditMsg::EditStarts)
        | M::PlanEdit(PlanEditMsg::PlanStarts(_))
        | M::PlanEdit(PlanEditMsg::PlanTarget(_))
        | M::PlanEdit(PlanEditMsg::PlanGoal(_))
        | M::SidePanel(SidePanelMsg::Fill(crate::plan::fill::panel::FillEdit::Accept))
        | M::Rail(
            rail::Act::Unloop(FlowOf::Plan | FlowOf::Span(_))
            | rail::Act::Unshuffle(FlowOf::Plan | FlowOf::Span(_))
            | rail::Act::Ends(FlowOf::Plan | FlowOf::Span(_), _)
            | rail::Act::SetRepeat(FlowOf::Plan | FlowOf::Span(_), _)
            | rail::Act::SetShuffle(FlowOf::Plan | FlowOf::Span(_), _)
            | rail::Act::SetJoined(FlowOf::Plan | FlowOf::Span(_), _),
        )
        | M::SidePanel(SidePanelMsg::PlanPanel(
            crate::plan::settings_panel::PlanEdit::Folder(..)
            | crate::plan::settings_panel::PlanEdit::Done
            | crate::plan::settings_panel::PlanEdit::AddFolder
            | crate::plan::settings_panel::PlanEdit::RemoveFolder(_)
            | crate::plan::settings_panel::PlanEdit::Bible(_),
        ))
        | M::SidePanel(SidePanelMsg::LookEdit(..))
        | M::SidePanel(SidePanelMsg::LookReset(_))
        | M::PlanEdit(PlanEditMsg::EditTarget)
        | M::PlanEdit(PlanEditMsg::NoteFor(_))
        | M::PlanEdit(PlanEditMsg::NoteEdit(_))
        | M::PlanEdit(PlanEditMsg::NoteGone(_)) => Does::EditsPlan,
        M::PlanFiles(
            PlanFilesMsg::Template(_)
            | PlanFilesMsg::Duplicate
            | PlanFilesMsg::Delete
            | PlanFilesMsg::ToggleImport
            | PlanFilesMsg::Import(_)
            | PlanFilesMsg::FromTemplate(_)
            | PlanFilesMsg::SetTemplate(..)
            | PlanFilesMsg::Open(_)
            | PlanFilesMsg::Discard
            | PlanFilesMsg::SaveFirst
            | PlanFilesMsg::Leave
            | PlanFilesMsg::Close
            | PlanFilesMsg::EditName
            | PlanFilesMsg::Name(_)
            | PlanFilesMsg::SubmitName,
        ) => Does::ManagesPlans,
        _ => Does::Neither,
    }
}

/// What the switch's Run pill says of a start asked for from the mode
/// `from`, and whether a press may ask: a service starts only from Plan,
/// with a step to run. Unpressable, it says why, so no press is refused
/// under its own hint.
fn start_from(from: Mode, has_steps: bool, armed: bool) -> (bool, &'static str) {
    match from {
        Mode::Live => (false, "Switch to Plan to start a service"),
        _ if !has_steps => (false, "Add a step to the plan before running"),
        _ if armed => (true, AGAIN_TO_START_HINT),
        _ => (true, START_HINT),
    }
}

/// A refusal's reason as a sentence starts: "The plan is locked…".
fn capitalised(why: &str) -> String {
    let mut letters = why.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

impl App {
    /// Whether the plan can be changed now: always while planning, and in
    /// a run only once it is unlocked.
    pub(crate) fn can_edit(&self) -> bool {
        match self.service.mode {
            Mode::Plan => true,
            Mode::Run => self.service.unlocked.is_some(),
            Mode::Live => false,
        }
    }

    /// Whether a step is still ahead of the service: the only steps a run
    /// lets be changed. Before the service starts, all of them are.
    pub(crate) fn ahead(&self, plan: &Plan, id: StepId) -> bool {
        let current = self
            .engine
            .0
            .current_step()
            .and_then(|at| plan.position(at.id));
        match (current, plan.position(id)) {
            (Some(current), Some(step)) => step > current,
            (None, Some(_)) => true,
            (_, None) => false,
        }
    }

    /// Why `message` can't be done in this mode; `None` when it can.
    pub(crate) fn refused(&self, message: &Message) -> Option<&'static str> {
        // The phone runs a service or shows on the fly. It doesn't plan.
        if let Message::Remote(RemoteMsg::Command(command)) = message {
            let harmless = matches!(
                command,
                lantern_remote::Command::Hello | lantern_remote::Command::Search { .. }
            );
            return (self.service.mode == Mode::Plan && !harmless)
                .then_some("the phone waits until the service starts");
        }
        match (self.service.mode, does(message)) {
            (_, Does::Neither) => None,
            (Mode::Plan, Does::Shows) => Some("nothing reaches the projector while planning"),
            (Mode::Plan, _) => None,
            (Mode::Run | Mode::Live, Does::Shows) => None,
            (Mode::Run, Does::ManagesPlans) => Some("end the service first"),
            (Mode::Run, Does::EditsPlan) if self.service.unlocked.is_some() => None,
            (Mode::Run, Does::EditsStep(id)) if self.service.unlocked.is_some() => (!self
                .ahead(&self.engine.0.plan(), id))
            .then_some("only what is still ahead can change"),
            (Mode::Run, _) => Some("the plan is locked while it runs"),
            (Mode::Live, _) => Some("there is no plan in Live"),
        }
    }

    /// What `op` becomes in this mode, or why it can't be done.
    ///
    /// While planning, taking a search result adds it to the plan: that is
    /// what picking something is for there.
    pub(crate) fn op_in_mode(&self, op: Op) -> Result<Op, &'static str> {
        let shows = matches!(
            op,
            Op::Take | Op::Next | Op::Prev | Op::PlayPause | Op::Clear
        );
        let edits = matches!(
            op,
            Op::AddToPlan
                | Op::Standby
                | Op::MoveUp
                | Op::MoveDown
                | Op::NestIn
                | Op::NestOut
                | Op::RemoveStep
                | Op::Rename
                | Op::Duplicate
                | Op::Undo
                | Op::Redo
        );
        let manages = matches!(op, Op::New | Op::Open);
        // → and ← are a tree's keys only where nothing they could move
        // is on the projector.
        let op = match (self.service.mode, op) {
            (Mode::Run | Mode::Live, Op::In) => Op::Next,
            (Mode::Run | Mode::Live, Op::Out) => Op::Prev,
            (Mode::Run | Mode::Live, Op::Pane) => {
                return Err("the library is beside the plan while planning");
            }
            (_, op) => op,
        };
        // The switch, from a key: the same ways in and out as its buttons.
        if let Op::Mode(to) = op {
            let runs = self
                .engine
                .0
                .plan()
                .steps()
                .iter()
                .any(|step| !step.is_section());
            return match (self.service.mode, to) {
                (Mode::Run, Mode::Live) => Err("end the service first"),
                (Mode::Live, Mode::Run) => Err("a service starts from Plan"),
                (Mode::Plan, Mode::Run) if !runs => Err("the plan has nothing to run yet"),
                _ => Ok(op),
            };
        }
        // In a service whose plan is locked, undo takes back what was
        // last shown, not an edit.
        if op == Op::Undo && self.undoes_takes() {
            return Ok(op);
        }
        match self.service.mode {
            Mode::Plan
                if op == Op::Take
                    && (self.searching.search.picked().is_some() || self.shelf.pick.is_some()) =>
            {
                Ok(Op::AddToPlan)
            }
            Mode::Plan if shows => Err("nothing reaches the projector while planning"),
            Mode::Plan if op == Op::Unlock => Err("nothing is locked while planning"),
            Mode::Plan => Ok(op),
            Mode::Run if manages => Err("end the service first"),
            Mode::Run if edits && self.service.unlocked.is_none() => {
                Err("the plan is locked while it runs")
            }
            Mode::Run
                if matches!(
                    op,
                    Op::MoveUp
                        | Op::MoveDown
                        | Op::NestIn
                        | Op::NestOut
                        | Op::RemoveStep
                        | Op::Rename
                ) =>
            {
                let plan = self.engine.0.plan();
                match self.selected {
                    Some(step) if self.ahead(&plan, step) => Ok(op),
                    _ => Err("only what is still ahead can change"),
                }
            }
            Mode::Run => Ok(op),
            Mode::Live if edits || manages || matches!(op, Op::Save | Op::Unlock) => {
                Err("there is no plan in Live")
            }
            Mode::Live => Ok(op),
        }
    }

    /// Locks the plan again once the service has moved on from the step
    /// it was unlocked at: an unlock is for one change, not for the rest
    /// of the service.
    pub(crate) fn sync_lock(&mut self) {
        let now = self.engine.0.current_step().map(|step| step.id);
        if self.service.unlocked.is_some_and(|at| at != now) || self.service.mode != Mode::Run {
            self.service.unlocked = None;
        }
        let moment = Instant::now();
        self.service.ending.sync(moment);
        if self.service.mode == Mode::Run {
            self.service.arming_start.disarm();
        } else {
            self.service.arming_start.sync(moment);
        }
        if self.service.mode == Mode::Plan || self.windows.stage.is_none() {
            self.service.closing_stage.disarm();
        } else {
            self.service.closing_stage.sync(moment);
        }
    }

    /// Opens the stage window, or closes it. In a run or Live closing it
    /// is asked twice: the first press only arms it, so one stray F7
    /// doesn't take the picture from in front of everyone. By hand, the
    /// wish holds until the mode changes.
    pub(crate) fn toggle_stage(&mut self) {
        let open = self.windows.stage.is_some();
        if open && self.service.mode != Mode::Plan {
            if !self.service.closing_stage.press(Instant::now()) {
                return;
            }
        } else {
            self.service.closing_stage.disarm();
        }
        self.windows.stage_wish = Some(!open);
    }

    /// The Plan or Live button of the switch. Run is entered by starting
    /// the service and left by ending it.
    pub(crate) fn set_mode(&mut self, to: Mode) -> Task<Message> {
        self.service.starting = None;
        // A start asked for once was asked of the mode that is left.
        self.service.arming_start.disarm();
        self.service.rehearsal = None;
        self.service.rehearsed = None;
        self.side_panel.put_away();
        self.rail.ring = None;
        self.rail.pull = None;
        self.side_panel.plan_typed = None;
        match (self.service.mode, to) {
            (from, to) if from == to => {}
            (Mode::Run, _) | (_, Mode::Run) => {}
            (from, to) => {
                // Whatever was on the projector goes with the mode that
                // put it there.
                self.engine.0.clear();
                self.engine.0.clear_preview();
                // Live is a service with no plan: one show from entering
                // it to leaving it, a step for each thing shown.
                if from == Mode::Live {
                    self.engine.0.end_show();
                }
                self.engine.0.rewind();
                if to == Mode::Live {
                    self.begin_show(None);
                }
                self.selected = None;
                self.searching.search.unpick();
                self.service.mode = to;
            }
        }
        self.preload()
    }

    /// Every way into a service comes here: the switch's Run, the strip's
    /// Start, their key and a script. The first ask only arms the start;
    /// asked again while armed, the service starts
    /// ([`start_service`](Self::start_service)).
    pub(crate) fn ask_to_start(&mut self) -> Task<Message> {
        if let Err(why) = self.op_in_mode(Op::Mode(Mode::Run)) {
            self.refuse(why);
            return Task::none();
        }
        if self.service.mode != Mode::Plan {
            return Task::none();
        }
        if self.service.arming_start.press(Instant::now()) {
            return self.start_service();
        }
        log("mode: asked to start the service; asked again, it starts");
        Task::none()
    }

    /// Starts recording a service: of the plan as prepared, whose file is
    /// `Some(file)`, or with `None` one with no plan, that grows one.
    fn begin_show(&mut self, file: Option<Option<std::path::PathBuf>>) {
        let started = match file {
            Some(file) => self.engine.0.start_show(file),
            None => self.engine.0.start_show_without_plan(),
        };
        self.service.told_trouble = false;
        if let Err(err) = started {
            log(format!("mode: the service's show didn't start: {err}"));
        }
    }

    /// Whether undo takes back the last thing shown ([`Engine::undo_take`])
    /// rather than the last edit: in Live, and in a run while its plan is
    /// locked.
    ///
    /// [`Engine::undo_take`]: lantern_engine::Engine::undo_take
    pub(crate) fn undoes_takes(&self) -> bool {
        match self.service.mode {
            Mode::Live => true,
            Mode::Run => self.service.unlocked.is_none(),
            Mode::Plan => false,
        }
    }

    /// Whether the service has started and waits at its first step for
    /// the operator's Go: nothing is on the projector, and nothing plays,
    /// until then.
    pub(crate) fn waiting_to_begin(&self) -> bool {
        self.service.mode == Mode::Run
            && !self.engine.0.waits_to_pick_up()
            && self.engine.0.current_step().is_none()
    }

    /// From planning to running, once the start was asked for twice
    /// ([`ask_to_start`](Self::ask_to_start)). The plan waits at its first
    /// step, lined up as Up next: nothing reaches the projector, and no
    /// sound plays, until the operator says Go.
    pub(crate) fn start_service(&mut self) -> Task<Message> {
        let plan = self.engine.0.plan();
        if self.service.mode != Mode::Plan || !plan.steps().iter().any(|step| !step.is_section()) {
            return Task::none();
        }
        // The pane shows the plan's steps, whatever it was showing.
        if !matches!(self.plan_files.plans.mode, files::Mode::Steps) {
            self.plan_files.plans.cancel();
            self.plan_files.plans.mode = files::Mode::Steps;
        }
        // The look round, once: what it finds is said, and the next ask
        // starts the service anyway.
        let sound = plan
            .steps()
            .iter()
            .any(|step| match &step.action {
                lantern_engine::Action::Show { resource } => {
                    step.sound.is_some() || crate::stage::has_sound(resource)
                }
                _ => false,
            })
            .then(crate::run::before::sound)
            .flatten();
        if self.service.starting.take().is_none() {
            let issues: Vec<crate::run::before::Trouble> = self
                .issues(&plan)
                .into_iter()
                .map(|issue| crate::run::before::Trouble {
                    level: issue.level,
                    label: plan
                        .get(issue.step)
                        .map_or_else(String::new, |step| step.label.clone()),
                    what: issue.what,
                })
                .collect();
            let last = self.service.last_sound.of(&self.windows.setup);
            let worries = crate::run::before::worries(&issues, sound.as_ref(), last.as_deref());
            if !worries.is_empty() {
                log(format!("mode: before the service starts: {worries:?}"));
                self.service.starting = Some(worries);
                return Task::none();
            }
        }
        if let Some(sound) = sound.filter(|sound| !sound.output.is_empty())
            && let Err(error) = self
                .service
                .last_sound
                .keep(&self.windows.setup, &sound.output)
        {
            log(format!("mode: the sound output was not kept: {error}"));
        }
        self.service.rehearsal = None;
        self.service.rehearsed = None;
        self.side_panel.put_away();
        self.rail.ring = None;
        self.rail.pull = None;
        self.side_panel.plan_typed = None;
        self.plan_edit.editing = None;
        self.selected = None;
        self.searching.search.unpick();
        self.searching.open = false;
        self.engine.0.clear_preview();
        self.engine.0.rewind();
        let file = self
            .plan_files
            .plans
            .file()
            .map(std::path::Path::to_path_buf);
        self.begin_show(Some(file));
        self.service.mode = Mode::Run;
        self.service.opened.clear();
        self.service.unlocked = None;
        self.service.ending.disarm();
        self.service.arming_start.disarm();
        log("mode: the service starts, waiting at its first step for Go");
        self.preload()
    }

    /// From running back to planning. Asked twice: the first press only
    /// arms it, so one stray click doesn't empty the projector.
    pub(crate) fn end_service(&mut self) -> Task<Message> {
        if self.service.mode != Mode::Run {
            return Task::none();
        }
        if !self.service.ending.press(Instant::now()) {
            return Task::none();
        }
        self.engine.0.clear();
        self.engine.0.clear_preview();
        // Its log says it ended. Edits made during it stay in its copy
        // (`Engine::show_copy`), for a later ask whether to keep them; the
        // plan is as it was before the service.
        self.engine.0.end_show();
        self.engine.0.rewind();
        self.selected = None;
        self.service.unlocked = None;
        self.service.mode = Mode::Plan;
        log("mode: the service ended");
        self.preload()
    }

    /// Unlocks the running plan for a change to what is ahead, or locks
    /// it again.
    pub(crate) fn toggle_unlock(&mut self) {
        if self.service.mode != Mode::Run {
            return;
        }
        self.service.unlocked = match self.service.unlocked {
            Some(_) => {
                self.plan_edit.editing = None;
                None
            }
            None => Some(self.engine.0.current_step().map(|step| step.id)),
        };
    }

    /// Makes a plan of what was shown this session, in the order it was
    /// shown, and opens it for planning.
    pub(crate) fn save_session(&mut self) -> Task<Message> {
        if self.service.mode != Mode::Live {
            return Task::none();
        }
        let mut plan = Plan::new(format!("Sesión {}", files::today()));
        let mut last = None;
        for entry in self.engine.0.takes() {
            // Shown twice running is one step.
            if last.as_ref() == Some(&entry.resource.id) {
                continue;
            }
            last = Some(entry.resource.id.clone());
            plan.show(entry.resource);
        }
        if plan.is_empty() {
            return Task::none();
        }
        match self.plan_files.plans.store().adopt(plan) {
            Ok(path) => {
                let _ = self.set_mode(Mode::Plan);
                let replaced = self
                    .plan_files
                    .plans
                    .switch(&self.engine.0, files::Switch::Open(path));
                self.switched(replaced)
            }
            Err(err) => {
                self.plan_files.plans.notice =
                    Some(Notice::Failed(format!("Couldn't save it: {err}")));
                Task::none()
            }
        }
    }

    /// About how wide [`mode_switch`](App::mode_switch) is.
    pub(crate) fn switch_wide(&self) -> f32 {
        match self.service.mode {
            Mode::Run => {
                let end = if self.service.ending.is_armed(Instant::now()) {
                    AGAIN_TO_END
                } else {
                    END
                };
                SWITCH + 8.0 + crate::ui::widgets::steady(end, BODY) + 28.0
            }
            Mode::Plan | Mode::Live => SWITCH,
        }
    }

    /// The switch between the modes, and in a run the way out of it.
    pub(crate) fn mode_switch(&self) -> Element<'_, Message> {
        let p = self.palette;
        // Every mode keeps its place in every mode, so nothing moves when
        // a run starts or ends. In a run the others are reached by ending
        // it: they show, dimmed and unpressable.
        let shown = Mode::ALL;
        let running = self.service.mode == Mode::Run;
        const TALL: f32 = 32.0;
        let place = |mode: Mode| {
            let at = shown.iter().position(|shown| *shown == mode).unwrap_or(0);
            at as f32 * (PILL_WIDE + PILL_GAP)
        };
        let (fill, ink) = look::pill_colours(p, self.service.mode.tone());
        // On its way from the mode it left: across, and from its colour.
        let (aside, fill) = match self.motion.slide() {
            Some((from, along)) => (
                crate::ui::motion::between(place(from), place(self.service.mode), along),
                crate::ui::motion::blend(look::pill_colours(p, from.tone()).0, fill, along),
            ),
            None => (place(self.service.mode), fill),
        };
        // Until the light arrives, the mode it is going to keeps a plain
        // pill's ground and takes its ink as the light comes: dark ink on
        // the dark strip, it was gone for the length of the slide.
        let (plain_fill, plain_ink) = look::pill_colours(p, Tone::Plain);
        let (ink, waiting) = match self.motion.slide() {
            Some((_, along)) => (
                crate::ui::motion::blend(plain_ink, ink, along),
                Some(plain_fill),
            ),
            None => (ink, None),
        };
        let ground = row![
            Space::new().width(place(self.service.mode)),
            container(Space::new().width(PILL_WIDE).height(TALL)).style(move |_| {
                container::Style {
                    background: waiting.map(Into::into),
                    border: iced::Border {
                        radius: (TALL / 2.0).into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                }
            }),
        ]
        // The first layer gives the stack its size: as wide as every pill.
        .width(shown.len() as f32 * (PILL_WIDE + PILL_GAP) - PILL_GAP)
        .height(TALL);
        let lit = row![
            Space::new().width(aside),
            container(Space::new().width(PILL_WIDE).height(TALL)).style(move |_| {
                container::Style {
                    background: Some(fill.into()),
                    border: iced::Border {
                        radius: (TALL / 2.0).into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                }
            }),
        ]
        .width(shown.len() as f32 * (PILL_WIDE + PILL_GAP) - PILL_GAP)
        .height(TALL);
        let plan_has_steps = self
            .engine
            .0
            .plan()
            .steps()
            .iter()
            .any(|step| !step.is_section());
        let buttons = shown.iter().map(|&mode| {
            let on = mode == self.service.mode;
            // Run is reached by starting the service: pressed, it starts
            // it, as Start the service does. The mode it is in is
            // pressable too, to no effect: unpressable, it would look
            // switched off.
            let starts = !on && mode == Mode::Run;
            let armed_run = starts && self.service.arming_start.is_armed(Instant::now());
            let (can_start, start_says) = start_from(self.service.mode, plan_has_steps, armed_run);
            let label = container(
                text(if armed_run { "Start?" } else { mode.name() })
                    .size(BODY)
                    .font(if on || armed_run { BOLD } else { MEDIUM })
                    .wrapping(text::Wrapping::None),
            )
            .center_x(Fill)
            .center_y(Fill);
            // In a run, the others wait for its end.
            let shut = running && !on;
            let pill = button(label)
                .width(PILL_WIDE)
                .height(TALL)
                .padding(0)
                .on_press_maybe(match (shut, starts) {
                    (true, _) => None,
                    (false, true) => can_start.then_some(Message::Mode(ModeMsg::Start)),
                    (false, false) => Some(Message::Mode(ModeMsg::Set(mode))),
                });
            // The others are flat on the switch's ground: one switch,
            // not three buttons.
            let pill: Element<'_, Message> = match (on, armed_run) {
                (true, _) => pill.style(look::pill_clear(ink)).into(),
                (false, true) => pill.style(look::pill(p, Tone::Live)).into(),
                (false, false) => pill.style(look::strip_item(p, Tone::Plain)).into(),
            };
            let does = match mode {
                Mode::Plan if shut => "End the service to plan",
                Mode::Live if shut => "End the service to show with no plan",
                Mode::Plan => "Make and manage plans",
                Mode::Run if starts => start_says,
                Mode::Run => START_HINT,
                Mode::Live => "Show with no plan",
            };
            let hint = if starts && !can_start {
                does.to_string()
            } else {
                keys::with_key(does, Op::Mode(mode))
            };
            hinted(p, pill, hint, tooltip::Position::Bottom)
        });
        let track = p.surface_container_highest;
        let mut switch = row![
            container(iced::widget::stack![
                ground,
                lit,
                row(buttons).spacing(PILL_GAP)
            ])
            .style(move |_| container::Style {
                background: Some(track.into()),
                border: iced::Border {
                    radius: (TALL / 2.0).into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            })
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        match self.service.mode {
            Mode::Run => {
                switch = switch.push(hinted(
                    p,
                    lantern_ui::confirm_button(
                        p,
                        &self.service.ending,
                        Instant::now(),
                        END,
                        AGAIN_TO_END,
                        Tone::Plain,
                        lantern_ui::ControlSize::Md,
                        Message::Mode(ModeMsg::End),
                    ),
                    keys::with_key("Back to planning", Op::Mode(Mode::Plan)),
                    tooltip::Position::Bottom,
                ));
            }
            Mode::Plan | Mode::Live => {}
        }
        switch.into()
    }

    /// The line at the top of the pane. It has no standing words: it says
    /// why something was just refused, and in a run it holds Unlock. With
    /// neither, it takes no room, but it is always there, so the pane's
    /// other children keep their places.
    pub(crate) fn mode_note(&self) -> Element<'_, Message> {
        let p = self.palette;
        // The look round found something: what, and the two ways on.
        if let Some(worries) = &self.service.starting {
            let mut card = column![
                text("Before you start")
                    .size(META)
                    .font(BOLD)
                    .color(p.tertiary)
            ]
            .spacing(6);
            for worry in worries {
                card = card.push(text(worry.clone()).size(META).color(p.on_surface));
            }
            card = card.push(
                row![
                    pill(
                        p,
                        "Start anyway",
                        Tone::Live,
                        PILL,
                        Some(Message::Mode(ModeMsg::StartAnyway))
                    )
                    .width(Fill),
                    pill(
                        p,
                        "Not yet",
                        Tone::Plain,
                        PILL,
                        Some(Message::Mode(ModeMsg::NotYet))
                    )
                    .width(Fill),
                ]
                .spacing(6),
            );
            return container(card)
                .padding([8, 10])
                .style(move |_| container::Style {
                    background: Some(p.surface_container_highest.into()),
                    border: iced::Border {
                        radius: 12.0.into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                })
                .into();
        }
        // A service waiting for the operator, with nothing on the projector:
        // cut short, where it was and the way back to it; just started, its
        // first step. Show Begin on this card only when the Next pane is
        // occupied by a step preview and hides the dashboard's Begin button.
        let plan = self.engine.0.plan();
        let label_of = |step: StepId| {
            plan.get(step)
                .map_or_else(String::new, |step| step.label.clone())
        };
        let held = (self.service.mode == Mode::Run && self.engine.0.waits_to_pick_up())
            .then(|| self.engine.0.place());
        let waiting = match held {
            Some(place) => {
                let slide = match place.frame {
                    0 => String::new(),
                    frame => format!(", slide {}", frame + 1),
                };
                let at = match (place.step, &place.resource) {
                    (Some(step), _) => label_of(step),
                    (None, Some(resource)) => resource.title.clone(),
                    (None, None) => String::new(),
                };
                Some((
                    format!("The service was at “{at}”{slide}."),
                    "Nothing is on the projector until you pick it up.",
                    Some("Pick up there"),
                ))
            }
            None if self.waiting_to_begin() => {
                let first = self.engine.0.up_next().map(|step| step.id);
                Some((
                    match first {
                        Some(step) => format!("Ready at “{}”.", label_of(step)),
                        None => "Ready.".to_string(),
                    },
                    "Nothing is on the projector, and nothing plays, until you begin.",
                    self.next_previews().then_some("Begin"),
                ))
            }
            None => None,
        };
        if let Some((said, until, act)) = waiting {
            let mut card = column![
                text(said).size(META).color(p.on_surface),
                text(until).size(META).color(p.on_surface_variant),
            ]
            .spacing(6);
            if let Some(act) = act {
                card = card.push(
                    pill(
                        p,
                        &keys::with_key(act, Op::Next),
                        Tone::Live,
                        PILL,
                        Some(Message::Key {
                            op: Op::Next,
                            only_if_empty: false,
                        }),
                    )
                    .width(Fill),
                );
            }
            return container(card)
                .padding([8, 10])
                .style(move |_| container::Style {
                    background: Some(p.surface_container_highest.into()),
                    border: iced::Border {
                        radius: 12.0.into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                })
                .into();
        }
        // Something was just refused: the note says why, lit, and shakes
        // its head once. A refusal with nothing to see reads as a fault.
        // Outside a run it has no room of its own: a refusal is said
        // over the pane ([`Self::refusal_over`]), so nothing under it moves.
        if self.service.mode != Mode::Run {
            return Space::new().height(0).into();
        }
        self.note_line(false)
    }

    /// Why something was just refused, laid over the top of the pane
    /// outside a run. In the pane it pushed every row down as it came and
    /// let them back up as it went. Nothing, in a run or with nothing
    /// refused.
    pub(crate) fn refusal_over(&self) -> Element<'_, Message> {
        if self.service.mode == Mode::Run || self.motion.why().is_none() {
            return Space::new().height(0).into();
        }
        container(self.note_line(true)).padding([10, 12]).into()
    }

    /// The note's line: why something was refused, lit, shaking its head
    /// once, and Unlock in a run. `over` what is under it, its ground
    /// hides that; in its own room it is clear at rest.
    fn note_line(&self, over: bool) -> Element<'_, Message> {
        let p = self.palette;
        let refused = self.motion.why();
        let at_rest = p.on_surface_variant;
        let words = match refused {
            Some((why, _)) => capitalised(why),
            None => String::new(),
        };
        let lit = |rest: iced::Color, lit: iced::Color| match refused {
            Some((_, Some(faded))) => crate::ui::motion::blend(lit, rest, faded * faded),
            Some((_, None)) => lit,
            None => rest,
        };
        let colour = lit(at_rest, p.tertiary);
        let ground = match over {
            true => lit(
                p.surface_container_highest,
                crate::ui::motion::blend(p.surface_container_highest, p.tertiary, 0.3),
            ),
            false => lit(
                iced::Color::TRANSPARENT,
                crate::ui::palette::Palette::tint(p.tertiary, 0.3),
            ),
        };
        let aside = self.motion.nudge();
        let mut line = row![
            container(
                text(words)
                    .size(META)
                    .color(colour)
                    .wrapping(text::Wrapping::None)
            )
            .width(Fill)
            .clip(true)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if self.service.mode == Mode::Run {
            let (label, does, tone) = match self.service.unlocked {
                Some(_) => ("Done", "Lock the plan again", Tone::Solid),
                None => (
                    "Unlock to edit",
                    "Change what is still ahead",
                    Tone::Selected,
                ),
            };
            line = line.push(hinted(
                p,
                button(
                    text(label)
                        .size(META)
                        .font(BOLD)
                        .wrapping(text::Wrapping::None),
                )
                .padding([4, 10])
                .on_press(Message::Key {
                    op: Op::Unlock,
                    only_if_empty: false,
                })
                .style(look::pill(p, tone)),
                keys::with_key(does, Op::Unlock),
                tooltip::Position::Bottom,
            ));
        }
        container(line)
            .padding(
                iced::Padding::default()
                    .top(6.0)
                    .bottom(6.0)
                    .left(10.0 + aside)
                    .right(10.0 - aside),
            )
            .style(move |_| container::Style {
                background: Some(ground.into()),
                border: iced::Border {
                    radius: 12.0.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            })
            .into()
    }

    /// The pane in Live, where the plan would be: what was shown this
    /// session, newest last, and the way to make a plan of it. When nothing
    /// has been shown yet, it explains how to show something live.
    pub(crate) fn session_pane(&self) -> Element<'_, Message> {
        let p = self.palette;
        let shown = self.engine.0.takes();
        let on = self.stage.program.as_ref().map(|scene| &scene.resource);
        let mut rows = column![].spacing(2);
        for entry in &shown {
            let live = on.is_some_and(|on| on.shows_same(&entry.resource));
            let colour = if live { p.tertiary } else { p.on_surface };
            rows = rows.push(
                row![
                    text(
                        chrono::DateTime::<chrono::Local>::from(entry.at)
                            .format("%H:%M")
                            .to_string()
                    )
                    .size(META)
                    .color(p.on_surface_variant)
                    .width(44),
                    look::icon(Icon::of(&entry.resource.kind), 13.0, colour),
                    container(
                        single_line(entry.resource.title.clone())
                            .size(BODY)
                            .color(colour)
                    )
                    .width(Fill)
                    .clip(true),
                ]
                .spacing(8)
                .padding([6, 8])
                .align_y(Alignment::Center),
            );
        }
        let body: Element<'_, Message> = if shown.is_empty() {
            container(
                column![
                    text("Nothing shown yet")
                        .size(BODY)
                        .color(p.on_surface_variant),
                    text("Pick something from the library or the search to show it live.")
                        .size(META)
                        .color(p.on_surface_variant)
                        .center(),
                ]
                .spacing(4)
                .align_x(Alignment::Center),
            )
            .center(Fill)
            .padding([0, 12])
            .into()
        } else {
            crate::ui::widgets::scrolling(rows).into()
        };
        let count = shown.len();
        let pane = column![
            self.mode_note(),
            row![
                text("Shown this session")
                    .size(META)
                    .font(BOLD)
                    .color(p.on_surface_variant),
                Space::new().width(Fill),
                chip(p, &count.to_string(), Tone::Plain),
            ]
            .padding([4, 8])
            .align_y(Alignment::Center),
            container(body).height(Fill),
            pill(
                p,
                "Save these as a plan",
                Tone::Selected,
                PILL,
                (count > 0).then_some(Message::Mode(ModeMsg::SaveSession)),
            )
            .width(Fill),
        ]
        .spacing(8)
        .padding([16, 12])
        .height(Fill);
        iced::widget::stack![pane, self.refusal_over()]
            .width(Fill)
            .height(Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use lantern_engine::{Action, FlowOf, Plan, Repeat};

    use super::{AGAIN_TO_START_HINT, Does, Mode, ModeMsg, START_HINT, ShowMsg, does, start_from};
    use crate::Message;
    use crate::handlers::tests::app;
    use crate::library::search::SearchMsg;
    use crate::library::shelf::ShelfMsg;
    use crate::plan::files::PlanFilesMsg;
    use crate::plan::rail::Act;
    use crate::windows::WindowMsg;

    #[test]
    fn a_start_asked_for_once_does_not_outlast_the_mode() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        app.engine.0.add(None, "Prayer", Action::Blank);
        let _ = app.update(Message::Mode(ModeMsg::Start));
        assert_eq!(app.service.mode, Mode::Plan, "asked once, it only arms");
        assert!(app.service.arming_start.is_armed(Instant::now()));

        let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Live)));
        assert_eq!(app.service.mode, Mode::Live);
        assert!(
            !app.service.arming_start.is_armed(Instant::now()),
            "Live doesn't show Start? for what was asked of Plan"
        );
        // Back in Plan, the next ask is a first ask again.
        let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));
        let _ = app.update(Message::Mode(ModeMsg::Start));
        assert_eq!(app.service.mode, Mode::Plan);
    }

    #[test]
    fn the_run_pill_is_pressed_only_where_a_service_can_start() {
        assert_eq!(start_from(Mode::Plan, true, false), (true, START_HINT));
        assert_eq!(
            start_from(Mode::Plan, true, true),
            (true, AGAIN_TO_START_HINT)
        );
        let (pressed, says) = start_from(Mode::Plan, false, false);
        assert!(!pressed && says.contains("Add a step"), "{says}");
        // From Live it is never pressed, armed or not, with steps or not:
        // it says where a service starts instead of refusing the press.
        for (has_steps, armed) in [(true, false), (true, true), (false, false)] {
            let (pressed, says) = start_from(Mode::Live, has_steps, armed);
            assert!(!pressed && says.contains("Switch to Plan"), "{says}");
        }
    }

    #[test]
    fn every_move_through_the_stage_reaches_the_projector() {
        for show in [
            ShowMsg::Resume,
            ShowMsg::GotoFrame(2),
            ShowMsg::Attachment(0),
            ShowMsg::BackToSlides { next: true },
            ShowMsg::Scrub(1.5),
            ShowMsg::Scrubbed,
        ] {
            assert_eq!(does(&Message::Show(show.clone())), Does::Shows, "{show:?}");
        }
    }

    #[test]
    fn a_rail_edit_changes_its_step_or_the_plan() {
        let step = Plan::default().insert(0, "Black", Action::Blank);
        for act in [
            Act::SetJoined(FlowOf::Step(step), true),
            Act::SetRepeat(FlowOf::Step(step), Repeat::Forever),
            Act::SetShuffle(FlowOf::Step(step), true),
            Act::SectionColor(step, 3),
        ] {
            assert_eq!(
                does(&Message::Rail(act.clone())),
                Does::EditsStep(step),
                "{act:?}"
            );
        }
        for act in [
            Act::SetJoined(FlowOf::Plan, true),
            Act::SetRepeat(FlowOf::Plan, Repeat::Forever),
            Act::SetShuffle(FlowOf::Plan, false),
        ] {
            assert_eq!(
                does(&Message::Rail(act.clone())),
                Does::EditsPlan,
                "{act:?}"
            );
        }
        let typed = Message::Rail(Act::RepeatUntil("10:30".into()));
        assert_eq!(does(&typed), Does::Neither, "typing holds nothing yet");
    }

    #[test]
    fn plan_files_are_managed_only_outside_a_service() {
        let step = Plan::default().insert(0, "Black", Action::Blank);
        let path = PathBuf::from("plan.json");
        for manage in [
            PlanFilesMsg::Template(true),
            PlanFilesMsg::Duplicate,
            PlanFilesMsg::Delete,
            PlanFilesMsg::ToggleImport,
            PlanFilesMsg::Import(None),
            PlanFilesMsg::FromTemplate(path.clone()),
            PlanFilesMsg::SetTemplate(path.clone(), true),
            PlanFilesMsg::Open(path.clone()),
            PlanFilesMsg::Discard,
            PlanFilesMsg::SaveFirst,
            PlanFilesMsg::Leave,
            PlanFilesMsg::Close,
            PlanFilesMsg::EditName,
            PlanFilesMsg::Name("Easter".into()),
            PlanFilesMsg::SubmitName,
        ] {
            let message = Message::PlanFiles(manage.clone());
            assert_eq!(does(&message), Does::ManagesPlans, "{manage:?}");
        }
        let keep = Message::PlanFiles(PlanFilesMsg::KeepCopy(step));
        assert_eq!(does(&keep), Does::EditsStep(step));
        for free in [
            PlanFilesMsg::Settings,
            PlanFilesMsg::Export,
            PlanFilesMsg::Exported(Ok(String::new())),
            PlanFilesMsg::ImportPath(String::new()),
            PlanFilesMsg::Imported(Ok(path.clone())),
            PlanFilesMsg::CheckFiles,
            PlanFilesMsg::KeptCopy(step, Ok(path.clone())),
        ] {
            let message = Message::PlanFiles(free.clone());
            assert_eq!(does(&message), Does::Neither, "{free:?}");
        }
    }

    #[test]
    fn the_switch_the_search_the_library_and_the_windows_are_free_in_every_mode() {
        for message in [
            Message::Mode(ModeMsg::Set(Mode::Live)),
            Message::Mode(ModeMsg::Start),
            Message::Mode(ModeMsg::StartAnyway),
            Message::Mode(ModeMsg::End),
            Message::Mode(ModeMsg::Rehearse(None)),
            Message::Search(SearchMsg::Query("amazing".into())),
            Message::Search(SearchMsg::PickOnYoutube),
            Message::Shelf(ShelfMsg::Fold("Hymns".into())),
            Message::Window(WindowMsg::CheckOutputs),
        ] {
            assert_eq!(does(&message), Does::Neither, "{message:?}");
        }
    }
}
