//! The show, through the app: what a crash leaves, how a show of a plan
//! and one with none start and end, what Enter and the next press do in
//! each, and what is asked at the end.

use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use lantern_engine::{FlowOf, Kind, Location, MediaReport, Resource, ResourceId, SourceId, StepId};

use super::tests::{app, booted};
use crate::handlers::{FeedMsg, PlanEditMsg, PointerMsg, RemoteMsg};
use crate::keys::Op;
use crate::library::search::SearchMsg;
use crate::mode::{Mode, ModeMsg, ShowMsg};
use crate::plan::rail;
use crate::{App, Clicked, Message};

fn key(app: &mut App, op: Op) {
    let _ = app.update(Message::Key {
        op,
        waits: crate::keys::Waits::No,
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
    assert!(app.plays_a_plan());
}

/// Ends the show and goes back to planning: Ctrl+1, twice.
fn end(app: &mut App) {
    for _ in 0..2 {
        key(app, Op::Mode(Mode::Plan));
    }
    assert_eq!(app.service.mode, Mode::Plan);
}

/// **End the show**, twice: Lantern stays in Show, with no plan.
fn end_the_show(app: &mut App) {
    for _ in 0..2 {
        let _ = app.update(Message::Mode(ModeMsg::End));
    }
    app.stage = app.engine.0.stage();
    assert!(app.unplanned());
}

/// The show just ended, waiting for its answer on the End card.
fn asked(app: &App) -> Option<&lantern_engine::Show> {
    let id = app.service.just_ended.as_ref()?;
    app.service.waiting.iter().find(|show| show.id() == id)
}

/// The ids of the shows waiting for an answer, newest first.
fn waiting(app: &App) -> Vec<lantern_engine::ShowId> {
    app.service
        .waiting
        .iter()
        .map(|show| show.id().clone())
        .collect()
}

/// Answers the show `id`: keep its changes, or let them go.
fn answer(app: &mut App, id: &lantern_engine::ShowId, keep: bool) {
    let _ = app.update(Message::Mode(ModeMsg::Keep(id.clone(), keep)));
}

/// Answers the show just ended.
fn answer_ended(app: &mut App, keep: bool) {
    let id = asked(app).expect("asked").id().clone();
    answer(app, &id, keep);
}

/// What keeping just said.
fn said(app: &App) -> String {
    app.service.kept.clone().unwrap_or_default()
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
    let mut app = booted(after.path());

    assert!(app.plays_a_plan(), "back in the show");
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
    assert!(app.engine.0.unfinished_show().unwrap().is_none());
    let again = booted(after.path());
    assert!(again.unplanned(), "a show with no plan, as Lantern opens");
    assert!(!again.engine.0.waits_to_pick_up());
}

#[test]
fn a_service_a_newer_lantern_kept_is_not_taken_for_an_older_one_cut_short() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    saved(&mut app);
    start(&mut app);
    // What a crash leaves of it, and after it a service a newer Lantern
    // kept, in a format this one can't read.
    let after = tempfile::tempdir().unwrap();
    let dir = shows(after.path());
    std::fs::create_dir_all(&dir).unwrap();
    let file = app.engine.0.show_file().unwrap();
    std::fs::copy(&file, dir.join(file.file_name().unwrap())).unwrap();
    let newer = lantern_engine::ShowId::from_time(SystemTime::now() + Duration::from_secs(60));
    std::fs::write(
        dir.join(format!("{newer}.jsonl")),
        format!("{{\"lantern_show\":2,\"id\":\"{newer}\"}}\n"),
    )
    .unwrap();

    let app = booted(after.path());
    assert!(app.unplanned(), "not back in the older service");
    assert!(!app.engine.0.waits_to_pick_up());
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
    assert!(asked(&app).is_some(), "whether to keep them is asked");
}

#[test]
fn a_show_with_no_plan_is_a_show_of_its_own_from_entering_it_to_leaving_it() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let kept = std::fs::read_dir(shows(home.path())).unwrap().count();
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Show)));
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
    assert!(
        app.engine.0.unfinished_show().unwrap().is_none(),
        "it ended"
    );
    let names = |home: &Path| -> Vec<String> {
        std::fs::read_dir(shows(home))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    };
    assert!(names(home.path()).len() > kept, "{:?}", names(home.path()));
}

/// A YouTube video in the search's results, not picked.
fn listed(app: &mut App) {
    let _ = app.op(Op::Search);
    let _ = app.update(Message::Search(SearchMsg::Picked("dQw4w9WgXcQ".into())));
    app.searching.search.unpick();
    app.engine.0.clear_preview();
}

#[test]
fn enter_on_a_result_shows_it_with_no_plan_and_lines_it_up_in_a_plan() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    assert!(app.unplanned(), "Lantern opens in Show, with no plan");
    assert_eq!(app.enter_hint(), Some(("Enter shows it".into(), true)));
    listed(&mut app);
    key(&mut app, Op::Enter);
    assert!(
        app.engine.0.stage().program.is_some(),
        "on at once with no plan"
    );
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));

    let home = tempfile::tempdir().unwrap();
    let mut app = super::tests::app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    start(&mut app);
    key(&mut app, Op::Next);
    assert_eq!(app.enter_hint(), Some(("Enter lines it up".into(), false)));
    listed(&mut app);
    key(&mut app, Op::Enter);
    let stage = app.engine.0.stage();
    assert_eq!(on(&app).map(|(title, _)| title).as_deref(), Some("Welcome"));
    assert!(stage.preview.is_some(), "lined up, for a second Enter");
    assert_eq!(
        app.enter_hint(),
        Some(("Enter again shows it".into(), false))
    );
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
fn keeping_a_show_with_no_plan_keeps_the_plan_it_grew_once() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    key(&mut app, Op::Save);
    assert_eq!(
        app.engine.0.show().kept_into(),
        None,
        "nothing shown, nothing to keep"
    );
    for title in ["Welcome", "Verse", "Verse", "Closing"] {
        app.engine
            .0
            .show_now(std::sync::Arc::new(still(home.path(), title)));
    }
    // What was shown grew the show's own plan, a row each.
    assert_eq!(
        labels(&app.engine.0.plan()),
        ["Welcome", "Verse", "Closing"]
    );
    key(&mut app, Op::Save);
    assert!(app.unplanned(), "the show goes on");
    let path = kept_into(&app);
    let plan = lantern_engine::Plan::load(&path).unwrap();
    assert_eq!(labels(&plan), ["Welcome", "Verse", "Closing"]);
    assert!(plan.title.starts_with("Sesión "), "{}", plan.title);

    // Kept again, the same plan is written over: no second one.
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Blessing")));
    key(&mut app, Op::Save);
    assert_eq!(kept_into(&app), path);
    let plan = lantern_engine::Plan::load(&path).unwrap();
    assert_eq!(labels(&plan), ["Welcome", "Verse", "Closing", "Blessing"]);
    let plans = app.plan_files.plans.store().list().unwrap();
    assert_eq!(plans.len(), 1, "one plan kept");
}

/// Where the show running was kept as a plan, by its log.
fn kept_into(app: &App) -> std::path::PathBuf {
    app.engine.0.show().kept_into().expect("kept").to_path_buf()
}

fn labels(plan: &lantern_engine::Plan) -> Vec<String> {
    plan.steps().iter().map(|step| step.label.clone()).collect()
}

/// The plans saved in `dir` that read, with their files.
fn plans_in(dir: &Path) -> Vec<(std::path::PathBuf, lantern_engine::Plan)> {
    let mut plans: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| {
            lantern_engine::Plan::load(&path)
                .ok()
                .map(|plan| (path, plan))
        })
        .collect();
    plans.sort_by(|a, b| a.0.cmp(&b.0));
    plans
}

#[test]
fn ending_a_show_with_no_plan_asks_to_keep_what_it_grew() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    // Nothing shown, nothing to ask.
    end_the_show(&mut app);
    assert!(asked(&app).is_none());
    assert_eq!(waiting(&app), []);

    for title in ["Welcome", "Verse"] {
        app.engine
            .0
            .show_now(std::sync::Arc::new(still(home.path(), title)));
    }
    end_the_show(&mut app);
    assert!(
        app.engine.0.stage().program.is_none(),
        "the projector is emptied"
    );
    let show = asked(&app).expect("asked");
    assert!(show.plan_ref().unwrap().plan.is_empty(), "it grew its plan");
    assert_eq!(labels(show.plan().unwrap()), ["Welcome", "Verse"]);
    assert!(
        app.engine.0.plan().is_empty(),
        "a new show, with nothing yet"
    );

    answer_ended(&mut app, true);
    assert!(asked(&app).is_none(), "answered");
    assert_eq!(waiting(&app), []);
    let plans = app.plan_files.plans.store().list().unwrap();
    assert_eq!(plans.len(), 1, "kept as a plan");
}

#[test]
fn ending_a_show_whose_plan_was_changed_asks_and_keeps_the_changes_in_its_file() {
    for keep in [true, false] {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        app.engine
            .0
            .add_resource(None, &still(home.path(), "Welcome"));
        app.engine
            .0
            .add_resource(None, &still(home.path(), "Cross"));
        saved(&mut app);
        let file = app.plan_files.plans.file().unwrap().to_path_buf();

        // A show with no edit asks nothing.
        start(&mut app);
        key(&mut app, Op::Next);
        end_the_show(&mut app);
        assert!(asked(&app).is_none(), "nothing changed");

        let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Plan)));
        start(&mut app);
        key(&mut app, Op::Next);
        key(&mut app, Op::Unlock);
        app.engine.0.add_resource(None, &still(home.path(), "Late"));
        end_the_show(&mut app);
        let show = asked(&app).expect("asked");
        assert_eq!(
            show.plan_ref().and_then(|plan| plan.path.as_deref()),
            Some(file.as_path())
        );

        answer_ended(&mut app, keep);
        let plan = lantern_engine::Plan::load(&file).unwrap();
        let want: &[&str] = match keep {
            true => &["Welcome", "Late", "Cross"],
            false => &["Welcome", "Cross"],
        };
        assert_eq!(labels(&plan), want, "kept: {keep}");
        assert_eq!(waiting(&app), [], "answered, in its log");
    }
}

/// Words of three slides, as a passage of three verses is.
fn passage(title: &str) -> Resource {
    hymn(title)
}

/// A PDF on disk in `home`, as the library has it. Nothing renders it in
/// these tests, so the stage never counts its pages unless told to.
fn pdf(home: &Path, title: &str) -> Resource {
    let path = home.join(format!("{title}.pdf"));
    std::fs::write(&path, b"").unwrap();
    let source = SourceId::new("test").unwrap();
    Resource::new(
        ResourceId::new(&source, title),
        title,
        Kind::Document,
        Location::File(path),
    )
}

#[test]
fn a_step_that_goes_on_by_itself_turns_no_page_that_is_not_counted_yet() {
    // Its time up, a step that goes on by itself takes a PDF the stage
    // hasn't counted yet as one page, as it was given its time for: on
    // to the next step, or off a detour back to the plan, never on to a
    // page that may not be there (#471). A counted PDF's pages turn.
    for (detour, pages, then) in [
        (false, None, ("Cross", 0)),
        (false, Some(3), ("Notes", 1)),
        (true, None, ("Cross", 0)),
    ] {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let (first, second) = match detour {
            false => (pdf(home.path(), "Notes"), still(home.path(), "Cross")),
            true => (still(home.path(), "Cross"), still(home.path(), "After")),
        };
        let step = app.engine.0.add_resource(None, &first);
        app.engine.0.add_resource(None, &second);
        let _ = app.update(Message::PlanEdit(PlanEditMsg::Length(step, "0:04".into())));
        let _ = app.update(Message::Rail(rail::Act::SetJoined(
            FlowOf::Step(step),
            true,
        )));
        start(&mut app);
        key(&mut app, Op::Next);
        if detour {
            app.engine.0.show_now(Arc::new(pdf(home.path(), "Notes")));
            app.stage = app.engine.0.stage();
        }
        let scene = app.engine.0.stage().program.unwrap().id;
        if let Some(pages) = pages {
            let count = NonZeroUsize::new(pages).unwrap();
            app.engine.0.report(scene, MediaReport::Frames(count));
            app.stage = app.engine.0.stage();
        }
        // Its four seconds are up.
        let since = Instant::now() - Duration::from_secs(5);
        app.service.shown_since = Some((Some(scene), 0, since));
        let _ = app.update(Message::Feed(FeedMsg::Progress));
        let case = format!("detour: {detour}, pages: {pages:?}");
        assert_eq!(on(&app), Some((then.0.into(), then.1)), "{case}");
    }
}

#[test]
fn after_a_detour_the_next_press_goes_back_to_exactly_where_the_plan_was() {
    use crate::press::NextPress;
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add_resource(None, &hymn("Santo"));
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Cross"));
    start(&mut app);
    assert_eq!(app.next_press(), NextPress::Begin);
    key(&mut app, Op::Next);
    key(&mut app, Op::Next);
    assert_eq!(on(&app), Some(("Santo".into(), 1)));
    assert_eq!(
        app.next_press(),
        NextPress::Frame {
            unit: "slide",
            number: 3
        }
    );

    // Off the plan: a passage of three verses, shown on the fly.
    app.engine
        .0
        .show_now(std::sync::Arc::new(passage("Salmo 23")));
    app.stage = app.engine.0.stage();
    assert!(app.on_a_detour());
    assert!(matches!(app.next_press(), NextPress::Frame { .. }));
    key(&mut app, Op::Next);
    key(&mut app, Op::Next);
    assert_eq!(on(&app), Some(("Salmo 23".into(), 2)), "through the detour");
    assert_eq!(app.next_press(), NextPress::BackToPlan("Santo".into()));
    assert_eq!(app.next_label().0, "Back to the plan · Space");

    // Back to the slide the plan was left at, not on to its next step.
    key(&mut app, Op::Next);
    assert_eq!(on(&app), Some(("Santo".into(), 1)), "exactly where it was");
    assert!(!app.on_a_detour());
    key(&mut app, Op::Next);
    assert_eq!(on(&app), Some(("Santo".into(), 2)), "and on from there");
}

#[test]
fn black_the_next_press_only_lifts_it_and_says_so() {
    use crate::press::NextPress;
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add_resource(None, &hymn("Santo"));
    start(&mut app);
    key(&mut app, Op::Next);
    key(&mut app, Op::Blackout);
    assert_eq!(app.next_press(), NextPress::Lift);
    assert_eq!(app.next_press().words(), "Lift the black");
    key(&mut app, Op::Next);
    assert_eq!(
        on(&app),
        Some(("Santo".into(), 0)),
        "nothing moved behind it"
    );
}

#[test]
fn with_no_plan_the_next_press_turns_slides_and_then_does_nothing() {
    use crate::press::NextPress;
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    assert_eq!(app.next_press(), NextPress::Nothing);
    app.engine.0.show_now(std::sync::Arc::new(hymn("Santo")));
    app.stage = app.engine.0.stage();
    key(&mut app, Op::Next);
    key(&mut app, Op::Next);
    assert_eq!(on(&app), Some(("Santo".into(), 2)));
    assert_eq!(app.next_press(), NextPress::Nothing);
    assert!(!app.next_press().moves());
    key(&mut app, Op::Next);
    assert_eq!(on(&app), Some(("Santo".into(), 2)), "it stays");
}

#[test]
fn a_result_lined_up_waits_for_enter_while_the_clicker_follows_the_plan() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add_resource(None, &hymn("Santo"));
    start(&mut app);
    key(&mut app, Op::Next);
    listed(&mut app);
    key(&mut app, Op::Enter);
    assert!(app.engine.0.stage().preview.is_some(), "lined up");
    key(&mut app, Op::Next);
    assert_eq!(
        on(&app),
        Some(("Santo".into(), 1)),
        "Space stays on the plan"
    );
    assert!(
        app.engine.0.stage().preview.is_some(),
        "and the result is still lined up"
    );
}

/// A show of four pictures, begun: Welcome is on.
fn four_pictures(home: &Path) -> (App, [StepId; 4]) {
    let mut app = app(home);
    let steps = ["Welcome", "Cross", "Hymn", "Photo"]
        .map(|title| app.engine.0.add_resource(None, &still(home, title)));
    start(&mut app);
    key(&mut app, Op::Next);
    (app, steps)
}

/// A step clicked to look at.
fn look_at(app: &mut App, step: StepId) {
    let _ = app.update(Message::PlanEdit(PlanEditMsg::Select(step)));
    app.stage = app.engine.0.stage();
}

/// What the preview holds.
fn lined_up(app: &App) -> Option<String> {
    let preview = app.engine.0.stage().preview;
    preview.map(|scene| scene.resource.title.clone())
}

#[test]
fn a_step_clicked_to_look_at_stays_lined_up_until_it_goes_on() {
    // However the plan moves short of it: Space, the phone going to a
    // step, a detour and the way back.
    for way in ["Space", "the phone", "a detour"] {
        let home = tempfile::tempdir().unwrap();
        let (mut app, [_, cross, _, photo]) = four_pictures(home.path());
        look_at(&mut app, photo);
        match way {
            "Space" => key(&mut app, Op::Next),
            "the phone" => {
                let go = lantern_remote::Command::Go { step: cross.get() };
                let _ = app.update(Message::Remote(RemoteMsg::Command(go)));
            }
            _ => {
                app.engine
                    .0
                    .show_now(std::sync::Arc::new(passage("Salmo 23")));
                let _ = app.update(Message::Show(ShowMsg::Resume));
            }
        }
        let at = if way == "a detour" {
            "Welcome"
        } else {
            "Cross"
        };
        assert_eq!(on(&app), Some((at.into(), 0)), "{way}");
        assert_eq!(lined_up(&app).as_deref(), Some("Photo"), "{way} keeps it");
        // Enter shows it as the plan's step, not as a detour.
        key(&mut app, Op::Enter);
        assert_eq!(
            app.engine.0.current_step().map(|step| step.id),
            Some(photo),
            "after {way}"
        );
    }
}

#[test]
fn a_step_looked_at_lets_go_once_reached_or_passed_or_let_go_of() {
    use super::pointer::DOUBLE_CLICK;
    let click = |app: &mut App, step| {
        let _ = app.update(Message::Pointer(PointerMsg::Click(Clicked::Step(step))));
    };
    // Its step goes on; the plan goes on past a step already shown; Esc;
    // its row clicked again; a result lined up in its place.
    for way in ["reached", "passed", "Esc", "clicked again", "replaced"] {
        let home = tempfile::tempdir().unwrap();
        let (mut app, [welcome, _, _, photo]) = four_pictures(home.path());
        key(&mut app, Op::Next);
        match way {
            "reached" => {
                look_at(&mut app, photo);
                key(&mut app, Op::Next);
                key(&mut app, Op::Next);
                assert_eq!(on(&app), Some(("Photo".into(), 0)));
            }
            "passed" => {
                look_at(&mut app, welcome);
                key(&mut app, Op::Next);
            }
            "Esc" => {
                look_at(&mut app, photo);
                key(&mut app, Op::ClearSearch);
            }
            "clicked again" => {
                click(&mut app, photo);
                std::thread::sleep(DOUBLE_CLICK);
                click(&mut app, photo);
            }
            _ => {
                look_at(&mut app, photo);
                key(&mut app, Op::Search);
                let _ = app.update(Message::Search(SearchMsg::Picked("dQw4w9WgXcQ".into())));
                let id = app.searching.search.groups()[0].hits[0].id.clone();
                let _ = app.update(Message::Search(SearchMsg::Pick(id)));
            }
        }
        assert_eq!(app.selected, None, "{way}: its row lets go");
        if way != "replaced" {
            assert_eq!(lined_up(&app), None, "{way}: Up next is back");
        }
        if way == "clicked again" {
            std::thread::sleep(DOUBLE_CLICK);
            click(&mut app, photo);
            click(&mut app, photo);
            assert_eq!(
                app.engine.0.current_step().map(|step| step.id),
                Some(photo),
                "a double click shows it as the plan's step"
            );
        }
    }
}

/// Whether the search box has the keyboard once `task` is done: the
/// focus it gives or takes, done on the box as iced does it.
fn typing_after(task: iced::Task<Message>, typing: &mut bool) {
    use iced::advanced::widget::Operation;
    use iced::advanced::widget::operation::Focusable;
    use iced::futures::{FutureExt, StreamExt};

    struct SearchBox<'a>(&'a mut bool);
    impl Focusable for SearchBox<'_> {
        fn is_focused(&self) -> bool {
            *self.0
        }
        fn focus(&mut self) {
            *self.0 = true;
        }
        fn unfocus(&mut self) {
            *self.0 = false;
        }
    }
    let Some(mut actions) = iced_runtime::task::into_stream(task) else {
        return;
    };
    let search = iced::advanced::widget::Id::from(crate::dashboard::SEARCH_BOX);
    while let Some(Some(action)) = actions.next().now_or_never() {
        if let iced_runtime::Action::Widget(mut operation) = action {
            let bounds = iced::Rectangle::default();
            operation.focusable(Some(&search), bounds, &mut SearchBox(typing));
        }
    }
}

/// Esc on the dashboard: the search box lets go of the keyboard first,
/// as iced's text input does, then the app hears it.
fn esc(app: &mut App, typing: &mut bool) {
    *typing = false;
    let task = app.update(Message::Key {
        op: Op::ClearSearch,
        waits: crate::keys::Waits::No,
    });
    app.stage = app.engine.0.stage();
    typing_after(task, typing);
}

/// A key on the dashboard, as iced hands it out: the search box types its
/// text while it has the keyboard, as iced's text input does, again at
/// each repeat of a key held down; then the key listener hears it, as used
/// if the box typed it. The focus each answer gives or takes is followed.
fn keyboard(app: &mut App, typing: &mut bool, event: iced::keyboard::Event) {
    let mut heard = Vec::new();
    let mut status = iced::event::Status::Ignored;
    if let iced::keyboard::Event::KeyPressed {
        text: Some(text), ..
    } = &event
        && *typing
    {
        let query = format!("{}{text}", app.searching.search.query);
        heard.push(Message::Search(SearchMsg::Query(query)));
        status = iced::event::Status::Captured;
    }
    let event = iced::Event::Keyboard(event);
    heard.extend(crate::keys::key_event(
        event,
        status,
        iced::window::Id::unique(),
    ));
    for message in heard {
        let task = app.update(message);
        app.stage = app.engine.0.stage();
        typing_after(task, typing);
    }
}

/// The key that types `c`, as iced names it.
fn named(c: char) -> iced::keyboard::Key {
    use iced::keyboard::{Key, key::Named};
    match c {
        ' ' => Key::Named(Named::Space),
        c => Key::Character(c.to_string().into()),
    }
}

/// The key that types `c`, pressed; `repeat`: again, as a key held down
/// repeats.
fn pressed(c: char, repeat: bool) -> iced::keyboard::Event {
    use iced::keyboard::{Event, Location, Modifiers, key};
    Event::KeyPressed {
        key: named(c),
        modified_key: named(c),
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: Some(c.to_string().into()),
        repeat,
    }
}

/// The key that types `c`, let go of.
fn released(c: char) -> iced::keyboard::Event {
    use iced::keyboard::{Event, Location, Modifiers, key};
    Event::KeyReleased {
        key: named(c),
        modified_key: named(c),
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
    }
}

/// Keys typed on the dashboard one by one, each let go of before the next.
fn typed(app: &mut App, typing: &mut bool, text: &str) {
    for c in text.chars() {
        keyboard(app, typing, pressed(c, false));
        keyboard(app, typing, released(c));
    }
}

#[test]
fn after_esc_lets_go_of_a_look_space_goes_on_and_typing_searches() {
    // Its row clicked, or a search typed while it was looked at: Ctrl+K
    // gave the box the keyboard, and the Esc that emptied it kept it.
    for way in ["clicked", "searched"] {
        // Then Space; a search typed with a pause longer than the one that
        // lets a space between words go (`STRAY`); or Space held down.
        for then in ["Space", "a search", "Space held"] {
            let home = tempfile::tempdir().unwrap();
            let (mut app, [_, _, _, photo]) = four_pictures(home.path());
            let mut typing = false;
            look_at(&mut app, photo);
            if way == "searched" {
                let search = app.update(Message::Key {
                    op: Op::Search,
                    waits: crate::keys::Waits::No,
                });
                typing_after(search, &mut typing);
                let _ = app.update(Message::Search(SearchMsg::Query("vid".into())));
                esc(&mut app, &mut typing);
                assert!(typing, "Esc emptying the box leaves it the keyboard");
                assert_eq!(app.selected, Some(photo), "and the look");
            }
            esc(&mut app, &mut typing);
            assert_eq!(app.selected, None, "{way}: Esc lets go of it");
            match then {
                "Space" => {
                    typed(&mut app, &mut typing, " ");
                    assert_eq!(on(&app), Some(("Cross".into(), 0)), "{way}: Space goes on");
                    assert_eq!(app.searching.search.query, "", "{way}: nothing typed");
                }
                "a search" => {
                    typed(&mut app, &mut typing, "how");
                    std::thread::sleep(super::search::STRAY);
                    typed(&mut app, &mut typing, " great");
                    let still = Some(("Welcome".into(), 0));
                    assert_eq!(on(&app), still, "{way}: typing a search moves nothing");
                    assert_eq!(app.searching.search.query, "how great", "{way}: typed");
                }
                _ => {
                    for repeat in [false, true, true] {
                        keyboard(&mut app, &mut typing, pressed(' ', repeat));
                    }
                    keyboard(&mut app, &mut typing, released(' '));
                    let once = Some(("Cross".into(), 0));
                    assert_eq!(on(&app), once, "{way}: held, Space goes on once");
                    assert_eq!(app.searching.search.query, "", "{way}: nothing typed");
                    typed(&mut app, &mut typing, " ");
                    let again = Some(("Hymn".into(), 0));
                    assert_eq!(on(&app), again, "{way}: let go of, it goes on again");
                }
            }
        }
    }
}

#[test]
fn a_step_that_shows_nothing_looked_at_says_so_through_the_presses() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add_resource(None, &hymn("Santo"));
    let slot = app.engine.0.add(
        None,
        "Song request",
        lantern_engine::Action::Live {
            hint: Some(lantern_engine::Query::new("!yt")),
            shown: Vec::new(),
        },
    );
    start(&mut app);
    key(&mut app, Op::Next);
    look_at(&mut app, slot);
    assert_eq!(app.preview_says().0, "looked at");
    key(&mut app, Op::Next);
    key(&mut app, Op::Next);
    assert_eq!(
        on(&app),
        Some(("Santo".into(), 2)),
        "Space turns the slides"
    );
    assert_eq!(app.preview_says().0, "looked at", "not the next press");
}

#[test]
fn in_a_slot_for_searching_enter_shows_it_at_once() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add(
        None,
        "Song request",
        lantern_engine::Action::Live {
            hint: Some(lantern_engine::Query::new("!yt")),
            shown: Vec::new(),
        },
    );
    start(&mut app);
    key(&mut app, Op::Next);
    assert_eq!(app.enter_hint(), Some(("Enter shows it".into(), true)));
    listed(&mut app);
    key(&mut app, Op::Enter);
    assert!(app.engine.0.stage().program.is_some(), "on at once");
}

#[test]
fn undo_says_what_it_puts_back() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine.0.add_resource(None, &hymn("Santo"));
    start(&mut app);
    assert_eq!(app.undo_take_words(), None, "nothing taken yet");
    key(&mut app, Op::Next);
    key(&mut app, Op::Next);
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Oops")));
    assert_eq!(
        app.undo_take_words().as_deref(),
        Some("Undo take · put back slide 2 of Santo · Ctrl+Z")
    );
    // While a search is typed Ctrl+Z is the box's: the pill doesn't offer it.
    let _ = app.update(Message::Search(SearchMsg::Query("phoo".into())));
    assert_eq!(
        app.undo_take_words().as_deref(),
        Some("Undo take · put back slide 2 of Santo")
    );
    // Unlocked, undo is of edits: the pill is gone.
    key(&mut app, Op::Unlock);
    assert_eq!(app.undo_take_words(), None);
}

#[test]
fn a_show_kept_as_a_plan_asks_again_at_its_end_only_for_what_came_after() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Welcome")));
    key(&mut app, Op::Save);
    end_the_show(&mut app);
    assert!(asked(&app).is_none(), "kept as it was");

    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Welcome")));
    key(&mut app, Op::Save);
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Verse")));
    end_the_show(&mut app);
    let id = asked(&app).expect("the verse isn't kept yet").id().clone();
    // Not answered, it is still asked through a show that asks nothing.
    end_the_show(&mut app);
    assert_eq!(asked(&app).map(|show| show.id()), Some(&id));
    assert_eq!(waiting(&app), std::slice::from_ref(&id));

    // Kept, it writes over the plan kept during that show: one plan, with
    // the verse.
    let plans = || {
        plans_in(&home.path().join("data").join("plans"))
            .into_iter()
            .map(|(path, _)| path)
            .collect::<Vec<_>>()
    };
    let before = plans();
    answer(&mut app, &id, true);
    assert_eq!(plans(), before, "the same plan, written over");
    let kept: Vec<Vec<String>> = before
        .iter()
        .map(|path| labels(&lantern_engine::Plan::load(path).unwrap()))
        .collect();
    assert!(
        kept.contains(&vec!["Welcome".to_string(), "Verse".to_string()]),
        "{kept:?}"
    );
    assert_eq!(waiting(&app), []);
    // The show running now keeps a plan of its own.
    assert!(app.engine.0.show().kept_into().is_none());
}

#[test]
fn a_grown_plan_kept_at_the_end_while_open_in_plan_is_kept_through_it() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Welcome")));
    key(&mut app, Op::Save);
    let path = kept_into(&app);
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Verse")));
    end(&mut app);
    assert!(asked(&app).is_some(), "the verse is asked about");

    // Opened in Plan and renamed before the answer.
    let _ = app.switch_plan(crate::plan::files::Switch::Open(path.clone()));
    app.plan_files.plans.edit_name(&app.engine.0);
    app.plan_files.plans.type_name("Morning".into());
    app.plan_files.plans.submit_name(&app.engine.0);

    answer_ended(&mut app, true);
    // The plan open takes the verse, keeps its name, and its file says
    // the same: one writer.
    let open = app.engine.0.plan();
    assert_eq!(labels(&open), ["Welcome", "Verse"]);
    assert_eq!(open.title, "Morning");
    assert_eq!(app.plan_files.plans.file(), Some(path.as_path()));
    let file = lantern_engine::Plan::load(&path).unwrap();
    assert_eq!(labels(&file), ["Welcome", "Verse"]);
    assert_eq!(file.title, "Morning");
}

#[test]
fn a_grown_plan_kept_before_a_crash_is_kept_again_in_the_same_plan() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Welcome")));
    key(&mut app, Op::Save);
    let path = kept_into(&app);

    // Lantern stops here, as in a crash; another start takes the show up
    // again from a copy of its file, and its log knows where it was kept.
    let after = tempfile::tempdir().unwrap();
    let dir = shows(after.path());
    std::fs::create_dir_all(&dir).unwrap();
    let file = app.engine.0.show_file().unwrap();
    std::fs::copy(&file, dir.join(file.file_name().unwrap())).unwrap();
    let mut app = booted(after.path());
    assert!(app.unplanned(), "back in the show with no plan");
    assert_eq!(kept_into(&app), path);
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Verse")));
    key(&mut app, Op::Save);
    let plans = plans_in(path.parent().unwrap());
    assert_eq!(plans.len(), 1, "one plan, kept again");
    assert_eq!(labels(&plans[0].1), ["Welcome", "Verse"]);
}

#[test]
fn every_show_not_answered_waits_through_a_restart_and_is_answered_on_its_own() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    saved(&mut app);
    let file = app.plan_files.plans.file().expect("written").to_path_buf();

    // Show A adds a step and ends, its ask left unanswered; show B of the
    // same plan adds its own and ends. Both wait, and B is asked on the
    // End card; nothing is kept that nobody asked for.
    let mut shows = Vec::new();
    for added in ["Late", "Other"] {
        start(&mut app);
        key(&mut app, Op::Next);
        key(&mut app, Op::Unlock);
        app.engine.0.add_resource(None, &still(home.path(), added));
        end(&mut app);
        shows.push(asked(&app).expect("asked").id().clone());
    }
    let (a, b) = (shows[0].clone(), shows[1].clone());
    assert_eq!(waiting(&app), [b.clone(), a.clone()]);
    assert_eq!(plans_in(file.parent().unwrap()).len(), 1, "no copies");

    // Lantern starts again: both still wait, read from their logs.
    let mut app = booted(home.path());
    assert_eq!(waiting(&app), [b.clone(), a.clone()]);
    assert!(asked(&app).is_none(), "no show just ended");

    // B's are kept in the plan. A's would undo them: refused, A waits.
    answer(&mut app, &b, true);
    assert_eq!(
        labels(&lantern_engine::Plan::load(&file).unwrap()),
        ["Welcome", "Other"]
    );
    answer(&mut app, &a, true);
    assert!(
        said(&app).contains("changed since the show"),
        "{}",
        said(&app)
    );
    assert_eq!(
        labels(&lantern_engine::Plan::load(&file).unwrap()),
        ["Welcome", "Other"]
    );
    assert_eq!(waiting(&app), std::slice::from_ref(&a));
    answer(&mut app, &a, false);
    assert_eq!(waiting(&app), []);
    assert_eq!(waiting(&booted(home.path())), [], "answered, in the logs");
}

#[test]
fn keeping_a_shows_changes_never_writes_over_planning_done_since() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    saved(&mut app);
    let file = app.plan_files.plans.file().expect("written").to_path_buf();

    start(&mut app);
    key(&mut app, Op::Next);
    key(&mut app, Op::Unlock);
    app.engine.0.add_resource(None, &still(home.path(), "Late"));
    end(&mut app);
    assert!(asked(&app).is_some(), "the edit is asked about");

    // Planning goes on before the answer.
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Photo"));
    saved(&mut app);
    answer_ended(&mut app, true);
    assert_eq!(
        labels(&app.engine.0.plan()),
        ["Welcome", "Photo"],
        "the planning stays"
    );
    assert_eq!(
        labels(&lantern_engine::Plan::load(&file).unwrap()),
        ["Welcome", "Photo"]
    );
    assert_eq!(plans_in(file.parent().unwrap()).len(), 1, "no copy beside");
    assert!(
        said(&app).contains("changed since the show"),
        "{}",
        said(&app)
    );
    assert!(asked(&app).is_some(), "still asked");
}

#[test]
fn keeping_a_shows_changes_never_undoes_a_start_time_set_since() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    saved(&mut app);
    let file = app.plan_files.plans.file().expect("written").to_path_buf();
    start(&mut app);
    key(&mut app, Op::Next);
    key(&mut app, Op::Unlock);
    app.engine.0.add_resource(None, &still(home.path(), "Late"));
    end(&mut app);
    assert!(asked(&app).is_some());

    // Only the plan's start time changes in Plan before the answer.
    let starts = lantern_engine::TimeOfDay::parse("10:30");
    let _ = app
        .engine
        .0
        .apply_command(lantern_engine::PlanCommand::SetStarts { starts });
    saved(&mut app);
    answer_ended(&mut app, true);
    let open = app.engine.0.read_prepared(Clone::clone);
    assert_eq!(open.starts, starts, "the start time stays");
    assert_eq!(
        labels(&open),
        ["Welcome"],
        "and the plan open isn't written over"
    );
    assert_eq!(lantern_engine::Plan::load(&file).unwrap().starts, starts);
}

/// A plan named, shown with an edit, then renamed and closed in Plan
/// before the keep is answered; the answer comes after `rename`.
fn shown_then_renamed(home: &std::path::Path, name: Option<&str>) -> (App, std::path::PathBuf) {
    let mut app = app(home);
    app.engine.0.add_resource(None, &still(home, "Welcome"));
    if let Some(name) = name {
        app.plan_files.plans.edit_name(&app.engine.0);
        app.plan_files.plans.type_name(name.into());
        app.plan_files.plans.submit_name(&app.engine.0);
    }
    saved(&mut app);
    let file = app.plan_files.plans.file().expect("written").to_path_buf();
    start(&mut app);
    key(&mut app, Op::Next);
    key(&mut app, Op::Unlock);
    app.engine.0.add_resource(None, &still(home, "Late"));
    end(&mut app);
    assert!(asked(&app).is_some());
    app.plan_files.plans.edit_name(&app.engine.0);
    app.plan_files.plans.type_name("Morning".into());
    app.plan_files.plans.submit_name(&app.engine.0);
    let _ = app.switch_plan(crate::plan::files::Switch::New);
    answer_ended(&mut app, true);
    (app, file)
}

#[test]
fn keeping_a_shows_changes_keeps_a_name_given_since_in_a_plan_not_open() {
    let home = tempfile::tempdir().unwrap();
    let (app, file) = shown_then_renamed(home.path(), Some("Evening"));
    let kept = lantern_engine::Plan::load(&file).unwrap();
    assert_eq!(kept.title, "Morning", "the name given since stays");
    assert_eq!(labels(&kept), ["Welcome", "Late"]);
    assert_eq!(waiting(&app), []);
}

#[test]
fn keeping_a_shows_changes_never_brings_back_a_plan_moved_since() {
    let home = tempfile::tempdir().unwrap();
    // An untitled plan's file moves when it is named.
    let (app, file) = shown_then_renamed(home.path(), None);
    assert!(!file.exists(), "the old file doesn't come back");
    let plans: Vec<(String, Vec<String>)> = plans_in(file.parent().unwrap())
        .into_iter()
        .map(|(_, plan)| (plan.title.clone(), labels(&plan)))
        .collect();
    assert_eq!(plans, [("Morning".into(), vec!["Welcome".into()])]);
    assert!(said(&app).contains("isn't where it was"), "{}", said(&app));
    assert!(asked(&app).is_some(), "still asked");
}

#[test]
fn a_grown_plan_put_away_before_the_answer_never_comes_back() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Welcome")));
    key(&mut app, Op::Save);
    let path = kept_into(&app);
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Verse")));
    end(&mut app);
    assert!(asked(&app).is_some());

    // The plan it was kept as is deleted before the answer.
    std::fs::remove_file(&path).unwrap();
    answer_ended(&mut app, true);
    assert!(!path.exists(), "it doesn't come back");
    assert_eq!(plans_in(path.parent().unwrap()).len(), 0, "nor a copy");
    assert!(
        said(&app).starts_with("The plan it was kept as isn't where it was"),
        "{}",
        said(&app)
    );
    answer_ended(&mut app, false);
    assert_eq!(waiting(&app), []);
}

#[test]
fn with_no_plan_ctrl_o_lists_the_plans_on_the_spine_and_enter_plays_one() {
    use crate::plan::files::Mode as Files;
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
    // A new plan, its name half typed, then Show: a show with no plan.
    let _ = app.switch_plan(crate::plan::files::Switch::New);
    app.plan_files.plans.edit_name(&app.engine.0);
    app.plan_files.plans.type_name("Even".into());
    key(&mut app, Op::Mode(Mode::Show));
    assert!(app.unplanned());
    assert_eq!(
        app.input_scope(),
        crate::input::InputScope::Workspace,
        "the new plan's name, typed, is kept: Show has no field for it"
    );

    // The list takes the search's place, and Esc gives it back.
    let browsing = |app: &App| matches!(app.plan_files.plans.mode, Files::Browsing(_));
    key(&mut app, Op::Open);
    assert!(browsing(&app), "listed");
    assert!(!app.searching(), "the arrows are the list's");
    key(&mut app, Op::ClearSearch);
    assert!(!browsing(&app), "Esc goes back");

    key(&mut app, Op::Open);
    key(&mut app, Op::PickNext);
    assert_eq!(app.plan_files.list_pick.as_ref(), Some(&file));
    key(&mut app, Op::Enter);
    assert!(app.plays_a_plan(), "Enter plays the plan picked");
    assert_eq!(app.engine.0.plan().steps().len(), 2);
    assert_eq!(app.plan_files.plans.file(), Some(file.as_path()));
}

#[test]
fn a_search_opened_over_the_list_of_plans_is_what_enter_and_the_spine_take() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    saved(&mut app);
    let _ = app.switch_plan(crate::plan::files::Switch::New);
    key(&mut app, Op::Mode(Mode::Show));
    key(&mut app, Op::Open);
    assert!(app.plans_listed().is_some(), "listed");
    key(&mut app, Op::PickNext);
    // Ctrl+K over the list: the search takes the spine's slot and Enter.
    key(&mut app, Op::Search);
    assert!(app.searching());
    assert!(
        app.plans_listed().is_none(),
        "the list isn't drawn while Enter goes to the search"
    );
    key(&mut app, Op::Enter);
    assert!(!app.plays_a_plan(), "Enter didn't play the plan picked");
}

#[test]
fn a_field_left_typing_in_plan_takes_no_keys_in_show() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    // A start time half typed in Plan, then Show with no plan.
    app.plan_edit.starts_typed = Some("10:".into());
    key(&mut app, Op::Mode(Mode::Show));
    assert!(app.unplanned());
    assert_eq!(
        app.input_scope(),
        crate::input::InputScope::Workspace,
        "Show draws no such field: the keys are the show's"
    );
    key(&mut app, Op::Open);
    assert!(
        app.plans_listed().is_some(),
        "Ctrl+O lists the plans at once"
    );
}

#[test]
fn opening_in_show_with_no_plans_saved_keeps_the_search_not_the_list() {
    use crate::plan::files::Mode as Files;
    let home = tempfile::tempdir().unwrap();
    let app = booted(home.path());
    assert!(app.unplanned());
    assert!(
        !matches!(app.plan_files.plans.mode, Files::Browsing(_)),
        "the plans are listed only on Ctrl+O"
    );
}

#[test]
fn playing_the_plan_keeps_its_name_still_being_typed() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    app.plan_files.plans.edit_name(&app.engine.0);
    app.plan_files.plans.type_name("Evening".into());
    start(&mut app);
    assert_eq!(
        app.input_scope(),
        crate::input::InputScope::Workspace,
        "no field left open"
    );
    assert_eq!(
        app.engine.0.read_prepared(|plan| plan.title.clone()),
        "Evening"
    );
}

#[test]
fn a_shows_plan_unlocked_for_a_change_has_its_search_dropped_from_the_strip() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    start(&mut app);
    assert!(app.spine_shown(), "a show's plan, locked: the spine");
    // Unlocked, the plan's editable list takes the spine's place, so the
    // search can't be a row on it: it drops from the strip, as in Plan.
    key(&mut app, Op::Unlock);
    assert!(app.can_edit());
    assert!(!app.spine_shown());
    key(&mut app, Op::Unlock);
    assert!(app.spine_shown(), "locked again, the spine is back");
    key(&mut app, Op::Mode(Mode::Plan));
    key(&mut app, Op::Mode(Mode::Plan));
    assert!(!app.spine_shown(), "Plan has no spine");
}

#[test]
fn a_name_being_typed_closes_as_the_plan_locks_again_whatever_locked_it() {
    // The clicker going on, or Ctrl+E.
    for lock in [Op::Next, Op::Unlock] {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let [_, _, hymn] = ["Welcome", "Cross", "Hymn"]
            .map(|title| app.engine.0.add_resource(None, &still(home.path(), title)));
        start(&mut app);
        key(&mut app, Op::Next);
        key(&mut app, Op::Unlock);
        let _ = app.update(Message::PlanEdit(PlanEditMsg::Select(hymn)));
        key(&mut app, Op::Rename);
        assert_eq!(app.input_scope(), crate::input::InputScope::InlineEdit);
        key(&mut app, lock);
        assert!(!app.can_edit(), "{lock:?} locks it");
        // The Enter meant for the name shows nothing.
        let was = on(&app);
        key(&mut app, Op::Enter);
        assert_eq!(on(&app), was, "after {lock:?}, Enter shows nothing");
        // → goes on, as it does with no field open.
        key(&mut app, Op::In);
        assert_ne!(on(&app), was, "after {lock:?}, → goes on");
    }
}

/// Picks the saved plan `file` in the list of plans on the spine.
fn pick_plan(app: &mut App, file: &Path) {
    key(app, Op::Open);
    for _ in 0..6 {
        if app.plan_files.list_pick.as_deref() == Some(file) {
            return;
        }
        key(app, Op::PickNext);
    }
    panic!("{} isn't listed", file.display());
}

#[test]
fn playing_a_plan_with_nothing_to_show_is_refused_in_show_with_what_is_on_still_on() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let _ = app
        .engine
        .0
        .apply_command(lantern_engine::PlanCommand::CreateSectionWithSteps {
            name: "Worship".into(),
            steps: Vec::new(),
            at: lantern_engine::Place {
                index: 0,
                section: None,
            },
        });
    saved(&mut app);
    let file = app.plan_files.plans.file().expect("written").to_path_buf();
    let _ = app.switch_plan(crate::plan::files::Switch::New);
    key(&mut app, Op::Mode(Mode::Show));
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Verse")));
    pick_plan(&mut app, &file);
    key(&mut app, Op::Enter);
    assert_eq!(app.service.mode, Mode::Show, "still in Show");
    assert!(app.unplanned(), "the show with no plan goes on");
    assert_eq!(on(&app).map(|(title, _)| title).as_deref(), Some("Verse"));
    let why = app.motion.why().map(|(why, _)| why.to_string());
    assert!(
        why.as_deref()
            .is_some_and(|why| why.contains("nothing to show")),
        "{why:?}"
    );
}

#[test]
fn playing_a_plan_the_look_round_worries_about_asks_in_show_over_what_is_on() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    // A step whose file is gone: the look round says so.
    let gone = still(home.path(), "Gone");
    app.engine.0.add_resource(None, &gone);
    let lantern_engine::Location::File(path) = &gone.location else {
        unreachable!()
    };
    std::fs::remove_file(path).unwrap();
    saved(&mut app);
    let file = app.plan_files.plans.file().expect("written").to_path_buf();
    let _ = app.switch_plan(crate::plan::files::Switch::New);
    key(&mut app, Op::Mode(Mode::Show));
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Verse")));
    pick_plan(&mut app, &file);
    key(&mut app, Op::Enter);
    assert!(app.service.starting.is_some(), "the look round asks");
    assert_eq!(app.service.mode, Mode::Show);
    assert!(app.unplanned(), "the show with no plan goes on meanwhile");
    assert_eq!(on(&app).map(|(title, _)| title).as_deref(), Some("Verse"));
    let _ = app.update(Message::Mode(ModeMsg::StartAnyway));
    assert!(app.plays_a_plan(), "started anyway");
    assert_eq!(
        on(&app).map(|(title, _)| title).as_deref(),
        Some("Verse"),
        "what was on stays on"
    );
}

#[test]
fn with_no_plan_the_arrows_and_enter_never_show_again_what_was_shown() {
    let home = tempfile::tempdir().unwrap();
    let mut app = booted(home.path());
    for title in ["Welcome", "Verse"] {
        app.engine
            .0
            .show_now(std::sync::Arc::new(still(home.path(), title)));
    }
    let _ = app.update(Message::Mode(ModeMsg::Set(Mode::Show)));
    app.engine.0.clear();
    for op in [Op::PickPrev, Op::PickPrev, Op::PickNext, Op::Enter] {
        key(&mut app, op);
    }
    assert!(on(&app).is_none(), "nothing went back on: {:?}", on(&app));
}

#[test]
fn with_no_plan_the_search_and_the_list_of_plans_take_turns() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    saved(&mut app);
    let _ = app.switch_plan(crate::plan::files::Switch::New);
    key(&mut app, Op::Mode(Mode::Show));
    key(&mut app, Op::Open);
    assert!(app.plans_listed().is_some());
    key(&mut app, Op::Search);
    assert!(
        !matches!(
            app.plan_files.plans.mode,
            crate::plan::files::Mode::Browsing(_)
        ),
        "the search closes the list"
    );
    key(&mut app, Op::ClearSearch);
    key(&mut app, Op::Open);
    assert!(app.plans_listed().is_some(), "Ctrl+O lists them again");
}

#[test]
fn the_plan_open_plays_from_a_show_with_no_plan_whatever_that_show_grew() {
    // Something to show, and the show with no plan has grown nothing:
    // it plays.
    let home = tempfile::tempdir().unwrap();
    let mut first = app(home.path());
    first
        .engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    saved(&mut first);
    let file = first
        .plan_files
        .plans
        .file()
        .expect("written")
        .to_path_buf();
    key(&mut first, Op::Mode(Mode::Show));
    assert!(first.unplanned());
    pick_plan(&mut first, &file);
    key(&mut first, Op::Enter);
    if first.service.starting.is_some() {
        let _ = first.update(Message::Mode(ModeMsg::StartAnyway));
    }
    assert!(first.plays_a_plan(), "{:?}", first.motion.why());

    // Only a section, while the show with no plan has grown a step: it
    // is refused, and says so.
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    let _ = app
        .engine
        .0
        .apply_command(lantern_engine::PlanCommand::CreateSectionWithSteps {
            name: "Worship".into(),
            steps: Vec::new(),
            at: lantern_engine::Place {
                index: 0,
                section: None,
            },
        });
    saved(&mut app);
    let file = app.plan_files.plans.file().expect("written").to_path_buf();
    key(&mut app, Op::Mode(Mode::Show));
    app.engine
        .0
        .show_now(std::sync::Arc::new(still(home.path(), "Verse")));
    pick_plan(&mut app, &file);
    key(&mut app, Op::Enter);
    assert!(app.unplanned(), "the show with no plan goes on");
    let why = app.motion.why().map(|(why, _)| why.to_string());
    assert!(
        why.as_deref()
            .is_some_and(|why| why.contains("nothing to show")),
        "{why:?}"
    );
}

#[test]
fn the_reading_line_lets_go_with_nothing_on_and_waits_while_no_road_is_drawn() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    saved(&mut app);
    start(&mut app);
    // Waiting at the start, nothing is on: a frame lets the ask go.
    app.service.reading = true;
    let _ = app.update(Message::Feed(crate::FeedMsg::Frame));
    assert!(!app.service.reading, "nothing on to bring to the line");

    // On, with the settings over the panes: no road is drawn, so the ask
    // waits, with no frames asked for, until it is again.
    key(&mut app, Op::Next);
    assert!(app.service.reading, "moving on asks for the line");
    key(&mut app, Op::Settings);
    assert!(!app.road_drawn());
    let _ = app.update(Message::Feed(crate::FeedMsg::Frame));
    assert!(app.service.reading, "it waits for the road");
    key(&mut app, Op::Settings);
    assert!(app.road_drawn(), "the settings closed");
    assert!(app.service.reading);

    // Drawn again after the plan was unlocked and locked again, the road
    // asks for the line itself.
    app.service.reading = false;
    key(&mut app, Op::Unlock);
    assert!(!app.road_drawn());
    key(&mut app, Op::Unlock);
    assert!(app.service.reading, "locked again: back to the line");
}

#[test]
fn an_open_template_is_listed_once_on_the_spine_and_the_arrows_go_past_it() {
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    saved(&mut app);
    let alpha = app.plan_files.plans.file().expect("written").to_path_buf();
    let _ = app.switch_plan(crate::plan::files::Switch::New);
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Cross"));
    let _ = app
        .engine
        .0
        .apply_command(lantern_engine::PlanCommand::SetTemplate { template: true });
    saved(&mut app);
    let gamma = app.plan_files.plans.file().expect("written").to_path_buf();
    key(&mut app, Op::Mode(Mode::Show));
    key(&mut app, Op::Open);
    let entries = app.plans_listed().expect("listed");
    let order: Vec<_> = app
        .plan_files
        .plans
        .listed(entries, true)
        .into_iter()
        .map(|entry| entry.path.clone())
        .collect();
    assert_eq!(
        order,
        [gamma, alpha.clone()],
        "the open template once, first"
    );
    // The arrows reach the plan after it.
    let mut picked = Vec::new();
    for _ in 0..3 {
        key(&mut app, Op::PickNext);
        picked.extend(app.plan_files.list_pick.clone());
    }
    assert!(picked.contains(&alpha), "{picked:?}");
}

#[cfg(unix)]
#[test]
fn a_keep_its_show_couldnt_note_is_asked_again_and_kept_once_noted() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let mut app = app(home.path());
    app.engine
        .0
        .add_resource(None, &still(home.path(), "Welcome"));
    saved(&mut app);
    let file = app.plan_files.plans.file().expect("written").to_path_buf();
    start(&mut app);
    key(&mut app, Op::Next);
    key(&mut app, Op::Unlock);
    app.engine.0.add_resource(None, &still(home.path(), "Late"));
    end(&mut app);
    let id = asked(&app).expect("asked").id().clone();

    // The show's file can't be written: the plan is kept, the show still
    // waits, and says why.
    let log = shows(home.path()).join(format!("{id}.jsonl"));
    let mode = |log: &Path, bits| {
        std::fs::set_permissions(log, std::fs::Permissions::from_mode(bits)).unwrap();
    };
    mode(&log, 0o444);
    answer(&mut app, &id, true);
    assert_eq!(
        labels(&lantern_engine::Plan::load(&file).unwrap()),
        ["Welcome", "Late"]
    );
    assert!(said(&app).contains("asked again"), "{}", said(&app));
    assert_eq!(waiting(&app), std::slice::from_ref(&id), "the log decides");

    // Asked again, the plan holds the changes already: kept, and noted.
    mode(&log, 0o644);
    answer(&mut app, &id, true);
    assert!(
        said(&app).starts_with("The changes are kept"),
        "{}",
        said(&app)
    );
    assert_eq!(waiting(&app), []);
    assert_eq!(
        labels(&lantern_engine::Plan::load(&file).unwrap()),
        ["Welcome", "Late"]
    );
}
