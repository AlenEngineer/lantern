//! What the stage takes from the plan besides what is on it: its look,
//! how what is seen is laid out, and whether it has left the plan. And
//! turning the slides of what is on without moving through the plan.

use std::sync::Arc;

use lantern_engine::{
    Action, Engine, Kind, Layout, Location, Look, LookChange, Moved, Picture, Plan, Resource,
    ResourceId, Rgb, ShowStore, SourceId, StageEvent, StepId,
};

fn resource(title: &str, kind: Kind, location: Location) -> Resource {
    let source = SourceId::new("test").unwrap();
    Resource::new(ResourceId::new(&source, title), title, kind, location)
}

fn image(title: &str) -> Resource {
    resource(title, Kind::Image, Location::Url(title.into()))
}

fn text(title: &str, body: &str) -> Resource {
    resource(title, Kind::Text, Location::Inline(body.into()))
}

fn sound(title: &str) -> Resource {
    resource(
        title,
        Kind::Audio,
        Location::File(format!("/{title}").into()),
    )
}

fn rgb(hex: &str) -> Rgb {
    hex.parse().unwrap()
}

fn background(hex: &str) -> LookChange {
    LookChange {
        background: Some(rgb(hex)),
        ..LookChange::default()
    }
}

fn on_stage(engine: &Engine) -> Option<String> {
    engine.stage().program.map(|s| s.resource.title.clone())
}

/// The step left by a detour. No test that uses this starts a show, so only what the stage shows counts.
fn off_plan(engine: &Engine) -> Option<StepId> {
    let step = engine.current_step().filter(|_| engine.on_detour())?;
    Some(step.id)
}

#[test]
fn a_text_too_long_for_one_slide_is_turned_through_before_the_plan_goes_on() {
    let reading = "Porque de tal manera amó Dios al mundo, que ha dado á su Hijo unigénito, \
                   para que todo aquel que en él cree, no se pierda, mas tenga vida eterna.";
    let verses: Vec<_> = (1..=20).map(|n| format!("{n} {reading}")).collect();
    let long = verses.join(" ");
    let mut plan = Plan::new("Sunday");
    let step = plan.show(text("Reading", &long));
    // More slides than the plan's own look gives it.
    plan.get_mut(step).unwrap().look = Some(LookChange {
        min_size: Some(60),
        ..LookChange::default()
    });
    // Leaves the text on, in a look of its own, as older plans do.
    let note = plan.push("Prayer", Action::Note);
    plan.get_mut(note).unwrap().look = Some(LookChange {
        min_size: Some(50),
        ..LookChange::default()
    });
    plan.show(sound("Song"));
    let engine = Engine::new();
    engine.load_plan(plan);
    engine.start_show(None).unwrap();
    let words = |engine: &Engine| {
        let stage = engine.stage();
        stage.picture().unwrap().text().map(str::to_string)
    };
    let seen = || words(&engine);
    // Lantern closed or crashed here, opened again, and Pick up.
    let reopened = || {
        let (dir, show) = (tempfile::tempdir().unwrap(), engine.show());
        let log = dir.path().join(format!("{}.jsonl", show.id()));
        std::fs::write(log, show.to_jsonl().unwrap()).unwrap();
        let engine = Engine::new();
        engine.keep_shows(ShowStore::new(dir.path()));
        assert!(engine.resume_show(show.id()).unwrap().is_clean());
        engine.pick_up();
        engine
    };
    // As the step's own, then shown off the plan while at that step.
    for off_plan in [false, true] {
        engine.go_to(step).unwrap();
        if off_plan {
            engine.show_now(Arc::new(text("Pasted", &long)));
        }
        let mut slides = Vec::new();
        loop {
            slides.extend(seen());
            if !matches!(engine.next(), Moved::Frame(_)) {
                break;
            }
        }
        assert!(slides.len() > 1, "{slides:?}");
        assert_eq!(slides.join(" "), long, "every word is seen, in order");
        let last = slides.pop();
        assert_eq!(seen(), last, "under the note, off plan: {off_plan}");
        assert_eq!(words(&reopened()), last, "reopened, off plan: {off_plan}");
        engine.next();
        assert_eq!(on_stage(&engine).as_deref(), Some("Song"));
        assert_eq!(seen(), last, "under the song, off plan: {off_plan}");
        for time in ["once", "twice"] {
            engine.undo_take();
            assert_eq!(seen(), last, "undone {time}, off plan: {off_plan}");
            assert_eq!(words(&reopened()), last, "undone {time}, reopened");
            engine.show_now(Arc::new(image("Notice")));
        }
    }
    // Left on by a show with no plan, then shown before the first step of one with its own look.
    let paste = || {
        engine.show_now(Arc::new(text("Pasted", &long)));
        while engine.next_frame() {}
        seen()
    };
    let look = |min_size| {
        let usual = Look::default();
        Some(Look { min_size, ..usual })
    };
    let mut evening = Plan::new("Evening");
    evening.look = look(60);
    evening.show(sound("Organ"));
    engine.start_show_without_plan().unwrap();
    let last = paste();
    engine.load_plan(evening.clone());
    engine.start_show(None).unwrap();
    assert_eq!(words(&reopened()), last, "left on, reopened");
    let last = paste();
    assert_eq!(words(&reopened()), last, "before the first step, reopened");
    // Left on by a plan with no steps yet, in a look of its own.
    let mut new = Plan::new("New");
    new.look = look(50);
    engine.load_plan(new);
    engine.start_show(None).unwrap();
    let last = paste();
    engine.load_plan(evening);
    engine.start_show(None).unwrap();
    engine.next();
    engine.undo_take();
    assert_eq!(seen(), last, "left on by a plan with no steps, undone");
}

#[test]
fn slides_turn_without_the_plan_moving() {
    let mut plan = Plan::new("Sunday");
    let hymn = plan.show(text("Hymn", "One\n\nTwo\n\nThree"));
    plan.show(image("Offering"));
    let engine = Engine::new();
    engine.load_plan(plan);
    assert!(!engine.next_frame() && !engine.prev_frame(), "nothing on");

    engine.next();
    assert!(!engine.prev_frame(), "the first slide");
    assert!(engine.next_frame());
    assert!(engine.next_frame());
    assert_eq!(engine.stage().program.unwrap().frame(), 2);
    assert!(!engine.next_frame(), "the last slide");
    assert_eq!(
        engine.current_step().map(|step| step.id),
        Some(hymn),
        "the plan stays where it is"
    );
    assert_eq!(on_stage(&engine).as_deref(), Some("Hymn"));

    assert!(engine.prev_frame());
    assert_eq!(engine.stage().program.unwrap().frame(), 1);
}

#[test]
fn slides_turn_under_a_sound() {
    let engine = Engine::new();
    engine.show_now(Arc::new(text("Hymn", "One\n\nTwo")));
    engine.show_now(Arc::new(sound("organ.mp3")));
    assert!(engine.next_frame());
    assert_eq!(engine.stage().picture().unwrap().frame(), 1);
    assert!(engine.prev_frame());
    assert_eq!(engine.stage().picture().unwrap().frame(), 0);
}

#[test]
fn something_shown_on_the_fly_leaves_the_plan_until_it_is_resumed() {
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(image("Welcome"));
    let prayer = plan.push("Prayer", Action::Blank);
    let engine = Engine::new();
    engine.load_plan(plan);
    engine.show_now(Arc::new(image("Notice")));
    assert_eq!(off_plan(&engine), None, "the plan hasn't started");

    engine.next();
    assert_eq!(off_plan(&engine), None);
    engine.show_now(Arc::new(image("Notice")));
    assert_eq!(off_plan(&engine), Some(welcome));
    engine.back_to_plan();
    assert_eq!(off_plan(&engine), None);

    // A step that blanks the stage is left by anything going on.
    engine.next();
    assert_eq!(off_plan(&engine), None, "nothing is on");
    engine.show_now(Arc::new(image("Notice")));
    assert_eq!(off_plan(&engine), Some(prayer));
}

#[test]
fn a_text_whose_words_change_while_on_is_off_the_plan_until_shown_again() {
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(text("Welcome", "Bienvenidos"));
    let engine = Engine::new();
    engine.load_plan(plan);
    engine.next();
    assert_eq!(off_plan(&engine), None);
    // A typo fixed while it's on: the same text, its id kept, but what is
    // on stage is the words before.
    let made = engine.edit_plan(|plan| {
        let Action::Show { resource } = &mut plan.get_mut(welcome).unwrap().action else {
            panic!("it shows the text");
        };
        resource.location = Location::Inline("¡Bienvenidos!".into());
    });
    made.unwrap();
    assert_eq!(off_plan(&engine), Some(welcome));
    engine.back_to_plan();
    assert_eq!(off_plan(&engine), None);
    let shown = engine.stage().program.unwrap().resource.location.clone();
    assert_eq!(shown.as_text(), Some("¡Bienvenidos!"));
}

#[test]
fn a_live_slot_or_a_note_is_never_left() {
    let mut plan = Plan::new("Sunday");
    plan.live("Worship", None);
    plan.push("Remember the offering", Action::Note);
    let engine = Engine::new();
    engine.load_plan(plan);
    for _ in 0..2 {
        engine.next();
        engine.show_now(Arc::new(image("Notice")));
        assert_eq!(off_plan(&engine), None);
    }
}

#[test]
fn what_a_step_shows_is_where_its_picture_comes_from() {
    let mut plan = Plan::new("Sunday");
    let song = plan.show(sound("song.mp3"));
    let kept = plan.show(sound("psalm.mp3"));
    let dark = plan.show(sound("amen.mp3"));
    plan.get_mut(song).unwrap().picture = Picture::File(image("Cross"));
    plan.get_mut(kept).unwrap().picture = Picture::Keep;
    plan.get_mut(dark).unwrap().picture = Picture::Black;
    let engine = Engine::new();
    engine.load_plan(plan);

    engine.next();
    assert_eq!(on_stage(&engine).as_deref(), Some("Cross"));
    assert_eq!(off_plan(&engine), None, "the picture in its place");
    engine.next();
    assert_eq!(off_plan(&engine), None, "whatever was on stays");
    engine.show_now(Arc::new(image("Notice")));
    assert_eq!(off_plan(&engine), None, "and whatever goes on since");
    engine.next();
    assert_eq!(off_plan(&engine), None, "nothing is seen");
    engine.show_now(Arc::new(image("Notice")));
    assert_eq!(off_plan(&engine), Some(dark));
}

#[test]
fn under_a_sound_the_picture_says_whether_the_plan_was_left() {
    let mut plan = Plan::new("Sunday");
    plan.show(text("Hymn", "One\n\nTwo"));
    let engine = Engine::new();
    engine.load_plan(plan);
    engine.next();
    engine.show_now(Arc::new(sound("organ.mp3")));
    assert_eq!(on_stage(&engine).as_deref(), Some("organ.mp3"));
    assert_eq!(off_plan(&engine), None, "the step's slides are still seen");

    // A sound with no picture under it is itself what is on.
    let mut plan = Plan::new("Evening");
    let song = plan.show(sound("song.mp3"));
    let engine = Engine::new();
    engine.load_plan(plan);
    engine.next();
    assert_eq!(off_plan(&engine), None);
    engine.show_now(Arc::new(sound("organ.mp3")));
    assert_eq!(off_plan(&engine), Some(song));
}

#[test]
fn a_planned_sound_over_the_picture_before_it_is_on_the_plan() {
    let mut plan = Plan::new("Sunday");
    plan.show(image("Cross"));
    let song = plan.show(sound("song.mp3"));
    let engine = Engine::new();
    engine.load_plan(plan);
    engine.next();
    engine.next();
    let stage = engine.stage();
    assert_eq!(on_stage(&engine).as_deref(), Some("song.mp3"));
    assert_eq!(
        stage.picture().map(|scene| scene.resource.title.as_str()),
        Some("Cross"),
        "the picture stays under the sound"
    );
    assert_eq!(off_plan(&engine), None, "the sound is the step's own");

    // Something else shown over it leaves the plan.
    engine.show_now(Arc::new(image("Notice")));
    assert_eq!(off_plan(&engine), Some(song));
}

#[test]
fn a_step_puts_what_it_shows_on_laid_out_as_it_says() {
    let quote = text("Quote", "A quote");
    let mut plan = Plan::new("Sunday");
    let verse = plan.show(text("Verse", "A verse"));
    plan.show(image("Offering"));
    plan.get_mut(verse).unwrap().layout = Layout::Beside(quote.clone());
    let engine = Engine::new();
    engine.load_plan(plan);
    let mut mirror = engine.subscribe();

    engine.next();
    let laid_out = Layout::Beside(quote);
    assert_eq!(engine.stage().program.unwrap().layout, laid_out);
    let events: Vec<_> = mirror.events.try_iter().collect();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, StageEvent::Layout { .. })),
        "it goes on laid out: {events:?}"
    );
    for event in &events {
        mirror.state.apply(event);
    }
    assert_eq!(mirror.state, engine.stage());

    // Something shown off the plan is never laid out.
    engine.show_now(Arc::new(image("Notice")));
    assert_eq!(engine.stage().program.unwrap().layout, Layout::One);
    engine.back_to_plan();
    assert_eq!(engine.stage().program.unwrap().layout, laid_out);

    engine.next();
    assert_eq!(engine.stage().program.unwrap().layout, Layout::One);
}

#[test]
fn what_is_on_follows_its_steps_layout_as_the_plan_is_edited() {
    let band = text("Psalm", "A psalm");
    let mut plan = Plan::new("Sunday");
    let verse = plan.show(text("Verse", "A verse"));
    let engine = Engine::new();
    engine.load_plan(plan);
    engine.next();
    let scene = engine.stage().program.unwrap().id;

    let made = engine.edit_plan(|plan| {
        plan.get_mut(verse).unwrap().layout = Layout::LowerThird(band.clone());
    });
    made.unwrap();
    let program = engine.stage().program.unwrap();
    assert_eq!(program.layout, Layout::LowerThird(band));
    assert_eq!(program.id, scene, "it isn't shown again");

    engine
        .edit_plan(|plan| plan.get_mut(verse).unwrap().layout = Layout::One)
        .unwrap();
    assert_eq!(engine.stage().program.unwrap().layout, Layout::One);
}

#[test]
fn a_picture_kept_from_before_is_laid_out_as_the_step_keeping_it_says() {
    let quote = text("Quote", "A quote");
    let mut plan = Plan::new("Sunday");
    plan.show(image("Cross"));
    let reading = plan.show(sound("reading.mp3"));
    plan.push("Remember the offering", Action::Note);
    let step = plan.get_mut(reading).unwrap();
    step.picture = Picture::Keep;
    step.layout = Layout::Beside(quote.clone());
    let engine = Engine::new();
    engine.load_plan(plan);

    engine.next();
    assert_eq!(engine.stage().program.unwrap().layout, Layout::One);
    engine.next();
    assert_eq!(on_stage(&engine).as_deref(), Some("Cross"));
    assert_eq!(
        engine.stage().program.unwrap().layout,
        Layout::Beside(quote)
    );
    // A note leaves the picture on, with nothing of its own to lay it
    // out with.
    engine.next();
    assert_eq!(on_stage(&engine).as_deref(), Some("Cross"));
    assert_eq!(engine.stage().program.unwrap().layout, Layout::One);
}

/// A plan in blue whose music section is red, with a hymn in it and a
/// sermon after it; and those two steps.
fn dressed() -> (Plan, StepId, StepId) {
    let mut plan = Plan::new("Sunday");
    plan.look = Some(Look {
        background: rgb("#000080"),
        ..Look::default()
    });
    let music = plan.section("Music", None);
    let hymn = plan.show(text("Hymn", "One\n\nTwo"));
    plan.section("Word", None);
    let sermon = plan.show(text("Sermon", "A point"));
    plan.get_mut(music).unwrap().look = Some(background("#800000"));
    (plan, hymn, sermon)
}

#[test]
fn the_stage_looks_as_the_step_that_is_on_says() {
    let (plan, hymn, sermon) = dressed();
    let engine = Engine::new();
    assert_eq!(engine.stage().look, Look::default());
    engine.load_plan(plan);
    assert_eq!(engine.stage().look.background, rgb("#000080"), "the plan's");

    let feed = engine.subscribe();
    engine.next();
    assert_eq!(
        engine.stage().look.background,
        rgb("#800000"),
        "its section"
    );
    // The look first: a stage never fits the hymn to the look before it.
    let events: Vec<_> = feed.events.try_iter().collect();
    let look = events
        .iter()
        .position(|event| matches!(event, StageEvent::Look { .. }));
    let program = events
        .iter()
        .position(|event| matches!(event, StageEvent::Program { .. }));
    assert!(look.is_some() && look < program, "{events:?}");

    // What comes next has its own look before it is on; off the plan, this.
    let look = |step| engine.look_with(step).background;
    assert_eq!(look(Some(hymn)), rgb("#800000"));
    assert_eq!(look(Some(sermon)), rgb("#000080"));
    assert_eq!(look(None), rgb("#800000"));

    assert!(matches!(engine.next(), Moved::Frame(1)));
    assert!(matches!(engine.next(), Moved::Step(_)));
    assert_eq!(engine.stage().look.background, rgb("#000080"));

    assert!(matches!(engine.prev(), Moved::Step(_)));
    assert_eq!(engine.stage().look.background, rgb("#800000"));
    engine.rewind();
    assert_eq!(
        engine.stage().look.background,
        rgb("#000080"),
        "before the plan starts, its own"
    );
}

#[test]
fn the_look_follows_the_plan_and_the_default_as_they_are_edited() {
    let mut plan = Plan::new("Sunday");
    let hymn = plan.show(text("Hymn", "One"));
    let engine = Engine::new();
    engine.load_plan(plan);
    engine.next();

    let usual = Look {
        text: rgb("#ffff00"),
        ..Look::default()
    };
    engine.set_default_look(usual.clone());
    assert_eq!(engine.stage().look, usual);

    engine
        .edit_plan(|plan| plan.get_mut(hymn).unwrap().look = Some(background("#800000")))
        .unwrap();
    let look = engine.stage().look;
    assert_eq!(
        (look.background, look.text),
        (rgb("#800000"), rgb("#ffff00"))
    );

    // A plan's own look replaces the default; the step still changes it.
    engine
        .edit_plan(|plan| plan.look = Some(Look::default()))
        .unwrap();
    let look = engine.stage().look;
    assert_eq!(
        (look.background, look.text),
        (rgb("#800000"), Look::default().text)
    );
}

#[test]
fn what_is_on_keeps_its_look_when_another_plan_is_opened() {
    let (plan, hymn, _) = dressed();
    let engine = Engine::new();
    engine.load_plan(plan);
    engine.go_to(hymn).unwrap();
    let red = engine.stage().look;
    assert_eq!(red.background, rgb("#800000"));

    let mut evening = Plan::new("Evening");
    evening.look = Some(Look {
        background: rgb("#008000"),
        ..Look::default()
    });
    let psalm = evening.show(text("Psalm", "A psalm"));
    engine.load_plan(evening);
    assert_eq!(on_stage(&engine).as_deref(), Some("Hymn"));
    assert_eq!(engine.stage().look, red, "the audience is looking at it");

    // Nor does editing the new plan change what is still on.
    engine
        .edit_plan(|plan| plan.get_mut(psalm).unwrap().look = Some(background("#808000")))
        .unwrap();
    assert!(engine.next_frame());
    assert_eq!(engine.stage().look, red);

    // Something else goes on: in the open plan's look.
    engine.next();
    assert_eq!(on_stage(&engine).as_deref(), Some("Psalm"));
    assert_eq!(engine.stage().look.background, rgb("#808000"));
}

#[test]
fn a_look_kept_for_what_is_on_goes_with_it_or_when_the_default_is_set() {
    let evening = || {
        let mut plan = Plan::new("Evening");
        plan.look = Some(Look {
            background: rgb("#008000"),
            min_size: 60,
            ..Look::default()
        });
        plan
    };
    let held = || {
        let (plan, hymn, _) = dressed();
        let engine = Engine::new();
        engine.load_plan(plan);
        engine.go_to(hymn).unwrap();
        engine.load_plan(evening());
        assert_eq!(engine.stage().look.background, rgb("#800000"));
        engine
    };

    let engine = held();
    engine.clear();
    assert_eq!(engine.stage().look.background, rgb("#008000"), "it went");

    let slides = |engine: Engine| {
        engine.show_now(Arc::new(text("Notice", &"Tu palabra. ".repeat(200))));
        engine.stage().program.unwrap().slides
    };
    let fresh = Engine::new();
    fresh.load_plan(evening());
    assert_eq!(slides(held()), slides(fresh), "split for the look it is in");
    let engine = held();
    engine.show_now(Arc::new(image("Notice")));
    assert_eq!(
        engine.stage().look.background,
        rgb("#008000"),
        "another is on"
    );

    let engine = held();
    engine.set_default_look(Look::default());
    assert_eq!(engine.stage().look.background, rgb("#008000"), "set again");

    // With nothing on there is nothing to keep a look for.
    let (plan, _, _) = dressed();
    let engine = Engine::new();
    engine.load_plan(plan);
    engine.load_plan(evening());
    assert_eq!(engine.stage().look.background, rgb("#008000"));
}
