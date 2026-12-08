//! The handlers driven through [`App::update`], on an app booted against
//! an empty home.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use iced::{Point, Rectangle, Size, window};
use lantern_engine::{Action, Engine, StepId};

use crate::dashboard::Side;
use crate::handlers::gesture::{Phase, PointerGesture};
use crate::handlers::{PlanEditMsg, PointerMsg};
use crate::keys::Op;
use crate::library::Library;
use crate::library::search::SearchMsg;
use crate::library::shelf::{Carried, Grip, Held, ShelfMsg};
use crate::media::youtube::Downloads;
use crate::mode::{Mode, ModeMsg};
use crate::plan::drag::{DropTarget, Half};
use crate::plan::edit::NewStep;
use crate::plan::files::Store;
use crate::plan::track::Key;
use crate::{App, Message, Shared, config};

/// An app booted against the empty home `home`, for the tests of what
/// is drawn of it as well as of what its handlers do.
pub(crate) fn app(home: &Path) -> App {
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

fn carried() -> Option<Carried> {
    Some(Carried::new(Held::New(NewStep::Section)))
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
fn a_release_lets_go_of_a_seam_before_what_the_library_carries() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.windows.resizing = Some(Side::Right);
    app.shelf.carried = carried();
    let _ = app.update(release());
    assert_eq!(app.windows.resizing, None, "the seam goes first");
    assert!(app.shelf.carried.is_some(), "what is carried waits");
    let _ = app.update(release());
    assert!(app.shelf.carried.is_none(), "then what is carried");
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
    app.shelf.carried = carried();
    let _ = app.update(release());
    assert!(app.shelf.carried.is_none(), "what is carried goes first");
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
        app.shelf.carried.as_ref().and_then(|held| held.target),
        Some(DropTarget::EmptyPlan)
    );
    assert_eq!(app.carry_landing(&app.engine.0.plan()), Some(0));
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
        app.shelf.carried.as_ref().and_then(|held| held.target),
        Some(DropTarget::EndOfPlan)
    );
    let _ = app.update(release());
    assert_eq!(labels(&app), ["A", "B", "Black screen"]);
    // On B's upper half: between A and B.
    pull_black_screen(&mut app, Point::new(200.0, 45.0));
    assert_eq!(
        app.shelf.carried.as_ref().and_then(|held| held.target),
        Some(DropTarget::Before(b))
    );
    let _ = app.update(release());
    assert_eq!(labels(&app), ["A", "Black screen", "B", "Black screen"]);
    // Off the list, it lands nowhere.
    pull_black_screen(&mut app, Point::new(200.0, 45.0));
    let _ = app.update(cursor(Point::new(700.0, 45.0)));
    assert_eq!(app.carry_landing(&app.engine.0.plan()), None);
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
    let plan = app.engine.0.plan();
    assert_eq!(
        app.carry_target(&plan),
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
    assert_eq!(app.drag.as_ref().and_then(|drag| drag.landing), Some(2));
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
    assert_eq!(app.gesture(), Some((PointerGesture::Row, Phase::Armed)));
    assert!(!app.is_gesture_active());
    // Pulled past its slop it is carried.
    let _ = app.update(cursor(Point::new(200.0, 10.0)));
    let _ = app.update(cursor(Point::new(200.0, 60.0)));
    assert_eq!(app.gesture(), Some((PointerGesture::Row, Phase::Active)));
    assert!(app.is_gesture_active());
    let _ = app.update(release());
    assert!(!app.is_gesture_active());
    // Something of the library the same.
    app.shelf.carried = carried();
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

#[test]
fn closing_the_search_in_a_run_brings_up_next_back() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add(None, "Prayer", Action::Blank);
    app.engine.0.add(None, "Hymn", Action::Blank);
    let _ = app.start_service();
    assert_eq!(app.service.mode, Mode::Run);
    let _ = app.op(Op::Search);
    pick_a_result(&mut app);
    assert!(!app.next_previews(), "up next stays while searching");
    let _ = app.op(Op::ClearSearch);
    feed(&mut app);
    assert!(!app.searching(), "the empty box closes");
    assert!(!app.next_previews(), "up next, not the pick");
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
