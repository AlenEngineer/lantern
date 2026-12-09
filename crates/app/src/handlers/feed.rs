//! The engine's stage feed and the app's clocks: the stage as the engine
//! reports it, what the stage loaded, and the ticks that move a running
//! service, its progress and its fades along.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Task;
use iced::futures::{SinkExt, Stream, StreamExt};
use iced::widget::operation;
use lantern_engine::{
    Action, Engine, Media, MediaReport, ResourceId, SceneId, StageEvent, StageFeed, StageState,
    Step, StepId,
};

use crate::dashboard::SEARCH_BOX;
use crate::keys::Op;
use crate::media::{deck, yt_titles};
use crate::output::pages::PageReady;
use crate::plan::files;
use crate::stage::Loaded;
use crate::stage_view::frame_count;
use crate::{App, Message, Shared, log, mode, stage};

/// What the engine's stage feed and the app's clocks bring.
#[derive(Debug, Clone)]
pub(crate) enum FeedMsg {
    /// The stage as it was when the feed started. Always the feed's first message.
    Start(Box<StageState>),
    Stage(Box<StageEvent>),
    Loaded(Arc<Loaded>),
    /// A page the stage may show next was decoded.
    Page(PageReady),
    /// The program's video reached its end.
    Ended(SceneId),
    /// The program's video stopped on an error, which this says.
    Broke(SceneId, String),
    /// Time to report the playing video's position.
    Tick,
    /// Time to redraw download or indexing progress.
    Progress,
    /// Time to draw what is moving a little further along.
    Frame,
    /// Time to take what fades on stage a little further, in sight and
    /// in sound.
    Fading,
}

impl App {
    pub(crate) fn handle_feed(&mut self, message: FeedMsg) -> Task<Message> {
        match message {
            FeedMsg::Start(state) => {
                self.stage = *state;
                let beds = [stage::Apart::Bed, stage::Apart::Track].map(|which| {
                    self.media
                        .bed_changed(&self.stage, which, None, &self.engine.0)
                        .map(|loaded| Message::Feed(FeedMsg::Loaded(loaded)))
                });
                return Task::batch([self.program_changed()].into_iter().chain(beds));
            }
            FeedMsg::Stage(event) => {
                let task = self.stage_event(&event);
                // A new scene or slide starts its time the moment it's up.
                self.mark_shown();
                return task;
            }
            FeedMsg::Loaded(loaded) => {
                let again = self.media.loaded(&loaded, &self.stage, &self.engine.0);
                // The next of the plan's pictures to keep loaded, and the
                // pages of what loaded readied.
                let loads = Task::batch([again, self.media.keep_more()])
                    .map(|loaded| Message::Feed(FeedMsg::Loaded(loaded)));
                return Task::batch([loads, self.ready_pages()]);
            }
            FeedMsg::Page(page) => {
                return self
                    .media
                    .page_ready(page, &self.stage)
                    .map(|page| Message::Feed(FeedMsg::Page(page)));
            }
            FeedMsg::Ended(scene) => {
                self.media.ended(scene, &self.engine.0);
                // A step that goes on by itself has moved the plan.
                return Task::batch([self.preload(), self.arrive()]);
            }
            FeedMsg::Broke(scene, why) => {
                self.media.broke(scene, &why, &self.engine.0);
            }
            FeedMsg::Tick => {
                // What YouTube's own player said: it ended, or it couldn't
                // play and yt-dlp takes over.
                let (ended, again) = self.media.web_events(&self.stage, &self.engine.0);
                if let Some(again) = again {
                    return again.map(|loaded| Message::Feed(FeedMsg::Loaded(loaded)));
                }
                if let Some(scene) = ended.into_iter().next() {
                    return self.update(Message::Feed(FeedMsg::Ended(scene)));
                }
                for (scene, position) in self
                    .media
                    .playhead()
                    .into_iter()
                    .chain(self.media.bed_playheads())
                {
                    self.engine.0.report(scene, MediaReport::Position(position));
                }
                let unknown = |scene: &lantern_engine::Scene| {
                    scene.timed().is_some_and(|timed| timed.duration.is_none())
                };
                for (scene, length) in self.media.bed_lengths() {
                    if self.stage.scene(scene).is_some_and(unknown) {
                        self.engine.0.report(
                            scene,
                            MediaReport::Timeline {
                                duration: Some(length),
                            },
                        );
                    }
                }
                // A sound has no picture to say it ended or broke through.
                match self.media.sound_event() {
                    Some((scene, Ok(()))) => {
                        return self.update(Message::Feed(FeedMsg::Ended(scene)));
                    }
                    Some((scene, Err(why))) => self.media.broke(scene, &why, &self.engine.0),
                    None => {}
                }
                // Nor does one playing apart from the program.
                for (scene, said) in self.media.bed_events() {
                    match said {
                        Ok(()) => self.engine.0.report(scene, MediaReport::Ended),
                        Err(reason) => self.engine.0.report(scene, MediaReport::Failed { reason }),
                    };
                }
            }
            FeedMsg::Progress => {
                self.take_titles();
                let picks = self.take_picks();
                return Task::batch([picks, self.go_on()]);
            }
            FeedMsg::Frame => {}
            FeedMsg::Fading => {
                // What faded out has gone, and the plan with it.
                if self.media.fade(&self.stage, &self.engine.0) {
                    return Task::batch([self.preload(), self.arrive()]);
                }
            }
        }
        Task::none()
    }

    pub(crate) fn stage_event(&mut self, event: &StageEvent) -> Task<Message> {
        if !self.stage.apply(event) {
            return Task::none();
        }
        let engine = &self.engine.0;
        match event {
            StageEvent::Program { .. } => {
                self.report_slides();
                return self.program_changed();
            }
            StageEvent::Preview { .. } => {
                self.report_slides();
                return self.preload();
            }
            StageEvent::Playback { .. } => {
                if let Some(timed) = self.stage.program.as_ref().and_then(|s| s.timed()) {
                    self.media.sync_playback(timed, engine);
                }
            }
            StageEvent::Seek { position } => self.media.seek(*position, engine),
            // Another slide calls a fade out off.
            StageEvent::FadingOut { .. } => self.media.sync_fades(&self.stage),
            // A page turned: it shows once decoded, and the ones either
            // side of it are readied.
            StageEvent::Frame { .. } => {
                return self
                    .media
                    .frame_changed(&self.stage)
                    .map(|page| Message::Feed(FeedMsg::Page(page)));
            }
            StageEvent::Blackout { .. } => self.media.sync_web(&self.stage),
            // The look is followed after every message (`sync_look`), and
            // a layout only draws differently.
            StageEvent::Media { .. } | StageEvent::Look { .. } | StageEvent::Layout { .. } => {}
            StageEvent::Bed { fade_out, .. } => {
                return self
                    .media
                    .bed_changed(&self.stage, stage::Apart::Bed, *fade_out, engine)
                    .map(|loaded| Message::Feed(FeedMsg::Loaded(loaded)));
            }
            StageEvent::Track { fade_out, .. } => {
                return self
                    .media
                    .bed_changed(&self.stage, stage::Apart::Track, *fade_out, engine)
                    .map(|loaded| Message::Feed(FeedMsg::Loaded(loaded)));
            }
            // Heard again, or silenced: as loud as its fade says.
            StageEvent::Muted { .. } | StageEvent::Lowered { .. } => {
                self.media.sync_fades(&self.stage);
            }
        }
        Task::none()
    }

    /// Tells the stage how many slides the texts on program and in preview
    /// need with the current look and stage shape, so stepping goes through
    /// every piece of a text too long for one slide.
    pub(crate) fn report_slides(&self) {
        for scene in [&self.stage.program, &self.stage.preview, &self.stage.under]
            .into_iter()
            .flatten()
        {
            let Some(body) = scene.resource.location.as_text() else {
                continue;
            };
            let Some(count) = std::num::NonZeroUsize::new(self.slides.slides(body).len()) else {
                continue;
            };
            let known =
                matches!(scene.media, Media::Frames { count: Some(known), .. } if known == count);
            if !known {
                self.engine.0.report(scene.id, MediaReport::Frames(count));
            }
        }
    }

    /// Flashes the step that was just added or that shows something else
    /// now, however it came about: a key, a drop, the Replace button. One
    /// step, in the plan that was open already: opening another plan or
    /// taking back several edits flashes nothing.
    pub(crate) fn sync_changed(&mut self) {
        let file = self.plan_files.plans.file().map(Path::to_path_buf);
        // Asked before the steps are read: a change that lands between
        // the two is looked at again next time, not missed.
        let revision = Some(self.engine.0.plan_revision());
        if revision == self.seen_at {
            self.seen.0 = file;
            return;
        }
        self.seen_at = revision;
        let steps: HashMap<StepId, Option<ResourceId>> = self.engine.0.edit_plan(|plan| {
            plan.steps()
                .iter()
                .map(|step| {
                    let shows = match &step.action {
                        Action::Show { resource } => Some(resource.id.clone()),
                        _ => None,
                    };
                    (step.id, shows)
                })
                .collect()
        });
        if steps == self.seen.1 {
            self.seen.0 = file;
            return;
        }
        let same_plan = file == self.seen.0
            && (steps.len() == 1 || steps.keys().any(|id| self.seen.1.contains_key(id)));
        let mut changed = steps
            .iter()
            .filter(|(id, shows)| self.seen.1.get(*id) != Some(*shows))
            .map(|(id, _)| *id);
        if let (true, Some(step), None) = (same_plan, changed.next(), changed.next()) {
            self.motion.changed(step);
        }
        self.seen = (file, steps);
    }

    /// The file `step` shows, when it is one that was named by its path
    /// and is in none of the media folders: a download, a file on a USB
    /// stick. It may move or go, and the plan with it, until a copy is
    /// kept.
    pub(crate) fn loose<'a>(&self, step: &'a Step) -> Option<&'a Path> {
        let Action::Show { resource } = &step.action else {
            return None;
        };
        let lantern_engine::Location::File(path) = &resource.location else {
            return None;
        };
        (resource.id.source() == "link"
            && !path.starts_with(self.plan_files.plans.store().bundles()))
        .then_some(path.as_path())
    }

    /// Reads what each deck in the plan plays or links to, for the plan
    /// pane to show inside its step. Once a deck: opening it is a file
    /// read, not something to do each time the pane is drawn.
    pub(crate) fn sync_parts(&mut self) {
        // Asked before the plan is read, as in `sync_changed`.
        let revision = Some(self.engine.0.plan_revision());
        if revision == self.parts_at {
            return;
        }
        self.parts_at = revision;
        let decks: Vec<lantern_engine::Resource> = self.engine.0.edit_plan(|plan| {
            plan.steps()
                .iter()
                .filter_map(|step| match &step.action {
                    Action::Show { resource }
                        if resource.kind == lantern_engine::Kind::Presentation
                            && !self.parts.contains_key(&resource.id) =>
                    {
                        Some(resource.clone())
                    }
                    _ => None,
                })
                .collect()
        });
        for deck in decks {
            let parts = deck::attached(&deck, &stage::cache_dir().join("decks"));
            self.parts.insert(deck.id.clone(), parts);
        }
    }

    /// Writes down where the running service is, when it has moved, and
    /// forgets it once the service has ended. A service cut short by a
    /// crash or a restart is found here at the next start.
    pub(crate) fn keep_running(&mut self) {
        if self.service.mode != mode::Mode::Run {
            if self.service.kept.take().is_some() {
                self.mark_running(None);
            }
            return;
        }
        // Reached a step: whatever was waiting to be picked up is behind.
        let Some(step) = self.engine.0.current_step() else {
            return;
        };
        self.service.resuming = None;
        let Some(plan) = self
            .plan_files
            .plans
            .file()
            .map(std::path::Path::to_path_buf)
        else {
            return;
        };
        let frame = match &step.action {
            Action::Show { resource } => self
                .stage
                .picture()
                .filter(|scene| scene.resource.id == resource.id)
                .map_or(0, lantern_engine::Scene::frame),
            _ => 0,
        };
        let now = files::Running {
            plan,
            step: step.id,
            frame,
        };
        if self.service.kept.as_ref() != Some(&now) {
            self.mark_running(Some(&now));
            self.service.kept = Some(now);
        }
    }

    /// Writes the service's place to disk, or with `None` forgets it. A
    /// failure goes to the log: a place left behind brings the next start
    /// back into a service that ended.
    fn mark_running(&self, running: Option<&files::Running>) {
        if let Err(err) = self.plan_files.plans.store().set_running(running) {
            let verb = if running.is_some() { "keep" } else { "forget" };
            log(format!("mode: can't {verb} the service's place: {err}"));
        }
    }

    /// At startup: if a service was running when Lantern last stopped, and
    /// its plan is the one open, Lantern comes back in Run with the plan
    /// waiting at that step. Nothing is shown until the operator says so.
    pub(crate) fn find_running(&mut self) {
        let Some(running) = self.plan_files.plans.store().running() else {
            return;
        };
        let plan = self.engine.0.plan();
        if self.plan_files.plans.file() == Some(running.plan.as_path())
            && plan.get(running.step).is_some()
        {
            self.service.mode = mode::Mode::Run;
            self.service.resuming = Some((running.step, running.frame));
            self.selected = Some(running.step);
            log(format!(
                "mode: a service was running, at step {}",
                running.step
            ));
            self.service.kept = Some(running);
        } else {
            self.mark_running(None);
        }
    }

    /// Whether what is on stage is something a slide played or linked to,
    /// with its deck to go back to.
    pub(crate) fn left_for_program(&self) -> bool {
        match (&self.left, &self.stage.program) {
            (Some(left), Some(scene)) => scene.resource.id == left.shown,
            _ => false,
        }
    }

    /// Keeps up with a deck on stage: reads what its slides play or link
    /// to when it goes on, and forgets the deck that was left once the
    /// stage has gone on to something else.
    pub(crate) fn follow_deck(&mut self) {
        let program = self.stage.program.as_ref().map(|scene| &scene.resource);
        if let Some(left) = &self.left
            && program.is_none_or(|on| on.id != left.shown && on.id != left.deck.id)
        {
            self.left = None;
        }
        let deck = program.filter(|on| {
            on.kind == lantern_engine::Kind::Presentation
                && matches!(&on.location, lantern_engine::Location::File(path) if deck::is_deck(path))
        });
        match deck {
            Some(on) => {
                if self.attached.as_ref().is_none_or(|(id, _)| *id != on.id) {
                    let slides = deck::attached(on, &stage::cache_dir().join("decks"));
                    self.attached = Some((on.id.clone(), slides));
                }
            }
            None => self.attached = None,
        }
    }

    /// Readies the pages the stage may show next ([`stage::Stage::ready_pages`]).
    pub(crate) fn ready_pages(&mut self) -> Task<Message> {
        self.media
            .ready_pages(&self.stage)
            .map(|page| Message::Feed(FeedMsg::Page(page)))
    }

    pub(crate) fn program_changed(&mut self) -> Task<Message> {
        self.follow_deck();
        // What goes on the projector in a service or in Live has been
        // used today, when it was picked by hand: looked up and shown,
        // or put in the plan from a search or the library. Looking at
        // something while planning is not that, and neither is a step
        // the fill put there: nobody chose it.
        let filled = self.engine.0.current_step().is_some_and(|step| {
            step.filled
                && matches!(
                    (&step.action, &self.stage.program),
                    (lantern_engine::Action::Show { resource }, Some(scene))
                        if resource.id == scene.resource.id
                )
        });
        if self.service.mode != mode::Mode::Plan
            && !filled
            && let Some(scene) = &self.stage.program
        {
            self.usage
                .note(&scene.resource.id, chrono::Local::now().date_naive());
        }
        let load = self
            .media
            .program_changed(&self.stage, &self.engine.0)
            .map(|loaded| Message::Feed(FeedMsg::Loaded(loaded)));
        Task::batch([load, self.preload()])
    }

    /// Preloads what the operator is most likely to take next: the preview
    /// and the plan's next step. Every YouTube video in the plan starts
    /// downloading, since a download takes about as long as the video.
    /// How long until the current step goes on by itself, for a still
    /// step (an image, page, slide or black) that does: its length, shared
    /// among its slides, counted from when the current slide went up. A
    /// video goes on when it ends, which the engine does.
    pub(crate) fn goes_on_in(&self) -> Option<Duration> {
        // Fading out, it is going on already: going on again would cut
        // the fade short.
        let step = self
            .engine
            .0
            .current_step()
            .filter(|_| self.engine.0.goes_on() && self.stage.fading_out.is_none())?;
        if !matches!(step.action, Action::Show { .. } | Action::Blank) {
            return None;
        }
        // Its own sound playing apart moves it on when it ends.
        let apart = self.engine.0.plays_apart();
        if apart.is_some_and(|(_, owner)| owner == step.id)
            && !matches!(
                self.stage.bed.as_ref().map(|bed| &bed.media),
                Some(lantern_engine::Media::Failed { .. })
            )
        {
            return None;
        }
        let program = self.engine.0.stage().program;
        if program
            .as_ref()
            .is_some_and(|scene| scene.timed().is_some())
        {
            return None;
        }
        let (scene, frame, frames) = match &program {
            Some(scene) => (Some(scene.id), scene.frame(), frame_count(scene)),
            None => (None, 0, 1),
        };
        let since = match self.service.shown_since {
            Some((s, f, since)) if (s, f) == (scene, frame) => since,
            _ => Instant::now(),
        };
        let each = self.estimate(&step).length / u32::try_from(frames).unwrap_or(1).max(1);
        // Its last slide starts fading out early, so the fade takes none
        // of the time the step is given.
        let fading = match (step.fade.fade_out, frame + 1 >= frames) {
            (Some(fade), true) if program.is_some() => fade.duration(),
            _ => Duration::ZERO,
        };
        Some(each.saturating_sub(fading).saturating_sub(since.elapsed()))
    }

    /// Whether a clock, timer or countdown is on stage or lined up, so
    /// the windows redraw as it ticks.
    pub(crate) fn ticking(&self) -> bool {
        [&self.stage.program, &self.stage.preview]
            .into_iter()
            .flatten()
            .any(|scene| lantern_source_clock::Clock::of(&scene.resource).is_some())
    }

    pub(crate) fn mark_shown(&mut self) {
        let program = self.engine.0.stage().program;
        let shown = (
            program.as_ref().map(|s| s.id),
            program.as_ref().map_or(0, |s| s.frame()),
        );
        if self
            .service
            .shown_since
            .is_none_or(|(s, f, _)| (s, f) != shown)
        {
            self.service.shown_since = Some((shown.0, shown.1, Instant::now()));
        }
    }

    pub(crate) fn go_on(&mut self) -> Task<Message> {
        self.mark_shown();
        // What comes again until a time and ends there and then is cut
        // off when the time comes.
        let cut = self.service.mode == mode::Mode::Run && self.engine.0.cut_now();
        if cut || self.goes_on_in().is_some_and(|left| left.is_zero()) {
            return self.op(Op::Next);
        }
        Task::none()
    }

    /// The service may have reached a new step. Stepping on keeps the arrows
    /// stepping; a live slot opens the search with what it searches, ready
    /// for Enter.
    pub(crate) fn arrive(&mut self) -> Task<Message> {
        let current = self.engine.0.current_step();
        let id = current.as_ref().map(|step| step.id);
        if id == self.service.arrived_at {
            self.searching.stepping = true;
            return Task::none();
        }
        self.service.arrived_at = id;
        let Some(Step {
            action: Action::Live { hint, .. },
            ..
        }) = current
        else {
            self.searching.stepping = true;
            return Task::none();
        };
        self.searching.search.clear(&self.engine.0);
        // A live slot is the time to search.
        self.searching.open = true;
        let text = hint.map(|query| query.text).unwrap_or_default();
        if text.is_empty() {
            self.end_inline_edit(true);
            return operation::focus(SEARCH_BOX);
        }
        // The slot's bang becomes the chip, so a space ends it.
        let text = if text.contains(char::is_whitespace) || !text.starts_with('!') {
            text
        } else {
            format!("{text} ")
        };
        self.complete(text)
    }

    /// Puts the YouTube titles that came into the open plan, and keeps
    /// them in their cache. It is no edit: not undone, and a saved plan
    /// stays saved. Its file has them once the operator saves it.
    pub(crate) fn take_titles(&mut self) {
        let now = yt_titles::now();
        for (id, answer) in self.titles.take() {
            match &answer {
                Ok(title) => self.titles.keep(&id, title, now),
                Err(err) => log(format!("titles: {err}")),
            }
            self.engine
                .0
                .amend_plan(|plan| yt_titles::apply(plan, &id, &answer, now));
        }
    }
}

/// The engine's stage feed as messages: its snapshot, then every event. A
/// thread blocks on the std receiver and forwards into the async stream.
pub(crate) fn stage_feed(engine: &Shared<Engine>) -> impl Stream<Item = Message> + use<> {
    let engine = engine.0.clone();
    iced::stream::channel(64, async move |mut out| {
        let StageFeed { state, events } = engine.subscribe();
        let (forward, mut received) = iced::futures::channel::mpsc::unbounded();
        std::thread::spawn(move || {
            for event in events {
                if forward.unbounded_send(event).is_err() {
                    break;
                }
            }
        });
        if out
            .send(Message::Feed(FeedMsg::Start(Box::new(state))))
            .await
            .is_err()
        {
            return;
        }
        while let Some(event) = received.next().await {
            if out
                .send(Message::Feed(FeedMsg::Stage(Box::new(event))))
                .await
                .is_err()
            {
                break;
            }
        }
    })
}
