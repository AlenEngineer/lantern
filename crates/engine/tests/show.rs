//! The service as a show: what the operator's verbs do to the stage and
//! to the show's log, and what a crash leaves to pick up.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use lantern_engine::{
    Action, BadLine, Engine, Enter, Kind, Location, Look, MediaReport, Meets, Moved, Plan,
    PlanCommand, Playback, Refused, Resource, ResourceId, Show, ShowStore, SourceId, Step, StepId,
    StepSound,
};

fn resource(title: &str, kind: Kind, location: Location) -> Resource {
    let source = SourceId::new("test").unwrap();
    Resource::new(ResourceId::new(&source, title), title, kind, location)
}

fn image(title: &str) -> Resource {
    resource(title, Kind::Image, Location::Url(title.into()))
}

fn document(title: &str) -> Resource {
    resource(
        title,
        Kind::Document,
        Location::File(format!("/{title}.pdf").into()),
    )
}

fn video(title: &str) -> Resource {
    resource(
        title,
        Kind::Video,
        Location::File(format!("/{title}.mp4").into()),
    )
}

/// What is on program: its title and frame.
fn on(engine: &Engine) -> Option<(String, usize)> {
    let program = engine.stage().program?;
    Some((program.resource.title.clone(), program.frame()))
}

fn title(engine: &Engine) -> Option<String> {
    on(engine).map(|(title, _)| title)
}

fn current(engine: &Engine) -> Option<StepId> {
    engine.current_step().map(|step| step.id)
}

/// The program's playback and where it is.
fn timed(engine: &Engine) -> Option<(Playback, Duration)> {
    let program = engine.stage().program?;
    let timed = program.timed()?;
    Some((timed.playback, timed.position))
}

/// Tells the engine what a renderer would: how many pages, or how long.
fn report(engine: &Engine, report: MediaReport) {
    let scene = engine.stage().program.unwrap().id;
    assert!(engine.report(scene, report));
}

fn pages(engine: &Engine, count: usize) {
    report(
        engine,
        MediaReport::Frames(NonZeroUsize::new(count).unwrap()),
    );
}

fn a_minute_long(engine: &Engine) {
    report(
        engine,
        MediaReport::Timeline {
            duration: Some(Duration::from_secs(60)),
        },
    );
}

/// Removes `step` by a command, as the dashboard does during a service.
fn remove(engine: &Engine, step: StepId) {
    let ids = vec![step];
    engine
        .apply_command(PlanCommand::RemoveSteps { ids })
        .unwrap();
}

fn near(at: Duration, to: Duration) -> bool {
    at.abs_diff(to) < Duration::from_millis(500)
}

/// Does `what` to the stage, then checks that the show's log, read back,
/// says what is on it: the rule in ARCHITECTURE.md.
fn logged<R>(engine: &Engine, what: impl FnOnce(&Engine) -> R) -> R {
    let done = what(engine);
    let show = engine.show();
    let (show, report) = Show::from_jsonl(show.id(), &show.to_jsonl().unwrap()).unwrap();
    assert!(report.is_clean(), "{report:?}");
    let (place, stage) = (show.place(), engine.stage());
    let in_log = place
        .resource
        .as_ref()
        .map(|r| (r.title.clone(), place.frame));
    assert_eq!(in_log, on(engine));
    assert_eq!(show.is_black(), stage.blackout);
    assert_eq!(
        place.playback(),
        timed(engine).map(|(playback, _)| playback)
    );
    // The log's clock runs while it plays; the stage's waits for a report.
    if let Some((Playback::Paused, at)) = timed(engine) {
        let in_log = place.media_at(std::time::SystemTime::now()).unwrap();
        assert!(near(in_log, at), "{in_log:?} in the log, {at:?} on stage");
    }
    done
}

// ----- 2a: black lifts, onto the same picture -----------------------------

#[test]
fn next_or_back_while_black_lifts_the_black_onto_the_same_picture() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    let notes = plan.show(document("Sermon Notes"));
    plan.show(image("Closing"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    pages(&engine, 3);

    engine.set_blackout(true);
    assert_eq!(engine.next(), Moved::Lifted);
    assert!(!engine.stage().blackout);
    assert_eq!(on(&engine), Some(("Sermon Notes".into(), 0)), "not page 2");
    assert_eq!(current(&engine), Some(notes));

    assert_eq!(engine.next(), Moved::Frame(1));
    engine.set_blackout(true);
    assert_eq!(engine.prev(), Moved::Lifted);
    assert_eq!(on(&engine), Some(("Sermon Notes".into(), 1)), "not page 1");
    assert!(!engine.show().is_black());

    // Turning the slides of what is seen, the plan left where it is, lifts it too.
    engine.set_blackout(true);
    assert!(engine.next_frame());
    assert_eq!(on(&engine), Some(("Sermon Notes".into(), 1)));
    assert!(!engine.stage().blackout);
}

#[test]
fn going_to_a_page_while_black_lifts_the_black_onto_it() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    plan.show(document("Sermon Notes"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    pages(&engine, 3);

    engine.set_blackout(true);
    assert!(engine.goto_frame(2));
    assert!(!engine.stage().blackout);
    assert_eq!(on(&engine), Some(("Sermon Notes".into(), 2)));
}

/// The show started again and cut short by a crash at its first step, then
/// taken up in a new engine: it waits to be picked up.
fn cut_short(engine: Engine) -> Engine {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    engine.keep_shows(store.clone());
    engine.start_show(None).unwrap();
    engine.next();
    drop(engine);
    let engine = Engine::new();
    engine.keep_shows(store);
    let show = engine.unfinished_show().show.unwrap().unwrap();
    assert!(engine.resume_show(show.id()).unwrap().is_clean());
    engine
}

#[test]
fn a_step_goes_on_by_itself_only_while_nothing_holds_it() {
    let check = |case: &str, by_media: bool, hold: fn(Engine) -> Engine, goes: bool| {
        let case = format!(
            "{case}, by {}",
            if by_media { "media end" } else { "clock" }
        );
        let engine = Engine::new();
        let mut plan = Plan::new("Sunday");
        let welcome = plan.show(image("Welcome"));
        let next = plan.show(image("Next"));
        let step = plan.get_mut(welcome).unwrap();
        step.goes_on = true;
        // In the background, so a detour doesn't stop it.
        let piano = Location::File("/piano.mp3".into());
        step.sound = Some(StepSound {
            until: Some(next),
            meets: Meets::Under,
            ..StepSound::new(resource("Piano", Kind::Audio, piano))
        });
        engine.load_plan(plan);
        engine.start_show(None).unwrap();
        engine.next();
        let engine = hold(engine);
        let seen = || {
            let black = engine.stage().blackout;
            let waits = engine.waits_to_pick_up();
            (on(&engine), black, engine.on_detour(), waits)
        };
        let before = seen();

        assert_eq!(engine.may_go_on(), goes, "{case}");
        if by_media {
            let (piano, _) = engine.background().unwrap();
            assert!(engine.report(piano, MediaReport::Ended), "{case}: heard");
        } else {
            engine.go_on_by_itself(None);
        }
        let at = if goes { next } else { welcome };
        assert_eq!(current(&engine), Some(at), "{case}");
        if !goes {
            assert_eq!(seen(), before, "{case}: held as it was");
        }
    };
    let black = |engine: Engine| {
        engine.set_blackout(true);
        engine
    };
    let detour = |engine: Engine| {
        engine.show_now(Arc::new(image("A verse")));
        engine
    };
    for by_media in [false, true] {
        check("plain", by_media, |engine| engine, true);
        check("black", by_media, black, false);
        check("detour", by_media, detour, false);
    }
    // Nothing plays then, so no media can end.
    check("not picked up", false, cut_short, false);
}

// ----- 2b: back to exactly where the plan was left -------------------------

#[test]
fn back_to_the_plan_returns_to_the_same_page() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    let notes = plan.show(document("Sermon Notes"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    pages(&engine, 5);
    assert!(engine.goto_frame(3));

    engine.show_now(Arc::new(image("A verse")));
    let back = engine.return_point().unwrap();
    assert_eq!((back.step, back.frame), (Some(notes), 3));
    assert_eq!(engine.back_to_plan(), Some(notes));
    assert_eq!(on(&engine), Some(("Sermon Notes".into(), 3)));
    assert_eq!(engine.return_point(), None);
    assert_eq!(engine.show().place().frame, 3);
}

#[test]
fn back_to_the_plan_holds_a_video_paused_where_it_was_left() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    let clip = plan.show(video("Testimony"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    a_minute_long(&engine);
    assert_eq!(timed(&engine).unwrap().0, Playback::Playing);
    assert!(engine.seek(Duration::from_secs(20)));

    engine.show_now(Arc::new(image("A verse")));
    thread::sleep(Duration::from_millis(300));
    assert_eq!(logged(&engine, Engine::back_to_plan), Some(clip));
    let (playback, at) = timed(&engine).unwrap();
    assert_eq!(playback, Playback::Paused, "the operator plays it on");
    assert!(near(at, Duration::from_secs(20)), "{at:?}");
}

#[test]
fn back_to_the_plan_from_a_cleared_stage_comes_back_cleared() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(image("Welcome"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    logged(&engine, Engine::clear);
    engine.show_now(Arc::new(image("Oops")));

    assert_eq!(logged(&engine, Engine::back_to_plan), Some(welcome));
    assert_eq!(on(&engine), None, "it was cleared when the detour began");
    assert_eq!(engine.undo_take_label(), None, "emptied: nothing to undo");
    assert_eq!(current(&engine), Some(welcome));
}

#[test]
fn playing_now_what_the_step_already_shows_is_a_detour_until_back_to_the_plan() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    plan.show(image("Welcome"));
    let notes = plan.show(image("Notes"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    engine.next();
    assert!(!engine.on_detour());
    engine.show_now(Arc::new(image("Notes")));
    assert!(engine.on_detour());
    engine.back_to_plan();
    assert!(!engine.on_detour());

    // With no way back held, what the stage shows still counts.
    remove(&engine, notes);
    assert_eq!(engine.return_point(), None);
    assert!(engine.on_detour(), "a removed step's picture is still up");
}

// ----- 2c: undo a take --------------------------------------------------

#[test]
fn undoing_a_take_puts_back_what_was_on_and_says_what() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    let notes = plan.show(document("Sermon Notes"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    assert_eq!(engine.undo_take_label(), None);
    engine.next();
    pages(&engine, 5);
    assert_eq!(engine.undo_take_label().as_deref(), Some("an empty stage"));

    engine.show_now(Arc::new(image("Wrong verse")));
    assert_eq!(
        engine.undo_take_label().as_deref(),
        Some("page 1 of Sermon Notes")
    );
    let plan_revision = engine.plan_revision();
    assert_eq!(
        engine.undo_take().as_deref(),
        Some("page 1 of Sermon Notes")
    );
    assert_eq!(on(&engine), Some(("Sermon Notes".into(), 0)));
    assert_eq!(current(&engine), Some(notes));
    assert_eq!(engine.return_point(), None, "back on the plan");
    assert_eq!(
        engine.plan_revision(),
        plan_revision,
        "the plan is not undone"
    );

    // It is a take of its own: undoing it puts the wrong verse back.
    assert_eq!(engine.undo_take_label().as_deref(), Some("Wrong verse"));
    engine.undo_take();
    assert_eq!(title(&engine).as_deref(), Some("Wrong verse"));
    assert_eq!(engine.takes().len(), 4);

    // An emptied stage has nothing before it to put back.
    engine.clear();
    assert_eq!(engine.undo_take_label(), None);
    assert_eq!(engine.undo_take(), None);
}

#[test]
fn undoing_to_a_page_out_of_its_file_says_its_title_alone() {
    for kind in [Kind::Document, Kind::Presentation] {
        let engine = Engine::new();
        let file = resource("Colours", kind, Location::File("/colours".into()));
        engine.show_now(Arc::new(file.page(1)));
        engine.show_now(Arc::new(image("Wrong verse")));
        // Its one frame is not its file's page 1: the title says which it is.
        let label = engine.undo_take_label();
        assert_eq!(label.as_deref(), Some("Colours · 2"));
    }
}

#[test]
fn undoing_a_take_of_a_video_holds_it_where_it_was() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    plan.show(video("Testimony"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    a_minute_long(&engine);
    assert!(engine.seek(Duration::from_secs(72 / 2)));
    engine.pause();

    engine.show_now(Arc::new(image("Wrong verse")));
    assert_eq!(
        engine.undo_take_label().as_deref(),
        Some("Testimony at 0:36")
    );
    engine.undo_take();
    let (playback, at) = timed(&engine).unwrap();
    assert_eq!(playback, Playback::Paused);
    assert!(near(at, Duration::from_secs(36)), "{at:?}");
}

#[test]
fn undoing_the_first_step_puts_back_what_was_on_as_the_show_started() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    let engine = Engine::new();
    engine.keep_shows(store.clone());
    engine.start_show_without_plan().unwrap();
    logged(&engine, |e| e.show_now(Arc::new(document("Handout"))));
    // Past the end, until its pages are counted.
    logged(&engine, |e| e.goto_frame(6));
    logged(&engine, |e| pages(e, 5));
    logged(&engine, |e| e.set_blackout(true));

    let mut plan = Plan::new("Sunday");
    plan.show(video("Intro"));
    engine.load_plan(plan);
    logged(&engine, |e| e.start_show(None).unwrap());
    assert_eq!(engine.undo_take_label(), None, "it is no take of this show");
    logged(&engine, Engine::next);
    logged(&engine, Engine::next);
    assert_eq!(
        logged(&engine, Engine::undo_take).as_deref(),
        Some("page 5 of Handout")
    );
    assert_eq!(on(&engine), Some(("Handout".into(), 4)));

    // Over something playing; and a crash before its first step keeps it.
    logged(&engine, Engine::undo_take);
    logged(&engine, |e| e.seek(Duration::from_secs(20)));
    logged(&engine, Engine::play);
    let id = logged(&engine, |e| e.start_show(None).unwrap());
    // A log from before its header said what was on reads as an empty stage.
    let log = String::from_utf8(engine.show().to_jsonl().unwrap()).unwrap();
    let older = format!("{}}}\n", log.rsplit_once(r#","stage":"#).unwrap().0);
    let (older, report) = Show::from_jsonl(&id, older.as_bytes()).unwrap();
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(older.place().resource, None);
    drop(engine);
    let engine = Engine::new();
    engine.keep_shows(store);
    assert!(engine.resume_show(&id).unwrap().is_clean());
    assert!(logged(&engine, Engine::pick_up));
    let (playback, at) = timed(&engine).unwrap();
    assert_eq!(playback, Playback::Paused);
    assert!(near(at, Duration::from_secs(20)), "{at:?}");
}

#[test]
fn undo_take_skips_a_retake_that_changes_nothing_and_undoes_back_to_the_plan() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    let clip = plan.show(video("Testimony"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    logged(&engine, Engine::next);

    // The same picture twice is one thing to undo.
    logged(&engine, |e| e.show_now(Arc::new(image("Verse 1"))));
    logged(&engine, |e| e.show_now(Arc::new(image("Verse 2"))));
    logged(&engine, |e| e.show_now(Arc::new(image("Verse 2"))));
    assert_eq!(logged(&engine, Engine::undo_take).unwrap(), "Verse 1");
    assert_eq!(title(&engine).as_deref(), Some("Verse 1"));

    // Going back to the plan is undone to the detour (#435), and again.
    assert_eq!(logged(&engine, Engine::back_to_plan), Some(clip));
    assert_eq!(logged(&engine, Engine::undo_take).unwrap(), "Verse 1");
    assert_eq!(title(&engine).as_deref(), Some("Verse 1"));
    assert_eq!(engine.return_point().unwrap().step, Some(clip));
    logged(&engine, Engine::undo_take);
    assert_eq!(title(&engine).as_deref(), Some("Testimony"));

    // Another page of the same thing, or a video from its start, is a change.
    logged(&engine, |e| e.show_now(Arc::new(document("Handout"))));
    logged(&engine, |e| e.goto_frame(2));
    logged(&engine, |e| e.show_now(Arc::new(document("Handout"))));
    let undone = logged(&engine, Engine::undo_take);
    assert_eq!(undone.as_deref(), Some("page 3 of Handout"));
    logged(&engine, |e| e.show_now(Arc::new(video("Clip"))));
    logged(&engine, |e| e.seek(Duration::from_secs(20)));
    logged(&engine, Engine::pause);
    logged(&engine, |e| e.show_now(Arc::new(video("Clip"))));
    let undone = logged(&engine, Engine::undo_take);
    assert_eq!(undone.as_deref(), Some("Clip at 0:20"));
}

// ----- 2d: what Enter on a search result does --------------------------

#[test]
fn enter_shows_at_once_with_no_plan_or_in_a_slot_and_lines_up_otherwise() {
    let engine = Engine::new();
    assert_eq!(engine.on_enter(), Enter::Show, "no service");
    engine.start_show_without_plan().unwrap();
    assert_eq!(engine.on_enter(), Enter::Show, "a service with no plan");
    engine.end_show();

    let mut plan = Plan::new("Sunday");
    plan.show(image("Welcome"));
    let worship = plan.live("Worship", None);
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    assert_eq!(engine.on_enter(), Enter::LineUp, "a made plan runs");
    engine.go_to(worship).unwrap();
    assert_eq!(engine.on_enter(), Enter::Show, "a slot for searching");
}

// ----- 2e: no plan: one grows ------------------------------------------

#[test]
fn a_service_with_no_plan_grows_one_step_for_each_thing_shown() {
    let engine = Engine::new();
    engine.start_show_without_plan().unwrap();
    engine.show_now(Arc::new(image("Welcome")));
    engine.show_now(Arc::new(image("Announcements")));
    engine.show_now(Arc::new(image("Announcements")));

    let copy = engine.show_copy().unwrap();
    let titles: Vec<_> = copy
        .steps()
        .iter()
        .map(|step| step.label.as_str())
        .collect();
    assert_eq!(
        titles,
        ["Welcome", "Announcements"],
        "shown again, the same step"
    );
    assert_eq!(copy.title, "", "an unnamed plan");
    assert_eq!(current(&engine), Some(copy.steps()[1].id));
    assert!(engine.takes().iter().all(|take| take.step.is_some()));
    assert_eq!(engine.return_point(), None, "never off a plan");

    // The plan it grew is walked like any other.
    assert_eq!(engine.prev(), Moved::Step(copy.steps()[0].id));
    assert_eq!(title(&engine).as_deref(), Some("Welcome"));
    // Something shown from an earlier step goes in after it.
    engine.show_now(Arc::new(image("Prayer")));
    let titles: Vec<_> = engine
        .show_copy()
        .unwrap()
        .steps()
        .iter()
        .map(|step| step.label.clone())
        .collect();
    assert_eq!(titles, ["Welcome", "Prayer", "Announcements"]);
}

// ----- Edits during the service ------------------------------------------

#[test]
fn edits_during_a_service_go_to_its_copy_and_never_the_plan() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    plan.show(image("Welcome"));
    engine.load_plan(plan);
    let (prepared, revision) = engine.plan_and_revision();
    engine.start_show(None).unwrap();
    engine.next();

    let added = engine
        .add_resource(None, &image("Pastor's request"))
        .unwrap();
    assert_eq!(engine.up_next().unwrap().id, added, "the service sees it");
    assert_eq!(engine.show_copy().unwrap().steps().len(), 2);
    assert!(!engine.plan_is_dirty(), "nothing for the plan file to save");
    assert_eq!(engine.plan_and_revision(), (prepared.clone(), revision));

    // One no command makes, or its log can't hold, is refused whole.
    let was = (engine.show_copy(), engine.show().events().len());
    let look = engine.edit_plan(|plan| plan.look = Some(Look::default()));
    assert_eq!(look, Err(Refused::NoCommand));
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let path = std::ffi::OsString::from_vec(b"/\xff.png".to_vec());
        let unwritable = resource("Unwritable", Kind::Image, Location::File(path.into()));
        let made = engine.add_resource(None, &unwritable);
        assert!(matches!(made, Err(Refused::Unwritable(_))), "{made:?}");
        assert_eq!(engine.show_trouble(), None, "said to the one who asked");
        engine.show_now(Arc::new(unwritable));
        assert!(engine.show_trouble().is_some(), "on, but not in the log");
    }
    assert_eq!((engine.show_copy(), engine.show().events().len()), was);
    assert_eq!(engine.undo(), Ok(Some("Add step".into())), "the one made");
    assert_eq!(engine.undo(), Ok(None), "and none of those refused");
    assert_eq!(engine.show_copy().unwrap().steps(), prepared.steps());
    assert_eq!(engine.redo(), Ok(Some("Add step".into())));

    // The copy, edits and all, stays in the show's log when it ends.
    engine.end_show();
    let copy = engine.show().plan().cloned();
    assert_eq!(copy, None, "an idle show keeps no copy");
    assert_eq!(engine.plan(), prepared, "the plan as it was prepared");

    // What is on that no log can hold keeps no service from starting.
    #[cfg(unix)]
    {
        engine.start_show(None).unwrap();
        assert!(engine.show_trouble().is_some());
    }
}

#[test]
fn an_edit_undone_during_a_service_reads_back_from_its_log_with_the_same_ids() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    let engine = Engine::new();
    engine.keep_shows(store.clone());
    let mut plan = Plan::new("Sunday");
    let ids = ["Welcome", "Song", "Closing"].map(|title| plan.show(image(title)));
    engine.load_plan(plan);
    let id = engine.start_show(None).unwrap();
    engine.next();
    engine.next();
    let before = engine.show_copy();
    let logged = || store.open(&id).unwrap().0.plan().cloned();
    let steps = vec![Step::new("Prayer", Action::Note)];
    for command in [
        PlanCommand::RemoveSteps { ids: vec![ids[1]] },
        PlanCommand::InsertSteps { steps, at: 1 },
        PlanCommand::MoveSteps {
            ids: vec![ids[2]],
            to: 0,
        },
    ] {
        let name = command.edit().label.into_owned();
        engine.apply_command(command).unwrap();
        let after = engine.show_copy();
        assert_ne!(after, before, "{name}");
        assert_eq!(logged(), after, "{name}, in the log");
        assert_eq!(engine.undo(), Ok(Some(name.clone())));
        assert_eq!(engine.show_copy(), before, "{name} undone");
        assert_eq!(logged(), before, "{name} undone, in the log");
    }
}

// ----- A crash ------------------------------------------------------------

#[test]
fn a_crash_keeps_the_page_the_detour_and_the_clock() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    let (notes, ran, lost) = {
        let engine = Engine::new();
        engine.keep_shows(store.clone());
        let mut plan = Plan::new("Sunday");
        let notes = plan.show(document("Sermon Notes"));
        engine.load_plan(plan);
        engine.start_show(None).unwrap();
        engine.next();
        pages(&engine, 5);
        engine.goto_frame(2);
        // Failing to render is no page turned: the way back keeps page 3.
        let reason = "damaged".into();
        report(&engine, MediaReport::Failed { reason });
        engine
            .add_resource(None, &image("Added mid-service"))
            .unwrap();
        engine.show_now(Arc::new(image("A verse")));
        thread::sleep(Duration::from_millis(200));
        // An edit whose plan is damaged, which the pick-up says it lost.
        let file = engine.show_file().unwrap();
        let log = std::fs::read_to_string(&file).unwrap();
        let edit = log.lines().find(|line| line.contains("edited")).unwrap();
        let damaged = edit.replacen("\"schema_version\":", "\"schema_version\":0,\"was\":", 1);
        std::fs::write(&file, format!("{log}{damaged}\n")).unwrap();
        (notes, engine.elapsed(), log.lines().count() + 1)
        // Lantern stops here: the service never ends.
    };
    let engine = Engine::new();
    engine.keep_shows(store);
    let show = engine
        .unfinished_show()
        .show
        .unwrap()
        .expect("left unfinished");
    let report = engine.resume_show(show.id()).unwrap();
    assert!(
        matches!(&report.bad[..], [BadLine { line, .. }] if *line == lost),
        "{report:?}"
    );
    assert!(engine.waits_to_pick_up());
    assert!(
        !engine.on_detour(),
        "picked up first, then back to the plan"
    );
    assert!(engine.elapsed() >= ran, "the clock runs from the start");
    assert!(engine.elapsed() >= Duration::from_millis(200));
    assert_eq!(engine.show_copy().unwrap().steps().len(), 2, "edits kept");

    assert!(engine.pick_up());
    assert!(!engine.waits_to_pick_up());
    assert_eq!(title(&engine).as_deref(), Some("A verse"));
    assert!(engine.on_detour(), "the detour is back as it was");
    assert_eq!(engine.back_to_plan(), Some(notes));
    assert_eq!(on(&engine), Some(("Sermon Notes".into(), 2)));
    assert!(!engine.on_detour());
}

#[test]
fn a_service_declined_after_a_crash_is_not_offered_again() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    {
        let engine = Engine::new();
        engine.keep_shows(store.clone());
        engine.load_plan(Plan::new("Sunday"));
        engine.start_show(None).unwrap();
        engine.show_now(Arc::new(image("A verse")));
    }
    let engine = Engine::new();
    engine.keep_shows(store);
    let show = engine.unfinished_show().show.unwrap().unwrap();
    assert!(engine.resume_show(show.id()).unwrap().is_clean());
    let running = engine.unfinished_show();
    assert!(running.show.unwrap().is_none(), "it runs already");
    engine.end_show();
    assert!(engine.unfinished_show().show.unwrap().is_none());
}

// ----- Steps removed during the service ------------------------------------

#[test]
fn a_detour_whose_step_was_removed_goes_back_to_the_nearest_step_left() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(image("Welcome"));
    let notes = plan.show(document("Sermon Notes"));
    plan.show(image("Closing"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    engine.next();
    engine.show_now(Arc::new(image("A verse")));
    remove(&engine, notes);

    assert_eq!(current(&engine), Some(welcome), "stands at the step before");
    assert_eq!(engine.back_to_plan(), Some(welcome));
    assert_eq!(title(&engine).as_deref(), Some("Welcome"));
    let closing = engine.up_next().unwrap().id;
    assert_eq!(engine.next(), Moved::Step(closing), "and on from there");
}

#[test]
fn the_step_on_removed_first_in_the_plan_goes_back_before_the_start() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(image("Welcome"));
    let closing = plan.show(image("Closing"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    remove(&engine, welcome);
    assert_eq!(current(&engine), None, "nothing left before it");
    assert_eq!(
        engine.next(),
        Moved::Step(closing),
        "next is the first left"
    );
}

#[test]
fn outside_a_service_the_step_on_removed_leaves_the_walk_at_the_one_before() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(image("Welcome"));
    let notes = plan.show(image("Notes"));
    let closing = plan.show(image("Closing"));
    engine.load_plan(plan);
    engine.next();
    engine.next();
    engine.edit_plan(|plan| plan.remove(notes)).unwrap();
    assert_eq!(current(&engine), Some(welcome));
    assert_eq!(engine.next(), Moved::Step(closing));
}

#[test]
fn after_a_crash_a_way_back_to_a_removed_step_goes_to_the_one_before() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    let welcome = {
        let engine = Engine::new();
        engine.keep_shows(store.clone());
        let mut plan = Plan::new("Sunday");
        let welcome = plan.show(image("Welcome"));
        let notes = plan.show(image("Notes"));
        plan.show(image("Closing"));
        engine.load_plan(plan);
        engine.start_show(None).unwrap();
        engine.next();
        engine.next();
        engine.show_now(Arc::new(image("A verse")));
        remove(&engine, notes);
        welcome
    };
    let engine = Engine::new();
    engine.keep_shows(store);
    let show = engine.unfinished_show().show.unwrap().unwrap();
    assert!(engine.resume_show(show.id()).unwrap().is_clean());
    assert_eq!(current(&engine), Some(welcome));
    assert!(engine.pick_up());
    assert_eq!(engine.back_to_plan(), Some(welcome));
    assert_eq!(title(&engine).as_deref(), Some("Welcome"));
}

/// A plan of Welcome, Notes and Song with a detour from Song, then Song
/// removed and Notes, its stand-in, removed after it.
fn removed_twice(store: Option<ShowStore>) -> (Engine, StepId) {
    let engine = Engine::new();
    if let Some(store) = store {
        engine.keep_shows(store);
    }
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(image("Welcome"));
    let notes = plan.show(image("Notes"));
    let song = plan.show(image("Song"));
    plan.show(image("Closing"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    engine.next();
    engine.next();
    engine.show_now(Arc::new(image("A verse")));
    remove(&engine, song);
    remove(&engine, notes);
    (engine, welcome)
}

#[test]
fn a_way_back_whose_stand_in_is_removed_too_goes_to_the_one_before_that() {
    let (engine, welcome) = removed_twice(None);
    assert_eq!(current(&engine), Some(welcome));
    assert_eq!(engine.back_to_plan(), Some(welcome));
    assert_eq!(title(&engine).as_deref(), Some("Welcome"));
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    let welcome = removed_twice(Some(store.clone())).1;
    let engine = Engine::new();
    engine.keep_shows(store);
    let show = engine.unfinished_show().show.unwrap().unwrap();
    assert!(engine.resume_show(show.id()).unwrap().is_clean());
    assert!(engine.pick_up());
    assert_eq!(
        engine.back_to_plan(),
        Some(welcome),
        "the same after a crash"
    );
}

/// Welcome, Notes, Song and Closing with a detour from Song; then Song
/// removed, a step Hymn put in after Welcome, and Notes, Song's
/// stand-in, removed. Song's stand-in moves on to the step before Notes
/// as the plan was then: Hymn.
fn removed_around_an_insert(store: Option<ShowStore>) -> (Engine, StepId) {
    let engine = Engine::new();
    if let Some(store) = store {
        engine.keep_shows(store);
    }
    let mut plan = Plan::new("Sunday");
    plan.show(image("Welcome"));
    let notes = plan.show(image("Notes"));
    let song = plan.show(image("Song"));
    plan.show(image("Closing"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    engine.next();
    engine.next();
    engine.show_now(Arc::new(image("A verse")));
    remove(&engine, song);
    let hymn = Step::new(
        "Hymn",
        Action::Show {
            resource: image("Hymn"),
        },
    );
    let made = engine.apply_command(PlanCommand::InsertSteps {
        steps: vec![hymn],
        at: 1,
    });
    let hymn = made.unwrap().created[0];
    remove(&engine, notes);
    (engine, hymn)
}

#[test]
fn a_way_back_removed_around_an_insert_goes_to_the_same_step_after_a_crash() {
    let (engine, hymn) = removed_around_an_insert(None);
    assert_eq!(engine.back_to_plan(), Some(hymn), "without a crash");
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    let hymn = removed_around_an_insert(Some(store.clone())).1;
    let engine = Engine::new();
    engine.keep_shows(store);
    let show = engine.unfinished_show().show.unwrap().unwrap();
    assert!(engine.resume_show(show.id()).unwrap().is_clean());
    assert!(engine.pick_up());
    assert_eq!(engine.back_to_plan(), Some(hymn));
}

#[test]
fn a_take_put_back_for_a_step_since_removed_is_off_the_plan() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(image("Welcome"));
    let closing = plan.show(image("Closing"));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    engine.next();
    remove(&engine, welcome);
    engine.undo_take();
    assert_eq!(title(&engine).as_deref(), Some("Welcome"));
    let place = engine.show().place().clone();
    assert_eq!(place.step, None, "a step the copy no longer has");
    assert_eq!(engine.back_to_plan(), Some(closing));
}

#[test]
fn slides_turned_under_a_sound_leave_the_sounds_place_alone() {
    let engine = Engine::new();
    let mut plan = Plan::new("Sunday");
    plan.show(document("Sermon Notes"));
    plan.show(resource(
        "Prelude",
        Kind::Audio,
        Location::File("/prelude.mp3".into()),
    ));
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    engine.next();
    pages(&engine, 3);
    engine.next_frame();
    engine.next_frame();
    engine.next();
    assert!(engine.prev_frame(), "the picture under it turns");
    let place = engine.show().place().clone();
    assert_eq!(place.resource.unwrap().title, "Prelude");
    assert_eq!(place.frame, 0, "a sound has no pages");
}

#[test]
fn a_video_left_playing_is_written_down_as_it_plays() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    {
        let engine = Engine::new();
        engine.keep_shows(store.clone());
        let mut plan = Plan::new("Sunday");
        plan.show(video("Testimony"));
        engine.load_plan(plan);
        engine.start_show(None).unwrap();
        engine.next();
        a_minute_long(&engine);
        // The stage reports where it plays; a beat after the last thing
        // logged, the point goes in the log.
        report(&engine, MediaReport::Position(Duration::from_secs(3)));
        let logged = engine.show().events().len();
        thread::sleep(Duration::from_millis(5100));
        report(&engine, MediaReport::Position(Duration::from_secs(22)));
        assert_eq!(engine.show().events().len(), logged + 1);
        report(&engine, MediaReport::Position(Duration::from_secs(22)));
        assert_eq!(engine.show().events().len(), logged + 1, "not every report");
    }
    let engine = Engine::new();
    engine.keep_shows(store);
    let show = engine.unfinished_show().show.unwrap().unwrap();
    assert!(engine.resume_show(show.id()).unwrap().is_clean());
    assert!(engine.pick_up());
    let (playback, at) = timed(&engine).unwrap();
    assert_eq!(playback, Playback::Paused);
    assert!(near(at, Duration::from_secs(22)), "{at:?}");
}
