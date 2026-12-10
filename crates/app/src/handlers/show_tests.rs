//! The service as a show, through the app: what a crash leaves, how
//! Live and a run start and end their shows, and what the operator's
//! keys do to what is on.

use std::path::Path;
use std::time::{Duration, Instant};

use lantern_engine::{Kind, Location, Resource, ResourceId, SourceId};

use super::tests::app;
use crate::keys::Op;
use crate::library::search::SearchMsg;
use crate::mode::{Mode, ModeMsg};
use crate::{App, Message};

fn key(app: &mut App, op: Op) {
    let _ = app.update(Message::Key {
        op,
        only_if_empty: false,
    });
    app.stage = app.engine.0.stage();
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

/// Words of three slides.
fn hymn(title: &str) -> Resource {
    let source = SourceId::new("test").unwrap();
    Resource::new(
        ResourceId::new(&source, title),
        title,
        Kind::Text,
        Location::Inline("Uno\n\nDos\n\nTres".into()),
    )
}

/// What is on program: its title and slide.
fn on(app: &App) -> Option<(String, usize)> {
    let program = app.engine.0.stage().program?;
    Some((program.resource.title.clone(), program.frame()))
}

/// The plan's changes, written out as the autosave would once due.
fn saved(app: &mut App) {
    let now = Instant::now();
    app.plan_files.plans.keep(&app.engine.0, now);
    app.plan_files
        .plans
        .keep(&app.engine.0, now + Duration::from_secs(5));
}

fn start(app: &mut App) {
    let _ = app.start_service();
    if app.service.starting.is_some() {
        let _ = app.update(Message::Mode(ModeMsg::StartAnyway));
    }
    assert_eq!(app.service.mode, Mode::Run);
}

fn end(app: &mut App) {
    for _ in 0..2 {
        let _ = app.update(Message::Mode(ModeMsg::End));
    }
    assert_eq!(app.service.mode, Mode::Plan);
}

/// The shows kept for the app booted in `home`.
fn shows(home: &Path) -> std::path::PathBuf {
    home.join("data").join("shows")
}

#[test]
fn a_service_cut_short_comes_back_waiting_at_its_slide_with_its_clock() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    let song = app.engine.0.add_resource(None, &hymn("Santo"));
    saved(&mut app);
    start(&mut app);
    key(&mut app, Op::Next);
    key(&mut app, Op::Next);
    key(&mut app, Op::Next);
    assert_eq!(on(&app), Some(("Santo".into(), 1)));
    std::thread::sleep(Duration::from_millis(100));
    let ran = app.engine.0.elapsed();
    assert!(app.engine.0.show_file().is_some(), "kept on disk");

    // Lantern stops here, as in a crash. What it leaves is what another
    // start finds: a copy, since this one still holds its show.
    let after = tempfile::tempdir().unwrap();
    let dir = shows(after.path());
    std::fs::create_dir_all(&dir).unwrap();
    let file = app.engine.0.show_file().unwrap();
    std::fs::copy(&file, dir.join(file.file_name().unwrap())).unwrap();
    let mut app = super::tests::app(after.path());

    assert_eq!(app.service.mode, Mode::Run, "back in the service");
    assert!(app.engine.0.waits_to_pick_up());
    assert!(!app.waiting_to_begin(), "not at its start");
    assert!(app.engine.0.stage().program.is_none(), "nothing on yet");
    assert!(
        app.engine.0.elapsed() >= ran,
        "its clock runs from its start"
    );
    assert_eq!(app.engine.0.current_step().map(|step| step.id), Some(song));

    key(&mut app, Op::Next);
    assert_eq!(
        on(&app),
        Some(("Santo".into(), 1)),
        "picked up at its slide"
    );
    assert!(!app.engine.0.waits_to_pick_up());
    key(&mut app, Op::Next);
    assert_eq!(on(&app), Some(("Santo".into(), 2)), "and on from there");

    // Ended, it is not offered again.
    end(&mut app);
    assert!(app.engine.0.unfinished_show().is_none());
    let again = super::tests::app(after.path());
    assert_eq!(again.service.mode, Mode::Plan);
}

#[test]
fn edits_in_a_service_never_reach_the_plan_file() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Cross"));
    saved(&mut app);
    let file = app.plan_files.plans.file().expect("written").to_path_buf();
    let before = std::fs::read(&file).unwrap();

    start(&mut app);
    key(&mut app, Op::Next);
    key(&mut app, Op::Unlock);
    app.engine.0.add_resource(None, &still(home.path(), "Late"));
    assert_eq!(app.engine.0.plan().steps().len(), 3, "the service has it");
    saved(&mut app);
    assert_eq!(std::fs::read(&file).unwrap(), before, "not the plan file");

    end(&mut app);
    saved(&mut app);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(app.engine.0.plan().steps().len(), 2, "the plan as it was");
}

#[test]
fn live_is_a_show_of_its_own_from_entering_it_to_leaving_it() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Live)));
    assert!(app.engine.0.show_id().is_some());
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Welcome")));
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Verse")));
    assert_eq!(app.engine.0.takes().len(), 2);

    // Undo puts back what the last thing shown took off.
    key(&mut app, Op::Undo);
    assert_eq!(on(&app).map(|(title, _)| title).as_deref(), Some("Welcome"));

    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));
    assert!(app.engine.0.show_id().is_none());
    assert!(app.engine.0.unfinished_show().is_none(), "it ended");
    assert_eq!(std::fs::read_dir(shows(home.path())).unwrap().count(), 2);
}

/// A YouTube video in the search's results, not picked.
fn listed(app: &mut App) {
    let _ = app.op(Op::Search);
    let _ = app.update(Message::Search(SearchMsg::Picked("dQw4w9WgXcQ".into())));
    app.searching.search.unpick();
    app.engine.0.clear_preview();
}

#[test]
fn enter_on_a_result_shows_it_in_live_and_lines_it_up_in_a_run() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Live)));
    listed(&mut app);
    key(&mut app, Op::Enter);
    assert!(app.engine.0.stage().program.is_some(), "on at once in Live");
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));

    let home = tempfile::tempdir().unwrap();
    let mut app = super::tests::app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    start(&mut app);
    key(&mut app, Op::Next);
    listed(&mut app);
    key(&mut app, Op::Enter);
    let stage = app.engine.0.stage();
    assert_eq!(on(&app).map(|(title, _)| title).as_deref(), Some("Welcome"));
    assert!(stage.preview.is_some(), "lined up, for a second Enter");
    key(&mut app, Op::Enter);
    assert_ne!(on(&app).map(|(title, _)| title).as_deref(), Some("Welcome"));
}

#[test]
fn in_a_run_next_while_black_lifts_it_and_undo_takes_back_a_take() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add_resource(None, &hymn("Santo"));
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Cross"));
    start(&mut app);
    key(&mut app, Op::Next);
    key(&mut app, Op::Blackout);
    key(&mut app, Op::Next);
    assert!(!app.engine.0.stage().blackout);
    assert_eq!(on(&app), Some(("Santo".into(), 0)), "the same slide");

    key(&mut app, Op::Next);
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Oops")));
    assert_eq!(
        app.engine.0.undo_take_label().as_deref(),
        Some("slide 2 of Santo")
    );
    key(&mut app, Op::Undo);
    assert_eq!(on(&app), Some(("Santo".into(), 1)));
    assert_eq!(app.engine.0.undo_label(), None, "no edit was undone");
}

#[test]
fn saving_what_live_showed_saves_the_plan_its_show_grew() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Live)));
    for title in ["Welcome", "Verse", "Verse", "Closing"] {
        app.engine
            .0
            .show_now(std::sync::Arc::new(still(home.path(), title)));
    }
    let _ = app.update(Message::Mode(ModeMsg::SaveSession));
    assert_eq!(app.service.mode, Mode::Plan);
    let plan = app.engine.0.plan();
    let labels: Vec<_> = plan
        .steps()
        .iter()
        .map(|step| step.label.as_str())
        .collect();
    assert_eq!(labels, ["Welcome", "Verse", "Closing"]);
    assert!(plan.title.starts_with("Sesión "), "{}", plan.title);
    assert!(app.plan_files.plans.file().is_some(), "saved");
}
