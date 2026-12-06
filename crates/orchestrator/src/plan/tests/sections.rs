use super::*;

#[test]
fn a_changed_deck_is_taken_in_page_by_page() {
    let mut plan = Plan::new("Sunday");
    let deck = plan.show(resource("News"));
    plan.show(resource("Song"));
    let section = plan.open_pages(deck, 3, None).unwrap();
    let file = resource("News");
    let pages = |plan: &Plan| -> Vec<usize> {
        plan.steps()
            .iter()
            .filter_map(|step| match &step.action {
                Action::Show { resource } => resource.page_of(),
                _ => None,
            })
            .collect()
    };
    // It gained two pages: they come in its section, after its last.
    let mut newer = file.clone();
    newer.meta.insert("modified".into(), "2".into());
    assert_eq!(plan.repage(&newer, 5), 1);
    assert_eq!(pages(&plan), [0, 1, 2, 3, 4]);
    assert_eq!(
        labels(&plan),
        ["News", "p. 1", "p. 2", "p. 3", "p. 4", "p. 5", "Song"]
    );
    let at = plan.position(section).unwrap();
    assert_eq!(plan.group_end(at), at + 6, "the section holds all five");
    assert!(plan.steps()[at + 1..at + 6].iter().all(|step| matches!(
        &step.action,
        Action::Show { resource } if resource.meta.get("modified").map(String::as_str) == Some("2")
    )));
    // It lost three: they go, the first page stays the deck's step.
    assert_eq!(plan.repage(&newer, 2), 1);
    assert_eq!(pages(&plan), [0, 1]);
    assert_eq!(plan.steps()[at + 1].id, deck);
    assert_eq!(labels(&plan), ["News", "p. 1", "p. 2", "Song"]);
    // Another file is none of its business.
    assert_eq!(plan.repage(&resource("Other"), 4), 0);
}

#[test]
fn a_deck_opens_into_a_section_of_its_pages() {
    let mut plan = Plan::new("Sunday");
    let word = plan.section("Word", None);
    let welcome = plan.show(resource("Welcome"));
    let deck = plan.show(resource("News"));
    let after = plan.section("After", None);
    plan.show(resource("Song"));
    plan.loop_over(welcome, deck).unwrap();
    let section = plan.open_pages(deck, 3, None).unwrap();
    assert_eq!(
        labels(&plan),
        [
            "Word", "Welcome", "News", "p. 1", "p. 2", "p. 3", "After", "Song"
        ]
    );
    // In the section the deck was in, one further in.
    assert_eq!(plan.within(plan.position(section).unwrap()), [word]);
    assert_eq!(plan.get(section).unwrap().depth(), Some(1));
    let pages: Vec<StepId> = plan.steps()[3..6].iter().map(|step| step.id).collect();
    assert_eq!(pages[0], deck, "the deck's step is its first page");
    for (n, id) in pages.iter().enumerate() {
        let Some(Action::Show { resource }) = plan.get(*id).map(|step| &step.action) else {
            panic!("a page shows");
        };
        assert_eq!(resource.page_of(), Some(n));
    }
    // The loop that ended at the deck ends at its last page.
    let span = plan.spans()[0].over;
    assert_eq!(
        span,
        Over::Steps {
            first: welcome,
            last: pages[2]
        }
    );
    // What came after it is where it was.
    assert_eq!(
        plan.within(plan.position(after).unwrap()),
        Vec::<StepId>::new()
    );
    // A page opens no further.
    assert!(plan.open_pages(pages[1], 2, None).is_err());
}

#[test]
fn a_section_takes_its_own_colour_unless_a_neighbour_has_it() {
    assert_eq!(next_color(0, &[]), 0);
    assert_eq!(next_color(1, &[]), 1);
    assert_eq!(next_color(usize::from(COLORS), &[]), 0);
    assert_eq!(next_color(1, &[1, 2]), 3);
    assert_eq!(next_color(5, &[5, 0]), 1);
    // All taken: its own anyway.
    assert_eq!(next_color(1, &[0, 1, 2, 3, 4, 5]), 1);
}

#[test]
fn sections_without_a_colour_take_one_by_where_they_are() {
    let mut plan = Plan::new("Sunday");
    let music = plan.section("Music", None);
    plan.show(resource("Song"));
    let word = plan.section("Word", None);
    plan.show(resource("Reading"));
    let sermon = plan.section("Sermon", None);
    let colors =
        |plan: &Plan| -> Vec<u8> { plan.section_colors().into_iter().map(|(_, c)| c).collect() };
    assert_eq!(colors(&plan), [0, 1, 2]);
    // One given its own keeps it, and the one before it steps round it.
    assert!(plan.set_section_color(sermon, 2));
    assert!(plan.set_section_color(music, 1));
    assert_eq!(colors(&plan), [1, 3, 2]);
    assert_eq!(plan.get(word).unwrap().color(), None);
    // Another colour for the first leaves the next its own.
    assert!(plan.set_section_color(music, 4));
    assert_eq!(colors(&plan), [4, 1, 2]);
    // A step has none to set.
    let song = plan.steps()[1].id;
    assert!(!plan.set_section_color(song, 0));
}

#[test]
fn kept_colours_stay_with_their_sections_as_they_move() {
    let mut plan = Plan::new("Sunday");
    let music = plan.section("Music", None);
    plan.show(resource("Song"));
    let word = plan.section("Word", None);
    plan.show(resource("Reading"));
    let sermon = plan.section("Sermon", None);
    plan.show(resource("Talk"));
    let shown = plan.section_colors();
    plan.keep_section_colors();
    assert_eq!(plan.section_colors(), shown);
    assert_eq!(plan.get(word).unwrap().color(), Some(1));
    // The last carried to the top: each is still in its own colour.
    let at = plan.position(sermon).unwrap();
    let held: Vec<StepId> = plan.steps()[at..].iter().map(|step| step.id).collect();
    plan.move_steps(&held, 0);
    let colour = |id| {
        plan.section_colors()
            .into_iter()
            .find(|(s, _)| *s == id)
            .unwrap()
            .1
    };
    assert_eq!((colour(music), colour(word), colour(sermon)), (0, 1, 2));
}

#[test]
fn a_section_inside_another_never_takes_its_colour() {
    let mut plan = Plan::new("Sunday");
    let music = plan.section("Music", None);
    plan.show(resource("Song"));
    let hymns = plan.section("Hymns", None);
    plan.show(resource("Hymn"));
    let psalms = plan.section("Psalms", None);
    plan.show(resource("Psalm"));
    for inner in [hymns, psalms] {
        plan.get_mut(inner).unwrap().set_depth(1);
    }
    plan.set_section_color(music, 3);
    plan.set_section_color(hymns, 2);
    assert_eq!(plan.within(4), [music]);
    let colors: Vec<u8> = plan.section_colors().into_iter().map(|(_, c)| c).collect();
    assert_eq!(colors, [3, 2, 4]);
}

#[test]
fn a_section_carries_its_steps_and_moves_as_one() {
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(resource("Welcome"));
    let worship = plan.section("Worship", None);
    let song = plan.show(resource("Song"));
    let hymn = plan.show(resource("Hymn"));
    let word = plan.section("Word", None);
    let reading = plan.show(resource("Reading"));
    assert_eq!(plan.carried(worship), [worship, song, hymn]);
    assert_eq!(plan.carried(word), [word, reading]);
    assert_eq!(plan.carried(song), [song]);

    // After Word's steps: index 3 in [Welcome, Word, Reading].
    assert!(plan.move_steps(&plan.carried(worship), 3));
    assert_eq!(
        labels(&plan),
        ["Welcome", "Word", "Reading", "Worship", "Song", "Hymn"]
    );
    assert_eq!(plan.position(welcome), Some(0));
    assert!(!plan.move_steps(&[StepId(999)], 0));
}

#[test]
fn a_section_holds_the_sections_in_it() {
    let (plan, [music, praise, reading, sermon]) = nested();
    let depths: Vec<_> = plan.steps().iter().filter_map(Step::depth).collect();
    assert_eq!(depths, [0, 1, 1, 0]);
    // Music holds everything up to Sermon; Praise only its two.
    assert_eq!(plan.carried(music).len(), 6);
    assert_eq!(plan.carried(praise).len(), 3);
    assert_eq!(plan.carried(reading).len(), 2);
    assert_eq!(plan.carried(sermon).len(), 2);
    // Rows are drawn one further in than the section they are in.
    let levels: Vec<_> = (0..plan.len()).map(|at| plan.level(at)).collect();
    assert_eq!(levels, [0, 1, 2, 2, 1, 2, 0, 1]);
    // C is in Music, then Reading.
    assert_eq!(plan.within(5), [music, reading]);
    assert_eq!(plan.within(1), [music]);
    assert!(plan.within(0).is_empty());
}

#[test]
fn a_section_moves_with_its_level_and_what_it_holds() {
    let mut plan = Plan::new("Sabbath");
    let singing = plan.section("Singing", None);
    let special = plan.section("Special", None);
    let duet = plan.section("Duet", None);
    plan.nest(duet, true);
    let school = plan.section("School", None);
    let depths = |plan: &Plan| -> Vec<u8> { plan.steps().iter().filter_map(Step::depth).collect() };
    assert_eq!(depths(&plan), [0, 0, 1, 0]);
    // Special, with Duet in it, stays where it is and goes into
    // Singing: Duet goes in as far.
    let carried = plan.carried(special);
    assert_eq!(carried, [special, duet]);
    assert!(plan.move_group(&carried, 1, 1));
    assert_eq!(depths(&plan), [0, 1, 2, 0]);
    assert_eq!(
        plan.within(plan.position(duet).unwrap()),
        [singing, special]
    );
    // To the end, out at the plan's own level again.
    assert!(plan.move_group(&carried, 2, 0));
    assert_eq!(depths(&plan), [0, 0, 0, 1]);
    assert_eq!(plan.position(school), Some(1));
    // Nothing goes further in than there is a section to hold it.
    assert!(plan.move_group(&carried, 0, 2));
    assert_eq!(depths(&plan), [0, 1, 0, 0], "first is the plan's own");
}

#[test]
fn nesting_has_its_limits() {
    let (mut plan, [music, praise, reading, _]) = nested();
    // The first section has nothing to be a part of.
    assert!(!plan.nest(music, true));
    // Praise is the first in Music: nothing before it at its level.
    assert!(!plan.nest(praise, true));
    // Reading can go into Praise, and no further than the deepest.
    assert!(plan.nest(reading, true));
    assert_eq!(plan.get(reading).and_then(Step::depth), Some(DEEPEST));
    assert!(!plan.nest(reading, true));
    // Out again, twice, and no further than the plan's own level.
    assert!(plan.nest(reading, false));
    assert!(plan.nest(reading, false));
    assert!(!plan.nest(reading, false));
}

#[test]
fn a_section_moves_with_what_it_holds_and_none_is_left_stranded() {
    let (mut plan, [music, praise, _, sermon]) = nested();
    // Moving Music takes its sections along.
    let ids = plan.carried(music);
    assert!(plan.move_steps(&ids, 2));
    assert_eq!(
        labels(&plan),
        ["Sermon", "D", "Music", "Praise", "A", "B", "Reading", "C"]
    );
    // Removing Music leaves Praise with nothing to be in: it moves out.
    plan.remove(music);
    assert_eq!(plan.get(praise).and_then(Step::depth), Some(0));
    assert_eq!(plan.get(sermon).and_then(Step::depth), Some(0));
}

#[test]
fn the_look_carries_down_and_each_level_can_change_it() {
    use lantern_showman::Rgb;
    let (mut plan, [music, _, reading, _]) = nested();
    let usual = Look::default();
    let red = Rgb([0x80, 0, 0]);
    let blue = Rgb([0, 0, 0x80]);
    // Music turns the background red for everything in it.
    plan.get_mut(music).unwrap().look = Some(LookChange {
        background: Some(red),
        ..LookChange::default()
    });
    // Reading, inside it, sets a font and keeps the red.
    plan.get_mut(reading).unwrap().look = Some(LookChange {
        font: Some("Georgia".into()),
        ..LookChange::default()
    });
    // C, in Reading, has its own background.
    let c = plan.steps()[5].id;
    plan.get_mut(c).unwrap().look = Some(LookChange {
        background: Some(blue),
        ..LookChange::default()
    });
    let at = |label: &str| plan.steps().iter().position(|s| s.label == label).unwrap();
    assert_eq!(plan.look_at(at("A"), &usual).background, red);
    assert_eq!(plan.look_at(at("A"), &usual).font, None);
    assert_eq!(plan.look_at(at("C"), &usual).background, blue);
    assert_eq!(
        plan.look_at(at("C"), &usual).font.as_deref(),
        Some("Georgia")
    );
    // Sermon is outside Music: the look for all plans.
    assert_eq!(plan.look_at(at("D"), &usual), usual);
    // A plan with its own look starts from that.
    let c_at = at("C");
    plan.look = Some(Look {
        text: red,
        ..Look::default()
    });
    assert_eq!(plan.look_at(c_at, &usual).text, red);
    assert_eq!(plan.look_at(c_at, &usual).background, blue);
}

#[test]
fn a_section_is_a_plan_of_its_own() {
    let (mut plan, [music, praise, _, sermon]) = nested();
    let joined = Flow {
        joined: true,
        ..Flow::default()
    };
    plan.set_flow(music, joined).unwrap();
    plan.loop_section(music).unwrap();
    let (a, b) = (plan.steps()[2].id, plan.steps()[3].id);
    let inner = plan.loop_over(a, b).unwrap();
    let part = plan.part(music).unwrap();
    assert_eq!(labels(&part), ["Praise", "A", "B", "Reading", "C"]);
    // The sections in it are its own sections now.
    assert_eq!(part.get(praise).and_then(Step::depth), Some(0));
    // It moves as Music did: round twice, every step going on.
    assert!(part.flow.joined);
    assert_eq!(part.flow.repeat, Repeat::Times(2));
    assert!(part.goes_on(1));
    // The loop in it came along; Music's own is the part's flow.
    assert_eq!(part.spans().len(), 1);
    assert_eq!(part.span_range(inner), Some((1, 2)));
    // A span is a plan of its own too: once round it.
    let round = plan.span_part(inner).unwrap();
    assert_eq!(labels(&round), ["A", "B"]);
    assert!(round.spans().is_empty());
    assert_eq!(round.flow.repeat, Repeat::Times(2));
    // The same steps, by the same ids.
    assert_eq!(part.steps()[1].id, plan.steps()[2].id);
    assert_eq!(labels(&plan.part(sermon).unwrap()), ["D"]);
    assert!(plan.part(part.steps()[1].id).is_none(), "a step isn't one");
    // A join from before it on into it: what of it is inside goes on.
    let mut plan = Plan::new("Sabbath");
    let p = plan.push("P", Action::Blank);
    let music = plan.section("Music", None);
    plan.push("A", Action::Blank);
    let b = plan.push("B", Action::Blank);
    plan.join_over(p, b).unwrap();
    let part = plan.part(music).unwrap();
    assert!(!part.flow.joined);
    assert_eq!(going(&part), [("A", true), ("B", false)]);
}

#[test]
fn a_section_says_when_it_should_be_over_by() {
    let mut plan = Plan::new("Sabbath");
    let music = plan.section("Music", None);
    assert!(!plan.to_json().contains("done_by"));
    if let Action::Section { done_by, .. } = &mut plan.get_mut(music).unwrap().action {
        *done_by = TimeOfDay::parse("11:45");
    }
    let json = plan.to_json();
    assert!(json.contains("\"done_by\": \"11:45\""), "{json}");
    let back = Plan::from_json(&json).unwrap();
    assert_eq!(
        back.get(music).unwrap().done_by(),
        TimeOfDay::parse("11:45")
    );
}
