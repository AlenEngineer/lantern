//! Settle reports, versioned files and typed plan commands.

use super::*;
use crate::NoteOn;

fn step(label: &str) -> Step {
    Step::new(
        label,
        Action::Show {
            resource: resource(label),
        },
    )
}

fn at(index: usize, section: Option<StepId>) -> Place {
    Place { index, section }
}

/// The plan `json` says, read as it is, unsettled: as a file edited by
/// hand would be without [`Plan::from_json`].
fn raw(json: &str) -> Plan {
    serde_json::from_str(json).unwrap()
}

/// The labels of the sections round the row labeled `label`.
fn round(plan: &Plan, label: &str) -> Vec<String> {
    let at = plan.steps().iter().position(|s| s.label == label).unwrap();
    plan.within(at)
        .into_iter()
        .map(|id| plan.get(id).unwrap().label.clone())
        .collect()
}

// ----- Settle reports ----------------------------------------------------

#[test]
fn a_settled_plan_settles_to_nothing() {
    let (mut plan, _) = nested();
    assert!(plan.settle_report().is_empty());
    assert!(plan.settle().is_empty());
}

#[test]
fn settling_reports_a_section_further_in_than_it_can_be() {
    let json = r#"{"title": "T", "steps": [
        {"id": 0, "label": "Deep", "action": {"type": "section", "depth": 2}},
        {"id": 1, "label": "a", "action": {"type": "note"}}
    ]}"#;
    let mut plan = raw(json);
    let report = plan.settle_report();
    assert_eq!(
        report.depths,
        [DepthClamped {
            section: StepId(0),
            from: 2,
            to: 0
        }]
    );
    assert_eq!(plan.get(StepId(0)).unwrap().depth(), Some(2), "asked only");
    assert_eq!(plan.settle(), report);
    assert_eq!(plan.get(StepId(0)).unwrap().depth(), Some(0));
    assert!(plan.settle_report().is_empty(), "settled now");
}

#[test]
fn settling_reports_a_last_row_a_section_no_longer_holds() {
    let json = r#"{"title": "T", "steps": [
        {"id": 0, "label": "a", "action": {"type": "note"}},
        {"id": 1, "label": "S", "action": {"type": "section", "last": 0}},
        {"id": 2, "label": "b", "action": {"type": "note"}}
    ]}"#;
    let mut plan = raw(json);
    let report = plan.settle();
    assert_eq!(
        report.lasts,
        [LastCleared {
            section: StepId(1),
            was: StepId(0)
        }]
    );
    assert_eq!(plan.get(StepId(1)).unwrap().last(), None);
}

#[test]
fn settling_reports_the_spans_it_turns_flattens_and_drops() {
    let json = r#"{"title": "T", "steps": [
        {"id": 0, "label": "a", "action": {"type": "note"}},
        {"id": 1, "label": "b", "action": {"type": "note"}},
        {"id": 2, "label": "S", "action": {"type": "section"}},
        {"id": 3, "label": "c", "action": {"type": "note"}},
        {"id": 4, "label": "d", "action": {"type": "note"}}
    ], "spans": [
        {"id": 0, "over": {"steps": {"first": 1, "last": 0}}, "flow": {"repeat": "forever"}},
        {"id": 1, "over": {"steps": {"first": 1, "last": 3}}, "flow": {"shuffle": true}},
        {"id": 2, "over": {"steps": {"first": 8, "last": 9}}, "flow": {"repeat": "forever"}},
        {"id": 3, "over": {"steps": {"first": 3, "last": 4}}, "flow": {}},
        {"id": 4, "over": {"steps": {"first": 4, "last": 4}}, "flow": {"joined": true}}
    ]}"#;
    let mut plan = raw(json);
    let report = plan.settle();
    assert_eq!(report.turned, [SpanId(0)]);
    assert_eq!(report.flattened, [SpanId(1)]);
    let dropped = |span, why| DroppedSpan {
        span: SpanId(span),
        why,
    };
    assert_eq!(
        report.dropped,
        [
            // Flattened, it came once in order: nothing.
            dropped(1, SpanDropped::Usual),
            dropped(2, SpanDropped::Missing),
            dropped(3, SpanDropped::Usual),
            dropped(4, SpanDropped::Alone),
        ]
    );
    let kept: Vec<SpanId> = plan.spans().iter().map(|span| span.id).collect();
    assert_eq!(kept, [SpanId(0)]);
}

#[test]
fn settling_reports_a_loop_left_half_over_an_older_one() {
    let json = r#"{"title": "T", "steps": [
        {"id": 0, "label": "a", "action": {"type": "note"}},
        {"id": 1, "label": "b", "action": {"type": "note"}},
        {"id": 2, "label": "c", "action": {"type": "note"}}
    ], "spans": [
        {"id": 0, "over": {"steps": {"first": 0, "last": 1}}, "flow": {"repeat": "forever"}},
        {"id": 1, "over": {"steps": {"first": 1, "last": 2}}, "flow": {"repeat": "forever"}}
    ]}"#;
    let report = raw(json).settle();
    assert_eq!(
        report.dropped,
        [DroppedSpan {
            span: SpanId(1),
            why: SpanDropped::HalfOver
        }]
    );
}

#[test]
fn settling_reports_the_notes_left_on_nothing() {
    let mut plan = Plan::new("T");
    let gone = plan.push("gone", Action::Note);
    let note = plan.add_note(&[NoteOn::Step(gone)], "mind").unwrap();
    let (_, report) = plan.recorded(|plan| plan.remove(gone));
    assert_eq!(report.notes, [note]);
}

#[test]
fn a_recording_gathers_every_settle_and_nests() {
    let json = r#"{"title": "T", "steps": [
        {"id": 0, "label": "Deep", "action": {"type": "section", "depth": 2}}
    ]}"#;
    let mut plan = raw(json);
    let ((), outer) = plan.recorded(|plan| {
        let ((), inner) = plan.recorded(|plan| {
            plan.settle();
        });
        assert_eq!(inner.depths.len(), 1);
        plan.settle();
    });
    assert_eq!(
        outer.depths.len(),
        1,
        "the inner's, once; the second is quiet"
    );
    let ((), after) = plan.recorded(|plan| {
        plan.settle();
    });
    assert!(after.is_empty());
}

// ----- Versioned files ---------------------------------------------------

#[test]
fn a_plan_saved_now_says_its_version() {
    let plan = Plan::new("Sunday");
    assert_eq!(plan.schema_version(), CURRENT_SCHEMA_VERSION);
    let saved: serde_json::Value = serde_json::from_str(&plan.to_json()).unwrap();
    assert_eq!(saved["schema_version"], CURRENT_SCHEMA_VERSION);
    let (back, report) = Plan::from_json_reported(&plan.to_json()).unwrap();
    assert_eq!(back, plan);
    assert!(report.is_empty(), "nothing to fix in a file saved here");
}

#[test]
fn a_file_with_no_version_is_the_legacy_one_and_reads_as_ever() {
    let json = r#"{"title": "Old", "steps": [
        {"id": 0, "label": "Music", "action": {"type": "section"}},
        {"id": 1, "label": "a", "action": {"type": "note"}}
    ]}"#;
    assert_eq!(raw(json).schema_version(), LEGACY_SCHEMA_VERSION);
    let (plan, report) = Plan::from_json_reported(json).unwrap();
    assert!(report.is_empty());
    assert_eq!(
        plan.schema_version(),
        CURRENT_SCHEMA_VERSION,
        "read, it is now"
    );
    assert_eq!(holds(&plan, StepId(0)), ["a"]);
    let saved: serde_json::Value = serde_json::from_str(&plan.to_json()).unwrap();
    assert_eq!(saved["schema_version"], CURRENT_SCHEMA_VERSION);
    // Every older fixture still reads, and saves in today's version.
    for old in [
        include_str!("../../../fixtures/plan_before_spans.json"),
        include_str!("../../../fixtures/plan_before_joins.json"),
        include_str!("../../../fixtures/plan_before_brackets.json"),
        include_str!("../../../fixtures/plan_before_fades.json"),
    ] {
        let plan = Plan::from_json(old).unwrap();
        assert_eq!(plan.schema_version(), CURRENT_SCHEMA_VERSION);
        assert_eq!(Plan::from_json(&plan.to_json()).unwrap(), plan);
    }
}

#[test]
fn a_file_saved_by_hand_reports_what_reading_it_fixed() {
    let json = r#"{"schema_version": 1, "title": "T", "steps": [
        {"id": 0, "label": "Deep", "action": {"type": "section", "depth": 2}}
    ]}"#;
    let (plan, report) = Plan::from_json_reported(json).unwrap();
    assert_eq!(report.depths.len(), 1);
    assert_eq!(plan.steps()[0].depth(), Some(0));
}

#[test]
fn a_file_in_a_version_from_the_future_is_refused_clearly() {
    for found in [999_u64, u64::from(CURRENT_SCHEMA_VERSION) + 1, 0] {
        let json = format!(r#"{{"schema_version": {found}, "title": "T", "steps": []}}"#);
        let error = Plan::from_json(&json).unwrap_err();
        assert!(
            matches!(
                error,
                PlanError::UnknownVersion { found: f, supported: CURRENT_SCHEMA_VERSION } if f == found
            ),
            "{error:?}"
        );
        assert!(error.to_string().contains(&found.to_string()), "{error}");
    }
    // Refused for its version before anything else in it is read.
    let odd = r#"{"schema_version": 999, "title": 5, "steps": "who knows"}"#;
    assert!(matches!(
        Plan::from_json(odd),
        Err(PlanError::UnknownVersion { found: 999, .. })
    ));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("future.json");
    std::fs::write(
        &path,
        r#"{"schema_version": 999, "title": "T", "steps": []}"#,
    )
    .unwrap();
    assert!(matches!(
        Plan::load(&path),
        Err(PlanError::UnknownVersion { found: 999, .. })
    ));
}

#[test]
fn a_saved_plan_loads_from_its_file_with_a_report() {
    let (plan, _) = nested();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.json");
    plan.save(&path).unwrap();
    let (back, report) = Plan::load_reported(&path).unwrap();
    assert_eq!(back, plan);
    assert!(report.is_empty());
}

// ----- Commands ----------------------------------------------------------

/// Applies `command` after previewing it, and checks the preview said
/// what applying did and changed nothing.
fn apply(plan: &mut Plan, command: PlanCommand) -> (PlanEffect, PlanDelta) {
    let before = plan.clone();
    let effect = plan.preview_command(&command).unwrap();
    assert_eq!(*plan, before, "a preview changes nothing");
    let delta = plan.apply_command(command).unwrap();
    assert_eq!(effect.delta, delta, "the preview says what it does");
    (effect, delta)
}

#[test]
fn inserting_steps_puts_them_in_the_section_named_with_new_ids() {
    let (mut plan, music, [a, b, c, d, _]) = hymns();
    let end_of_music = plan.position(d).unwrap() + 1;
    let (effect, delta) = apply(
        &mut plan,
        PlanCommand::InsertSteps {
            steps: vec![step("X"), step("Y")],
            at: at(end_of_music, Some(music)),
        },
    );
    assert_eq!(delta.created.len(), 2);
    assert_eq!(delta.section, None);
    assert!(delta.moved.is_empty() && delta.settled.is_empty());
    for id in [a, b, c, d] {
        assert!(!delta.created.contains(&id), "ids are new");
    }
    assert_eq!(holds(&plan, music), ["A", "B", "C", "D", "X", "Y"]);
    assert_eq!(effect.lands, 5..7);
    assert_eq!(effect.holder, Some(music));
    assert_eq!(effect.depth, 1);
    assert!(effect.from.is_empty());
    assert_eq!(plan.get(delta.created[0]).unwrap().label, "X");
}

#[test]
fn inserting_at_a_sections_end_at_the_plans_level_stays_out_of_it() {
    let mut plan = Plan::new("T");
    let music = plan.section("Music", None);
    plan.show(resource("A"));
    let (effect, _) = apply(
        &mut plan,
        PlanCommand::InsertSteps {
            steps: vec![step("X")],
            at: at(2, None),
        },
    );
    assert_eq!(holds(&plan, music), ["A"]);
    assert_eq!(effect.holder, None);
    assert_eq!(effect.depth, 0);
}

#[test]
fn inserting_steps_into_a_loop_reshapes_it() {
    let (mut plan, music, [a, b, c, _, _]) = hymns();
    let looped = plan.loop_over(a, c).unwrap();
    let before_b = plan.position(b).unwrap();
    let (_, delta) = apply(
        &mut plan,
        PlanCommand::InsertSteps {
            steps: vec![step("X")],
            at: at(before_b, Some(music)),
        },
    );
    assert_eq!(delta.reshaped, [looped]);
    assert_eq!(over(&plan, looped), ["A", "X", "B", "C"]);
}

#[test]
fn inserting_nothing_or_nowhere_is_refused_with_nothing_changed() {
    let (mut plan, music, _) = hymns();
    let before = plan.clone();
    let none = PlanCommand::InsertSteps {
        steps: Vec::new(),
        at: at(0, None),
    };
    assert_eq!(plan.preview_command(&none), Err(PlanCommandError::Empty));
    assert_eq!(plan.apply_command(none), Err(PlanCommandError::Empty));
    // Music doesn't end at row 0, nor is it around it.
    let nowhere = PlanCommand::InsertSteps {
        steps: vec![step("X")],
        at: at(0, Some(music)),
    };
    assert_eq!(
        plan.apply_command(nowhere),
        Err(PlanCommandError::Carry(CarryError::Nowhere))
    );
    assert_eq!(plan, before);
}

#[test]
fn a_new_section_holds_its_steps_and_never_the_rows_after_it() {
    let mut plan = Plan::new("T");
    for label in ["x", "y", "z"] {
        plan.push(label, Action::Note);
    }
    let (effect, delta) = apply(
        &mut plan,
        PlanCommand::CreateSectionWithSteps {
            name: "New".into(),
            steps: vec![step("c1"), step("c2")],
            at: at(1, None),
        },
    );
    let section = delta.section.unwrap();
    assert_eq!(labels(&plan), ["x", "New", "c1", "c2", "y", "z"]);
    assert_eq!(holds(&plan, section), ["c1", "c2"]);
    assert_eq!(delta.created.len(), 2);
    assert_eq!(plan.get(delta.created[1]).unwrap().label, "c2");
    assert!(round(&plan, "y").is_empty(), "y stays at the plan's level");
    assert!(round(&plan, "z").is_empty());
    assert_eq!(effect.lands, 1..4);
    assert_eq!(effect.holder, None);
    assert!(delta.settled.is_empty());
    // Saved and read again, it still holds only its own.
    let back = Plan::from_json(&plan.to_json()).unwrap();
    assert_eq!(holds(&back, section), ["c1", "c2"]);
}

#[test]
fn a_new_section_inside_another_leaves_the_rest_in_the_outer_one() {
    let (mut plan, music, [_, b, ..]) = hymns();
    let before_b = plan.position(b).unwrap();
    let (effect, delta) = apply(
        &mut plan,
        PlanCommand::CreateSectionWithSteps {
            name: "Inner".into(),
            steps: vec![step("c1")],
            at: at(before_b, Some(music)),
        },
    );
    let inner = delta.section.unwrap();
    assert_eq!(holds(&plan, inner), ["c1"]);
    assert_eq!(holds(&plan, music), ["A", "Inner", "c1", "B", "C", "D"]);
    assert_eq!(plan.get(inner).unwrap().depth(), Some(1));
    assert_eq!(round(&plan, "B"), ["Music"], "B is in Music, not Inner");
    assert_eq!(round(&plan, "A"), ["Music"]);
    assert_eq!(effect.holder, Some(music));
    assert_eq!(effect.depth, 1);
}

#[test]
fn a_new_section_with_no_steps_holds_nothing() {
    let mut plan = Plan::new("T");
    plan.push("x", Action::Note);
    plan.push("y", Action::Note);
    let (effect, delta) = apply(
        &mut plan,
        PlanCommand::CreateSectionWithSteps {
            name: "Empty".into(),
            steps: Vec::new(),
            at: at(1, None),
        },
    );
    let section = delta.section.unwrap();
    assert!(delta.created.is_empty());
    assert!(holds(&plan, section).is_empty());
    assert!(round(&plan, "y").is_empty());
    assert_eq!(effect.lands, 1..2);
}

#[test]
fn a_new_section_among_a_drawn_order_is_refused() {
    let mut plan = Plan::new("T");
    let ids: Vec<StepId> = ["a", "b", "c"]
        .into_iter()
        .map(|label| plan.push(label, Action::Note))
        .collect();
    let drawn = plan.shuffle_over(ids[0], ids[2]).unwrap();
    let before = plan.clone();
    let command = PlanCommand::CreateSectionWithSteps {
        name: "S".into(),
        steps: vec![step("x")],
        at: at(1, None),
    };
    assert_eq!(
        plan.preview_command(&command),
        Err(PlanCommandError::Cuts(drawn))
    );
    assert_eq!(
        plan.apply_command(command),
        Err(PlanCommandError::Cuts(drawn))
    );
    assert_eq!(plan, before);
}

#[test]
fn moving_steps_lands_them_together_and_says_where_they_were() {
    let (mut plan, _, [_, b, _, d, _]) = hymns();
    let sermon = plan.steps()[5].id;
    // Among the rows without B and D: Music A C, Sermon E.
    let (effect, delta) = apply(
        &mut plan,
        PlanCommand::MoveSteps {
            ids: vec![d, b],
            to: at(5, Some(sermon)),
            how: Carry::Whole,
        },
    );
    assert_eq!(delta.moved, [b, d], "in the plan's order");
    assert_eq!(effect.from, [2..3, 4..5]);
    assert_eq!(holds(&plan, sermon), ["E", "B", "D"]);
    assert_eq!(effect.lands, 5..7);
    assert_eq!(effect.holder, Some(sermon));
}

#[test]
fn moving_steps_out_of_a_loop_or_a_heading_is_refused() {
    let (mut plan, music, [a, b, c, _, _]) = hymns();
    let looped = plan.loop_over(a, c).unwrap();
    let before = plan.clone();
    let out = PlanCommand::MoveSteps {
        ids: vec![b],
        to: at(plan.len() - 1, None),
        how: Carry::Whole,
    };
    assert_eq!(
        plan.apply_command(out),
        Err(PlanCommandError::Carry(CarryError::Crosses(vec![looped])))
    );
    let heading = PlanCommand::MoveSteps {
        ids: vec![music],
        to: at(0, None),
        how: Carry::Whole,
    };
    assert_eq!(
        plan.preview_command(&heading),
        Err(PlanCommandError::Carry(CarryError::Heading(music)))
    );
    let none = PlanCommand::MoveSteps {
        ids: Vec::new(),
        to: at(0, None),
        how: Carry::Whole,
    };
    assert_eq!(plan.apply_command(none), Err(PlanCommandError::Empty));
    assert_eq!(plan, before);
}

#[test]
fn moving_steps_cut_loose_or_stripped_leaves_the_loop_they_cross() {
    for how in [Carry::CutLoose, Carry::Stripped] {
        let (mut plan, _, [a, b, c, _, _]) = hymns();
        let looped = plan.loop_over(a, c).unwrap();
        let out = PlanCommand::MoveSteps {
            ids: vec![b],
            to: at(plan.len() - 1, None),
            how,
        };
        let delta = plan.apply_command(out).unwrap();
        assert_eq!(delta.moved, [b], "{how:?}");
        assert!(!plan.span_steps(looped).contains(&b), "{how:?}: B left it");
        assert_eq!(plan.span_steps(looped), [a, c], "{how:?}: the rest stay");
    }
}

/// p q; Music: A B; Sermon: C.
fn service() -> (Plan, [StepId; 2]) {
    let mut plan = Plan::new("T");
    plan.push("p", Action::Note);
    plan.push("q", Action::Note);
    let music = plan.section("Music", None);
    plan.show(resource("A"));
    plan.show(resource("B"));
    let sermon = plan.section("Sermon", None);
    plan.show(resource("C"));
    (plan, [music, sermon])
}

#[test]
fn a_moved_section_holds_what_it_held_and_not_the_rows_it_lands_before() {
    let (mut plan, [music, sermon]) = service();
    let (effect, delta) = apply(
        &mut plan,
        PlanCommand::MoveSection {
            section: music,
            to: at(0, None),
        },
    );
    assert_eq!(labels(&plan), ["Music", "A", "B", "p", "q", "Sermon", "C"]);
    assert_eq!(holds(&plan, music), ["A", "B"]);
    assert!(round(&plan, "p").is_empty(), "p is not taken in");
    assert_eq!(holds(&plan, sermon), ["C"]);
    assert_eq!(delta.moved.len(), 3);
    assert_eq!(delta.moved[0], music);
    assert_eq!(effect.from.len(), 1, "one run");
    assert_eq!(effect.from[0], 2..5);
    assert_eq!(effect.lands, 0..3);
    assert_eq!(effect.holder, None);
    assert!(delta.settled.is_empty());
}

#[test]
fn a_section_moved_into_another_goes_one_level_in() {
    let (mut plan, [music, sermon]) = service();
    // Among the rows without Music: p q Sermon C; at Sermon's end, in it.
    let (effect, _) = apply(
        &mut plan,
        PlanCommand::MoveSection {
            section: music,
            to: at(4, Some(sermon)),
        },
    );
    assert_eq!(holds(&plan, sermon), ["C", "Music", "A", "B"]);
    assert_eq!(holds(&plan, music), ["A", "B"]);
    assert_eq!(plan.get(music).unwrap().depth(), Some(1));
    assert_eq!(effect.holder, Some(sermon));
    assert_eq!(effect.depth, 1);
    // And out again, after Sermon at the plan's level.
    apply(
        &mut plan,
        PlanCommand::MoveSection {
            section: music,
            to: at(4, None),
        },
    );
    assert_eq!(holds(&plan, sermon), ["C"]);
    assert_eq!(plan.get(music).unwrap().depth(), Some(0));
    assert_eq!(holds(&plan, music), ["A", "B"]);
}

#[test]
fn a_moved_section_takes_its_sections_and_loops_along() {
    let (mut plan, [music, praise, reading, sermon]) = nested();
    let a = plan.steps().iter().find(|s| s.label == "A").unwrap().id;
    let b = plan.steps().iter().find(|s| s.label == "B").unwrap().id;
    let looped = plan.loop_over(a, b).unwrap();
    // Music with Praise and Reading in it, to the end, in Sermon.
    let rest = plan.len() - plan.carried(music).len();
    let (_, delta) = apply(
        &mut plan,
        PlanCommand::MoveSection {
            section: music,
            to: at(rest, Some(sermon)),
        },
    );
    assert!(delta.gone.is_empty() && delta.reshaped.is_empty());
    assert_eq!(over(&plan, looped), ["A", "B"]);
    assert_eq!(plan.get(music).unwrap().depth(), Some(1));
    assert_eq!(plan.get(praise).unwrap().depth(), Some(2));
    assert_eq!(plan.get(reading).unwrap().depth(), Some(2));
    assert_eq!(holds(&plan, praise), ["A", "B"]);
    assert_eq!(holds(&plan, reading), ["C"]);
}

#[test]
fn moving_a_section_too_deep_or_a_step_as_one_is_refused() {
    // Music{Praise{A}}, Other{Inner{x}}.
    let mut plan = Plan::new("T");
    let music = plan.section("Music", None);
    let praise = plan.section("Praise", None);
    let a = plan.show(resource("A"));
    plan.section("Other", None);
    let inner = plan.section("Inner", None);
    plan.push("x", Action::Note);
    assert!(plan.nest(praise, true) && plan.nest(inner, true));
    let before = plan.clone();
    // Into Inner, Praise would be four levels in.
    let rest = plan.len() - plan.carried(music).len();
    assert_eq!(
        plan.apply_command(PlanCommand::MoveSection {
            section: music,
            to: at(rest, Some(inner)),
        }),
        Err(PlanCommandError::Carry(CarryError::Nowhere))
    );
    // Praise alone goes in: three levels.
    assert!(
        plan.preview_command(&PlanCommand::MoveSection {
            section: praise,
            to: at(plan.len() - 2, Some(inner)),
        })
        .is_ok()
    );
    assert_eq!(
        plan.apply_command(PlanCommand::MoveSection {
            section: a,
            to: at(0, None),
        }),
        Err(PlanCommandError::NotSection(a))
    );
    assert_eq!(
        plan.apply_command(PlanCommand::MoveSection {
            section: StepId(999),
            to: at(0, None),
        }),
        Err(PlanCommandError::Carry(CarryError::Missing))
    );
    assert_eq!(plan, before);
}

#[test]
fn a_command_on_an_unsettled_plan_reports_what_settling_fixed() {
    // A loop over steps that are gone, as a file edited by hand has.
    let json = r#"{"title": "T", "steps": [
        {"id": 0, "label": "a", "action": {"type": "note"}}
    ], "next_id": 1, "spans": [
        {"id": 0, "over": {"steps": {"first": 8, "last": 9}}, "flow": {"repeat": "forever"}}
    ], "next_span": 1}"#;
    let mut plan = raw(json);
    let delta = plan
        .apply_command(PlanCommand::InsertSteps {
            steps: vec![step("X")],
            at: at(1, None),
        })
        .unwrap();
    assert_eq!(
        delta.settled.dropped,
        [DroppedSpan {
            span: SpanId(0),
            why: SpanDropped::Missing
        }]
    );
    assert_eq!(delta.gone, [SpanId(0)]);
    assert!(plan.settle_report().is_empty());
}

// ----- Edits of steps and of the plan, as commands ------------------------

#[test]
fn removing_steps_by_command_takes_them_out_and_says_so() {
    let mut plan = Plan::new("T");
    let music = plan.section("Music", None);
    let a = plan.push("a", Action::Note);
    let b = plan.push("b", Action::Note);
    let delta = plan
        .apply_command(PlanCommand::RemoveSteps {
            ids: vec![b, music],
        })
        .unwrap();
    assert_eq!(delta.removed, [b, music]);
    assert_eq!(plan.steps().len(), 1, "a section's own steps stay");
    assert_eq!(plan.steps()[0].id, a);

    let before = plan.clone();
    assert_eq!(
        plan.apply_command(PlanCommand::RemoveSteps { ids: vec![a, b] }),
        Err(PlanCommandError::NoStep(b)),
        "one gone, none taken"
    );
    assert_eq!(plan, before);
    assert_eq!(
        plan.apply_command(PlanCommand::RemoveSteps { ids: vec![] }),
        Err(PlanCommandError::Empty)
    );
}

#[test]
fn a_step_is_renamed_given_a_sound_and_changed_where_it_is() {
    let mut plan = Plan::new("T");
    let a = plan.push("a", Action::Note);
    let b = plan.push("b", Action::Note);
    let delta = plan
        .apply_command(PlanCommand::RenameStep {
            id: a,
            label: "Welcome".into(),
        })
        .unwrap();
    assert_eq!(delta.changed, [a]);
    assert_eq!(plan.get(a).unwrap().label, "Welcome");

    let sound = StepSound::new(resource("Hymn"));
    plan.apply_command(PlanCommand::SetStepSound {
        id: b,
        sound: Some(Box::new(sound.clone())),
    })
    .unwrap();
    assert_eq!(plan.get(b).unwrap().sound, Some(sound));
    plan.apply_command(PlanCommand::SetStepSound { id: b, sound: None })
        .unwrap();
    assert_eq!(plan.get(b).unwrap().sound, None);

    let mut step = plan.get(b).unwrap().clone();
    step.estimate = Some(std::time::Duration::from_secs(90));
    step.label = "Prayer".into();
    plan.apply_command(PlanCommand::ReplaceStep {
        step: Box::new(step.clone()),
    })
    .unwrap();
    assert_eq!(plan.get(b), Some(&step));
    assert_eq!(plan.position(b), Some(1), "where it was");

    assert_eq!(
        plan.apply_command(PlanCommand::RenameStep {
            id: StepId(99),
            label: "x".into()
        }),
        Err(PlanCommandError::NoStep(StepId(99)))
    );
}

#[test]
fn the_plans_own_fields_are_set_by_command() {
    let mut plan = Plan::new("T");
    let starts = crate::timing::TimeOfDay::parse("10:30");
    let target = Some(std::time::Duration::from_secs(90 * 60));
    for command in [
        PlanCommand::SetTitle {
            title: "Domingo".into(),
        },
        PlanCommand::SetStarts { starts },
        PlanCommand::SetTarget { target },
        PlanCommand::SetTemplate { template: true },
    ] {
        assert_eq!(plan.apply_command(command), Ok(PlanDelta::default()));
    }
    assert_eq!(plan.title, "Domingo");
    assert_eq!(plan.starts, starts);
    assert_eq!(plan.target, target);
    assert!(plan.template);
}

#[test]
fn a_note_is_written_in_and_taken_away_by_command() {
    let mut plan = Plan::new("T");
    let a = plan.push("a", Action::Note);
    let note = plan.add_note(&[NoteOn::Step(a)], "").unwrap();
    plan.apply_command(PlanCommand::SetNoteText {
        id: note,
        text: "Mic 2".into(),
    })
    .unwrap();
    assert_eq!(plan.note(note).unwrap().text, "Mic 2");
    plan.apply_command(PlanCommand::RemoveNote { id: note })
        .unwrap();
    assert!(plan.note(note).is_none());
    assert_eq!(
        plan.apply_command(PlanCommand::RemoveNote { id: note }),
        Err(PlanCommandError::NoNote(note))
    );
}

#[test]
fn steps_are_copied_by_command() {
    let mut plan = Plan::new("T");
    let a = plan.push("a", Action::Note);
    let delta = plan
        .apply_command(PlanCommand::DuplicateSteps { ids: vec![a] })
        .unwrap();
    assert_eq!(delta.created.len(), 1);
    assert_eq!(plan.position(delta.created[0]), Some(1));
    assert_eq!(
        plan.apply_command(PlanCommand::DuplicateSteps {
            ids: vec![StepId(42)]
        }),
        Err(PlanCommandError::NoStep(StepId(42)))
    );
}

#[test]
fn each_command_is_named_for_undo_and_typing_runs_together() {
    let a = StepId(1);
    let named = |command: PlanCommand| command.edit();
    assert_eq!(
        named(PlanCommand::RemoveSteps { ids: vec![a] }).label,
        "Remove step"
    );
    assert_eq!(
        named(PlanCommand::RemoveSteps {
            ids: vec![a, StepId(2)]
        })
        .label,
        "Remove 2 steps"
    );
    let rename = named(PlanCommand::RenameStep {
        id: a,
        label: "x".into(),
    });
    assert_eq!(rename.label, "Rename");
    assert_eq!(rename.merge, Some(crate::Merge::Step(a)));
    assert_eq!(
        named(PlanCommand::SetStarts { starts: None }).merge,
        Some(crate::Merge::Starts)
    );
    assert_eq!(
        named(PlanCommand::SetTemplate { template: true }).label,
        "Make template"
    );
    assert_eq!(
        named(PlanCommand::MoveSection {
            section: a,
            to: at(0, None)
        })
        .merge,
        None,
        "a move is undone by itself"
    );
}

// ----- Commands that make another plan ----------------------------------

/// `before` made into what `edit` makes of it, by the commands
/// [`Plan::commands_to`] finds: each replayed on `before` gives it.
fn by_commands(before: &Plan, edit: impl FnOnce(&mut Plan)) -> Option<Vec<PlanCommand>> {
    let mut after = before.clone();
    edit(&mut after);
    let commands = before.commands_to(&after)?;
    let mut replayed = before.clone();
    for command in commands.clone() {
        replayed.apply_command(command).unwrap();
    }
    assert_eq!(replayed, after);
    Some(commands)
}

#[test]
fn an_edit_made_by_hand_is_found_again_as_commands() {
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(resource("Welcome"));
    let music = plan.section("Music", None);
    let song = plan.show(resource("Song"));
    plan.push("Prayer", Action::Blank);
    plan.add_note(&[NoteOn::Step(song)], "louder");
    let note = plan.notes()[0].id;

    assert_eq!(by_commands(&plan, |_| {}), Some(Vec::new()));
    let named = by_commands(&plan, |plan| plan.title = "Easter".into()).unwrap();
    assert!(matches!(named[..], [PlanCommand::SetTitle { .. }]));
    let renamed = by_commands(&plan, |plan| {
        plan.get_mut(song).unwrap().label = "Hymn".into();
    })
    .unwrap();
    assert!(matches!(renamed[..], [PlanCommand::ReplaceStep { .. }]));
    let added = by_commands(&plan, |plan| {
        plan.insert(2, "Reading", Action::Note);
    })
    .unwrap();
    assert!(matches!(added[..], [PlanCommand::InsertSteps { .. }]));
    let removed = by_commands(&plan, |plan| {
        plan.remove(welcome);
    })
    .unwrap();
    assert!(matches!(removed[..], [PlanCommand::RemoveSteps { .. }]));
    let moved = by_commands(&plan, |plan| {
        plan.carry(&[welcome], at(3, Some(music)), Carry::Whole)
            .unwrap();
    })
    .unwrap();
    assert!(!moved.is_empty());
    let noted = by_commands(&plan, |plan| {
        plan.apply_command(PlanCommand::SetNoteText {
            id: note,
            text: "softer".into(),
        })
        .unwrap();
    })
    .unwrap();
    assert!(matches!(noted[..], [PlanCommand::SetNoteText { .. }]));
}

#[test]
fn an_edit_no_command_makes_is_not_found() {
    let mut plan = Plan::new("Sunday");
    let song = plan.show(resource("Song"));
    let mut looped = plan.clone();
    looped.flow.repeat = Repeat::Forever;
    assert_eq!(plan.commands_to(&looped), None, "the plan's own flow");
    let mut noted = plan.clone();
    noted.add_note(&[NoteOn::Step(song)], "louder");
    assert_eq!(plan.commands_to(&noted), None, "a note made");
    let mut shelved = plan.clone();
    shelved.keep_ready(resource("Spare"));
    assert_eq!(plan.commands_to(&shelved), None, "the shelf");
}
