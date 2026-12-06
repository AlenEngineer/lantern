use super::*;

#[test]
fn a_section_with_its_own_end_stops_while_the_one_around_goes_on() {
    let (mut plan, music, [a, b, c, d, e]) = hymns();
    let inner = plan.bracket_over(c, b, "Duet").unwrap();
    // Its heading went in before B, and it ends at C: D is Music's.
    assert_eq!(
        labels(&plan),
        ["Music", "A", "Duet", "B", "C", "D", "Sermon", "E"]
    );
    assert_eq!(plan.get(inner).and_then(Step::depth), Some(1));
    assert_eq!(plan.get(inner).and_then(Step::last), Some(c));
    assert_eq!(holds(&plan, inner), ["B", "C"]);
    assert_eq!(holds(&plan, music), ["A", "Duet", "B", "C", "D"]);
    assert_eq!(plan.within(pos(&plan, c)), [music, inner]);
    assert_eq!(plan.within(pos(&plan, d)), [music]);
    assert_eq!(plan.level(pos(&plan, d)), 1);
    assert_eq!(plan.level(pos(&plan, c)), 2);
    // What goes on by itself in it is its own to say.
    let joined = Flow {
        joined: true,
        ..Flow::default()
    };
    plan.set_flow(inner, joined).unwrap();
    assert!(plan.goes_on(pos(&plan, b)) && plan.goes_on(pos(&plan, c)));
    assert!(!plan.goes_on(pos(&plan, d)) && !plan.goes_on(pos(&plan, a)));
    // Put at its end, a step is not in it; at Music's end it is
    // Music's, which runs on to Sermon.
    assert!(plan.ends_shut(pos(&plan, inner)));
    assert_eq!(plan.level_put_at(pos(&plan, d)), (1, Some(music)));
    assert_eq!(plan.level_put_at(pos(&plan, d) + 1), (1, Some(music)));
    assert_eq!(plan.last_of(inner), Some(c));
    assert_eq!(plan.last_of(music), Some(d));
    // It is saved with its end, and reads back the same.
    let json = plan.to_json();
    assert!(json.contains("\"last\""), "{json}");
    assert_eq!(Plan::from_json(&json).unwrap(), plan);
    // A step at the plan's own level between two sections.
    let sermon = plan.steps()[pos(&plan, e) - 1].id;
    let x = plan.insert(pos(&plan, sermon), "X", Action::Blank);
    assert_eq!(plan.within(pos(&plan, x)), [music], "it ran on to Sermon");
    plan.reach_section(music, Some(d)).unwrap();
    assert!(plan.within(pos(&plan, x)).is_empty());
    assert_eq!(plan.level(pos(&plan, x)), 0);
}

#[test]
fn a_bracket_goes_round_the_sections_wholly_among_its_steps() {
    let (mut plan, [music, praise, reading, sermon]) = nested();
    let at = |plan: &Plan, label: &str| plan.steps().iter().find(|s| s.label == label).unwrap().id;
    let (a, c) = (at(&plan, "A"), at(&plan, "C"));
    // From A it would cut Praise in two.
    assert_eq!(
        plan.bracket_over(a, c, "Half"),
        Err(BracketError::HalfOver(praise))
    );
    // Round Praise and Reading: they go one further in.
    let before = plan.clone();
    let round = plan.would_bracket_over(praise, c).unwrap();
    assert_eq!(plan, before, "a dry run changes nothing");
    assert_eq!(plan.bracket_over(praise, c, "Round"), Ok(round));
    assert_eq!(holds(&plan, round), ["Praise", "A", "B", "Reading", "C"]);
    assert_eq!(plan.get(round).and_then(Step::depth), Some(1));
    assert_eq!(plan.get(praise).and_then(Step::depth), Some(DEEPEST));
    assert_eq!(
        plan.within(plan.position(c).unwrap()),
        [music, round, reading]
    );
    // And no deeper than that.
    assert_eq!(
        plan.bracket_over(a, a, "Deeper"),
        Err(BracketError::TooDeep)
    );
    // Ending on a heading, it takes in all that section holds.
    let mut flat = Plan::new("Flat");
    let one = flat.section("One", None);
    let x = flat.push("X", Action::Blank);
    let two = flat.section("Two", None);
    flat.push("Y", Action::Blank);
    // Two beside One: from in One to out of it cuts One in two.
    assert_eq!(
        flat.bracket_over(x, two, "Both"),
        Err(BracketError::HalfOver(one))
    );
    assert!(flat.nest(two, true));
    let both = flat.bracket_over(x, two, "Both").unwrap();
    assert_eq!(holds(&flat, both), ["X", "Two", "Y"]);
    assert_eq!(flat.get(two).and_then(Step::depth), Some(2));
    assert_eq!(flat.within(flat.len() - 1), [one, both, two]);
    let _ = (music, reading, sermon);
}

#[test]
fn a_bracket_that_would_end_a_drawn_order_is_refused() {
    let (mut plan, _, [a, b, c, d, _]) = hymns();
    let drawn = plan.shuffle_over(a, d).unwrap();
    assert_eq!(
        plan.bracket_over(b, c, "In"),
        Err(BracketError::Cuts(drawn))
    );
    assert!(plan.span(drawn).unwrap().flow.shuffle);
    // Round all of it, it is no cut.
    assert!(plan.bracket_over(a, d, "Round").is_ok());
    assert!(plan.span(drawn).unwrap().flow.shuffle);
    // Nor can a section's end come among it.
    let (mut plan, music, [a, b, c, _, _]) = hymns();
    let drawn = plan.shuffle_over(a, c).unwrap();
    assert_eq!(
        plan.reach_section(music, Some(b)),
        Err(BracketError::Cuts(drawn))
    );
    assert_eq!(plan.reach_section(music, Some(c)), Ok(()));
}

#[test]
fn unbracketing_leaves_the_steps_where_they_are() {
    let (mut plan, music, [a, b, c, d, e]) = hymns();
    let sermon = plan.steps()[5].id;
    // The steps of Sermon don't fall into Music: they are the plan's.
    let looped = plan.loop_section(sermon).unwrap();
    let f = plan.push("F", Action::Blank);
    assert!(plan.unbracket(sermon));
    assert_eq!(holds(&plan, music), ["A", "B", "C", "D"]);
    assert!(plan.within(plan.position(e).unwrap()).is_empty());
    // Its loop is a loop over those steps now.
    assert_eq!(
        plan.span(looped).unwrap().over,
        Over::Steps { first: e, last: f }
    );
    // A bracket inside one: its steps stay in the one around it.
    let duet = plan.bracket_over(b, c, "Duet").unwrap();
    assert!(plan.unbracket(duet));
    assert_eq!(holds(&plan, music), ["A", "B", "C", "D"]);
    assert!(!plan.unbracket(a), "a step isn't a section");
    let _ = d;
}

#[test]
fn a_sections_end_is_moved_by_hand_with_the_same_refusals() {
    let (mut plan, music, [a, b, c, d, e]) = hymns();
    let sermon = plan.steps()[5].id;
    // Shorter: C and D are the plan's own.
    plan.reach_section(music, Some(b)).unwrap();
    assert_eq!(holds(&plan, music), ["A", "B"]);
    assert!(plan.within(plan.position(c).unwrap()).is_empty());
    // Longer, round Sermon: it goes one further in.
    plan.reach_section(music, Some(e)).unwrap();
    assert_eq!(holds(&plan, music), ["A", "B", "C", "D", "Sermon", "E"]);
    assert_eq!(plan.get(sermon).and_then(Step::depth), Some(1));
    // Holding nothing: its own heading is its last.
    plan.reach_section(music, Some(music)).unwrap();
    assert!(holds(&plan, music).is_empty());
    assert_eq!(plan.get(sermon).and_then(Step::depth), Some(0));
    // Running on again, to Sermon.
    plan.reach_section(music, None).unwrap();
    assert_eq!(holds(&plan, music), ["A", "B", "C", "D"]);
    assert_eq!(plan.get(music).and_then(Step::last), None);
    // Not before its heading, and not into a part of another.
    let duet = plan.bracket_over(c, d, "Duet").unwrap();
    assert_eq!(
        plan.reach_section(duet, Some(a)),
        Err(BracketError::EndsBefore)
    );
    assert_eq!(
        plan.would_reach_section(music, Some(c)),
        Err(BracketError::HalfOver(duet))
    );
    assert_eq!(
        plan.reach_section(duet, Some(e)),
        Err(BracketError::HalfOver(music))
    );
    assert_eq!(
        plan.reach_section(StepId(99), None),
        Err(BracketError::Missing)
    );
}

#[test]
fn a_step_added_after_a_sections_last_stays_in_that_section() {
    let (mut plan, music, [_, b, ..]) = hymns();
    let duet = plan.bracket_over(b, b, "Duet").unwrap();
    let mut session = crate::Session::new(plan);
    let new = session.insert_after(Some(b), "New", Action::Note);
    let plan = session.plan();
    assert_eq!(holds(plan, duet), ["B", "New"]);
    assert_eq!(plan.within(plan.position(new).unwrap()), [music, duet]);
}

#[test]
fn removing_a_section_with_its_own_end_leaves_what_followed_it_alone() {
    let (mut plan, music, [a, b, c, d, _]) = hymns();
    let duet = plan.bracket_over(b, c, "Duet").unwrap();
    plan.remove(duet);
    assert_eq!(holds(&plan, music), ["A", "B", "C", "D"]);
    // A step that was a section's last: it ends at the one before.
    let duet = plan.bracket_over(b, c, "Duet").unwrap();
    plan.remove(c);
    assert_eq!(holds(&plan, duet), ["B"]);
    assert_eq!(plan.within(plan.position(d).unwrap()), [music]);
    let _ = a;
}
