//! The lantern desktop app: an operator dashboard and a fullscreen stage
//! window for the projector, both following one [`Engine`].
//!
//! It reads its media folders and Bibles from a config file (see
//! [`config::load`]) and indexes them in the background.
//!
//! Set `LANTERN_SCRIPT=<file>` to drive the engine from a script and exit
//! after its last line (see [`script`]). `LANTERN_SHOT=<program>` is run
//! for each `shot NAME` in it.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod config;
mod dashboard;
mod handlers;
mod input;
mod keys;
mod library;
mod media;
mod mode;
mod output;
mod own;
mod phone;
mod plan;
mod popover;
mod press;
mod run;
mod script;
mod settings;
mod stage;
mod stage_view;
mod ui;
mod windows;

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use iced::widget::operation;
use iced::{Color, Element, Subscription, Task, window};
use lantern_engine::{Action, Engine, Look, Plan, Playback, ResourceId, StageState, Step, StepId};

use crate::config::Config;
use crate::dashboard::SEARCH_BOX;
use crate::handlers::feed::stage_feed;
use crate::handlers::pointer::{cursor_event, pointer_event};
use crate::handlers::remote_feed::remote_feed;
use crate::handlers::script_driver::run_script;
use crate::handlers::{FeedMsg, PlanEditMsg, PointerMsg, RemoteMsg, SidePanelMsg};
use crate::keys::Op;
use crate::library::Library;
use crate::library::search::SearchMsg;
use crate::library::search::SearchState;
use crate::library::shelf::ShelfMsg;
use crate::library::{lengths, shelf, side, thumbs};
use crate::media::audition::{Audition, AuditionMsg};
use crate::media::youtube::Downloads;
use crate::media::{youtube, yt_titles};
use crate::mode::{ModeMsg, ShowMsg};
use crate::output::no_pointer::no_pointer;
use crate::output::{desktop, fit, outputs};
use crate::plan::drag::{Carry, Half};
use crate::plan::files::{PlanFilesMsg, Plans, Store};
use crate::plan::fill::{self, usage};
use crate::plan::{edit, files, pane, rail, track};
use crate::popover::{Popover, PopoverMsg};
use crate::script::{Script, Ui};
use crate::stage::Stage;
use crate::stage_view::slide;
use crate::ui::palette::Palette;
use crate::ui::{length, look, motion, palette};
use crate::windows::{Role, WindowMsg};

/// The Wayland app id of the audience window. A Hyprland rule matches it to
/// send the window to the projector.
const STAGE_APP_ID: &str = "lantern-stage";
pub(crate) const DASHBOARD_APP_ID: &str = "lantern-dashboard";

fn main() -> ExitCode {
    log("starting");
    let script = match load_script() {
        Ok(script) => script,
        Err(err) => {
            log(format!("LANTERN_SCRIPT: {err}"));
            return ExitCode::FAILURE;
        }
    };
    let (config, config_status) = config::load(config::env);
    log(config_status.to_string());
    if let Err(err) = keys::configure(&config.keys) {
        log(format!("keys: {err} Using the usual keys."));
    }
    let config_status = Arc::new(config_status);
    let engine = Shared(Arc::new(Engine::new()));
    let library = Shared(Library::start(engine.0.clone(), config.clone()));
    let videos = stage::cache_dir().join("youtube");
    // Before anything loads, so no player opens a file being deleted.
    for gone in youtube::forget_unused(&videos, youtube::KEEP, SystemTime::now()) {
        log(format!(
            "youtube: deleted {}, unused for 30 days",
            gone.display()
        ));
    }
    let downloads = Shared(Downloads::new(videos));
    let store = Store::new(&config::xdg_dir(
        config::env,
        "XDG_DATA_HOME",
        ".local/share",
    ));
    let result = iced::daemon(
        move || {
            App::boot(
                engine.clone(),
                library.clone(),
                config_status.clone(),
                config.clone(),
                downloads.clone(),
                store.clone(),
                script.clone(),
            )
        },
        App::update,
        App::view,
    )
    .title(App::title)
    .theme(|app: &App, _| look::theme(app.palette))
    // The window itself is clear; the dashboard paints its own ground,
    // as solid as the settings say, and the stage paints black.
    .style(|app: &App, _| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: app.palette.on_surface,
    })
    .font(look::FONTS[0])
    .font(look::FONTS[1])
    .font(look::FONTS[2])
    .default_font(look::UI)
    .subscription(App::subscription)
    .run();
    ended(result)
}

/// Lantern's windows are gone, and so is the app that drew them: the
/// commands it asked for start, each in its turn, and its process ends.
fn ended(result: iced::Result) -> ExitCode {
    desktop::wait_for_commands();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            log(format!("iced: {err}"));
            ExitCode::FAILURE
        }
    }
}

fn load_script() -> Result<Option<Script>, String> {
    let Some(path) = std::env::var_os("LANTERN_SCRIPT") else {
        return Ok(None);
    };
    let path = PathBuf::from(path);
    let source =
        std::fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
    let shooter = std::env::var_os("LANTERN_SHOT").map(PathBuf::from);
    let dir = path.parent().unwrap_or(std::path::Path::new("."));
    let script =
        Script::parse(&source, dir, shooter).map_err(|err| format!("{}: {err}", path.display()))?;
    if script.points() {
        script::pointer_ready().map_err(|err| format!("{}: {err}", path.display()))?;
    }
    Ok(Some(script))
}

/// Writes one timestamped line to stderr, which the e2e harness keeps as `app.log`.
fn log(message: impl AsRef<str>) {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed().as_secs_f64();
    eprintln!("[{elapsed:8.3}] {}", message.as_ref());
}

/// Shared state, hashed by identity so it can key a [`Subscription`].
struct Shared<T>(Arc<T>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T> Hash for Shared<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}

/// What a click lands on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Clicked {
    Result(ResourceId),
    Step(StepId),
    /// Something on the plan's standby shelf.
    Standby(ResourceId),
    /// A file in the library tree.
    Shelf(ResourceId),
}

/// Which way a step fades: up as it goes on stage, or out as the plan
/// goes on from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FadeEnd {
    In,
    Out,
}

#[derive(Debug, Clone)]
enum Message {
    /// A change to the plan's steps, their notes and times, made in the
    /// plan pane.
    PlanEdit(PlanEditMsg),
    /// Something done in the side panel: its lens, a step's look and
    /// sources, the plan's own panel and its fill.
    SidePanel(SidePanelMsg),
    /// The pointer over the dashboard: its button, where it moves, and
    /// the rows and things it is over or clicks.
    Pointer(PointerMsg),
    /// What the engine's stage feed and the app's clocks bring.
    Feed(FeedMsg),
    /// The phone remote: what a phone asks for, and what the phones are sent.
    Remote(RemoteMsg),
    /// The script performed a command. The plan may have changed, which the
    /// stage feed doesn't announce.
    Acted,
    ScriptDone,
    /// A dashboard command from the script.
    Script(Ui),
    /// The script asks where something is on the dashboard.
    PlaceOf(script::Aim, std::sync::mpsc::Sender<Option<iced::Point>>),
    /// The plan's rows were scrolled this far down.
    PlanScrolled(f32),
    /// Open this page in the operator's browser.
    OpenLink(String),
    /// What checking this YouTube key found.
    KeyChecked(
        String,
        Result<lantern_source_youtube::key::KeyCheck, String>,
    ),
    /// A key, button or script press. `waits`: whether the key is the
    /// search box's while a search is typed, as the arrows, Backspace and
    /// the keys a text box edits with are ([`SearchState::holds`]).
    Key {
        op: Op,
        waits: keys::Waits,
    },
    /// Time to see whether the colours file changed.
    CheckPalette,
    /// The keys held changed.
    Mods(iced::keyboard::Modifiers),
    /// Something done on the rail beside the plan's steps.
    Rail(rail::Act),
    /// Something done to the library pane.
    Shelf(ShelfMsg),
    /// The mode switch, the service's start and end, and the rehearsal.
    Mode(ModeMsg),
    /// A sound heard while planning, apart from the stage.
    Audition(AuditionMsg),
    /// A move through what is on stage.
    Show(ShowMsg),
    /// The search and the YouTube picker.
    Search(SearchMsg),
    /// Something that happened to a window or the dashboard's panes.
    Window(WindowMsg),
    /// Something done to plan files.
    PlanFiles(PlanFilesMsg),
    /// A change in the settings view.
    Settings(settings::Edit),
    /// Writes the settings to the config file and applies them.
    SaveSettings,
    /// The key pressed while the settings waited for one, as the config
    /// writes it; `None` for Escape, which gives up.
    KeyRecorded(Option<String>),
    /// Goes to this slide or page of what the preview holds, on this
    /// screen.
    PreviewFrame(usize),
    /// Something done in the popover over the dashboard, or opening one.
    Popover(PopoverMsg),
}

/// A deck left for something one of its slides plays or links to.
pub(crate) struct Left {
    deck: Arc<lantern_engine::Resource>,
    /// The slide it was at, counted from 0.
    pub(crate) frame: usize,
    /// What it was left for.
    pub(crate) shown: lantern_engine::ResourceId,
    /// Whether the deck has a slide after that one, for Next to go on to.
    pub(crate) more: bool,
}

/// What a step shows, compared as [`lantern_engine::Resource::shows_same`]
/// compares: by what is shown, not by every field, and not by the id
/// alone, since a text keeps its id when its words change.
#[derive(Debug, Clone)]
pub(crate) struct Shows(pub(crate) lantern_engine::Resource);

impl PartialEq for Shows {
    fn eq(&self, other: &Self) -> bool {
        self.0.shows_same(&other.0)
    }
}

struct App {
    engine: Shared<Engine>,
    library: Shared<Library>,
    /// Which config file was read, or why none was.
    config_status: Arc<config::Status>,
    /// The config in force, for the settings view to start from.
    config: Config,
    /// The settings being edited, while the view is open.
    settings: Option<settings::Draft>,
    home: Option<PathBuf>,
    downloads: Shared<Downloads>,
    pub(crate) shelf: shelf::ShelfState,
    pub(crate) service: mode::ModeState,
    pub(crate) rail: rail::RailState,
    pub(crate) windows: windows::WindowState,
    pub(crate) searching: SearchState,
    pub(crate) plan_files: files::PlanFilesState,
    /// The colours things are drawn in: `bright`, or dimmed while a ring
    /// is open over them.
    palette: Palette,
    /// The colours as the colours file or the app's own has them.
    pub(crate) bright: Palette,
    /// How slide text is split to fit the stage.
    slides: fit::Splitter,
    /// The look the stage is drawn in now: the stage's own while
    /// something is on, or else that of the step picked in the plan.
    look: Look,
    /// Thumbnails for results and plan steps.
    thumbs: thumbs::Thumbs,
    /// A sound heard while planning, on a player apart from the stage.
    pub(crate) audition: Audition,
    /// YouTube titles being asked for, for the open plan.
    titles: Arc<yt_titles::Titles>,
    /// How long each library file plays, measured once and kept.
    pub(crate) lengths: lengths::Lengths,
    /// What has been shown in services and in Live, and when.
    pub(crate) usage: usage::Usage,
    /// How far down the plan's rows are scrolled: the places are where
    /// the rows would be at the top.
    pub(crate) plan_scrolled: f32,
    /// The rows the plan's list was last built with, top to bottom: what
    /// is let go over the list lands by where these are.
    pub(crate) plan_rows: std::cell::RefCell<Vec<track::Key>>,
    /// The keys held that change what a press does.
    pub(crate) mods: iced::keyboard::Modifiers,
    /// The steps that were not let go where they were carried, and the
    /// loops and drawn orders that would have been cut: they shake and
    /// flash while the refusal is said.
    pub(crate) alarm: (Vec<StepId>, Vec<lantern_engine::SpanId>),
    /// What the deck on stage plays or links to that the stage can show,
    /// a list for each of its slides.
    pub(crate) attached: Option<(
        lantern_engine::ResourceId,
        Vec<Vec<Arc<lantern_engine::Resource>>>,
    )>,
    /// The deck that was left to show one of its attachments.
    pub(crate) left: Option<Left>,
    /// The roles file the palette follows, if the config names one.
    colors: Option<palette::Source>,
    /// Why the roles file couldn't be read, while it can't.
    palette_error: Option<String>,
    script: Option<Script>,
    /// The stage window's mirror, built only from the engine's feed.
    stage: StageState,
    media: Stage,
    /// The selected plan step: where new steps go, and what Enter puts on
    /// stage while the search box is empty.
    selected: Option<StepId>,
    /// The last click on a result or step, to tell a double click.
    last_click: Option<(Clicked, Instant)>,
    /// The plan row (and its half) under the pointer.
    hovered: Option<(StepId, Half)>,
    /// What the button went down on to carry, while it's held: rows of
    /// the plan, or a file, folder or step of the library, or results of
    /// the search, on their way in.
    carry: Option<Carry>,
    /// What the open plan asked of the library when it was last given it
    /// (its own folders, its Bibles), to notice when another plan or an
    /// edit asks for something else.
    plan_needs: library::PlanNeeds,
    /// What the decks in the plan play or link to, a list for each slide,
    /// by the deck's resource: read once, when the deck joins the plan.
    pub(crate) parts: HashMap<ResourceId, Vec<Vec<Arc<lantern_engine::Resource>>>>,
    /// Where the timeline is being dragged, until it is let go.
    scrub: Option<f64>,
    /// A row was pressed that the running plan won't let move: where,
    /// and whether the pointer has pulled at it since.
    pub(crate) balk: Option<(Option<iced::Point>, bool)>,
    /// The plan's file and its steps with what each shows, as last looked
    /// at: a step that is new or shows something else flashes.
    seen: (Option<PathBuf>, HashMap<StepId, Option<Shows>>),
    /// The plan's revision when `seen` was last taken: an update that
    /// finds it the same has nothing in the plan to look at again.
    seen_at: Option<u64>,
    /// The plan's revision when `parts` was last read.
    parts_at: Option<u64>,
    /// What is moving for a moment, to say something happened.
    pub(crate) motion: motion::Motion,
    pub(crate) plan_edit: edit::PlanEditState,
    pub(crate) side_panel: side::SidePanelState,
    pub(crate) phone: phone::RemoteFeedState,
    /// What is open over the dashboard and has the keyboard: a step's
    /// sound being picked, a text slide being written.
    pub(crate) popover: Option<Popover>,
}

impl App {
    fn boot(
        engine: Shared<Engine>,
        library: Shared<Library>,
        config_status: Arc<config::Status>,
        config: Config,
        downloads: Shared<Downloads>,
        store: Store,
        script: Option<Script>,
    ) -> (App, Task<Message>) {
        let (dashboard_window, open_dashboard) = window::open(window::Settings {
            size: iced::Size::new(1280.0, 720.0),
            // Always able to be see-through: how much is the config's,
            // and can change while the window is open.
            transparent: true,
            blur: !config.no_blur,
            platform_specific: platform(DASHBOARD_APP_ID),
            // Asked first: with a service in front of people, one stray
            // close must not empty the projector.
            exit_on_close_request: false,
            ..window::Settings::default()
        });
        // The stage feed's first message preloads the reopened plan.
        let layout = store.layout();
        let shelf_layouts = shelf::Layouts::read(&store.data());
        let screens = outputs::Memory::new(&store.data());
        let last_sound = outputs::Memory::named(&store.data(), "sound-output");
        let lengths = lengths::Lengths::start(&store.data());
        let thumbs = thumbs::Thumbs::start(&store.data());
        // Once indexed, the library's files are measured and thumbnailed
        // ahead of being looked at, behind whatever is on screen.
        let (warm_lengths, warm_thumbs) = (lengths.clone(), thumbs.clone());
        library.0.warm_with(Arc::new(move |resources| {
            let lengths = warm_lengths.warm(resources.iter().map(|r| &**r));
            let thumbs = warm_thumbs.warm(resources.iter().map(|r| &**r));
            if lengths + thumbs > 0 {
                log(format!(
                    "library: warming {lengths} lengths and {thumbs} thumbnails"
                ));
            }
        }));
        // Each service is kept as its show, in `shows`: what a crash
        // leaves to pick up, and what says what has been used.
        let shows = lantern_engine::ShowStore::new(store.data().join("shows"));
        engine.0.keep_shows(shows.clone());
        let usage = usage::Usage::open(&store.data(), &shows);
        // The look where a plan says nothing of its own.
        engine.0.set_default_look(config.stage.clone());
        let plans = Plans::start(store, &engine.0);
        // YouTube's titles in saved plans are kept no longer than YouTube
        // allows: the old ones are fetched again, off to the side.
        let titles = Arc::new(yt_titles::Titles::with_cache(
            &plans.store().data().join(yt_titles::CACHE),
        ));
        let (saved, open) = (plans.store().clone(), plans.file().map(Path::to_path_buf));
        let refreshing = titles.clone();
        std::thread::spawn(move || {
            yt_titles::refresh_saved(&refreshing, &saved, open.as_deref());
        });
        let mut app = App {
            media: Stage::new(downloads.0.clone()),
            engine,
            library,
            config_status,
            palette: Palette::default(),
            bright: Palette::default(),
            colors: config.colors.clone().map(palette::Source::new),
            slides: fit::Splitter::new(&config.stage),
            look: config.stage.clone(),
            thumbs,
            audition: Audition::default(),
            titles,
            lengths,
            usage,
            plan_scrolled: 0.0,
            plan_rows: std::cell::RefCell::default(),
            mods: iced::keyboard::Modifiers::default(),
            alarm: (Vec::new(), Vec::new()),
            attached: None,
            left: None,
            config,
            settings: None,
            home: config::env("HOME").map(PathBuf::from),
            palette_error: None,
            downloads,
            script,
            stage: StageState::default(),
            selected: None,
            last_click: None,
            hovered: None,
            carry: None,
            plan_needs: library::PlanNeeds::default(),
            parts: HashMap::new(),
            scrub: None,
            balk: None,
            seen: (None, HashMap::new()),
            seen_at: None,
            parts_at: None,
            motion: motion::Motion::new(),
            shelf: shelf::ShelfState::new(shelf_layouts),
            service: mode::ModeState::new(last_sound),
            rail: rail::RailState::default(),
            windows: windows::WindowState::new(dashboard_window, screens, layout),
            searching: SearchState::default(),
            plan_files: files::PlanFilesState::new(plans),
            plan_edit: edit::PlanEditState::default(),
            side_panel: side::SidePanelState::default(),
            phone: phone::RemoteFeedState::default(),
            popover: None,
        };
        app.motion.still = app.config.no_motion;
        app.check_palette();
        app.palette = app.bright;
        app.find_unfinished();
        // The shows over whose changes to their plan aren't answered yet.
        app.read_waiting();
        // Lantern opens in Show: with no show to pick up, one with no plan,
        // ready to show what is looked up.
        if app.engine.0.show_id().is_none() {
            app.begin_show(None);
        }
        // The plan reopened at start may bring folders of its own.
        app.sync_library();
        // Only the dashboard: the stage opens when something can reach
        // it. A service picked up from before this start is one already.
        app.windows.stage_mode = app.service.mode;
        app.check_outputs();
        let stage = app.sync_stage();
        app.sync_desktop();
        let open = open_dashboard
            .discard()
            .chain(stage)
            .chain(window::gain_focus(dashboard_window))
            .chain(operation::focus(SEARCH_BOX))
            .chain(
                window::size(dashboard_window)
                    .map(move |size| Message::Window(WindowMsg::Resized(dashboard_window, size))),
            );
        (app, open)
    }

    fn title(&self, window: window::Id) -> String {
        match self.windows.role(window) {
            Role::Stage | Role::Stray => "lantern stage".into(),
            Role::Dashboard => "lantern".into(),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        // A repeat that ends at a time of day needs the time, whatever
        // moves the plan on.
        self.engine.0.tell_time(length::now_of_day());
        // Under an open ring, what is written and drawn goes dim, as the
        // ring opens: the grounds stay, so the ring is what is read.
        self.palette = match self.rail.ring {
            Some(_) => self.bright.dimmed(self.motion.lift()),
            None => self.bright,
        };
        // A frame changes nothing: the view is drawn again, further along.
        if matches!(message, Message::Feed(FeedMsg::Frame)) {
            return self.keep_reading_line();
        }
        if matches!(message, Message::Pointer(PointerMsg::Button(_, false))) {
            self.balk = None;
        }
        // The modes' limits, for whatever asks: a click, a key, a script,
        // the phone.
        // What going on would go back round, and where the service is:
        // after, a step that went back round lights its line.
        let edits = self.engine.0.plan_edits();
        let round = self.engine.0.follows_back();
        let was_at = self.engine.0.current_step().map(|step| step.id);
        let was_drawn = self.road_drawn();
        let (was_selected, was_cued) = (self.selected, self.cued_resource());
        let was_typing = self.typing_in_a_field();
        // Under an open popover its own keys are its messages.
        let routed = match &message {
            Message::Key { op, .. } => self.popover_key(*op),
            _ => None,
        };
        let message = routed.map_or(message, Message::Popover);
        let task = match self.refused(&message) {
            Some(why) => {
                log(format!("mode: {why}"));
                self.refuse(why);
                Task::none()
            }
            None => self.handle(message),
        };
        // Picking another step closes Look & timing: it belongs to the
        // step looked at, which for a picked section is its first step.
        if self.side_panel.look_and_timing.is_some()
            && self.side_panel.look_and_timing != self.cued().map(|step| step.id)
        {
            self.side_panel.look_and_timing = None;
        }
        // An edit that put a section over its time shows it tipping.
        if self.engine.0.plan_edits() != edits
            && let Some(before) = self.engine.0.plan_before_edit()
        {
            let after = self.engine.0.plan();
            // What each section holds, as the plan's total counts it.
            let told = |plan: &Plan| {
                lantern_engine::timing::schedule(plan, &|step| self.loaded_length(step))
            };
            let (holds, held) = (told(&after), told(&before));
            let over = |told: &lantern_engine::Schedule, section: &Step| match section.action {
                Action::Section {
                    budget: Some(budget),
                    ..
                } if !budget.is_zero() => told.held_of(section.id).unwrap_or_default() > budget,
                _ => false,
            };
            let tipped: Vec<StepId> = after
                .steps()
                .iter()
                .filter(|section| over(&holds, section))
                .filter(|section| before.get(section.id).is_none_or(|was| !over(&held, was)))
                .map(|section| section.id)
                .collect();
            if !tipped.is_empty() {
                self.motion.tipped_over(tipped);
            }
        }
        let went_on = self.engine.0.current_step().map(|step| step.id) != was_at;
        if went_on {
            if let Some(of) = round {
                self.motion.went_round(of);
            }
            self.motion.went_on(was_at);
            self.service.road_rows.went_on();
            self.service.reading = true;
        }
        // The road drawn again (the settings closed, the plan locked
        // again) is laid out from its top: what is on goes back to the line.
        if self.road_drawn() && !was_drawn {
            self.service.reading = true;
        }
        // Whatever put it there: something new on the projector rings.
        self.motion
            .stage_shows(self.stage.program.as_ref().map(|scene| scene.id));
        // Locked again first, so a step looked at is kept or let go as the
        // spine has it before the preview follows the selection.
        self.sync_lock();
        self.keep_look(went_on, was_typing);
        self.sync_preview(was_selected, was_cued);
        // The plan is saved a moment after it changes.
        self.plan_files.plans.keep(&self.engine.0, Instant::now());
        self.sync_audition();
        // Warming the library waits while anything may be on the projector.
        let showing = self.service.mode != mode::Mode::Plan;
        self.lengths.hold_warming(showing);
        self.thumbs.hold_warming(showing);
        self.motion.mode_is(self.service.mode);
        self.motion.empty_plan(self.engine.0.plan_is_empty());
        // The gap opens where what is held would land, as that moves.
        match self.carrying() {
            // Rows just picked up: their gap is where they were, open
            // already.
            Some(rows) if rows.is_rows() && self.motion.no_gap() => {
                match rows.landing == Some(rows.home) {
                    true => self.motion.lands_open(rows.home),
                    false => self.motion.lands_at(rows.landing),
                }
                self.motion.picked_up();
            }
            // What is carried in opens a place only where it would go
            // in: not off the plan, nor where it can't, nor onto a step.
            Some(carry) => {
                let landing = match carry.is_rows() {
                    true => carry.landing,
                    false => carry.gap().map(|(at, ..)| at),
                };
                self.motion.lands_at(landing);
            }
            None => self.motion.nothing_held(),
        }
        // The gap is as far in as what is held would land, and the
        // section it would be a part of lights up.
        if let Some((_, level, section)) = self.carry_gap() {
            self.motion.gap_is_in(pane::INDENT * f32::from(level));
            self.motion.hosted_by(section);
        }
        self.sync_popover();
        self.sync_parts();
        self.sync_changed();
        self.sync_shelf();
        self.keep_show();
        self.sync_look();
        // What the stage shows of its still follows what is on, however
        // it changed: the page turned to once it's decoded.
        self.media.sync_face(&self.stage);
        self.sync_blur();
        self.sync_remote();
        self.tell_remote();
        // The stage first: notifications wait while it is open.
        let stage = self.sync_stage();
        self.sync_desktop();
        Task::batch([task, stage])
    }

    fn view(&self, window: window::Id) -> Element<'_, Message> {
        match self.windows.role(window) {
            // The audience never sees the pointer.
            Role::Stage => no_pointer(self.stage_view()),
            Role::Dashboard => self.dashboard_view(),
            // Black until it closes, never the dashboard on the
            // audience's screen.
            Role::Stray => no_pointer(stage_view::black(iced::widget::Space::new())),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            Subscription::run_with(self.engine.clone(), stage_feed),
            window::close_events().map(|id| Message::Window(WindowMsg::Closed(id))),
            window::close_requests().map(|id| Message::Window(WindowMsg::CloseAsked(id))),
            window::resize_events()
                .map(|(window, size)| Message::Window(WindowMsg::Resized(window, size))),
            iced::event::listen_with(keys::key_event),
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(mods)) => {
                    Some(Message::Mods(mods))
                }
                _ => None,
            }),
            iced::event::listen_with(pointer_event),
            iced::event::listen_with(|event, _, window| match event {
                iced::Event::Window(window::Event::Opened {
                    position: Some(at), ..
                })
                | iced::Event::Window(window::Event::Moved(at)) => {
                    Some(Message::Window(WindowMsg::Placed(window, at)))
                }
                _ => None,
            }),
        ];
        // The pointer is followed only while it holds something: a row, a
        // dot of the rail, a pane's edge, something of the library.
        if self.gesture().is_some() {
            subscriptions.push(iced::event::listen_with(cursor_event));
        }
        // Changes waiting to be saved are written once they're due.
        if let Some(due) = self.plan_files.plans.due() {
            subscriptions.push(Subscription::run_with(due, save_when_due));
        }
        // A search on screen follows files added to or removed from a folder.
        if !self.searching.search.query.is_empty() {
            subscriptions.push(
                iced::time::every(Duration::from_secs(1))
                    .map(|_| Message::Search(SearchMsg::CheckIndex)),
            );
        }
        // The stage's screen, when one is asked for: at startup, and when
        // it's plugged in later.
        if outputs::supported() {
            subscriptions.push(
                iced::time::every(Duration::from_secs(2))
                    .map(|_| Message::Window(WindowMsg::CheckOutputs)),
            );
        }
        if self.colors.is_some() {
            subscriptions
                .push(iced::time::every(Duration::from_secs(2)).map(|_| Message::CheckPalette));
        }
        subscriptions.push(
            iced::time::every(Duration::from_secs(3))
                .map(|_| Message::PlanFiles(PlanFilesMsg::CheckFiles)),
        );
        let playing = self
            .stage
            .program
            .as_ref()
            .and_then(|scene| scene.timed())
            .is_some_and(|timed| timed.playback == Playback::Playing);
        // A sound playing apart from the program is listened to as well,
        // and YouTube's player, which says its length and errors paused too.
        if playing || self.stage.bed.is_some() || self.media.official().is_some() {
            subscriptions.push(
                iced::time::every(Duration::from_millis(250)).map(|_| Message::Feed(FeedMsg::Tick)),
            );
        }
        // What fades on stage goes on often enough to look and sound
        // smooth, whether or not a window draws: a fade out ends in the
        // plan going on.
        if self.media.fading(&self.stage) {
            subscriptions.push(
                iced::time::every(Duration::from_millis(33))
                    .map(|_| Message::Feed(FeedMsg::Fading)),
            );
        }
        // A fill waiting on files being measured looks again as they come.
        if self.fill_measuring() {
            subscriptions.push(
                iced::time::every(Duration::from_secs(1)).map(|_| {
                    Message::SidePanel(SidePanelMsg::Fill(fill::panel::FillEdit::Measured))
                }),
            );
        }
        // A rehearsal's clock.
        if self.service.rehearsal.is_some() {
            subscriptions.push(
                iced::time::every(Duration::from_millis(200))
                    .map(|_| Message::Mode(ModeMsg::RehearseTick)),
            );
        }
        // Section clocks tick while the service runs.
        if self.engine.0.current_step().is_some() {
            subscriptions.push(
                iced::time::every(Duration::from_secs(1)).map(|_| Message::Feed(FeedMsg::Progress)),
            );
        }
        // Before it, a plan with a start time counts down to it.
        else if self.engine.0.edit_plan(|plan| plan.starts.is_some()) {
            subscriptions.push(
                iced::time::every(Duration::from_secs(15))
                    .map(|_| Message::Feed(FeedMsg::Progress)),
            );
        }
        // In a service the tube to what is next fills as the step that
        // is on goes, whether or not it goes on by itself.
        if self.plays_a_plan() && self.engine.0.current_step().is_some() {
            subscriptions.push(
                iced::time::every(Duration::from_millis(500))
                    .map(|_| Message::Feed(FeedMsg::Progress)),
            );
        }
        // A step counting down to going on checks often, so it's on time.
        if self.goes_on_in().is_some() {
            subscriptions.push(
                iced::time::every(Duration::from_millis(250))
                    .map(|_| Message::Feed(FeedMsg::Progress)),
            );
        }
        // What shows time is drawn again several times a second, so it
        // never skips one.
        if self.ticking() {
            subscriptions.push(
                iced::time::every(Duration::from_millis(200))
                    .map(|_| Message::Feed(FeedMsg::Progress)),
            );
        }
        if self.downloads.0.busy()
            || self.library.0.indexing()
            || self.thumbs.busy()
            || self.titles.busy()
            || self.audition.playing().is_some()
            || self.searching.picker.is_some()
        {
            subscriptions.push(
                iced::time::every(Duration::from_millis(250))
                    .map(|_| Message::Feed(FeedMsg::Progress)),
            );
        }
        // What moves is drawn every frame, and only while it moves; what
        // shows for a while is looked at often enough to come down on time.
        // The spine's reading line waits for a frame that has laid out
        // what is on, whether or not anything moves, while its road is
        // drawn.
        if self.motion.moving() || (self.service.reading && self.road_drawn()) {
            subscriptions.push(window::frames().map(|_| Message::Feed(FeedMsg::Frame)));
        } else if self.motion.showing() {
            subscriptions.push(
                iced::time::every(Duration::from_millis(200))
                    .map(|_| Message::Feed(FeedMsg::Frame)),
            );
        }
        if let Some(remote) = &self.phone.remote {
            subscriptions.push(Subscription::run_with(
                Shared(remote.inbox.clone()),
                remote_feed,
            ));
            // What the page shows moves with the clock (a section's time,
            // how far behind the service is), also when nothing else does.
            if remote.watched() {
                subscriptions.push(
                    iced::time::every(Duration::from_secs(1))
                        .map(|_| Message::Feed(FeedMsg::Progress)),
                );
            }
            // The computer's volume, which the desktop or another phone
            // may have moved.
            if remote.watched() {
                subscriptions.push(
                    iced::time::every(Duration::from_secs(2))
                        .map(|_| Message::Remote(RemoteMsg::HearSound)),
                );
            }
            // A picture of the stage, while a phone is showing it.
            if remote.wants_picture() {
                subscriptions.push(
                    iced::time::every(Duration::from_millis(700))
                        .map(|_| Message::Remote(RemoteMsg::Snap)),
                );
            }
        }
        if let Some(script) = &self.script {
            subscriptions.push(Subscription::run_with(
                (
                    self.engine.clone(),
                    self.library.clone(),
                    self.downloads.clone(),
                    script.clone(),
                ),
                run_script,
            ));
        }
        Subscription::batch(subscriptions)
    }
}

/// The window's app id, which the compositor finds it by (Linux only;
/// elsewhere windows have none).
#[cfg(target_os = "linux")]
fn platform(application_id: &str) -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific {
        application_id: application_id.into(),
        ..window::settings::PlatformSpecific::default()
    }
}

#[cfg(not(target_os = "linux"))]
fn platform(_application_id: &str) -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific::default()
}

/// Runs `work` on a thread of its own, so copying files doesn't freeze
/// the windows.
fn in_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> impl Future<Output = Result<T, String>> {
    let (done, result) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = done.send(work());
    });
    async move {
        result
            .await
            .unwrap_or_else(|_| Err("it stopped before it finished".into()))
    }
}

/// Wakes the app once, at `due`, to write the plan's changes waiting
/// for then ([`Plans::keep`]), and is done.
fn save_when_due(due: &Instant) -> impl iced::futures::Stream<Item = Message> + use<> {
    use iced::futures::StreamExt as _;
    let wait = due.saturating_duration_since(Instant::now());
    iced::futures::stream::once(after(wait)).map(|()| Message::PlanFiles(PlanFilesMsg::SaveDue))
}

fn after(delay: Duration) -> impl Future<Output = ()> {
    let (done, wait) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        let _ = done.send(());
    });
    async move {
        let _ = wait.await;
    }
}
