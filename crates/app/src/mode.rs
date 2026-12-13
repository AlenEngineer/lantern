//! The two things Lantern is used for, kept apart.
//!
//! - **Plan**: making and managing plans. Nothing reaches the projector.
//! - **Show**: in front of people, where Lantern opens. A show always
//!   runs: of a plan someone made, which is locked unless it is unlocked
//!   for a change to what is still ahead; or of none, where an unnamed
//!   plan grows a step for each thing shown, and can be kept as a plan.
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
use crate::plan::files::{self, PlanFilesMsg};
use crate::plan::rail;
use crate::press::NextPress;
use crate::run::road;
use crate::ui::look::{self, BODY, BOLD, MEDIUM, META, PILL, Tone};
use crate::ui::widgets::{hinted, pill};
use crate::{App, Message, log};

/// What the mode in force holds: which it is, the service's place and
/// its lock, the ask at its end, and the rehearsal under way.
pub(crate) struct ModeState {
    /// What Lantern is being used for: planning, or showing.
    pub(crate) mode: Mode,
    /// The spine is to scroll what is on to its reading line once it is
    /// laid out: the show moved on, or it was asked to come back to now.
    pub(crate) reading: bool,
    /// The running plan is unlocked for a change, and the step the service
    /// was at when it was: it locks again when the service moves on.
    pub(crate) unlocked: Option<Option<StepId>>,
    /// "End the service" was pressed once, awaiting confirmation.
    pub(crate) ending: lantern_ui::ConfirmState,
    /// The plan was asked to play once (Plan's **Play the plan**),
    /// awaiting the second ask, so one stray click never starts a show.
    pub(crate) arming_start: lantern_ui::ConfirmState,
    /// The stage window was asked to close once in a show, awaiting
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
    /// The shows that ended with changes to their plan not answered yet,
    /// newest first: read from where shows are kept, so none is forgotten
    /// across a crash or a restart ([`lantern_engine::Show::waits_for_answer`]).
    pub(crate) waiting: Vec<lantern_engine::Show>,
    /// The newest show ended that waits for its answer, asked on the End
    /// card until answered.
    pub(crate) just_ended: Option<lantern_engine::ShowId>,
    /// What keeping a plan just did, said until the next show starts.
    pub(crate) kept: Option<String>,
}

/// The mode switch, the show's start and end, and the rehearsal.
#[derive(Debug, Clone)]
pub(crate) enum ModeMsg {
    /// The Plan or Show button of the mode switch.
    Set(Mode),
    /// Plan's **Play the plan**: the plan open plays in Show. The first
    /// ask arms it; a second, while armed, starts it.
    Start,
    /// "Start anyway", once the look round has said what it found: the
    /// start was asked for twice already.
    StartAnyway,
    /// The look round said something, and the show is not started.
    NotYet,
    /// **End the show**: asked twice. Lantern stays in Show, with no plan.
    End,
    /// Keeps the changes a show that ended made to its plan (`true`), or
    /// lets them go: the answer goes in that show's log.
    Keep(lantern_engine::ShowId, bool),
    /// Keeps the plan a show with no plan grew as a plan of its own.
    SaveSession,
    /// Scrolls the spine back to what is on, at its reading line.
    BackToNow,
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
            mode: Mode::Show,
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
            waiting: Vec::new(),
            just_ended: None,
            kept: None,
            reading: false,
        }
    }
}

/// What Lantern is being used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    Plan,
    Show,
}

impl Mode {
    pub const ALL: [Mode; 2] = [Mode::Plan, Mode::Show];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Plan => "Plan",
            Mode::Show => "Show",
        }
    }

    /// The mode a script or a config names.
    pub fn parse(name: &str) -> Option<Mode> {
        Mode::ALL
            .into_iter()
            .find(|mode| mode.name().eq_ignore_ascii_case(name.trim()))
    }

    /// Its colour on the switch: the plan's own, and the stage's. Never
    /// blackout's red: being in front of people is no alarm.
    fn tone(self) -> Tone {
        match self {
            Mode::Plan => Tone::Solid,
            Mode::Show => Tone::Live,
        }
    }
}

/// How wide each pill of the switch is, and the room between two. Every
/// pill is as wide as the others, so the lit one under them can slide
/// from one to the next.
const PILL_WIDE: f32 = 62.0;
const PILL_GAP: f32 = 2.0;
/// The way out of a show, and the same armed by a first press.
const END: &str = "End the show";
const AGAIN_TO_END: &str = "Again to end it";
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

/// Why something that changes a plan can't be done in a show with no
/// plan.
const NO_PLAN: &str = "this show has no plan: keep it as a plan to change it";

/// A card at the top of the pane, for something said or asked there.
fn note_card<'a>(
    p: crate::ui::palette::Palette,
    card: iced::widget::Column<'a, Message>,
) -> Element<'a, Message> {
    container(card)
        .padding([8, 10])
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(p.surface_container_highest.into()),
            border: iced::Border {
                radius: 12.0.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// Whether `plan` has a step to show: one that isn't a section.
fn playable(plan: &Plan) -> bool {
    plan.steps().iter().any(|step| !step.is_section())
}

/// The most the list of older shows waiting for an answer grows to
/// before it scrolls: about three of them, and never past a quarter of
/// the window, so a short window keeps its room for the plan. Fewer take
/// only their own height.
const WAITING_TALL: f32 = 240.0;

/// The name of the plan `show` ran, as it was last settled.
fn title_of(show: &lantern_engine::Show) -> String {
    show.settled()
        .map_or_else(String::new, |plan| plan.title.clone())
}

/// The name of a plan a show with no plan grew, kept: the day's.
fn day_plan() -> String {
    format!("Sesión {}", files::today())
}

/// The title of the plan saved at `path`, as written there.
fn title_in(path: &std::path::Path) -> Option<String> {
    Plan::load(path).ok().map(|plan| plan.title)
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
    /// Whether a show of a plan someone made is running: the plan is the
    /// rundown, locked unless unlocked, and the clicker follows it.
    pub(crate) fn plays_a_plan(&self) -> bool {
        self.service.mode == Mode::Show && self.engine.0.runs_a_plan()
    }

    /// Whether a show with no plan is running: what is picked is shown,
    /// and the unnamed plan it grows is the rundown.
    pub(crate) fn unplanned(&self) -> bool {
        self.service.mode == Mode::Show && !self.engine.0.runs_a_plan()
    }

    /// Whether the plan can be changed now: always while planning, and in
    /// a show of a plan only once it is unlocked.
    pub(crate) fn can_edit(&self) -> bool {
        match self.service.mode {
            Mode::Plan => true,
            Mode::Show => self.plays_a_plan() && self.service.unlocked.is_some(),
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
                .then_some("the phone waits until the show");
        }
        let planned = self.plays_a_plan();
        match (self.service.mode, does(message)) {
            (_, Does::Neither) => None,
            (Mode::Plan, Does::Shows) => Some("nothing reaches the projector while planning"),
            (Mode::Plan, _) => None,
            (Mode::Show, Does::Shows) => None,
            (Mode::Show, _) if !planned => Some(NO_PLAN),
            (Mode::Show, Does::ManagesPlans) => Some("end the show first"),
            (Mode::Show, Does::EditsPlan) if self.service.unlocked.is_some() => None,
            (Mode::Show, Does::EditsStep(id)) if self.service.unlocked.is_some() => (!self
                .ahead(&self.engine.0.plan(), id))
            .then_some("only what is still ahead can change"),
            (Mode::Show, _) => Some("the plan is locked while it runs"),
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
            (Mode::Show, Op::In) => Op::Next,
            (Mode::Show, Op::Out) => Op::Prev,
            (Mode::Show, Op::Pane) => {
                return Err("the library is beside the plan while planning");
            }
            (_, op) => op,
        };
        // The switch, from a key: the same ways in and out as its buttons.
        // Out of a show of a plan to planning ends it, asked twice.
        if let Op::Mode(_) = op {
            return Ok(op);
        }
        // In a show whose plan is locked, undo takes back what was last
        // shown, not an edit.
        if op == Op::Undo && self.undoes_takes() {
            return Ok(op);
        }
        let planned = self.plays_a_plan();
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
            // The plan a show with no plan grew is kept with Save.
            Mode::Show if !planned && op == Op::Save => Ok(op),
            // Its list of plans is where a plan is played from.
            Mode::Show if !planned && op == Op::Open => Ok(op),
            Mode::Show if !planned && (edits || manages || op == Op::Unlock) => Err(NO_PLAN),
            Mode::Show if !planned => Ok(op),
            Mode::Show if manages => Err("end the show first"),
            Mode::Show if edits && self.service.unlocked.is_none() => {
                Err("the plan is locked while it runs")
            }
            Mode::Show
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
            Mode::Show => Ok(op),
        }
    }

    /// Locks the plan again once the service has moved on from the step
    /// it was unlocked at: an unlock is for one change, not for the rest
    /// of the service. However it was locked, no field stays open on a
    /// plan that can't be changed: what was typed in it stays, the keys
    /// are the show's again, and [`keep_look`](Self::keep_look) lets go
    /// of the step it was on.
    pub(crate) fn sync_lock(&mut self) {
        let now = self.engine.0.current_step().map(|step| step.id);
        if self.service.unlocked.is_some_and(|at| at != now) || !self.plays_a_plan() {
            self.service.unlocked = None;
        }
        if !self.can_edit() {
            self.end_inline_edit(true);
        }
        let moment = Instant::now();
        self.service.ending.sync(moment);
        if self.service.mode == Mode::Show {
            self.service.arming_start.disarm();
        } else {
            self.service.arming_start.sync(moment);
        }
        if self.stage_up() {
            self.service.closing_stage.sync(moment);
        } else {
            self.service.closing_stage.disarm();
        }
    }

    /// Opens the stage window, or closes it. Closing a stage up in front
    /// of the room, in a show or left up after one, is asked twice: the
    /// first press only arms it, so one stray F7 doesn't take the picture
    /// from in front of everyone. By hand, the wish holds until the mode
    /// changes.
    pub(crate) fn toggle_stage(&mut self) {
        let open = self.windows.stage.is_some();
        if self.stage_up() {
            if !self.service.closing_stage.press(Instant::now()) {
                return;
            }
        } else {
            self.service.closing_stage.disarm();
        }
        self.windows.stage_wish = Some(!open);
    }

    /// The Plan or Show button of the switch. Out of a show of a plan,
    /// to planning, is ending it ([`end_service`](Self::end_service));
    /// into Show from Plan starts a show with no plan.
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
            (Mode::Show, Mode::Plan) if self.plays_a_plan() => return self.end_service(Mode::Plan),
            (_, to) => {
                // Whatever was on the projector goes with the mode that
                // put it there, and a show with no plan ends with it.
                if self.service.mode == Mode::Show {
                    self.finish_show(true);
                } else {
                    self.engine.0.clear();
                    self.engine.0.clear_preview();
                    self.engine.0.rewind();
                }
                if to == Mode::Show {
                    self.begin_show(None);
                }
                self.selected = None;
                self.searching.search.unpick();
                self.service.mode = to;
            }
        }
        self.preload()
    }

    /// Plan's **Play the plan**, and a script's start. The first ask only
    /// arms it; asked again while armed, the plan plays in Show
    /// ([`start_service`](Self::start_service)).
    pub(crate) fn ask_to_start(&mut self) -> Task<Message> {
        if self.service.mode != Mode::Plan {
            return Task::none();
        }
        if !self.has_steps() {
            self.refuse("the plan has nothing to show yet");
            return Task::none();
        }
        if self.service.arming_start.press(Instant::now()) {
            return self.start_service();
        }
        log("mode: asked to play the plan; asked again, it plays");
        Task::none()
    }

    /// Whether the plan open has a step to show: the plan as prepared,
    /// never the one a show with no plan grows.
    pub(crate) fn has_steps(&self) -> bool {
        self.engine.0.read_prepared(playable)
    }

    /// Starts recording a show: of the plan as prepared, whose file is
    /// `Some(file)`, or with `None` one with no plan, that grows one.
    pub(crate) fn begin_show(&mut self, file: Option<Option<std::path::PathBuf>>) {
        self.leave_plan_files();
        let started = match file {
            Some(file) => self.engine.0.start_show(file),
            None => self.engine.0.start_show_without_plan(),
        };
        self.service.told_trouble = false;
        if let Err(err) = started {
            log(format!("mode: the show didn't start: {err}"));
        }
    }

    /// What planning left open, put away for a show: every field still
    /// being typed ends (Show draws none of them, and one left open
    /// would take the keys), a plan's name kept as Enter would; and the
    /// plan's file goes back to plain (the list of plans closes, a show
    /// lists them only when asked, Ctrl+O, and an ask about switching
    /// plans is let go).
    fn leave_plan_files(&mut self) {
        self.end_inline_edit(true);
        self.plan_files.plans.cancel();
    }

    /// Ends the show running: the projector is emptied unless not
    /// `empty`, `Ended` goes in its log, and the plan as prepared runs
    /// again. Where its copy of the plan was changed and the change not
    /// answered yet (a show of a plan made, edits to it; a show with no
    /// plan, the plan it grew, unless it was kept as it is), it waits for
    /// its answer, asked on the End card ([`ModeState::just_ended`]).
    fn finish_show(&mut self, empty: bool) {
        let engine = &self.engine.0;
        let id = engine.show_id();
        if empty {
            engine.clear();
        }
        engine.clear_preview();
        engine.end_show();
        engine.rewind();
        self.read_waiting();
        // The End card asks about the newest show that waits: one that
        // ended with nothing to ask leaves the one before on it.
        if let Some(id) = id.filter(|id| self.waits(id)) {
            self.service.just_ended = Some(id);
        }
        self.service.kept = None;
    }

    /// Reads again which shows wait for an answer, from where they are kept.
    pub(crate) fn read_waiting(&mut self) {
        self.service.waiting = self.engine.0.shows_waiting();
        if let Some(id) = &self.service.just_ended
            && !self.waits(id)
        {
            self.service.just_ended = None;
        }
    }

    /// Whether the show `id` waits for an answer.
    fn waits(&self, id: &lantern_engine::ShowId) -> bool {
        self.service.waiting.iter().any(|show| show.id() == id)
    }

    /// Whether undo takes back the last thing shown ([`Engine::undo_take`])
    /// rather than the last edit: in a show with no plan, and in a show of
    /// a plan while its plan is locked.
    ///
    /// [`Engine::undo_take`]: lantern_engine::Engine::undo_take
    pub(crate) fn undoes_takes(&self) -> bool {
        match self.service.mode {
            Mode::Show => !self.plays_a_plan() || self.service.unlocked.is_none(),
            Mode::Plan => false,
        }
    }

    /// Whether a show of a plan has started and waits at its first step
    /// for the operator's Go: nothing is on the projector, and nothing
    /// plays, until then.
    pub(crate) fn waiting_to_begin(&self) -> bool {
        self.plays_a_plan()
            && !self.engine.0.waits_to_pick_up()
            && self.engine.0.current_step().is_none()
    }

    /// From planning to showing the plan open, once it was asked for twice
    /// ([`ask_to_start`](Self::ask_to_start)), or from a show with no plan
    /// ([`play_plan`](Self::play_plan)), which goes on, what it showed
    /// still on, until the plan starts. The plan waits at its first step,
    /// lined up as Up next: nothing more reaches the projector, and no
    /// sound plays, until the operator says Go.
    pub(crate) fn start_service(&mut self) -> Task<Message> {
        // The plan as prepared: in a show with no plan, `plan()` is the
        // one the show grows.
        let plan = self.engine.0.read_prepared(Clone::clone);
        if self.plays_a_plan() || !playable(&plan) {
            return Task::none();
        }
        // The pane shows the plan's steps, whatever it was showing: what
        // the look round finds is said over them.
        self.leave_plan_files();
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
        // A search typed before the show is no typing in it: the keys a
        // text box edits with don't wait for it.
        self.searching.typed = false;
        // A show with no plan ends here, what it put on the projector
        // staying on it.
        if self.service.mode == Mode::Show {
            self.finish_show(false);
        }
        self.engine.0.clear_preview();
        self.engine.0.rewind();
        let file = self
            .plan_files
            .plans
            .file()
            .map(std::path::Path::to_path_buf);
        self.begin_show(Some(file));
        self.service.mode = Mode::Show;
        self.service.opened.clear();
        self.service.unlocked = None;
        self.service.ending.disarm();
        self.service.arming_start.disarm();
        log("mode: the plan plays, waiting at its first step for Go");
        self.preload()
    }

    /// Plays a saved plan from a show with no plan, as **Play the plan**
    /// does from Plan: `to` opens and plays, waiting at its first step,
    /// and whatever is on the projector stays on it. Lantern stays in
    /// Show throughout: a plan with nothing to show is refused there,
    /// the look round asks there, over the show with no plan, which goes
    /// on until the plan starts. Only the ask about the open plan's
    /// unsaved changes is Plan's, so Lantern goes there for it, as the
    /// Plan button would.
    pub(crate) fn play_plan(&mut self, to: files::Switch) -> Task<Message> {
        if self.service.mode != Mode::Show || self.plays_a_plan() {
            return Task::none();
        }
        let open = match &to {
            files::Switch::Open(path) => self.plan_files.plans.file() == Some(path.as_path()),
            _ => false,
        };
        // Nothing to show: said here, and the show goes on. A plan that
        // doesn't read is let through, for its switch to say why.
        let (shows, title) = match &to {
            _ if open => (
                self.has_steps(),
                self.engine.0.read_prepared(|plan| plan.title.clone()),
            ),
            files::Switch::Open(path) | files::Switch::FromTemplate(path) => {
                match Plan::load(path) {
                    Ok(plan) => (playable(&plan), plan.title),
                    Err(_) => (true, String::new()),
                }
            }
            // A new plan has nothing to show.
            files::Switch::New => (false, String::new()),
        };
        if !shows {
            self.refuse(match title.is_empty() {
                true => "the plan has nothing to show yet".to_string(),
                false => format!("“{title}” has nothing to show yet"),
            });
            return Task::none();
        }
        self.selected = None;
        self.searching.search.unpick();
        let switched = match open {
            true => {
                self.plan_files.plans.cancel();
                Task::none()
            }
            false => {
                let replaced = self.plan_files.plans.switch(&self.engine.0, to);
                self.switched(replaced)
            }
        };
        match &self.plan_files.plans.mode {
            files::Mode::Steps => {}
            // The open plan couldn't be saved: what to do is asked in Plan.
            files::Mode::Confirm(_) => return Task::batch([switched, self.set_mode(Mode::Plan)]),
            // It didn't open: why is said, and the show goes on.
            _ => return switched,
        }
        Task::batch([switched, self.start_service()])
    }

    /// **End the show**, asked twice: the first press only arms it, so
    /// one stray click doesn't empty the projector. The projector is
    /// emptied, and Lantern goes on in `then`: Show, with a show of no
    /// plan, or Plan. Where the show's copy of the plan was changed,
    /// whether to keep the changes is asked ([`ModeState::just_ended`]).
    pub(crate) fn end_service(&mut self, then: Mode) -> Task<Message> {
        if self.service.mode != Mode::Show {
            return Task::none();
        }
        if !self.service.ending.press(Instant::now()) {
            return Task::none();
        }
        self.finish_show(true);
        self.selected = None;
        self.service.unlocked = None;
        self.searching.search.unpick();
        if then == Mode::Show {
            self.begin_show(None);
        }
        self.service.mode = then;
        log("mode: the show ended");
        self.preload()
    }

    /// The answer to "keep the changes?" about the show `id`, which ended
    /// with its copy of the plan changed: kept, written into its plan and
    /// recorded ([`keep_changes_of`](Self::keep_changes_of)), or let go,
    /// recorded. The show's log alone then says whether it still waits: a keep that
    /// can't be done, or an answer that can't be recorded, says why, and
    /// the show goes on waiting.
    pub(crate) fn keep_changes(&mut self, id: lantern_engine::ShowId, keep: bool) -> Task<Message> {
        let Some(show) = self
            .service
            .waiting
            .iter()
            .find(|show| *show.id() == id)
            .cloned()
        else {
            return Task::none();
        };
        let said = match keep {
            true => match self.keep_changes_of(&show) {
                Ok(said) | Err(said) => Some(said),
            },
            false => {
                log("mode: a show's changes were let go");
                let answer = lantern_engine::Answer::LetGo;
                self.engine.0.answer_show(&id, answer).err().map(|err| {
                    log(format!("mode: the answer about {id} wasn't kept: {err}"));
                    format!("The answer couldn't be kept with the show: {err}")
                })
            }
        };
        self.service.kept = said;
        self.read_waiting();
        Task::none()
    }

    /// Keeps the changes `show` made to its copy of the plan in its plan
    /// ([`keep_into`](Self::keep_into)), and records that it did in the
    /// show's log ([`lantern_engine::Answer::Kept`]): the one way a keep is
    /// done, so no plan is written without its show saying so. What it
    /// did, or why it couldn't.
    fn keep_changes_of(&mut self, show: &lantern_engine::Show) -> Result<String, String> {
        let (path, said) = self.keep_into(show)?;
        let answer = lantern_engine::Answer::Kept(path);
        match self.engine.0.answer_show(show.id(), answer) {
            Ok(_) => Ok(said),
            Err(err) => {
                log(format!(
                    "mode: the show's log doesn't say it was kept: {err}"
                ));
                Err(format!(
                    "{said} The show couldn't note it, so it is asked again: {err}"
                ))
            }
        }
    }

    /// Writes the copy of the plan `show` changed into its plan: for a show
    /// of a plan made, that plan's file; for a show with no plan, the plan
    /// it was kept as before, or, never kept, a new one named for the day.
    /// A plan open in Plan takes them and is saved, so its file has one
    /// writer. The plan's file and what was done, or why it can't be.
    ///
    /// The plan is written over only where it is as the show left it at
    /// its start or its last answer ([`lantern_engine::Show::settled`]),
    /// its name aside: one planned on since, or gone from where it was,
    /// would lose that work or come back, so it is left as it is, and
    /// the show still waits. A plan that holds the copy already, as one
    /// kept whose answer couldn't be recorded, is kept as it is. A name
    /// given since stays.
    fn keep_into(
        &mut self,
        show: &lantern_engine::Show,
    ) -> Result<(std::path::PathBuf, String), String> {
        let couldnt = |err: &dyn std::fmt::Display| format!("The changes couldn't be kept: {err}");
        let mut copy = show
            .plan()
            .cloned()
            .ok_or_else(|| "The show ran no plan to keep.".to_string())?;
        let grown = show.grows();
        let file = match grown {
            true => show.kept_into().map(std::path::Path::to_path_buf),
            false => show.plan_ref().and_then(|plan| plan.path.clone()),
        };
        let store = self.plan_files.plans.store().clone();
        // Never kept, or a plan never saved: a plan of its own.
        let Some(file) = file else {
            if grown || copy.title.trim().is_empty() {
                copy.title = day_plan();
            }
            let path = store.adopt(copy).map_err(|err| couldnt(&err))?;
            let title = title_in(&path).unwrap_or_default();
            log(format!("mode: a show's plan is kept as {}", path.display()));
            return Ok((path, format!("Kept as “{title}” in your plans.")));
        };
        let engine = self.engine.0.clone();
        let open = self.plan_files.plans.file() == Some(file.as_path());
        let now = match open {
            true => engine.plan_and_revision().0,
            false => Plan::load(&file).map_err(|_| {
                let named = match grown {
                    true => "The plan it was kept as".to_string(),
                    false => format!("“{}”", title_of(show)),
                };
                format!("{named} isn't where it was any more, so the changes can't go into it.")
            })?,
        };
        let kept = format!("The changes are kept in “{}”.", now.title);
        // Under the name it has now: a name given since the show stays.
        copy.title.clone_from(&now.title);
        if copy == now {
            return Ok((file, kept));
        }
        let mut was = show.settled().cloned().unwrap_or_default();
        was.title.clone_from(&now.title);
        if was != now {
            log("mode: the plan changed since the show; its changes aren't written over it");
            return Err(format!(
                "“{}” was changed since the show: keeping its changes would undo that. Let them go, or make them in the plan.",
                now.title
            ));
        }
        let written = match open {
            // The plan open in Plan is that plan: it takes them, and is
            // saved, so planning goes on from them.
            true => {
                engine.load_plan(copy);
                match self.plan_files.plans.save(&engine) {
                    true => Ok(()),
                    false => Err("it couldn't be saved".to_string()),
                }
            }
            false => store.rewrite(&file, &copy).map_err(|err| err.to_string()),
        };
        written.map_err(|err| couldnt(&err))?;
        Ok((file, kept))
    }

    /// Unlocks the plan of the show running for a change to what is
    /// ahead, or locks it again.
    pub(crate) fn toggle_unlock(&mut self) {
        if !self.plays_a_plan() {
            return;
        }
        self.service.unlocked = match self.service.unlocked {
            Some(_) => None,
            None => Some(self.engine.0.current_step().map(|step| step.id)),
        };
    }

    /// **Keep it as a plan**: the plan a show with no plan grew as things
    /// were shown, a step each (shown again at once, the same step), in
    /// its order, kept among the plans. The show goes on; kept again, the
    /// same plan is written over.
    pub(crate) fn save_session(&mut self) -> Task<Message> {
        if !self.unplanned() {
            return Task::none();
        }
        let show = self.engine.0.show();
        if !show.plan().is_some_and(|plan| !plan.is_empty()) {
            return Task::none();
        }
        self.service.kept = Some(match self.keep_changes_of(&show) {
            Ok(said) | Err(said) => said,
        });
        Task::none()
    }

    /// About how wide [`mode_switch`](App::mode_switch) is.
    pub(crate) fn switch_wide(&self) -> f32 {
        match self.service.mode {
            Mode::Show => {
                let end = if self.service.ending.is_armed(Instant::now()) {
                    AGAIN_TO_END
                } else {
                    END
                };
                SWITCH + 8.0 + crate::ui::widgets::steady(end, BODY) + 28.0
            }
            Mode::Plan => SWITCH,
        }
    }

    /// The switch between the modes, and in a show the way to end it.
    pub(crate) fn mode_switch(&self) -> Element<'_, Message> {
        let p = self.palette;
        // Every mode keeps its place in every mode, so nothing moves when
        // a show starts or ends. In a show of a plan, Plan is reached by
        // ending it: it shows, unpressable.
        let shown = Mode::ALL;
        let running = self.plays_a_plan();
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
        let buttons = shown.iter().map(|&mode| {
            let on = mode == self.service.mode;
            // The mode it is in is pressable too, to no effect:
            // unpressable, it would look switched off.
            let label = container(
                text(mode.name())
                    .size(BODY)
                    .font(if on { BOLD } else { MEDIUM })
                    .wrapping(text::Wrapping::None),
            )
            .center_x(Fill)
            .center_y(Fill);
            // In a show of a plan, planning waits for its end.
            let shut = running && !on;
            let pill = button(label)
                .width(PILL_WIDE)
                .height(TALL)
                .padding(0)
                .on_press_maybe((!shut).then_some(Message::Mode(ModeMsg::Set(mode))));
            // The others are flat on the switch's ground: one switch,
            // not two buttons.
            let pill: Element<'_, Message> = match on {
                true => pill.style(look::pill_clear(ink)).into(),
                false => pill.style(look::strip_item(p, Tone::Plain)).into(),
            };
            let does = match mode {
                Mode::Plan if shut => "End the show to plan",
                Mode::Plan => "Make and manage plans",
                Mode::Show => "Show: play a plan, or show what you look up",
            };
            let hint = match shut {
                true => does.to_string(),
                false => keys::with_key(does, Op::Mode(mode)),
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
            Mode::Show => {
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
                    "Asked twice: the projector is emptied, and the show is over".to_string(),
                    tooltip::Position::Bottom,
                ));
            }
            Mode::Plan => {}
        }
        switch.into()
    }

    /// The card of answers about keeping: what keeping just did; the show
    /// just ended, asked about ([`ModeState::just_ended`]); and in Plan,
    /// every other show still waiting for its answer. `None` with none.
    fn waiting_card(&self) -> Option<Element<'_, Message>> {
        let p = self.palette;
        let just = self.service.just_ended.as_ref();
        let ended = self
            .service
            .waiting
            .iter()
            .find(|show| Some(show.id()) == just);
        let older: Vec<_> = match self.service.mode {
            Mode::Plan => self
                .service
                .waiting
                .iter()
                .filter(|show| Some(show.id()) != just)
                .collect(),
            Mode::Show => Vec::new(),
        };
        if self.service.kept.is_none() && ended.is_none() && older.is_empty() {
            return None;
        }
        let answers = |id: &lantern_engine::ShowId, keep: &'static str, drop: &'static str| {
            row![
                pill(
                    p,
                    keep,
                    Tone::Selected,
                    PILL,
                    Some(Message::Mode(ModeMsg::Keep(id.clone(), true)))
                )
                .width(Fill),
                pill(
                    p,
                    drop,
                    Tone::Plain,
                    PILL,
                    Some(Message::Mode(ModeMsg::Keep(id.clone(), false)))
                )
                .width(Fill),
            ]
            .spacing(6)
        };
        let mut card = column![].spacing(6);
        if let Some(kept) = &self.service.kept {
            card = card.push(text(kept.clone()).size(META).color(p.on_surface));
        }
        if let Some(show) = ended {
            let grown = show.grows();
            let asked = match (grown, show.plan().map_or(0, |plan| plan.steps().len())) {
                (true, 1) => {
                    "The show grew a plan of 1 thing shown. Keep it as a plan?".to_string()
                }
                (true, n) => {
                    format!("The show grew a plan of {n} things shown. Keep it as a plan?")
                }
                (false, _) => format!(
                    "The plan was changed during the show. Keep the changes in “{}”?",
                    title_of(show)
                ),
            };
            let (keep, drop) = match grown {
                true => ("Keep it as a plan", "Let it go"),
                false => ("Keep the changes", "Let them go"),
            };
            card = card
                .push(text(asked).size(META).color(p.on_surface))
                .push(answers(show.id(), keep, drop));
        }
        // However many wait, they scroll under a height of their own, so
        // the plan stays in sight.
        let mut rows = column![].spacing(6);
        for show in &older {
            let day = chrono::DateTime::<chrono::Local>::from(show.started())
                .format("%a %-d %b at %H:%M")
                .to_string();
            let said = match show.grows() {
                true => format!("The plan grown in the show of {day}"),
                false => format!("Changes to “{}” from the show of {day}", title_of(show)),
            };
            rows = rows
                .push(text(said).size(META).color(p.on_surface_variant))
                .push(answers(show.id(), "Keep", "Let go"));
        }
        if !older.is_empty() {
            // As tall as its rows, up to WAITING_TALL or a quarter of the
            // window: one older show takes one row's height, not the
            // whole box, and a short window leaves the plan its room.
            let most = WAITING_TALL.min(self.windows.dashboard_size.height / 4.0);
            let list = crate::ui::widgets::scrolling(rows).height(iced::Length::Shrink);
            card = card.push(container(list).max_height(most));
        }
        Some(note_card(p, card))
    }

    /// The line at the top of the pane. It has no standing words: it says
    /// why something was just refused, and in a show of a plan it holds
    /// Unlock. With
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
        if let Some(card) = self.waiting_card() {
            return card;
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
        let held = (self.service.mode == Mode::Show && self.engine.0.waits_to_pick_up())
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
                    Some(NextPress::PickUp.words()),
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
                    self.next_previews().then(|| NextPress::Begin.words()),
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
                        &keys::with_key(&act, Op::Next),
                        Tone::Live,
                        PILL,
                        Some(Message::Key {
                            op: Op::Next,
                            waits: keys::Waits::No,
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
        // Outside a show of a plan it has no room of its own: a refusal is
        // said over the pane ([`Self::refusal_over`]), so nothing under it
        // moves.
        if !self.plays_a_plan() {
            return Space::new().height(0).into();
        }
        self.note_line(false)
    }

    /// Why something was just refused, laid over the top of the pane
    /// outside a show of a plan. In the pane it pushed every row down as
    /// it came and let them back up as it went. Nothing, in a show of a
    /// plan or with nothing refused.
    pub(crate) fn refusal_over(&self) -> Element<'_, Message> {
        if self.plays_a_plan() || self.motion.why().is_none() {
            return Space::new().height(0).into();
        }
        container(self.note_line(true)).padding([10, 12]).into()
    }

    /// The note's line: why something was refused, lit, shaking its head
    /// once, and Unlock in a show of a plan. `over` what is under it, its ground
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
        if self.plays_a_plan() {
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
                    waits: keys::Waits::No,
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
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use lantern_engine::{Action, FlowOf, Plan, Repeat};

    use super::{Does, Mode, ModeMsg, ShowMsg, does};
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

        let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Show)));
        assert_eq!(app.service.mode, Mode::Show);
        assert!(
            !app.service.arming_start.is_armed(Instant::now()),
            "Show doesn't keep a start asked for in Plan"
        );
        // Back in Plan, the next ask is a first ask again.
        let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));
        let _ = app.update(Message::Mode(ModeMsg::Start));
        assert_eq!(app.service.mode, Mode::Plan);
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
            Message::Mode(ModeMsg::Set(Mode::Show)),
            Message::Mode(ModeMsg::Keep(
                lantern_engine::ShowId::from_time(std::time::SystemTime::now()),
                true,
            )),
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
