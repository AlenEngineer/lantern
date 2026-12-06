//! The handlers driven through [`App::update`], on an app booted against
//! an empty home.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use iced::window;
use lantern_engine::{Action, Engine};

use crate::dashboard::Side;
use crate::handlers::{PlanEditMsg, PointerMsg};
use crate::library::Library;
use crate::library::shelf::{Carried, Held};
use crate::media::youtube::Downloads;
use crate::plan::edit::NewStep;
use crate::plan::files::Store;
use crate::{App, Message, Shared, config};

fn app(home: &Path) -> App {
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
