//! The handlers driven through [`App::update`], on an app booted against
//! an empty home.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use iced::window;
use lantern_engine::{Action, Engine};

use crate::dashboard::Side;
use crate::handlers::{PlanEditMsg, PointerMsg};
use crate::keys::Op;
use crate::library::Library;
use crate::library::search::SearchMsg;
use crate::library::shelf::{Carried, Held};
use crate::media::youtube::Downloads;
use crate::mode::{Mode, ModeMsg};
use crate::plan::edit::NewStep;
use crate::plan::files::Store;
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
