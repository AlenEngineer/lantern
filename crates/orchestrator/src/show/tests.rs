use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lantern_resource::{Kind, Location, ResourceId, SourceId};
use lantern_showman::Playback;

use super::*;
use crate::{Action, PlanError, Step};

/// A resource of the kind its title starts with: a still otherwise.
fn resource(title: &str) -> Resource {
    let source = SourceId::new("test").unwrap();
    let url = Location::Url(title.into());
    let (kind, location) = match title {
        t if t.starts_with("video") => (Kind::Video, url),
        t if t.starts_with("audio") => (Kind::Audio, url),
        t if t.starts_with("text") => (Kind::Text, Location::Inline("One\n\nTwo".into())),
        t if t.starts_with("document") => (Kind::Document, url),
        _ => (Kind::Image, url),
    };
    Resource::new(ResourceId::new(&source, title), title, kind, location)
}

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

/// Records `kind` at `secs` into the show, which takes it.
trait Rec {
    fn rec(&mut self, secs: u64, kind: EventKind);
}

impl Rec for Show {
    fn rec(&mut self, secs: u64, kind: EventKind) {
        self.record(at(secs), kind).unwrap();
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
    show.rec(1, took("song", Some(song), Origin::Plan, 0));
    show.rec(2, frame(3));
    let place = show.place();
    assert_eq!(place.step, Some(song));
    assert_eq!(place.frame, 3);
    assert_eq!(place.resource.as_ref().unwrap().title, "song");
    // A note moves the place on the plan and leaves the stage alone.
    show.rec(3, EventKind::Reached { step: note });
    assert_eq!(show.place().step, Some(note));
    assert_eq!(show.place().frame, 3);
    assert_eq!(show.place().resource.as_ref().unwrap().title, "song");
    show.rec(4, EventKind::Black { on: true });
    assert!(show.is_black());
    show.rec(5, EventKind::Cleared);
    assert_eq!(show.place().step, Some(note));
    assert_eq!(show.place().resource, None);
    assert_eq!(show.place().frame, 0);
    assert!(show.is_black());
}

#[test]
fn the_return_point_is_the_last_place_on_the_plan_before_the_latest_detour() {
    let (mut show, [song, _, reading]) = show();
    // A detour before anything on the plan leaves nothing to come back to.
    show.rec(1, took("notice", None, Origin::Shelf, 0));
    assert_eq!(show.return_point(), None);
    show.rec(2, took("song", Some(song), Origin::Plan, 0));
    show.rec(3, frame(2));
    // Off the plan, with frames of its own.
    show.rec(4, took("psalm", None, Origin::Search, 0));
    show.rec(5, frame(5));
    // A second detour keeps the place on the plan, not the first detour.
    show.rec(6, took("earlier", None, Origin::History, 1));
    let back = show.return_point().unwrap();
    assert_eq!((back.step, back.frame), (Some(song), 2));
    assert_eq!(back.resource.as_ref().unwrap().title, "song");
    assert!(!show.place().on_plan());
    assert_eq!(show.place().frame, 1);

    show.rec(7, EventKind::BackToPlan);
    assert_eq!(show.place().step, Some(song));
    assert_eq!(show.place().frame, 2);
    assert_eq!(show.place().from, Some(Origin::Plan));
    // Back on the plan, there is nowhere to go back to.
    assert_eq!(show.return_point(), None);
    show.rec(7, frame(5));
    show.rec(7, EventKind::BackToPlan);
    assert_eq!(show.place().frame, 5);

    // Go on, then off again: the new detour leaves from the new place.
    show.rec(8, took("reading", Some(reading), Origin::Plan, 0));
    show.rec(9, frame(4));
    show.rec(10, took("verse", None, Origin::Search, 0));
    let back = show.return_point().unwrap();
    assert_eq!((back.step, back.frame), (Some(reading), 4));
}

#[test]
fn going_on_along_the_plan_ends_the_detour() {
    let (mut show, [song, note, reading]) = show();
    show.rec(1, took("song", Some(song), Origin::Plan, 0));
    show.rec(2, frame(2));
    show.rec(3, took("aside", None, Origin::Search, 0));
    // Taking the next step of the plan rejoins it: going "back" later
    // must not jump to the song.
    show.rec(4, took("reading", Some(reading), Origin::Plan, 0));
    show.rec(5, frame(6));
    assert_eq!(show.return_point(), None);
    show.rec(6, EventKind::BackToPlan);
    assert_eq!((show.place().step, show.place().frame), (Some(reading), 6));
    // So does reaching a step.
    show.rec(7, took("aside", None, Origin::Search, 0));
    show.rec(8, EventKind::Reached { step: note });
    assert_eq!(show.return_point(), None);
}

#[test]
fn before_each_take_what_was_on_is_held_to_put_back() {
    let (mut show, [song, _, reading]) = show();
    assert_eq!(show.before_last_take(), None, "nothing taken yet");
    show.rec(1, took("song", Some(song), Origin::Plan, 0));
    let before = show.before_last_take().unwrap();
    assert_eq!((before.step, &before.resource), (None, &None));
    show.rec(2, frame(2));
    show.rec(3, took("aside", None, Origin::Search, 0));
    let before = show.before_last_take().unwrap();
    assert_eq!((before.step, before.frame), (Some(song), 2));
    assert_eq!(before.resource, Some(resource("song")));
    // A detour from a detour holds the first detour, the way back the plan.
    show.rec(4, took("video", None, Origin::Search, 0));
    show.rec(10, took("verse", None, Origin::Search, 0));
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
    show.rec(11, frame(3));
    show.rec(12, EventKind::Reached { step: reading });
    assert_eq!(
        show.before_last_take().unwrap().resource,
        Some(resource("video"))
    );
    // An emptied stage has nothing before it to put back.
    show.rec(13, EventKind::Cleared);
    assert_eq!(show.before_last_take(), None);
}

#[test]
fn a_timeline_plays_as_it_goes_on_and_holds_at_its_end() {
    let (mut show, [song, ..]) = show();
    show.rec(10, took("video", Some(song), Origin::Plan, 0));
    assert_eq!(show.place().playback(), Some(Playback::Playing));
    assert_eq!(show.place().media_at(at(15)), Some(Duration::from_secs(5)));
    // Paused, a seek doesn't start it.
    let seek = |secs| EventKind::Moved {
        to: Position::Media(Duration::from_secs(secs)),
    };
    show.rec(12, EventKind::Paused);
    show.rec(13, seek(30));
    assert_eq!(show.place().media_at(at(70)), Some(Duration::from_secs(30)));
    show.rec(20, EventKind::Played);
    show.rec(50, EventKind::Finished);
    assert_eq!(show.place().playback(), Some(Playback::Ended));
    assert_eq!(
        show.place().media_at(at(999)),
        Some(Duration::from_secs(60))
    );
    // Played again, it starts over.
    show.rec(100, EventKind::Played);
    assert_eq!(show.place().media_at(at(104)), Some(Duration::from_secs(4)));
    show.rec(110, EventKind::Finished);
    // Paused at its end, it stays at its end, and plays from the start.
    show.rec(111, EventKind::Paused);
    assert_eq!(show.place().playback(), Some(Playback::Ended));
    show.rec(112, EventKind::Played);
    assert_eq!(show.place().media_at(at(114)), Some(Duration::from_secs(2)));
    show.rec(115, EventKind::Finished);
    // A seek after the end leaves it paused there.
    show.rec(120, seek(7));
    assert_eq!(show.place().playback(), Some(Playback::Paused));
    assert_eq!(show.place().media_at(at(999)), Some(Duration::from_secs(7)));
    // A still has no timeline to pause.
    show.rec(130, took("image", Some(song), Origin::Plan, 0));
    show.rec(131, EventKind::Paused);
    show.rec(132, EventKind::Played);
    assert_eq!(show.place().timeline, None);
    assert_eq!(show.place().media_at(at(999)), None);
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
    assert_eq!(
        *command,
        Some(rename.clone()),
        "the command is kept, to name the edit"
    );
    assert_eq!(plan.get(song).unwrap().label, "Opening song");
    show.edit(
        at(2),
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Offering", Action::Note)],
            at: 1,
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
            command: Some(rename),
            plan: Box::new(other),
        },
    );
    assert_eq!(refused.unwrap_err(), Refused::EditByHand);
    assert_eq!(show.events().len(), before);
    // Once the show has ended, that is why, whatever the command.
    show.rec(6, EventKind::Ended);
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
            command: Some(PlanCommand::RenameStep {
                id: StepId(999),
                label: "gone".into(),
            }),
            plan: Box::new(then.clone()),
        },
    })
    .unwrap();
    let mut bytes = show.to_jsonl().unwrap();
    bytes.extend(line);
    bytes.push(b'\n');
    let (read, report) = Show::from_jsonl(show.id(), &bytes).unwrap();
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(read.events().len(), 2);
    assert_eq!(read.plan(), Some(&then));
    assert_eq!(read.plan_ref(), show.plan_ref(), "the start is kept");

    // A show that runs no plan takes no edit, whatever plan it holds.
    let log = show.to_jsonl().unwrap();
    let events = log.iter().position(|b| *b == b'\n').unwrap() + 1;
    let mut bytes = Show::new(at(0), None).unwrap().to_jsonl().unwrap();
    bytes.extend(&log[events..]);
    let (read, report) = Show::from_jsonl(show.id(), &bytes).unwrap();
    assert!(
        matches!(&report.bad[..], [bad] if matches!(bad.why, LineError::Refused(Refused::NoPlan))),
        "{report:?}"
    );
    assert!(read.events().is_empty());
    assert_eq!(read.plan(), None);
}

#[test]
fn an_undo_and_an_older_logs_retired_command_keep_their_plan_with_no_command() {
    let (show, [song, ..]) = show();
    let mut recording = Recording::unkept(show);
    let mut put_back = recording.show().plan().unwrap().clone();
    put_back.title = "Put back".into();
    let event = recording.restore(at(1), put_back.clone()).unwrap();
    assert!(matches!(
        &event.kind,
        EventKind::Edited { command: None, .. }
    ));
    assert_eq!(recording.show().plan(), Some(&put_back));

    // A format 1 line naming a command this version no longer makes.
    let mut older = put_back.clone();
    older.title = "Older".into();
    let plan = serde_json::to_string(&older).unwrap();
    let line = format!(
        r#"{{"at":{{"secs_since_epoch":{},"nanos_since_epoch":0}},"type":"edited","command":{{"type":"duplicate_steps","ids":[{}]}},"plan":{plan}}}"#,
        START + 2,
        song.get()
    );
    let mut bytes = recording.show().to_jsonl().unwrap();
    bytes.extend(line.as_bytes());
    let (read, report) = Show::from_jsonl(recording.show().id(), &bytes).unwrap();
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(read.plan(), Some(&older));
    assert!(matches!(
        &read.events()[1].kind,
        EventKind::Edited { command: None, .. }
    ));
}

#[test]
fn each_step_is_entered_when_first_reached() {
    let (mut show, [song, note, reading]) = show();
    show.rec(5, took("song", Some(song), Origin::Plan, 0));
    show.rec(6, took("aside", None, Origin::Search, 0));
    show.rec(7, EventKind::BackToPlan);
    show.rec(8, EventKind::Reached { step: note });
    show.rec(9, took("song", Some(song), Origin::Plan, 0));
    show.rec(12, took("reading", Some(reading), Origin::Plan, 0));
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
    show.rec(60, took("song", Some(song), Origin::Plan, 0));
    show.rec(3600, EventKind::Ended);
    assert!(show.is_ended());
    assert_eq!(show.ended(), Some(at(3600)));
    assert_eq!(show.elapsed(at(9000)), Duration::from_secs(3600));
    assert_eq!(
        show.record(at(3601), EventKind::Cleared).unwrap_err(),
        Refused::Ended
    );
    assert_eq!(show.events().len(), 2);
    // But for the answer to its changes.
    show.rec(3602, EventKind::LetGo);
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
    kept.rec(4, EventKind::Ended);
    assert!(kept.waits_for_answer());
    kept.rec(5, EventKind::LetGo);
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
    show.rec(3, EventKind::Ended);
    assert!(!show.waits_for_answer());

    // A show with no plan has nothing to answer.
    let mut bare = Show::new(at(0), None).unwrap();
    assert_eq!(
        bare.record(at(1), EventKind::LetGo).unwrap_err(),
        Refused::NoPlan
    );
    bare.rec(2, EventKind::Ended);
    assert!(!bare.waits_for_answer());
}

#[test]
fn an_ended_show_is_answered_in_its_file_and_a_running_one_by_its_recording() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    let (show, ids) = show();
    let id = show.id().clone();
    let [move_note, _] = some_edits(ids);
    let mut recording = store.create(show).unwrap();
    recording.edit(at(1), move_note).unwrap();
    recording.record(at(2), EventKind::Ended).unwrap();
    let kept = Answer::Kept("sunday.json".into());
    assert!(matches!(
        store.answer(&id, at(3), kept.clone()),
        Err(ShowError::Busy(_))
    ));
    drop(recording);

    let answered = store.answer(&id, at(3), kept).unwrap();
    let (read, report) = store.open(&id).unwrap();
    assert!(report.is_clean(), "{report:?}");
    for show in [answered, read] {
        assert!(!show.waits_for_answer());
        assert_eq!(show.kept_into(), Some(Path::new("sunday.json")));
    }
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
        took("document", None, Origin::Search, 2),
    ]
}

/// Edits, after [`every_kind`]: the note carried to the start, and the
/// target set.
fn some_edits([_, note, _]: [StepId; 3]) -> [PlanCommand; 2] {
    [
        PlanCommand::MoveSteps {
            ids: vec![note],
            to: 0,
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
    assert!(text.starts_with("{\"lantern_show\":2,"), "{text}");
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
            show.rec(1, kind);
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
        show.rec(3, EventKind::Ended);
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
    show.rec(1, took("song", Some(song), Origin::Plan, 0));
    show.rec(2, frame(4));
    let mut bytes = show.to_jsonl().unwrap();
    let mut lines: Vec<Vec<u8>> = bytes.split(|b| *b == b'\n').map(<[u8]>::to_vec).collect();
    lines.pop();
    // Garbage, bytes that aren't UTF-8, a blank line, an unknown event and
    // an edit whose plan doesn't read (in plan format 0, which no plan is
    // in), between the two events.
    let damaged = serde_json::to_string(&ShowEvent {
        at: at(1),
        kind: EventKind::Edited {
            command: Some(PlanCommand::SetTitle { title: "x".into() }),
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
    let (read, report) = Show::from_jsonl(show.id(), &bytes).unwrap();
    assert!(!report.torn);
    let bad: Vec<usize> = report.bad.iter().map(|bad| bad.line).collect();
    assert_eq!(bad, [3, 4, 6, 7, 9]);
    assert!(
        matches!(report.bad[3].why, LineError::Plan(PlanError::VersionZero)),
        "{report:?}"
    );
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
            matches!(Show::from_jsonl(show.id(), bytes), Err(ShowError::NotAShow { .. })),
            "{:?}",
            String::from_utf8_lossy(bytes)
        );
    }
    let none = b"{\"lantern_show\":0,\"id\":\"20261209-103000-000\",\"started\":{\"secs_since_epoch\":1,\"nanos_since_epoch\":0}}\n";
    assert!(
        matches!(
            Show::from_jsonl(show.id(), none),
            Err(ShowError::NotAShow { .. })
        ),
        "no show has format 0"
    );
    let newer = b"{\"lantern_show\":3,\"id\":\"x\"}\n";
    assert!(matches!(
        Show::from_jsonl(show.id(), newer),
        Err(ShowError::Newer {
            found: Format::Log(3),
            read: None,
            ..
        })
    ));
}

/// `log` with the plan on its line `line` (from 0, the header) in plan
/// format `format`: 9999, as a newer version saves one, or 0, a damaged one.
fn plan_in(format: u64, log: &str, line: usize) -> String {
    let format = format!("\"schema_version\":{format},\"was\":");
    log.split_inclusive('\n')
        .enumerate()
        .map(|(n, text)| {
            if n == line {
                text.replacen("\"schema_version\":", &format, 1)
            } else {
                text.to_owned()
            }
        })
        .collect()
}

/// Edits the show's copy of its plan at `secs`.
fn retitle(show: &mut Show, secs: u64) {
    let title = "Evening".into();
    show.edit(at(secs), PlanCommand::SetTitle { title })
        .unwrap();
}

#[test]
fn a_show_refused_for_a_plan_holds_what_was_read_and_what_was_not() {
    let (mut show, _) = show();
    retitle(&mut show, 1);
    show.rec(2, took("song", None, Origin::Search, 0));
    show.rec(3, EventKind::Ended);
    show.rec(4, EventKind::LetGo);
    let log = String::from_utf8(show.to_jsonl().unwrap()).unwrap() + "{\"at\":";
    // The plan's format and line, and the lines then passed over: with no
    // plan to read, the edit and the answer go too.
    for (format, line, lost) in [(9999, 0, &[2, 5][..]), (0, 0, &[2, 5]), (9999, 1, &[2])] {
        let read = match Show::from_jsonl(show.id(), plan_in(format, &log, line).as_bytes()) {
            Err(ShowError::Newer { read, .. }) if format == 9999 => read.unwrap(),
            Err(ShowError::DamagedPlan { read, .. }) if format == 0 => read,
            other => panic!("format {format}, line {line}: {other:?}"),
        };
        let (read, report) = *read;
        assert!(read.is_ended() && read.takes().count() == 1);
        let bad: Vec<usize> = report.bad.iter().map(|bad| bad.line).collect();
        assert_eq!((&bad[..], report.torn), (lost, true), "{format} on {line}");
    }
}

#[test]
fn an_older_versions_plan_in_a_log_reads_as_its_file_does() {
    let old = r#"{"schema_version": 2, "title": "Loop", "steps": [
        {"id": 0, "label": "Notices", "action": {"type": "section"}},
        {"id": 1, "label": "A", "action": {"type": "blank"}}],
      "flow": {"repeat": "forever"}}"#;
    let (mut show, _) = show();
    retitle(&mut show, 1);
    let log = String::from_utf8(show.to_jsonl().unwrap()).unwrap();
    for (line, plan) in [(0, "/plan/plan"), (1, "/plan")] {
        let mut lines: Vec<serde_json::Value> = log
            .lines()
            .take(line + 1)
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        *lines[line].pointer_mut(plan).unwrap() = serde_json::from_str(old).unwrap();
        let log: String = lines.iter().map(|line| format!("{line}\n")).collect();
        let (read, report) = Show::from_jsonl(show.id(), log.as_bytes()).unwrap();
        assert!(report.is_clean(), "{report:?}");
        assert_eq!(read.plan(), Some(&Plan::from_json(old).unwrap()), "{plan}");
    }
}

#[test]
fn no_older_show_is_offered_in_place_of_a_newer_versions_or_a_damaged_one() {
    let (plan, _) = plan();
    let start = |secs: u64| {
        let mut show = Show::new(at(secs), Some(PlanRef::new(None, plan.clone()))).unwrap();
        show.rec(secs, took("song", None, Origin::Search, 0));
        show
    };
    // A show started a minute after one cut short: by a version that
    // writes a newer log, or a newer plan in a log of this format, or by
    // this version and then picked up and edited by a newer one; or one
    // whose plan is damaged; each also as a crash can leave it, its last line without its newline.
    let later = String::from_utf8(start(60).to_jsonl().unwrap()).unwrap();
    let mut edited = start(60);
    retitle(&mut edited, 61);
    let edited = String::from_utf8(edited.to_jsonl().unwrap()).unwrap();
    // Each with what its refusal says is wrong.
    let logs = [
        (
            later.replacen("{\"lantern_show\":2,", "{\"lantern_show\":3,", 1),
            "the show log is in format 3,",
        ),
        (
            plan_in(9999, &later, 0),
            "a plan in the show log is in format 9999,",
        ),
        (
            plan_in(9999, &edited, 2),
            "a plan in the show log is in format 9999,",
        ),
        (
            plan_in(0, &later, 0),
            "the plan it ran can't be read: the plan is damaged",
        ),
    ];
    let logs = logs
        .iter()
        .flat_map(|(log, says)| [(log.clone(), *says), (log.trim_end().to_owned(), *says)]);
    for (newer, says) in logs {
        let dir = tempfile::tempdir().unwrap();
        let store = ShowStore::new(dir.path());
        drop(store.create(start(0)).unwrap());
        let id = ShowId::from_time(at(60));
        std::fs::write(store.path_of(&id), &newer).unwrap();
        let garbled = ShowId::from_time(at(120));
        std::fs::write(store.path_of(&garbled), b"garbage").unwrap();

        let says = format!("show {id}: {says}");
        let why = store.open(&id).unwrap_err().to_string();
        assert!(why.starts_with(&says), "{why}");
        let found = store.latest_unfinished();
        let why = found.show.unwrap_err().to_string();
        assert!(
            why.starts_with(&says),
            "not the show cut short before it: {why}"
        );
        assert!(names(&found.skipped, &garbled), "{:?}", found.skipped);

        // Once a newer show has ended, neither is the last one: nothing is
        // said of them, and still no older show is offered.
        let mut ended = start(180);
        ended.rec(181, EventKind::Ended);
        drop(store.create(ended).unwrap());
        let found = store.latest_unfinished();
        assert!(found.show.unwrap().is_none(), "{says}");
        assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    }
}

/// Whether `skipped` is the show `id` alone, as no show's log.
fn names(skipped: &[ShowError], id: &ShowId) -> bool {
    matches!(skipped, [ShowError::NotAShow { id: of, .. }] if of == id)
}

#[test]
fn a_show_nothing_was_done_in_is_never_offered_in_place_of_a_real_one() {
    let on_stage = Opening {
        resource: Some(resource("song")),
        ..Opening::default()
    };
    let black = Some(EventKind::Black { on: true });
    let reached = Some(EventKind::Reached { step: plan().1[1] });
    // What the newest show opened on, what happened in it, what else its
    // log holds that can't be read, and whether it is the one offered.
    for (opening, event, unread, offered) in [
        (Opening::default(), None, None, false),
        (Opening::default(), black, None, false),
        (Opening::default(), reached, None, true),
        (Opening::default(), None, Some("{\"at\""), true),
        (Opening::default(), None, Some("garbled\n"), true),
        (on_stage, None, None, true),
    ] {
        let case = format!("{opening:?}, {event:?}, {unread:?}");
        let dir = tempfile::tempdir().unwrap();
        let store = ShowStore::new(dir.path());
        let (mut real, _) = show();
        real.rec(1, took("song", None, Origin::Search, 0));
        drop(store.create(real.clone()).unwrap());
        let of = PlanRef::new(None, Plan::new(""));
        let mut newest = Show::over(at(60), Some(of), opening).unwrap();
        if let Some(kind) = event {
            newest.rec(61, kind);
        }
        let mut log = newest.to_jsonl().unwrap();
        log.extend(unread.unwrap_or_default().bytes());
        std::fs::write(store.path_of(newest.id()), &log).unwrap();
        let found = store.latest_unfinished();
        let expected = if offered { &newest } else { &real };
        assert_eq!(found.show.unwrap().unwrap().id(), expected.id(), "{case}");
        assert!(found.skipped.is_empty(), "{case}");
        let empty = found.empty.map(|show| show.id().clone());
        assert_eq!(empty.as_ref(), (!offered).then_some(newest.id()), "{case}");
        // With its plan damaged, it is refused only where it would be offered.
        let damaged = plan_in(0, &String::from_utf8(log).unwrap(), 0);
        std::fs::write(store.path_of(newest.id()), damaged).unwrap();
        assert_eq!(store.latest_unfinished().show.is_err(), offered, "{case}");
    }
}

#[test]
fn the_latest_unfinished_show_is_found_past_ended_and_broken_ones() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path().join("shows"));
    assert!(store.latest_unfinished().show.unwrap().is_none());

    let (plan, _) = plan();
    let start = |secs: u64| Show::new(at(secs), Some(PlanRef::new(None, plan.clone()))).unwrap();
    let mut crashed = start(0);
    crashed.rec(1, took("song", None, Origin::Search, 0));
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
    // Older than shows that ended, so neither can be the last: another
    // that is no show, and one nothing was done in.
    let old = ShowId::from_time(at(3600));
    std::fs::write(store.path_of(&old), b"garbage").unwrap();
    let idle = start(7200);
    store.create(idle.clone()).unwrap();
    std::fs::write(store.dir().join("notes.jsonl"), b"{}\n").unwrap();
    std::fs::write(store.dir().join("20261209-103000-000.txt"), b"{}\n").unwrap();

    let ids = store.ids().unwrap();
    assert_eq!(
        ids,
        [
            broken.clone(),
            latest.id().clone(),
            ended.id().clone(),
            idle.id().clone(),
            old,
            crashed.id().clone()
        ]
    );
    let found = store.latest_unfinished();
    assert_eq!(found.show.unwrap().unwrap().id(), crashed.id());
    assert!(names(&found.skipped, &broken), "{:?}", found.skipped);
    assert!(found.empty.is_none());
    // Newer still, shows that ended in a log of this format: one that ran
    // a plan in a newer format, one that a newer version picked up and
    // edited, and one whose plan is damaged. The rest of each is read all
    // the same, so they are passed over as ended.
    let mut ran = start(4 * 86_400);
    ran.record(at(4 * 86_400 + 5), EventKind::Ended).unwrap();
    let mut edited = start(5 * 86_400);
    retitle(&mut edited, 5 * 86_400 + 1);
    edited.record(at(5 * 86_400 + 5), EventKind::Ended).unwrap();
    let mut damaged = start(6 * 86_400);
    damaged
        .record(at(6 * 86_400 + 5), EventKind::Ended)
        .unwrap();
    for (show, format, line) in [(ran, 9999, 0), (edited, 9999, 1), (damaged, 0, 0)] {
        let log = String::from_utf8(show.to_jsonl().unwrap()).unwrap();
        std::fs::write(store.path_of(show.id()), plan_in(format, &log, line)).unwrap();
    }
    let found = store.latest_unfinished();
    assert_eq!(found.show.unwrap().unwrap().id(), crashed.id());
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
}

#[test]
fn a_file_renamed_to_another_show_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path());
    let (show, _) = show();
    let show = store.create(show).unwrap().show().clone();
    let other = ShowId::from_time(at(7));
    std::fs::rename(store.path_of(show.id()), store.path_of(&other)).unwrap();
    assert!(matches!(store.open(&other), Err(ShowError::NotAShow { id, .. }) if id == other));
}

#[test]
fn a_show_whose_files_cant_be_opened_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path());
    let (show, _) = show();
    let id = show.id();
    let named = |refused: ShowError| {
        let says = refused.to_string();
        assert!(says.starts_with(&format!("show {id}: could not")), "{says}");
    };
    named(store.open(id).unwrap_err());
    named(store.resume(id).unwrap_err());
    // The file is there, but its lock can't be made.
    #[cfg(unix)]
    {
        std::fs::write(store.path_of(id), show.to_jsonl().unwrap()).unwrap();
        let lock = dir.path().join(format!("{id}.lock"));
        std::os::unix::fs::symlink(dir.path().join("gone/lock"), lock).unwrap();
        named(store.resume(id).unwrap_err());
    }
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
                    at: rng.below(6) as usize,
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
        let (read, report) = Show::from_jsonl(show.id(), &show.to_jsonl().unwrap()).unwrap();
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
        match Show::from_jsonl(show.id(), &bytes[..cut]) {
            // The header is read once all of it is in, with its newline
            // or without.
            Err(ShowError::NotAShow { .. }) => assert!(cut + 1 < header, "cut at {cut}"),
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
