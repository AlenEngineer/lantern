//! The handlers driven through [`App::update`], on an app booted against
//! an empty home.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use iced::{Point, Rectangle, Size, window};
use lantern_engine::{
    Action, Capabilities, Engine, FolderPath, Kind, Location, Resource, ResourceId, Source,
    SourceError, SourceId, StepId,
};

use crate::dashboard::Side;
use crate::handlers::gesture::{Phase, PointerGesture};
use crate::handlers::{PlanEditMsg, PointerMsg};
use crate::keys::Op;
use crate::library::Library;
use crate::library::search::SearchMsg;
use crate::library::shelf::{Grip, ShelfMsg};
use crate::media::youtube::Downloads;
use crate::mode::{Mode, ModeMsg};
use crate::plan::drag::{Carry, DragPayload, DragSource, DropTarget, Half};
use crate::plan::edit::NewStep;
use crate::plan::files::Store;
use crate::plan::track::Key;
use crate::{App, Clicked, Message, Shared, config};

/// An app booted against the empty home `home`, for the tests of what
/// is drawn of it as well as of what its handlers do.
/// An app with its home in `home`, planning: most tests make a plan.
pub(crate) fn app(home: &Path) -> App {
    let mut app = booted(home);
    let _ = app.update(Message::Mode(crate::mode::ModeMsg::Set(
        crate::mode::Mode::Plan,
    )));
    app
}

/// An app with its home in `home`, as it opens: in Show, with no plan.
pub(crate) fn booted(home: &Path) -> App {
    let env = |key: &str| (key == "HOME").then(|| home.display().to_string());
    let (config, status) = config::load(env);
    let engine = Shared(Arc::new(Engine::new()));
    let library = Shared(Library::start(engine.0.clone(), config.clone()));
    let downloads = Shared(Downloads::new(home.join("videos")));
    let store = Store::new(&home.join("data"));
    let (app, _) = App::boot(
        engine,
        library,
        Arc::new(status),
        config,
        downloads,
        store,
        None,
    );
    app
}

fn release() -> Message {
    Message::Pointer(PointerMsg::Button(None, false))
}

/// A new section of the library, pressed on.
fn carried(app: &App) -> Option<Carry> {
    let payload = DragPayload::NewStep(NewStep::Section);
    Some(Carry::new(
        payload,
        DragSource::Library,
        &app.engine.0.plan(),
    ))
}

#[test]
fn the_stage_windows_button_is_let_be() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let stage = window::Id::unique();
    app.windows.stage = Some(stage);
    app.windows.resizing = Some(Side::Left);
    let _ = app.update(Message::Pointer(PointerMsg::Button(Some(stage), false)));
    assert_eq!(
        app.windows.resizing,
        Some(Side::Left),
        "the stage's release"
    );
    let _ = app.update(release());
    assert_eq!(app.windows.resizing, None, "the dashboard's release");
}

#[test]
fn a_stage_window_let_go_of_while_it_opened_never_sizes_the_dashboard() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let size = app.windows.dashboard_size;
    let stray = window::Id::unique();
    let _ = app.update(Message::Window(crate::windows::WindowMsg::Resized(
        stray,
        Size::new(1920.0, 1080.0),
    )));
    assert_eq!(app.windows.dashboard_size, size);
    assert!(!app.windows.dashboard_open, "nor counts as the dashboard");
    // Nor does its pointer: a release there lets go of nothing here.
    app.windows.resizing = Some(Side::Left);
    let _ = app.update(Message::Pointer(PointerMsg::Button(Some(stray), false)));
    assert_eq!(app.windows.resizing, Some(Side::Left));
}

/// An app with a second screen for the stage, the projector, whatever
/// screens the machine running the test has.
fn with_projector(home: &Path) -> App {
    let mut app = app(home);
    app.windows.place = Some(crate::output::outputs::Place::Spare("HDMI-A-1".into()));
    app
}

/// Something that changes nothing, after which the windows are matched
/// to the mode again, as after any message.
fn settle(app: &mut App) {
    let _ = app.update(Message::Mods(iced::keyboard::Modifiers::default()));
}

/// Ends the show and goes back to planning: Ctrl+1 twice, as a hand
/// would.
fn end(app: &mut App) {
    for _ in 0..2 {
        let _ = app.update(Message::Key {
            op: Op::Mode(Mode::Plan),
            only_if_empty: false,
        });
    }
    assert_eq!(app.service.mode, Mode::Plan, "the show ended");
}

/// Starts a service on a plan of one step, through every check.
fn started(app: &mut App) {
    app.engine.0.add(None, "Prayer", Action::Blank);
    for _ in 0..2 {
        let _ = app.update(Message::Mode(ModeMsg::Start));
    }
    if app.service.starting.is_some() {
        let _ = app.update(Message::Mode(ModeMsg::StartAnyway));
    }
    assert!(app.plays_a_plan());
}

#[test]
fn the_stage_stays_open_after_the_service_until_it_is_closed_by_hand() {
    let home = tempfile::tempdir().unwrap();
    let mut app = with_projector(home.path());
    started(&mut app);
    let stage = app.windows.stage.expect("the stage opens for the service");
    end(&mut app);
    // The projector shows the empty stage, never the desktop.
    assert_eq!(app.windows.stage, Some(stage), "still open, planning");
    assert!(app.stage.program.is_none(), "and empty");
    assert!(!app.windows.stage_lost, "with no alarm");
    // Planning goes on: it stays.
    settle(&mut app);
    assert_eq!(app.windows.stage, Some(stage));
    // One press while planning closes it, and it stays closed.
    let _ = app.update(Message::Key {
        op: Op::Stage,
        only_if_empty: false,
    });
    assert_eq!(app.windows.stage, None, "closed by hand");
    settle(&mut app);
    assert_eq!(app.windows.stage, None);
    // The next service opens it again.
    started(&mut app);
    assert!(app.windows.stage.is_some());
}

#[test]
fn the_stage_stays_open_leaving_a_show_with_no_plan_for_planning() {
    let home = tempfile::tempdir().unwrap();
    let mut app = with_projector(home.path());
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Show)));
    let stage = app.windows.stage.expect("Show opens the stage");
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));
    assert_eq!(app.windows.stage, Some(stage));
}

#[test]
fn a_stage_closed_from_outside_after_the_service_stays_closed() {
    let home = tempfile::tempdir().unwrap();
    let mut app = with_projector(home.path());
    started(&mut app);
    let stage = app.windows.stage.unwrap();
    end(&mut app);
    let _ = app.update(Message::Window(crate::windows::WindowMsg::Closed(stage)));
    assert_eq!(app.windows.stage, None);
    settle(&mut app);
    assert_eq!(app.windows.stage, None, "not opened again while planning");
}

#[test]
fn a_stage_closed_by_hand_in_a_service_stays_closed_once_it_ends() {
    let home = tempfile::tempdir().unwrap();
    let mut app = with_projector(home.path());
    started(&mut app);
    for _ in 0..2 {
        let _ = app.update(Message::Key {
            op: Op::Stage,
            only_if_empty: false,
        });
    }
    assert_eq!(app.windows.stage, None, "closed with two presses");
    end(&mut app);
    assert_eq!(app.windows.stage, None, "planning doesn't open it");
}

#[test]
fn a_stage_let_go_of_while_opening_after_the_service_still_closes() {
    let home = tempfile::tempdir().unwrap();
    let mut app = with_projector(home.path());
    started(&mut app);
    let stage = app.windows.stage.unwrap();
    end(&mut app);
    // Closed by hand before iced said it was open: when it does, it goes.
    let _ = app.update(Message::Key {
        op: Op::Stage,
        only_if_empty: false,
    });
    assert_eq!(app.windows.stage, None);
    assert_eq!(app.windows.role(stage), crate::windows::Role::Stray);
    let task = app.update(Message::Window(crate::windows::WindowMsg::Opened(stage)));
    assert!(task.units() > 0, "it is closed");
}

#[test]
fn opening_in_show_where_the_screens_cant_be_listed_waits_to_open_the_stage() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    // The stage may be the only screen: opening in Show leaves it be.
    app.windows.place = None;
    settle(&mut app);
    assert_eq!(app.windows.stage, None, "nothing shown yet");
    assert!(app.unplanned());
    // Something shown opens it.
    app.engine.0.show_now(Arc::new(hymn(home.path())));
    feed(&mut app);
    settle(&mut app);
    assert!(app.windows.stage.is_some(), "it opens for what is shown");
    // Open, it stays: through the stage cleared, and the show ended.
    app.engine.0.clear();
    feed(&mut app);
    settle(&mut app);
    assert!(app.windows.stage.is_some(), "cleared, the stage stays");
    for _ in 0..2 {
        let _ = app.update(Message::Mode(ModeMsg::End));
    }
    feed(&mut app);
    settle(&mut app);
    assert!(app.windows.stage.is_some(), "ended, the stage stays");
    assert!(!app.windows.stage_lost, "with no alarm");
}

#[test]
fn quitting_a_show_with_no_plan_is_no_crash_to_pick_up() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    app.engine.0.show_now(Arc::new(hymn(home.path())));
    let _ = app.leave();
    drop(app);
    let again = booted(home.path());
    assert!(!again.engine.0.waits_to_pick_up(), "a quit, not a crash");
    assert!(again.unplanned());
    // What it grew went with it, as its log says: it isn't asked about.
    assert!(again.service.waiting.is_empty());
    let shows = lantern_engine::ShowStore::new(home.path().join("data").join("shows"));
    let ids = shows.ids().unwrap();
    let (left, _) = shows.open(ids.last().unwrap()).unwrap();
    assert!(
        matches!(
            left.events().last().map(|event| &event.kind),
            Some(lantern_engine::EventKind::LetGo)
        ),
        "{:?}",
        left.events().last()
    );
}

/// What is held from the desktop: notifications, and the screens on.
fn held(app: &App) -> (bool, bool) {
    (app.windows.desktop.quiet(), app.windows.desktop.awake())
}

/// Whether one close of the dashboard quits, rather than asking again.
fn one_close_quits(app: &mut App) -> bool {
    let dashboard = app.windows.dashboard;
    let _ = app.update(Message::Window(crate::windows::WindowMsg::CloseAsked(
        dashboard,
    )));
    app.windows.leaving
}

#[test]
fn the_stage_left_up_after_a_service_is_in_front_of_the_room_until_it_is_closed() {
    let home = tempfile::tempdir().unwrap();
    let mut app = with_projector(home.path());
    assert_eq!(held(&app), (false, false), "planning, no stage");
    started(&mut app);
    assert_eq!(held(&app), (true, true), "a service");
    // End: Lantern goes on in Show with no plan, the stage up and empty.
    for _ in 0..2 {
        let _ = app.update(Message::Mode(ModeMsg::End));
    }
    feed(&mut app);
    settle(&mut app);
    assert!(app.windows.stage.is_some() && app.stage.program.is_none());
    assert_eq!(
        (held(&app), one_close_quits(&mut app)),
        ((true, true), false),
        "after End: notifications wait, the screens stay on, one close asks again"
    );
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));
    assert_eq!(held(&app), (true, true), "planning, its stage still up");
    let _ = app.update(Message::Key {
        op: Op::Stage,
        only_if_empty: false,
    });
    assert_eq!(held(&app), (false, false), "the stage closed by hand");
}

#[test]
fn a_stage_no_show_has_used_is_not_in_front_of_the_room_while_planning() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    // The preferred screen is connected: the stage is up from the start.
    app.windows.place = Some(crate::output::outputs::Place::Preferred("HDMI-A-1".into()));
    settle(&mut app);
    assert!(app.windows.stage.is_some());
    assert!(app.windows.desktop.quiet(), "in Show it is");
    // Planning on a weekday, with nothing ever shown on it.
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));
    assert!(
        app.windows.stage.is_some(),
        "the preferred screen keeps it up"
    );
    assert_eq!(
        (held(&app), one_close_quits(&mut app)),
        ((false, false), true),
        "nothing held for planning, and one close quits"
    );
}

/// The lines `file` holds once it holds `count`, or after ten seconds.
#[cfg(unix)]
fn lines_once(file: &Path, count: usize) -> Vec<String> {
    let until = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if text.lines().count() >= count || std::time::Instant::now() > until {
            return text.lines().map(str::to_string).collect();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
#[test]
fn the_showing_commands_take_effect_in_the_order_they_were_asked_for() {
    let home = tempfile::tempdir().unwrap();
    let mut app = with_projector(home.path());
    let said = home.path().join("said");
    // The end command is the slower: run side by side, the start asked
    // right after it would land first, and the end would undo it.
    app.config.on_service_start = Some(format!("echo start >> '{}'", said.display()));
    app.config.on_service_end = Some(format!("sleep 0.5; echo end >> '{}'", said.display()));
    started(&mut app);
    for _ in 0..2 {
        let _ = app.update(Message::Mode(ModeMsg::End));
    }
    // F7 three times at once: closed, as asked twice in Show, then open.
    for _ in 0..3 {
        let _ = app.update(Message::Key {
            op: Op::Stage,
            only_if_empty: false,
        });
    }
    assert!(app.windows.desktop.quiet(), "held again, the stage up");
    assert_eq!(lines_once(&said, 3), ["start", "end", "start"]);
}

#[test]
fn a_release_lets_go_of_a_seam_before_what_the_library_carries() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.windows.resizing = Some(Side::Right);
    app.carry = carried(&app);
    let _ = app.update(release());
    assert_eq!(app.windows.resizing, None, "the seam goes first");
    assert!(app.carry.is_some(), "what is carried waits");
    let _ = app.update(release());
    assert!(app.carry.is_none(), "then what is carried");
}

#[test]
fn a_release_lets_go_of_what_the_library_carries_before_a_sections_head() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let section = app.engine.0.edit_plan(|plan| {
        plan.push("A", Action::Blank);
        plan.section("Music", None)
    });
    app.plan_edit.head = Some((section, app.engine.0.plan(), false));
    app.carry = carried(&app);
    let _ = app.update(release());
    assert!(app.carry.is_none(), "what is carried goes first");
    assert!(app.plan_edit.head.is_some(), "the head waits");
    let _ = app.update(release());
    assert!(app.plan_edit.head.is_none(), "then the head");
}

/// The plan's list as if it had been drawn 400 wide and 600 tall at the
/// window's corner, with a row 40 tall for each of `steps`, one under
/// the other from its top. The pane shows the plan's steps: an app
/// started with no plan to reopen shows the saved plans.
fn laid_out(app: &mut App, steps: &[StepId]) {
    app.plan_files.plans.mode = crate::plan::files::Mode::Steps;
    let rect = |y: f32, tall: f32| Rectangle::new(Point::new(0.0, y), Size::new(400.0, tall));
    let mut places = app.rail.places.borrow_mut();
    places.insert(Key::PlanView, rect(0.0, 600.0));
    for (n, id) in steps.iter().enumerate() {
        places.insert(Key::Whole(*id), rect(40.0 * n as f32, 40.0));
    }
    app.plan_rows
        .replace(steps.iter().map(|id| Key::Whole(*id)).collect());
}

/// Presses on the library's Black screen and pulls it to `to`.
fn pull_black_screen(app: &mut App, to: Point) {
    app.shelf.hover = Some(Grip::New(NewStep::BlackScreen));
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    let _ = app.update(cursor(Point::new(900.0, 300.0)));
    let _ = app.update(cursor(to));
}

fn cursor(at: Point) -> Message {
    Message::Pointer(PointerMsg::Cursor(None, at))
}

/// What the row of the library's Black screen tells when it is clicked.
fn black_screen_clicked() -> Message {
    Message::Shelf(ShelfMsg::Add(NewStep::BlackScreen))
}

fn labels(app: &App) -> Vec<String> {
    let plan = app.engine.0.plan();
    plan.steps().iter().map(|step| step.label.clone()).collect()
}

#[test]
fn a_step_of_the_library_pressed_and_let_go_is_added() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    laid_out(&mut app, &[]);
    app.shelf.hover = Some(Grip::New(NewStep::BlackScreen));
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    assert_eq!(
        app.gesture(),
        Some((PointerGesture::Carry, Phase::Armed)),
        "held, and a click still"
    );
    // A shaky hand: not as far as its slop.
    let _ = app.update(cursor(Point::new(900.0, 300.0)));
    let _ = app.update(cursor(Point::new(903.0, 301.0)));
    assert!(!app.is_gesture_active());
    let _ = app.update(black_screen_clicked());
    let _ = app.update(release());
    assert_eq!(labels(&app), ["Black screen"], "added once, by its click");
    assert_eq!(app.gesture(), None);
}

#[test]
fn a_step_of_the_library_pulled_into_an_empty_plan_lands_in_it_once() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    laid_out(&mut app, &[]);
    pull_black_screen(&mut app, Point::new(200.0, 300.0));
    assert_eq!(app.gesture(), Some((PointerGesture::Carry, Phase::Active)));
    assert_eq!(
        app.carry.as_ref().and_then(|held| held.target()),
        Some(DropTarget::EmptyPlan)
    );
    assert_eq!(app.carry_gap().map(|(at, ..)| at), Some(0));
    let _ = app.update(release());
    assert_eq!(labels(&app), ["Black screen"], "let go, it is in the plan");
    // Its row tells no click for a press that was pulled.
    let _ = app.update(black_screen_clicked());
    assert_eq!(labels(&app), ["Black screen"]);
}

#[test]
fn a_step_of_the_library_pulled_and_let_go_on_its_own_row_adds_nothing() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    laid_out(&mut app, &[]);
    // Out over the plan and back to the library: past its slop.
    pull_black_screen(&mut app, Point::new(200.0, 300.0));
    let _ = app.update(Message::Pointer(PointerMsg::LeftPlan));
    let _ = app.update(cursor(Point::new(900.0, 302.0)));
    // The row's click is told before the button's coming up, as iced
    // tells them.
    let _ = app.update(black_screen_clicked());
    let _ = app.update(release());
    assert!(
        labels(&app).is_empty(),
        "neither clicked nor let go in the plan"
    );
    // The next press there is a click again.
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    let _ = app.update(black_screen_clicked());
    let _ = app.update(release());
    assert_eq!(labels(&app), ["Black screen"]);
}

#[test]
fn what_the_library_carries_lands_under_the_last_row_and_between_rows() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let (a, b) = app
        .engine
        .0
        .edit_plan(|plan| (plan.push("A", Action::Note), plan.push("B", Action::Note)));
    laid_out(&mut app, &[a, b]);
    // Under B, where "+ Add a section" and the pane's empty room are.
    pull_black_screen(&mut app, Point::new(200.0, 400.0));
    assert_eq!(
        app.carry.as_ref().and_then(|held| held.target()),
        Some(DropTarget::EndOfPlan)
    );
    let _ = app.update(release());
    assert_eq!(labels(&app), ["A", "B", "Black screen"]);
    // On B's upper half: between A and B.
    pull_black_screen(&mut app, Point::new(200.0, 45.0));
    assert_eq!(
        app.carry.as_ref().and_then(|held| held.target()),
        Some(DropTarget::Before(b))
    );
    let _ = app.update(release());
    assert_eq!(labels(&app), ["A", "Black screen", "B", "Black screen"]);
    // Off the list, it lands nowhere.
    pull_black_screen(&mut app, Point::new(200.0, 45.0));
    let _ = app.update(cursor(Point::new(700.0, 45.0)));
    assert_eq!(app.carry_gap().map(|(at, ..)| at), None);
    let _ = app.update(release());
    assert_eq!(labels(&app).len(), 4);
}

#[test]
fn what_the_library_carries_into_an_empty_section_is_in_it() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let (notices, after) = app.engine.0.edit_plan(|plan| {
        let notices = plan.section("Notices", None);
        let after = plan.push("After", Action::Note);
        // Notices ends at its own header: After is not in it.
        plan.reach_section(notices, Some(notices)).unwrap();
        (notices, after)
    });
    assert!(app.engine.0.plan().within(1).is_empty(), "After is outside");
    // Notices' header, its empty place, then After.
    laid_out(&mut app, &[notices]);
    {
        let rect = |y: f32, tall: f32| Rectangle::new(Point::new(0.0, y), Size::new(400.0, tall));
        let mut places = app.rail.places.borrow_mut();
        places.insert(Key::Place(notices), rect(40.0, 50.0));
        places.insert(Key::Whole(after), rect(90.0, 40.0));
    }
    app.plan_rows.replace(vec![
        Key::Whole(notices),
        Key::Place(notices),
        Key::Whole(after),
    ]);
    pull_black_screen(&mut app, Point::new(200.0, 70.0));
    assert_eq!(
        app.carry_gap(),
        Some((1, 1, Some(notices))),
        "the place opens in Notices, a level in"
    );
    let _ = app.update(release());
    assert_eq!(labels(&app), ["Notices", "Black screen", "After"]);
    let plan = app.engine.0.plan();
    assert_eq!(plan.within(1), [notices], "in the section it was let go in");
    assert!(plan.within(2).is_empty(), "After is where it was");
}

#[test]
fn a_row_carried_under_every_row_lands_at_the_plans_end() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let (a, b, c) = app.engine.0.edit_plan(|plan| {
        (
            plan.push("A", Action::Note),
            plan.push("B", Action::Note),
            plan.push("C", Action::Note),
        )
    });
    laid_out(&mut app, &[a, b, c]);
    let hover = |row| Message::Pointer(PointerMsg::Hover(row));
    let _ = app.update(hover(Some((a, Half::Upper))));
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    let _ = app.update(cursor(Point::new(200.0, 10.0)));
    let _ = app.update(cursor(Point::new(200.0, 60.0)));
    // A is out of the list while it is carried: B and C are its rows.
    laid_out(&mut app, &[b, c]);
    // Off A's row, under C, with no row under the pointer.
    let _ = app.update(Message::Pointer(PointerMsg::Unhover(a)));
    let _ = app.update(cursor(Point::new(200.0, 300.0)));
    assert_eq!(app.carry.as_ref().and_then(|drag| drag.landing), Some(2));
    let _ = app.update(release());
    assert_eq!(labels(&app), ["B", "C", "A"]);
}

#[test]
fn what_a_row_offers_under_the_pointer_steps_aside_once_something_is_pulled() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let (a, b) = app
        .engine
        .0
        .edit_plan(|plan| (plan.push("A", Action::Note), plan.push("B", Action::Note)));
    assert_eq!(app.gesture(), None);
    assert!(!app.is_gesture_active());
    // A row pressed is a click still: what it offers stays to be pressed.
    let _ = app.update(Message::Pointer(PointerMsg::Hover(Some((a, Half::Upper)))));
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    assert_eq!(app.gesture(), Some((PointerGesture::Carry, Phase::Armed)));
    assert!(!app.is_gesture_active());
    // Pulled past its slop it is carried.
    let _ = app.update(cursor(Point::new(200.0, 10.0)));
    let _ = app.update(cursor(Point::new(200.0, 60.0)));
    assert_eq!(app.gesture(), Some((PointerGesture::Carry, Phase::Active)));
    assert!(app.is_gesture_active());
    let _ = app.update(release());
    assert!(!app.is_gesture_active());
    // Something of the library the same.
    app.carry = carried(&app);
    assert_eq!(app.gesture(), Some((PointerGesture::Carry, Phase::Armed)));
    assert!(!app.is_gesture_active());
    let _ = app.update(cursor(Point::new(900.0, 300.0)));
    let _ = app.update(cursor(Point::new(600.0, 300.0)));
    assert!(app.is_gesture_active());
    // A pane's seam is pulled from the first, and comes before it.
    app.windows.resizing = Some(Side::Left);
    assert_eq!(app.gesture(), Some((PointerGesture::Seam, Phase::Active)));
    let _ = app.update(release());
    let _ = app.update(release());
    assert_eq!(app.gesture(), None);
    // A dot of the rail is a click until it is pulled; a section's foot
    // is pulled from the first.
    app.rail.pull = Some(crate::plan::rail::Pull::new(b, None));
    assert_eq!(app.gesture(), Some((PointerGesture::Pull, Phase::Armed)));
    assert!(!app.is_gesture_active());
    app.rail.pull = None;
    app.plan_edit.foot = Some((a, None));
    assert_eq!(app.gesture(), Some((PointerGesture::Foot, Phase::Active)));
    assert!(app.is_gesture_active());
}

#[test]
fn the_target_is_kept_as_typed_until_it_reads_as_a_length() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let _ = app.update(Message::PlanEdit(PlanEditMsg::EditTarget));
    assert_eq!(app.plan_edit.target_typed.as_deref(), Some(""));
    let _ = app.update(Message::PlanEdit(PlanEditMsg::PlanTarget("1:30".into())));
    assert_eq!(app.plan_edit.target_typed.as_deref(), Some("1:30"));
    assert_eq!(app.engine.0.plan().target, Some(Duration::from_secs(90)));
    let _ = app.update(Message::PlanEdit(PlanEditMsg::PlanTarget("1:3x".into())));
    assert_eq!(
        app.plan_edit.target_typed.as_deref(),
        Some("1:30"),
        "a letter is not taken"
    );
    let _ = app.update(Message::PlanEdit(PlanEditMsg::TargetDone));
    assert_eq!(app.plan_edit.target_typed, None);
    assert_eq!(app.engine.0.plan().target, Some(Duration::from_secs(90)));
}

#[test]
fn a_length_field_takes_only_what_a_length_is_made_of() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let step = app.engine.0.edit_plan(|plan| plan.push("A", Action::Blank));
    let _ = app.update(Message::PlanEdit(PlanEditMsg::Length(step, "4:x".into())));
    assert!(!app.plan_edit.drafts.contains_key(&step), "refused whole");
    let _ = app.update(Message::PlanEdit(PlanEditMsg::Length(step, "4:".into())));
    assert_eq!(
        app.plan_edit.drafts.get(&step).map(String::as_str),
        Some("4:")
    );
}

#[test]
fn the_plan_is_looked_at_again_only_when_it_has_changed() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let prayer = app.engine.0.add(None, "Prayer", Action::Blank);
    app.sync_parts();
    app.sync_changed();
    let revision = Some(app.engine.0.plan_revision());
    assert_eq!((app.parts_at, app.seen_at), (revision, revision));
    assert!(app.seen.1.contains_key(&prayer));

    // The same plan: what was seen is left as it is, not taken again.
    app.seen.1.clear();
    app.sync_changed();
    assert!(app.seen.1.is_empty());

    let hymn = app.engine.0.add(None, "Hymn", Action::Blank);
    app.sync_changed();
    assert!(app.seen.1.contains_key(&prayer) && app.seen.1.contains_key(&hymn));
}

#[test]
fn a_rehearsal_walks_the_plan_with_the_selection_and_ends_after_the_last() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let prayer = app.engine.0.add(None, "Prayer", Action::Blank);
    let hymn = app.engine.0.add(None, "Hymn", Action::Blank);
    let mode = |message| Message::Mode(message);

    let _ = app.update(mode(ModeMsg::Rehearse(None)));
    assert_eq!(app.selected, Some(prayer));
    assert!(app.rehearsed_part(prayer).is_some() && app.rehearsed_part(hymn).is_none());
    let _ = app.update(mode(ModeMsg::RehearsePause));
    let _ = app.update(mode(ModeMsg::RehearseSpeed));
    let rehearsal = app.service.rehearsal.as_ref().unwrap();
    assert!(rehearsal.paused() && rehearsal.speed() == 4);

    let _ = app.update(mode(ModeMsg::RehearseNext));
    assert_eq!(app.selected, Some(hymn));
    let _ = app.update(mode(ModeMsg::RehearseNext));
    assert!(app.service.rehearsal.is_none());
    assert!(matches!(app.service.rehearsed, Some((None, _))));

    // Asked for again while it runs, it stops.
    let _ = app.update(mode(ModeMsg::Rehearse(None)));
    let _ = app.update(mode(ModeMsg::Rehearse(None)));
    assert!(app.service.rehearsal.is_none() && app.service.rehearsed.is_none());
}

/// What the stage feed would bring the app after each change.
fn feed(app: &mut App) {
    app.stage = app.engine.0.stage();
}

/// A video picked on YouTube's site, listed in the search, then picked
/// there and so previewed.
fn pick_a_result(app: &mut App) {
    let _ = app.update(Message::Search(SearchMsg::Picked("dQw4w9WgXcQ".into())));
    let id = app.searching.search.groups()[0].hits[0].id.clone();
    let _ = app.update(Message::Search(SearchMsg::Pick(id)));
    feed(app);
    assert!(app.search_previews(), "the search shows its pick");
}

#[test]
fn a_new_query_lets_go_of_the_last_pick_and_its_preview() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let _ = app.op(Op::Search);
    pick_a_result(&mut app);
    let _ = app.update(Message::Search(SearchMsg::Query("nothing like it".into())));
    feed(&mut app);
    assert!(
        app.engine.0.stage().preview.is_none(),
        "nothing left to show"
    );
    assert!(!app.search_previews(), "no Show now under what's not found");
}

/// A sound file in `home`, as the library has it.
fn hymn(home: &Path) -> Resource {
    let path = home.join("hymn.mp3");
    std::fs::write(&path, b"").unwrap();
    let source = SourceId::new("test").unwrap();
    Resource::new(
        ResourceId::new(&source, "hymn"),
        "Hymn",
        Kind::Audio,
        Location::File(path),
    )
}

#[test]
fn playing_the_plan_is_asked_twice_and_waits_at_the_first_step() {
    type Ask = fn() -> Message;
    let ways: [(&str, Ask); 1] = [("Play the plan", || Message::Mode(ModeMsg::Start))];
    for (way, ask) in ways {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let hymn = hymn(home.path());
        let first = app.engine.0.add_resource(None, &hymn);
        app.engine.0.add(None, "Prayer", Action::Blank);

        let _ = app.update(ask());
        assert_eq!(app.service.mode, Mode::Plan, "{way}: one ask only arms");
        assert!(app.service.arming_start.is_armed(std::time::Instant::now()));
        let _ = app.update(ask());
        if app.service.starting.is_some() {
            let _ = app.update(Message::Mode(ModeMsg::StartAnyway));
        }
        assert!(app.plays_a_plan(), "{way}: asked twice, it starts");

        // Waiting at the first step: nothing on the projector, no sound.
        feed(&mut app);
        assert!(app.waiting_to_begin(), "{way}");
        assert_eq!(app.engine.0.current_step(), None, "{way}");
        assert_eq!(app.engine.0.up_next().map(|step| step.id), Some(first));
        let stage = app.engine.0.stage();
        assert!(
            stage.program.is_none() && stage.bed.is_none() && stage.track.is_none(),
            "{way}: nothing plays until the operator begins"
        );
        assert!(!app.stage_sounds(), "{way}");

        // Begun: the first step goes on.
        let _ = app.update(Message::Key {
            op: Op::Next,
            only_if_empty: false,
        });
        feed(&mut app);
        assert!(!app.waiting_to_begin(), "{way}");
        assert_eq!(app.engine.0.current_step().map(|step| step.id), Some(first));
        assert_eq!(
            app.stage
                .program
                .as_ref()
                .map(|scene| scene.resource.id.clone()),
            Some(hymn.id.clone()),
            "{way}"
        );
    }
}

#[test]
fn a_script_starts_the_service_as_a_hand_would_and_it_waits_too() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add_resource(None, &hymn(home.path()));
    let _ = app.update(Message::Script(crate::script::Ui::Mode("start".into())));
    assert!(app.plays_a_plan());
    assert!(app.waiting_to_begin());
    assert!(app.engine.0.stage().program.is_none());
}

#[test]
fn a_plan_plays_only_from_plan_and_with_a_step() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    for _ in 0..2 {
        let _ = app.update(Message::Mode(ModeMsg::Start));
    }
    assert_eq!(app.service.mode, Mode::Plan, "nothing to run yet");
    app.engine.0.add(None, "Prayer", Action::Blank);
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Show)));
    for _ in 0..2 {
        let _ = app.update(Message::Mode(ModeMsg::Start));
    }
    assert!(app.unplanned(), "a plan is played from Plan");
}

#[test]
fn closing_the_search_in_a_run_brings_up_next_back() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add(None, "Prayer", Action::Blank);
    app.engine.0.add(None, "Hymn", Action::Blank);
    let _ = app.start_service();
    assert!(app.plays_a_plan());
    let _ = app.op(Op::Search);
    pick_a_result(&mut app);
    assert!(!app.next_previews(), "up next stays while searching");
    let _ = app.op(Op::ClearSearch);
    feed(&mut app);
    assert!(!app.searching(), "the empty box closes");
    assert!(!app.next_previews(), "up next, not the pick");
}

/// A picture on disk in `home`, as the library has it.
fn still(home: &Path, title: &str) -> Resource {
    let path = home.join(format!("{title}.png"));
    std::fs::write(&path, b"").unwrap();
    let source = SourceId::new("test").unwrap();
    Resource::new(
        ResourceId::new(&source, title),
        title,
        Kind::Image,
        Location::File(path),
    )
}

fn key(app: &mut App, op: Op) {
    let _ = app.update(Message::Key {
        op,
        only_if_empty: false,
    });
    feed(app);
}

fn previewed(app: &App) -> Option<String> {
    app.engine
        .0
        .stage()
        .preview
        .map(|scene| scene.resource.title.clone())
}

#[test]
fn a_step_removed_while_planning_takes_its_preview_with_it() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    let cross = app
        .engine
        .0
        .add_resource(None, &still(home.path(), "Cross"));
    let _ = app.update(Message::PlanEdit(PlanEditMsg::Select(cross)));
    assert_eq!(previewed(&app).as_deref(), Some("Cross"));

    key(&mut app, Op::RemoveStep);
    assert_eq!(previewed(&app), None, "no Add for a step that is gone");
    key(&mut app, Op::Undo);
    assert_eq!(previewed(&app), None, "it comes back unselected");
}

#[test]
fn a_step_lined_up_over_a_library_pick_lets_the_pick_go() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let photo = app
        .engine
        .0
        .add_resource(None, &still(home.path(), "Photo"));
    let _ = app.update(Message::PlanEdit(PlanEditMsg::Select(photo)));
    // Portrait picked in the library, as a click on its row does.
    let portrait = still(home.path(), "Portrait");
    app.shelf.pick = Some(portrait.id.clone());
    app.engine.0.preview(Arc::new(portrait));

    key(&mut app, Op::Duplicate);
    assert_eq!(previewed(&app).as_deref(), Some("Photo"), "the copy");
    assert_eq!(app.shelf.pick, None, "the library pick is let go");
    key(&mut app, Op::Undo);
    assert_eq!(previewed(&app), None, "no Add for the copy undone");
}

#[test]
fn a_step_removed_in_a_run_gives_up_next_back() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    let cross = app
        .engine
        .0
        .add_resource(None, &still(home.path(), "Cross"));
    let _ = app.start_service();
    assert!(app.plays_a_plan());
    key(&mut app, Op::Unlock);
    let _ = app.update(Message::PlanEdit(PlanEditMsg::Select(cross)));
    feed(&mut app);
    assert!(app.next_previews(), "the step clicked is looked at");

    key(&mut app, Op::RemoveStep);
    assert_eq!(previewed(&app), None, "no Show now for a step that is gone");
    assert!(!app.next_previews(), "up next is back");
    key(&mut app, Op::Undo);
    assert!(!app.next_previews(), "and stays once the step is back");
}

#[test]
fn an_empty_search_never_offers_the_selected_steps_acts() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let source = lantern_engine::SourceId::new("youtube").unwrap();
    let video = Arc::new(lantern_source_link::youtube_video(&source, "dQw4w9WgXcQ"));
    let step = app.engine.0.add(
        None,
        "Song",
        Action::Show {
            resource: (*video).clone(),
        },
    );
    app.selected = Some(step);
    app.engine.0.preview(video);
    feed(&mut app);
    let _ = app.op(Op::Search);
    assert!(app.searching.search.query.is_empty());
    assert!(
        !app.search_previews(),
        "the panel shows no step, so no Remove"
    );
}

#[test]
fn the_phone_gets_a_sections_time_exact_not_rough() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let mut plan = lantern_engine::Plan::new("Sunday");
    plan.section("Sermon", Some(Duration::from_secs(240)));
    plan.section("Open", None);
    let [sermon, open] = plan.steps() else {
        panic!("two sections")
    };
    assert_eq!(app.remote_detail(sermon), "4:00");
    assert_eq!(app.remote_detail(open), "");
}

/// Files on disk, each found in a folder: what the local folders give
/// the library.
struct OnDisk(SourceId, Vec<Resource>);

impl Source for OnDisk {
    fn id(&self) -> &SourceId {
        &self.0
    }
    fn name(&self) -> &str {
        "on disk"
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities::INDEXED
    }
    fn scan(&self) -> Result<Vec<Resource>, SourceError> {
        Ok(self.1.clone())
    }
}

/// Puts the files `titles` in the library, found in `folder`, and has
/// the library's tree read them.
fn shelve(app: &mut App, folder: &FolderPath, titles: &[&str]) {
    let source = SourceId::new("disk").unwrap();
    let files = titles
        .iter()
        .map(|title| {
            Resource::new(
                ResourceId::new(&source, title),
                *title,
                Kind::Image,
                Location::File(format!("/media/{title}.jpg").into()),
            )
            .with_folder(folder.clone())
        })
        .collect();
    app.engine.0.add_source(OnDisk(source, files)).unwrap();
    app.engine.0.reindex();
    app.shelf.read = None;
    app.sync_shelf();
    assert_eq!(
        app.shelf_folder_files(folder).len(),
        titles.len(),
        "the tree has them under their folder"
    );
}

/// Presses on the row of `folder` in the library's tree and pulls it to
/// `to`.
fn pull_folder(app: &mut App, folder: &FolderPath, to: Point) {
    app.shelf.hover = Some(Grip::Folder(folder.clone()));
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    let _ = app.update(cursor(Point::new(900.0, 300.0)));
    let _ = app.update(cursor(to));
}

/// What a folder's row of the library tells when it is clicked.
fn folder_clicked(key: &str) -> Message {
    Message::Shelf(ShelfMsg::Fold(key.to_string()))
}

/// Each row of the plan with the sections it is in, by their names,
/// outermost first.
fn held_by(app: &App) -> Vec<(String, Vec<String>)> {
    let plan = app.engine.0.plan();
    let name = |id: StepId| plan.get(id).unwrap().label.clone();
    (0..plan.len())
        .map(|at| {
            let within = plan.within(at).into_iter().map(name).collect();
            (plan.steps()[at].label.clone(), within)
        })
        .collect()
}

fn row(label: &str, within: &[&str]) -> (String, Vec<String>) {
    let within = within.iter().map(|name| name.to_string()).collect();
    (label.to_string(), within)
}

#[test]
fn a_folder_of_the_library_clicked_opens_and_closes() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let hymns = FolderPath::new("Hymns");
    shelve(&mut app, &hymns, &["One", "Two"]);
    laid_out(&mut app, &[]);
    app.shelf.hover = Some(Grip::Folder(hymns.clone()));
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    assert_eq!(
        app.gesture(),
        Some((PointerGesture::Carry, Phase::Armed)),
        "held, and a click still"
    );
    // A shaky hand: not as far as its slop.
    let _ = app.update(cursor(Point::new(900.0, 300.0)));
    let _ = app.update(cursor(Point::new(903.0, 301.0)));
    assert!(!app.is_gesture_active());
    let _ = app.update(folder_clicked("Hymns"));
    let _ = app.update(release());
    assert!(app.shelf.open.contains("Hymns"), "it opens");
    assert!(labels(&app).is_empty(), "and nothing goes into the plan");
    assert_eq!(app.gesture(), None);
    // Clicked again, it closes.
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    let _ = app.update(folder_clicked("Hymns"));
    let _ = app.update(release());
    assert!(!app.shelf.open.contains("Hymns"), "it closes");
    assert!(labels(&app).is_empty());
}

#[test]
fn a_folder_of_the_library_pulled_is_carried_and_does_not_open() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let folder = FolderPath::new("Sem-Consagración");
    shelve(
        &mut app,
        &folder,
        &["H1", "H2", "H3", "H4", "H5", "H6", "H7"],
    );
    laid_out(&mut app, &[]);
    pull_folder(&mut app, &folder, Point::new(200.0, 300.0));
    assert_eq!(app.gesture(), Some((PointerGesture::Carry, Phase::Active)));
    let carried = app.carry.as_ref().expect("it is held");
    assert!(
        matches!(&carried.payload, DragPayload::Folder { folder: held, items } if *held == folder && items.len() == 7),
        "the folder, with its files"
    );
    assert_eq!(
        carried.payload.title(&app.engine.0.plan()),
        "Sem-Consagración (7)",
        "what follows the pointer says its name and how many"
    );
    assert_eq!(carried.target(), Some(DropTarget::EmptyPlan));
    // Back over its own row and let go there: the row tells a click,
    // before the button's coming up, as iced tells them. It was pulled:
    // no click, so it stays closed, and nothing lands off the plan.
    let _ = app.update(Message::Pointer(PointerMsg::LeftPlan));
    let _ = app.update(cursor(Point::new(900.0, 302.0)));
    let _ = app.update(folder_clicked("Sem-Consagración"));
    let _ = app.update(release());
    assert!(app.shelf.open.is_empty(), "pulled, it does not open");
    assert!(
        labels(&app).is_empty(),
        "let go off the plan, nothing lands"
    );
    // Or the button's coming up first, over the plan, then a click.
    pull_folder(&mut app, &folder, Point::new(200.0, 300.0));
    let _ = app.update(release());
    let _ = app.update(folder_clicked("Sem-Consagración"));
    assert!(app.shelf.open.is_empty(), "still closed");
    assert_eq!(labels(&app).len(), 8, "let go on the plan, it is in it");
    // The next press on its row is a click again.
    app.shelf.hover = Some(Grip::Folder(folder.clone()));
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    let _ = app.update(folder_clicked("Sem-Consagración"));
    let _ = app.update(release());
    assert!(app.shelf.open.contains("Sem-Consagración"));
    assert_eq!(labels(&app).len(), 8);
}

#[test]
fn a_folder_let_go_on_an_empty_plan_is_a_section_named_for_it_with_its_files() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let folder = FolderPath::new("Música").child("Sem-Consagración");
    shelve(&mut app, &folder, &["Himno 1", "Himno 2", "Himno 10"]);
    laid_out(&mut app, &[]);
    pull_folder(&mut app, &folder, Point::new(200.0, 300.0));
    assert_eq!(app.carry_gap(), Some((0, 0, None)));
    let _ = app.update(release());
    assert_eq!(
        held_by(&app),
        [
            row("Sem-Consagración", &[]),
            row("Himno 1", &["Sem-Consagración"]),
            row("Himno 2", &["Sem-Consagración"]),
            row("Himno 10", &["Sem-Consagración"]),
        ],
        "named for the folder itself, not the folders it is in"
    );
    let plan = app.engine.0.plan();
    assert!(plan.steps()[0].is_section());
    assert_eq!(
        app.selected,
        Some(plan.steps()[0].id),
        "its heading is selected"
    );
    assert_eq!(app.gesture(), None);
    // One edit: Ctrl+Z takes the section and its files back together.
    assert_eq!(app.engine.0.undo_label().as_deref(), Some("Add folder"));
    assert!(
        app.engine
            .0
            .plan_before_edit()
            .is_some_and(|plan| plan.is_empty())
    );
    assert!(app.engine.0.undo().is_some());
    assert!(app.engine.0.plan().is_empty(), "all of it in one undo");
}

#[test]
fn a_folder_let_go_under_the_last_row_is_a_section_after_what_is_there() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let (a, b) = app
        .engine
        .0
        .edit_plan(|plan| (plan.push("A", Action::Note), plan.push("B", Action::Note)));
    let songs = FolderPath::new("Songs");
    shelve(&mut app, &songs, &["One", "Two"]);
    laid_out(&mut app, &[a, b]);
    // Under B, in the pane's empty room.
    pull_folder(&mut app, &songs, Point::new(200.0, 400.0));
    assert_eq!(
        app.carry.as_ref().and_then(|held| held.target()),
        Some(DropTarget::EndOfPlan)
    );
    let _ = app.update(release());
    assert_eq!(
        held_by(&app),
        [
            row("A", &[]),
            row("B", &[]),
            row("Songs", &[]),
            row("One", &["Songs"]),
            row("Two", &["Songs"]),
        ],
        "A and B are in no section; Songs holds its own two"
    );
    // Let go under the last row again: the next section, beside Songs
    // and not a part of it, though Songs runs to the plan's end.
    let ids: Vec<StepId> = app.engine.0.plan().steps().iter().map(|s| s.id).collect();
    laid_out(&mut app, &ids);
    pull_folder(&mut app, &songs, Point::new(200.0, 400.0));
    assert_eq!(
        app.carry_gap(),
        Some((5, 0, None)),
        "the place opens at the plan's own level"
    );
    let _ = app.update(release());
    assert_eq!(
        held_by(&app)[2..],
        [
            row("Songs", &[]),
            row("One", &["Songs"]),
            row("Two", &["Songs"]),
            row("Songs", &[]),
            row("One", &["Songs"]),
            row("Two", &["Songs"]),
        ]
    );
    let plan = app.engine.0.plan();
    assert_eq!(
        plan.within(6),
        [plan.steps()[5].id],
        "the second's own files"
    );
    assert_eq!(
        plan.within(3),
        [plan.steps()[2].id],
        "the first's are its own still"
    );
}

#[test]
fn a_folder_let_go_between_steps_takes_in_none_of_the_steps_after_it() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let (a, b, c) = app.engine.0.edit_plan(|plan| {
        (
            plan.push("A", Action::Note),
            plan.push("B", Action::Note),
            plan.push("C", Action::Note),
        )
    });
    let songs = FolderPath::new("Songs");
    shelve(&mut app, &songs, &["One", "Two"]);
    laid_out(&mut app, &[a, b, c]);
    // On B's upper half: between A and B.
    pull_folder(&mut app, &songs, Point::new(200.0, 45.0));
    assert_eq!(
        app.carry.as_ref().and_then(|held| held.target()),
        Some(DropTarget::Before(b))
    );
    let _ = app.update(release());
    assert_eq!(
        held_by(&app),
        [
            row("A", &[]),
            row("Songs", &[]),
            row("One", &["Songs"]),
            row("Two", &["Songs"]),
            row("B", &[]),
            row("C", &[]),
        ],
        "B and C are where they were, in no section"
    );
    let plan = app.engine.0.plan();
    let section = plan.steps()[1].id;
    assert_eq!(plan.last_of(section), Some(plan.steps()[3].id));
    assert!(plan.ends_shut(1), "it ends at its last file");
    // On B's lower half: under B, and still before C.
    let ids: Vec<StepId> = plan.steps().iter().map(|s| s.id).collect();
    laid_out(&mut app, &ids);
    pull_folder(&mut app, &songs, Point::new(200.0, 4.0 * 40.0 + 30.0));
    assert_eq!(
        app.carry.as_ref().and_then(|held| held.target()),
        Some(DropTarget::After(b))
    );
    let _ = app.update(release());
    assert_eq!(
        held_by(&app)[4..],
        [
            row("B", &[]),
            row("Songs", &[]),
            row("One", &["Songs"]),
            row("Two", &["Songs"]),
            row("C", &[]),
        ]
    );
}

#[test]
fn a_folder_let_go_on_a_sections_header_is_a_section_in_it() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let (notices, after) = app.engine.0.edit_plan(|plan| {
        let notices = plan.section("Notices", None);
        let after = plan.push("After", Action::Note);
        // Notices ends at its own header: After is not in it.
        plan.reach_section(notices, Some(notices)).unwrap();
        (notices, after)
    });
    let slides = FolderPath::new("Slides");
    shelve(&mut app, &slides, &["One", "Two"]);
    // Notices' header, its empty place, then After.
    laid_out(&mut app, &[notices]);
    {
        let rect = |y: f32, tall: f32| Rectangle::new(Point::new(0.0, y), Size::new(400.0, tall));
        let mut places = app.rail.places.borrow_mut();
        places.insert(Key::Place(notices), rect(40.0, 50.0));
        places.insert(Key::Whole(after), rect(90.0, 40.0));
    }
    app.plan_rows.replace(vec![
        Key::Whole(notices),
        Key::Place(notices),
        Key::Whole(after),
    ]);
    pull_folder(&mut app, &slides, Point::new(200.0, 70.0));
    assert_eq!(
        app.carry_gap(),
        Some((1, 1, Some(notices))),
        "the place opens in Notices, a level in"
    );
    let _ = app.update(release());
    assert_eq!(
        held_by(&app),
        [
            row("Notices", &[]),
            row("Slides", &["Notices"]),
            row("One", &["Notices", "Slides"]),
            row("Two", &["Notices", "Slides"]),
            row("After", &[]),
        ],
        "in the section it was let go in; After is where it was"
    );
}

#[test]
fn a_folder_with_nothing_in_it_is_not_carried() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let songs = FolderPath::new("Songs");
    shelve(&mut app, &songs, &["One"]);
    laid_out(&mut app, &[]);
    // A folder the tree has nothing under: its press holds nothing.
    let gone = FolderPath::new("Gone");
    pull_folder(&mut app, &gone, Point::new(200.0, 300.0));
    assert!(app.carry.is_none());
    let _ = app.update(release());
    assert!(labels(&app).is_empty(), "no heading of nothing is put in");
    assert!(
        app.engine.0.undo_label().is_none(),
        "and there is nothing to undo"
    );
    // Filtered to what a folder doesn't have, the same.
    app.shelf.filter = "nothing has this".into();
    pull_folder(&mut app, &songs, Point::new(200.0, 300.0));
    assert!(app.carry.is_none());
    // Filtered to some of it, those come.
    app.shelf.filter = "on".into();
    pull_folder(&mut app, &songs, Point::new(200.0, 300.0));
    let _ = app.update(release());
    assert_eq!(labels(&app), ["Songs", "One"]);
}

#[test]
fn a_step_taken_off_with_its_cross_can_be_brought_back_from_the_banner() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let (a, _) = app.engine.0.edit_plan(|plan| {
        (
            plan.push("Prayer", Action::Blank),
            plan.push("Offering", Action::Blank),
        )
    });
    let _ = app.update(Message::PlanEdit(PlanEditMsg::Remove(a)));
    assert_eq!(labels(&app), ["Offering"]);
    assert_eq!(
        app.plan_edit
            .removed
            .as_ref()
            .map(|(what, _)| what.as_str()),
        Some("“Prayer”")
    );
    assert!(app.removed_banner().is_some(), "Undo is offered on screen");
    assert_eq!(app.engine.0.undo_label().as_deref(), Some("Remove step"));
    // The banner's button is Undo.
    let _ = app.op(Op::Undo);
    assert_eq!(labels(&app), ["Prayer", "Offering"]);
    assert!(app.removed_banner().is_none());
    let _ = app.op(Op::Redo);
    assert_eq!(labels(&app), ["Offering"]);

    // Another edit puts the banner away.
    let b = app.engine.0.plan().steps()[0].id;
    let _ = app.update(Message::PlanEdit(PlanEditMsg::Remove(b)));
    assert!(app.removed_banner().is_some());
    let _ = app.update(Message::PlanEdit(PlanEditMsg::AddStep(
        NewStep::BlackScreen,
    )));
    assert!(app.removed_banner().is_none());
}

#[test]
fn the_start_time_target_and_template_are_undone_like_any_edit() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let start = app.engine.0.plan();
    // Typed key by key, each field is one edit.
    for typed in ["9", "9:", "9:3", "9:30"] {
        let _ = app.update(Message::PlanEdit(PlanEditMsg::PlanStarts(typed.into())));
    }
    for typed in ["1", "1:", "1:3", "1:30"] {
        let _ = app.update(Message::PlanEdit(PlanEditMsg::PlanTarget(typed.into())));
    }
    let _ = app.update(Message::PlanFiles(
        crate::plan::files::PlanFilesMsg::Template(true),
    ));
    let plan = app.engine.0.plan();
    assert_eq!(plan.starts.map(|t| t.to_string()).as_deref(), Some("9:30"));
    assert_eq!(plan.target, Some(Duration::from_secs(90)));
    assert!(plan.template);
    assert!(app.plan_files.plans.is_dirty(&app.engine.0));

    let mut undone = Vec::new();
    while let Some(label) = app.engine.0.undo_label() {
        undone.push(label);
        let _ = app.op(Op::Undo);
    }
    assert_eq!(undone, ["Make template", "Set target", "Set start time"]);
    assert_eq!(app.engine.0.plan(), start);
    assert!(!app.plan_files.plans.is_dirty(&app.engine.0));
}

#[test]
fn a_name_typed_into_a_step_is_one_undo() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let a = app.engine.0.edit_plan(|plan| plan.push("A", Action::Blank));
    app.engine.0.seal_edit();
    for typed in ["W", "We", "Wel"] {
        let _ = app.update(Message::PlanEdit(PlanEditMsg::Rename(a, typed.into())));
    }
    assert_eq!(app.engine.0.undo_label().as_deref(), Some("Rename"));
    let _ = app.op(Op::Undo);
    assert_eq!(labels(&app), ["A"]);
    assert_eq!(app.engine.0.undo_label().as_deref(), Some("Edit"));
}

#[test]
fn a_note_opened_and_let_go_empty_leaves_nothing_to_undo() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let a = app.engine.0.edit_plan(|plan| plan.push("A", Action::Blank));
    let before = app.engine.0.plan();
    let edits = app.engine.0.undo_label();
    let on = vec![lantern_engine::NoteOn::Step(a)];
    let _ = app.update(Message::PlanEdit(PlanEditMsg::NoteFor(on)));
    assert_eq!(app.engine.0.plan().notes().len(), 1);
    app.close_note();
    assert_eq!(app.engine.0.plan().notes().len(), 0, "an empty note goes");
    assert_eq!(
        app.engine.0.undo_label(),
        edits,
        "and leaves nothing to undo"
    );
    assert!(app.engine.0.plan().steps() == before.steps());
}

/// Opens the search with one result, a video picked on YouTube's site,
/// and puts the pointer on its row. Its id.
fn hold_a_result(app: &mut App) -> ResourceId {
    let _ = app.op(Op::Search);
    let _ = app.update(Message::Search(SearchMsg::Picked("dQw4w9WgXcQ".into())));
    let id = app.searching.search.groups()[0].hits[0].id.clone();
    let _ = app.update(Message::Shelf(ShelfMsg::Hover(Grip::Result(id.clone()))));
    id
}

/// What letting a step go made of it, to compare it with another made
/// another way: its name and what it does.
fn made(app: &App, at: usize) -> (String, Action) {
    let plan = app.engine.0.plan();
    let step = &plan.steps()[at];
    (step.label.clone(), step.action.clone())
}

#[test]
fn a_search_result_pulled_into_the_plan_is_the_step_add_to_the_plan_makes() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    laid_out(&mut app, &[]);
    let id = hold_a_result(&mut app);
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    assert_eq!(app.gesture(), Some((PointerGesture::Carry, Phase::Armed)));
    let _ = app.update(cursor(Point::new(900.0, 100.0)));
    let _ = app.update(cursor(Point::new(200.0, 300.0)));
    assert_eq!(app.gesture(), Some((PointerGesture::Carry, Phase::Active)));
    assert_eq!(
        app.carry.as_ref().map(|carry| carry.source),
        Some(DragSource::Search)
    );
    assert_eq!(app.carry_gap(), Some((0, 0, None)), "a step's place opens");
    // Its row tells its click as the button comes up, as iced tells it:
    // pulled, it is no click, and nothing is picked.
    let _ = app.update(release());
    let _ = app.update(Message::Pointer(PointerMsg::Click(Clicked::Result(
        id.clone(),
    ))));
    assert_eq!(app.gesture(), None);
    assert_eq!(app.engine.0.plan().len(), 1, "let go, it is in the plan");
    assert!(
        app.searching.search.picked().is_none(),
        "its click was no click"
    );
    assert_eq!(app.engine.0.undo_label().as_deref(), Some("Add step"));
    let dragged = made(&app, 0);
    assert_eq!(app.selected, Some(app.engine.0.plan().steps()[0].id));
    // The same result added by its button.
    let _ = app.engine.0.undo();
    let _ = app.update(Message::Search(SearchMsg::Pick(id)));
    let _ = app.op(Op::AddToPlan);
    assert_eq!(app.engine.0.plan().len(), 1);
    assert_eq!(made(&app, 0), dragged, "the same step either way");
}

#[test]
fn a_search_result_pressed_and_not_pulled_is_its_click() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    laid_out(&mut app, &[]);
    let id = hold_a_result(&mut app);
    let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
    let _ = app.update(cursor(Point::new(900.0, 100.0)));
    let _ = app.update(cursor(Point::new(902.0, 101.0)));
    let _ = app.update(release());
    let _ = app.update(Message::Pointer(PointerMsg::Click(Clicked::Result(
        id.clone(),
    ))));
    assert!(app.engine.0.plan().is_empty(), "nothing is carried in");
    assert_eq!(
        app.searching
            .search
            .picked()
            .map(|picked| picked.id.clone()),
        Some(id),
        "it is picked, as its click picks it"
    );
}

#[test]
fn search_results_have_no_grip_in_a_run_where_the_search_covers_the_plan() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add(None, "Prayer", Action::Blank);
    let id = hold_a_result(&mut app);
    assert!(app.held_payload(&Grip::Result(id.clone())).is_some());
    let _ = app.start_service();
    assert!(app.plays_a_plan());
    app.searching.open = true;
    assert!(app.held_payload(&Grip::Result(id.clone())).is_none());
    // Nor once the search is shut.
    end(&mut app);
    app.searching.open = false;
    assert!(app.held_payload(&Grip::Result(id)).is_none());
}

#[test]
fn search_results_picked_together_are_carried_together() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let _ = app.op(Op::Search);
    for video in ["dQw4w9WgXcQ", "9bZkp7q19f0"] {
        let _ = app.update(Message::Search(SearchMsg::Picked(video.into())));
    }
    let ids: Vec<ResourceId> = app.searching.search.groups()[0]
        .hits
        .iter()
        .map(|hit| hit.id.clone())
        .collect();
    assert_eq!(ids.len(), 2);
    app.searching.search.pick(&ids[0]);
    app.searching.search.pick_many(&ids[1], true, false);
    assert_eq!(app.searching.search.together().len(), 2);
    let Some((DragPayload::Resources(files), DragSource::Search)) =
        app.held_payload(&Grip::Result(ids[1].clone()))
    else {
        panic!("a result is held")
    };
    let held: Vec<ResourceId> = files.iter().map(|file| file.id.clone()).collect();
    assert_eq!(held, ids, "both, in the list's order");
}

/// A picture, `name`, in the plan, as a still.
fn picture(name: &str) -> Resource {
    let source = SourceId::new("test").unwrap();
    Resource::new(
        ResourceId::new(&source, name),
        name,
        Kind::Image,
        Location::File(format!("/media/{name}.jpg").into()),
    )
}

#[test]
fn a_sound_pulled_onto_a_pictures_middle_plays_with_it_and_on_its_edge_goes_in() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let hymn = hymn(home.path());
    let music = FolderPath::new("Music");
    let source = SourceId::new("disk").unwrap();
    let sound = hymn.clone().with_folder(music.clone());
    app.engine
        .0
        .add_source(OnDisk(source, vec![sound]))
        .unwrap();
    app.engine.0.reindex();
    app.shelf.read = None;
    app.sync_shelf();
    let sunrise = app.engine.0.add_resource(None, &picture("Sunrise"));
    // One row 40 tall: 10 of edge top and bottom.
    laid_out(&mut app, &[sunrise]);
    let pull = |app: &mut App, y: f32| {
        app.shelf.hover = Some(Grip::File(hymn.id.clone()));
        let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
        let _ = app.update(cursor(Point::new(900.0, 300.0)));
        let _ = app.update(cursor(Point::new(200.0, y)));
    };
    // On its middle: it would play with it, and no place opens.
    pull(&mut app, 20.0);
    assert_eq!(
        app.carry.as_ref().and_then(Carry::target),
        Some(DropTarget::OntoStep(sunrise))
    );
    assert_eq!(app.carry_gap(), None, "no place opens");
    let _ = app.update(release());
    let plan = app.engine.0.plan();
    assert_eq!(plan.len(), 1, "no step of its own");
    let played = plan.get(sunrise).and_then(|step| step.sound.as_ref());
    assert_eq!(
        played.map(|sound| sound.resource.id.clone()),
        Some(hymn.id.clone())
    );
    assert_eq!(app.engine.0.undo_label().as_deref(), Some("Set sound"));
    assert_eq!(app.selected, Some(sunrise));
    // On its lower edge: a step of its own, under it.
    pull(&mut app, 35.0);
    assert_eq!(
        app.carry.as_ref().and_then(Carry::target),
        Some(DropTarget::After(sunrise))
    );
    let _ = app.update(release());
    assert_eq!(labels(&app), ["Sunrise", "Hymn"]);
}

#[test]
fn a_ctrl_drag_cuts_its_step_loose_from_its_loop() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let (a, b, c, end, looped) = app.engine.0.edit_plan(|plan| {
        let a = plan.push("A", Action::Note);
        let b = plan.push("B", Action::Note);
        let c = plan.push("C", Action::Note);
        let end = plan.push("End", Action::Note);
        let looped = plan.loop_over(a, c).unwrap();
        (a, b, c, end, looped)
    });
    laid_out(&mut app, &[a, b, c, end]);
    let carry_b = |app: &mut App| {
        let _ = app.update(Message::Pointer(PointerMsg::Hover(Some((b, Half::Upper)))));
        let _ = app.update(Message::Pointer(PointerMsg::Button(None, true)));
        let _ = app.update(cursor(Point::new(200.0, 50.0)));
        // B leaves the list; under End.
        laid_out(app, &[a, c, end]);
        let _ = app.update(cursor(Point::new(200.0, 300.0)));
    };
    // No key: it would cut the loop, and is refused.
    carry_b(&mut app);
    assert_eq!(
        app.carry.as_ref().map(|carry| carry.cuts().to_vec()),
        Some(vec![looped])
    );
    let _ = app.update(release());
    assert_eq!(labels(&app), ["A", "B", "C", "End"], "refused");
    // Ctrl held: it is cut loose, as the plan's command says.
    carry_b(&mut app);
    let _ = app.update(Message::Mods(iced::keyboard::Modifiers::CTRL));
    assert!(
        app.carry
            .as_ref()
            .is_some_and(|carry| carry.cuts().is_empty())
    );
    let _ = app.update(release());
    assert_eq!(labels(&app), ["A", "C", "End", "B"]);
    assert_eq!(app.engine.0.plan().span_steps(looped), [a, c]);
    assert_eq!(app.engine.0.undo_label().as_deref(), Some("Move step"));
}

#[test]
fn closing_lantern_saves_the_plans_last_changes() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .edit_plan(|plan| plan.title = "Domingo".to_string());
    app.engine.0.add(None, "Welcome", Action::Blank);
    let _ = app.update(Message::PlanFiles(
        crate::plan::files::PlanFilesMsg::SaveDue,
    ));
    assert!(
        app.plan_files.plans.due().is_some(),
        "the change waits its moment"
    );
    assert!(app.plan_files.plans.is_dirty(&app.engine.0));
    let _ = app.leave();
    assert!(!app.plan_files.plans.is_dirty(&app.engine.0));
    let file = app.plan_files.plans.file().expect("it has a file now");
    let saved = lantern_engine::Plan::load(file).unwrap();
    assert_eq!(saved.title, "Domingo");
    assert_eq!(saved.len(), 1);
}

#[test]
fn save_ticks_only_when_the_plan_was_saved() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add(None, "Welcome", Action::Blank);
    app.plan_files.plans.store().jam(true);
    let _ = app.op(Op::Save);
    assert_eq!(app.motion.tick(), None, "it failed: no tick");
    assert!(app.plan_files.plans.unsaved(&app.engine.0));
    app.plan_files.plans.store().jam(false);
    let _ = app.op(Op::Save);
    assert!(app.motion.tick().is_some(), "saved: the tick shows");
}

#[test]
fn the_plan_is_woken_once_when_its_changes_are_due() {
    use iced::futures::StreamExt as _;
    let due = std::time::Instant::now() + Duration::from_millis(50);
    let woken: Vec<Message> =
        iced::futures::executor::block_on(crate::save_when_due(&due).collect());
    assert!(std::time::Instant::now() >= due, "not before it is due");
    assert!(
        matches!(
            woken.as_slice(),
            [Message::PlanFiles(
                crate::plan::files::PlanFilesMsg::SaveDue
            )]
        ),
        "once, then done: {} messages",
        woken.len()
    );
}

#[test]
fn closing_with_changes_that_cant_be_saved_asks_again_first() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .edit_plan(|plan| plan.title = "Domingo".to_string());
    app.engine.0.add(None, "Welcome", Action::Blank);
    app.plan_files.plans.store().jam(true);
    let dashboard = app.windows.dashboard;
    let _ = app.update(Message::Window(crate::windows::WindowMsg::CloseAsked(
        dashboard,
    )));
    assert!(!app.windows.leaving, "the first close only asks");
    assert!(app.windows.quitting.is_some());
    assert!(app.plan_files.plans.unsaved(&app.engine.0));
    let _ = app.update(Message::Window(crate::windows::WindowMsg::CloseAsked(
        dashboard,
    )));
    assert!(app.windows.leaving, "the second goes, as asked");
}
