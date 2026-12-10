use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lantern_resource::{FolderPath, Kind, Location, Query, Resource, ResourceId, SourceId};

use super::*;
use crate::timing::TimeOfDay;
use crate::{
    Action, Carry, Ending, Fade, Flow, Layout, Meets, NoteOn, Picture, Place, Repeat, Step,
    StepSound,
};
use lantern_showman::{FadeTime, LookChange, Playback, Rgb};

/// 2026-12-09 10:30:00 UTC.
const START: u64 = 1_796_812_200;

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(START + secs)
}

/// A resource called `title`: of the kind its title starts with (a video,
/// a sound, inline text, a picture on disk, a document, a presentation, a
/// web page or another kind), else a picture.
fn resource(title: &str) -> Resource {
    let source = SourceId::new("test").unwrap();
    let url = Location::Url(title.into());
    let (kind, location) = if title.starts_with("video") {
        (Kind::Video, url)
    } else if title.starts_with("audio") {
        (Kind::Audio, url)
    } else if title.starts_with("text") {
        (
            Kind::Text,
            Location::Inline("Verse one\n\nVerse two".into()),
        )
    } else if title.starts_with("file") {
        (
            Kind::Image,
            Location::File(format!("/media/{title}.png").into()),
        )
    } else if title.starts_with("document") {
        (Kind::Document, url)
    } else if title.starts_with("presentation") {
        (Kind::Presentation, url)
    } else if title.starts_with("web") {
        (Kind::Web, url)
    } else if title.starts_with("other") {
        (Kind::Other("hologram".into()), url)
    } else {
        (Kind::Image, url)
    };
    Resource::new(ResourceId::new(&source, title), title, kind, location)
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
    show.record(
        at(1),
        EventKind::Edited {
            command: PlanCommand::RenameStep {
                id: song,
                label: "Opening song".into(),
            },
        },
    )
    .unwrap();
    show.record(
        at(2),
        EventKind::Edited {
            command: PlanCommand::InsertSteps {
                steps: vec![Step::new("Offering", Action::Note)],
                at: Place {
                    index: 1,
                    section: None,
                },
            },
        },
    )
    .unwrap();
    show.record(
        at(3),
        EventKind::Edited {
            command: PlanCommand::RemoveSteps { ids: vec![note] },
        },
    )
    .unwrap();
    let copy = show.plan().unwrap();
    let labels: Vec<&str> = copy.steps().iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["Opening song", "Offering", "Reading"]);
    assert_eq!(show.plan_ref().unwrap().plan, snapshot);
    assert_eq!(show.plan_ref().unwrap().title(), "Sunday");

    let before = show.events().len();
    let refused = show.record(
        at(4),
        EventKind::Edited {
            command: PlanCommand::RenameStep {
                id: note,
                label: "gone".into(),
            },
        },
    );
    assert!(matches!(refused, Err(Refused::Edit(_))), "{refused:?}");
    assert_eq!(show.events().len(), before);

    let mut bare = Show::new(at(0), None).unwrap();
    let refused = bare.record(
        at(1),
        EventKind::Edited {
            command: PlanCommand::SetTitle { title: "x".into() },
        },
    );
    assert_eq!(refused.unwrap_err(), Refused::NoPlan);
    assert!(bare.events().is_empty());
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
        // Out of the loop over the song and the note: carried whole it
        // would be refused; cut loose, the loop is left with one step and
        // goes.
        EventKind::Edited {
            command: PlanCommand::MoveSteps {
                ids: vec![note],
                to: Place {
                    index: 0,
                    section: None,
                },
                how: Carry::CutLoose,
            },
        },
        EventKind::Edited {
            command: PlanCommand::SetTarget {
                target: Some(Duration::from_millis(5_400_250)),
            },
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
    for (n, kind) in every_kind(ids).into_iter().enumerate() {
        recording.record(nth(n), kind).unwrap();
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
    for (n, kind) in [
        EventKind::Edited {
            command: PlanCommand::ReplaceStep {
                step: Box::new(step),
            },
        },
        EventKind::Edited {
            command: PlanCommand::SetTarget {
                target: Some(Duration::from_millis(90_500)),
            },
        },
        took("video", Some(song), Origin::Plan, 0),
        EventKind::Paused,
        EventKind::Moved {
            to: Position::Media(Duration::from_nanos(1_500_000_001)),
        },
    ]
    .into_iter()
    .enumerate()
    {
        show.record(nth(n), kind).unwrap();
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
    let refused = recording.record(
        at(2),
        EventKind::Edited {
            command: PlanCommand::SetTitle { title: "x".into() },
        },
    );
    assert!(refused.is_ok());
    let refused = recording.record(
        at(3),
        EventKind::Edited {
            command: PlanCommand::RenameStep {
                id: StepId(999),
                label: "gone".into(),
            },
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
fn a_cut_off_last_line_is_passed_over_and_resuming_cuts_it_away() {
    let dir = tempfile::tempdir().unwrap();
    let store = ShowStore::new(dir.path());
    let (show, [song, ..]) = show();
    let id = show.id().clone();
    let mut recording = store.create(show).unwrap();
    for kind in [took("song", Some(song), Origin::Plan, 0), frame(2)] {
        recording.record(at(1), kind).unwrap();
    }
    let show = recording.show().clone();
    drop(recording);
    // A crash halfway through the next line.
    let next = took("psalm", None, Origin::Search, 0);
    let line = serde_json::to_string(&ShowEvent {
        at: at(2),
        kind: next,
    })
    .unwrap();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(store.path_of(&id))
        .unwrap();
    file.write_all(&line.as_bytes()[..line.len() / 2]).unwrap();
    drop(file);

    let (read, report) = store.open(&id).unwrap();
    assert!(report.torn);
    assert!(report.bad.is_empty());
    assert_same(&show, &read);

    let (mut resumed, report) = store.resume(&id).unwrap();
    assert!(report.torn);
    assert_same(&show, resumed.show());
    assert!(matches!(store.resume(&id), Err(ShowError::Busy(_))));
    resumed.record(at(3), EventKind::Ended).unwrap();
    let (read, report) = store.open(&id).unwrap();
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(read.events().len(), 3);
    assert!(read.is_ended());
    drop(resumed);
    assert!(store.resume(&id).is_ok());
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
    // an edit the plan refuses, between the two events.
    let refused = serde_json::to_vec(&ShowEvent {
        at: at(1),
        kind: EventKind::Edited {
            command: PlanCommand::RenameStep {
                id: StepId(999),
                label: "gone".into(),
            },
        },
    })
    .unwrap();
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
        &header[..header.len() - 1],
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
        Err(ShowError::Newer { found: 2 })
    ));
}

#[test]
fn a_plan_snapshot_newer_than_this_version_is_refused() {
    let (show, _) = show();
    let text = String::from_utf8(show.to_jsonl().unwrap()).unwrap();
    let newer = text.replacen("\"schema_version\":", "\"schema_version\":9999,\"was\":", 1);
    assert!(matches!(
        Show::from_jsonl(newer.as_bytes()),
        Err(ShowError::NotAShow(_))
    ));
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
        .map(|entry| (entry.id, entry.ended.is_some()))
        .collect();
    assert_eq!(
        listed,
        [
            (latest.id().clone(), true),
            (ended.id().clone(), true),
            (crashed.id().clone(), false)
        ]
    );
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

/// A show of `len` random events, some of them edits the plan refuses.
fn random_show(rng: &mut Lcg, len: usize) -> Show {
    let (mut show, ids) = show();
    let mut steps = ids.to_vec();
    for n in 0..len {
        let step = steps[rng.below(steps.len() as u64) as usize];
        let kind = match rng.below(12) {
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
            9 => EventKind::Reached { step },
            10 => EventKind::Edited {
                command: PlanCommand::InsertSteps {
                    steps: vec![Step::new(format!("added {n}"), Action::Note)],
                    at: Place {
                        index: rng.below(6) as usize,
                        section: None,
                    },
                },
            },
            _ => EventKind::Edited {
                command: PlanCommand::RemoveSteps { ids: vec![step] },
            },
        };
        let edited = matches!(
            show.record(at(n as u64 * 3), kind),
            Ok(ShowEvent {
                kind: EventKind::Edited { .. },
                ..
            })
        );
        if edited && let Some(plan) = show.plan() {
            steps = plan.steps().iter().map(|s| s.id).collect();
            steps.extend(ids);
        }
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
            Err(ShowError::NotAShow(_)) => assert!(cut < header, "cut at {cut}"),
            Err(other) => panic!("cut at {cut}: {other}"),
            Ok((read, report)) => {
                assert!(cut >= header);
                assert!(report.bad.is_empty(), "cut at {cut}: {report:?}");
                let kept = read.events().len();
                assert_eq!(read.events(), &show.events()[..kept]);
                let whole = bytes[..cut].ends_with(b"\n");
                assert_eq!(report.torn, !whole, "cut at {cut}");
            }
        }
    }
}

/// A show with every kind of event and every kind of edit, as format 1
/// writes it: `v1.jsonl` beside this file holds it. Its edits meet the
/// rules the plan keeps to as commands change it:
/// - loops carried whole, cut loose, stripped, about inside and back
///   beside their other steps; a drawn order grown, cut loose from,
///   carried and copied; joins cut loose from, carried back beside
///   their other end, copied and left with one step; a loop attached to
///   a section, its steps all carried out;
/// - sections landed in at their end (and one around them that ends
///   there too), in their middle and when empty; their last row moved
///   out and removed; their heading removed after a section that runs on
///   to it, one that ends at its last row, and one that holds a section;
///   a section moved into another and copied there; an empty one put in
///   and removed;
/// - from [`spans_cut_down`]: a loop's last step removed from after a
///   heading; its first step and its last copied alone; a loop until a
///   time, ending sharp, cut down to one step by a removal of its last
///   step, of its first, and by a section moved away with its last, and
///   kept whole by that section moved past an empty one; a loop and a
///   section's loop left half over each other by a heading; a loop with a
///   heading among its steps carried stripped; drawn orders older and
///   newer than a section's loop carried to where it begins and where it
///   ends; a drawn order's last step removed, leaving two; a join's last
///   step made a heading;
/// - from [`sections_three_deep`]: a section three deep; a heading
///   removed after sections at three depths that ran on to it; a section
///   copied with one of its steps, named first; a section put in with a
///   step after it, holding nothing, and one at the end of a section
///   that ends at its heading;
/// - notes on a step and on a loop that go.
///
/// Its steps hold every kind a step does, and one has every field set,
/// as does a resource in one.
fn golden() -> Show {
    let (mut plan, [song, note, reading]) = plan();
    let welcome = plan
        .add_note(&[NoteOn::Step(note)], "Greet visitors")
        .unwrap();
    let parking = plan
        .add_note(&[NoteOn::Step(song)], "Move the blue car")
        .unwrap();
    // Loops for the edits to cross and to carry, so how they carry steps
    // matters: one over the song and the note, one over two prayers, one
    // over a hymn and its chorus.
    plan.loop_over(song, note).unwrap();
    let first = plan.insert(3, "Prayer", Action::Note);
    let second = plan.insert(4, "Amen", Action::Note);
    plan.loop_over(first, second).unwrap();
    let hymn = plan.insert(5, "Hymn", Action::Note);
    let chorus = plan.insert(6, "Chorus", Action::Note);
    // Until a time, ending sharp. No command sets a span's flow, so only
    // the header can hold this one; cut down to one step, its ending must
    // go too.
    let hymns = plan.loop_over(hymn, chorus).unwrap();
    let until = Flow {
        repeat: Repeat::Until(TimeOfDay::parse("10:45").unwrap()),
        ends: Ending::Sharp,
        ..Flow::default()
    };
    plan.set_flow(hymns, until).unwrap();
    // Sections for the edits to land in, take apart and copy: two that
    // run on to the next, and one that ends at its last row, with the
    // plan going on after it and a loop attached to it.
    let music = plan.section("Music", None);
    let gathering = plan.push("Gathering", Action::Note);
    let praise = plan.push("Praise", Action::Note);
    let readings = plan.section("Readings", None);
    let lesson = plan.push("First lesson", Action::Note);
    plan.push("Second lesson", Action::Note);
    let psalms = plan
        .apply_command(PlanCommand::CreateSectionWithSteps {
            name: "Psalms".into(),
            steps: vec![
                Step::new("Psalm 23", Action::Note),
                Step::new("Psalm 100", Action::Note),
            ],
            at: Place {
                index: plan.len(),
                section: None,
            },
        })
        .unwrap()
        .section
        .unwrap();
    plan.loop_section(psalms).unwrap();
    // After it, at the plan's own level: a loop of three to move about
    // in, a drawn order, and a step to move beside them. A join crosses
    // the heading between the music and the readings.
    let lords = plan.push("Lord's Prayer", Action::Note);
    let gloria = plan.push("Gloria", Action::Note);
    let doxology = plan.push("Doxology", Action::Note);
    let prayers = plan.loop_over(lords, doxology).unwrap();
    let kyrie = plan.push("Kyrie", Action::Note);
    let sanctus = plan.push("Sanctus", Action::Note);
    let agnus = plan.push("Agnus Dei", Action::Note);
    plan.shuffle_over(kyrie, agnus).unwrap();
    let blessing = plan.push("Blessing", Action::Note);
    plan.join_over(praise, lesson).unwrap();
    // And two steps joined, at the plan's end.
    let recessional = plan.push("Recessional", Action::Note);
    let postlude = plan.push("Postlude", Action::Note);
    plan.join_over(recessional, postlude).unwrap();
    // Notes on a step that goes: one on it alone goes too, and one on it
    // and a loop stays on the loop, until the loop goes.
    plan.add_note(&[NoteOn::Step(reading)], "Lectern light")
        .unwrap();
    plan.add_note(
        &[NoteOn::Step(reading), NoteOn::Span(prayers)],
        "Bring the cards",
    )
    .unwrap();
    let mut show = Show::new(at(0), Some(PlanRef::new(Some("sunday.json".into()), plan))).unwrap();
    let place = |index| Place {
        index,
        section: None,
    };
    let n = std::cell::Cell::new(0);
    // The next event, `early` before its turn.
    let record_at = |show: &mut Show, kind: EventKind, early: Duration| {
        n.set(n.get() + 1);
        show.record(nth(n.get()) - early, kind).unwrap();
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
    let edit = |show: &mut Show, command: PlanCommand| record(show, EventKind::Edited { command });
    // At the plan's end, once the first edit's three steps are in.
    let word = place(end(&show, &[]) + 3);
    let edits = [
        PlanCommand::InsertSteps {
            steps: vec![
                Step::new("Offering", Action::Note),
                Step::new(
                    "Notices",
                    Action::Live {
                        hint: Some(
                            Query::new("notices")
                                .with_kind(Kind::Video)
                                .with_source(SourceId::new("test").unwrap())
                                .with_folder(FolderPath::new("Media").child("Notices"))
                                .with_limit(5),
                        ),
                        shown: vec![resource("found")],
                    },
                ),
                Step::new(
                    "Anthem",
                    Action::Show {
                        resource: resource("anthem"),
                    },
                ),
            ],
            at: place(1),
        },
        PlanCommand::CreateSectionWithSteps {
            name: "Word".into(),
            steps: vec![Step::new("Sermon", Action::Blank)],
            at: word,
        },
        // The prayers, with their loop wholly among them: stripped, the
        // loop is taken away; whole or cut loose, it would go with them.
        PlanCommand::MoveSteps {
            ids: vec![first, second],
            to: place(0),
            how: Carry::Stripped,
        },
        // The hymn and its chorus, whole and then cut loose: their loop
        // goes with them both times.
        PlanCommand::MoveSteps {
            ids: vec![hymn, chorus],
            to: place(0),
            how: Carry::Whole,
        },
        PlanCommand::MoveSteps {
            ids: vec![hymn, chorus],
            to: place(4),
            how: Carry::CutLoose,
        },
        PlanCommand::RemoveSteps { ids: vec![reading] },
        PlanCommand::DuplicateSteps { ids: vec![song] },
        // With their loop wholly among them: the copies get a loop of
        // their own.
        PlanCommand::DuplicateSteps {
            ids: vec![hymn, chorus],
        },
        PlanCommand::RenameStep {
            id: song,
            label: "Opening song".into(),
        },
        PlanCommand::SetStepSound {
            id: song,
            sound: Some(Box::new(StepSound::new(resource("bell")))),
        },
        PlanCommand::SetStepSound {
            id: song,
            sound: None,
        },
        PlanCommand::SetStepSound {
            id: song,
            sound: Some(Box::new(StepSound::new(resource("chime")))),
        },
        PlanCommand::SetTitle {
            title: "Sunday, again".into(),
        },
        PlanCommand::SetStarts {
            starts: TimeOfDay::parse("10:30"),
        },
        PlanCommand::SetStarts { starts: None },
        PlanCommand::SetStarts {
            starts: TimeOfDay::parse("11:00"),
        },
        PlanCommand::SetTarget {
            target: Some(Duration::from_secs(6000)),
        },
        PlanCommand::SetTarget { target: None },
        PlanCommand::SetTarget {
            target: Some(Duration::from_secs(4800)),
        },
        PlanCommand::SetTemplate { template: true },
        PlanCommand::SetNoteText {
            id: welcome,
            text: "Greet everyone".into(),
        },
        PlanCommand::RemoveNote { id: parking },
    ];
    for command in edits {
        edit(&mut show, command);
    }
    let section = first_named(&show, "Word");
    let copy = show.plan().unwrap();
    let mut sermon = copy.get(first_named(&show, "Sermon")).unwrap().clone();
    sermon.estimate = Some(Duration::from_secs(1800));
    let mut heading = copy.get(section).unwrap().clone();
    let Action::Section {
        budget,
        done_by,
        color,
        ..
    } = &mut heading.action
    else {
        unreachable!("the heading is a section's")
    };
    *budget = Some(Duration::from_secs(2400));
    *done_by = TimeOfDay::parse("11:45");
    *color = Some(3);
    edit(
        &mut show,
        PlanCommand::MoveSection {
            section,
            to: place(0),
        },
    );
    for step in [sermon, heading] {
        edit(
            &mut show,
            PlanCommand::ReplaceStep {
                step: Box::new(step),
            },
        );
    }

    // The loop's last step and the blessing, the step landing back
    // beside the loop's others: the loop stays as it was, crossed by
    // nothing.
    let ids = vec![doxology, blessing];
    let to = place(after(&show, &ids, gloria));
    edit(
        &mut show,
        PlanCommand::MoveSteps {
            ids,
            to,
            how: Carry::Whole,
        },
    );
    // About inside the loop: it crosses nothing.
    let to = place(after(&show, &[lords], gloria));
    edit(
        &mut show,
        PlanCommand::MoveSteps {
            ids: vec![lords],
            to,
            how: Carry::Whole,
        },
    );
    // Steps with each kind a step holds, into the psalms at their end,
    // which they grow to take in.
    let index = after(&show, &[], first_named(&show, "Psalm 100"));
    edit(
        &mut show,
        PlanCommand::InsertSteps {
            steps: steps_of_every_kind(blessing).into(),
            at: Place {
                index,
                section: Some(psalms),
            },
        },
    );
    // Into the readings, between their steps.
    let index = after(&show, &[gathering], lesson);
    edit(
        &mut show,
        PlanCommand::MoveSteps {
            ids: vec![gathering],
            to: Place {
                index,
                section: Some(readings),
            },
            how: Carry::Whole,
        },
    );
    // The join's last step, cut loose: left with one step, it goes.
    let to = place(end(&show, &[lesson]));
    edit(
        &mut show,
        PlanCommand::MoveSteps {
            ids: vec![lesson],
            to,
            how: Carry::CutLoose,
        },
    );
    // The psalms' last row, out of them into the music, at its start:
    // the psalms end at the row before it.
    let antiphon = first_named(&show, "Antiphon");
    let index = after(&show, &[antiphon], music);
    edit(
        &mut show,
        PlanCommand::MoveSteps {
            ids: vec![antiphon],
            to: Place {
                index,
                section: Some(music),
            },
            how: Carry::CutLoose,
        },
    );
    // And their new last row, removed: they end at the row before it.
    let silence = first_named(&show, "Silence");
    edit(&mut show, PlanCommand::RemoveSteps { ids: vec![silence] });
    // The readings' heading: their own steps stay, in the music, which
    // ran on to it.
    edit(
        &mut show,
        PlanCommand::RemoveSteps {
            ids: vec![readings],
        },
    );
    // The psalms, with all they hold and their loop; then the original's
    // last step, which they grow to take in.
    edit(&mut show, PlanCommand::DuplicateSteps { ids: vec![psalms] });
    let response = first_named(&show, "Response");
    edit(
        &mut show,
        PlanCommand::DuplicateSteps {
            ids: vec![response],
        },
    );
    // Every step of the copy, out of it and stripped: its loop is
    // attached to it, not among them, so it stays.
    let copy = last_named(&show, "Psalms");
    let ids: Vec<StepId> = show
        .plan()
        .unwrap()
        .carried(copy)
        .into_iter()
        .filter(|id| *id != copy)
        .collect();
    let to = place(end(&show, &ids));
    edit(
        &mut show,
        PlanCommand::MoveSteps {
            ids,
            to,
            how: Carry::Stripped,
        },
    );
    // Into the drawn order, which takes it in; then its last step, cut
    // loose, leaving three.
    let to = place(after(&show, &[], kyrie));
    edit(
        &mut show,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Benedictus", Action::Note)],
            at: to,
        },
    );
    let to = place(end(&show, &[agnus]));
    edit(
        &mut show,
        PlanCommand::MoveSteps {
            ids: vec![agnus],
            to,
            how: Carry::CutLoose,
        },
    );
    // The drawn order, carried whole, then copied: the copies come in a
    // drawn order of their own.
    let drawn = vec![kyrie, first_named(&show, "Benedictus"), sanctus];
    let to = place(end(&show, &drawn));
    edit(
        &mut show,
        PlanCommand::MoveSteps {
            ids: drawn.clone(),
            to,
            how: Carry::Whole,
        },
    );
    edit(&mut show, PlanCommand::DuplicateSteps { ids: drawn });
    // The join's last step and a step after it, landing back beside its
    // first: lifted, the join was left with one step and went, and it is
    // put back as it was.
    let ids = vec![postlude, agnus];
    let to = place(after(&show, &ids, recessional));
    edit(
        &mut show,
        PlanCommand::MoveSteps {
            ids,
            to,
            how: Carry::Whole,
        },
    );
    // Copied, the copies are joined too.
    edit(
        &mut show,
        PlanCommand::DuplicateSteps {
            ids: vec![recessional, postlude],
        },
    );
    // The prayers stripped of their loop, and the note on it goes.
    let ids = vec![gloria, lords, doxology];
    let to = place(end(&show, &ids));
    edit(
        &mut show,
        PlanCommand::MoveSteps {
            ids,
            to,
            how: Carry::Stripped,
        },
    );
    // The join's first step removed: left with one step, it goes.
    edit(
        &mut show,
        PlanCommand::RemoveSteps {
            ids: vec![recessional],
        },
    );
    // Into the emptied copy, which holds it; then the copy's heading,
    // removed: the psalms before it end at their last row, so they
    // don't take its step in, which stays at the plan's level.
    let index = after(&show, &[], copy);
    edit(
        &mut show,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Magnificat", Action::Note)],
            at: Place {
                index,
                section: Some(copy),
            },
        },
    );
    edit(&mut show, PlanCommand::RemoveSteps { ids: vec![copy] });
    // The psalms, into the Word at its end: one level in, and the Word
    // holds them. The music, which ran on to their heading, now runs on
    // to the plan's end.
    let sermon = first_named(&show, "Sermon");
    let moved = show.plan().unwrap().carried(psalms);
    let index = after(&show, &moved, sermon);
    edit(
        &mut show,
        PlanCommand::MoveSection {
            section: psalms,
            to: Place {
                index,
                section: Some(section),
            },
        },
    );
    // Copied there, as far in, and the Word grows to take the copy in.
    edit(&mut show, PlanCommand::DuplicateSteps { ids: vec![psalms] });
    // Into the copy at its end, where the Word ends too: both grow.
    let copy = last_named(&show, "Psalms");
    let index = after(&show, &[], show.plan().unwrap().last_of(copy).unwrap());
    edit(
        &mut show,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Te Deum", Action::Note)],
            at: Place {
                index,
                section: Some(copy),
            },
        },
    );
    // An empty section put in at the plan's end, in the music, which runs
    // on to there: what it came with of a last row and how far in it is
    // are not kept. Then removed, the music runs on to the plan's end
    // again.
    let offertory = Step::new(
        "Offertory",
        Action::Section {
            budget: None,
            depth: 2,
            last: Some(blessing),
            done_by: None,
            color: None,
        },
    );
    let index = end(&show, &[]);
    edit(
        &mut show,
        PlanCommand::InsertSteps {
            steps: vec![offertory],
            at: Place {
                index,
                section: Some(music),
            },
        },
    );
    let offertory = first_named(&show, "Offertory");
    edit(
        &mut show,
        PlanCommand::RemoveSteps {
            ids: vec![offertory],
        },
    );
    // A section after the music, holding a step and then a section; its
    // heading removed, the music takes in its step, and the section in it
    // comes out to where it was.
    let to = place(end(&show, &[]));
    edit(
        &mut show,
        PlanCommand::CreateSectionWithSteps {
            name: "Thanksgiving".into(),
            steps: vec![Step::new("Alleluia", Action::Note)],
            at: to,
        },
    );
    let thanksgiving = first_named(&show, "Thanksgiving");
    let index = end(&show, &[]);
    edit(
        &mut show,
        PlanCommand::InsertSteps {
            steps: vec![Step::new(
                "Hymns",
                Action::Section {
                    budget: None,
                    depth: 0,
                    last: None,
                    done_by: None,
                    color: None,
                },
            )],
            at: Place {
                index,
                section: Some(thanksgiving),
            },
        },
    );
    edit(
        &mut show,
        PlanCommand::RemoveSteps {
            ids: vec![thanksgiving],
        },
    );
    spans_cut_down(&mut show, &edit);
    sections_three_deep(&mut show, &edit);
    record(&mut show, EventKind::Ended);
    show
}

/// Edits to the end of [`golden`] that take spans apart. The hymn's
/// loops both run until a time and end sharp. The copy's is grown to
/// three steps and a heading, its last step removed from after the
/// heading, its first step and then its last copied alone, the first's
/// copy carried out, and its last step removed, leaving one. The
/// original's is carried into the psalms, a step in it is made a heading
/// that cuts the psalms short, and it is copied twice: one copy left with
/// one step by its first step removed; the other kept whole by a section
/// holding its last moved past an empty one, then left with one step by
/// that section moved away. Then its steps are carried out stripped.
/// Then drawn orders older and newer than a looped section's loop are
/// carried to its start and its end, and the newer's last step is
/// removed, leaving two. Last, the copied join's last step is made a
/// heading.
fn spans_cut_down(show: &mut Show, edit: &impl Fn(&mut Show, PlanCommand)) {
    let place = |index| Place {
        index,
        section: None,
    };
    // The step `id` made a heading at the plan's own level.
    let heading = |show: &Show, id: StepId| {
        let mut step = show.plan().unwrap().get(id).unwrap().clone();
        step.action = Action::Section {
            budget: None,
            depth: 0,
            last: None,
            done_by: None,
            color: None,
        };
        PlanCommand::ReplaceStep {
            step: Box::new(step),
        }
    };
    let hymn = last_named(show, "Hymn");
    let chorus = last_named(show, "Chorus");
    // Into the copy's loop, between its steps, a step and an empty
    // section: it holds three steps, with a heading before its last.
    let to = place(after(show, &[], hymn));
    edit(
        show,
        PlanCommand::InsertSteps {
            steps: vec![
                Step::new("Sursum corda", Action::Note),
                Step::new(
                    "Preface",
                    Action::Section {
                        budget: None,
                        depth: 0,
                        last: None,
                        done_by: None,
                        color: None,
                    },
                ),
            ],
            at: to,
        },
    );
    // Its last step removed: it ends at the step before, past the
    // heading, which a span never ends at.
    edit(show, PlanCommand::RemoveSteps { ids: vec![chorus] });
    // Its first step alone, copied: the copy lands inside it, and no
    // loop is made for the copy, as the loop's last step isn't copied.
    edit(show, PlanCommand::DuplicateSteps { ids: vec![hymn] });
    // And its last step alone: the copy lands after it, outside it, and
    // again no loop is made for the copy.
    let sursum = first_named(show, "Sursum corda");
    edit(show, PlanCommand::DuplicateSteps { ids: vec![sursum] });
    // The copied hymn, cut loose: the loop holds two steps again.
    let plan = show.plan().unwrap();
    let copy = plan.steps()[plan.position(hymn).unwrap() + 1].id;
    edit(
        show,
        PlanCommand::MoveSteps {
            ids: vec![copy],
            to: place(0),
            how: Carry::CutLoose,
        },
    );
    // Its last step removed again: left with one step, as when carried
    // out, it comes once, so it ends as usual too, and goes.
    edit(show, PlanCommand::RemoveSteps { ids: vec![sursum] });
    // The original's steps, whole into the psalms between two of
    // theirs: the loop goes with them, inside the psalms' own.
    // The hymn is the step before its chorus: the copy of the other
    // hymn is first now.
    let chorus = first_named(show, "Chorus");
    let plan = show.plan().unwrap();
    let hymn = plan.steps()[plan.position(chorus).unwrap() - 1].id;
    let psalms = first_named(show, "Psalms");
    let ids = vec![hymn, chorus];
    let to = Place {
        index: after(show, &ids, first_named(show, "Psalm 100")),
        section: Some(psalms),
    };
    edit(
        show,
        PlanCommand::MoveSteps {
            ids: ids.clone(),
            to,
            how: Carry::Whole,
        },
    );
    // A step between them, in the loop; then made a heading at the
    // plan's level, which ends the psalms and the Word there. The
    // psalms' loop, half over the hymn's, goes: it is the newer.
    let to = Place {
        index: after(show, &[], hymn),
        section: Some(psalms),
    };
    edit(
        show,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Lift up your hearts", Action::Note)],
            at: to,
        },
    );
    edit(
        show,
        heading(show, first_named(show, "Lift up your hearts")),
    );
    // Both its steps copied, beside the chorus, with a copy of the loop
    // over them; the copied hymn removed, the copy is left with one step,
    // its last, and goes.
    let next = |show: &Show, row: StepId, by: usize| {
        let plan = show.plan().unwrap();
        plan.steps()[plan.position(row).unwrap() + by].id
    };
    edit(show, PlanCommand::DuplicateSteps { ids: ids.clone() });
    edit(
        show,
        PlanCommand::RemoveSteps {
            ids: vec![next(show, chorus, 1)],
        },
    );
    // Copied again, and a step put between the copied hymn and the copied
    // chorus made a section shut at the chorus.
    edit(show, PlanCommand::DuplicateSteps { ids: ids.clone() });
    let copied = next(show, chorus, 2);
    let lift = first_named(show, "Lift up your hearts");
    let to = Place {
        index: after(show, &[], next(show, chorus, 1)),
        section: Some(lift),
    };
    edit(
        show,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Gradual", Action::Note)],
            at: to,
        },
    );
    let mut gradual = show
        .plan()
        .unwrap()
        .get(first_named(show, "Gradual"))
        .unwrap()
        .clone();
    gradual.action = Action::Section {
        budget: None,
        depth: 1,
        last: Some(copied),
        done_by: None,
        color: None,
    };
    edit(
        show,
        PlanCommand::ReplaceStep {
            step: Box::new(gradual),
        },
    );
    // An empty section put in before it, and it moved to before that:
    // the copies lie together as they did, so the copy stays as it was.
    let silence = Action::Section {
        budget: None,
        depth: 1,
        last: None,
        done_by: None,
        color: None,
    };
    edit(
        show,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Silence", silence)],
            at: Place {
                index: after(show, &[], next(show, chorus, 1)),
                section: Some(lift),
            },
        },
    );
    let gradual = first_named(show, "Gradual");
    let carried = show.plan().unwrap().carried(gradual);
    edit(
        show,
        PlanCommand::MoveSection {
            section: gradual,
            to: Place {
                index: after(show, &carried, next(show, chorus, 1)),
                section: Some(lift),
            },
        },
    );
    // Moved away with the copied chorus, the section leaves the copy one
    // step, its first, so it goes too.
    edit(
        show,
        PlanCommand::MoveSection {
            section: gradual,
            to: place(0),
        },
    );
    // Both its steps, stripped: the loop is wholly among them, as the
    // heading between them isn't carried, so it is taken away.
    edit(
        show,
        PlanCommand::MoveSteps {
            ids,
            to: place(0),
            how: Carry::Stripped,
        },
    );
    // Drawn orders inside the copied psalms' loop, each beginning or
    // ending where it does: inside it, so both stay, whichever is the
    // newer. First the copied drawn order, whole to their start, then a
    // step before it there.
    let drawn = vec![
        last_named(show, "Kyrie"),
        last_named(show, "Benedictus"),
        last_named(show, "Sanctus"),
    ];
    let psalms = last_named(show, "Psalms");
    let to = Place {
        index: after(show, &drawn, psalms),
        section: Some(psalms),
    };
    edit(
        show,
        PlanCommand::MoveSteps {
            ids: drawn,
            to,
            how: Carry::Whole,
        },
    );
    let to = Place {
        index: after(show, &[], psalms),
        section: Some(psalms),
    };
    edit(
        show,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Introit", Action::Note)],
            at: to,
        },
    );
    // The original drawn order, older than the loop, whole to their end.
    let drawn = vec![
        last_named(show, "Kyrie"),
        last_named(show, "Benedictus"),
        last_named(show, "Sanctus"),
    ];
    let last = show.plan().unwrap().last_of(psalms).unwrap();
    let to = Place {
        index: after(show, &drawn, last),
        section: Some(psalms),
    };
    edit(
        show,
        PlanCommand::MoveSteps {
            ids: drawn,
            to,
            how: Carry::Whole,
        },
    );
    // The copied drawn order copied again, newer than the loop: to their
    // start, and then to their end.
    let ids = vec![
        first_named(show, "Kyrie"),
        first_named(show, "Benedictus"),
        first_named(show, "Sanctus"),
    ];
    edit(show, PlanCommand::DuplicateSteps { ids: ids.clone() });
    let plan = show.plan().unwrap();
    let at = plan.position(*ids.last().unwrap()).unwrap();
    let copy: Vec<StepId> = plan.steps()[at + 1..at + 4]
        .iter()
        .map(|step| step.id)
        .collect();
    for to in [
        after(show, &copy, psalms),
        after(show, &copy, show.plan().unwrap().last_of(psalms).unwrap()),
    ] {
        edit(
            show,
            PlanCommand::MoveSteps {
                ids: copy.clone(),
                to: Place {
                    index: to,
                    section: Some(psalms),
                },
                how: Carry::Whole,
            },
        );
    }
    // The newer copy's last step removed: left with two steps, it keeps
    // its draw, so the removal isn't refused for ending it.
    edit(show, PlanCommand::RemoveSteps { ids: vec![copy[2]] });
    // The copied join's last step made a heading: a join ends at a step,
    // so it goes.
    edit(show, heading(show, last_named(show, "Postlude")));
}

/// Edits to the end of [`golden`] that nest sections three deep in the
/// hymns, which run on to the plan's end, take one out after them, copy
/// a section with one of its steps, and put sections in among steps.
fn sections_three_deep(show: &mut Show, edit: &impl Fn(&mut Show, PlanCommand)) {
    let section = |name: &str| {
        Step::new(
            name,
            Action::Section {
                budget: None,
                depth: 0,
                last: None,
                done_by: None,
                color: None,
            },
        )
    };
    let at_end = |show: &Show, section| Place {
        index: end(show, &[]),
        section,
    };
    // A section in the hymns, one in that, and a step in that: each at
    // the end, where every section around grows to take it in, and the
    // innermost as far in as a section goes.
    let hymns = first_named(show, "Hymns");
    let to = at_end(show, Some(hymns));
    edit(
        show,
        PlanCommand::InsertSteps {
            steps: vec![section("Commission")],
            at: to,
        },
    );
    let commission = first_named(show, "Commission");
    let to = at_end(show, Some(commission));
    edit(
        show,
        PlanCommand::InsertSteps {
            steps: vec![section("Dismissal")],
            at: to,
        },
    );
    let dismissal = first_named(show, "Dismissal");
    let to = at_end(show, Some(dismissal));
    edit(
        show,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Go in peace", Action::Note)],
            at: to,
        },
    );
    // A section after them, its heading then removed: the hymns, at its
    // level, take its step in, not the sections in them that ran on to
    // it too.
    let to = at_end(show, None);
    edit(
        show,
        PlanCommand::CreateSectionWithSteps {
            name: "Fellowship".into(),
            steps: vec![Step::new("Coffee", Action::Note)],
            at: to,
        },
    );
    let fellowship = first_named(show, "Fellowship");
    edit(
        show,
        PlanCommand::RemoveSteps {
            ids: vec![fellowship],
        },
    );
    // The innermost section's step and the section, named in that
    // order: each row is copied once, in the plan's order.
    let go = first_named(show, "Go in peace");
    edit(
        show,
        PlanCommand::DuplicateSteps {
            ids: vec![go, dismissal],
        },
    );
    // A section and a step put in together, at the plan's level: the
    // section holds nothing, and the step is after it.
    let to = at_end(show, None);
    edit(
        show,
        PlanCommand::InsertSteps {
            steps: vec![
                section("Communion"),
                Step::new(
                    "Bread",
                    Action::Show {
                        resource: resource_with_every_field(),
                    },
                ),
            ],
            at: to,
        },
    );
    // An empty section put in at the end of that one, which ends at its
    // heading, with the step after it: it ends where that one does.
    let communion = first_named(show, "Communion");
    let to = Place {
        index: after(show, &[], communion),
        section: Some(communion),
    };
    edit(
        show,
        PlanCommand::InsertSteps {
            steps: vec![section("Grace")],
            at: to,
        },
    );
}

/// A resource with every field set, each written out, so a new one
/// doesn't build until it is set here.
fn resource_with_every_field() -> Resource {
    let source = SourceId::new("test").unwrap();
    Resource {
        id: ResourceId::new(&source, "loaf"),
        title: "Loaf".into(),
        subtitle: Some("Baked this morning".into()),
        kind: Kind::Image,
        location: Location::File("/media/loaf.png".into()),
        folder: Some(FolderPath::new("Media").child("Table")),
        tags: vec!["bread".into(), "communion".into()],
        meta: [(Resource::DURATION.to_string(), "30".to_string())].into(),
    }
}

/// Steps with each kind a step holds, the first with every field set,
/// for a show's edit to put in; `until` is the step a sound keeps going
/// to.
fn steps_of_every_kind(until: StepId) -> [Step; 4] {
    let fade = |fade_in, fade_out| Fade {
        fade_in: FadeTime::from_secs(fade_in),
        fade_out: FadeTime::from_secs(fade_out),
    };
    let flow = |repeat, ends| Flow {
        repeat,
        ends,
        ..Flow::default()
    };
    // Every field written out, so a new one doesn't build until it is
    // set here.
    let every = Step {
        id: StepId(0),
        label: "Psalm 150".into(),
        action: Action::Show {
            resource: resource("text psalm"),
        },
        estimate: Some(Duration::from_secs(240)),
        flow: flow(
            Repeat::Until(TimeOfDay::parse("10:45").unwrap()),
            Ending::Step,
        ),
        sound: Some(StepSound {
            resource: resource("audio organ"),
            from: 2,
            until: Some(until),
            meets: Meets::Under,
        }),
        picture: Picture::File(resource("file dawn")),
        layout: Layout::Beside(resource("file verse")),
        silent: true,
        fade: fade(2, 3),
        sound_fade: Some(fade(1, 4)),
        look: Some(LookChange {
            background: Some(Rgb([0, 0, 64])),
            image: Some("/media/dawn.png".into()),
            no_image: true,
            text: Some(Rgb([255, 255, 240])),
            font: Some("Gentium".into()),
            max_size: Some(96),
            min_size: Some(24),
            dim: Some(40),
            reference: Some(false),
        }),
        filled: true,
    };
    let mut response = Step::new("Response", Action::Note);
    response.flow = flow(Repeat::Times(3), Ending::Round);
    response.sound = Some(StepSound {
        until: Some(until),
        meets: Meets::Cut,
        ..StepSound::new(resource("audio bell"))
    });
    response.picture = Picture::Keep;
    response.layout = Layout::LowerThird(resource("file banner"));
    let mut silence = Step::new("Silence", Action::Blank);
    silence.flow = flow(Repeat::Forever, Ending::Round);
    silence.picture = Picture::Black;
    let mut antiphon = Step::new("Antiphon", Action::Note);
    antiphon.flow = flow(
        Repeat::Until(TimeOfDay::parse("11:00").unwrap()),
        Ending::Sharp,
    );
    [every, response, silence, antiphon]
}

/// The id of the first row labelled `label` in `show`'s copy of its plan.
fn first_named(show: &Show, label: &str) -> StepId {
    let steps = show.plan().unwrap().steps();
    steps.iter().find(|step| step.label == label).unwrap().id
}

/// The id of the last row labelled `label` in `show`'s copy of its plan.
fn last_named(show: &Show, label: &str) -> StepId {
    let steps = show.plan().unwrap().steps();
    steps.iter().rfind(|step| step.label == label).unwrap().id
}

/// Where the rows `ids` go in just after the row `row` of `show`'s copy,
/// as a [`Place`] counts: among the rows that stay.
fn after(show: &Show, ids: &[StepId], row: StepId) -> usize {
    let plan = show.plan().unwrap();
    let at = plan.position(row).unwrap() + 1;
    at - plan.steps()[..at]
        .iter()
        .filter(|step| ids.contains(&step.id))
        .count()
}

/// The end of `show`'s copy, among the rows that stay without `ids`.
fn end(show: &Show, ids: &[StepId]) -> usize {
    show.plan().unwrap().len() - ids.len()
}

/// What a show folds to, as JSON: the place, the return point, the
/// stage's black and the copy's rows after each event, with its timeline
/// read at the event's time, and the whole copy after each edit; then the
/// steps reached and the copy itself.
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
        let rows: Vec<(StepId, &str)> = replay
            .plan()
            .map(|plan| {
                plan.steps()
                    .iter()
                    .map(|step| (step.id, step.label.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        let edited = matches!(event.kind, EventKind::Edited { .. });
        after.push(serde_json::json!({
            "place": spot(replay.place(), event.at),
            "return_point": replay.return_point().map(|back| spot(back, event.at)),
            "black": replay.is_black(),
            "ended": replay.ended(),
            "rows": rows,
            // The whole copy after each edit, so a later edit can't hide
            // what an earlier one did.
            "plan": if edited { replay.plan() } else { None },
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
    // Each event reads as what it was written as...
    let again = read.to_jsonl().unwrap();
    let events = |bytes: &[u8]| {
        bytes
            .split(|b| *b == b'\n')
            .skip(1)
            .map(<[u8]>::to_vec)
            .collect::<Vec<_>>()
    };
    assert_eq!(events(&again), events(log));
    // ...and does what it did, after each one. The copy is compared as a
    // plan, so a plan read in a newer plan format still matches.
    let mut expected: serde_json::Value =
        serde_json::from_slice(include_bytes!("v1.folded.json")).unwrap();
    let mut folded = folded(&read);
    let plans = |folded: &mut serde_json::Value| {
        let mut plans = Vec::new();
        let mut take = |at: &mut serde_json::Value| {
            let plan = at["plan"].take();
            plans.push((!plan.is_null()).then(|| {
                // Each copy reads back as it was written: settling it
                // changes nothing. So a change to what settling keeps fails
                // at the edit that makes the shape it rules on, not only
                // once a later edit changes that shape.
                let (plan, settled) = Plan::from_json_reported(&plan.to_string()).unwrap();
                assert!(settled.is_empty(), "{settled:?}");
                plan
            }));
        };
        for after in folded["after"].as_array_mut().unwrap() {
            take(after);
        }
        take(folded);
        plans
    };
    let copies = plans(&mut folded);
    assert_eq!(copies, plans(&mut expected));
    assert_eq!(folded, expected);
    // Each edit changes the copy, so none is pinned only by its own line.
    // And how a move carries is pinned against each other carry: across
    // the log, each carry does something another would not (refused, or a
    // different copy), save whole against cut loose, which carry alike
    // wherever whole is accepted.
    let carries = [Carry::Whole, Carry::CutLoose, Carry::Stripped];
    let mut before = &read.plan_ref().unwrap().plan;
    let mut differs = std::collections::BTreeSet::new();
    for (event, copy) in read.events().iter().zip(&copies) {
        let Some(copy) = copy else { continue };
        assert_ne!(copy, before, "{:?} changes nothing", event.kind);
        if let EventKind::Edited {
            command: PlanCommand::MoveSteps { ids, to, how },
        } = &event.kind
        {
            for other in carries {
                let mut plan = before.clone();
                let moved = plan.apply_command(PlanCommand::MoveSteps {
                    ids: ids.clone(),
                    to: *to,
                    how: other,
                });
                if moved.is_err() || plan != *copy {
                    differs.insert(format!("{how:?} not {other:?}"));
                }
            }
        }
        before = copy;
    }
    let every: std::collections::BTreeSet<String> = carries
        .iter()
        .flat_map(|how| {
            carries
                .iter()
                .map(move |other| format!("{how:?} not {other:?}"))
        })
        .filter(|pair| {
            ![
                "Whole not Whole",
                "CutLoose not CutLoose",
                "Stripped not Stripped",
                "Whole not CutLoose",
            ]
            .contains(&pair.as_str())
        })
        .collect();
    assert_eq!(differs, every);
    // It holds every kind there is, of events, edits, origins, carries,
    // positions, actions and the kinds steps hold, and resources' kinds
    // and locations.
    let held: std::collections::BTreeSet<String> =
        read.events().iter().flat_map(names_in).collect();
    assert_eq!(held, every_name());
}
