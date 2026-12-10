//! A long run of edits, each pinned by the plan it makes: the rules a
//! command keeps to as it changes a plan, met one after another on a plan
//! with loops, joins, a drawn order, sections and notes.
//!
//! `edit_run.json` beside this file holds the plan after each edit. A
//! change to what a command does shows as a difference there; when it is
//! meant, write the file again with the ignored test below and read the
//! diff. A show's log doesn't hang on these rules: each edit in it holds
//! the plan it made (ADR 11).

use std::cell::RefCell;
use std::time::Duration;

use lantern_resource::{FolderPath, Kind, Location, Query, Resource, ResourceId, SourceId};
use lantern_showman::{FadeTime, LookChange, Rgb};

use crate::timing::TimeOfDay;
use crate::{
    Action, Carry, Ending, Fade, Flow, Layout, Meets, NoteId, NoteOn, Picture, Place, Plan,
    PlanCommand, Repeat, Step, StepId, StepSound,
};

/// A resource called `title`: of the kind its title starts with (a video,
/// a sound, inline text, a picture on disk, a document, a presentation, a
/// web page or another kind), else a picture.
pub(crate) fn resource(title: &str) -> Resource {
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

/// The rows and notes of [`served_plan`] the run's edits name.
struct Named {
    song: StepId,
    note: StepId,
    reading: StepId,
    welcome: NoteId,
    parking: NoteId,
    first: StepId,
    second: StepId,
    hymn: StepId,
    chorus: StepId,
    music: StepId,
    gathering: StepId,
    readings: StepId,
    lesson: StepId,
    psalms: StepId,
    lords: StepId,
    gloria: StepId,
    doxology: StepId,
    kyrie: StepId,
    sanctus: StepId,
    agnus: StepId,
    blessing: StepId,
    recessional: StepId,
    postlude: StepId,
}

/// The plan the run starts from: a song, a note and a reading, then
/// loops, sections, a drawn order and joins, with notes on them.
pub(crate) fn served_plan() -> Plan {
    start().0
}

/// [`served_plan`], and the rows and notes in it the run names.
fn start() -> (Plan, Named) {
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
    let named = Named {
        song,
        note,
        reading,
        welcome,
        parking,
        first,
        second,
        hymn,
        chorus,
        music,
        gathering,
        readings,
        lesson,
        psalms,
        lords,
        gloria,
        doxology,
        kyrie,
        sanctus,
        agnus,
        blessing,
        recessional,
        postlude,
    };
    (plan, named)
}

/// Every edit of the run, in order, each with the plan it makes. It opens
/// with a step carried out of a loop, cut loose, and the target set; then
/// it meets:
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
pub(crate) fn edit_run() -> Vec<(PlanCommand, Plan)> {
    let (
        mut plan,
        Named {
            song,
            note,
            reading,
            welcome,
            parking,
            first,
            second,
            hymn,
            chorus,
            music,
            gathering,
            readings,
            lesson,
            psalms,
            lords,
            gloria,
            doxology,
            kyrie,
            sanctus,
            agnus,
            blessing,
            recessional,
            postlude,
        },
    ) = start();
    let run = RefCell::new(Vec::new());
    let edit = |plan: &mut Plan, command: PlanCommand| {
        plan.apply_command(command.clone())
            .unwrap_or_else(|error| panic!("{command:?}: {error}"));
        run.borrow_mut().push((command, plan.clone()));
    };
    let place = |index| Place {
        index,
        section: None,
    };
    // Out of the loop over the song and the note: carried whole it would
    // be refused; cut loose, the loop is left with one step and goes.
    edit(
        &mut plan,
        PlanCommand::MoveSteps {
            ids: vec![note],
            to: place(0),
            how: Carry::CutLoose,
        },
    );
    edit(
        &mut plan,
        PlanCommand::SetTarget {
            target: Some(Duration::from_millis(5_400_250)),
        },
    );
    // At the plan's end, once the first edit's three steps are in.
    let word = place(end(&plan, &[]) + 3);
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
        edit(&mut plan, command);
    }
    let section = first_named(&plan, "Word");
    let mut sermon = plan.get(first_named(&plan, "Sermon")).unwrap().clone();
    sermon.estimate = Some(Duration::from_secs(1800));
    let mut heading = plan.get(section).unwrap().clone();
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
        &mut plan,
        PlanCommand::MoveSection {
            section,
            to: place(0),
        },
    );
    for step in [sermon, heading] {
        edit(
            &mut plan,
            PlanCommand::ReplaceStep {
                step: Box::new(step),
            },
        );
    }

    // The loop's last step and the blessing, the step landing back
    // beside the loop's others: the loop stays as it was, crossed by
    // nothing.
    let ids = vec![doxology, blessing];
    let to = place(after(&plan, &ids, gloria));
    edit(
        &mut plan,
        PlanCommand::MoveSteps {
            ids,
            to,
            how: Carry::Whole,
        },
    );
    // About inside the loop: it crosses nothing.
    let to = place(after(&plan, &[lords], gloria));
    edit(
        &mut plan,
        PlanCommand::MoveSteps {
            ids: vec![lords],
            to,
            how: Carry::Whole,
        },
    );
    // Steps with each kind a step holds, into the psalms at their end,
    // which they grow to take in.
    let index = after(&plan, &[], first_named(&plan, "Psalm 100"));
    edit(
        &mut plan,
        PlanCommand::InsertSteps {
            steps: steps_of_every_kind(blessing).into(),
            at: Place {
                index,
                section: Some(psalms),
            },
        },
    );
    // Into the readings, between their steps.
    let index = after(&plan, &[gathering], lesson);
    edit(
        &mut plan,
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
    let to = place(end(&plan, &[lesson]));
    edit(
        &mut plan,
        PlanCommand::MoveSteps {
            ids: vec![lesson],
            to,
            how: Carry::CutLoose,
        },
    );
    // The psalms' last row, out of them into the music, at its start:
    // the psalms end at the row before it.
    let antiphon = first_named(&plan, "Antiphon");
    let index = after(&plan, &[antiphon], music);
    edit(
        &mut plan,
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
    let silence = first_named(&plan, "Silence");
    edit(&mut plan, PlanCommand::RemoveSteps { ids: vec![silence] });
    // The readings' heading: their own steps stay, in the music, which
    // ran on to it.
    edit(
        &mut plan,
        PlanCommand::RemoveSteps {
            ids: vec![readings],
        },
    );
    // The psalms, with all they hold and their loop; then the original's
    // last step, which they grow to take in.
    edit(&mut plan, PlanCommand::DuplicateSteps { ids: vec![psalms] });
    let response = first_named(&plan, "Response");
    edit(
        &mut plan,
        PlanCommand::DuplicateSteps {
            ids: vec![response],
        },
    );
    // Every step of the copy, out of it and stripped: its loop is
    // attached to it, not among them, so it stays.
    let copy = last_named(&plan, "Psalms");
    let ids: Vec<StepId> = plan
        .carried(copy)
        .into_iter()
        .filter(|id| *id != copy)
        .collect();
    let to = place(end(&plan, &ids));
    edit(
        &mut plan,
        PlanCommand::MoveSteps {
            ids,
            to,
            how: Carry::Stripped,
        },
    );
    // Into the drawn order, which takes it in; then its last step, cut
    // loose, leaving three.
    let to = place(after(&plan, &[], kyrie));
    edit(
        &mut plan,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Benedictus", Action::Note)],
            at: to,
        },
    );
    let to = place(end(&plan, &[agnus]));
    edit(
        &mut plan,
        PlanCommand::MoveSteps {
            ids: vec![agnus],
            to,
            how: Carry::CutLoose,
        },
    );
    // The drawn order, carried whole, then copied: the copies come in a
    // drawn order of their own.
    let drawn = vec![kyrie, first_named(&plan, "Benedictus"), sanctus];
    let to = place(end(&plan, &drawn));
    edit(
        &mut plan,
        PlanCommand::MoveSteps {
            ids: drawn.clone(),
            to,
            how: Carry::Whole,
        },
    );
    edit(&mut plan, PlanCommand::DuplicateSteps { ids: drawn });
    // The join's last step and a step after it, landing back beside its
    // first: lifted, the join was left with one step and went, and it is
    // put back as it was.
    let ids = vec![postlude, agnus];
    let to = place(after(&plan, &ids, recessional));
    edit(
        &mut plan,
        PlanCommand::MoveSteps {
            ids,
            to,
            how: Carry::Whole,
        },
    );
    // Copied, the copies are joined too.
    edit(
        &mut plan,
        PlanCommand::DuplicateSteps {
            ids: vec![recessional, postlude],
        },
    );
    // The prayers stripped of their loop, and the note on it goes.
    let ids = vec![gloria, lords, doxology];
    let to = place(end(&plan, &ids));
    edit(
        &mut plan,
        PlanCommand::MoveSteps {
            ids,
            to,
            how: Carry::Stripped,
        },
    );
    // The join's first step removed: left with one step, it goes.
    edit(
        &mut plan,
        PlanCommand::RemoveSteps {
            ids: vec![recessional],
        },
    );
    // Into the emptied copy, which holds it; then the copy's heading,
    // removed: the psalms before it end at their last row, so they
    // don't take its step in, which stays at the plan's level.
    let index = after(&plan, &[], copy);
    edit(
        &mut plan,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Magnificat", Action::Note)],
            at: Place {
                index,
                section: Some(copy),
            },
        },
    );
    edit(&mut plan, PlanCommand::RemoveSteps { ids: vec![copy] });
    // The psalms, into the Word at its end: one level in, and the Word
    // holds them. The music, which ran on to their heading, now runs on
    // to the plan's end.
    let sermon = first_named(&plan, "Sermon");
    let moved = plan.carried(psalms);
    let index = after(&plan, &moved, sermon);
    edit(
        &mut plan,
        PlanCommand::MoveSection {
            section: psalms,
            to: Place {
                index,
                section: Some(section),
            },
        },
    );
    // Copied there, as far in, and the Word grows to take the copy in.
    edit(&mut plan, PlanCommand::DuplicateSteps { ids: vec![psalms] });
    // Into the copy at its end, where the Word ends too: both grow.
    let copy = last_named(&plan, "Psalms");
    let index = after(&plan, &[], plan.last_of(copy).unwrap());
    edit(
        &mut plan,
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
    let index = end(&plan, &[]);
    edit(
        &mut plan,
        PlanCommand::InsertSteps {
            steps: vec![offertory],
            at: Place {
                index,
                section: Some(music),
            },
        },
    );
    let offertory = first_named(&plan, "Offertory");
    edit(
        &mut plan,
        PlanCommand::RemoveSteps {
            ids: vec![offertory],
        },
    );
    // A section after the music, holding a step and then a section; its
    // heading removed, the music takes in its step, and the section in it
    // comes out to where it was.
    let to = place(end(&plan, &[]));
    edit(
        &mut plan,
        PlanCommand::CreateSectionWithSteps {
            name: "Thanksgiving".into(),
            steps: vec![Step::new("Alleluia", Action::Note)],
            at: to,
        },
    );
    let thanksgiving = first_named(&plan, "Thanksgiving");
    let index = end(&plan, &[]);
    edit(
        &mut plan,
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
        &mut plan,
        PlanCommand::RemoveSteps {
            ids: vec![thanksgiving],
        },
    );
    spans_cut_down(&mut plan, &edit);
    sections_three_deep(&mut plan, &edit);
    run.into_inner()
}

/// Edits to the end of [`edit_run`] that take spans apart. The hymn's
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
fn spans_cut_down(plan: &mut Plan, edit: &impl Fn(&mut Plan, PlanCommand)) {
    let place = |index| Place {
        index,
        section: None,
    };
    // The step `id` made a heading at the plan's own level.
    let heading = |plan: &Plan, id: StepId| {
        let mut step = plan.get(id).unwrap().clone();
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
    let hymn = last_named(plan, "Hymn");
    let chorus = last_named(plan, "Chorus");
    // Into the copy's loop, between its steps, a step and an empty
    // section: it holds three steps, with a heading before its last.
    let to = place(after(plan, &[], hymn));
    edit(
        plan,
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
    edit(plan, PlanCommand::RemoveSteps { ids: vec![chorus] });
    // Its first step alone, copied: the copy lands inside it, and no
    // loop is made for the copy, as the loop's last step isn't copied.
    edit(plan, PlanCommand::DuplicateSteps { ids: vec![hymn] });
    // And its last step alone: the copy lands after it, outside it, and
    // again no loop is made for the copy.
    let sursum = first_named(plan, "Sursum corda");
    edit(plan, PlanCommand::DuplicateSteps { ids: vec![sursum] });
    // The copied hymn, cut loose: the loop holds two steps again.
    let copy = plan.steps()[plan.position(hymn).unwrap() + 1].id;
    edit(
        plan,
        PlanCommand::MoveSteps {
            ids: vec![copy],
            to: place(0),
            how: Carry::CutLoose,
        },
    );
    // Its last step removed again: left with one step, as when carried
    // out, it comes once, so it ends as usual too, and goes.
    edit(plan, PlanCommand::RemoveSteps { ids: vec![sursum] });
    // The original's steps, whole into the psalms between two of
    // theirs: the loop goes with them, inside the psalms' own.
    // The hymn is the step before its chorus: the copy of the other
    // hymn is first now.
    let chorus = first_named(plan, "Chorus");
    let hymn = plan.steps()[plan.position(chorus).unwrap() - 1].id;
    let psalms = first_named(plan, "Psalms");
    let ids = vec![hymn, chorus];
    let to = Place {
        index: after(plan, &ids, first_named(plan, "Psalm 100")),
        section: Some(psalms),
    };
    edit(
        plan,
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
        index: after(plan, &[], hymn),
        section: Some(psalms),
    };
    edit(
        plan,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Lift up your hearts", Action::Note)],
            at: to,
        },
    );
    edit(
        plan,
        heading(plan, first_named(plan, "Lift up your hearts")),
    );
    // Both its steps copied, beside the chorus, with a copy of the loop
    // over them; the copied hymn removed, the copy is left with one step,
    // its last, and goes.
    let next =
        |plan: &Plan, row: StepId, by: usize| plan.steps()[plan.position(row).unwrap() + by].id;
    edit(plan, PlanCommand::DuplicateSteps { ids: ids.clone() });
    edit(
        plan,
        PlanCommand::RemoveSteps {
            ids: vec![next(plan, chorus, 1)],
        },
    );
    // Copied again, and a step put between the copied hymn and the copied
    // chorus made a section shut at the chorus.
    edit(plan, PlanCommand::DuplicateSteps { ids: ids.clone() });
    let copied = next(plan, chorus, 2);
    let lift = first_named(plan, "Lift up your hearts");
    let to = Place {
        index: after(plan, &[], next(plan, chorus, 1)),
        section: Some(lift),
    };
    edit(
        plan,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Gradual", Action::Note)],
            at: to,
        },
    );
    let mut gradual = plan.get(first_named(plan, "Gradual")).unwrap().clone();
    gradual.action = Action::Section {
        budget: None,
        depth: 1,
        last: Some(copied),
        done_by: None,
        color: None,
    };
    edit(
        plan,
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
        plan,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Silence", silence)],
            at: Place {
                index: after(plan, &[], next(plan, chorus, 1)),
                section: Some(lift),
            },
        },
    );
    let gradual = first_named(plan, "Gradual");
    let carried = plan.carried(gradual);
    edit(
        plan,
        PlanCommand::MoveSection {
            section: gradual,
            to: Place {
                index: after(plan, &carried, next(plan, chorus, 1)),
                section: Some(lift),
            },
        },
    );
    // Moved away with the copied chorus, the section leaves the copy one
    // step, its first, so it goes too.
    edit(
        plan,
        PlanCommand::MoveSection {
            section: gradual,
            to: place(0),
        },
    );
    // Both its steps, stripped: the loop is wholly among them, as the
    // heading between them isn't carried, so it is taken away.
    edit(
        plan,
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
        last_named(plan, "Kyrie"),
        last_named(plan, "Benedictus"),
        last_named(plan, "Sanctus"),
    ];
    let psalms = last_named(plan, "Psalms");
    let to = Place {
        index: after(plan, &drawn, psalms),
        section: Some(psalms),
    };
    edit(
        plan,
        PlanCommand::MoveSteps {
            ids: drawn,
            to,
            how: Carry::Whole,
        },
    );
    let to = Place {
        index: after(plan, &[], psalms),
        section: Some(psalms),
    };
    edit(
        plan,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Introit", Action::Note)],
            at: to,
        },
    );
    // The original drawn order, older than the loop, whole to their end.
    let drawn = vec![
        last_named(plan, "Kyrie"),
        last_named(plan, "Benedictus"),
        last_named(plan, "Sanctus"),
    ];
    let last = plan.last_of(psalms).unwrap();
    let to = Place {
        index: after(plan, &drawn, last),
        section: Some(psalms),
    };
    edit(
        plan,
        PlanCommand::MoveSteps {
            ids: drawn,
            to,
            how: Carry::Whole,
        },
    );
    // The copied drawn order copied again, newer than the loop: to their
    // start, and then to their end.
    let ids = vec![
        first_named(plan, "Kyrie"),
        first_named(plan, "Benedictus"),
        first_named(plan, "Sanctus"),
    ];
    edit(plan, PlanCommand::DuplicateSteps { ids: ids.clone() });
    let at = plan.position(*ids.last().unwrap()).unwrap();
    let copy: Vec<StepId> = plan.steps()[at + 1..at + 4]
        .iter()
        .map(|step| step.id)
        .collect();
    for to in [
        after(plan, &copy, psalms),
        after(plan, &copy, plan.last_of(psalms).unwrap()),
    ] {
        edit(
            plan,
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
    edit(plan, PlanCommand::RemoveSteps { ids: vec![copy[2]] });
    // The copied join's last step made a heading: a join ends at a step,
    // so it goes.
    edit(plan, heading(plan, last_named(plan, "Postlude")));
}

/// Edits to the end of [`edit_run`] that nest sections three deep in the
/// hymns, which run on to the plan's end, take one out after them, copy
/// a section with one of its steps, and put sections in among steps.
fn sections_three_deep(plan: &mut Plan, edit: &impl Fn(&mut Plan, PlanCommand)) {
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
    let at_end = |plan: &Plan, section| Place {
        index: end(plan, &[]),
        section,
    };
    // A section in the hymns, one in that, and a step in that: each at
    // the end, where every section around grows to take it in, and the
    // innermost as far in as a section goes.
    let hymns = first_named(plan, "Hymns");
    let to = at_end(plan, Some(hymns));
    edit(
        plan,
        PlanCommand::InsertSteps {
            steps: vec![section("Commission")],
            at: to,
        },
    );
    let commission = first_named(plan, "Commission");
    let to = at_end(plan, Some(commission));
    edit(
        plan,
        PlanCommand::InsertSteps {
            steps: vec![section("Dismissal")],
            at: to,
        },
    );
    let dismissal = first_named(plan, "Dismissal");
    let to = at_end(plan, Some(dismissal));
    edit(
        plan,
        PlanCommand::InsertSteps {
            steps: vec![Step::new("Go in peace", Action::Note)],
            at: to,
        },
    );
    // A section after them, its heading then removed: the hymns, at its
    // level, take its step in, not the sections in them that ran on to
    // it too.
    let to = at_end(plan, None);
    edit(
        plan,
        PlanCommand::CreateSectionWithSteps {
            name: "Fellowship".into(),
            steps: vec![Step::new("Coffee", Action::Note)],
            at: to,
        },
    );
    let fellowship = first_named(plan, "Fellowship");
    edit(
        plan,
        PlanCommand::RemoveSteps {
            ids: vec![fellowship],
        },
    );
    // The innermost section's step and the section, named in that
    // order: each row is copied once, in the plan's order.
    let go = first_named(plan, "Go in peace");
    edit(
        plan,
        PlanCommand::DuplicateSteps {
            ids: vec![go, dismissal],
        },
    );
    // A section and a step put in together, at the plan's level: the
    // section holds nothing, and the step is after it.
    let to = at_end(plan, None);
    edit(
        plan,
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
    let communion = first_named(plan, "Communion");
    let to = Place {
        index: after(plan, &[], communion),
        section: Some(communion),
    };
    edit(
        plan,
        PlanCommand::InsertSteps {
            steps: vec![section("Grace")],
            at: to,
        },
    );
}

/// A resource with every field set, each written out, so a new one
/// doesn't build until it is set here.
pub(crate) fn resource_with_every_field() -> Resource {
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
/// for a plan's edit to put in; `until` is the step a sound keeps going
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
            band: None,
            theme_band: false,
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

/// The id of the first row labelled `label` in `plan`.
pub(crate) fn first_named(plan: &Plan, label: &str) -> StepId {
    let steps = plan.steps();
    steps.iter().find(|step| step.label == label).unwrap().id
}

/// The id of the last row labelled `label` in `plan`.
pub(crate) fn last_named(plan: &Plan, label: &str) -> StepId {
    let steps = plan.steps();
    steps.iter().rfind(|step| step.label == label).unwrap().id
}

/// Where the rows `ids` go in just after the row `row` of `plan`, as a
/// [`Place`] counts: among the rows that stay.
pub(crate) fn after(plan: &Plan, ids: &[StepId], row: StepId) -> usize {
    let at = plan.position(row).unwrap() + 1;
    at - plan.steps()[..at]
        .iter()
        .filter(|step| ids.contains(&step.id))
        .count()
}

/// The end of `plan`, among the rows that stay without `ids`.
pub(crate) fn end(plan: &Plan, ids: &[StepId]) -> usize {
    plan.len() - ids.len()
}

/// `plan` as its file reads back, which must settle nothing: so a change
/// to what settling keeps fails at the edit that makes the shape it rules
/// on, not only once a later edit changes that shape.
fn settled(plan: &serde_json::Value) -> Plan {
    let (plan, settled) = Plan::from_json_reported(&plan.to_string()).unwrap();
    assert!(settled.is_empty(), "{settled:?}");
    plan
}

#[test]
fn a_long_run_of_edits_makes_the_plans_it_did() {
    let run = edit_run();
    let expected: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("edit_run.json")).unwrap();
    assert_eq!(run.len(), expected.len());
    // Each plan as made, and as kept, compared as a plan, so a plan read
    // in a newer plan format still matches.
    for (n, ((command, plan), kept)) in run.iter().zip(&expected).enumerate() {
        let made = settled(&serde_json::to_value(plan).unwrap());
        assert_eq!(made, settled(&kept["plan"]), "edit {n}: {command:?}");
    }
    // Each edit changes the plan, so none is pinned only by what comes
    // after it. And how a move carries is pinned against each other
    // carry: across the run, each carry does something another would not
    // (refused, or a different plan), save whole against cut loose, which
    // carry alike wherever whole is accepted.
    let carries = [Carry::Whole, Carry::CutLoose, Carry::Stripped];
    let mut before = served_plan();
    let mut differs = std::collections::BTreeSet::new();
    for (command, plan) in run {
        assert_ne!(plan, before, "{command:?} changes nothing");
        if let PlanCommand::MoveSteps { ids, to, how } = &command {
            for other in carries {
                let mut moved = before.clone();
                let done = moved.apply_command(PlanCommand::MoveSteps {
                    ids: ids.clone(),
                    to: *to,
                    how: other,
                });
                if done.is_err() || moved != plan {
                    differs.insert(format!("{how:?} not {other:?}"));
                }
            }
        }
        before = plan;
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
}

/// Writes the plans the run makes into `edit_run.json`, for when what a
/// command does changes on purpose. Read the diff before keeping it.
#[test]
#[ignore = "writes the plans the edit run makes"]
fn write_the_edit_run() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/plan/tests/edit_run.json");
    let run: Vec<serde_json::Value> = edit_run()
        .into_iter()
        .map(|(command, plan)| serde_json::json!({ "command": command, "plan": plan }))
        .collect();
    let mut bytes = serde_json::to_vec_pretty(&run).unwrap();
    bytes.push(b'\n');
    std::fs::write(path, bytes).unwrap();
}
