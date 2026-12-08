use super::*;

#[test]
fn a_plan_written_before_colours_reads_and_writes_the_same() {
    let mut plan = Plan::new("Sunday");
    let music = plan.section("Music", None);
    let json = serde_json::to_string(&plan).unwrap();
    assert!(!json.contains("color"));
    let back: Plan = serde_json::from_str(&json).unwrap();
    assert_eq!(back.get(music).unwrap().color(), None);
    plan.set_section_color(music, 4);
    let json = serde_json::to_string(&plan).unwrap();
    let back: Plan = serde_json::from_str(&json).unwrap();
    assert_eq!(back.get(music).unwrap().color(), Some(4));
}

#[test]
fn json_round_trip_and_id_counter_repair() {
    let mut plan = Plan::new("Sunday");
    plan.show(resource("Welcome"));
    plan.live("Worship", Some(Query::new("").with_kind(Kind::Video)));
    let back = Plan::from_json(&plan.to_json()).unwrap();
    assert_eq!(plan, back);

    let stale = plan.to_json().replace("\"next_id\": 2", "\"next_id\": 0");
    let mut repaired = Plan::from_json(&stale).unwrap();
    let id = repaired.push("New", Action::Note);
    assert_eq!(id, StepId(2));
}

#[test]
fn a_plan_keeps_its_own_look_and_old_files_use_the_default() {
    let mut plan = Plan::new("Santa Cena");
    assert!(!plan.to_json().contains("look"), "no look, nothing written");
    plan.look = Some(Look {
        background: lantern_showman::Rgb([0x30, 0x10, 0x10]),
        ..Look::default()
    });
    let back = Plan::from_json(&plan.to_json()).unwrap();
    assert_eq!(back.look, plan.look);
    let old = Plan::from_json(r#"{"title": "Old", "steps": []}"#).unwrap();
    assert_eq!(old.look, None);
}

#[test]
fn a_template_starts_a_plan_with_its_order_but_not_its_service() {
    let mut template = Plan::new("Domingo");
    template.template = true;
    template.section("Alabanza", Some(Duration::from_secs(15 * 60)));
    let slot = template.live("Himnos", Some(Query::new("!h")));
    let welcome = template.show(resource("Bienvenida"));
    template.join_over(slot, welcome).unwrap();
    if let Action::Live { shown, .. } = &mut template.get_mut(slot).unwrap().action {
        shown.push(resource("Himno 436"));
    }
    let json = template.to_json();
    assert!(json.contains("\"template\": true"), "{json}");

    let sunday = template.from_template("Domingo 2026-11-15");
    assert_eq!(sunday.title, "Domingo 2026-11-15");
    assert!(!sunday.template);
    assert_eq!(labels(&sunday), labels(&template));
    assert!(
        sunday.goes_on(sunday.position(slot).unwrap()),
        "settings come along"
    );
    match &sunday.get(slot).unwrap().action {
        Action::Live { hint, shown } => {
            assert_eq!(hint.as_ref().map(|q| q.text.as_str()), Some("!h"));
            assert!(shown.is_empty(), "last service's shows stay behind");
        }
        other => panic!("{other:?}"),
    }
    assert!(!Plan::new("Plain").to_json().contains("template"));
    // Its own folders are saved with it, and go with a plan from it.
    assert!(!Plan::new("Plain").to_json().contains("folders"));
    template.folders = vec!["~/Church/Campaña".into()];
    let back = Plan::from_json(&template.to_json()).unwrap();
    assert_eq!(back.folders, template.folders);
    assert_eq!(template.from_template("Next").folders, template.folders);
    // And when it starts: every Sunday at the same time.
    assert!(!Plan::new("Plain").to_json().contains("starts"));
    template.starts = TimeOfDay::parse("10:30");
    assert!(template.to_json().contains("\"starts\": \"10:30\""));
    let back = Plan::from_json(&template.to_json()).unwrap();
    assert_eq!(back.starts, template.starts);
    assert_eq!(template.from_template("Next").starts, template.starts);
    // And what it keeps on standby, once.
    assert!(!Plan::new("Plain").to_json().contains("standby"));
    assert!(template.keep_ready(resource("Move your car")));
    assert!(!template.keep_ready(resource("Move your car")));
    let back = Plan::from_json(&template.to_json()).unwrap();
    assert_eq!(back.standby, template.standby);
    assert_eq!(template.from_template("Next").standby.len(), 1);
    // So are the Bibles it searches.
    assert!(!Plan::new("Plain").to_json().contains("bibles"));
    template.bibles = vec!["RV1909".into()];
    let back = Plan::from_json(&template.to_json()).unwrap();
    assert_eq!(back.bibles, ["RV1909"]);
    assert_eq!(template.from_template("Next").bibles, ["RV1909"]);
}

#[test]
fn sections_and_estimates_save_as_seconds() {
    let mut plan = Plan::new("Sunday");
    plan.section("Alabanza", Some(Duration::from_secs(15 * 60)));
    let song = plan.show(resource("Sublime gracia"));
    plan.get_mut(song).unwrap().estimate = Some(Duration::from_secs(240));
    let json = plan.to_json();
    assert!(json.contains("\"budget\": 900"), "{json}");
    assert!(json.contains("\"estimate\": 240"), "{json}");
    assert_eq!(Plan::from_json(&json).unwrap(), plan);
    assert!(plan.steps()[0].is_section() && !plan.steps()[1].is_section());
}

#[test]
fn a_plan_saved_before_fades_loads_and_saves_unchanged() {
    let saved = include_str!("../../../fixtures/plan_before_fades.json");
    let plan = Plan::from_json(saved).unwrap();
    assert!(plan.steps().iter().all(|step| step.fade.is_none()));
    let written: serde_json::Value = serde_json::from_str(&plan.to_json()).unwrap();
    let mut expected: serde_json::Value = serde_json::from_str(saved).unwrap();
    // Saved again, it says which version it is in.
    expected["schema_version"] = CURRENT_SCHEMA_VERSION.into();
    assert_eq!(written, expected);
}

#[test]
fn fades_save_as_whole_seconds_with_none_left_out() {
    let mut plan = Plan::new("Sunday");
    let song = plan.show(resource("Sublime gracia"));
    let fade = Fade {
        fade_in: FadeTime::from_secs(2),
        fade_out: FadeTime::from_secs(5),
    };
    plan.get_mut(song).unwrap().fade = fade;
    let json = plan.to_json();
    let saved = |json: &str| -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(json).unwrap()["steps"][0]["fade"].clone()
    };
    assert_eq!(saved(&json), serde_json::json!({"in": 2, "out": 5}));
    assert_eq!(Plan::from_json(&json).unwrap(), plan);

    plan.get_mut(song).unwrap().fade.fade_in = None;
    assert_eq!(saved(&plan.to_json()), serde_json::json!({"out": 5}));
    plan.get_mut(song).unwrap().fade = Fade::default();
    assert!(!plan.to_json().contains("fade"), "nothing to keep");

    let typed = json
        .replace("\"in\": 2", "\"in\": 0")
        .replace("\"out\": 5", "\"out\": 900");
    let back = Plan::from_json(&typed).unwrap();
    assert_eq!(
        back.steps()[0].fade,
        Fade {
            fade_in: None,
            fade_out: Some(FadeTime::LONGEST),
        },
        "typed in: no time is no fade, and past the longest is the longest"
    );
}

#[test]
fn save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.json");
    let mut plan = Plan::new("Sunday");
    plan.push("Prayer", Action::Blank);
    plan.save(&path).unwrap();
    assert_eq!(Plan::load(&path).unwrap(), plan);
}

#[test]
fn a_plan_saved_before_spans_loads_with_its_loops_as_spans() {
    // Saved by the plan as it was: Welcome twice; Music three times
    // round, holding a loop with no name round A to D (until 10:30,
    // there and then) and in it a drawn order round B to D, then E;
    // Sermon in a drawn order, holding F and G; all of it forever.
    let plan = Plan::from_json(include_str!("../../../fixtures/plan_before_spans.json")).unwrap();
    // The loops with no name are no rows now.
    assert_eq!(
        labels(&plan),
        [
            "Welcome", "Music", "A", "B", "C", "D", "E", "Sermon", "F", "G"
        ]
    );
    let id = |label: &str| plan.steps().iter().find(|s| s.label == label).unwrap().id;
    let flow_over = |over: Over| {
        let span = plan.spans().iter().find(|span| span.over == over);
        span.expect("a span").flow
    };
    assert_eq!(plan.spans().len(), 4);
    // Music's and Sermon's are attached to them.
    assert_eq!(
        flow_over(Over::Section(id("Music"))),
        Flow {
            repeat: Repeat::Times(3),
            ..Flow::default()
        }
    );
    assert_eq!(
        flow_over(Over::Section(id("Sermon"))),
        Flow {
            shuffle: true,
            ..Flow::default()
        }
    );
    // The two with no name are from step to step.
    let (first, last) = (id("A"), id("D"));
    assert_eq!(
        flow_over(Over::Steps { first, last }),
        Flow {
            repeat: Repeat::Until(TimeOfDay::parse("10:30").unwrap()),
            ends: Ending::Sharp,
            ..Flow::default()
        }
    );
    let (first, last) = (id("B"), id("D"));
    assert_eq!(
        flow_over(Over::Steps { first, last }),
        Flow {
            shuffle: true,
            ..Flow::default()
        }
    );
    // No heading says how it moves by itself, a step still does, and
    // the plan keeps its own.
    assert!(
        plan.steps()
            .iter()
            .all(|s| !s.is_section() || s.flow.is_usual())
    );
    assert_eq!(
        plan.get(id("Welcome")).unwrap().flow.repeat,
        Repeat::Times(2)
    );
    assert_eq!(plan.flow.repeat, Repeat::Forever);
    // Nested as they were: Music's, the loop, the drawn order.
    let nested: Vec<Over> = plan
        .spans_at(plan.position(id("C")).unwrap())
        .into_iter()
        .map(|span| plan.span(span).unwrap().over)
        .collect();
    assert_eq!(
        nested,
        [
            Over::Section(id("Music")),
            Over::Steps {
                first: id("A"),
                last: id("D")
            },
            Over::Steps {
                first: id("B"),
                last: id("D")
            },
        ]
    );
    // Saved again it is in today's form, and reads back the same.
    let json = plan.to_json();
    assert!(!json.contains("through"), "{json}");
    assert_eq!(Plan::from_json(&json).unwrap(), plan);
    // New ids don't reuse the ones the loops had.
    let mut plan = plan;
    assert_eq!(plan.push("New", Action::Note), StepId(12));
}

#[test]
fn a_step_put_there_by_a_fill_says_so_and_is_kept_with_the_plan() {
    let mut plan = Plan::new("Sabbath");
    let picked = plan.show(resource("Picked"));
    let filled = plan.show(resource("Filled"));
    plan.get_mut(filled).unwrap().filled = true;
    let json = plan.to_json();
    assert_eq!(json.matches("\"filled\"").count(), 1, "only where it is so");
    let back = Plan::from_json(&json).unwrap();
    assert!(!back.get(picked).unwrap().filled);
    assert!(back.get(filled).unwrap().filled);
}

#[test]
fn depth_is_saved_only_when_there_is_some() {
    let (plan, [_, praise, ..]) = nested();
    let json = plan.to_json();
    assert_eq!(json.matches("\"depth\"").count(), 2);
    let back = Plan::from_json(&json).unwrap();
    assert_eq!(back.get(praise).and_then(Step::depth), Some(1));
}

#[test]
fn a_plan_saved_before_brackets_loads_and_saves_unchanged_but_its_join() {
    // As it is saved, but that Music's steps going on by themselves
    // is its span's to say now.
    let saved = include_str!("../../../fixtures/plan_before_brackets.json");
    let plan = Plan::from_json(saved).unwrap();
    let mut expected: serde_json::Value = serde_json::from_str(saved).unwrap();
    expected["steps"][1]
        .as_object_mut()
        .unwrap()
        .remove("advance");
    expected["spans"][0]["flow"]["joined"] = true.into();
    expected["schema_version"] = CURRENT_SCHEMA_VERSION.into();
    let written: serde_json::Value = serde_json::from_str(&plan.to_json()).unwrap();
    assert_eq!(written, expected);
    assert_eq!(Plan::from_json(&plan.to_json()).unwrap(), plan);
    let id = |label: &str| plan.steps().iter().find(|s| s.label == label).unwrap().id;
    // Each section runs to the next no further in, as it did.
    assert_eq!(
        holds(&plan, id("Music")),
        ["Praise", "A", "B", "Reading", "C"]
    );
    assert_eq!(holds(&plan, id("Praise")), ["A", "B"]);
    assert_eq!(holds(&plan, id("Sermon")), ["D"]);
    assert!(plan.steps().iter().all(|step| step.last().is_none()));
    assert_eq!(
        plan.within(plan.position(id("C")).unwrap()),
        [id("Music"), id("Reading")]
    );
    assert_eq!(plan.spans().len(), 2);
}

#[test]
fn a_plan_saved_before_joins_goes_on_where_it_did() {
    // Saved by the plan as it was: the plan said steps go on, and
    // Before (round till 10:30) said so too. In Music, Song said it
    // waits; Word said its steps wait, but Video said it goes on;
    // and Farewell, the last, comes again forever and said so too.
    let plan = Plan::from_json(include_str!("../../../fixtures/plan_before_joins.json")).unwrap();
    assert_eq!(
        going(&plan),
        [
            ("Countdown", true),
            ("Notices", true),
            ("Welcome", true),
            ("Song", false),
            ("Hymn", true),
            ("Video", true),
            ("Sermon", false),
            ("Prayer", false),
            ("Thanks", true),
            ("Goodbye", true),
        ]
    );
    let id = |label: &str| plan.steps().iter().find(|s| s.label == label).unwrap().id;
    // Before and Farewell said it themselves, and each join is theirs;
    // the plan doesn't join its steps, for Song waits.
    assert!(!plan.flow.joined);
    let joins_of = |section: &str| plan.flow_of(id(section)).is_some_and(|flow| flow.joined);
    assert!(joins_of("Before") && joins_of("Farewell"));
    assert!(!joins_of("Music") && !joins_of("Word"));
    // Farewell still goes round by itself: its last goes on.
    assert_eq!(
        plan.flow_of(id("Farewell")).map(|flow| flow.repeat),
        Some(Repeat::Forever)
    );
    // Saved again, it says so with spans, and reads back the same.
    let json = plan.to_json();
    assert!(!json.contains("advance"), "{json}");
    assert_eq!(Plan::from_json(&json).unwrap(), plan);
    // A plan where every step went on, as the plan said: its own.
    let all = r#"{"title": "Before", "advance": true, "steps": [
        {"id": 0, "label": "A", "action": {"type": "blank"}},
        {"id": 1, "label": "B", "action": {"type": "blank"}}]}"#;
    let plan = Plan::from_json(all).unwrap();
    assert!(plan.flow.joined && plan.spans().is_empty());
    assert_eq!(goers(&plan), ["A", "B"]);
    // The plan's last step has no step after it to be joined to:
    // where it went on, as the plan said, the section round it joins
    // its steps, so its loop still goes round by itself.
    let last = r#"{"title": "Sabbath", "advance": true, "steps": [
        {"id": 0, "label": "A", "action": {"type": "blank"}, "advance": false},
        {"id": 1, "label": "Farewell", "action": {"type": "section"}},
        {"id": 2, "label": "B", "action": {"type": "blank"}},
        {"id": 3, "label": "C", "action": {"type": "blank"}}],
        "spans": [{"id": 0, "over": {"section": 1}, "flow": {"repeat": "forever"}}]}"#;
    let plan = Plan::from_json(last).unwrap();
    assert_eq!(goers(&plan), ["B", "C"]);
    assert_eq!(
        plan.flow_of(StepId(1)),
        Some(Flow {
            repeat: Repeat::Forever,
            joined: true,
            ..Flow::default()
        })
    );
}
