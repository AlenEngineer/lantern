//! The app's state beside the engine: the mode, the queue, the cover,
//! the open plan's file, the config and its colours, the remote and the
//! desktop. Every change ends in [`AppState::refresh`], which pushes the
//! dashboard its snapshot, the stage its payload and the phone its own,
//! each only when it differs from the last.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lantern_engine::{
    Action, Answer, BadLine, Edit, Engine, EngineError, Hit, Kind, Look, LookChange, MediaReport,
    Meets, Moved, Origin, Plan, PlanCommand, Resource, Rgb, Scene, SceneId, Scope, SearchEvent,
    SectionLoop, Show, ShowId, ShowStore, SourceId, StageEvent, StageFeed, StageState, Step,
    StepId, StepSound, TakenFrom, how_it_fades_out, natural, timing,
};
use lantern_remote::Role;
use lantern_source_clock::{Clock, ClockSource};
use lantern_source_text::TextSource;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter, Manager};

use crate::config::{Config, Dirs, Loaded, REMOTE_PORT, parse_matugen, resolve};
use crate::desktop::{self, Desktop};
use crate::guarded::WriteError;
use crate::ipc::{
    AppSnapshot, BannerOverlay, ClockDto, ClockMode, ConfigSummary, CoverScope, LookPatch,
    LookTarget, MatugenColors, MediaControl, Mode, OverlaysDto, ParsedScope, PlanListItem, Push,
    QueueItem, RemoteDevice, RemoteState, RemoteStatus, ResourceRef, SearchGroup, SearchHit,
    SearchResponse, ShowQuickSettings, ShowState, StagePayload, StageSnapshot, StepSoundInput,
    TextLayout, UpNext,
};
use crate::plans::PlanFile;
use crate::remote::{DevicesFile, Remote};
use crate::snapshot::{self, resource_ref};
use crate::{Saving, log, media, sources};

type Reply<T = ()> = Result<T, String>;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Things lined up to play ahead of the plan, in order. One removal can
/// be undone, until the next take.
#[derive(Debug, Clone, Default)]
pub struct Queue {
    items: Vec<(u64, Arc<Resource>)>,
    next_key: u64,
    removed: Option<(usize, u64, Arc<Resource>)>,
}

impl Queue {
    pub fn add(&mut self, resource: Arc<Resource>) -> u64 {
        self.next_key += 1;
        self.items.push((self.next_key, resource));
        self.next_key
    }

    pub fn remove(&mut self, key: u64) -> bool {
        let Some(at) = self.items.iter().position(|(k, _)| *k == key) else {
            return false;
        };
        let (key, resource) = self.items.remove(at);
        self.removed = Some((at, key, resource));
        true
    }

    pub fn move_to(&mut self, key: u64, to: usize) -> bool {
        let Some(at) = self.items.iter().position(|(k, _)| *k == key) else {
            return false;
        };
        let item = self.items.remove(at);
        self.items.insert(to.min(self.items.len()), item);
        true
    }

    /// A take that isn't from the queue still ends what can be put back.
    pub fn end_undo(&mut self) {
        self.removed = None;
    }

    /// The next thing to play, left in the queue.
    pub fn front(&self) -> Option<Arc<Resource>> {
        self.items.first().map(|(_, resource)| Arc::clone(resource))
    }

    /// The next thing to play, out of the queue.
    pub fn take(&mut self) -> Option<Arc<Resource>> {
        self.removed = None;
        (!self.items.is_empty()).then(|| self.items.remove(0).1)
    }

    /// Puts back what was last removed, and says what.
    pub fn put_back(&mut self) -> Option<String> {
        let (at, key, resource) = self.removed.take()?;
        let title = resource.title.clone();
        self.items.insert(at.min(self.items.len()), (key, resource));
        Some(title)
    }

    pub fn put_back_label(&self) -> Option<String> {
        let (_, _, resource) = self.removed.as_ref()?;
        Some(format!("Put “{}” back in the queue", resource.title))
    }

    pub fn items(&self, listed: &dyn Fn(&Resource) -> ResourceRef) -> Vec<QueueItem> {
        self.items
            .iter()
            .map(|(key, resource)| QueueItem {
                key: *key,
                resource: listed(resource),
            })
            .collect()
    }
}

/// How covering the stage is done, by scope: the picture by the engine's
/// blackout (which the show's log keeps), the sound here.
#[derive(Debug, Clone, Default)]
pub struct Cover {
    sound_covered: bool,
}

impl Cover {
    /// Covers or uncovers by `scope`; returns the blackout to set, if the
    /// picture is covered too.
    pub fn set(&mut self, scope: CoverScope, on: bool) -> Option<bool> {
        self.sound_covered = on && scope == CoverScope::Audio;
        (scope != CoverScope::Audio).then_some(on)
    }

    /// Whether the Cover is on, whatever it covers, with the engine's
    /// `blackout`.
    pub fn covered(&self, scope: CoverScope, blackout: bool) -> bool {
        match scope {
            CoverScope::Audio => self.sound_covered,
            CoverScope::Visual | CoverScope::Both => blackout,
        }
    }

    /// Whether the picture is hidden: a cover of the sound alone leaves
    /// it seen and on air.
    pub fn hides(&self, scope: CoverScope, blackout: bool) -> bool {
        scope != CoverScope::Audio && self.covered(scope, blackout)
    }

    /// Whether the stage plays no sound.
    pub fn muted(&self, quick: &ShowQuickSettings, blackout: bool) -> bool {
        quick.muted
            || self.covered(quick.cover_scope, blackout) && quick.cover_scope != CoverScope::Visual
    }
}

/// How soon a second press must follow the first to close the dashboard
/// while the projector is in use.
const TWICE: Duration = Duration::from_secs(3);

/// What a step's own time is counted for: the step, what is seen for it,
/// and which of its slides or pages.
type Seen = (StepId, Option<SceneId>, usize);

/// What the operator does beside the engine.
#[derive(Clone, Default)]
struct Operator {
    mode: Mode,
    queue: Queue,
    cover: Cover,
    quick: ShowQuickSettings,
    stage_window_open: bool,
    plan_file: Option<PlanFile>,
    /// The step whose resource waits in preview: taking it goes to the
    /// step, as the plan has it.
    cued_step: Option<StepId>,
    /// The scene on program that came from the queue.
    queued_scene: Option<SceneId>,
    /// The program fading out, and since when ([`Operator::faded`]).
    fading: Option<(SceneId, Instant)>,
    /// What the step that goes on by itself shows, and since when.
    seen_since: Option<(Seen, Instant)>,
    /// When closing the dashboard was last asked for.
    close_asked: Option<Instant>,
    /// The last second-of-day `tick()` refreshed for, so idle ticks don't
    /// rebuild and serialize snapshots when nothing has changed.
    last_tick_sec: Option<u32>,
    /// The logo, banner and clock over the program.
    overlays: OverlaysDto,
}

/// What the next Take puts on air, first found first: the step picked, the
/// thing lined up in preview, the front of the queue, the plan's next step.
/// Every screen names it by [`Up::up_next`], and the preview monitor is its
/// picture when it has one, so none says one thing while Take does another.
#[derive(Debug)]
enum Up {
    Cued(StepId),
    Lined,
    Queued(Arc<Resource>),
    Step(Box<Step>),
    Nothing,
}

impl Up {
    /// What comes up that the engine's preview doesn't hold.
    fn upcoming(&self) -> Option<&Resource> {
        match self {
            Up::Queued(resource) => Some(resource),
            Up::Step(step) => step_resource(step),
            Up::Cued(_) | Up::Lined | Up::Nothing => None,
        }
    }

    /// The step of `plan` that comes up, if it is one.
    fn step<'a>(&'a self, plan: &'a Plan) -> Option<&'a Step> {
        match self {
            Up::Cued(id) => plan.get(*id),
            Up::Step(step) => Some(step),
            Up::Lined | Up::Queued(_) | Up::Nothing => None,
        }
    }

    /// What there is to take, as every screen is told it: a step with
    /// nothing to preview (a live slot, a blank one) as much as any other.
    /// `None` when Take has nothing to put on.
    fn up_next(&self, plan: &Plan, stage: &StageState) -> Option<UpNext> {
        let step = self.step(plan);
        let resource = match self {
            Up::Lined => stage.preview.as_ref().map(|on| &*on.resource),
            Up::Queued(resource) => Some(&**resource),
            Up::Cued(_) | Up::Step(_) | Up::Nothing => None,
        };
        Some(UpNext {
            title: snapshot::title(step, resource)?,
            step_id: step.map(|step| step.id.get()),
            queued: matches!(self, Up::Queued(_)),
        })
    }
}

/// No other plan opens over a running show of one: its place, and what it
/// has reached, would go.
fn refuse_over_a_plan(engine: &Engine) -> Reply {
    match engine.runs_a_plan() {
        true => Err("end the show to open another plan".to_string()),
        false => Ok(()),
    }
}

/// Loads `plan`, kept in `file`, into `engine` and `op`. A show without a
/// plan is ended first, and its alert with it, saying what of it isn't kept
/// ([`unkept`]), and in Show a show of the plan opened takes its place; what
/// is on stage stays on.
fn load_plan_into(
    engine: &Engine,
    op: &mut Operator,
    plan: Plan,
    file: PlanFile,
    home: Option<&Path>,
) -> Reply<Option<String>> {
    refuse_over_a_plan(engine)?;
    let left = unkept(engine, home);
    if engine.show_id().is_some() {
        engine.end_show();
        op.overlays.banner = BannerOverlay::default();
    }
    engine.load_plan(plan);
    engine.clear_preview();
    op.plan_file = Some(file);
    op.cued_step = None;
    op.queued_scene = None;
    if op.mode == Mode::Show
        && let Err(err) = op.begin(engine)
    {
        op.mode = Mode::Plan;
        return Err(err);
    }
    Ok(left)
}

/// What the running show without a plan grew, as a plan titled `title`, and
/// the show.
fn grown(engine: &Engine, title: &str) -> Reply<(ShowId, Plan)> {
    let copy = engine.show_copy().filter(|_| !engine.runs_a_plan());
    let (Some(id), Some(mut plan)) = (engine.show_id(), copy) else {
        return Err("no show without a plan is running".to_string());
    };
    if plan.is_empty() {
        return Err("nothing was shown yet to keep".to_string());
    }
    plan.title = title.to_string();
    Ok((id, plan))
}

/// Keeps what the running show without a plan grew as a plan titled
/// `name`, in the file of the plan open (one with no steps yet, or the one
/// it was kept as before) or else in a new one. The show goes on, and the
/// plan is the one open.
///
/// `save` writes the plan to the file given, or picks one, and says which
/// ([`PlanFile::keep`]). The operator isn't locked meanwhile, so the phone
/// never waits for the disk; what it shows then is saved too, in the same
/// file.
fn keep_show(
    engine: &Engine,
    operator: &Mutex<Operator>,
    name: &str,
    mut save: impl FnMut(Option<PlanFile>, &Plan) -> Reply<PlanFile>,
) -> Reply {
    let title = titled(name);
    let (open, (id, mut plan)) = {
        let op = lock(operator);
        (op.plan_file.clone(), grown(engine, title)?)
    };
    let mut file = open.clone();
    loop {
        let saved = save(file, &plan)?;
        let path = saved.path().to_path_buf();
        let mut op = lock(operator);
        let now = grown(engine, title)
            .ok()
            .filter(|(now, _)| *now == id && op.plan_file == open);
        let Some((_, now)) = now else {
            let path = path.display();
            return Err(format!(
                "the show or the plan open changed while it was saved to {path}"
            ));
        };
        if now != plan {
            (file, plan) = (Some(saved), now);
            continue;
        }
        // Both before the log, which can fail: kept again, it is this file,
        // and the plan open is the one in it, so no other is ever saved over
        // it.
        engine.load_plan(plan);
        op.plan_file = Some(saved);
        let title = title.to_string();
        engine
            .apply_command(PlanCommand::SetTitle { title })
            .map_err(|err| err.to_string())?;
        return engine
            .answer_show(&id, Answer::Kept(path))
            .map(drop)
            .map_err(|err| err.to_string());
    }
}

/// `name` as a plan's title.
fn titled(name: &str) -> &str {
    match name.trim() {
        "" => "Untitled",
        name => name,
    }
}

/// The step on air as the plan has it: none on a detour, or while a show
/// waits to be picked up.
fn live_step(engine: &Engine) -> Option<StepId> {
    engine
        .current_step()
        .filter(|_| !engine.waits_to_pick_up() && !engine.on_detour())
        .map(|step| step.id)
}

impl Operator {
    fn up(&self, engine: &Engine, stage: &StageState) -> Up {
        match self.cued_step {
            // A step cued and then reached is no longer to come.
            Some(id) if Some(id) != live_step(engine) => return Up::Cued(id),
            Some(_) => {}
            None if stage.preview.is_some() => return Up::Lined,
            None => {}
        }
        if let Some(front) = self.queue.front() {
            return Up::Queued(front);
        }
        engine
            .up_next()
            .map_or(Up::Nothing, |step| Up::Step(Box::new(step)))
    }

    fn show_state(&self, engine: &Engine, stage: &StageState, has_plan: bool) -> ShowState {
        let queued_on = stage
            .program
            .as_ref()
            .is_some_and(|program| self.queued_scene == Some(program.id));
        if engine.waits_to_pick_up() {
            ShowState::CrashPickup
        } else if self.cover.hides(self.quick.cover_scope, stage.blackout) {
            ShowState::Covered
        } else if !queued_on && engine.on_detour() {
            ShowState::Detour
        } else if stage.program.is_some() {
            ShowState::OnAir
        } else if !has_plan {
            ShowState::NoPlan
        } else {
            ShowState::Ready
        }
    }

    /// Refused while planning: nothing reaches the projector then.
    fn in_show(&self) -> Reply {
        match self.mode {
            Mode::Show => Ok(()),
            Mode::Plan => Err("nothing goes on the projector while planning".to_string()),
        }
    }

    /// Goes to `mode`. Show always runs a show; Plan never does, so what is
    /// edited there is the plan's file: going there ends the show, and says
    /// what of it isn't kept ([`unkept`]).
    fn set_mode(
        &mut self,
        engine: &Engine,
        mode: Mode,
        home: Option<&Path>,
    ) -> Reply<Option<String>> {
        let running = engine.show_id().is_some();
        match mode {
            Mode::Plan if running => return Ok(self.end_show(engine, home)),
            Mode::Show if !running => self.begin(engine)?,
            Mode::Plan | Mode::Show => {}
        }
        self.mode = mode;
        Ok(None)
    }

    /// Starts a show of the plan open; one with no steps yet grows them as
    /// things are shown, as a show without a plan does.
    fn begin(&self, engine: &Engine) -> Reply {
        let started = match &self.plan_file {
            None if engine.plan_is_empty() => engine.start_show_without_plan(),
            file => engine.start_show(file.as_ref().map(|file| file.path().to_path_buf())),
        };
        started.map(drop).map_err(|err| err.to_string())
    }

    /// The clicker's next, from a key or the phone: lifts the cover off the
    /// picture, or turns to its next slide or page, or takes what comes up.
    /// A show a crash cut short is picked up where it was first.
    fn next(&mut self, engine: &Engine) -> Reply {
        self.in_show()?;
        if engine.waits_to_pick_up() {
            self.pick_up(engine);
            return Ok(());
        }
        if self.lift(engine) || engine.next_frame() {
            return Ok(());
        }
        self.take(engine)
    }

    /// Picks up the show a crash cut short, and says whether that put
    /// anything back. Every pick-up in the app goes through here.
    fn pick_up(&mut self, engine: &Engine) -> bool {
        let back = engine.pick_up();
        self.drop_reached_cue(engine);
        back
    }

    /// Lets go of a pick of the step on air now: once reached, however the
    /// show got there, it is no longer to come. [`AppState::refresh`] asks
    /// after every change, so no action has to.
    fn drop_reached_cue(&mut self, engine: &Engine) {
        if self.cued_step.is_some() && self.cued_step == live_step(engine) {
            self.cued_step = None;
            engine.clear_preview();
        }
    }

    /// The clicker's back: lifts the cover, or turns back a slide or page,
    /// or goes to the plan's step before.
    fn prev(&mut self, engine: &Engine) -> Reply {
        self.in_show()?;
        if !self.lift(engine) && matches!(engine.prev(), Moved::Step(_)) {
            self.queue.end_undo();
            self.uncover(engine);
        }
        Ok(())
    }

    /// Next, or else back, from a phone: anywhere, or only within the section
    /// `lock` ([`snapshot::section_lock`]).
    fn step(&mut self, engine: &Engine, lock: Option<&str>, next: bool) -> Reply {
        if let Some(lock) = lock {
            self.keep_to(engine, lock, next)?;
        }
        match next {
            true => self.next(engine),
            false => self.prev(engine),
        }
    }

    /// Refuses a [`next`](Self::next), or else a [`prev`](Self::prev), that
    /// starts or ends outside the section `lock`. It changes nothing, and
    /// looks for where the press would go in the order the press does.
    fn keep_to(&self, engine: &Engine, lock: &str, next: bool) -> Reply {
        self.in_show()?;
        let plan = engine.plan();
        let inside = |id: StepId| {
            let heading = plan.position(id).and_then(|row| plan.heading_of(row));
            heading.is_some_and(|row| {
                let here = snapshot::section_lock(&self.plan_id(), plan.steps()[row].id);
                here.as_deref() == Some(lock)
            })
        };
        // None on a detour, or while the show waits to be picked up.
        if !live_step(engine).is_some_and(inside) {
            return Err("The show isn't in this phone's section now.".to_string());
        }
        let stage = engine.stage();
        let turns = stage.picture().filter(|on| match next {
            true => on.has_next_frame(),
            false => on.frame() > 0,
        });
        let stays = if self.cover.hides(self.quick.cover_scope, stage.blackout) {
            true // It only lifts the cover.
        } else if let Some(on) = turns {
            // An earlier section's picture can stay on under a note. What was
            // found for a live slot is no step's, and is the slot's to turn.
            engine.step_of(on).is_none_or(|step| inside(step.id))
        } else if next {
            match self.up(engine, &stage) {
                Up::Cued(id) => inside(id),
                Up::Step(step) => inside(step.id),
                Up::Lined | Up::Queued(_) | Up::Nothing => false,
            }
        } else {
            engine.up_prev().is_some_and(|step| inside(step.id))
        };
        match stays {
            true => Ok(()),
            false => Err("That would leave this phone's section.".to_string()),
        }
    }

    /// The open plan's id, its file's name: empty for one in no file.
    fn plan_id(&self) -> String {
        let file = self.plan_file.as_ref();
        file.and_then(|file| file.path().file_stem())
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
    }

    /// Goes straight to the step `id`.
    fn go_to(&mut self, engine: &Engine, id: StepId) -> Reply {
        self.in_show()?;
        engine.go_to(id).map_err(|err| err.to_string())?;
        self.queue.end_undo();
        self.uncover(engine);
        Ok(())
    }

    /// The Take button: what [`Up`] says, then the cover lifted onto it.
    fn take(&mut self, engine: &Engine) -> Reply {
        self.in_show()?;
        let stage = engine.stage();
        let up = self.up(engine, &stage);
        if matches!(up, Up::Nothing) {
            return Ok(());
        }
        if !matches!(up, Up::Lined) && stage.preview.is_some() {
            // A cued step's resource, or one reached already: stale.
            engine.clear_preview();
        }
        self.cued_step = None;
        self.queued_scene = None;
        match up {
            Up::Cued(step) => {
                self.queue.end_undo();
                engine.go_to(step).map_err(|err| err.to_string())?;
            }
            Up::Lined => {
                self.queue.end_undo();
                engine.take();
            }
            Up::Queued(next) => {
                engine.show_now_from(next, 0, TakenFrom::Search);
                self.front_went_on(engine);
            }
            Up::Step(step) => {
                self.queue.end_undo();
                // Next turns a frame first, or only lifts the cover; where
                // it does neither it is the plan's own walk, which keeps a
                // shuffled loop's rounds.
                let walks =
                    !stage.blackout && stage.picture().is_none_or(|on| !on.has_next_frame());
                if walks {
                    engine.next();
                } else {
                    engine.go_to(step.id).map_err(|err| err.to_string())?;
                }
            }
            Up::Nothing => {}
        }
        self.uncover(engine);
        Ok(())
    }

    /// The front of the queue is on program now, and out of the queue.
    fn front_went_on(&mut self, engine: &Engine) {
        self.queue.take();
        self.queued_scene = engine.stage().program.map(|p| p.id);
    }

    /// The step's time is up: the show goes on by itself, to the front of
    /// the queue before the plan's next step. A pick waits for its Take.
    fn go_on_by_itself(&mut self, engine: &Engine) {
        if engine.go_on_by_itself(self.queue.front()) == Moved::Queued {
            self.front_went_on(engine);
        }
    }

    /// What the stage says of `scene`; where the step is over with it, as
    /// [`go_on_by_itself`](Self::go_on_by_itself).
    fn report(&mut self, engine: &Engine, scene: SceneId, report: MediaReport) {
        if engine.report_over(scene, report, self.queue.front()) == Some(Moved::Queued) {
            self.front_went_on(engine);
        }
    }

    /// Picks the step `id` to take next. Picking the one on air, or the
    /// one picked already, lets go of the pick; a section's heading is
    /// not a step to take.
    fn cue_step(&mut self, engine: &Engine, id: StepId) -> Reply {
        let step = engine
            .read_plan(|plan| plan.get(id).cloned())
            .ok_or_else(|| format!("no step {id} in the plan"))?;
        if step.is_section() {
            return Ok(());
        }
        if self.cued_step == Some(id) || live_step(engine) == Some(id) {
            self.cued_step = None;
            engine.clear_preview();
            return Ok(());
        }
        match step_resource(&step) {
            Some(resource) => engine.preview(Arc::new(resource.clone())),
            None => engine.clear_preview(),
        }
        self.cued_step = Some(id);
        Ok(())
    }

    fn play_now(&mut self, engine: &Engine, resource: Arc<Resource>) -> Reply {
        self.in_show()?;
        self.cued_step = None;
        self.queue.end_undo();
        engine.show_now(resource);
        self.uncover(engine);
        Ok(())
    }

    /// Covers or uncovers what the cover's scope says.
    fn set_cover(&mut self, engine: &Engine, on: bool) -> Reply {
        self.in_show()?;
        if let Some(black) = self.cover.set(self.quick.cover_scope, on) {
            engine.set_blackout(black);
        }
        Ok(())
    }

    fn toggle_cover(&mut self, engine: &Engine) -> Reply {
        let blackout = engine.stage().blackout;
        let covered = self.cover.covered(self.quick.cover_scope, blackout);
        self.set_cover(engine, !covered)
    }

    /// Takes the cover off a picture it hides, and says whether it did.
    fn lift(&mut self, engine: &Engine) -> bool {
        let hidden = self
            .cover
            .hides(self.quick.cover_scope, engine.stage().blackout);
        if hidden {
            self.uncover(engine);
        }
        hidden
    }

    /// An explicit take is seen: the cover comes off what it put on.
    fn uncover(&mut self, engine: &Engine) {
        self.cover.set(self.quick.cover_scope, false);
        if engine.stage().blackout {
            engine.set_blackout(false);
        }
    }

    /// The settings, and a cover that is on moved to the new scope at once.
    fn set_quick(&mut self, engine: &Engine, settings: ShowQuickSettings) {
        let blackout = engine.stage().blackout;
        let was = self.quick.cover_scope;
        if settings.cover_scope != was && self.cover.covered(was, blackout) {
            let black = self.cover.set(settings.cover_scope, true).unwrap_or(false);
            if black != blackout {
                engine.set_blackout(black);
            }
        }
        self.quick = settings;
    }

    /// Whether the step on goes on by itself at `now`: what is seen for it
    /// has had its share of the step's length, its slides or pages sharing
    /// it. Counted anew from each of them, and only while the engine says it
    /// may ([`Engine::may_go_on`]) and the stage plays or fades nothing to
    /// its own end. The last of them gives the step's fade out its time, so
    /// a fade never adds any (#254), but not where [`how_it_fades_out`] says
    /// it won't fade, as when it failed. What is queued comes on without that
    /// fade, and still that much early (#609).
    fn time_up(&mut self, engine: &Engine, stage: &StageState, now: Instant) -> bool {
        let timed = |scene: &Scene| scene.timed().is_some();
        let waits = !engine.may_go_on()
            || stage.fading_out.is_some()
            || stage.program.as_ref().is_some_and(timed);
        let step = engine.current_step().filter(|step| {
            !waits
                && matches!(step.action, Action::Show { .. } | Action::Blank)
                && !plays_own_sound(engine, stage, step.id)
        });
        let Some(step) = step else {
            self.seen_since = None;
            return false;
        };
        let on = stage.picture().or(stage.program.as_ref());
        let frames = on.map_or(1, |on| u32::try_from(on.timed_frames()).unwrap_or(1));
        let frame = on.map_or(0, Scene::frame);
        let last = on.is_none_or(Scene::on_last_timed);
        let fade = how_it_fades_out(&step, stage)
            .filter(|_| last)
            .map_or(Duration::ZERO, |fade| fade.over.duration());
        let each = (timing::estimate(&step, None).length / frames).saturating_sub(fade);
        let seen = (step.id, on.map(|scene| scene.id), frame);
        let since = self.seen_since.filter(|(was, _)| *was == seen);
        let up = since.is_some_and(|(_, since)| now.duration_since(since) >= each);
        if up || since.is_none() {
            self.seen_since = Some((seen, now));
        }
        up
    }

    /// The scene on program, once the stage has had the time to fade it out
    /// at `now`. Asked as soon as a fade starts too, so that it is timed
    /// from there and not from the next tick.
    fn faded(&mut self, stage: &StageState, now: Instant) -> Option<SceneId> {
        let on = stage.program.as_ref().map(|program| program.id);
        let Some((fade, id)) = stage.fading_out.zip(on) else {
            self.fading = None;
            return None;
        };
        let started = self.fading.filter(|(was, _)| *was == id);
        let (_, since) = started.unwrap_or((id, now));
        self.fading = Some((id, since));
        (now.duration_since(since) >= fade.over.duration()).then_some(id)
    }

    /// What the stage window draws and plays: `program` and `under` as it
    /// draws them, and `fades` of the bed and the track that went last.
    fn payload(
        &self,
        engine: &Engine,
        stage: &StageState,
        program: Option<crate::ipc::Scene>,
        under: Option<crate::ipc::Scene>,
        fades: [u32; 2],
    ) -> StagePayload {
        let [bed, track] = match engine.show_id() {
            Some(_) => snapshot::companions(stage),
            None => [None, None],
        };
        let [bed_fade_ms, track_fade_ms] = fades;
        StagePayload {
            program,
            under,
            covered: self.cover.covered(self.quick.cover_scope, stage.blackout),
            cover_scope: self.quick.cover_scope,
            backdrop: self.quick.backdrop,
            muted: self.cover.muted(&self.quick, stage.blackout),
            program_muted: stage.muted,
            fade_ms: self.quick.fade_ms,
            text_scale: self.quick.text_scale,
            look: snapshot::look(&stage.look),
            fading_out: snapshot::fade_out(stage, ends_apart(engine)),
            bed,
            track,
            bed_fade_ms,
            track_fade_ms,
            overlays: self.overlays_on_stage(),
        }
    }

    /// Whether the dashboard may close at `now`: while a show runs or the
    /// stage is up, only when asked twice.
    fn may_close(&mut self, engine: &Engine, now: Instant) -> bool {
        let in_use = engine.show_id().is_some() || self.stage_window_open;
        let asked = self.close_asked.replace(now);
        !in_use || asked.is_some_and(|asked| now.duration_since(asked) <= TWICE)
    }

    /// Puts up the overlays as given: the logo's file found from home and
    /// served like any picture, its opacity kept from 10 to 100.
    fn set_overlays(&mut self, mut overlays: OverlaysDto, home: Option<&Path>) {
        let logo = &mut overlays.logo;
        let path = logo.path.take().map(|p| p.trim().to_string());
        let path = path.filter(|p| !p.is_empty());
        match path {
            Some(path) => {
                let found = resolve(Path::new(&path), home.unwrap_or(Path::new("/")), home);
                logo.url = Some(media::file_url(&found));
                let shown = match home {
                    Some(home) => crate::config::tilde(&found, home),
                    None => found,
                };
                logo.path = Some(shown.display().to_string());
            }
            None => {
                logo.path = None;
                logo.url = None;
                logo.enabled = false;
            }
        }
        logo.opacity = logo.opacity.clamp(10, 100);
        self.overlays = overlays;
    }

    /// The overlays the projector gets: none while planning, when they are
    /// only set up.
    fn overlays_on_stage(&self) -> OverlaysDto {
        match self.mode {
            Mode::Show => self.overlays.clone(),
            Mode::Plan => OverlaysDto::default(),
        }
    }

    /// Ends the show and goes to Plan: what it left on air, lined up,
    /// queued or covered goes with it, and so does the alert. Says what of
    /// it isn't kept in a plan ([`unkept`]).
    fn end_show(&mut self, engine: &Engine, home: Option<&Path>) -> Option<String> {
        let left = unkept(engine, home);
        engine.end_show();
        engine.clear();
        engine.clear_preview();
        if engine.stage().blackout {
            engine.set_blackout(false);
        }
        self.mode = Mode::Plan;
        self.cover = Cover::default();
        self.cued_step = None;
        self.queue = Queue::default();
        self.queued_scene = None;
        self.overlays.banner = BannerOverlay::default();
        left
    }
}

/// Whether the step `id`'s own sound plays apart from what is seen: the
/// step goes on when that ends, which the engine sees to. Where the step is
/// still on after it (it failed, or slides are left), its time counts.
fn plays_own_sound(engine: &Engine, stage: &StageState, id: StepId) -> bool {
    let over = stage.bed.as_ref().is_some_and(snapshot::over);
    !over && engine.plays_apart().is_some_and(|(_, owner)| owner == id)
}

/// Whether the sound apart from the program is the current step's own and
/// ends with it, rather than keep going under the steps after.
fn ends_apart(engine: &Engine) -> bool {
    let Some((step, (_, owner))) = engine.current_step().zip(engine.plays_apart()) else {
        return false;
    };
    let until = step.sound.as_ref().and_then(|sound| sound.until);
    step.id == owner && until.is_none_or(|until| until == owner)
}

/// How long the bed and the track that went last take to go
/// ([`StagePayload::bed_fade_ms`], [`StagePayload::track_fade_ms`]). The
/// stage's state doesn't keep it, only the event that took each off says.
struct CompanionFades {
    feed: StageFeed,
    ms: [u32; 2],
}

impl CompanionFades {
    fn new(feed: StageFeed) -> CompanionFades {
        CompanionFades { feed, ms: [0; 2] }
    }

    /// The bed's, then the track's. Catches up with the stage first. Of
    /// several changes to one since the last time, the first is the one that
    /// took off what was heard.
    fn ms(&mut self) -> [u32; 2] {
        let StageFeed { state, events } = &mut self.feed;
        let mut told = [false; 2];
        for event in events.try_iter() {
            let gone = match &event {
                StageEvent::Bed { fade_out, .. } if state.bed.is_some() => Some((0, fade_out)),
                StageEvent::Track { fade_out, .. } if state.track.is_some() => Some((1, fade_out)),
                _ => None,
            };
            if let Some((slot, fade)) = gone
                && !std::mem::replace(&mut told[slot], true)
            {
                self.ms[slot] = fade.map_or(0, snapshot::fade_ms);
            }
            state.apply(&event);
        }
        self.ms
    }
}

/// The config and what comes of it.
struct Setup {
    loaded: Loaded,
    colors: Option<MatugenColors>,
    source_problems: Vec<String>,
    /// What [`take_up`] couldn't take up or read as Lantern opened.
    recovery_notices: Vec<String>,
    remote: Option<Remote>,
    remote_state: RemoteState,
    /// Why the remote couldn't start.
    remote_error: Option<String>,
    desktop: Desktop,
    watcher: Option<RecommendedWatcher>,
    watched: Vec<(PathBuf, SourceId)>,
}

impl Setup {
    fn new(
        loaded: Loaded,
        colors: Option<MatugenColors>,
        source_problems: Vec<String>,
        recovery_notices: Vec<String>,
    ) -> Setup {
        Setup {
            loaded,
            colors,
            source_problems,
            recovery_notices,
            remote: None,
            remote_state: RemoteState::Off,
            remote_error: None,
            desktop: Desktop::default(),
            watcher: None,
            watched: Vec::new(),
        }
    }

    /// What the dashboard is told is wrong: with the config or else its
    /// sources, and, whatever that is, with picking up a show.
    fn problems(&self) -> (Option<String>, Vec<String>) {
        let sources = &self.source_problems;
        let config = self.loaded.file.unreadable.clone();
        let config = config.or_else(|| (!sources.is_empty()).then(|| sources.join("\n")));
        (config, self.recovery_notices.clone())
    }

    /// The remote and the phones paired with it as the dashboard shows them,
    /// and the QR code of its address.
    fn remote_status(
        &mut self,
        devices: &lantern_remote::Devices,
    ) -> (RemoteStatus, Option<String>) {
        let address = self.remote.as_mut().map(|r| r.address(&devices.code()));
        let (url, qr_svg) = address.map_or((None, None), |(url, qr)| (Some(url), qr));
        let paired = devices.list().into_iter();
        let status = RemoteStatus {
            state: self.remote_state,
            url,
            error: self.remote_error.clone(),
            devices: paired
                .map(|d| RemoteDevice {
                    id: d.id,
                    name: d.name,
                    role: d.role,
                })
                .collect(),
        };
        (status, qr_svg)
    }
}

/// What each window was last sent.
#[derive(Default)]
struct Sent {
    snapshot: LastSent,
    stage: LastSent,
}

/// The last payload a window was sent, so an unchanged one isn't sent again,
/// and its number ([`Push::seq`]).
#[derive(Default)]
struct LastSent {
    seq: u64,
    json: String,
}

impl LastSent {
    /// Takes `payload` as the last one sent, under a new number if it differs
    /// from the one before. Returns whether it does.
    fn update(&mut self, payload: &impl serde::Serialize) -> bool {
        let json = serde_json::to_string(payload).unwrap_or_default();
        let changed = self.json != json;
        if changed {
            self.json = json;
            self.seq += 1;
        }
        changed
    }
}

/// How long after a failed write of the paired devices it is tried again.
const DEVICES_RETRY: Duration = Duration::from_secs(5);

/// The most resources kept in [`AppState::known`]: enough for every open
/// search, folder listing and queue without growing without bound over a
/// long session.
const KNOWN_CAP: usize = 2_000;

/// Bounded cache of resources recently handed to the webviews or phone, so
/// they can be resolved back by id. Evicts oldest entries once full.
#[derive(Default)]
struct Known {
    map: HashMap<String, Arc<Resource>>,
    order: VecDeque<String>,
}

impl Known {
    fn insert(&mut self, resource: Arc<Resource>) -> Arc<Resource> {
        let key = resource.id.as_str().to_string();
        if let Some(slot) = self.map.get_mut(&key) {
            *slot = Arc::clone(&resource);
            return resource;
        }
        while self.map.len() >= KNOWN_CAP {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.map.remove(&oldest);
        }
        self.order.push_back(key.clone());
        self.map.insert(key, Arc::clone(&resource));
        resource
    }

    fn get(&self, id: &str) -> Option<Arc<Resource>> {
        self.map.get(id).cloned()
    }
}

/// The documents whose pages are being rendered, and those they couldn't be
/// for, each with its file as it was then ([`media::file_key`]).
#[derive(Default)]
struct Rendering {
    busy: HashMap<PathBuf, Option<u64>>,
    failed: HashMap<PathBuf, (Option<u64>, String)>,
}

impl Rendering {
    /// Whether to render `path` now, which is then under way. One that
    /// failed is tried again once its file changes, or for something put on
    /// or lined up anew (`on`), but never over and over while it only comes
    /// up next.
    fn begin(&mut self, path: &Path, on: bool) -> bool {
        if self.busy.contains_key(path) || !on && self.failure(path).is_some() {
            return false;
        }
        self.failed.remove(path);
        let key = media::file_key(path).ok();
        self.busy.insert(path.to_path_buf(), key);
        true
    }

    /// The rendering of `path` ended, and why it failed, if it did.
    fn end(&mut self, path: &Path, failed: Option<String>) {
        let key = self.busy.remove(path).flatten();
        if let Some(reason) = failed {
            self.failed.insert(path.to_path_buf(), (key, reason));
        }
    }

    /// Why `path` couldn't be rendered as its file is now, if it couldn't.
    fn failure(&self, path: &Path) -> Option<String> {
        let (key, reason) = self.failed.get(path)?;
        (*key == media::file_key(path).ok()).then(|| reason.clone())
    }
}

/// Tauri's managed state. See the [module docs](self).
pub struct AppState {
    pub engine: Engine,
    /// The phones paired with the remote, whether or not it is on.
    devices: Arc<lantern_remote::Devices>,
    /// Taken after `saving`.
    devices_file: Mutex<DevicesFile>,
    app: AppHandle,
    dirs: Dirs,
    operator: Mutex<Operator>,
    companion_fades: Mutex<CompanionFades>,
    setup: Mutex<Setup>,
    /// Recently seen resources the webviews or the phone were given, by id,
    /// to find them again when they name them.
    known: Mutex<Known>,
    configured: Mutex<Vec<SourceId>>,
    applying: Mutex<()>,
    restarting: Mutex<()>,
    /// Held while a file of the user's is written ([`Saving`]). Taken before
    /// any other lock.
    saving: Mutex<Saving>,
    rendering: Mutex<Rendering>,
    reindexing: Mutex<HashSet<SourceId>>,
    search_seq: AtomicU64,
    phone_seq: AtomicU64,
    phone_search: Mutex<Option<lantern_remote::Found>>,
    sent: Mutex<Sent>,
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

impl AppState {
    /// Reads the config, keeps services in the data folder, and takes up
    /// a service a crash cut short.
    pub fn new(app: AppHandle) -> AppState {
        let dirs = Dirs::from_env(|key| std::env::var(key).ok());
        let loaded = Config::load(&dirs);
        if let Some(error) = &loaded.file.unreadable {
            log(format!("config: {}: {error}", loaded.file.path.display()));
        }
        let engine = Engine::new();
        engine.keep_shows(ShowStore::new(dirs.shows()));
        engine.set_default_look(loaded.config.stage.clone());
        let source_problems = sources::register_fixed(&engine);
        let (operator, recovery) = take_up(&engine, &dirs.plans());
        let colors = read_colors(&loaded.config);
        let (devices_file, devices) = DevicesFile::read(dirs.remote_devices());
        AppState {
            devices: Arc::new(lantern_remote::Devices::new(devices)),
            devices_file: Mutex::new(devices_file),
            companion_fades: Mutex::new(CompanionFades::new(engine.subscribe())),
            engine,
            app,
            dirs,
            operator: Mutex::new(operator),
            setup: Mutex::new(Setup::new(loaded, colors, source_problems, recovery)),
            known: Mutex::default(),
            configured: Mutex::default(),
            applying: Mutex::default(),
            restarting: Mutex::default(),
            saving: Mutex::default(),
            rendering: Mutex::default(),
            reindexing: Mutex::default(),
            search_seq: AtomicU64::new(0),
            phone_seq: AtomicU64::new(0),
            phone_search: Mutex::default(),
            sent: Mutex::default(),
        }
    }

    /// Starts what runs beside the windows: the sources and their index,
    /// the remote, the stage feed and the clock.
    pub fn start(&self) {
        self.apply_sources();
        self.restart_remote();
        let app = self.app.clone();
        std::thread::spawn(move || {
            let state = state(&app);
            let feed = state.engine.subscribe();
            let mut mirror = feed.state;
            while let Ok(first) = feed.events.recv() {
                // A burst of changes is drawn once. One where the program's
                // timeline only moved on is told the dashboard as its last
                // position, with no need to draw the windows again.
                let mut last = None;
                let mut only_moved = true;
                for event in std::iter::once(first).chain(feed.events.try_iter()) {
                    match snapshot::position_tick(&mirror, &event) {
                        Some(tick) => last = Some(tick),
                        None => only_moved = false,
                    }
                    mirror.apply(&event);
                }
                match last.filter(|_| only_moved) {
                    Some(tick) => {
                        let _ = state.app.emit_to("dashboard", "media-tick", &tick);
                    }
                    None => state.refresh(),
                }
            }
        });
        let app = self.app.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(500));
                state(&app).tick();
            }
        });
        self.refresh();
    }

    // ----- Pushing what changed ----------------------------------------

    /// Pushes the dashboard, the stage and the phone what they show now.
    pub fn refresh(&self) {
        // One at a time, so a newer push always has a higher `Push::seq`.
        let mut sent = lock(&self.sent);
        let (mut stage, up) = {
            let mut op = lock(&self.operator);
            // Before the stage is read: it may empty the preview.
            op.drop_reached_cue(&self.engine);
            let stage = self.engine.stage();
            // A fade out is timed from here, where the stage is told of it.
            op.faded(&stage, Instant::now());
            let up = op.up(&self.engine, &stage);
            (stage, up)
        };
        if self.render_pages(&stage, up.upcoming()) {
            // Read again, so what was reported goes out in this push.
            stage = self.engine.stage();
        }
        let (snapshot, payload, phone) = self.snapshot(&stage);
        if sent.snapshot.update(&snapshot) {
            let push = Push::new(sent.snapshot.seq, &snapshot);
            let _ = self.app.emit_to("dashboard", "snapshot", push);
        }
        if self.app.get_webview_window("stage").is_some() && sent.stage.update(&payload) {
            let push = Push::new(sent.stage.seq, &payload);
            let _ = self.app.emit_to("stage", "stage", push);
        }
        let showing = self.engine.show_id().is_some() && self.engine.runs_a_plan()
            || snapshot.stage_window_open;
        let mut setup = lock(&self.setup);
        let config = setup.loaded.config.clone();
        setup.desktop.showing(
            showing,
            !config.no_keep_awake,
            config.on_service_start.as_deref(),
            config.on_service_end.as_deref(),
        );
        if let Some(remote) = &setup.remote {
            remote.server.publish(&phone);
        }
        drop(sent);
    }

    /// What the dashboard asks for as it opens, numbered among its pushes.
    pub fn snapshot_now(&self) -> Push<AppSnapshot> {
        let mut sent = lock(&self.sent);
        let snapshot = self.snapshot(&self.engine.stage()).0;
        sent.snapshot.update(&snapshot);
        Push::new(sent.snapshot.seq, snapshot)
    }

    /// The same, for the stage.
    pub fn stage_now(&self) -> Push<StagePayload> {
        let mut sent = lock(&self.sent);
        let payload = self.snapshot(&self.engine.stage()).1;
        sent.stage.update(&payload);
        Push::new(sent.stage.seq, payload)
    }

    fn snapshot(
        &self,
        stage: &StageState,
    ) -> (AppSnapshot, StagePayload, lantern_remote::Snapshot) {
        let engine = &self.engine;
        // Copied, so that no lock is held while files are looked at below.
        let op = lock(&self.operator).clone();
        let (config, config_path, problems, colors, remote_status, qr_svg) = {
            let mut setup = lock(&self.setup);
            let (status, qr_svg) = setup.remote_status(&self.devices);
            (
                setup.loaded.config.clone(),
                setup.loaded.file.path.display().to_string(),
                setup.problems(),
                setup.colors.clone(),
                status,
                qr_svg,
            )
        };
        let (config_error, recovery_notices) = problems;
        let pages = |r: &Resource| media::pages_of(&self.dirs.cache, r);
        let scene = |scene: &Scene| {
            let queued = op.queued_scene == Some(scene.id);
            snapshot::scene(scene, engine.step_of(scene).as_ref(), queued, &pages)
        };
        let program = stage.program.as_ref().map(scene);
        let up = op.up(engine, stage);
        let plan = engine.plan();
        let step = up.step(&plan);
        let up_next = up.up_next(&plan, stage);
        let preview_look = engine.look_with(step.map(|step| step.id));
        let (preview, previewed) = match &up {
            Up::Cued(_) | Up::Lined => (
                stage
                    .preview
                    .as_ref()
                    .map(|on| on.clone().split_for(&preview_look))
                    .map(|on| snapshot::scene(&on, step, false, &pages)),
                stage.preview.as_ref().map(|on| &*on.resource),
            ),
            _ => (
                up.upcoming().and_then(|resource| {
                    let queued = matches!(up, Up::Queued(_));
                    let path = resource.location.as_path();
                    let failed = path.and_then(|path| lock(&self.rendering).failure(path));
                    snapshot::upcoming(resource, step, queued, &preview_look, failed, &pages)
                }),
                up.upcoming(),
            ),
        };
        let hidden = op.cover.hides(op.quick.cover_scope, stage.blackout);
        let payload = op.payload(
            engine,
            stage,
            program.clone(),
            stage.under.as_ref().map(scene),
            lock(&self.companion_fades).ms(),
        );

        let timing = engine.timing(&|_| None);
        let has_plan = !plan.is_empty() || op.plan_file.is_some();
        let listed = |r: &Resource| self.listed(r);
        let plan_dto = snapshot::plan(
            &plan,
            op.plan_id(),
            &|id| engine.place_of(id),
            &timing,
            &listed,
            &config.stage,
            self.dirs.home.as_deref(),
        );

        let show_state = op.show_state(engine, stage, has_plan);
        let undo_label = match op.mode {
            Mode::Plan => engine.undo_label().map(|l| format!("Undo {l}")),
            Mode::Show => op
                .queue
                .put_back_label()
                .or_else(|| engine.undo_take_label().map(|l| format!("Back to {l}"))),
        };
        let missing = plan_dto
            .steps
            .iter()
            .filter(|s| s.problem.is_some())
            .count();
        let preflight_warning = previewed
            .and_then(snapshot::problem)
            .or_else(|| match missing {
                0 => None,
                1 => Some("A step's file is missing".to_string()),
                n => Some(format!("{n} steps' files are missing")),
            });
        let phone = lantern_remote::Snapshot {
            colors: snapshot::phone_colors(colors.as_ref()),
            mode: match op.mode {
                Mode::Show => lantern_remote::Mode::Show,
                Mode::Plan => lantern_remote::Mode::Plan,
            },
            planned: engine.runs_a_plan(),
            plan: Some(snapshot::phone_plan(&plan_dto)),
            live: stage
                .program
                .as_ref()
                .map(|on| snapshot::phone_live(on, engine.step_of(on).as_ref())),
            next: up_next.as_ref().map(|next| lantern_remote::Upcoming {
                title: next.title.clone(),
                detail: step
                    .and_then(|step| step.estimate)
                    .map(snapshot::clock)
                    .unwrap_or_default(),
            }),
            blackout: payload.covered,
            off_plan: engine.on_detour(),
            bangs: engine
                .searcher()
                .bangs()
                .into_iter()
                .map(|b| lantern_remote::Bang {
                    name: b.sources.join(", "),
                    bang: b.bang,
                })
                .collect(),
            search: lock(&self.phone_search).clone(),
        };
        let snapshot = AppSnapshot {
            mode: op.mode,
            show_state,
            in_show: engine.show_id().is_some(),
            planned_show: engine.runs_a_plan(),
            plan: has_plan.then_some(plan_dto),
            queue: op.queue.items(&listed),
            spares: plan.standby.iter().map(|r| self.listed(r)).collect(),
            stage: StageSnapshot {
                program,
                preview,
                up_next,
                covered: hidden,
                cover: payload.covered,
                muted: payload.muted,
                look: payload.look.clone(),
                preview_look: snapshot::look(&preview_look),
                overlays: op.overlays.clone(),
            },
            timing: snapshot::timing_dto(&plan, &timing, engine.started()),
            undo_label,
            show_quick_settings: op.quick.clone(),
            stage_window_open: op.stage_window_open,
            remote_status,
            qr_svg,
            preflight_warning,
            recovery_notices,
            config_summary: ConfigSummary {
                folder_count: config.folders.len(),
                bible_count: config.bibles.len(),
                remote: config.remote,
                youtube: config.youtube,
                brave_configured: config.brave_api_key.is_some(),
                path: config_path,
                error: config_error,
            },
            matugen_colors: colors,
        };
        (snapshot, payload, phone)
    }

    /// Renders the pages of a document on program, in preview or coming
    /// up, off the UI. Once they are, counts them for the engine, or says
    /// that a page opened out of its file is no longer in it. Returns
    /// whether it reported either. What failed on stage stays failed.
    fn render_pages(&self, stage: &StageState, upcoming: Option<&Resource>) -> bool {
        let mut reported = false;
        let scenes = [&stage.program, &stage.preview].into_iter().flatten();
        let found = scenes
            .map(|scene| (Some(scene), &*scene.resource))
            .chain(upcoming.map(|resource| (None, resource)));
        for (scene, resource) in found {
            if scene.is_some_and(|scene| scene.position().is_none()) {
                continue;
            }
            let Some(path) = resource
                .location
                .as_path()
                .filter(|_| media::is_paged(resource))
            else {
                continue;
            };
            if let Some(pages) = media::pages_of(&self.dirs.cache, resource) {
                if let Some(scene) = scene
                    && let Some(report) = snapshot::pages_report(scene, &pages)
                {
                    reported |= self.engine.report(scene.id, report);
                }
                continue;
            }
            if !lock(&self.rendering).begin(path, scene.is_some()) {
                continue;
            }
            let (app, path, id) = (self.app.clone(), path.to_path_buf(), scene.map(|s| s.id));
            std::thread::spawn(move || {
                let state = state(&app);
                let rendered = media::render_pages(&state.dirs.cache, &path);
                let failed = rendered.err();
                if let Some(reason) = &failed {
                    log(format!("pages: {reason}"));
                    if let Some(id) = id {
                        let reason = reason.clone();
                        state.engine.report(id, MediaReport::Failed { reason });
                    }
                }
                // Last, so no refresh meanwhile starts it again.
                lock(&state.rendering).end(&path, failed);
                state.refresh();
            });
        }
        reported
    }

    /// `resource` as the dashboard lists it, with its thumbnail: a URL
    /// the loopback server makes the picture for when it is first loaded.
    fn listed(&self, resource: &Resource) -> ResourceRef {
        ResourceRef {
            thumb: media::thumb_url(&self.dirs.cache, resource),
            ..resource_ref(resource)
        }
    }

    /// Twice a second: the time of day for the plan's timing, a fade-out
    /// the stage has had time to finish, and a step whose time is up.
    fn tick(&self) {
        let now = chrono::Local::now();
        let since = chrono::Timelike::num_seconds_from_midnight(&now);
        self.engine.tell_time(Duration::from_secs(u64::from(since)));
        // Every press that moves the show takes this lock, so none lands
        // between the stage as it is read here and what moves on by it.
        let mut op = lock(&self.operator);
        let stage = self.engine.stage();
        let faded = op.faded(&stage, Instant::now());
        let time_up = op.time_up(&self.engine, &stage, Instant::now());
        // Refused behind the black, and offered again at the next tick.
        let faded = faded.is_some_and(|id| self.engine.faded(id));
        let in_show = self.engine.show_id().is_some();
        let prev_sec = op.last_tick_sec;
        let clock_moved = match prev_sec {
            Some(prev) if in_show => prev != since,
            Some(prev) => prev / 60 != since / 60,
            None => false,
        };
        if faded || time_up || clock_moved || prev_sec.is_none() {
            op.last_tick_sec = Some(since);
        }
        if time_up {
            op.go_on_by_itself(&self.engine);
        }
        drop(op);
        if faded || time_up || clock_moved {
            self.refresh();
        }
    }

    // ----- Resources by id -----------------------------------------------

    fn remember(&self, resource: &Resource) -> Arc<Resource> {
        self.remember_arc(Arc::new(resource.clone()))
    }

    fn remember_arc(&self, resource: Arc<Resource>) -> Arc<Resource> {
        lock(&self.known).insert(resource)
    }

    fn resolve(&self, id: &str) -> Reply<Arc<Resource>> {
        if let Some(found) = lock(&self.known).get(id) {
            return Ok(found);
        }
        let in_plan = self.engine.read_plan(|plan| {
            plan.standby
                .iter()
                .chain(plan.steps().iter().filter_map(step_resource))
                .find(|r| r.id.as_str() == id)
                .cloned()
        });
        in_plan
            .map(|r| self.remember(&r))
            .ok_or_else(|| format!("nothing is known by the id {id}"))
    }

    // ----- Show ---------------------------------------------------------

    /// Goes to `mode` ([`Operator::set_mode`]).
    pub fn set_mode(&self, mode: Mode) -> Reply<Option<String>> {
        lock(&self.operator).set_mode(&self.engine, mode, self.dirs.home.as_deref())
    }

    /// The clicker's next ([`Operator::next`]).
    pub fn next(&self) -> Reply {
        lock(&self.operator).next(&self.engine)
    }

    /// The clicker's back ([`Operator::prev`]).
    pub fn prev(&self) -> Reply {
        lock(&self.operator).prev(&self.engine)
    }

    /// The Take button ([`Up`]).
    pub fn take(&self) -> Reply {
        lock(&self.operator).take(&self.engine)
    }

    pub fn cue_step(&self, id: u64) -> Reply {
        lock(&self.operator).cue_step(&self.engine, StepId::from_raw(id))
    }

    pub fn cue_resource(&self, id: &str) -> Reply {
        let resource = self.resolve(id)?;
        lock(&self.operator).cued_step = None;
        self.engine.preview(resource);
        Ok(())
    }

    pub fn play_now(&self, id: &str) -> Reply {
        let resource = self.resolve(id)?;
        lock(&self.operator).play_now(&self.engine, resource)
    }

    /// Back to the plan after a detour, or, after a crash, the service put
    /// back as it was.
    pub fn return_to_plan(&self) -> Reply {
        let mut op = lock(&self.operator);
        let back = match self.engine.waits_to_pick_up() {
            true => op.pick_up(&self.engine),
            false => self.engine.back_to_plan().is_some(),
        };
        back.then_some(())
            .ok_or_else(|| "the plan hasn't started".to_string())
    }

    pub fn set_cover(&self, on: bool) -> Reply {
        lock(&self.operator).set_cover(&self.engine, on)
    }

    /// Planning, the last edit of the plan; in a show, the last queue
    /// removal or else the last take.
    pub fn undo(&self) -> Reply {
        let mut op = lock(&self.operator);
        let mode = op.mode;
        let undone = match mode {
            Mode::Plan => {
                drop(op);
                let undone = self.engine.undo().map_err(|err| err.to_string())?;
                self.save_plan();
                undone
            }
            Mode::Show => op.queue.put_back().or_else(|| self.engine.undo_take()),
        };
        undone
            .map(drop)
            .ok_or_else(|| "nothing to undo".to_string())
    }

    /// Ends the show, and says what of it isn't kept in a plan ([`unkept`]).
    pub fn end_show(&self) -> Reply<Option<String>> {
        Ok(lock(&self.operator).end_show(&self.engine, self.dirs.home.as_deref()))
    }

    /// Keeps what the running show without a plan grew as a plan titled
    /// `name` ([`keep_show`]); the show goes on. Says where, when that isn't
    /// the file it was to be ([`PlanFile::save`]).
    pub fn keep_show_as_plan(&self, name: &str) -> Reply<Option<String>> {
        let saving = lock(&self.saving);
        let plans = self.dirs.plans();
        let mut elsewhere = None;
        keep_show(&self.engine, &self.operator, name, |file, plan| {
            let (file, notice) = PlanFile::keep(&saving, &plans, file, plan)?;
            elsewhere = notice.or(elsewhere.take());
            Ok(file)
        })?;
        Ok(elsewhere)
    }

    pub fn go_frame(&self, frame: usize) -> Reply {
        let _op = lock(&self.operator);
        self.engine
            .goto_frame(frame)
            .then_some(())
            .ok_or_else(|| format!("there is no frame {}", frame + 1))
    }

    pub fn media_control(&self, control: MediaControl) -> Reply {
        let _op = lock(&self.operator);
        let done = match control {
            MediaControl::Play => self.engine.play(),
            MediaControl::Pause => self.engine.pause(),
            MediaControl::Seek { position_ms } => {
                self.engine.seek(Duration::from_millis(position_ms))
            }
        };
        done.then_some(())
            .ok_or_else(|| "what is on has no timeline".to_string())
    }

    pub fn report_media(&self, scene: u64, report: crate::ipc::MediaReport) -> Reply {
        let id = snapshot::scene_id(scene).ok_or("no such scene")?;
        let report = snapshot::media_report(report).ok_or("a count of no frames")?;
        // About the program, the picture under a sound, the bed or the track:
        // the engine finds which.
        // One about a scene gone from the stage is ignored, as the stage may
        // send one in flight as the scene changes.
        lock(&self.operator).report(&self.engine, id, report);
        Ok(())
    }

    // ----- Queue and spares ----------------------------------------------

    pub fn queue_add(&self, id: &str) -> Reply {
        let resource = self.resolve(id)?;
        lock(&self.operator).queue.add(resource);
        Ok(())
    }

    pub fn queue_remove(&self, key: u64) -> Reply {
        found(lock(&self.operator).queue.remove(key), "queue item")
    }

    pub fn queue_move(&self, key: u64, to: usize) -> Reply {
        found(lock(&self.operator).queue.move_to(key, to), "queue item")
    }

    pub fn spare_add(&self, id: &str) -> Reply {
        let resource = self.resolve(id)?;
        self.edit_plan(|plan| plan.keep_ready((*resource).clone()))
            .map(drop)
    }

    pub fn spare_remove(&self, id: &str) -> Reply {
        let removed = self.edit_plan(|plan| {
            let before = plan.standby.len();
            plan.standby.retain(|r| r.id.as_str() != id);
            plan.standby.len() != before
        })?;
        found(removed, "spare")
    }

    /// Edits the plan as prepared, refused while a service runs.
    fn edit_plan<R>(&self, f: impl FnOnce(&mut Plan) -> R) -> Reply<R> {
        let made = self.engine.edit_plan(f).map_err(|err| err.to_string())?;
        self.save_plan();
        Ok(made)
    }

    // ----- Plans -----------------------------------------------------------

    pub fn list_plans(&self) -> Vec<PlanListItem> {
        let mut plans: Vec<PlanListItem> = std::fs::read_dir(self.dirs.plans())
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                (path.extension()? == "json").then_some(())?;
                let plan = Plan::load(&path).ok()?;
                let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
                Some(PlanListItem {
                    id: path.file_stem()?.to_string_lossy().into_owned(),
                    name: plan.title.clone(),
                    modified_ms: epoch_ms(modified),
                    step_count: plan.steps().iter().filter(|s| !s.is_section()).count(),
                    starts_at: plan.starts.map(String::from),
                })
            })
            .collect();
        plans.sort_by_key(|a| std::cmp::Reverse(a.modified_ms));
        plans
    }

    /// Opens the plan `id`, and says what of a show it ended isn't kept.
    /// Refused while a show of a plan runs.
    pub fn open_plan(&self, id: &str) -> Reply<Option<String>> {
        let (file, plan) = PlanFile::open(&self.plan_path(id)?)?;
        self.load_plan(plan, file)
    }

    /// Opens `plan`, kept in `file` ([`load_plan_into`]); its own folders
    /// are indexed if they aren't already.
    fn load_plan(&self, plan: Plan, file: PlanFile) -> Reply<Option<String>> {
        let before = self.engine.read_prepared(|plan| plan.folders.clone());
        let reindex = before != plan.folders;
        let mut op = lock(&self.operator);
        let home = self.dirs.home.as_deref();
        let left = load_plan_into(&self.engine, &mut op, plan, file, home)?;
        drop(op);
        if reindex {
            self.apply_sources();
        }
        Ok(left)
    }

    /// A new plan named `name`, from the newest template of that name if
    /// there is one, else empty, saved under a file name of its own, and
    /// opened as [`open_plan`](Self::open_plan) opens one.
    pub fn new_plan(&self, name: &str) -> Reply<Option<String>> {
        refuse_over_a_plan(&self.engine)?;
        let name = titled(name);
        let template = self
            .list_plans()
            .into_iter()
            .filter_map(|item| Plan::load(self.plan_path(&item.id).ok()?).ok())
            .find(|plan| plan.template && plan.title.eq_ignore_ascii_case(name));
        let plan = match template {
            Some(template) => template.from_template(name),
            None => Plan::new(name),
        };
        let file = PlanFile::create(&lock(&self.saving), &self.dirs.plans(), &plan)?;
        self.load_plan(plan, file)
    }

    fn plan_path(&self, id: &str) -> Reply<PathBuf> {
        let safe = !id.is_empty() && !id.contains(['/', '\\']) && id != "." && id != "..";
        safe.then(|| self.dirs.plans().join(format!("{id}.json")))
            .filter(|path| path.is_file())
            .ok_or_else(|| format!("no plan {id}"))
    }

    pub fn plan_add_step(&self, id: &str, at: usize) -> Reply {
        let resource = self.resolve(id)?;
        let row = self.engine.read_plan(|plan| row_of(plan, None, at));
        let step = Step::new(
            resource.title.clone(),
            Action::Show {
                resource: (*resource).clone(),
            },
        );
        self.command(PlanCommand::InsertSteps {
            steps: vec![step],
            at: row,
        })
    }

    pub fn plan_remove_step(&self, id: u64) -> Reply {
        self.command(PlanCommand::RemoveSteps {
            ids: vec![StepId::from_raw(id)],
        })
    }

    pub fn plan_move_step(&self, id: u64, to: usize) -> Reply {
        let id = StepId::from_raw(id);
        let row = self.engine.read_plan(|plan| row_of(plan, Some(id), to));
        self.command(PlanCommand::MoveSteps {
            ids: vec![id],
            to: row,
        })
    }

    /// A new section titled `title`, before the `at`th listed step.
    pub fn plan_add_section(&self, title: &str, at: usize) -> Reply {
        let title = title.trim();
        let title = if title.is_empty() { "Section" } else { title };
        let row = self.engine.read_plan(|plan| row_of(plan, None, at));
        self.command(PlanCommand::InsertSteps {
            steps: vec![Step::new(title, Action::section(None))],
            at: row,
        })
    }

    /// A new text step of `text`, laid out as `layout`, before the `at`th
    /// listed step.
    pub fn plan_add_text(&self, text: &str, layout: TextLayout, at: usize) -> Reply {
        let resource = text_source()?
            .written(text)
            .ok_or("there is no text to show")?;
        self.plan_insert(laid_out(resource, layout), at)
    }

    /// The text step `id` with its words changed to `text` and laid out as
    /// `layout`: the same step, with its sound, look and going on.
    pub fn plan_edit_text(&self, id: u64, text: &str, layout: TextLayout) -> Reply {
        let source = text_source()?;
        self.replace_shown(id, |was| {
            let edited = source.edited(was, text).ok_or("there is no text to show")?;
            Ok(laid_out(edited, layout))
        })
    }

    /// A new clock step before the `at`th listed step.
    pub fn plan_add_clock(&self, clock: &ClockDto, at: usize) -> Reply {
        self.plan_insert(clock_resource(clock)?, at)
    }

    /// The clock step `id` counting as `clock` says: the same step, with
    /// its sound, look and going on.
    pub fn plan_edit_clock(&self, id: u64, clock: &ClockDto) -> Reply {
        let made = clock_resource(clock)?;
        self.replace_shown(id, |_| Ok(made))
    }

    /// Puts a step showing `resource`, labeled with its title, before the
    /// `at`th listed step.
    fn plan_insert(&self, resource: Resource, at: usize) -> Reply {
        self.remember(&resource);
        let row = self.engine.read_plan(|plan| row_of(plan, None, at));
        let step = Step::new(resource.title.clone(), Action::Show { resource });
        self.command(PlanCommand::InsertSteps {
            steps: vec![step],
            at: row,
        })
    }

    /// The step `id`, which shows something, showing what `make` makes of
    /// what it shows instead. A label that was the old title follows it.
    fn replace_shown(&self, id: u64, make: impl FnOnce(&Resource) -> Reply<Resource>) -> Reply {
        let mut step = self.step(id)?;
        let Action::Show { resource } = &step.action else {
            return Err(format!("step {} shows nothing", step.id));
        };
        let relabel = step.label == resource.title;
        let made = make(resource)?;
        if relabel {
            step.label.clone_from(&made.title);
        }
        self.remember(&made);
        step.action = Action::Show { resource: made };
        self.replace(step)
    }

    /// How a section runs: on by itself, round again (`loop_count` times
    /// in all, or with none for ever), shuffled; and, when given, its
    /// title and its budget (0 takes the budget away).
    pub fn set_section(&self, id: u64, set: SectionSettings) -> Reply {
        let mut step = self.step(id)?;
        let Action::Section { budget, .. } = step.action else {
            return Err(format!("step {} is no section", step.id));
        };
        let budget = match set.planned_ms {
            None => budget,
            Some(0) => None,
            Some(ms) => Some(Duration::from_millis(ms)),
        };
        let loop_mode = match (set.looping, set.loop_count) {
            (false, _) => SectionLoop::Once,
            (true, None) => SectionLoop::Forever,
            (true, Some(n)) => SectionLoop::Count(n),
        };
        let title = set.title.map(|t| t.trim().to_string());
        match title.filter(|t| !t.is_empty() && *t != step.label) {
            Some(title) => {
                step.label = title;
                step.action = Action::Section {
                    budget,
                    auto_advance: set.auto,
                    loop_mode,
                    shuffle: set.shuffle,
                };
                self.replace(step)
            }
            // Its name as it was: kept for undo as a section's edit.
            None => self.command(PlanCommand::SetSection {
                section: step.id,
                budget,
                auto_advance: set.auto,
                loop_mode,
                shuffle: set.shuffle,
            }),
        }
    }

    /// Whether the step `id` goes on by itself when done.
    pub fn set_step_advance(&self, id: u64, auto: bool) -> Reply {
        let mut step = self.step(id)?;
        step.goes_on = auto;
        self.replace(step)
    }

    /// Gives the step `id` a sound to play with it, or takes it away. One
    /// that keeps playing goes on under the steps after it to its
    /// section's end, lowered under any with a sound of their own when it
    /// ducks, else fading as they come.
    pub fn set_step_sound(&self, id: u64, sound: Option<StepSoundInput>) -> Reply {
        let step = StepId::from_raw(id);
        let sound = match sound {
            None => None,
            Some(input) => {
                let resource = (*self.resolve(&input.resource_id)?).clone();
                let until = match input.keep_playing {
                    true => self.engine.read_plan(|plan| section_end(plan, step)),
                    false => None,
                };
                Some(Box::new(StepSound {
                    until,
                    meets: if input.duck {
                        Meets::Under
                    } else {
                        Meets::Fade
                    },
                    ..StepSound::new(resource)
                }))
            }
        };
        self.command(PlanCommand::SetStepSound { id: step, sound })
    }

    /// Changes the look of the plan, a section or a step as `patch` says.
    pub fn set_look(&self, target: LookTarget, patch: &LookPatch) -> Reply {
        let home = self.dirs.home.clone();
        let image = |path: &str| -> PathBuf {
            let base = home.as_deref().unwrap_or(Path::new("/"));
            resolve(Path::new(path.trim()), base, home.as_deref())
        };
        let id = match target {
            LookTarget::Plan => {
                let usual = lock(&self.setup).loaded.config.stage.clone();
                let edit = Edit::new("Change look");
                let made = self.engine.edit_plan_as(edit, |plan| {
                    let mut look = plan.look.clone().unwrap_or_else(|| usual.clone());
                    patch_plan_look(&mut look, &usual, patch, &image)?;
                    plan.look = (look != usual).then_some(look);
                    Ok::<_, String>(())
                });
                made.map_err(|err| err.to_string())??;
                self.save_plan();
                return Ok(());
            }
            LookTarget::Section { id } | LookTarget::Step { id } => id,
        };
        let mut step = self.step(id)?;
        if matches!(target, LookTarget::Section { .. }) != step.is_section() {
            return Err(format!("step {} is not what the look was set for", step.id));
        }
        let mut change = step.look.take().unwrap_or_default();
        patch_change(&mut change, patch, &image)?;
        step.look = (!change.is_empty()).then_some(change);
        self.replace(step)
    }

    /// Every indexed file in the library folder `path` (as the folder tree
    /// names it, `Music/Hymns`) or, failing that, under the folder on disk
    /// at `path`: by name, at most [`FOLDER_FILES`].
    pub fn list_folder_files(&self, path: &str) -> Vec<ResourceRef> {
        let path = path.trim().trim_end_matches('/');
        let folders = self.engine.folders();
        let named = folders.iter().find(|summary| {
            let folder = &summary.folder;
            let joined = std::iter::once(folder.root.as_str())
                .chain(folder.path.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join("/");
            joined == path
        });
        let mut found = match named {
            Some(summary) => self.engine.folder_resources(&summary.folder),
            None => {
                let home = self.dirs.home.as_deref();
                let dir = resolve(Path::new(path), home.unwrap_or(Path::new("/")), home);
                folders
                    .iter()
                    .filter(|summary| summary.folder.path.is_empty())
                    .flat_map(|summary| self.engine.folder_resources(&summary.folder))
                    .filter(|r| r.location.as_path().is_some_and(|p| p.starts_with(&dir)))
                    .collect()
            }
        };
        found.sort_by(|a, b| natural(&a.title, &b.title));
        found.dedup_by(|a, b| a.id == b.id);
        found
            .iter()
            .take(FOLDER_FILES)
            .map(|resource| {
                self.remember(resource);
                self.listed(resource)
            })
            .collect()
    }

    /// The library's sound files, by name, at most [`AUDIO_FILES`]: the
    /// tracks a step's background music is picked from.
    pub fn list_audio_files(&self) -> Vec<ResourceRef> {
        let mut found: Vec<Resource> = self
            .engine
            .folders()
            .iter()
            .filter(|summary| summary.folder.path.is_empty())
            .flat_map(|summary| {
                self.engine
                    .folder_resources_of(&summary.folder, Kind::Audio)
            })
            .collect();
        found.sort_by(|a, b| natural(&a.title, &b.title).then_with(|| a.id.cmp(&b.id)));
        found.dedup_by(|a, b| a.id == b.id);
        found
            .iter()
            .take(AUDIO_FILES)
            .map(|resource| {
                self.remember(resource);
                self.listed(resource)
            })
            .collect()
    }

    /// A copy of the step `id` of the plan that runs.
    fn step(&self, id: u64) -> Reply<Step> {
        let id = StepId::from_raw(id);
        self.engine
            .read_plan(|plan| plan.get(id).cloned())
            .ok_or_else(|| format!("there is no step {id}"))
    }

    /// Puts `step` in place of the step with its id: one edit for undo.
    fn replace(&self, step: Step) -> Reply {
        self.command(PlanCommand::ReplaceStep {
            step: Box::new(step),
        })
    }

    fn command(&self, command: PlanCommand) -> Reply {
        self.engine
            .apply_command(command)
            .map_err(|err| err.to_string())?;
        self.save_plan();
        Ok(())
    }

    /// Saves the plan as prepared to its file, or, where that changed
    /// outside Lantern, to a copy that is then the one open
    /// ([`PlanFile::save`]). A service's copy is its log's, never the
    /// file's. The operator is told of a file that can't be written.
    fn save_plan(&self) {
        let saving = lock(&self.saving);
        // The file and its plan are taken together, so that a plan opened
        // meanwhile is never written to this one's file.
        let (file, (plan, revision)) = {
            let op = lock(&self.operator);
            match &op.plan_file {
                Some(file) if self.engine.show_id().is_none() && self.engine.plan_is_dirty() => {
                    (file.clone(), self.engine.plan_and_revision())
                }
                _ => return,
            }
        };
        match file.save(&saving, &plan) {
            Ok((saved, notice)) => {
                let mut op = lock(&self.operator);
                if op.plan_file.as_ref() == Some(&file) {
                    op.plan_file = Some(saved);
                    self.engine.mark_plan_saved_at(revision);
                }
                drop(op);
                self.notify(notice.as_deref());
            }
            Err(err) => {
                log(format!("plan: {}: {err}", file.path().display()));
                let name = file.path().file_name().unwrap_or_default().display();
                self.notify(Some(&format!(
                    "Your plan couldn't be saved in {name}: {err}"
                )));
            }
        }
    }

    /// Tells the operator `notice`, if there is one.
    fn notify(&self, notice: Option<&str>) {
        if let Some(text) = notice {
            log(format!("notice: {text}"));
            let _ = self.app.emit_to("dashboard", "notice", text);
        }
    }

    // ----- Search ------------------------------------------------------------

    /// Starts a search; its results go to the dashboard as `search` events
    /// with the returned number.
    pub fn search(&self, text: String, enter: bool) -> u64 {
        self.run_search(
            text,
            enter,
            |s| &s.search_seq,
            |s, response| {
                let _ = s.app.emit_to("dashboard", "search", response);
            },
        )
    }

    /// Searches for `text`, handing `seen` all found so far each time a
    /// source answers, until a newer search takes the `counter`'s number.
    /// A source asked only on request (`!yt`, `!gi`) waits for `enter`.
    fn run_search(
        &self,
        text: String,
        enter: bool,
        counter: fn(&AppState) -> &AtomicU64,
        seen: impl Fn(&AppState, &SearchResponse) + Send + 'static,
    ) -> u64 {
        let searcher = self.engine.searcher();
        let parsed = searcher.parse(&text);
        let waits = waits_for_enter(&parsed.scope, enter);
        let sources = searcher.sources();
        let names: HashMap<String, String> = sources
            .iter()
            .map(|s| (s.id().as_str().to_string(), s.name().to_string()))
            .collect();
        let live = sources.iter().filter(|s| {
            let caps = s.capabilities();
            !waits
                && caps.search
                && parsed.query.wants_source(s.id())
                && (!caps.on_request || parsed.query.sources.contains(s.id()))
        });
        let seq = counter(self).fetch_add(1, Ordering::SeqCst) + 1;
        let mut response = SearchResponse {
            seq,
            parsed_scope: match &parsed.scope {
                Scope::Everything => ParsedScope::Everything,
                Scope::Bang(bang) => ParsedScope::Bang {
                    bang: bang.bang.clone(),
                    sources: bang.sources.clone(),
                },
                Scope::Unknown(bang) => ParsedScope::Unknown { bang: bang.clone() },
            },
            text,
            bangs: searcher
                .bangs()
                .into_iter()
                .map(|b| crate::ipc::Bang {
                    name: b.sources.join(", "),
                    on_request: b.on_request,
                    bang: b.bang,
                })
                .collect(),
            groups: live
                .map(|s| SearchGroup {
                    source_id: s.id().as_str().to_string(),
                    name: s.name().to_string(),
                    busy: true,
                    error: None,
                })
                .collect(),
            results: Vec::new(),
            busy: true,
        };
        let events: Box<dyn Iterator<Item = SearchEvent> + Send> = match waits {
            true => Box::new(std::iter::once(SearchEvent::Hits {
                origin: Origin::Index,
                hits: searcher.search_index(&parsed.query),
            })),
            false => Box::new(searcher.search(parsed.query)),
        };
        let app = self.app.clone();
        std::thread::spawn(move || {
            let state = state(&app);
            let state = state.inner();
            for event in events {
                if counter(state).load(Ordering::SeqCst) != seq {
                    return;
                }
                state.take_in(&mut response, &names, event);
                seen(state, &response);
            }
            response.busy = false;
            response.groups.iter_mut().for_each(|g| g.busy = false);
            seen(state, &response);
        });
        seq
    }

    fn take_in(
        &self,
        response: &mut SearchResponse,
        names: &HashMap<String, String>,
        event: SearchEvent,
    ) {
        match event {
            SearchEvent::Hits { origin, hits } => {
                // A source's own reading of the query (a Bible reference, say)
                // beats the index's word match over the same source's
                // resources: its hits go ahead of those, and replace any
                // the index already listed.
                let mut at = response.results.len();
                if let Origin::Source(id) = &origin {
                    mark(&mut response.groups, id.as_str(), None);
                    let ids: HashSet<&str> = hits.iter().map(|h| h.resource.id.as_str()).collect();
                    response
                        .results
                        .retain(|r| !ids.contains(r.resource.id.as_str()));
                    at = response
                        .results
                        .iter()
                        .position(|r| r.source_id == id.as_str())
                        .unwrap_or(response.results.len());
                }
                let mut fresh = Vec::with_capacity(hits.len());
                for Hit { resource, .. } in hits {
                    let source = resource.id.source().to_string();
                    if !response.groups.iter().any(|g| g.source_id == source) {
                        response.groups.push(SearchGroup {
                            name: names
                                .get(&source)
                                .cloned()
                                .unwrap_or_else(|| source.clone()),
                            source_id: source.clone(),
                            busy: false,
                            error: None,
                        });
                    }
                    let listed = self.listed(&resource);
                    let warning = snapshot::problem(&resource);
                    self.remember_arc(resource);
                    fresh.push(SearchHit {
                        resource: listed,
                        source_id: source,
                        warning,
                    });
                }
                response.results.splice(at..at, fresh);
            }
            SearchEvent::Failed { source, error } => {
                mark(&mut response.groups, source.as_str(), Some(error));
            }
        }
        response.busy = response.groups.iter().any(|g| g.busy);
    }

    pub fn folder_tree(&self) -> Vec<crate::ipc::FolderTreeNode> {
        sources::folder_tree(self.engine.folders())
    }

    // ----- Settings and windows --------------------------------------------

    pub fn set_quick_settings(&self, settings: ShowQuickSettings) -> Reply {
        let fade = settings.fade_ms <= 60_000;
        let scale = settings.text_scale.is_finite() && (0.25..=4.0).contains(&settings.text_scale);
        if !fade || !scale {
            return Err("a fade up to a minute and a text scale from 0.25 to 4".into());
        }
        lock(&self.operator).set_quick(&self.engine, settings);
        Ok(())
    }

    /// Puts up the overlays ([`Operator::set_overlays`]).
    pub fn set_overlays(&self, overlays: OverlaysDto) -> Reply {
        lock(&self.operator).set_overlays(overlays, self.dirs.home.as_deref());
        Ok(())
    }

    pub fn set_stage_window(&self, open: bool) -> Reply {
        if open {
            let stage = match self.app.get_webview_window("stage") {
                Some(stage) => stage,
                None => {
                    log("stage: the window opens");
                    let stage = tauri::WebviewWindowBuilder::new(
                        &self.app,
                        "stage",
                        tauri::WebviewUrl::App("stage.html".into()),
                    )
                    .title("Lantern stage")
                    .fullscreen(true)
                    .decorations(false)
                    .visible(false)
                    .build()
                    .map_err(|err| err.to_string())?;
                    // `show` only asks for the window. It is on the screen, to be moved,
                    // once it takes the keyboard, and no key does anything there.
                    let title = stage.title().map_err(|err| err.to_string())?;
                    let output = lock(&self.setup).loaded.config.stage_output.clone();
                    let up = std::sync::Once::new();
                    stage.on_window_event(move |event| {
                        if matches!(event, tauri::WindowEvent::Focused(true)) {
                            up.call_once(|| desktop::settle_stage(&title, output.as_deref()));
                        }
                    });
                    stage
                }
            };
            stage.show().map_err(|err| err.to_string())?;
            stage.set_fullscreen(true).map_err(|err| err.to_string())?;
        } else {
            lock(&self.operator).stage_window_open = false;
            if let Some(stage) = self.app.get_webview_window("stage") {
                stage.destroy().map_err(|err| err.to_string())?;
            }
            return Ok(());
        }
        lock(&self.operator).stage_window_open = open;
        Ok(())
    }

    /// Whether the dashboard may close now ([`Operator::may_close`]); when
    /// not, it says what a second press does.
    pub fn may_close(&self) -> bool {
        let may = lock(&self.operator).may_close(&self.engine, Instant::now());
        if !may {
            self.notify(Some("Close again to quit: the projector is in use"));
        }
        may
    }

    /// Called when the stage window is destroyed (including by the window
    /// manager), so the dashboard toggle stays accurate.
    pub fn stage_window_closed(&self) {
        let was_open = {
            let mut op = lock(&self.operator);
            let was = op.stage_window_open;
            op.stage_window_open = false;
            was
        };
        if was_open {
            self.refresh();
        }
    }

    pub fn get_config(&self) -> crate::ipc::ConfigDto {
        let setup = lock(&self.setup);
        setup.loaded.config.to_dto(self.dirs.home.as_deref())
    }

    /// Writes the settings to the config file, then takes them up: the
    /// sources and their index, the colours, the remote.
    pub fn save_config(&self, dto: crate::ipc::ConfigDto) -> Reply {
        let home = self.dirs.home.as_deref();
        {
            let saving = lock(&self.saving);
            // A copy, so that the stage never waits for the disk.
            let mut loaded = lock(&self.setup).loaded.clone();
            let dir = loaded.file.path.parent().unwrap_or(Path::new("."));
            let config = loaded.config.with_dto(dto, dir, home)?;
            loaded.save(&saving, config, home)?;
            let colors = read_colors(&loaded.config);
            let mut setup = lock(&self.setup);
            setup.colors = colors;
            setup.loaded = loaded;
        }
        self.apply_sources();
        self.restart_remote();
        Ok(())
    }

    /// Swaps the configured sources for the config's and the open plan's
    /// own, and reindexes, on a worker; searches go on meanwhile. Then
    /// watches their folders and the colours file.
    fn apply_sources(&self) {
        let app = self.app.clone();
        std::thread::spawn(move || {
            let state = state(&app);
            let _one_at_a_time = lock(&state.applying);
            for id in std::mem::take(&mut *lock(&state.configured)) {
                let _ = state.engine.searcher().unregister(&id);
            }
            let config = lock(&state.setup).loaded.config.clone();
            let plan_dir = lock(&state.operator)
                .plan_file
                .as_ref()
                .and_then(|file| file.path().parent())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| state.dirs.plans());
            let plan_folders: Vec<PathBuf> = state.engine.read_prepared(|plan| {
                plan.folders
                    .iter()
                    .map(|path| resolve(path, &plan_dir, state.dirs.home.as_deref()))
                    .collect()
            });
            let registered = sources::register(&state.engine, &config, &plan_folders);
            *lock(&state.configured) = registered.ids;
            let mut problems = registered.problems;
            for report in state.engine.reindex() {
                if let Err(err) = report.result {
                    problems.push(format!("{}: {err}", report.source));
                }
            }
            for problem in &problems {
                log(format!("sources: {problem}"));
            }
            // Watching a big folder takes a while: not under the lock.
            let watcher = state.watch(&registered.watched, config.colors.as_deref());
            {
                let mut setup = lock(&state.setup);
                setup.source_problems = problems;
                setup.watched = registered.watched;
                setup.watcher = watcher;
            }
            state.refresh();
        });
    }

    /// Watches the media folders, to scan a source again when its folder
    /// changes, and the colours file, to take up new colours.
    fn watch(
        &self,
        folders: &[(PathBuf, SourceId)],
        colors: Option<&Path>,
    ) -> Option<RecommendedWatcher> {
        let app = self.app.clone();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Ok(event) = event {
                    state(&app).changed_on_disk(&event.paths);
                }
            })
            .inspect_err(|err| log(format!("watch: {err}")))
            .ok()?;
        for (path, _) in folders {
            if let Err(err) = watcher.watch(path, RecursiveMode::Recursive) {
                log(format!("watch: {}: {err}", path.display()));
            }
        }
        if let Some(dir) = colors.and_then(Path::parent) {
            let _ = watcher.watch(dir, RecursiveMode::NonRecursive);
        }
        Some(watcher)
    }

    /// Takes up new colours at once, and scans the sources whose folders
    /// `paths` are in, on a thread of its own a second later.
    fn changed_on_disk(&self, paths: &[PathBuf]) {
        let (colors_file, sources): (Option<PathBuf>, Vec<SourceId>) = {
            let setup = lock(&self.setup);
            let sources = setup
                .watched
                .iter()
                .filter(|(dir, _)| paths.iter().any(|p| p.starts_with(dir)))
                .map(|(_, id)| id.clone())
                .collect();
            (setup.loaded.config.colors.clone(), sources)
        };
        if colors_file.is_some_and(|file| paths.contains(&file)) {
            let mut setup = lock(&self.setup);
            setup.colors = read_colors(&setup.loaded.config);
            drop(setup);
            self.refresh();
        }
        // Changes come in bursts: the first starts a scan a moment later,
        // and the rest join it.
        let mut pending = lock(&self.reindexing);
        let first = pending.is_empty();
        pending.extend(sources);
        if first && !pending.is_empty() {
            let app = self.app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                let state = state(&app);
                let due = std::mem::take(&mut *lock(&state.reindexing));
                for id in due {
                    if let Err(err) = state.engine.searcher().reindex(&id) {
                        log(format!("sources: {err}"));
                    }
                }
                state.refresh();
            });
        }
    }

    /// Stops the remote, and starts it again if the config says so, on a
    /// worker: the last server's port may take a moment to come free, and
    /// the stage is never drawn while [`setup`](Self::setup) is held.
    fn restart_remote(&self) {
        let app = self.app.clone();
        std::thread::spawn(move || {
            let state = state(&app);
            let _one_at_a_time = lock(&state.restarting);
            let (last, on, port) = {
                let mut setup = lock(&state.setup);
                let on = setup.loaded.config.remote;
                setup.remote_state = match on {
                    true => RemoteState::Starting,
                    false => RemoteState::Off,
                };
                setup.remote_error = None;
                let port = setup.loaded.config.remote_port.unwrap_or(REMOTE_PORT);
                (setup.remote.take(), on, port)
            };
            drop(last);
            state.refresh();
            if !on {
                return;
            }
            let mut started = Err(String::new());
            for _ in 0..10 {
                let (joined, pressed) = (app.clone(), app.clone());
                let paired = move || {
                    let state = joined.state::<AppState>();
                    // It is paired all the same, for as long as Lantern runs.
                    if let Err(err) = state.keep_devices() {
                        log(format!("remote: {err}"));
                    }
                    state.refresh();
                };
                let devices = Arc::clone(&state.devices);
                started = Remote::start(port, devices, paired, move |role, command| {
                    let state = pressed.state::<AppState>();
                    let done = state.phone(role, command);
                    state.refresh();
                    done
                });
                if started.is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            {
                let mut setup = lock(&state.setup);
                match started {
                    Ok(remote) => {
                        setup.remote_state = RemoteState::On;
                        setup.remote = Some(remote);
                    }
                    Err(error) => {
                        log(format!("remote: {error}"));
                        setup.remote_state = RemoteState::Failed;
                        setup.remote_error = Some(error);
                    }
                }
            }
            state.refresh();
        });
    }

    /// Writes the paired devices to their file, as they are by then. A write
    /// that failed is tried again on a worker until it goes through, or is
    /// refused.
    fn keep_devices(&self) -> Reply {
        let saving = lock(&self.saving);
        let mut file = lock(&self.devices_file);
        let saved = file.save(&saving, &self.devices.list());
        if matches!(saved, Err(WriteError::Io(_))) && !file.retrying {
            let app = self.app.clone();
            let worker = std::thread::Builder::new().name("lantern-devices-retry".into());
            let started = worker.spawn(move || {
                loop {
                    std::thread::sleep(DEVICES_RETRY);
                    if !state(&app).retry_devices() {
                        break;
                    }
                }
            });
            file.retrying = started.is_ok();
        }
        Ok(saved?)
    }

    /// Writes the paired devices again if their file is behind them. Returns
    /// whether that failed and may yet go through: the worker then goes on, and
    /// otherwise ends. That is settled under the lock, so no failed write is
    /// missed.
    pub fn retry_devices(&self) -> bool {
        let saving = lock(&self.saving);
        let mut file = lock(&self.devices_file);
        let saved = file.catch_up(&saving, &self.devices.list());
        file.retrying = matches!(saved, Err(WriteError::Io(_)));
        if let Err(err) = saved {
            log(format!("remote: {}", String::from(err)));
        }
        file.retrying
    }

    /// Replaces the pairing code. The phones already paired stay so.
    pub fn renew_remote_code(&self) {
        self.devices.renew_code();
    }

    /// Removes a paired phone: it is let go at once, and refused from then on.
    pub fn remove_remote_device(&self, id: &str) -> Reply {
        let removed = {
            let setup = lock(&self.setup);
            let remote = setup.remote.as_ref().ok_or("the phone remote is off")?;
            remote.server.remove(id)
        };
        let Some(device) = removed else {
            return Ok(());
        };
        self.keep_devices().map_err(|err| {
            let name = device.name;
            format!("{name} is removed, but may be back when Lantern restarts: {err}")
        })
    }

    /// Gives a paired phone another role, which holds from its next press on.
    pub fn set_remote_device_role(&self, id: &str, role: Role) -> Reply {
        let found = {
            let setup = lock(&self.setup);
            let remote = setup.remote.as_ref().ok_or("the phone remote is off")?;
            remote.server.set_role(id, role)
        };
        if !found {
            return Err("that phone isn't paired any more".to_string());
        }
        self.keep_devices().map_err(|err| {
            format!(
                "The phone's role is changed, but may be the old one when Lantern restarts: {err}"
            )
        })
    }

    /// What a phone of this role asked for, as if pressed here. A clicker is
    /// told what was refused; an owner's page shows what there is now.
    fn phone(&self, role: &Role, command: lantern_remote::Command) -> Reply {
        use lantern_remote::Command as C;
        log(format!("remote: {command:?}"));
        let engine = &self.engine;
        // Held through the press, as every press holds it.
        let in_show = || {
            let op = lock(&self.operator);
            op.in_show().map(|()| op)
        };
        let section = match role {
            Role::Owner => None,
            Role::Clicker { section } => section.as_deref(),
        };
        let done = match command {
            C::Next => lock(&self.operator).step(engine, section, true),
            C::Prev => lock(&self.operator).step(engine, section, false),
            C::PlayPause => in_show().map(|_op| {
                engine.toggle_playback();
            }),
            C::Blackout => lock(&self.operator).toggle_cover(engine),
            C::Clear => in_show().map(|_op| engine.clear()),
            C::Resume => in_show().map(drop).and_then(|()| self.return_to_plan()),
            C::Go { step } => lock(&self.operator).go_to(engine, StepId::from_raw(step)),
            C::Search { text, enter } => {
                self.phone_search(text, enter);
                Ok(())
            }
            C::Show { id } => self.play_now(&id),
            C::LineUp { id } => self.cue_resource(&id),
            C::Add { id } => self.resolve(&id).and_then(|r| {
                let made = engine.add_resource(None, &r);
                made.map_err(|err| err.to_string())?;
                self.save_plan();
                Ok(())
            }),
        };
        if let Err(err) = &done {
            log(format!("remote: {err}"));
        }
        match role {
            Role::Owner => Ok(()),
            Role::Clicker { .. } => done,
        }
    }

    /// The phone's search: what it found goes in the phone's snapshot.
    fn phone_search(&self, text: String, enter: bool) {
        if text.trim().is_empty() {
            self.phone_seq.fetch_add(1, Ordering::SeqCst);
            *lock(&self.phone_search) = None;
            return;
        }
        let waiting = waits_for_enter(&self.engine.searcher().parse(&text).scope, enter);
        self.run_search(
            text,
            enter,
            |s| &s.phone_seq,
            move |s, response| {
                *lock(&s.phone_search) = Some(snapshot::phone_found(response, waiting));
                s.refresh();
            },
        );
    }
}

/// Whether a search waits for Enter: its bang names sources asked only
/// on request.
fn waits_for_enter(scope: &Scope, enter: bool) -> bool {
    matches!(scope, Scope::Bang(bang) if bang.on_request) && !enter
}

fn mark(groups: &mut [SearchGroup], source: &str, error: Option<String>) {
    if let Some(group) = groups.iter_mut().find(|g| g.source_id == source) {
        group.busy = false;
        group.error = error;
    }
}

fn found(ok: bool, what: &str) -> Reply {
    ok.then_some(()).ok_or_else(|| format!("no such {what}"))
}

/// The most files [`AppState::list_folder_files`] lists.
const FOLDER_FILES: usize = 200;

/// The most tracks [`AppState::list_audio_files`] lists.
const AUDIO_FILES: usize = 100;

/// How [`AppState::set_section`] sets a section.
#[derive(Debug, Clone, Default)]
pub struct SectionSettings {
    pub auto: bool,
    pub looping: bool,
    pub shuffle: bool,
    pub loop_count: Option<u32>,
    pub title: Option<String>,
    pub planned_ms: Option<u64>,
}

fn text_source() -> Reply<TextSource> {
    SourceId::new("text")
        .map(TextSource::new)
        .map_err(|err| err.to_string())
}

/// `resource` laid out as `layout`: centered is kept as no layout at all.
fn laid_out(mut resource: Resource, layout: TextLayout) -> Resource {
    match layout {
        TextLayout::Centered => {
            resource.meta.remove(TextLayout::META);
        }
        layout => {
            resource
                .meta
                .insert(TextLayout::META.to_string(), layout.name().to_string());
        }
    }
    resource
}

/// The clock `dto` asks for, with its heading if it has one.
fn clock_resource(dto: &ClockDto) -> Reply<Resource> {
    let clock = match dto.mode {
        ClockMode::Now => Clock::Now,
        ClockMode::Up => Clock::Up,
        ClockMode::Down => match dto.seconds {
            Some(seconds @ 1..) => Clock::Down(Duration::from_secs(seconds)),
            _ => return Err("a countdown needs a length".into()),
        },
        ClockMode::Until => match dto.minutes_of_day {
            Some(minutes @ 0..1440) => Clock::Until(Duration::from_secs(minutes * 60)),
            _ => return Err("a countdown to a time needs a time of day".into()),
        },
    };
    let source = SourceId::new("clock")
        .map(ClockSource::new)
        .map_err(|err| err.to_string())?;
    let resource = source.resource(clock);
    Ok(match dto.heading.as_deref().map(str::trim) {
        Some(heading) if !heading.is_empty() => {
            resource.with_meta(snapshot::HEADING, heading.to_string())
        }
        _ => resource,
    })
}

/// The last step of the section `step` is in, or of the plan before the
/// first section: where a sound that keeps playing from `step` stops.
/// `None` when `step` is that last step.
fn section_end(plan: &Plan, step: StepId) -> Option<StepId> {
    let at = plan.position(step)?;
    let end = plan.steps()[at + 1..]
        .iter()
        .take_while(|s| !s.is_section())
        .last()?;
    Some(end.id)
}

fn colour(text: &str) -> Reply<Rgb> {
    text.parse()
}

/// Changes a section's or a step's `change` as `patch` says.
fn patch_change(
    change: &mut LookChange,
    patch: &LookPatch,
    image: &dyn Fn(&str) -> PathBuf,
) -> Reply {
    if let Some(background) = &patch.background {
        change.background = background.as_deref().map(colour).transpose()?;
    }
    if let Some(text) = &patch.text {
        change.text = text.as_deref().map(colour).transpose()?;
    }
    if let Some(path) = &patch.image {
        change.image = path.as_deref().filter(|p| !p.trim().is_empty()).map(image);
    }
    if let Some(no_image) = patch.no_image {
        change.no_image = no_image;
    }
    if let Some(dim) = patch.dim {
        change.dim = dim.map(|dim| dim.min(100));
    }
    if let Some(font) = &patch.font {
        change.font = font.clone().filter(|f| !f.trim().is_empty());
    }
    if let Some(max) = patch.max_size {
        change.max_size = max.map(|max| max.max(1));
    }
    Ok(())
}

/// Changes the plan's whole `look` as `patch` says: a field cleared takes
/// `usual`'s again.
fn patch_plan_look(
    look: &mut Look,
    usual: &Look,
    patch: &LookPatch,
    image: &dyn Fn(&str) -> PathBuf,
) -> Reply {
    if let Some(background) = &patch.background {
        look.background = background.as_deref().map_or(Ok(usual.background), colour)?;
    }
    if let Some(text) = &patch.text {
        look.text = text.as_deref().map_or(Ok(usual.text), colour)?;
    }
    if let Some(path) = &patch.image {
        look.image = match path.as_deref().filter(|p| !p.trim().is_empty()) {
            Some(path) => Some(image(path)),
            None => usual.image.clone(),
        };
    }
    if patch.no_image == Some(true) {
        look.image = None;
    }
    if let Some(dim) = patch.dim {
        look.dim = dim.map_or(usual.dim, |dim| dim.min(100));
    }
    if let Some(font) = &patch.font {
        look.font = match font.as_deref().filter(|f| !f.trim().is_empty()) {
            Some(font) => Some(font.to_string()),
            None => usual.font.clone(),
        };
    }
    if let Some(max) = patch.max_size {
        look.max_size = max.map_or(usual.max_size, |max| max.max(1));
    }
    Ok(())
}

/// What the show running did to its copy of the plan that no plan file
/// has, and where it is found once the show ends. `None` with nothing.
fn unkept(engine: &Engine, home: Option<&Path>) -> Option<String> {
    let show = engine.show();
    if !show.has_unanswered_changes() {
        return None;
    }
    let what = match show.grows() {
        true if show.kept_into().is_some() => "What was shown since it was kept isn't in the plan",
        true => "What was shown isn't kept as a plan",
        false => "The changes made during the show aren't in the plan",
    };
    Some(match engine.show_file() {
        Some(file) => {
            let file = home.map_or_else(|| file.clone(), |home| crate::config::tilde(&file, home));
            format!("{what}. It's all in the show's log: {}", file.display())
        }
        None => format!("{what}, and the show's log couldn't be written"),
    })
}

fn step_resource(step: &Step) -> Option<&Resource> {
    match &step.action {
        Action::Show { resource } => Some(resource),
        _ => None,
    }
}

/// The plan row of the `k`th step the dashboard lists (sections aren't
/// listed), among the rows left without `moving`; past the last, the end.
fn row_of(plan: &Plan, moving: Option<StepId>, k: usize) -> usize {
    let rows: Vec<&Step> = plan
        .steps()
        .iter()
        .filter(|s| Some(s.id) != moving)
        .collect();
    rows.iter()
        .enumerate()
        .filter(|(_, s)| !s.is_section())
        .nth(k)
        .map_or(rows.len(), |(row, _)| row)
}

fn read_colors(config: &Config) -> Option<MatugenColors> {
    let path = config.colors.as_ref()?;
    let json = std::fs::read_to_string(path)
        .inspect_err(|err| log(format!("colors: {}: {err}", path.display())))
        .ok()?;
    parse_matugen(&json)
}

/// Opens the plan at `path` in `engine`, if it can be read.
fn open_into(engine: &Engine, path: &Path) -> Option<PlanFile> {
    let (file, plan) = PlanFile::open(path).ok()?;
    engine.load_plan(plan);
    Some(file)
}

/// Takes up the service a crash cut short, with the plan it ran open for
/// once it ends. With none, or one that can't be taken up, the plan used
/// last is opened ([`newest_plan`]). Says what couldn't be taken up or read.
fn take_up(engine: &Engine, plans: &Path) -> (Operator, Vec<String>) {
    let mut operator = Operator::default();
    let found = engine.unfinished_show();
    let skipped = found.skipped.iter();
    let mut problems: Vec<String> = skipped
        .map(|why| format!("this may be the last show, but can't be read: {why}"))
        .collect();
    problems.iter().for_each(log);
    let resumed = found.show.map_err(EngineError::from).and_then(|show| {
        show.map(|show| Ok((engine.resume_show(show.id())?, show)))
            .transpose()
    });
    match resumed {
        Ok(Some((report, show))) => {
            let id = show.id();
            for BadLine { line, why } in &report.bad {
                log(format!("show {id}: line {line} passed over: {why}"));
            }
            if report.torn {
                log(format!("show {id}: last line passed over: it is cut off"));
            }
            operator.mode = Mode::Show;
            let file = show
                .kept_into()
                .or_else(|| show.plan_ref()?.path.as_deref());
            operator.plan_file = file.and_then(|file| open_into(engine, file));
            return (operator, problems);
        }
        Ok(None) => {}
        Err(err) => {
            let refused = format!("a show cut short can't be picked up: {err}");
            log(&refused);
            problems.push(refused);
        }
    }
    operator.plan_file =
        newest_plan(plans, found.empty.as_ref()).and_then(|file| open_into(engine, &file));
    (operator, problems)
}

/// The plan file used last, but not a template: changed last, or run by
/// `empty`, a show nothing was done in, which used it as it started.
fn newest_plan(dir: &Path, empty: Option<&Show>) -> Option<PathBuf> {
    let ran = empty.and_then(|show| Some((show.started(), show.plan_ref()?.path.clone()?)));
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "json").then_some(())?;
            let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
            Some((modified, path))
        })
        .chain(ran)
        .filter(|(_, path)| Plan::load(path).is_ok_and(|plan| !plan.template))
        .max()
        .map(|(_, path)| path)
}

fn epoch_ms(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lantern_engine::{Fade, FadeTime, Kind, Location, ResourceId};

    fn item(n: u32) -> Arc<Resource> {
        let source = SourceId::new("test").unwrap();
        Arc::new(Resource::new(
            ResourceId::new(&source, &n.to_string()),
            format!("Song {n}"),
            Kind::Image,
            Location::Url(format!("https://example.org/{n}")),
        ))
    }

    /// A show of a section's heading and three songs, the first on air.
    fn running() -> (Engine, Operator, StepId, [StepId; 3]) {
        let engine = Engine::new();
        let mut plan = Plan::new("t");
        let heading = plan.section("Music", None);
        let steps = [1, 2, 3].map(|n| plan.show((*item(n)).clone()));
        engine.load_plan(plan);
        engine.start_show(None).unwrap();
        let mut op = showing();
        op.take(&engine).unwrap();
        (engine, op, heading, steps)
    }

    fn showing() -> Operator {
        Operator {
            mode: Mode::Show,
            ..Operator::default()
        }
    }

    fn made(title: &str, kind: Kind, location: Location) -> Resource {
        let source = SourceId::new("test").unwrap();
        Resource::new(ResourceId::new(&source, title), title, kind, location)
    }

    fn sound(title: &str) -> StepSound {
        StepSound::new(made(title, Kind::Audio, Location::File(title.into())))
    }

    /// A section whose steps go on by themselves.
    fn auto(loop_mode: SectionLoop) -> Action {
        Action::Section {
            budget: None,
            auto_advance: true,
            loop_mode,
            shuffle: false,
        }
    }

    fn payload(op: &Operator, engine: &Engine) -> StagePayload {
        op.payload(engine, &engine.stage(), None, None, [0; 2])
    }

    #[test]
    fn a_changed_push_gets_a_higher_number_and_an_unchanged_one_is_not_sent() {
        let (engine, mut op, ..) = running();
        let mut sent = LastSent::default();
        assert!(sent.update(&payload(&op, &engine)));
        assert!(!sent.update(&payload(&op, &engine)), "nothing changed");
        assert_eq!(sent.seq, 1);
        op.set_cover(&engine, true).unwrap();
        assert!(sent.update(&payload(&op, &engine)));
        assert_eq!(sent.seq, 2);
        let push = Push::new(sent.seq, payload(&op, &engine));
        let wire = serde_json::to_value(push).unwrap();
        assert_eq!(wire["seq"], 2);
        assert_eq!(wire["covered"], true, "beside the number");
    }

    fn on_air(engine: &Engine) -> Option<String> {
        engine.stage().program.map(|p| p.resource.title.clone())
    }

    /// The step the preview shows, and Take goes to.
    fn coming(op: &Operator, engine: &Engine) -> Option<StepId> {
        let up = op.up(engine, &engine.stage());
        up.step(&engine.plan()).map(|step| step.id)
    }

    #[test]
    fn picking_the_live_or_picked_step_again_lets_go_and_a_heading_is_no_pick() {
        let (engine, mut op, heading, [a, b, c]) = running();
        assert_eq!(on_air(&engine).as_deref(), Some("Song 1"));
        op.cue_step(&engine, c).unwrap();
        op.cue_step(&engine, heading).unwrap();
        assert_eq!(coming(&op, &engine), Some(c), "a heading changes nothing");
        op.cue_step(&engine, c).unwrap();
        assert_eq!(
            coming(&op, &engine),
            Some(b),
            "picked twice: the plan's next"
        );
        assert!(engine.stage().preview.is_none());
        op.cue_step(&engine, c).unwrap();
        op.cue_step(&engine, a).unwrap();
        assert_eq!(
            coming(&op, &engine),
            Some(b),
            "the live step: the plan's next"
        );
        op.take(&engine).unwrap();
        assert_eq!(on_air(&engine).as_deref(), Some("Song 2"));
    }

    #[test]
    fn a_step_with_nothing_to_preview_is_still_there_to_take() {
        let (engine, mut op) = (Engine::new(), showing());
        let mut plan = Plan::new("t");
        let song = plan.show((*item(1)).clone());
        plan.get_mut(song).unwrap().label = "Psalm".into();
        let slot = plan.live("Requests", None);
        let blank = plan.push("Prayer", Action::Blank);
        engine.load_plan(plan);
        engine.start_show(None).unwrap();
        let up_next = |op: &Operator| {
            let stage = engine.stage();
            let up = op.up(&engine, &stage).up_next(&engine.plan(), &stage)?;
            Some((up.title, up.step_id, up.queued))
        };
        let step = |title: &str, id: StepId| Some((title.to_string(), Some(id.get()), false));
        assert_eq!(up_next(&op), step("Psalm", song), "by its new name");
        op.queue.add(item(9));
        assert_eq!(up_next(&op), Some(("Song 9".into(), None, true)));
        engine.preview(item(8));
        assert_eq!(up_next(&op), Some(("Song 8".into(), None, false)), "lined");
        op.queue.take();
        op.cue_step(&engine, slot).unwrap();
        assert!(engine.stage().preview.is_none());
        assert_eq!(up_next(&op), step("Requests", slot), "picked");
        op.take(&engine).unwrap();
        assert_eq!(engine.current_step().map(|step| step.id), Some(slot));
        assert_eq!(up_next(&op), step("Prayer", blank), "the plan's next");
        op.take(&engine).unwrap();
        assert_eq!(up_next(&op), None, "the plan's end");
    }

    #[test]
    fn a_document_that_cant_be_read_says_so_and_is_tried_once_until_it_changes() {
        let name = format!("lantern-unreadable-{}.pdf", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, b"not a pdf").unwrap();
        let next = made("Notes", Kind::Document, Location::File(path.clone()));
        let page = |rendering: &Rendering| {
            let failed = rendering.failure(&path);
            let scene = snapshot::upcoming(&next, None, false, &Look::default(), failed, &|_| None)
                .unwrap();
            scene.page
        };
        let mut rendering = Rendering::default();
        assert!(rendering.begin(&path, false));
        assert!(!rendering.begin(&path, true), "under way");
        assert_eq!(page(&rendering).as_deref(), Some("1 / …"));
        rendering.end(&path, Some("couldn't read it".into()));
        assert_eq!(page(&rendering), None, "failed, not being counted");
        assert!(!rendering.begin(&path, false), "still only coming up");
        assert!(rendering.begin(&path, true), "put on: once more");
        rendering.end(&path, Some("couldn't read it".into()));
        std::fs::write(&path, b"a longer file").unwrap();
        assert!(rendering.begin(&path, false), "it changed");
        rendering.end(&path, Some("couldn't read it".into()));
        std::fs::remove_file(&path).unwrap();
        assert!(rendering.begin(&path, false), "it went");
        rendering.end(&path, Some("it is missing".into()));
        assert!(!rendering.begin(&path, false), "still gone");
    }

    #[test]
    fn a_queued_thing_is_on_air_and_take_after_it_goes_on_with_the_plan_uncovered() {
        let (engine, mut op, _, [_, b, _]) = running();
        let state = |op: &Operator| op.show_state(&engine, &engine.stage(), true);
        op.queue.add(item(9));
        op.take(&engine).unwrap();
        assert_eq!(on_air(&engine).as_deref(), Some("Song 9"));
        assert_eq!(state(&op), ShowState::OnAir);
        if let Some(black) = op.cover.set(CoverScope::Both, true) {
            engine.set_blackout(black);
        }
        assert_eq!(state(&op), ShowState::Covered);
        op.take(&engine).unwrap();
        assert_eq!(engine.current_step().map(|s| s.id), Some(b));
        assert_eq!(on_air(&engine).as_deref(), Some("Song 2"));
        assert_eq!(
            state(&op),
            ShowState::OnAir,
            "taken out from under the cover"
        );
    }

    #[test]
    fn ending_the_show_empties_the_stage_and_lets_go_of_what_it_picked_and_queued() {
        let (engine, mut op, _, [_, _, c]) = running();
        op.cue_step(&engine, c).unwrap();
        op.queue.add(item(9));
        engine.set_blackout(true);
        assert_eq!(op.end_show(&engine, None), None);
        assert_eq!(op.cued_step, None);
        assert!(op.queue.front().is_none() && engine.stage().preview.is_none());
        assert_eq!(on_air(&engine), None, "the projector is emptied");
        assert!(!engine.stage().blackout);
        assert_eq!(
            op.show_state(&engine, &engine.stage(), true),
            ShowState::Ready
        );
    }

    #[test]
    fn ending_a_show_says_when_its_changes_are_in_no_plan_and_where_they_are() {
        let (engine, _, _, [_, b, _]) = running();
        assert_eq!(unkept(&engine, None), None, "a plan played as it was made");
        let remove = PlanCommand::RemoveSteps { ids: vec![b] };
        engine.apply_command(remove).unwrap();
        let said = unkept(&engine, None).unwrap();
        assert!(said.contains("couldn't be written"), "no store: {said}");

        let dir = std::env::temp_dir().join(format!("lantern-unkept-{}", std::process::id()));
        engine.keep_shows(ShowStore::new(&dir));
        engine.start_show_without_plan().unwrap();
        assert_eq!(unkept(&engine, None), None, "nothing shown yet");
        engine.show_now(item(9));
        let file = engine.show_file().unwrap();
        let said = unkept(&engine, None).unwrap();
        assert!(said.contains(&file.display().to_string()), "{said}");
        engine.end_show();
        assert_eq!(unkept(&engine, None), None, "no show runs");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn titles(queue: &Queue) -> Vec<String> {
        queue
            .items(&resource_ref)
            .into_iter()
            .map(|i| i.resource.title)
            .collect()
    }

    #[test]
    fn the_queue_plays_in_order_and_puts_back_one_removal_until_a_take() {
        let mut queue = Queue::default();
        let keys: Vec<u64> = (1..=3).map(|n| queue.add(item(n))).collect();
        assert!(queue.move_to(keys[2], 0));
        assert_eq!(titles(&queue), ["Song 3", "Song 1", "Song 2"]);
        assert!(queue.remove(keys[0]));
        assert_eq!(queue.put_back().as_deref(), Some("Song 1"));
        assert_eq!(titles(&queue), ["Song 3", "Song 1", "Song 2"]);
        assert!(queue.remove(keys[1]));
        assert_eq!(
            queue.take().map(|r| r.title.clone()).as_deref(),
            Some("Song 3")
        );
        assert_eq!(queue.put_back(), None, "a take ends the undo");
        assert!(!queue.remove(keys[1]), "gone already");
        assert_eq!(titles(&queue), ["Song 1"]);
    }

    #[test]
    fn covering_by_scope_blacks_out_the_picture_or_silences_the_sound() {
        let quick = |cover_scope| ShowQuickSettings {
            cover_scope,
            ..ShowQuickSettings::default()
        };
        // (scope, blackout it asks for, picture hidden and muted with that blackout)
        let cases = [
            (CoverScope::Both, Some(true), true, true),
            (CoverScope::Visual, Some(true), true, false),
            (CoverScope::Audio, None, false, true),
        ];
        for (scope, asks, hidden, muted) in cases {
            let mut cover = Cover::default();
            let black = cover.set(scope, true);
            assert_eq!(black, asks, "{scope:?}");
            let blackout = black.unwrap_or(false);
            assert!(cover.covered(scope, blackout), "{scope:?}");
            assert_eq!(cover.hides(scope, blackout), hidden, "{scope:?}");
            assert_eq!(cover.muted(&quick(scope), blackout), muted, "{scope:?}");
            assert_eq!(cover.set(scope, false), asks.map(|_| false));
            assert!(!cover.covered(scope, false) && !cover.muted(&quick(scope), false));
        }
    }

    #[test]
    fn a_listed_step_index_is_its_plan_row_past_the_sections() {
        let mut plan = Plan::new("t");
        let a = plan.push("a", Action::Blank);
        plan.section("Music", None);
        plan.push("b", Action::Blank);
        assert_eq!(row_of(&plan, None, 0), 0);
        assert_eq!(row_of(&plan, None, 1), 2);
        assert_eq!(row_of(&plan, None, 2), 3, "past the last: the end");
        assert_eq!(row_of(&plan, Some(a), 0), 1, "without the one moving");
    }

    #[test]
    fn known_cache_evicts_oldest_entries_at_cap() {
        let mut known = Known::default();
        for n in 0..=(KNOWN_CAP as u32) {
            known.insert(item(n));
        }
        assert_eq!(known.map.len(), KNOWN_CAP);
        assert!(known.get("test:0").is_none(), "oldest entry evicted");
        assert!(known.get(&format!("test:{KNOWN_CAP}")).is_some());
    }

    #[test]
    fn plan_mode_ends_the_show_so_an_edit_there_is_the_plans_own() {
        let (engine, mut op, _, [_, b, c]) = running();
        let remove = |id| engine.apply_command(PlanCommand::RemoveSteps { ids: vec![id] });
        remove(b).unwrap();
        let left = op.set_mode(&engine, Mode::Plan, None).unwrap();
        assert!(left.is_some_and(|said| said.contains("aren't in the plan")));
        assert!(op.mode == Mode::Plan && engine.show_id().is_none());
        assert!(!engine.plan_is_dirty(), "the show's edit was its copy's");
        remove(c).unwrap();
        assert!(engine.plan_is_dirty(), "an edit to save");
    }

    #[test]
    fn a_plan_opens_over_a_show_without_one_but_never_over_a_running_one() {
        let engine = Engine::new();
        let mut op = showing();
        op.overlays.banner.enabled = true;
        engine.start_show_without_plan().unwrap();
        engine.show_now(item(9));
        let plan = |title: &str, steps: u32| {
            let mut plan = Plan::new(title);
            for n in 0..steps {
                plan.show((*item(n)).clone());
            }
            plan
        };
        let mut open = |plan| load_plan_into(&engine, &mut op, plan, "p.json".into(), None);
        let left = open(plan("New", 0)).unwrap();
        assert!(left.is_some(), "what was shown is in no plan");
        assert!(engine.show_id().is_some(), "Show always runs a show");
        assert_eq!(open(plan("Sunday", 2)), Ok(None));
        assert!(engine.runs_a_plan());
        assert!(open(plan("Other", 1)).is_err());
        assert_eq!(engine.read_prepared(|p| p.title.clone()), "Sunday");
        assert_eq!(op.overlays.banner, BannerOverlay::default(), "its alert");
    }

    fn open_at(op: &Mutex<Operator>) -> Option<PathBuf> {
        let op = lock(op);
        op.plan_file.as_ref().map(|file| file.path().to_path_buf())
    }

    #[test]
    fn a_show_kept_as_a_plan_goes_on_and_kept_again_is_the_same_file() {
        let dir = std::env::temp_dir().join(format!("lantern-keep-{}", std::process::id()));
        let engine = Engine::new();
        let op = Mutex::new(showing());
        let keep = || {
            keep_show(&engine, &op, "Vigil", |file, plan| {
                PlanFile::keep(&Saving::default(), &dir, file, plan).map(|(file, _)| file)
            })
        };
        assert!(keep().is_err(), "no show runs");
        engine.start_show_without_plan().unwrap();
        assert!(keep().is_err(), "nothing shown yet");
        let show = engine.show_id();
        engine.show_now(item(1));
        engine.show_now(item(2));
        keep().unwrap();
        let file = open_at(&op).unwrap();
        let steps = || Plan::load(&file).unwrap().steps().len();
        assert_eq!(steps(), 2);
        assert_eq!(engine.show_id(), show, "the same show");
        assert_eq!(on_air(&engine).as_deref(), Some("Song 2"));
        assert_eq!(unkept(&engine, None), None);
        engine.show_now(item(3));
        assert!(unkept(&engine, None).is_some_and(|said| said.contains("since it was kept")));
        keep().unwrap();
        assert_eq!(open_at(&op).as_ref(), Some(&file));
        assert_eq!(steps(), 3);
        // Written outside Lantern since: that stays, and the plan goes beside it.
        std::fs::write(&file, "theirs").unwrap();
        keep().unwrap();
        assert_eq!(open_at(&op), Some(dir.join("vigil-2.json")));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "theirs");
        engine.end_show();
        assert_eq!(
            engine.read_plan(|p| (p.title.clone(), p.steps().len())),
            ("Vigil".to_string(), 3)
        );
        engine.start_show(None).unwrap();
        assert!(keep().is_err(), "it runs a plan");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_show_is_kept_with_the_operator_free_and_with_what_it_grew_meanwhile() {
        let dir = std::env::temp_dir().join(format!("lantern-grew-{}", std::process::id()));
        let engine = Engine::new();
        let op = Mutex::new(showing());
        engine.start_show_without_plan().unwrap();
        engine.show_now(item(1));
        // Keeps the show, doing `meanwhile` as its first save begins.
        let keep = |meanwhile: &dyn Fn()| {
            let mut first = true;
            keep_show(&engine, &op, "Vigil", |file, plan| {
                assert!(op.try_lock().is_ok(), "the phone would wait for the disk");
                if std::mem::take(&mut first) {
                    meanwhile();
                }
                PlanFile::keep(&Saving::default(), &dir, file, plan).map(|(file, _)| file)
            })
        };
        keep(&|| engine.show_now(item(2))).unwrap();
        let file = dir.join("vigil.json");
        assert_eq!(open_at(&op).as_ref(), Some(&file));
        assert_eq!(Plan::load(&file).unwrap().steps().len(), 2);
        assert_eq!(unkept(&engine, None), None);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "one file");

        let other = || {
            let op = &mut lock(&op);
            load_plan_into(&engine, op, Plan::new("Other"), "o.json".into(), None).unwrap();
        };
        assert!(keep(&other).is_err());
        assert_eq!(lock(&op).plan_file, Some("o.json".into()));
        assert_eq!(engine.read_prepared(|p| p.title.clone()), "Other");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The log can't hold a path that isn't Unicode, so its answer fails
    /// after the file is written.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_show_kept_whose_log_refuses_it_is_kept_again_in_the_same_file() {
        use std::os::unix::ffi::OsStringExt;
        let name = format!("lantern-keep-{}-", std::process::id()).into_bytes();
        let name = std::ffi::OsString::from_vec([name, vec![0xff]].concat());
        let dir = std::env::temp_dir().join(name);
        let engine = Engine::new();
        engine.start_show_without_plan().unwrap();
        engine.show_now(item(1));
        let op = Mutex::new(showing());
        for _ in 0..2 {
            let kept = keep_show(&engine, &op, "Vigil", |file, plan| {
                PlanFile::keep(&Saving::default(), &dir, file, plan).map(|(file, _)| file)
            });
            assert!(kept.is_err());
            assert_eq!(open_at(&op), Some(dir.join("vigil.json")));
        }
        let open = engine.read_prepared(Plan::clone);
        assert_eq!(open, Plan::load(dir.join("vigil.json")).unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn next_turns_every_slide_then_takes_the_cued_step_then_the_queue() {
        let (engine, mut op, _, [_, _, c]) = running();
        let hymn = made("Hymn", Kind::Text, Location::Inline("one\n\ntwo".into()));
        op.play_now(&engine, Arc::new(hymn)).unwrap();
        op.cue_step(&engine, c).unwrap();
        op.queue.add(item(9));
        let mut next = || {
            op.next(&engine).unwrap();
            let on = engine.stage().program.unwrap();
            format!("{} {}", on.resource.title, on.frame())
        };
        let seen = [next(), next(), next()];
        assert_eq!(seen, ["Hymn 1", "Song 3 0", "Song 9 0"]);

        let notes = made("Notes", Kind::Document, Location::File("notes.pdf".into()));
        op.play_now(&engine, Arc::new(notes)).unwrap();
        op.set_cover(&engine, true).unwrap();
        for (frame, what) in [(0, "lifts the cover"), (1, "a page not counted yet")] {
            op.next(&engine).unwrap();
            let stage = engine.stage();
            assert!(!stage.blackout);
            assert_eq!(stage.program.unwrap().frame(), frame, "{what}");
        }
    }

    /// A reading, then Music (a hymn of two slides, a song) and Sermon (a note).
    #[test]
    fn a_phone_kept_to_a_section_never_steps_out_of_it() {
        let engine = Engine::new();
        let mut plan = Plan::new("t");
        plan.show((*item(1)).clone());
        let music = plan.section("Music", None);
        let words = Location::Inline("one\n\ntwo".into());
        let hymn = plan.show(made("Hymn", Kind::Text, words));
        let song = plan.show((*item(2)).clone());
        let sermon = plan.section("Sermon", None);
        let note = plan.push("Note", Action::Note);
        engine.load_plan(plan);
        engine.start_show(None).unwrap();
        let mut op = showing();
        op.plan_file = Some("sunday.json".into());
        let at = || (on_air(&engine), engine.stage().program.map(|on| on.frame()));
        // Whether a press, next or back, moved: a refused one changes nothing.
        let press = |op: &mut Operator, plan: &str, heading, next: bool| {
            let (lock, before) = (snapshot::section_lock(plan, heading), at());
            let done = op.step(&engine, lock.as_deref(), next).is_ok();
            assert_eq!(done, before != at(), "{before:?}");
            done
        };
        op.go_to(&engine, hymn).unwrap();
        let walk = [false, true, false, true, true, true, false, false];
        let moved = walk.map(|next| press(&mut op, "sunday", music, next));
        let held = [false, true, true, true, true, false, true, false];
        assert_eq!(moved, held, "held at its first slide and its last");
        for (plan, heading) in [("sunday", sermon), ("easter", music)] {
            assert!(!press(&mut op, plan, heading, true), "{plan} {heading}");
        }
        op.go_to(&engine, note).unwrap();
        assert!(!press(&mut op, "sunday", sermon, true), "the hymn's slides");

        for (pick, moves) in [(note, false), (hymn, true)] {
            op.go_to(&engine, song).unwrap();
            op.cue_step(&engine, pick).unwrap();
            assert_eq!(press(&mut op, "sunday", music, true), moves, "{pick}");
        }
        assert!(press(&mut op, "sunday", music, true), "to its last slide");
        op.queue.add(item(8));
        assert!(!press(&mut op, "sunday", music, true), "what is queued");
        op.play_now(&engine, item(9)).unwrap();
        assert!(!press(&mut op, "sunday", music, false), "a detour");
    }

    #[test]
    fn the_cover_is_one_switch_by_its_scope_and_planning_reaches_no_projector() {
        let (engine, mut op, _, [_, b, _]) = running();
        for (scope, black) in [(CoverScope::Both, true), (CoverScope::Audio, false)] {
            op.quick.cover_scope = scope;
            op.toggle_cover(&engine).unwrap();
            let blackout = engine.stage().blackout;
            assert_eq!(blackout, black, "{scope:?}");
            assert!(op.cover.covered(scope, blackout), "{scope:?}");
            op.toggle_cover(&engine).unwrap();
            assert!(!op.cover.covered(scope, engine.stage().blackout));
        }
        op.mode = Mode::Plan;
        let refused = [
            op.take(&engine),
            op.next(&engine),
            op.prev(&engine),
            op.go_to(&engine, b),
            op.set_cover(&engine, true),
            op.play_now(&engine, item(9)),
        ];
        assert!(refused.iter().all(Result::is_err), "{refused:?}");
        assert_eq!(on_air(&engine).as_deref(), Some("Song 1"));
    }

    #[test]
    fn a_step_goes_on_by_itself_page_by_page_and_round_a_loop_of_one() {
        let engine = Engine::new();
        let mut plan = Plan::new("t");
        plan.push("Before", auto(SectionLoop::Forever));
        let notes = plan.show(made(
            "Notes",
            Kind::Document,
            Location::File("n.pdf".into()),
        ));
        let step = plan.steps().iter().find(|s| s.id == notes).unwrap();
        // No length of its own: its guess, shared among its pages.
        let page = timing::estimate(step, None).length / 3;
        engine.load_plan(plan);
        engine.start_show(None).unwrap();
        let mut op = showing();
        op.take(&engine).unwrap();
        let first = engine.stage().program.unwrap().id;
        let count = std::num::NonZeroUsize::new(3).unwrap();
        engine.report(first, MediaReport::Frames(count));

        let mut now = Instant::now();
        op.set_cover(&engine, true).unwrap();
        for _ in 0..2 {
            assert!(!op.time_up(&engine, &engine.stage(), now), "covered");
            now += page;
        }
        op.set_cover(&engine, false).unwrap();
        let turned = [(); 3].map(|()| {
            assert!(!op.time_up(&engine, &engine.stage(), now));
            now += page;
            assert!(op.time_up(&engine, &engine.stage(), now));
            op.go_on_by_itself(&engine);
            engine.stage().program.unwrap().frame()
        });
        assert_eq!(turned, [1, 2, 0]);
        assert_ne!(engine.stage().program.unwrap().id, first, "round again");
    }

    #[test]
    fn an_auto_step_a_crash_cut_short_waits_to_be_picked_up_then_goes_on() {
        type Ends = fn(&mut Operator, &Engine);
        let pick_up: Ends = |op, engine| op.next(engine).unwrap();
        let cover: Ends = |op, engine| {
            for on in [true, false] {
                op.set_cover(engine, on).unwrap();
                op.drop_reached_cue(engine); // as each refresh does
            }
        };
        for (way, ends_the_wait, seen) in
            [("pick-up", pick_up, Some("Song 1")), ("cover", cover, None)]
        {
            let dir = std::env::temp_dir().join(format!("lantern-pickup-{}", std::process::id()));
            let on_shows = || {
                let engine = Engine::new();
                engine.keep_shows(ShowStore::new(&dir));
                engine
            };
            let mut plan = Plan::new("t");
            plan.push("Before", auto(SectionLoop::Once));
            let [left, _, after] = [1, 2, 3].map(|n| plan.show((*item(n)).clone()));
            let crashed = on_shows();
            crashed.load_plan(plan);
            crashed.start_show(None).unwrap();
            crashed.next();
            drop(crashed);

            let resumed = || {
                let engine = on_shows();
                let show = engine.unfinished_show().show.unwrap().unwrap();
                assert!(engine.resume_show(show.id()).unwrap().is_clean());
                engine
            };
            let engine = resumed();
            let mut op = showing();
            let now = Instant::now();
            let up_after_an_hour = |op: &mut Operator| {
                [now, now + Duration::from_secs(3600)]
                    .map(|at| op.time_up(&engine, &engine.stage(), at))
            };
            assert_eq!(up_after_an_hour(&mut op), [false, false], "not picked up");
            op.cue_step(&engine, left).unwrap();
            assert_eq!(coming(&op, &engine), Some(left), "it isn't on air yet");
            ends_the_wait(&mut op, &engine);
            assert_eq!(on_air(&engine).as_deref(), seen, "{way}: what is on");
            assert!(engine.stage().preview.is_none(), "{way}: not to come");
            assert_eq!(up_after_an_hour(&mut op), [false, true], "{way}: goes on");
            op.go_on_by_itself(&engine);
            assert_eq!(coming(&op, &engine), Some(after), "{way}: not back");

            op.play_now(&engine, item(9)).unwrap();
            drop(engine);
            let (engine, mut op) = (resumed(), showing());
            let left = engine.current_step().unwrap().id;
            op.cue_step(&engine, left).unwrap();
            assert_eq!(coming(&op, &engine), Some(left), "nor after a detour");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn a_service_that_cant_be_taken_up_is_named_and_the_newest_plan_opens() {
        let dir = std::env::temp_dir().join(format!("lantern-refused-{}", std::process::id()));
        let engine = Engine::new();
        engine.keep_shows(ShowStore::new(&dir));
        let id = engine.start_show(None).unwrap();
        engine.show_now(item(1));
        let file = engine.show_file().unwrap();
        let log = std::fs::read_to_string(&file).unwrap();
        let damaged = log.replacen("\"schema_version\":", "\"schema_version\":0,\"was\":", 1);
        std::fs::write(&file, damaged).unwrap();
        let garbled = "99991231-235959-000";
        std::fs::write(dir.join(format!("{garbled}.jsonl")), "garbage").unwrap();
        let plans = dir.join("plans");
        PlanFile::create(&Saving::default(), &plans, &Plan::new("Sunday")).unwrap();

        let engine = Engine::new();
        engine.keep_shows(ShowStore::new(&dir));
        let (op, problems) = take_up(&engine, &plans);
        std::fs::remove_dir_all(&dir).unwrap();
        let [skipped, refused] = &problems[..] else {
            panic!("{problems:?}");
        };
        assert!(skipped.contains(garbled) && refused.contains(id.as_str()));
        assert!(op.mode == Mode::Plan && engine.show_id().is_none());
        assert_eq!(op.plan_file.unwrap().path(), plans.join("sunday.json"));
        assert_eq!(engine.read_prepared(|plan| plan.title.clone()), "Sunday");

        // The dashboard is told, whatever the config and the sources say after.
        let loaded = Config::load(&Dirs::from_env(|_| None));
        let mut setup = Setup::new(loaded, None, Vec::new(), problems.clone());
        setup.source_problems = vec!["a folder is gone".to_string()];
        assert_eq!(setup.problems().1, problems);
        setup.loaded.file.unreadable = Some("not a config".to_string());
        assert_eq!(setup.problems().1, problems);
    }

    #[test]
    fn the_plan_of_a_show_nothing_was_done_in_opens_again_until_another_is_changed() {
        let dir = std::env::temp_dir().join(format!("lantern-empty-{}", std::process::id()));
        let plans = dir.join("plans");
        let file =
            |title: &str| PlanFile::create(&Saving::default(), &plans, &Plan::new(title)).unwrap();
        let (today, other) = (file("Today"), file("Other"));
        let changed = |file: &PlanFile, at: SystemTime| {
            let file = std::fs::File::options().write(true).open(file.path());
            file.unwrap().set_modified(at).unwrap();
        };
        let now = SystemTime::now();
        changed(&today, now - Duration::from_secs(120));
        changed(&other, now - Duration::from_secs(60));
        let on_shows = || {
            let engine = Engine::new();
            engine.keep_shows(ShowStore::new(&dir));
            engine
        };
        let started = on_shows();
        started.start_show(Some(today.path().into())).unwrap();
        drop(started);

        let opened = || {
            let (op, problems) = take_up(&on_shows(), &plans);
            assert!(op.mode == Mode::Plan && problems.is_empty(), "{problems:?}");
            op.plan_file.unwrap().path().to_path_buf()
        };
        let after_the_crash = opened();
        changed(&other, now + Duration::from_secs(60));
        let after_a_change = opened();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(after_the_crash, today.path());
        assert_eq!(after_a_change, other.path());
    }

    #[test]
    fn the_stage_is_told_how_long_what_goes_takes_to_fade() {
        let mut plan = Plan::new("t");
        let welcome = plan.show((*item(1)).clone());
        let hymn = plan.show(made("Hymn", Kind::Video, Location::File("h.mp4".into())));
        let reading = plan.show((*item(2)).clone());
        plan.show((*item(3)).clone());
        plan.get_mut(welcome).unwrap().sound = Some(StepSound {
            until: Some(hymn),
            ..sound("piano.mp3")
        });
        let read = plan.get_mut(reading).unwrap();
        read.sound = Some(sound("strings.mp3"));
        read.fade = Fade {
            fade_in: None,
            fade_out: FadeTime::from_secs(3),
        };
        let engine = Engine::new();
        engine.load_plan(plan);
        let mut companions = CompanionFades::new(engine.subscribe());
        let mut next = || {
            engine.next();
            let fading = snapshot::fade_out(&engine.stage(), ends_apart(&engine));
            let fading = fading.map(|f| (f.duration_ms, f.picture, f.bed));
            (fading, companions.ms())
        };
        assert_eq!(next(), (None, [0, 0]), "the piano starts");
        assert_eq!(next(), (None, [2_000, 0]), "it gives way to the hymn");
        next();
        assert_eq!(next().0, Some((3_000, true, true)), "the reading fades");
        assert_eq!(next(), (None, [0, 0]), "gone on from before it had faded");
    }

    #[test]
    fn a_track_plays_on_lowered_beside_a_videos_music_and_only_the_video_is_silent() {
        let mut plan = Plan::new("t");
        let welcome = plan.show((*item(1)).clone());
        let clip = plan.show(made("Clip", Kind::Video, Location::File("c.mp4".into())));
        plan.get_mut(welcome).unwrap().sound = Some(StepSound {
            until: Some(clip),
            meets: Meets::Under,
            ..sound("piano.mp3")
        });
        let step = plan.get_mut(clip).unwrap();
        step.sound = Some(sound("song.mp3"));
        step.sound_fade = Some(Fade {
            fade_in: FadeTime::from_secs(2),
            fade_out: None,
        });
        let engine = Engine::new();
        engine.load_plan(plan);
        engine.start_show(None).unwrap();
        let mut op = showing();

        op.take(&engine).unwrap();
        let before = payload(&op, &engine);
        assert!(before.bed.is_none());
        op.take(&engine).unwrap();
        let on = payload(&op, &engine);
        assert_eq!((on.muted, on.program_muted), (false, true));
        assert_eq!(on.bed.map(|b| (b.volume, b.fade_in_ms)), Some((1.0, 2_000)));
        let [was, now] = [before.track, on.track].map(Option::unwrap);
        assert_eq!(now.scene_id, was.scene_id, "it isn't started again");
        assert!(now.volume < was.volume);
    }

    #[test]
    fn an_auto_step_goes_on_as_its_music_ends_and_slides_left_have_their_time() {
        let mut plan = Plan::new("t");
        plan.push("Before", auto(SectionLoop::Once));
        let still = plan.show((*item(1)).clone());
        let words = Location::Inline("one\n\ntwo".into());
        let hymn = plan.show(made("Hymn", Kind::Text, words));
        for step in [still, hymn] {
            plan.get_mut(step).unwrap().sound = Some(sound("song.mp3"));
        }
        plan.get_mut(hymn).unwrap().estimate = Some(Duration::from_secs(20));
        let engine = Engine::new();
        engine.load_plan(plan);
        engine.start_show(None).unwrap();
        let mut op = showing();
        op.take(&engine).unwrap();

        let now = Instant::now();
        let hour = Duration::from_secs(3600);
        let up_after = |op: &mut Operator, time: Duration| {
            [now, now + time].map(|at| op.time_up(&engine, &engine.stage(), at))
        };
        let end_music = |op: &Operator| {
            let bed = payload(op, &engine).bed.unwrap();
            let id = snapshot::scene_id(bed.scene_id).unwrap();
            assert!(engine.report(id, MediaReport::Ended));
        };
        assert_eq!(up_after(&mut op, hour), [false, false], "its music plays");
        end_music(&op);
        assert_eq!(on_air(&engine).as_deref(), Some("Hymn"));
        end_music(&op);
        assert_eq!(engine.stage().program.unwrap().frame(), 1);
        assert!(payload(&op, &engine).bed.is_none(), "over");
        let slide = Duration::from_secs(10);
        assert_eq!(up_after(&mut op, slide), [false, true]);
    }

    #[test]
    fn a_step_that_goes_on_by_itself_takes_the_queue_once_its_slides_are_through() {
        for by_music in [false, true] {
            let mut plan = Plan::new("t");
            plan.push("Before", auto(SectionLoop::Once));
            let words = if by_music { "one" } else { "one\n\ntwo" };
            let hymn = plan.show(made("Hymn", Kind::Text, Location::Inline(words.into())));
            plan.show((*item(1)).clone());
            plan.get_mut(hymn).unwrap().sound = by_music.then(|| sound("song.mp3"));
            let engine = Engine::new();
            engine.load_plan(plan);
            engine.start_show(None).unwrap();
            let mut op = showing();
            op.take(&engine).unwrap();
            op.queue.add(item(8));
            op.queue.add(item(9));

            if by_music {
                let (music, _) = engine.plays_apart().unwrap();
                op.report(&engine, music, MediaReport::Ended);
            } else {
                op.go_on_by_itself(&engine);
                assert_eq!(on_air(&engine).as_deref(), Some("Hymn"), "slide 2 first");
                op.go_on_by_itself(&engine);
            }
            assert_eq!(on_air(&engine).as_deref(), Some("Song 8"));
            assert_eq!(titles(&op.queue), ["Song 9"], "out of the queue, once");
            let state = op.show_state(&engine, &engine.stage(), true);
            assert_eq!(state, ShowState::OnAir, "as when Take puts it on");
            assert_eq!(engine.current_step().map(|s| s.id), Some(hymn));
            op.queue = Queue::default();
            op.take(&engine).unwrap();
            assert_eq!(on_air(&engine).as_deref(), Some("Song 1"), "not skipped");
        }
    }

    #[test]
    fn a_fade_out_is_part_of_a_steps_own_time_and_counts_from_its_start() {
        let faded = vec![(10, "time up"), (17, "time up"), (20, "faded")];
        // What failed doesn't fade, and has no slides to share its time.
        for (failed, want) in [(false, faded), (true, vec![(20, "time up")])] {
            let mut plan = Plan::new("t");
            plan.push("Before", auto(SectionLoop::Once));
            let words = Location::Inline("one\n\ntwo".into());
            let hymn = plan.show(made("Hymn", Kind::Text, words));
            plan.show((*item(1)).clone());
            let step = plan.get_mut(hymn).unwrap();
            step.estimate = Some(Duration::from_secs(20));
            step.fade.fade_out = FadeTime::from_secs(3);
            let engine = Engine::new();
            engine.load_plan(plan);
            engine.start_show(None).unwrap();
            let mut op = showing();
            op.take(&engine).unwrap();
            if failed {
                let reason = "it didn't load".to_string();
                let on = engine.stage().program.unwrap().id;
                engine.report(on, MediaReport::Failed { reason });
            }

            let start = Instant::now();
            let at = |secs| start + Duration::from_secs(secs);
            let mut went = Vec::new();
            for secs in 0..=20 {
                let stage = engine.stage();
                if let Some(id) = op.faded(&stage, at(secs)) {
                    engine.faded(id);
                    went.push((secs, "faded"));
                } else if op.time_up(&engine, &stage, at(secs)) {
                    op.go_on_by_itself(&engine);
                    // As the refresh it brings does, before the next tick.
                    op.faded(&engine.stage(), at(secs));
                    went.push((secs, "time up"));
                } else {
                    continue;
                }
                op.time_up(&engine, &engine.stage(), at(secs));
            }
            assert_eq!(went, want, "failed: {failed}");
            assert_eq!(on_air(&engine).as_deref(), Some("Song 1"));
        }
    }

    #[test]
    fn overlays_reach_the_projector_only_in_show_and_the_alert_ends_with_it() {
        let (engine, mut op, ..) = running();
        let mut set = OverlaysDto::default();
        set.clock.enabled = true;
        set.banner.enabled = true;
        set.banner.title = "Car lights on".into();
        op.set_overlays(set.clone(), None);
        assert_eq!(op.overlays_on_stage(), set);
        op.end_show(&engine, None);
        assert_eq!(op.overlays_on_stage(), OverlaysDto::default(), "planning");
        op.set_mode(&engine, Mode::Show, None).unwrap();
        let on = op.overlays_on_stage();
        assert!(on.clock.enabled, "kept for the next show");
        assert_eq!(on.banner, BannerOverlay::default());
    }

    #[test]
    fn closing_the_dashboard_with_the_projector_in_use_takes_two_presses() {
        let (engine, mut op, ..) = running();
        let now = Instant::now();
        let late = now + TWICE * 2;
        let asked = [now, late, late + TWICE].map(|at| op.may_close(&engine, at));
        assert_eq!(asked, [false, false, true]);
        op.end_show(&engine, None);
        assert!(op.may_close(&engine, late + TWICE * 9));
    }
}
