use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lantern_resource::{Kind, Location};

use super::*;
use crate::plan::tests::edit_run::{
    edit_run, end, first_named, resource, resource_with_every_field, served_plan,
};
use crate::{Action, Carry, Ending, Flow, Layout, Meets, Picture, Place, Repeat, Step, StepSound};
use lantern_showman::Playback;

/// 2026-12-09 10:30:00 UTC.
const START: u64 = 1_796_812_200;

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(START + secs)
}

/// A plan of a song, a note and a reading, and their ids.
fn plan() -> (Plan, [StepId; 3]) {
    let mut plan = Plan::new("Sunday");
    let song = plan.insert(
        0,
        "Song",
        Action::Show {
            resource: resource("song"),
        },
    );
    let note = plan.insert(1, "Welcome", Action::Note);
    let reading = plan.insert(
        2,
        "Reading",
        Action::Show {
            resource: resource("reading"),
        },
    );
    (plan, [song, note, reading])
}

fn show() -> (Show, [StepId; 3]) {
    let (plan, ids) = plan();
    let show = Show::new(at(0), Some(PlanRef::new(Some("sunday.json".into()), plan))).unwrap();
    (show, ids)
}

fn took(title: &str, step: Option<StepId>, from: Origin, frame: usize) -> EventKind {
    EventKind::Took {
        resource: resource(title),
        step,
        from,
        frame,
    }
}

fn frame(n: usize) -> EventKind {
    EventKind::Moved {
        to: Position::Frame(n),
    }
}

#[test]
fn an_id_is_the_start_in_utc_and_sorts_by_it() {
    let id = ShowId::from_time(at(0) + Duration::from_millis(123));
    assert_eq!(id.as_str(), "20261209-103000-123");
    assert_eq!(ShowId::parse(id.as_str()), Some(id.clone()));
    assert!(ShowId::from_time(at(1)) > id);
    assert!(ShowId::from_time(at(86_400 * 400)) > ShowId::from_time(at(86_399)));
    assert_eq!(
        ShowId::from_time(UNIX_EPOCH - Duration::from_secs(5)).as_str(),
        "19700101-000000-000"
    );
    assert_eq!(
        ShowId::from_time(UNIX_EPOCH + Duration::from_secs(951_782_400)).as_str(),
        "20000229-000000-000"
    );
    for bad in [
        "",
        "../../etc/passwd",
        "20261209-103000-12",
        "2026120a-103000-123",
        "20261209_103000_123",
    ] {
        assert_eq!(ShowId::parse(bad), None, "{bad}");
    }
}

#[test]
fn the_place_follows_takes_frames_and_steps() {
    let (mut show, [song, note, _]) = show();
    assert_eq!(show.place(), &Spot::default());
    show.record(at(1), took("song", Some(song), Origin::Plan, 0))
        .unwrap();
    show.record(at(2), frame(3)).unwrap();
    let place = show.place();
    assert_eq!(place.step, Some(song));
    assert_eq!(place.frame, 3);
    assert_eq!(place.resource.as_ref().unwrap().title, "song");
    // A note moves the place on the plan and leaves the stage alone.
    show.record(at(3), EventKind::Reached { step: note })
        .unwrap();
    assert_eq!(show.place().step, Some(note));
    assert_eq!(show.place().frame, 3);
    assert_eq!(show.place().resource.as_ref().unwrap().title, "song");
    show.record(at(4), EventKind::Black { on: true }).unwrap();
    assert!(show.is_black());
    show.record(at(5), EventKind::Cleared).unwrap();
    assert_eq!(show.place().step, Some(note));
    assert_eq!(show.place().resource, None);
    assert_eq!(show.place().frame, 0);
    assert!(show.is_black());
}

#[test]
fn the_return_point_is_the_last_place_on_the_plan_before_the_latest_detour() {
    let (mut show, [song, _, reading]) = show();
    // A detour before anything on the plan leaves nothing to come back to.
    show.record(at(1), took("notice", None, Origin::Shelf, 0))
        .unwrap();
    assert_eq!(show.return_point(), None);
    show.record(at(2), took("song", Some(song), Origin::Plan, 0))
        .unwrap();
    show.record(at(3), frame(2)).unwrap();
    // Off the plan, with frames of its own.
    show.record(at(4), took("psalm", None, Origin::Search, 0))
        .unwrap();
    show.record(at(5), frame(5)).unwrap();
    // A second detour keeps the place on the plan, not the first detour.
    show.record(at(6), took("earlier", None, Origin::History, 1))
        .unwrap();
    let back = show.return_point().unwrap();
    assert_eq!((back.step, back.frame), (Some(song), 2));
    assert_eq!(back.resource.as_ref().unwrap().title, "song");
    assert!(!show.place().on_plan());
    assert_eq!(show.place().frame, 1);

    show.record(at(7), EventKind::BackToPlan).unwrap();
    assert_eq!(show.place().step, Some(song));
    assert_eq!(show.place().frame, 2);
    assert_eq!(show.place().from, Some(Origin::Plan));
    // Back on the plan, there is nowhere to go back to.
    assert_eq!(show.return_point(), None);
    show.record(at(7), frame(5)).unwrap();
    show.record(at(7), EventKind::BackToPlan).unwrap();
    assert_eq!(show.place().frame, 5);

    // Go on, then off again: the new detour leaves from the new place.
    show.record(at(8), took("reading", Some(reading), Origin::Plan, 0))
        .unwrap();
    show.record(at(9), frame(4)).unwrap();
    show.record(at(10), took("verse", None, Origin::Search, 0))
        .unwrap();
    let back = show.return_point().unwrap();
    assert_eq!((back.step, back.frame), (Some(reading), 4));
}

#[test]
fn going_on_along_the_plan_ends_the_detour() {
    let (mut show, [song, note, reading]) = show();
    show.record(at(1), took("song", Some(song), Origin::Plan, 0))
        .unwrap();
    show.record(at(2), frame(2)).unwrap();
    show.record(at(3), took("aside", None, Origin::Search, 0))
        .unwrap();
    // Taking the next step of the plan rejoins it: going "back" later
    // must not jump to the song.
    show.record(at(4), took("reading", Some(reading), Origin::Plan, 0))
        .unwrap();
    show.record(at(5), frame(6)).unwrap();
    assert_eq!(show.return_point(), None);
    show.record(at(6), EventKind::BackToPlan).unwrap();
    assert_eq!((show.place().step, show.place().frame), (Some(reading), 6));
    // So does reaching a step.
    show.record(at(7), took("aside", None, Origin::Search, 0))
        .unwrap();
    show.record(at(8), EventKind::Reached { step: note })
        .unwrap();
    assert_eq!(show.return_point(), None);
}

#[test]
fn before_each_take_what_was_on_is_held_to_put_back() {
    let (mut show, [song, _, reading]) = show();
    assert_eq!(show.before_last_take(), None, "nothing taken yet");
    show.record(at(1), took("song", Some(song), Origin::Plan, 0))
        .unwrap();
    let before = show.before_last_take().unwrap();
    assert_eq!((before.step, &before.resource), (None, &None));
    show.record(at(2), frame(2)).unwrap();
    show.record(at(3), took("aside", None, Origin::Search, 0))
        .unwrap();
    let before = show.before_last_take().unwrap();
    assert_eq!((before.step, before.frame), (Some(song), 2));
    assert_eq!(before.resource, Some(resource("song")));
    // A detour from a detour holds the first detour, the way back the plan.
    show.record(at(4), took("video", None, Origin::Search, 0))
        .unwrap();
    show.record(at(10), took("verse", None, Origin::Search, 0))
        .unwrap();
    let before = show.before_last_take().unwrap();
    assert_eq!(before.resource, Some(resource("video")));
    assert_eq!(before.media_at(at(999)), Some(Duration::from_secs(6)));
    assert_eq!(
        before.playback(),
        Some(Playback::Playing),
        "held, not paused"
    );
    assert_eq!(show.return_point().unwrap().step, Some(song));
    // A take moves it, frames and steps reached don't.
    show.record(at(11), frame(3)).unwrap();
    show.record(at(12), EventKind::Reached { step: reading })
        .unwrap();
    assert_eq!(
        show.before_last_take().unwrap().resource,
        Some(resource("video"))
    );
    // An emptied stage has nothing before it to put back.
    show.record(at(13), EventKind::Cleared).unwrap();
    assert_eq!(show.before_last_take(), None);
}

#[test]
fn a_timeline_plays_as_it_goes_on_and_holds_at_its_end() {
    let (mut show, [song, ..]) = show();
    show.record(at(10), took("video", Some(song), Origin::Plan, 0))
        .unwrap();
    assert_eq!(show.place().playback(), Some(Playback::Playing));
    assert_eq!(show.place().media_at(at(15)), Some(Duration::from_secs(5)));
    // Paused, a seek doesn't start it.
    let seek = |secs| EventKind::Moved {
        to: Position::Media(Duration::from_secs(secs)),
    };
    show.record(at(12), EventKind::Paused).unwrap();
    show.record(at(13), seek(30)).unwrap();
    assert_eq!(show.place().media_at(at(70)), Some(Duration::from_secs(30)));
    show.record(at(20), EventKind::Played).unwrap();
    show.record(at(50), EventKind::Finished).unwrap();
    assert_eq!(show.place().playback(), Some(Playback::Ended));
    assert_eq!(
        show.place().media_at(at(999)),
        Some(Duration::from_secs(60))
    );
    // Played again, it starts over.
    show.record(at(100), EventKind::Played).unwrap();
    assert_eq!(show.place().media_at(at(104)), Some(Duration::from_secs(4)));
    show.record(at(110), EventKind::Finished).unwrap();
    // Paused at its end, it stays at its end, and plays from the start.
    show.record(at(111), EventKind::Paused).unwrap();
    assert_eq!(show.place().playback(), Some(Playback::Ended));
    show.record(at(112), EventKind::Played).unwrap();
    assert_eq!(show.place().media_at(at(114)), Some(Duration::from_secs(2)));
    show.record(at(115), EventKind::Finished).unwrap();
    // A seek after the end leaves it paused there.
    show.record(at(120), seek(7)).unwrap();
    assert_eq!(show.place().playback(), Some(Playback::Paused));
    assert_eq!(show.place().media_at(at(999)), Some(Duration::from_secs(7)));
    // A still has no timeline to pause.
    show.record(at(130), took("image", Some(song), Origin::Plan, 0))
        .unwrap();
    show.record(at(131), EventKind::Paused).unwrap();
    show.record(at(132), EventKind::Played).unwrap();
    assert_eq!(show.place().timeline, None);
    assert_eq!(show.place().media_at(at(999)), None);
}

#[test]
fn a_timeline_the_stage_reports_sets_its_length_or_makes_one() {
    let (mut show, [song, ..]) = show();
    let length = |secs| EventKind::Timeline {
        duration: Some(Duration::from_secs(secs)),
    };
    // Nothing on stage, nothing to report on or seek.
    show.record(at(0), length(5)).unwrap();
    show.record(
        at(0),
        EventKind::Moved {
            to: Position::Media(Duration::from_secs(3)),
        },
    )
    .unwrap();
    assert_eq!(show.place().timeline, None);

    show.record(at(10), took("video", Some(song), Origin::Plan, 0))
        .unwrap();
    show.record(at(11), length(30)).unwrap();
    // It stops at its length, and ends there.
    assert_eq!(
        show.place().media_at(at(100)),
        Some(Duration::from_secs(30))
    );
    show.record(at(41), EventKind::Finished).unwrap();
    assert_eq!(
        show.place().media_at(at(100)),
        Some(Duration::from_secs(30))
    );
    show.record(
        at(42),
        EventKind::Moved {
            to: Position::Media(Duration::from_secs(99)),
        },
    )
    .unwrap();
    assert_eq!(
        show.place().media_at(at(100)),
        Some(Duration::from_secs(30))
    );
    assert_eq!(show.place().playback(), Some(Playback::Paused));

    // Something guessed as a still that turns out to play: paused at the
    // start, as the stage makes it.
    show.record(at(50), took("image", Some(song), Origin::Plan, 0))
        .unwrap();
    show.record(at(51), EventKind::Timeline { duration: None })
        .unwrap();
    assert_eq!(show.place().playback(), Some(Playback::Paused));
    show.record(at(52), EventKind::Played).unwrap();
    assert_eq!(show.place().media_at(at(55)), Some(Duration::from_secs(3)));

    // Inline text never plays, whatever is reported.
    let mut words = resource("words");
    words.location = Location::Inline("Amen".into());
    show.record(
        at(60),
        EventKind::Took {
            resource: words,
            step: Some(song),
            from: Origin::Plan,
            frame: 0,
        },
    )
    .unwrap();
    show.record(at(61), length(9)).unwrap();
    show.record(at(62), EventKind::Played).unwrap();
    assert_eq!(show.place().timeline, None);
}

#[test]
fn a_live_slot_filled_from_a_search_is_on_the_plan() {
    let (plan, _) = plan();
    let mut plan = plan;
    let slot = plan.insert(
        3,
        "Live",
        Action::Live {
            hint: None,
            shown: vec![],
        },
    );
    let mut show = Show::new(at(0), Some(PlanRef::new(None, plan))).unwrap();
    show.record(at(1), took("found", Some(slot), Origin::Search, 0))
        .unwrap();
    show.record(at(2), took("aside", None, Origin::Search, 0))
        .unwrap();
    assert_eq!(show.return_point().unwrap().step, Some(slot));
    // Nothing a service did is written into its plan.
    assert_eq!(show.plan(), Some(&show.plan_ref().unwrap().plan));
}

#[test]
fn media_runs_on_the_clock_and_holds_still_off_the_plan() {
    let (mut show, [song, _, _]) = show();
    show.record(at(10), took("video", Some(song), Origin::Plan, 0))
        .unwrap();
    assert_eq!(show.place().media_at(at(20)), Some(Duration::from_secs(10)));
    show.record(at(10), EventKind::Played).unwrap();
    assert_eq!(show.place().media_at(at(25)), Some(Duration::from_secs(15)));
    show.record(
        at(30),
        EventKind::Moved {
            to: Position::Media(Duration::from_secs(100)),
        },
    )
    .unwrap();
    assert_eq!(
        show.place().media_at(at(35)),
        Some(Duration::from_secs(105))
    );
    // A detour 10 s later holds the video at 110 s.
    show.record(at(40), took("notice", None, Origin::Shelf, 0))
        .unwrap();
    let back = show.return_point().unwrap();
    assert_eq!(back.media_at(at(500)), Some(Duration::from_secs(110)));
    assert_eq!(back.playback(), Some(Playback::Playing));
    // Back a minute later, it plays on from 110 s.
    show.record(at(100), EventKind::BackToPlan).unwrap();
    assert_eq!(
        show.place().media_at(at(105)),
        Some(Duration::from_secs(115))
    );

    show.record(at(110), EventKind::Paused).unwrap();
    assert_eq!(show.place().playback(), Some(Playback::Paused));
    assert_eq!(
        show.place().media_at(at(999)),
        Some(Duration::from_secs(120))
    );
    show.record(at(120), took("notice", None, Origin::Shelf, 0))
        .unwrap();
    show.record(at(200), EventKind::BackToPlan).unwrap();
    // Paused it stays paused where it was.
    assert_eq!(show.place().playback(), Some(Playback::Paused));
    assert_eq!(
        show.place().media_at(at(999)),
        Some(Duration::from_secs(120))
    );
    // A point set while paused stays put.
    show.record(
        at(210),
        EventKind::Moved {
            to: Position::Media(Duration::from_secs(5)),
        },
    )
    .unwrap();
    assert_eq!(show.place().media_at(at(999)), Some(Duration::from_secs(5)));
    show.record(at(220), EventKind::Played).unwrap();
    assert_eq!(show.place().media_at(at(221)), Some(Duration::from_secs(6)));
}

#[test]
fn edits_change_the_service_copy_only_and_refused_ones_are_not_kept() {
    let (mut show, [song, note, _]) = show();
    let snapshot = show.plan_ref().unwrap().plan.clone();
    let rename = PlanCommand::RenameStep {
        id: song,
        label: "Opening song".into(),
    };
    let event = show.edit(at(1), rename.clone()).unwrap();
    let EventKind::Edited { command, plan } = &event.kind else {
        panic!("{event:?}")
    };
    assert_eq!(*command, rename, "the command is kept, to name the edit");
    assert_eq!(plan.get(song).unwrap().label, "Opening song");
    show.edit(
        at(2),
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Offering", Action::Note)],
            at: Place {
                index: 1,
                section: None,
            },
        },
    )
    .unwrap();
    show.edit(at(3), PlanCommand::RemoveSteps { ids: vec![note] })
        .unwrap();
    let copy = show.plan().unwrap();
    let labels: Vec<&str> = copy.steps().iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["Opening song", "Offering", "Reading"]);
    assert_eq!(show.plan_ref().unwrap().plan, snapshot);
    assert_eq!(show.plan_ref().unwrap().title(), "Sunday");

    let before = show.events().len();
    let gone = PlanCommand::RenameStep {
        id: note,
        label: "gone".into(),
    };
    let refused = show.edit(at(4), gone.clone());
    assert!(matches!(refused, Err(Refused::Edit(_))), "{refused:?}");
    // An edit made by hand is never recorded as an event, whatever plan
    // it comes with: only `edit` works out the plan.
    let mut other = show.plan().unwrap().clone();
    other.title = "Not what a rename makes".into();
    let refused = show.record(
        at(5),
        EventKind::Edited {
            command: rename,
            plan: Box::new(other),
        },
    );
    assert_eq!(refused.unwrap_err(), Refused::EditByHand);
    assert_eq!(show.events().len(), before);
    // Once the show has ended, that is why, whatever the command.
    show.record(at(6), EventKind::Ended).unwrap();
    assert_eq!(show.edit(at(7), gone).unwrap_err(), Refused::Ended);

    let mut bare = Show::new(at(0), None).unwrap();
    let refused = bare.edit(at(1), PlanCommand::SetTitle { title: "x".into() });
    assert_eq!(refused.unwrap_err(), Refused::NoPlan);
    assert!(bare.events().is_empty());
}

#[test]
fn reading_a_show_back_takes_each_edits_plan_and_runs_no_command() {
    let (mut show, [song, ..]) = show();
    show.edit(
        at(1),
        PlanCommand::RenameStep {
            id: song,
            label: "Opening song".into(),
        },
    )
    .unwrap();
    // An edit as a log written under other plan rules could hold it: a
    // command this version refuses, and a plan it would not make.
    let mut then = show.plan().unwrap().clone();
    then.title = "Made by older rules".into();
    let line = serde_json::to_vec(&ShowEvent {
        at: at(2),
        kind: EventKind::Edited {
            command: PlanCommand::RenameStep {
                id: StepId(999),
                label: "gone".into(),
            },
            plan: Box::new(then.clone()),
        },
    })
    .unwrap();
    let mut bytes = show.to_jsonl().unwrap();
    bytes.extend(line);
    bytes.push(b'\n');
    let (read, report) = Show::from_jsonl(&bytes).unwrap();
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(read.events().len(), 2);
    assert_eq!(read.plan(), Some(&then));
    assert_eq!(read.plan_ref(), show.plan_ref(), "the start is kept");

    // A show that runs no plan takes no edit, whatever plan it holds.
    let log = show.to_jsonl().unwrap();
    let events = log.iter().position(|b| *b == b'\n').unwrap() + 1;
    let mut bytes = Show::new(at(0), None).unwrap().to_jsonl().unwrap();
    bytes.extend(&log[events..]);
    let (read, report) = Show::from_jsonl(&bytes).unwrap();
    assert_eq!(report.bad.len(), 1, "{report:?}");
    assert!(report.bad[0].why.contains("no plan"), "{report:?}");
    assert!(read.events().is_empty());
    assert_eq!(read.plan(), None);
}

#[test]
fn each_step_is_entered_when_first_reached() {
    let (mut show, [song, note, reading]) = show();
    show.record(at(5), took("song", Some(song), Origin::Plan, 0))
        .unwrap();
    show.record(at(6), took("aside", None, Origin::Search, 0))
        .unwrap();
    show.record(at(7), EventKind::BackToPlan).unwrap();
    show.record(at(8), EventKind::Reached { step: note })
        .unwrap();
    show.record(at(9), took("song", Some(song), Origin::Plan, 0))
        .unwrap();
    show.record(at(12), took("reading", Some(reading), Origin::Plan, 0))
        .unwrap();
    assert_eq!(show.entered(song), Some(at(5)));
    assert_eq!(show.entered(note), Some(at(8)));
    assert_eq!(show.entered(reading), Some(at(12)));
    assert_eq!(
        show.reached(),
        [(song, at(5)), (note, at(8)), (reading, at(12))]
    );
    let titles: Vec<(&str, Origin)> = show
        .takes()
        .map(|take| (take.resource.title.as_str(), take.from))
        .collect();
    assert_eq!(
        titles,
        [
            ("song", Origin::Plan),
            ("aside", Origin::Search),
            ("song", Origin::Plan),
            ("reading", Origin::Plan)
        ]
    );
}

#[test]
fn an_ended_show_takes_nothing_more_and_its_clock_stops() {
    let (mut show, [song, _, _]) = show();
    assert_eq!(show.elapsed(at(90)), Duration::from_secs(90));
    assert_eq!(show.elapsed(at(0) - Duration::from_secs(9)), Duration::ZERO);
    show.record(at(60), took("song", Some(song), Origin::Plan, 0))
        .unwrap();
    show.record(at(3600), EventKind::Ended).unwrap();
    assert!(show.is_ended());
    assert_eq!(show.ended(), Some(at(3600)));
    assert_eq!(show.elapsed(at(9000)), Duration::from_secs(3600));
    assert_eq!(
        show.record(at(3601), EventKind::Cleared).unwrap_err(),
        Refused::Ended
    );
    assert_eq!(show.events().len(), 2);
    // But for the answer to its changes.
    show.record(at(3602), EventKind::LetGo).unwrap();
    assert_eq!(show.events().len(), 3);
    assert_eq!(show.ended(), Some(at(3600)), "still ended then");
}

#[test]
fn an_ended_show_waits_for_an_answer_while_its_changes_are_not_kept_or_let_go() {
    let (mut kept, ids) = show();
    let [move_note, set_target] = some_edits(ids);
    // Changes, but not ended: nothing to ask yet.
    kept.edit(at(1), move_note).unwrap();
    assert!(kept.has_unanswered_changes());
    assert!(!kept.waits_for_answer());
    // Kept during the show: those changes are answered.
    kept.record(
        at(2),
        EventKind::Kept {
            into: "sunday.json".into(),
        },
    )
    .unwrap();
    assert_eq!(kept.kept_into(), Some(Path::new("sunday.json")));
    assert_eq!(kept.settled(), kept.plan());
    assert!(!kept.has_unanswered_changes());
    // An edit after it is a change again, asked about at the end.
    kept.edit(at(3), set_target).unwrap();
    kept.record(at(4), EventKind::Ended).unwrap();
    assert!(kept.waits_for_answer());
    kept.record(at(5), EventKind::LetGo).unwrap();
    assert!(!kept.waits_for_answer());
    assert_eq!(
        kept.kept_into(),
        Some(Path::new("sunday.json")),
        "kept stays"
    );

    // An edit undone leaves the copy as it started: nothing to ask.
    let (mut show, [_, note, _]) = show();
    let rename = |label: &str| PlanCommand::RenameStep {
        id: note,
        label: label.into(),
    };
    show.edit(at(1), rename("Hello")).unwrap();
    show.edit(at(2), rename("Welcome")).unwrap();
    show.record(at(3), EventKind::Ended).unwrap();
    assert!(!show.waits_for_answer());

    // A show with no plan has nothing to answer.
    let mut bare = Show::new(at(0), None).unwrap();
    assert_eq!(
        bare.record(at(1), EventKind::LetGo).unwrap_err(),
        Refused::NoPlan
    );
    bare.record(at(2), EventKind::Ended).unwrap();
    assert!(!bare.waits_for_answer());
}

#[test]
fn the_shows_waiting_are_read_from_their_files_and_answered_there() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    assert_eq!(store.waiting().unwrap().len(), 0);
    let (plan, ids) = plan();
    let [move_note, _] = some_edits(ids);
    let start = |secs: u64| Show::new(at(secs), Some(PlanRef::new(None, plan.clone()))).unwrap();
    // Ended with a change, twice; ended with none; changed, still running.
    let mut ids = Vec::new();
    for (secs, edit, end) in [(0, true, true), (100, false, true), (200, true, true)] {
        let mut recording = store.create(start(secs)).unwrap();
        if edit {
            recording.edit(at(secs + 1), move_note.clone()).unwrap();
        }
        if end {
            recording.record(at(secs + 2), EventKind::Ended).unwrap();
        }
        ids.push(recording.show().id().clone());
    }
    let mut running = store.create(start(300)).unwrap();
    running.edit(at(301), move_note.clone()).unwrap();
    let waiting = |store: &ShowStore| -> Vec<ShowId> {
        store
            .waiting()
            .unwrap()
            .iter()
            .map(|show| show.id().clone())
            .collect()
    };
    assert_eq!(
        waiting(&store),
        [ids[2].clone(), ids[0].clone()],
        "newest first"
    );

    // The answer goes at the end of the show's file: read again, it holds.
    let answered = store
        .answer(&ids[2], at(400), Answer::Kept("sunday.json".into()))
        .unwrap();
    assert!(!answered.waits_for_answer());
    assert_eq!(answered.kept_into(), Some(Path::new("sunday.json")));
    assert_eq!(waiting(&store), [ids[0].clone()]);
    let (read, report) = store.open(&ids[2]).unwrap();
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(
        read.events().last().unwrap().kind,
        EventKind::Kept {
            into: "sunday.json".into()
        }
    );
    store.answer(&ids[0], at(401), Answer::LetGo).unwrap();
    assert_eq!(waiting(&store), []);
    // One being recorded is answered by its recording.
    assert!(matches!(
        store.answer(running.show().id(), at(402), Answer::LetGo),
        Err(ShowError::Busy(_))
    ));
}

/// Every kind of event, as a show might have them.
fn every_kind([song, note, reading]: [StepId; 3]) -> Vec<EventKind> {
    vec![
        took("song", Some(song), Origin::Plan, 0),
        frame(1),
        EventKind::Reached { step: note },
        took("aside", None, Origin::Search, 2),
        EventKind::Timeline {
            duration: Some(Duration::from_millis(90_500)),
        },
        EventKind::Moved {
            to: Position::Media(Duration::from_millis(1500)),
        },
        EventKind::Played,
        EventKind::Finished,
        EventKind::Played,
        EventKind::Paused,
        EventKind::Black { on: true },
        EventKind::Black { on: false },
        EventKind::Cleared,
        EventKind::BackToPlan,
        took("reading", Some(reading), Origin::History, 0),
        // Cleared on the plan, the place stays to come back to.
        EventKind::Cleared,
        took("notice", None, Origin::Shelf, 0),
        // Reaching a step ends the detour.
        EventKind::Reached { step: song },
        // A video goes on playing, and its length comes after.
        took("video", Some(reading), Origin::Plan, 0),
        EventKind::Timeline {
            duration: Some(Duration::from_secs(60)),
        },
        // A detour while it plays holds it; a detour from that detour
        // keeps the same place to come back to.
        took("aside", None, Origin::Search, 0),
        took("kept", None, Origin::Shelf, 0),
        // Back, it plays on from where it was held; the event after reads
        // its clock.
        EventKind::BackToPlan,
        EventKind::Black { on: true },
        EventKind::Finished,
        // Ended, a pause changes nothing and a seek pauses it there.
        EventKind::Paused,
        EventKind::Moved {
            to: Position::Media(Duration::from_secs(10)),
        },
        EventKind::Timeline { duration: None },
        EventKind::Black { on: false },
        // A sound plays too, and stops at its length.
        took("audio", None, Origin::Search, 0),
        EventKind::Timeline {
            duration: Some(Duration::from_millis(1500)),
        },
        EventKind::Black { on: true },
        // Paused, a seek past the length stops at it, and a shorter length
        // pulls the playhead back to its end; a longer length after each
        // shows where it was left. (The fold brings the playhead up to each
        // event within the length it had, so these clamp twice over.)
        EventKind::Paused,
        EventKind::Moved {
            to: Position::Media(Duration::from_secs(99)),
        },
        EventKind::Timeline {
            duration: Some(Duration::from_secs(60)),
        },
        EventKind::Timeline {
            duration: Some(Duration::from_millis(500)),
        },
        EventKind::Timeline {
            duration: Some(Duration::from_secs(60)),
        },
        EventKind::Black { on: false },
        // Taking a step of the plan in a detour ends it.
        took("song", Some(song), Origin::Plan, 0),
        // Inline text is slides: it never plays, whatever is reported.
        took("text", None, Origin::Shelf, 0),
        EventKind::Timeline {
            duration: Some(Duration::from_secs(60)),
        },
        EventKind::Played,
        frame(1),
        // Every other kind of thing, and a file on this machine.
        took("file", None, Origin::Shelf, 0),
        took("document", None, Origin::Search, 2),
        took("presentation", None, Origin::History, 1),
        took("web", None, Origin::Search, 0),
        took("other", None, Origin::Search, 0),
    ]
}

/// Edits, after [`every_kind`]: the note carried to the start, and the
/// target set.
fn some_edits([_, note, _]: [StepId; 3]) -> [PlanCommand; 2] {
    [
        PlanCommand::MoveSteps {
            ids: vec![note],
            to: Place {
                index: 0,
                section: None,
            },
            how: Carry::CutLoose,
        },
        PlanCommand::SetTarget {
            target: Some(Duration::from_millis(5_400_250)),
        },
    ]
}

fn assert_same(a: &Show, b: &Show) {
    assert_eq!(a.id(), b.id());
    assert_eq!(a.started(), b.started());
    assert_eq!(a.plan_ref(), b.plan_ref());
    assert_eq!(a.events(), b.events());
    assert_eq!(a.plan(), b.plan());
    assert_eq!(a.place(), b.place());
    assert_eq!(a.return_point(), b.return_point());
    assert_eq!(a.reached(), b.reached());
    assert_eq!(a.is_black(), b.is_black());
    assert_eq!(a.ended(), b.ended());
}

/// When the `n`th event of a test happens: a little after `n` seconds, in
/// microseconds, which every platform's clock holds (Windows' counts in
/// 100 ns ticks).
fn nth(n: usize) -> SystemTime {
    at(n as u64) + Duration::from_micros(7)
}

#[test]
fn a_show_round_trips_through_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    let (show, ids) = show();
    let id = show.id().clone();
    let mut recording = store.create(show).unwrap();
    assert_eq!(recording.path(), Some(store.path_of(&id).as_path()));
    let kinds = every_kind(ids);
    for (n, kind) in kinds.iter().cloned().enumerate() {
        recording.record(nth(n), kind).unwrap();
    }
    for (n, command) in some_edits(ids).into_iter().enumerate() {
        recording.edit(nth(kinds.len() + n), command).unwrap();
    }
    let (read, report) = store.open(&id).unwrap();
    assert!(report.is_clean(), "{report:?}");
    assert_same(recording.show(), &read);
    let text = std::fs::read_to_string(recording.path().unwrap()).unwrap();
    assert_eq!(text.lines().count(), 1 + read.events().len());
    assert!(text.starts_with("{\"lantern_show\":1,"), "{text}");
    assert!(
        matches!(store.create(read.clone()), Err(ShowError::Busy(busy)) if busy == id),
        "a second recording of one show"
    );
    drop(recording);
    assert!(
        matches!(store.create(read), Err(ShowError::Exists(exists)) if exists == id),
        "a second file for one show"
    );
}

#[test]
fn a_show_in_memory_is_the_show_its_file_reads_back_as() {
    let (plan, [song, ..]) = plan();
    let mut plan = plan;
    plan.target = Some(Duration::from_millis(5_400_250));
    let mut show = Show::new(at(0), Some(PlanRef::new(None, plan))).unwrap();
    let mut step = show.plan().unwrap().get(song).unwrap().clone();
    step.estimate = Some(Duration::from_millis(1500));
    show.edit(
        nth(0),
        PlanCommand::ReplaceStep {
            step: Box::new(step),
        },
    )
    .unwrap();
    show.edit(
        nth(1),
        PlanCommand::SetTarget {
            target: Some(Duration::from_millis(90_500)),
        },
    )
    .unwrap();
    for (n, kind) in [
        took("video", Some(song), Origin::Plan, 0),
        EventKind::Paused,
        EventKind::Moved {
            to: Position::Media(Duration::from_nanos(1_500_000_001)),
        },
    ]
    .into_iter()
    .enumerate()
    {
        show.record(nth(n + 2), kind).unwrap();
    }
    let (read, report) = Show::from_jsonl(&show.to_jsonl().unwrap()).unwrap();
    assert!(report.is_clean(), "{report:?}");
    assert_same(&show, &read);
    assert_eq!(show.plan().unwrap().target, Some(Duration::from_secs(90)));
    assert_eq!(
        show.place().timeline.map(|timeline| timeline.position),
        Some(Duration::from_millis(1500)),
        "kept to the millisecond, as written"
    );
}

#[test]
fn what_cant_be_written_is_not_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path());
    let (show, [song, ..]) = show();
    let mut recording = store.create(show).unwrap();
    recording
        .record(at(1), took("song", Some(song), Origin::Plan, 0))
        .unwrap();
    let before = std::fs::read(recording.path().unwrap()).unwrap();
    let refused = recording.record(UNIX_EPOCH - Duration::from_secs(1), EventKind::Cleared);
    assert!(
        matches!(refused, Err(ShowError::Refused(Refused::Unwritable(_)))),
        "{refused:?}"
    );
    let edited = recording.edit(at(2), PlanCommand::SetTitle { title: "x".into() });
    assert!(edited.is_ok());
    let refused = recording.edit(
        at(3),
        PlanCommand::RenameStep {
            id: StepId(999),
            label: "gone".into(),
        },
    );
    assert!(
        matches!(refused, Err(ShowError::Refused(Refused::Edit(_)))),
        "{refused:?}"
    );
    assert_eq!(recording.show().events().len(), 2);
    assert_eq!(
        recording.show().place().resource.as_ref().unwrap().title,
        "song"
    );
    let after = std::fs::read(recording.path().unwrap()).unwrap();
    assert!(after.starts_with(&before) && after.len() > before.len());
    let (read, report) = store.open(recording.show().id()).unwrap();
    assert!(report.is_clean());
    assert_same(recording.show(), &read);
}

#[test]
fn a_last_line_cut_off_is_cut_away_and_one_missing_only_its_newline_is_kept() {
    for whole in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let store = ShowStore::new(dir.path());
        let (mut show, [song, ..]) = show();
        let id = show.id().clone();
        for kind in [took("song", Some(song), Origin::Plan, 0), frame(2)] {
            show.record(at(1), kind).unwrap();
        }
        // A crash in the next line: halfway through it, or after all of
        // it but its newline.
        let next = ShowEvent {
            at: at(2),
            kind: took("psalm", None, Origin::Search, 0),
        };
        let line = serde_json::to_vec(&next).unwrap();
        let written = if whole { line.len() } else { line.len() / 2 };
        let mut bytes = show.to_jsonl().unwrap();
        bytes.extend(&line[..written]);
        std::fs::write(store.path_of(&id), &bytes).unwrap();
        if whole {
            show.record(next.at, next.kind).unwrap();
        }

        let (read, report) = store.open(&id).unwrap();
        assert_eq!(report.torn, !whole, "whole: {whole}");
        assert!(report.bad.is_empty());
        assert_same(&show, &read);

        let (mut resumed, report) = store.resume(&id).unwrap();
        assert_eq!(report.torn, !whole, "whole: {whole}");
        assert_same(&show, resumed.show());
        assert!(matches!(store.resume(&id), Err(ShowError::Busy(_))));
        resumed.record(at(3), EventKind::Ended).unwrap();
        show.record(at(3), EventKind::Ended).unwrap();
        let (read, report) = store.open(&id).unwrap();
        assert!(report.is_clean(), "whole: {whole}: {report:?}");
        assert_same(&show, &read);
        drop(resumed);
        assert!(store.resume(&id).is_ok());
    }
}

#[test]
fn garbled_and_refused_lines_are_reported_and_the_rest_kept() {
    let (mut show, [song, ..]) = show();
    show.record(at(1), took("song", Some(song), Origin::Plan, 0))
        .unwrap();
    show.record(at(2), frame(4)).unwrap();
    let mut bytes = show.to_jsonl().unwrap();
    let mut lines: Vec<Vec<u8>> = bytes.split(|b| *b == b'\n').map(<[u8]>::to_vec).collect();
    lines.pop();
    // Garbage, bytes that aren't UTF-8, a blank line, an unknown event and
    // an edit whose plan doesn't read (in plan format 0, which no plan is
    // in), between the two events.
    let damaged = serde_json::to_string(&ShowEvent {
        at: at(1),
        kind: EventKind::Edited {
            command: PlanCommand::SetTitle { title: "x".into() },
            plan: Box::new(show.plan().unwrap().clone()),
        },
    })
    .unwrap()
    .replacen("\"schema_version\":", "\"schema_version\":0,\"was\":", 1);
    assert!(damaged.contains("\"schema_version\":0,"));
    let refused = damaged.into_bytes();
    let junk = [
        b"{\"at\": nope".to_vec(),
        vec![0xff, 0xfe, b'{'],
        b"   ".to_vec(),
        b"{\"at\":{\"secs_since_epoch\":1,\"nanos_since_epoch\":0},\"type\":\"exploded\"}".to_vec(),
        refused,
    ];
    lines.splice(2..2, junk);
    bytes = lines.join(&b'\n');
    bytes.extend(b"\n[1,2,3]\n");
    let (read, report) = Show::from_jsonl(&bytes).unwrap();
    assert!(!report.torn);
    let bad: Vec<usize> = report.bad.iter().map(|bad| bad.line).collect();
    assert_eq!(bad, [3, 4, 6, 7, 9]);
    assert_same(&show, &read);
}

#[test]
fn a_file_without_a_whole_header_is_not_a_show() {
    let (show, _) = show();
    let header = show.to_jsonl().unwrap();
    for bytes in [
        &b""[..],
        b"\n",
        &header[..header.len() - 2],
        b"{\"id\":\"20261209-103000-000\"}\n",
        b"{\"lantern_show\":\"one\"}\n",
        b"{\"lantern_show\":1,\"id\":\"../../x\",\"started\":{\"secs_since_epoch\":1,\"nanos_since_epoch\":0}}\n",
        b"\xff\xff\n",
    ] {
        assert!(
            matches!(Show::from_jsonl(bytes), Err(ShowError::NotAShow(_))),
            "{:?}",
            String::from_utf8_lossy(bytes)
        );
    }
    let none = b"{\"lantern_show\":0,\"id\":\"20261209-103000-000\",\"started\":{\"secs_since_epoch\":1,\"nanos_since_epoch\":0}}\n";
    assert!(
        matches!(Show::from_jsonl(none), Err(ShowError::NotAShow(_))),
        "no show has format 0"
    );
    let newer = b"{\"lantern_show\":2,\"id\":\"x\"}\n";
    assert!(matches!(
        Show::from_jsonl(newer),
        Err(ShowError::Newer {
            found: Format::Log(2),
            ..
        })
    ));
}

/// `log` with the plan on its line `line` (from 0, the header) in plan
/// format 9999, as a newer version saves one.
fn newer_plan_on(log: &str, line: usize) -> String {
    log.split_inclusive('\n')
        .enumerate()
        .map(|(n, text)| {
            if n == line {
                text.replacen("\"schema_version\":", "\"schema_version\":9999,\"was\":", 1)
            } else {
                text.to_owned()
            }
        })
        .collect()
}

#[test]
fn a_show_a_newer_version_wrote_is_listed_and_no_older_one_is_offered_in_its_place() {
    let (plan, _) = plan();
    let start = |secs: u64| Show::new(at(secs), Some(PlanRef::new(None, plan.clone()))).unwrap();
    // A show started a minute after one cut short: by a version that
    // writes a newer log, or a newer plan in a log of this format, or by
    // this version and then picked up and edited by a newer one; each
    // also as a crash can leave it, its last line without its newline.
    // A newer log whose lines read as an end may not have ended all the
    // same: what its lines mean is for the newer version to say.
    let later = String::from_utf8(start(60).to_jsonl().unwrap()).unwrap();
    let mut ended = start(60);
    ended.record(at(61), EventKind::Ended).unwrap();
    let ended = String::from_utf8(ended.to_jsonl().unwrap()).unwrap();
    let mut edited = start(60);
    edited
        .edit(
            at(61),
            PlanCommand::SetTitle {
                title: "Evening".into(),
            },
        )
        .unwrap();
    let edited = String::from_utf8(edited.to_jsonl().unwrap()).unwrap();
    // Each with what its refusal says is newer: the log's format, or a
    // plan's.
    let logs = [
        (
            later.replacen("{\"lantern_show\":1,", "{\"lantern_show\":2,", 1),
            "the show log is in format 2,",
        ),
        (
            ended.replacen("{\"lantern_show\":1,", "{\"lantern_show\":2,", 1),
            "the show log is in format 2,",
        ),
        (
            newer_plan_on(&later, 0),
            "a plan in the show log is in format 9999,",
        ),
        (
            newer_plan_on(&edited, 1),
            "a plan in the show log is in format 9999,",
        ),
    ];
    let logs = logs
        .iter()
        .flat_map(|(log, says)| [(log.clone(), *says), (log.trim_end().to_owned(), *says)]);
    for (newer, says) in logs {
        let dir = tempfile::tempdir().unwrap();
        let store = ShowStore::new(dir.path());
        let cut_short = store.create(start(0)).unwrap().show().clone();
        let id = ShowId::from_time(at(60));
        std::fs::write(store.path_of(&id), &newer).unwrap();

        let opened = store.open(&id).map(|(show, _)| show.id().clone());
        assert!(matches!(opened, Err(ShowError::Newer { .. })), "{opened:?}");
        let why = opened.unwrap_err().to_string();
        assert!(why.starts_with(says), "{why}");
        let listed: Vec<(ShowId, Listed)> = store
            .list()
            .unwrap()
            .into_iter()
            .map(|entry| (entry.id, entry.read))
            .collect();
        let older = Listed::Show {
            started: at(0),
            title: Some("Sunday".into()),
            ended: None,
        };
        assert_eq!(
            listed,
            [(id, Listed::Newer), (cut_short.id().clone(), older)],
            "{newer}"
        );
        let offered = store
            .latest_unfinished()
            .map(|found| found.map(|(show, _)| show.id().clone()));
        assert!(
            matches!(offered, Err(ShowError::Newer { .. })),
            "not the show cut short before it: {offered:?}"
        );
    }
}

#[test]
fn the_latest_unfinished_show_is_found_past_ended_and_broken_ones() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    assert_eq!(store.list().unwrap(), []);
    assert!(store.latest_unfinished().unwrap().is_none());

    let (plan, _) = plan();
    let start = |secs: u64| Show::new(at(secs), Some(PlanRef::new(None, plan.clone()))).unwrap();
    let crashed = start(0);
    store.create(crashed.clone()).unwrap();
    let mut ended = start(86_400);
    ended.record(at(90_000), EventKind::Ended).unwrap();
    store.create(ended.clone()).unwrap();
    // Still being recorded, and listed all the same.
    let mut recording = store.create(start(2 * 86_400)).unwrap();
    recording
        .record(at(2 * 86_400 + 5), EventKind::Ended)
        .unwrap();
    let latest = recording.show().clone();
    // Newest of all, but not a show; and files that aren't shows' at all.
    let broken = ShowId::from_time(at(3 * 86_400));
    std::fs::write(store.path_of(&broken), b"garbage").unwrap();
    std::fs::write(store.dir().join("notes.jsonl"), b"{}\n").unwrap();
    std::fs::write(store.dir().join("20261209-103000-000.txt"), b"{}\n").unwrap();

    let ids = store.ids().unwrap();
    assert_eq!(
        ids,
        [
            broken,
            latest.id().clone(),
            ended.id().clone(),
            crashed.id().clone()
        ]
    );
    let listed: Vec<(ShowId, bool)> = store
        .list()
        .unwrap()
        .into_iter()
        .map(|entry| {
            (
                entry.id,
                matches!(entry.read, Listed::Show { ended: Some(_), .. }),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (latest.id().clone(), true),
            (ended.id().clone(), true),
            (crashed.id().clone(), false)
        ]
    );
    // Newer still, shows a newer version wrote in a log of this format,
    // that ended: one that ran a plan in a newer format, and one of this
    // version's that a newer version picked up and edited. Whether they
    // ended is read all the same, and they are passed over as ended.
    let mut ran = start(4 * 86_400);
    ran.record(at(4 * 86_400 + 5), EventKind::Ended).unwrap();
    let mut edited = start(5 * 86_400);
    edited
        .edit(
            at(5 * 86_400 + 1),
            PlanCommand::SetTitle {
                title: "Evening".into(),
            },
        )
        .unwrap();
    edited.record(at(5 * 86_400 + 5), EventKind::Ended).unwrap();
    for (newer, line) in [(ran, 0), (edited, 1)] {
        let log = String::from_utf8(newer.to_jsonl().unwrap()).unwrap();
        std::fs::write(store.path_of(newer.id()), newer_plan_on(&log, line)).unwrap();
    }
    let (found, report) = store.latest_unfinished().unwrap().unwrap();
    assert_eq!(found.id(), crashed.id());
    assert!(report.is_clean());
}

#[test]
fn a_file_renamed_to_another_show_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path());
    let (show, _) = show();
    let show = store.create(show).unwrap().show().clone();
    let other = ShowId::from_time(at(7));
    std::fs::rename(store.path_of(show.id()), store.path_of(&other)).unwrap();
    assert!(matches!(store.open(&other), Err(ShowError::NotAShow(_))));
}

#[cfg(unix)]
#[test]
fn a_plan_that_cant_be_written_starts_no_show() {
    use std::os::unix::ffi::OsStrExt;
    let (mut plan, _) = plan();
    plan.folders
        .push(std::ffi::OsStr::from_bytes(b"/church/\xff").into());
    let refused = Show::new(at(0), Some(PlanRef::new(None, plan)));
    assert!(
        matches!(refused, Err(Refused::Unwritable(_))),
        "{refused:?}"
    );
}

#[test]
fn a_show_from_before_1970_starts_in_1970() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path());
    let show = Show::new(UNIX_EPOCH - Duration::from_secs(1), None).unwrap();
    assert_eq!(show.started(), UNIX_EPOCH);
    let id = show.id().clone();
    store.create(show).unwrap();
    assert_eq!(store.open(&id).unwrap().0.started(), UNIX_EPOCH);
}

/// A small deterministic generator, so a failing case can be run again.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

/// A show of `len` random events, some of them edits the plan refuses,
/// which are not kept.
fn random_show(rng: &mut Lcg, len: usize) -> Show {
    let (mut show, ids) = show();
    let mut steps = ids.to_vec();
    for n in 0..len {
        let step = steps[rng.below(steps.len() as u64) as usize];
        let at = at(n as u64 * 3);
        let roll = rng.below(12);
        if roll >= 10 {
            let command = if roll == 10 {
                PlanCommand::InsertSteps {
                    steps: vec![Step::new(format!("added {n}"), Action::Note)],
                    at: Place {
                        index: rng.below(6) as usize,
                        section: None,
                    },
                }
            } else {
                PlanCommand::RemoveSteps { ids: vec![step] }
            };
            if show.edit(at, command).is_ok()
                && let Some(plan) = show.plan()
            {
                steps = plan.steps().iter().map(|s| s.id).collect();
                steps.extend(ids);
            }
            continue;
        }
        let kind = match roll {
            0 | 1 => took("planned", Some(step), Origin::Plan, rng.below(4) as usize),
            2 => took("found", None, Origin::Search, 0),
            3 if rng.below(2) == 0 => EventKind::Cleared,
            3 => took("kept", None, Origin::Shelf, 1),
            4 => frame(rng.below(9) as usize),
            5 => EventKind::Moved {
                to: Position::Media(Duration::from_millis(rng.below(100_000))),
            },
            6 => EventKind::Played,
            7 => EventKind::Paused,
            8 if rng.below(3) == 0 => EventKind::Black {
                on: rng.below(2) == 0,
            },
            8 => EventKind::BackToPlan,
            _ => EventKind::Reached { step },
        };
        show.record(at, kind).ok();
    }
    show
}

#[test]
fn random_shows_read_back_as_they_were() {
    let mut rng = Lcg(7);
    for _ in 0..40 {
        let len = rng.below(60) as usize;
        let show = random_show(&mut rng, len);
        let (read, report) = Show::from_jsonl(&show.to_jsonl().unwrap()).unwrap();
        assert!(report.is_clean(), "{report:?}");
        assert_same(&show, &read);
    }
}

#[test]
fn a_file_cut_off_anywhere_reads_as_a_prefix_of_the_show() {
    let mut rng = Lcg(11);
    let show = random_show(&mut rng, 25);
    let bytes = show.to_jsonl().unwrap();
    let header = bytes.iter().position(|b| *b == b'\n').unwrap() + 1;
    for cut in 0..=bytes.len() {
        match Show::from_jsonl(&bytes[..cut]) {
            // The header is read once all of it is in, with its newline
            // or without.
            Err(ShowError::NotAShow(_)) => assert!(cut + 1 < header, "cut at {cut}"),
            Err(other) => panic!("cut at {cut}: {other}"),
            Ok((read, report)) => {
                assert!(cut + 1 >= header, "cut at {cut}");
                assert!(report.bad.is_empty(), "cut at {cut}: {report:?}");
                // An event is kept once all of its line is in, with its
                // newline or without: only a line cut partway is torn.
                let kept = bytes[header..]
                    .iter()
                    .take(cut + 1 - header)
                    .filter(|b| **b == b'\n')
                    .count();
                assert_eq!(read.events(), &show.events()[..kept], "cut at {cut}");
                let at_an_end = bytes[..cut].ends_with(b"\n") || bytes.get(cut) == Some(&b'\n');
                assert_eq!(report.torn, !at_an_end, "cut at {cut}");
            }
        }
    }
}

/// A show with every kind of event and every kind of edit, as format 1
/// writes it: `v1.jsonl` beside this file holds it. It runs the plan the
/// plan's own [`edit_run`] starts from, which has loops, joins, a drawn
/// order, sections and notes, and its edits are the run's first, up to
/// the steps of every kind a step holds, one with every field set; then
/// a step showing a resource with every field set.
fn golden() -> Show {
    let plan = served_plan();
    let [song, note, reading] = ["Song", "Welcome", "Reading"].map(|row| first_named(&plan, row));
    let mut show = Show::new(at(0), Some(PlanRef::new(Some("sunday.json".into()), plan))).unwrap();
    let n = std::cell::Cell::new(0);
    // The next event, `early` before its turn.
    let next = |early: Duration| {
        n.set(n.get() + 1);
        nth(n.get()) - early
    };
    let record_at = |show: &mut Show, kind: EventKind, early: Duration| {
        show.record(next(early), kind).unwrap();
    };
    let record = |show: &mut Show, kind: EventKind| record_at(show, kind, Duration::ZERO);
    for kind in every_kind([song, note, reading]) {
        record(&mut show, kind);
    }
    // A video of the plan again, seeked while it plays: it plays on.
    record(&mut show, took("video", Some(reading), Origin::Plan, 0));
    record(
        &mut show,
        EventKind::Timeline {
            duration: Some(Duration::from_secs(100)),
        },
    );
    record(
        &mut show,
        EventKind::Moved {
            to: Position::Media(Duration::from_secs(30)),
        },
    );
    // An event stamped before the one before it, as a clock set back
    // would: kept in its place, and the timeline read there has not run.
    record_at(
        &mut show,
        EventKind::Black { on: true },
        Duration::from_secs(5),
    );
    record(&mut show, EventKind::Black { on: false });
    // Ended, a report of its length leaves it ended.
    record(&mut show, EventKind::Finished);
    record(
        &mut show,
        EventKind::Timeline {
            duration: Some(Duration::from_secs(120)),
        },
    );
    // A stream, whose length is never known, finishes where it is.
    record(&mut show, took("video stream", None, Origin::Search, 0));
    record(&mut show, EventKind::Timeline { duration: None });
    record(&mut show, EventKind::Finished);
    // Back, and back again with nowhere to come back to: nothing changes.
    record(&mut show, EventKind::BackToPlan);
    record(&mut show, EventKind::BackToPlan);
    let edit = |show: &mut Show, command: PlanCommand| {
        show.edit(next(Duration::ZERO), command).unwrap();
    };
    let run = edit_run();
    let every_kind = run
        .iter()
        .position(|(_, plan)| plan.steps().iter().any(|step| step.label == "Psalm 150"))
        .unwrap();
    for (command, _) in run.into_iter().take(every_kind + 1) {
        edit(&mut show, command);
    }
    let index = end(show.plan().unwrap(), &[]);
    edit(
        &mut show,
        PlanCommand::InsertSteps {
            steps: vec![Step::new(
                "Bread",
                Action::Show {
                    resource: resource_with_every_field(),
                },
            )],
            at: Place {
                index,
                section: None,
            },
        },
    );
    record(&mut show, EventKind::Ended);
    // The answers, after the end: each one stands for the copy as it is.
    record(&mut show, EventKind::LetGo);
    record(
        &mut show,
        EventKind::Kept {
            into: "sunday.json".into(),
        },
    );
    show
}

/// What a show folds to, as JSON: the place, the return point, the
/// stage's black and the copy's rows after each event, with its timeline
/// read at the event's time; then the steps reached and the copy itself.
/// Checked in beside its log, so a change to what an event or an edit
/// does shows as a difference.
fn folded(show: &Show) -> serde_json::Value {
    let spot = |spot: &Spot, at: SystemTime| {
        serde_json::json!({
            "step": spot.step,
            "resource": spot.resource.as_ref().map(|resource| &resource.id),
            "from": spot.from,
            "frame": spot.frame,
            // Named here, so a rename in showman's own format doesn't
            // change the fixture, and a new state doesn't build.
            "playback": spot.playback().map(|playback| match playback {
                Playback::Paused => "paused",
                Playback::Playing => "playing",
                Playback::Ended => "ended",
            }),
            "duration": spot.duration(),
            "media_at": spot.media_at(at),
        })
    };
    let mut replay = Show::with_id(show.id().clone(), show.started(), show.plan_ref().cloned());
    let mut after = Vec::new();
    for event in show.events() {
        replay.apply(event.clone()).unwrap();
        if let EventKind::Edited { plan, .. } = &event.kind {
            assert_eq!(replay.plan(), Some(&**plan), "an edit's plan is the copy");
        }
        let rows: Vec<(StepId, &str)> = replay
            .plan()
            .map(|plan| {
                plan.steps()
                    .iter()
                    .map(|step| (step.id, step.label.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        after.push(serde_json::json!({
            "place": spot(replay.place(), event.at),
            "return_point": replay.return_point().map(|back| spot(back, event.at)),
            "black": replay.is_black(),
            "ended": replay.ended(),
            "waits_for_answer": replay.waits_for_answer(),
            "kept_into": replay.kept_into(),
            "rows": rows,
        }));
    }
    serde_json::json!({
        "id": show.id(),
        "started": show.started(),
        "path": show.plan_ref().and_then(|plan| plan.path.as_ref()),
        "after": after,
        "reached": show.reached(),
        "plan": show.plan(),
    })
}

/// The names serde gives the variants of the enum `T`, `of` before each,
/// asked with `probe`, a value naming no variant: every one there is, so a
/// new kind can't be missed.
fn variants<T: serde::de::DeserializeOwned + std::fmt::Debug>(
    of: &str,
    probe: serde_json::Value,
) -> Vec<String> {
    let error = serde_json::from_value::<T>(probe).unwrap_err().to_string();
    // "expected one of `a`, `b`", or "expected `a` or `b`" for two.
    let (_, names) = error
        .rsplit_once("expected")
        .expect("serde lists the variants");
    names
        .split('`')
        .skip(1)
        .step_by(2)
        .map(|name| format!("{of}{name}"))
        .collect()
}

/// Every name the format writes for a kind: of events, edits, origins,
/// carries, positions, the actions of steps in edits and the kinds they
/// hold (where a picture comes from, a layout, how often a step comes
/// and how that ends, what its sound does under another's), and the
/// kinds and locations of resources.
fn every_name() -> std::collections::BTreeSet<String> {
    use serde_json::json;
    let tagged = json!({ "type": "\u{1}" });
    let mut every: std::collections::BTreeSet<String> = variants::<EventKind>("", tagged.clone())
        .into_iter()
        .filter(|name| name != "edited")
        .collect();
    every.extend(variants::<PlanCommand>("", tagged));
    every.extend(variants::<Origin>("origin ", json!("\u{1}")));
    every.extend(variants::<Carry>("carry ", json!("\u{1}")));
    every.extend(variants::<Position>("position ", json!({ "\u{1}": 0 })));
    every.extend(variants::<Action>("action ", json!({ "type": "\u{1}" })));
    every.extend(variants::<Kind>("kind ", json!("\u{1}")));
    every.extend(variants::<Location>("location ", json!({ "\u{1}": 0 })));
    every.extend(variants::<Picture>("picture ", json!("\u{1}")));
    every.extend(variants::<Layout>("layout ", json!("\u{1}")));
    every.extend(variants::<Repeat>("repeat ", json!("\u{1}")));
    every.extend(variants::<Ending>("ending ", json!("\u{1}")));
    every.extend(variants::<Meets>("meets ", json!("\u{1}")));
    every
}

/// The names `event` is written with: its kind (an edit's by its
/// command), the origin, carry or position it names, the actions of the
/// steps an edit holds and the kinds in them, the sound it sets, and the
/// kind and location of each resource in it.
fn names_in(event: &ShowEvent) -> Vec<String> {
    let line = serde_json::to_value(event).unwrap();
    let kind = line.get("command").unwrap_or(&line);
    let mut names = vec![kind["type"].as_str().unwrap().to_owned()];
    if let Some(from) = line["from"].as_str() {
        names.push(format!("origin {from}"));
    }
    if let Some(how) = kind["how"].as_str() {
        names.push(format!("carry {how}"));
    }
    if let Some(to) = line["to"].as_object() {
        names.extend(to.keys().map(|key| format!("position {key}")));
    }
    if let Some(command) = line.get("command") {
        let steps = command["steps"].as_array().into_iter().flatten();
        for step in steps.chain(command.get("step")) {
            let action = step["action"]["type"].as_str().unwrap();
            names.push(format!("action {action}"));
            names.extend(step_names(step));
        }
        if let Some(sound) = command.get("sound").filter(|sound| !sound.is_null()) {
            let sound: StepSound = serde_json::from_value(sound.clone()).unwrap();
            names.push(sound_name(&sound));
        }
    }
    names.extend(resource_names(&line));
    names
}

/// The kinds `step` holds, as it reads back, a kind left out as the
/// usual one: where its picture comes from, its layout, how often it
/// comes and how that ends, and what its sound does under another's.
fn step_names(step: &serde_json::Value) -> Vec<String> {
    // Every field named, so a new one doesn't build until it is said
    // whether it holds a kind.
    let Step {
        id: _,
        label: _,
        action: _,
        estimate: _,
        flow:
            Flow {
                repeat,
                shuffle: _,
                ends,
                joined: _,
            },
        sound,
        picture,
        layout,
        silent: _,
        fade: _,
        sound_fade: _,
        look: _,
        filled: _,
    } = serde_json::from_value(step.clone()).unwrap();
    let mut names = vec![
        name_of("picture", &picture),
        name_of("layout", &layout),
        name_of("repeat", &repeat),
        name_of("ending", &ends),
    ];
    names.extend(sound.as_ref().map(sound_name));
    names
}

/// The kind a sound holds: what it does under another step's sound.
fn sound_name(sound: &StepSound) -> String {
    let StepSound {
        resource: _,
        from: _,
        until: _,
        meets,
    } = sound;
    name_of("meets", meets)
}

/// `of` and the name serde writes for the variant `value` is.
fn name_of(of: &str, value: &impl serde::Serialize) -> String {
    format!("{of} {}", variant(&serde_json::to_value(value).unwrap()))
}

/// The name of the variant `value` is written as: a name alone, or the
/// one key of an object.
fn variant(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(name) => name.clone(),
        serde_json::Value::Object(tagged) if tagged.len() == 1 => {
            tagged.keys().next().unwrap().clone()
        }
        _ => panic!("not a variant: {value}"),
    }
}

/// The kind and location of each resource in `value`, wherever it sits:
/// a take's, a shown step's, a step's sound.
fn resource_names(value: &serde_json::Value) -> Vec<String> {
    use serde_json::Value;
    match value {
        Value::Object(fields) => {
            let mut names: Vec<String> = fields.values().flat_map(resource_names).collect();
            if let (Some(kind), Some(location)) = (fields.get("kind"), fields.get("location")) {
                names.push(format!("kind {}", variant(kind)));
                names.push(format!("location {}", variant(location)));
            }
            names
        }
        Value::Array(values) => values.iter().flat_map(resource_names).collect(),
        _ => Vec::new(),
    }
}

/// Writes the log of a new format, `v<format>.jsonl`, and what it folds
/// to, into empty files. Never over an older format's: those must go on
/// reading as they did.
#[test]
#[ignore = "writes the fixture of a new show format"]
fn write_the_current_format_log() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/show");
    // Into an empty file, made first so the tests that read it build.
    let write = |name: String, bytes: &[u8]| {
        let path = format!("{dir}/{name}");
        let was = std::fs::read(&path).unwrap_or_default();
        assert!(was.is_empty(), "{path} holds an older format's fixture");
        std::fs::write(&path, bytes).unwrap();
    };
    let show = golden();
    write(
        format!("v{SHOW_FORMAT_VERSION}.jsonl"),
        &show.to_jsonl().unwrap(),
    );
    let mut folded = serde_json::to_vec_pretty(&folded(&show)).unwrap();
    folded.push(b'\n');
    write(format!("v{SHOW_FORMAT_VERSION}.folded.json"), &folded);
}

#[test]
fn a_format_1_log_reads_as_it_did() {
    let log = include_bytes!("v1.jsonl");
    let (read, report) = Show::from_jsonl(log).unwrap();
    assert!(report.is_clean(), "{report:?}");
    // Each event reads as what it was written as. The plan an edit holds
    // is compared as a plan, so one read in a newer plan format still
    // matches.
    let events = |bytes: &[u8]| {
        bytes
            .split(|b| *b == b'\n')
            .skip(1)
            .filter(|line| !line.is_empty())
            .map(|line| {
                let mut event: serde_json::Value = serde_json::from_slice(line).unwrap();
                let plan = event["plan"].take();
                let plan = (!plan.is_null()).then(|| Plan::from_json(&plan.to_string()).unwrap());
                (event, plan)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(events(&read.to_jsonl().unwrap()), events(log));
    // ...and does what it did, after each one: an edit leaves the copy it
    // holds, whatever its command would do now. The copy is compared as a
    // plan too.
    let mut expected: serde_json::Value =
        serde_json::from_slice(include_bytes!("v1.folded.json")).unwrap();
    let mut folded = folded(&read);
    let copy = |folded: &mut serde_json::Value| {
        Plan::from_json(&folded["plan"].take().to_string()).unwrap()
    };
    assert_eq!(copy(&mut folded), copy(&mut expected));
    assert_eq!(folded, expected);
    // It holds every kind there is, of events, edits, origins, carries,
    // positions, actions and the kinds steps hold, and resources' kinds
    // and locations.
    let held: std::collections::BTreeSet<String> =
        read.events().iter().flat_map(names_in).collect();
    assert_eq!(held, every_name());
}
