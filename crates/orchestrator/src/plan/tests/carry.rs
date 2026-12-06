use super::*;

#[test]
fn the_end_of_a_join_carried_next_to_its_other_end_stays_joined() {
    let mut plan = Plan::new("Sunday");
    plan.section("Praise", None);
    let light = plan.show(resource("Light"));
    let readings = plan.section("Readings", None);
    plan.section("End", None);
    let goodbye = plan.show(resource("Goodbye"));
    plan.join_over(light, goodbye).unwrap();
    let joined = plan.spans()[0].id;
    // Into the empty Readings, right after its heading: still after
    // Light, with nothing between them but headings.
    let without = plan.without(&[goodbye]).0;
    let into = Place {
        index: without.position(readings).unwrap() + 1,
        section: Some(readings),
    };
    let carried = plan.carry(&[goodbye], into, Carry::Whole).unwrap();
    assert!(carried.left.is_empty(), "nothing crossed");
    assert_eq!(plan.span_steps(joined), [light, goodbye]);
    assert_eq!(plan.within(plan.position(goodbye).unwrap()), [readings]);
}

#[test]
fn a_step_carried_out_of_a_loop_is_refused_then_cut_loose() {
    let (mut plan, _, [a, b, c, _, _]) = hymns();
    let sermon = plan.steps()[5].id;
    let looped = plan.loop_over(a, c).unwrap();
    // To the end of Sermon, among the rows without B.
    let end = Place {
        index: plan.len() - 1,
        section: Some(sermon),
    };
    let before = plan.clone();
    assert_eq!(
        plan.carry(&[b], end, Carry::Whole),
        Err(CarryError::Crosses(vec![looped]))
    );
    assert_eq!(plan, before, "nothing changed");
    let carried = plan.carry(&[b], end, Carry::CutLoose).unwrap();
    assert_eq!(carried.steps, [b]);
    assert_eq!(carried.left, [looped]);
    assert!(carried.gone.is_empty());
    assert_eq!(over(&plan, looped), ["A", "C"], "the loop shrank");
    assert_eq!(plan.within(plan.position(b).unwrap()), [sermon]);
    // A loop left with one step is gone.
    let carried = plan.carry(&[c], end, Carry::CutLoose).unwrap();
    assert_eq!(carried.gone, [looped]);
    assert_eq!(plan.span(looped), None);
}

#[test]
fn stripped_steps_leave_their_loops_behind_and_wait() {
    let (mut plan, _, [a, b, c, d, _]) = hymns();
    let sermon = plan.steps()[5].id;
    let outer = plan.loop_over(a, d).unwrap();
    let inner = plan.loop_over(b, c).unwrap();
    let end = Place {
        index: plan.len() - 2,
        section: Some(sermon),
    };
    // Cut loose, the loop wholly among them goes with them.
    let mut loose = plan.clone();
    let carried = loose.carry(&[c, b], end, Carry::CutLoose).unwrap();
    assert_eq!(carried.steps, [b, c], "in the plan's order");
    assert_eq!(carried.left, [outer]);
    assert_eq!(over(&loose, outer), ["A", "D"]);
    assert_eq!(over(&loose, inner), ["B", "C"]);
    // Stripped, it is taken away.
    let carried = plan.carry(&[b, c], end, Carry::Stripped).unwrap();
    assert_eq!(carried.left, [outer]);
    assert_eq!(carried.gone, [inner]);
    assert_eq!(plan.span(inner), None);
    assert_eq!(over(&plan, outer), ["A", "D"]);
}

#[test]
fn steps_carried_out_of_a_join_are_refused_cut_loose_or_stripped() {
    let (mut plan, _, [a, b, c, d, _]) = hymns();
    let sermon = plan.steps()[5].id;
    plan.join_over(a, c).unwrap();
    let join = plan.spans()[0].id;
    let end = Place {
        index: plan.len() - 1,
        section: Some(sermon),
    };
    // Out of its middle: refused, as from a loop, nothing changed.
    let before = plan.clone();
    assert_eq!(
        plan.carry(&[b], end, Carry::Whole),
        Err(CarryError::Crosses(vec![join]))
    );
    assert_eq!(plan, before);
    // Its last step too: what goes on into it would change.
    assert_eq!(
        plan.would_carry(&[c], end, Carry::Whole),
        Err(CarryError::Crosses(vec![join]))
    );
    // Ctrl: B is cut loose, and A goes on into C.
    let mut loose = plan.clone();
    let carried = loose.carry(&[b], end, Carry::CutLoose).unwrap();
    assert_eq!(carried.left, [join]);
    assert_eq!(over(&loose, join), ["A", "C"]);
    assert_eq!(goers(&loose), ["A"]);
    // A join left with one step is no more.
    let carried = loose.carry(&[c], end, Carry::CutLoose).unwrap();
    assert_eq!(carried.gone, [join]);
    assert!(goers(&loose).is_empty());
    // All of it carried: the join goes along, though they land
    // where every step waits.
    let mut whole = plan.clone();
    whole.carry(&[a, b, c], end, Carry::Whole).unwrap();
    assert_eq!(goers(&whole), ["A", "B"]);
    assert_eq!(holds(&whole, sermon), ["E", "A", "B", "C"]);
    // Alt strips it: they come along and wait.
    let carried = plan.carry(&[a, b, c], end, Carry::Stripped).unwrap();
    assert_eq!(carried.gone, [join]);
    assert!(goers(&plan).is_empty());
    let _ = d;
}

#[test]
fn steps_carried_in_between_two_joined_steps_are_joined() {
    let (mut plan, music, [a, b, c, d, e]) = hymns();
    plan.join_over(a, c).unwrap();
    // E, from Sermon, to between A and B: it goes on into B.
    let to = Place {
        index: plan.position(b).unwrap(),
        section: Some(music),
    };
    plan.carry(&[e], to, Carry::Whole).unwrap();
    assert_eq!(goers(&plan), ["A", "E", "B"]);
    // Moving about inside a join crosses nothing.
    let to = Place {
        index: plan.position(c).unwrap() - 1,
        section: Some(music),
    };
    assert!(plan.carry(&[a], to, Carry::Whole).unwrap().left.is_empty());
    assert_eq!(goers(&plan), ["E", "B", "A"]);
    // Just after its last, a new step is not joined.
    let to = Place {
        index: plan.position(d).unwrap(),
        section: Some(music),
    };
    let new = plan.insert_at(to, "New", Action::Blank).unwrap();
    assert_eq!(plan.position(new), Some(plan.position(c).unwrap() + 1));
    assert_eq!(goers(&plan), ["E", "B", "A"]);
}

#[test]
fn a_selection_apart_lands_together_in_the_plans_order() {
    let (mut plan, music, [a, b, c, d, e]) = hymns();
    let sermon = plan.steps()[5].id;
    let end = Place {
        index: plan.len() - 2,
        section: Some(sermon),
    };
    plan.carry(&[c, a], end, Carry::Whole).unwrap();
    assert_eq!(labels(&plan), ["Music", "B", "D", "Sermon", "E", "A", "C"]);
    assert_eq!(holds(&plan, sermon), ["E", "A", "C"]);
    // At Music's end, Music or the plan: as asked.
    let at_end = plan.position(sermon).unwrap() - 1;
    assert_eq!(plan.landings(&[e], at_end + 1), [Some(music), None]);
    plan.carry(
        &[e],
        Place {
            index: at_end + 1,
            section: None,
        },
        Carry::Whole,
    )
    .unwrap();
    assert!(plan.within(plan.position(e).unwrap()).is_empty());
    assert_eq!(holds(&plan, music), ["B", "D"]);
    // Not in a section that isn't there.
    assert_eq!(
        plan.carry(
            &[b],
            Place {
                index: 0,
                section: Some(sermon)
            },
            Carry::Whole
        ),
        Err(CarryError::Nowhere)
    );
    assert_eq!(
        plan.carry(
            &[music],
            Place {
                index: 0,
                section: None
            },
            Carry::Whole
        ),
        Err(CarryError::Heading(music))
    );
    let _ = d;
}

#[test]
fn steps_carried_into_an_empty_section_are_in_it() {
    let mut plan = Plan::new("Sabbath");
    plan.section("Music", None);
    let a = plan.push("A", Action::Blank);
    plan.push("B", Action::Blank);
    let empty = plan.section("Empty", None);
    let x = plan.push("X", Action::Blank);
    plan.reach_section(empty, Some(empty)).unwrap();
    assert!(holds(&plan, empty).is_empty());
    assert!(plan.within(plan.position(x).unwrap()).is_empty());
    // Right after its heading, among the rows without A.
    let index = plan.position(empty).unwrap();
    assert!(plan.landings(&[a], index).contains(&Some(empty)));
    let to = Place {
        index,
        section: Some(empty),
    };
    plan.carry(&[a], to, Carry::Whole).unwrap();
    assert_eq!(holds(&plan, empty), ["A"]);
    assert!(plan.within(plan.position(x).unwrap()).is_empty());
    // A new step put there too.
    let to = Place {
        index: plan.position(a).unwrap() + 1,
        section: Some(empty),
    };
    let new = plan.insert_at(to, "New", Action::Note).unwrap();
    assert_eq!(holds(&plan, empty), ["A", "New"]);
    assert_eq!(plan.get(new).unwrap().label, "New");
}

#[test]
fn moving_about_inside_a_loop_crosses_nothing() {
    let (mut plan, music, [a, _, c, d, _]) = hymns();
    let looped = plan.loop_over(a, d).unwrap();
    // A to between C and D: still in the loop.
    let to = Place {
        index: plan.position(c).unwrap(),
        section: Some(music),
    };
    let carried = plan.carry(&[a], to, Carry::Whole).unwrap();
    assert!(carried.left.is_empty());
    assert_eq!(over(&plan, looped), ["B", "C", "A", "D"]);
    // A loop carried by its own line is never crossed.
    let inner = plan.loop_over(c, a).unwrap();
    let line = plan.span_steps(inner);
    assert_eq!(line, [c, plan.steps()[3].id]);
    let to = Place {
        index: 1,
        section: Some(music),
    };
    // Before B it is out of the outer loop, which is crossed.
    assert_eq!(
        plan.carry(&line, to, Carry::Whole),
        Err(CarryError::Crosses(vec![looped]))
    );
    assert!(plan.carry(&line, to, Carry::CutLoose).is_ok());
    assert_eq!(over(&plan, inner), ["C", "A"]);
    assert_eq!(over(&plan, looped), ["B", "D"]);
}
