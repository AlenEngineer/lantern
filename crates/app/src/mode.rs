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
    /// A show just ended with its copy of the plan changed: whether to
    /// keep the changes is asked until answered.
    pub(crate) keeping: Option<Keeping>,
    /// Where the unnamed plan of the show running was kept, so keeping it
    /// again writes the same plan, not another.
    pub(crate) kept_as: Option<std::path::PathBuf>,
    /// What keeping a plan just did, said until the next show starts.
    pub(crate) kept: Option<String>,
}

/// The copy of a plan a show ended with, changed during it: what
/// [`ModeMsg::Keep`] keeps.
#[derive(Debug, Clone)]
pub(crate) struct Keeping {
    /// The copy, with every edit made during the show.
    pub(crate) copy: Plan,
    /// The plan's file: for a show of a plan someone made, its own; for
    /// a show with no plan, where it was kept during the show
    /// ([`ModeState::kept_as`]), so keeping it at the end writes that
    /// plan again rather than another.
    pub(crate) file: Option<std::path::PathBuf>,
    /// The show had no plan: its copy grew a step for each thing shown,
    /// and is kept as a new plan.
    pub(crate) grown: bool,
    /// The plan the changes would go over, as it was: for a show of a
    /// plan, when the show started (its log's header); for a show with
    /// no plan, the plan it was kept as, when the show ended. Changed
    /// since (planned on, or another show's changes kept into it), it is
    /// not written over.
    pub(crate) under: Option<Plan>,
    /// What became of an earlier ask this one took the place of, not
    /// answered: said with this one, as long as it is asked.
    pub(crate) set_aside: Option<String>,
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
    /// Keeps the changes a show just ended made to its plan (`true`), or
    /// lets them go.
    Keep(bool),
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
            keeping: None,
            kept_as: None,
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
    /// of the service.
    pub(crate) fn sync_lock(&mut self) {
        let now = self.engine.0.current_step().map(|step| step.id);
        if self.service.unlocked.is_some_and(|at| at != now) || !self.plays_a_plan() {
            self.service.unlocked = None;
        }
        let moment = Instant::now();
        self.service.ending.sync(moment);
        if self.service.mode == Mode::Show {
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

    /// Opens the stage window, or closes it. In a show closing it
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

    /// Whether the plan open has a step to show.
    pub(crate) fn has_steps(&self) -> bool {
        self.engine
            .0
            .read_plan(|plan| plan.steps().iter().any(|step| !step.is_section()))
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
    /// `empty`, `Ended` goes in its log, and the plan as prepared runs again. Where its copy of the
    /// plan was changed during it, whether to keep the changes is asked
    /// ([`ModeState::keeping`]): a show of a plan made, edits to it; a
    /// show with no plan, the plan it grew, unless it was kept already
    /// as it is.
    fn finish_show(&mut self, empty: bool) {
        let engine = &self.engine.0;
        let copy = engine.show_copy();
        let show = engine.show();
        let grown = !engine.runs_a_plan();
        let edited = show
            .events()
            .iter()
            .any(|event| matches!(event.kind, lantern_engine::EventKind::Edited { .. }));
        if empty {
            engine.clear();
        }
        engine.clear_preview();
        engine.end_show();
        engine.rewind();
        // Where this show's plan was kept goes with the show.
        let kept_as = self.service.kept_as.take();
        // Kept already, as it is now: nothing more to keep.
        let kept = grown
            && copy.as_ref().is_some_and(|copy| {
                kept_as
                    .as_ref()
                    .and_then(|path| Plan::load(path).ok())
                    .is_some_and(|kept| kept.steps() == copy.steps())
            });
        // An ask not answered yet stays, unless this show asks its own:
        // then what it asked about is kept beside its plan, so nothing a
        // show changed is let go without being asked, and the new ask
        // says so.
        if let Some(copy) = copy.filter(|copy| edited && !copy.is_empty() && !kept) {
            let (file, under) = match grown {
                true => {
                    let under = kept_as.as_ref().and_then(|path| Plan::load(path).ok());
                    (kept_as, under)
                }
                false => (
                    show.plan_ref().and_then(|plan| plan.path.clone()),
                    show.plan_ref().map(|plan| plan.plan.clone()),
                ),
            };
            let set_aside = self
                .service
                .keeping
                .take()
                .map(|before| self.set_aside(before));
            self.service.keeping = Some(Keeping {
                copy,
                file,
                grown,
                under,
                set_aside,
            });
        }
        self.service.kept = None;
    }

    /// Keeps the changes of an ask not answered, `before`, that a new one
    /// takes the place of, beside their plan; what became of them.
    fn set_aside(&self, before: Keeping) -> String {
        log("mode: an earlier show's changes, not answered, are kept beside");
        // Named for its plan as it is now: a name given since stays.
        let title = before
            .file
            .as_deref()
            .and_then(title_in)
            .or_else(|| before.under.as_ref().map(|plan| plan.title.clone()))
            .unwrap_or_else(|| before.copy.title.clone());
        match self.keep_beside(before.copy, &title) {
            Ok(kept) => {
                format!("The show before wasn't answered: its changes are kept as “{kept}”.")
            }
            Err(err) => {
                format!("The show before wasn't answered, and its changes couldn't be kept: {err}")
            }
        }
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
        if self.plays_a_plan() || !plan.steps().iter().any(|step| !step.is_section()) {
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
        // Nothing to show: said here, and the show goes on.
        let playable = |plan: &Plan| plan.steps().iter().any(|step| !step.is_section());
        let (playable, title) = match &to {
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
            files::Switch::New => (false, String::new()),
        };
        if !playable {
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
    /// whether to keep the changes is asked ([`ModeState::keeping`]).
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

    /// The answer to "keep the changes?" at a show's end: a show of a
    /// plan has its edits written into the plan's file; a show with no
    /// plan has the plan it grew kept as a new one, or written over the
    /// plan it was kept as during the show. A plan open in Plan takes
    /// them and is saved, so its file has one writer.
    pub(crate) fn keep_changes(&mut self, keep: bool) -> Task<Message> {
        let Some(keeping) = self.service.keeping.take() else {
            return Task::none();
        };
        if !keep {
            log("mode: the show's changes were let go");
            return Task::none();
        }
        let engine = self.engine.0.clone();
        let mut keeping = keeping;
        // Where they go: the plan open in Plan when it is that plan, so
        // its file has one writer; else the file.
        let open = match &keeping.file {
            Some(file) => self.plan_files.plans.file() == Some(file.as_path()),
            None => !keeping.grown,
        };
        // The plan open in Plan, whatever show runs now.
        let now = match (&keeping.file, open) {
            (_, true) => Some(engine.plan_and_revision().0),
            (Some(file), false) => Plan::load(file).ok(),
            (None, false) => None,
        };
        // Changed since `under` (its steps, its look, its times, anything
        // but its name: planned on, or another show's changes kept into
        // it), or gone from where it was (put away, or moved when it was
        // named), that plan isn't written over: what was done since would
        // go, or what was put away would come back. The show's plan is
        // kept beside it, named for that plan.
        let since = match (&keeping.under, &now) {
            (Some(under), Some(now)) => {
                let mut was = under.clone();
                was.title.clone_from(&now.title);
                (was != *now).then(|| (now.title.clone(), "was changed since the show"))
            }
            (Some(under), None) => Some((under.title.clone(), "isn't where it was")),
            (None, _) => None,
        };
        if let Some((title, since)) = since {
            log("mode: the plan changed since the show; its changes are kept beside it");
            self.service.kept = Some(match self.keep_beside(keeping.copy, &title) {
                Ok(kept) => {
                    format!("“{title}” {since}: its changes are kept as “{kept}”, beside it.")
                }
                Err(err) => format!("The changes couldn't be kept: {err}"),
            });
            return Task::none();
        }
        if keeping.grown && !open {
            self.keep_grown(keeping.copy, keeping.file);
            return Task::none();
        }
        // Under the name it has now: a name given since the show stays.
        if let Some(now) = &now {
            keeping.copy.title.clone_from(&now.title);
        }
        let title = keeping.copy.title.clone();
        let written = match (&keeping.file, open) {
            // The plan open in Plan is that plan: it takes them, and is
            // saved, so planning goes on from them.
            (_, true) => {
                engine.load_plan(keeping.copy);
                match self.plan_files.plans.save(&engine) {
                    true => Ok(()),
                    false => Err("it couldn't be saved".to_string()),
                }
            }
            (Some(file), false) => self
                .plan_files
                .plans
                .store()
                .rewrite(file, &keeping.copy)
                .map_err(|err| err.to_string()),
            (None, false) => unreachable!("a plan with no file is the one open"),
        };
        self.service.kept = Some(match written {
            Ok(()) => format!("The changes are kept in “{title}”."),
            Err(err) => format!("The changes couldn't be kept: {err}"),
        });
        Task::none()
    }

    /// Keeps `copy`, a show's plan, as a plan of its own named for the
    /// plan it was a copy of, `title` ("…, as shown"); a show with no plan
    /// never kept, which has none to sit beside, for the day. The name it
    /// was kept under.
    fn keep_beside(&self, mut copy: Plan, title: &str) -> std::io::Result<String> {
        copy.title = match title.is_empty() {
            true => day_plan(),
            false => format!("{title}, as shown"),
        };
        let path = self.plan_files.plans.store().adopt(copy)?;
        Ok(title_in(&path).unwrap_or_default())
    }

    /// Keeps the plan a show with no plan grew, `plan`, as a plan of its
    /// own, named for the day: in the file it was kept in before during
    /// that show, `again`, so keeping it twice keeps one plan. Where it
    /// was kept, if it was.
    fn keep_grown(
        &mut self,
        mut plan: Plan,
        again: Option<std::path::PathBuf>,
    ) -> Option<std::path::PathBuf> {
        if plan.is_empty() {
            return None;
        }
        let store = self.plan_files.plans.store();
        let written = match again.filter(|path| path.exists()) {
            Some(path) => {
                plan.title = title_in(&path).unwrap_or_else(|| plan.title.clone());
                store.rewrite(&path, &plan).map(|()| path)
            }
            None => {
                plan.title = day_plan();
                store.adopt(plan)
            }
        };
        match written {
            Ok(path) => {
                let title = title_in(&path).unwrap_or_default();
                log(format!(
                    "mode: the show's plan is kept as {}",
                    path.display()
                ));
                self.service.kept = Some(format!("Kept as “{title}” in your plans."));
                Some(path)
            }
            Err(err) => {
                self.service.kept = Some(format!("Couldn't keep it: {err}"));
                None
            }
        }
    }

    /// Unlocks the plan of the show running for a change to what is
    /// ahead, or locks it again.
    pub(crate) fn toggle_unlock(&mut self) {
        if !self.plays_a_plan() {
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

    /// **Keep it as a plan**: the plan a show with no plan grew as things
    /// were shown, a step each (shown again at once, the same step), in
    /// its order, kept among the plans. The show goes on; kept again, the
    /// same plan is written over.
    pub(crate) fn save_session(&mut self) -> Task<Message> {
        if !self.unplanned() {
            return Task::none();
        }
        let Some(plan) = self.engine.0.show_copy().filter(|plan| !plan.is_empty()) else {
            return Task::none();
        };
        let again = self.service.kept_as.clone();
        if let Some(path) = self.keep_grown(plan, again) {
            self.service.kept_as = Some(path);
        }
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
        // A show just ended with its plan changed: keep the changes?
        if let Some(keeping) = &self.service.keeping {
            let (asked, keep, drop) = match keeping.grown {
                true => (
                    match keeping.copy.steps().len() {
                        1 => {
                            "The show grew a plan of 1 thing shown. Keep it as a plan?".to_string()
                        }
                        n => {
                            format!("The show grew a plan of {n} things shown. Keep it as a plan?")
                        }
                    },
                    "Keep it as a plan",
                    "Let it go",
                ),
                false => (
                    format!(
                        "The plan was changed during the show. Keep the changes in “{}”?",
                        keeping.copy.title
                    ),
                    "Keep the changes",
                    "Let them go",
                ),
            };
            // What became of the ask this one took the place of.
            let set_aside = keeping
                .set_aside
                .as_ref()
                .map(|said| text(said.clone()).size(META).color(p.on_surface_variant));
            let card = column![
                set_aside,
                text(asked).size(META).color(p.on_surface),
                row![
                    pill(
                        p,
                        keep,
                        Tone::Selected,
                        PILL,
                        Some(Message::Mode(ModeMsg::Keep(true)))
                    )
                    .width(Fill),
                    pill(
                        p,
                        drop,
                        Tone::Plain,
                        PILL,
                        Some(Message::Mode(ModeMsg::Keep(false)))
                    )
                    .width(Fill),
                ]
                .spacing(6),
            ]
            .spacing(6);
            return note_card(p, card);
        }
        if let Some(kept) = &self.service.kept {
            return note_card(
                p,
                column![text(kept.clone()).size(META).color(p.on_surface)],
            );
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
            Message::Mode(ModeMsg::Keep(true)),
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
