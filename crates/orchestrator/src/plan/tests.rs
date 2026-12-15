use lantern_showman::{Look, LookChange};

use super::*;
use crate::{Edit, Merge, Session, UNDO_DEPTH};

fn labels(plan: &Plan) -> Vec<&str> {
    plan.steps()
        .iter()
        .map(|step| step.label.as_str())
        .collect()
}

/// Intro, then Music (Song, Hymn), then Word (Sermon).
fn service() -> (Plan, [StepId; 6]) {
    let mut plan = Plan::new("Sunday");
    let intro = plan.push("Intro", Action::Note);
    let music = plan.section("Music", None);
    let song = plan.push("Song", Action::Note);
    let hymn = plan.push("Hymn", Action::Note);
    let word = plan.section("Word", None);
    let sermon = plan.push("Sermon", Action::Blank);
    (plan, [intro, music, song, hymn, word, sermon])
}

#[test]
fn a_section_holds_the_steps_up_to_the_next_heading() {
    let (mut plan, [intro, music, song, hymn, word, sermon]) = service();
    assert_eq!(plan.heading_of(0), None, "a step before any section");
    assert_eq!(plan.heading_of(1), None, "a heading is not in itself");
    assert_eq!(plan.heading_of(3), Some(1));
    assert_eq!(plan.heading_of(5), Some(4));
    assert_eq!(plan.carried(music), [music, song, hymn]);
    assert_eq!(plan.carried(word), [word, sermon]);
    assert_eq!(plan.carried(intro), [intro]);

    // The plan's look, then the section's change, then the step's own.
    plan.look = Some(Look::default());
    let dim = |by: u8| LookChange {
        dim: Some(by),
        ..LookChange::default()
    };
    plan.get_mut(music).unwrap().look = Some(dim(50));
    plan.get_mut(hymn).unwrap().look = Some(dim(25));
    let dimmed = |at: usize| plan.look_at(at, &Look::default()).dim;
    let usual = Look::default().dim;
    assert_eq!(
        [dimmed(0), dimmed(2), dimmed(3), dimmed(5)],
        [usual, 50, 25, usual]
    );

    // Taking a heading out leaves its steps to the section before.
    plan.remove(word);
    assert_eq!(plan.heading_of(4), Some(1));
}

/// Each command, and the plan's labels once it is made; or the error, with
/// the plan left as it was.
#[test]
fn a_command_is_made_whole_or_not_at_all() {
    let (plan, [intro, music, song, hymn, word, sermon]) = service();
    let note = |label: &str| Step::new(label, Action::Note);
    let renamed = {
        let mut step = plan.get(song).unwrap().clone();
        step.label = "Psalm".into();
        step.goes_on = true;
        Box::new(step)
    };
    let cases: Vec<(PlanCommand, Result<Vec<&str>, PlanCommandError>)> = vec![
        (
            PlanCommand::InsertSteps {
                steps: vec![note("A"), note("B")],
                at: 2,
            },
            Ok(vec![
                "Intro", "Music", "A", "B", "Song", "Hymn", "Word", "Sermon",
            ]),
        ),
        (
            PlanCommand::InsertSteps {
                steps: vec![note("Last")],
                at: 99,
            },
            Ok(vec![
                "Intro", "Music", "Song", "Hymn", "Word", "Sermon", "Last",
            ]),
        ),
        (
            PlanCommand::MoveSteps {
                ids: vec![sermon, intro],
                to: 1,
            },
            Ok(vec!["Music", "Intro", "Sermon", "Song", "Hymn", "Word"]),
        ),
        (
            PlanCommand::MoveSection {
                section: word,
                to: 1,
            },
            Ok(vec!["Intro", "Word", "Sermon", "Music", "Song", "Hymn"]),
        ),
        (
            PlanCommand::RemoveSteps {
                ids: vec![music, hymn],
            },
            Ok(vec!["Intro", "Song", "Word", "Sermon"]),
        ),
        (
            PlanCommand::RenameStep {
                id: hymn,
                label: "Anthem".into(),
            },
            Ok(vec!["Intro", "Music", "Song", "Anthem", "Word", "Sermon"]),
        ),
        (
            PlanCommand::ReplaceStep { step: renamed },
            Ok(vec!["Intro", "Music", "Psalm", "Hymn", "Word", "Sermon"]),
        ),
        (
            PlanCommand::InsertSteps {
                steps: vec![],
                at: 0,
            },
            Err(PlanCommandError::Empty),
        ),
        (
            PlanCommand::MoveSection {
                section: song,
                to: 0,
            },
            Err(PlanCommandError::NotSection(song)),
        ),
        (
            PlanCommand::SetSection {
                section: song,
                budget: None,
                auto_advance: true,
                loop_mode: SectionLoop::Forever,
                shuffle: false,
            },
            Err(PlanCommandError::NotSection(song)),
        ),
        (
            PlanCommand::RemoveSteps {
                ids: vec![song, StepId(99)],
            },
            Err(PlanCommandError::NoStep(StepId(99))),
        ),
        (
            PlanCommand::RenameStep {
                id: StepId(99),
                label: "x".into(),
            },
            Err(PlanCommandError::NoStep(StepId(99))),
        ),
    ];
    for (command, want) in cases {
        let mut edited = plan.clone();
        let got = edited.apply_command(command.clone());
        match want {
            Ok(want) => {
                assert!(got.is_ok(), "{command:?}: {got:?}");
                assert_eq!(labels(&edited), want, "{command:?}");
            }
            Err(want) => {
                assert_eq!(got, Err(want), "{command:?}");
                assert_eq!(edited, plan, "{command:?} changed the plan");
            }
        }
    }

    // New steps get ids no step has had, and replacing keeps the id.
    let mut edited = plan.clone();
    let made = edited
        .apply_command(PlanCommand::InsertSteps {
            steps: vec![note("A")],
            at: 0,
        })
        .unwrap();
    assert_eq!(made.created, [StepId(6)]);
    edited
        .apply_command(PlanCommand::RemoveSteps {
            ids: vec![StepId(6)],
        })
        .unwrap();
    let made = edited
        .apply_command(PlanCommand::InsertSteps {
            steps: vec![note("B")],
            at: 0,
        })
        .unwrap();
    assert_eq!(made.created, [StepId(7)]);
}

#[test]
fn the_walk_passes_over_headings_and_keeps_its_place_through_edits() {
    let (plan, [intro, music, song, hymn, word, sermon]) = service();
    let mut session = Session::new(plan);
    let at = |session: &Session| session.current().map(|step| step.id);
    assert_eq!(session.peek_next().map(|s| s.id), Some(intro));
    session.next();
    assert_eq!(
        session.next().map(|s| s.id),
        Some(song),
        "past Music's heading"
    );
    assert_eq!(
        session.goto(word).map(|s| s.id),
        Some(sermon),
        "a section: its first step"
    );
    assert_eq!(session.next(), None, "the end stays on the last step");
    assert_eq!(at(&session), Some(sermon));
    session.goto(hymn);
    assert_eq!(session.prev().map(|s| s.id), Some(song));

    // The step it is on taken away: it stands on the step before it.
    session.edit(|plan| plan.remove(song));
    assert_eq!(at(&session), Some(intro));
    assert_eq!(session.next().map(|s| s.id), Some(hymn));
    assert!(session.plan().get(music).is_some());
}

#[test]
fn edits_are_undone_and_redone_by_name_and_say_whether_the_plan_is_saved() {
    let (plan, [_, _, song, hymn, ..]) = service();
    let mut session = Session::new(plan.clone());
    assert!(!session.is_dirty());
    let edit = |session: &mut Session, command: PlanCommand| {
        let edit = command.edit();
        session
            .edit_as(&edit, |plan| plan.apply_command(command))
            .unwrap();
    };
    let rename = |label: &str| PlanCommand::RenameStep {
        id: song,
        label: label.into(),
    };
    // Typing in one step's name is one edit.
    edit(&mut session, rename("P"));
    edit(&mut session, rename("Ps"));
    edit(&mut session, PlanCommand::RemoveSteps { ids: vec![hymn] });
    assert!(session.is_dirty());
    assert_eq!(session.history().undo_label(), Some("Remove step"));
    assert_eq!(session.undo().as_deref(), Some("Remove step"));
    assert_eq!(session.undo().as_deref(), Some("Rename"));
    assert_eq!(session.plan(), &plan);
    assert!(!session.is_dirty(), "back to what was saved");
    assert_eq!(session.redo().as_deref(), Some("Rename"));
    assert_eq!(session.plan().get(song).unwrap().label, "Ps");
    // An edit that changes nothing is no edit.
    session.edit_as(&Edit::new("Look"), |plan| plan.len());
    assert_eq!(session.history().undo_label(), Some("Rename"));

    // A run typed back to how it was is gone.
    session.seal();
    session.continue_as(Merge::Step(song));
    edit(&mut session, rename("Song"));
    assert_eq!(session.history().undo_len(), 0);

    // Only the newest edits are kept.
    for n in 0..UNDO_DEPTH + 5 {
        session.edit_as(&Edit::new("Add"), |plan| {
            plan.push(n.to_string(), Action::Note)
        });
    }
    assert_eq!(session.history().undo_len(), UNDO_DEPTH);
}

#[test]
fn a_plan_is_saved_whole_and_reads_back_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sunday.json");
    let (mut plan, [_, _, song, ..]) = service();
    plan.get_mut(song).unwrap().notes = "Key of G".into();
    plan.get_mut(song).unwrap().goes_on = true;
    plan.save(&path).unwrap();
    plan.title = "Sunday, later".into();
    plan.save(&path).unwrap();
    assert_eq!(Plan::load(&path).unwrap(), plan);
    let files: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(files.len(), 1, "no temporary file is left beside it");

    // Where it can't be written, the file is left as it was.
    let missing = dir.path().join("gone").join("sunday.json");
    assert!(plan.save(&missing).is_err());
    assert!(plan.save(dir.path()).is_err(), "a folder is no plan file");
    assert_eq!(Plan::load(&path).unwrap(), plan);
}

#[test]
fn an_older_plan_reads_without_what_this_version_no_longer_keeps() {
    let older = r#"{
        "title": "Old",
        "steps": [
            {"id": 4, "label": "Music", "action": {"type": "section", "depth": 1, "last": 5, "color": 2}},
            {"id": 5, "label": "Song", "action": {"type": "note"}, "notes": "Slowly",
             "flow": {"repeat": {"times": 2}}, "filled": true}
        ],
        "next_id": 1,
        "spans": [{"id": 0, "over": {"section": 4}, "flow": {"shuffle": true}}],
        "notes": [{"id": 0, "text": "Lights", "on": [{"step": 5}]}],
        "flow": {"joined": true}
    }"#;
    let plan = Plan::from_json(older).unwrap();
    assert_eq!(labels(&plan), ["Music", "Song"]);
    assert_eq!(plan.steps()[1].notes, "Slowly");
    assert_eq!(plan.schema_version(), CURRENT_SCHEMA_VERSION);
    let mut grown = plan.clone();
    assert_eq!(
        grown.push("New", Action::Note),
        StepId(6),
        "no id is used again"
    );

    for version in [0, u64::from(CURRENT_SCHEMA_VERSION) + 1] {
        let json = format!(r#"{{"schema_version": {version}, "title": "x", "steps": []}}"#);
        assert!(
            matches!(Plan::from_json(&json), Err(PlanError::UnknownVersion { found, .. }) if found == version),
            "{version}"
        );
    }
}

/// Intro; a section of A to D as `loop_mode`, `auto_advance` and `shuffle`
/// say; Out in a section after it: the first `n` steps walked, each where
/// `peek_next` said it would be.
fn walk(loop_mode: SectionLoop, auto_advance: bool, shuffle: bool, n: usize) -> Vec<String> {
    let mut plan = Plan::new("Loop");
    plan.push("Intro", Action::Note);
    let flow = Action::Section {
        budget: None,
        auto_advance,
        loop_mode,
        shuffle,
    };
    plan.push("Set", flow);
    for label in ["A", "B", "C", "D"] {
        plan.push(label, Action::Note);
    }
    plan.section("End", None);
    plan.push("Out", Action::Note);
    let mut session = Session::new(plan);
    let mut walked = Vec::new();
    while walked.len() < n {
        let peeked = session.peek_next().map(|step| step.id);
        let Some(step) = session.next() else { break };
        assert_eq!(peeked, Some(step.id), "peek_next agrees with next");
        walked.push(step.label.clone());
    }
    walked
}

#[test]
fn a_section_goes_round_as_many_times_as_it_loops_then_on() {
    use SectionLoop::*;
    let set = "A B C D";
    let cases = [
        (Once, 20, format!("Intro {set} Out")),
        (Count(1), 20, format!("Intro {set} Out")),
        (Count(2), 20, format!("Intro {set} {set} Out")),
        (Forever, 11, format!("Intro {set} {set} A B")),
    ];
    for (loop_mode, n, want) in cases {
        assert_eq!(
            walk(loop_mode, false, false, n).join(" "),
            want,
            "{loop_mode:?}"
        );
    }
}

#[test]
fn a_section_shuffles_each_round_only_while_it_goes_on_or_loops() {
    use SectionLoop::*;
    assert_eq!(walk(Once, false, true, 20), walk(Once, false, false, 20));
    for (loop_mode, auto_advance, rounds) in [(Once, true, 1), (Count(3), false, 3)] {
        let walked = walk(loop_mode, auto_advance, true, 20);
        assert_eq!(walked, walk(loop_mode, auto_advance, true, 20), "seeded");
        assert_eq!(walked.len(), 2 + 4 * rounds, "{loop_mode:?}");
        assert_eq!([&walked[0], &walked[walked.len() - 1]], ["Intro", "Out"]);
        let orders: Vec<_> = walked[1..walked.len() - 1].chunks(4).collect();
        for order in &orders {
            let mut sorted = order.to_vec();
            sorted.sort();
            assert_eq!(sorted, ["A", "B", "C", "D"], "each step once a round");
        }
        assert!(orders.iter().any(|order| *order != ["A", "B", "C", "D"]));
    }
}
