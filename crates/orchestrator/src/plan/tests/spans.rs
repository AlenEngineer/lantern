use super::*;

#[test]
fn a_loop_is_a_span_over_some_steps_and_no_row_of_the_plan() {
    let (mut plan, music, [a, b, c, d, _]) = hymns();
    // From C back up to A, as it is dragged.
    let looped = plan.loop_over(c, a).expect("a loop");
    assert_eq!(plan.len(), 7, "nothing was put in");
    let span = *plan.span(looped).unwrap();
    assert_eq!(span.over, Over::Steps { first: a, last: c });
    assert_eq!(span.flow.repeat, Repeat::Times(2));
    assert_eq!(plan.span_range(looped), Some((1, 3)));
    assert_eq!(over(&plan, looped), ["A", "B", "C"]);
    // What it is over is in it; D after it is not. Both are in Music
    // and at Music's level, as before.
    assert_eq!(spans_of(&plan, b), [looped]);
    assert!(spans_of(&plan, d).is_empty());
    let within = |plan: &Plan, id| plan.within(plan.position(id).unwrap());
    assert_eq!(within(&plan, b), [music]);
    assert_eq!((plan.level(2), plan.level(4)), (1, 1));
    // It reads back the same.
    let json = plan.to_json();
    assert!(json.contains("\"spans\""), "{json}");
    assert_eq!(Plan::from_json(&json).unwrap(), plan);
    // How it moves can be changed, and it can be taken away.
    let forever = Flow {
        repeat: Repeat::Forever,
        ..Flow::default()
    };
    assert_eq!(plan.set_flow(looped, forever), Ok(()));
    assert_eq!(plan.flow_of(looped), Some(forever));
    assert!(plan.unloop(looped));
    assert!(plan.spans().is_empty());
    assert!(!plan.to_json().contains("\"spans\""));
    assert_eq!(plan.len(), 7, "the steps stay");
}

#[test]
fn a_loop_goes_across_a_heading_and_round_two_steps_or_more() {
    let (mut plan, _, [a, _, _, d, e]) = hymns();
    // Not round one step.
    assert_eq!(plan.loop_over(a, a), Err(SpanError::TooFew));
    assert_eq!(plan.loop_over(a, StepId(999)), Err(SpanError::Missing));
    // From D in Music to E in Sermon: the heading is no bar.
    let looped = plan.loop_over(e, d).expect("across the heading");
    assert_eq!(plan.span_range(looped), Some((4, 6)));
    assert_eq!(over(&plan, looped), ["D", "E"]);
    // The heading between them is among its rows.
    assert_eq!(plan.spans_at(5), [looped]);
    // Going on from D is E, over Sermon's heading.
    let at = |id| plan.position(id).unwrap();
    assert_eq!(plan.next_step(at(d)), Some(at(e)));
    assert_eq!(plan.next_step(at(e)), None);
    assert_eq!(plan.would_shuffle_over(d, e), Err(SpanError::TooFew));
    assert_eq!(plan.would_loop_section(d), Err(SpanError::Missing));
    // Drawn from a heading, it starts at the first step after it.
    let (mut plan, music, [a, b, ..]) = hymns();
    let looped = plan.loop_over(music, b).unwrap();
    assert_eq!(
        plan.span(looped).unwrap().over,
        Over::Steps { first: a, last: b }
    );
}

#[test]
fn a_span_attached_to_a_section_takes_in_what_is_put_there_later() {
    let (mut plan, music, [a, _, _, d, e]) = hymns();
    let looped = plan.loop_section(music).unwrap();
    assert_eq!(plan.span(looped).unwrap().over, Over::Section(music));
    assert_eq!(plan.section_span(music).map(|span| span.id), Some(looped));
    assert_eq!(over(&plan, looped), ["A", "B", "C", "D"]);
    // The heading itself is not in it: it is over the steps.
    assert!(plan.spans_at(0).is_empty());
    // A new step in Music is in the loop; one in Sermon is not.
    let new = plan.insert(5, "New", Action::Blank);
    assert_eq!(spans_of(&plan, new), [looped]);
    assert_eq!(over(&plan, looped), ["A", "B", "C", "D", "New"]);
    assert!(spans_of(&plan, e).is_empty());
    // So is one moved in, and one moved out is out.
    plan.move_steps(&[e], 1);
    plan.move_steps(&[a], 99);
    assert_eq!(over(&plan, looped), ["E", "B", "C", "D", "New"]);
    // A section's heading says how its span moves.
    assert_eq!(
        plan.flow_of(music).map(|flow| flow.repeat),
        Some(Repeat::Times(2))
    );
    // A section with no steps yet can be looped, for what will come.
    let empty = plan.section("Later", None);
    let later = plan.loop_section(empty).unwrap();
    assert_eq!(plan.span_range(later), None);
    let step = plan.push("Step", Action::Blank);
    assert_eq!(spans_of(&plan, step), [later]);
    // Only a section has one.
    assert_eq!(plan.loop_section(step), Err(SpanError::Missing));
    // Without its section, it is gone; the steps stay.
    plan.remove(music);
    assert_eq!(plan.span(looped), None);
    assert!(plan.position(d).is_some());
}

#[test]
fn a_range_that_has_a_span_already_changes_that_span() {
    let (mut plan, music, [a, b, _, d, _]) = hymns();
    // B to D, in a drawn order.
    let drawn = plan.shuffle_over(d, b).expect("a drawn order");
    assert!(plan.span(drawn).unwrap().flow.shuffle);
    // The same three again: the span they have comes again too.
    assert_eq!(plan.loop_over(b, d), Ok(drawn));
    assert_eq!(plan.span(drawn).unwrap().flow.repeat, Repeat::Times(2));
    assert_eq!(plan.spans().len(), 1);
    // Neither taken away alone takes the span; both do.
    assert!(plan.unshuffle(drawn));
    assert!(plan.span(drawn).is_some());
    assert!(plan.unloop(drawn));
    assert_eq!(plan.span(drawn), None);
    // Round all Music holds, from step to step, then Music itself:
    // one span, now attached to the section.
    let looped = plan.loop_over(a, d).unwrap();
    assert_eq!(plan.loop_section(music), Ok(looped));
    assert_eq!(plan.span(looped).unwrap().over, Over::Section(music));
    assert_eq!(plan.spans().len(), 1);
    // And from step to step again, it is still the section's.
    assert_eq!(plan.loop_over(a, d), Ok(looped));
    assert_eq!(plan.span(looped).unwrap().over, Over::Section(music));
}

#[test]
fn a_drawn_order_needs_three_steps_and_stays_in_one_section() {
    let (mut plan, music, [a, b, c, d, e]) = hymns();
    // Two steps have no order worth drawing.
    assert_eq!(plan.shuffle_over(a, b), Err(SpanError::TooFew));
    // Not across Sermon's heading, though a loop goes there.
    assert_eq!(plan.shuffle_over(c, e), Err(SpanError::AcrossHeading));
    let looped = plan.loop_over(c, e).unwrap();
    let drawn = Flow {
        shuffle: true,
        ..plan.span(looped).unwrap().flow
    };
    assert_eq!(plan.set_flow(looped, drawn), Err(SpanError::AcrossHeading));
    assert!(!plan.span(looped).unwrap().flow.shuffle, "nothing changed");
    plan.remove_span(looped);
    // A loop round two steps can't be given a drawn order either.
    let pair = plan.loop_over(a, b).unwrap();
    assert_eq!(plan.set_flow(pair, drawn), Err(SpanError::TooFew));
    plan.remove_span(pair);
    // All at the plan's own level is one place too.
    let mut flat = Plan::new("Flat");
    let [x, _, z] = ["X", "Y", "Z"].map(|name| flat.push(name, Action::Blank));
    assert!(flat.shuffle_over(x, z).is_ok());
    // A section's own, while no heading is among its steps.
    let drawn = plan.shuffle_section(music).unwrap();
    assert!(plan.span(drawn).unwrap().flow.shuffle);
    // A heading that comes among them ends it: the plan's order.
    let inner = plan.insert(
        3,
        "Inner",
        Action::Section {
            budget: None,
            depth: 0,
            last: None,
            done_by: None,
            color: None,
        },
    );
    assert!(plan.nest(inner, true));
    assert_eq!(plan.span(drawn), None);
    assert_eq!(
        plan.shuffle_section(music),
        Err(SpanError::AcrossHeading),
        "Music holds a heading with steps before it"
    );
    let _ = d;
}

#[test]
fn two_spans_are_apart_or_one_is_wholly_in_the_other() {
    let mut plan = Plan::new("Sabbath");
    let ids = ["A", "B", "C", "D", "E"].map(|name| plan.show(resource(name)));
    let [a, b, c, d, e] = ids;
    let drawn = plan.shuffle_over(b, d).unwrap();
    // From A to C would cut the drawn order in two; so would C to E.
    assert_eq!(plan.loop_over(a, c), Err(SpanError::HalfOver(drawn)));
    assert_eq!(plan.loop_over(c, e), Err(SpanError::HalfOver(drawn)));
    assert_eq!(plan.spans().len(), 1, "nothing was laid");
    // From A to D the drawn order is all among them: round it.
    let outer = plan.loop_over(a, d).unwrap();
    assert_ne!(outer, drawn);
    assert_eq!(spans_of(&plan, b), [outer, drawn]);
    assert_eq!(spans_of(&plan, a), [outer]);
    assert!(spans_of(&plan, e).is_empty());
    // And inside it, round two of its steps.
    let inner = plan.loop_over(b, c).unwrap();
    assert_eq!(spans_of(&plan, c), [outer, drawn, inner]);
    assert_eq!(
        plan.span_ranges(),
        [(outer, 0, 3), (drawn, 1, 3), (inner, 1, 2)]
    );
    let laid: Vec<_> = plan
        .laid_spans()
        .into_iter()
        .map(|(span, first, last)| (span.id, span.is_loop(), span.is_drawn(), first, last))
        .collect();
    assert_eq!(
        laid,
        [
            (outer, true, false, 0, 3),
            (drawn, false, true, 1, 3),
            (inner, true, false, 1, 2)
        ]
    );
    // A dry run says the same as the real thing and changes nothing.
    let before = plan.clone();
    assert_eq!(plan.would_loop_over(c, e), Err(SpanError::HalfOver(drawn)));
    assert!(plan.would_loop_over(d, e).is_err());
    assert_eq!(plan.would_shuffle_over(a, b), Err(SpanError::TooFew));
    assert_eq!(plan, before);
    assert_eq!(Plan::from_json(&plan.to_json()).unwrap(), plan);
    // A section's span keeps to it as well: one from in it to out
    // of it would cut it.
    let (mut plan, music, [_, _, c, d, e]) = hymns();
    let musics = plan.loop_section(music).unwrap();
    assert_eq!(plan.loop_over(d, e), Err(SpanError::HalfOver(musics)));
    assert!(plan.loop_over(c, d).is_ok());
    // Edits that leave two half over each other take the newer away.
    let (mut plan, _, [_, _, c, d, _]) = hymns();
    let sermon = plan.steps()[5].id;
    let first = plan.loop_section(sermon).unwrap();
    let second = plan.loop_over(c, d).unwrap();
    // Sermon's heading moves up between C and D: D is in Sermon now.
    plan.move_steps(&[sermon], 4);
    assert_eq!(over(&plan, first), ["D", "E"]);
    assert_eq!(plan.span(second), None);
}

#[test]
fn a_loop_or_join_left_with_one_step_goes_as_if_carried_out() {
    // A loop until it is moved on, ending sharp, and a join, each left
    // with one step once its first or its last is gone.
    let spanned = |joins: bool| {
        let (mut plan, _, [a, b, ..]) = hymns();
        let span = if joins {
            plan.join_over(a, b).unwrap();
            plan.spans()[0].id
        } else {
            let looped = plan.loop_over(a, b).unwrap();
            let flow = Flow {
                repeat: Repeat::Forever,
                ends: Ending::Sharp,
                ..Flow::default()
            };
            plan.set_flow(looped, flow).unwrap();
            looped
        };
        (plan, span, [a, b])
    };
    for joins in [false, true] {
        for end in [0, 1] {
            let (mut plan, span, ends) = spanned(joins);
            let gone = ends[end];
            let sermon = plan.steps()[5].id;
            // Carried out, cut loose, it goes...
            let mut carried = plan.clone();
            let to = Place {
                index: carried.len() - 1,
                section: Some(sermon),
            };
            carried.carry(&[gone], to, Carry::CutLoose).unwrap();
            assert_eq!(carried.span(span), None);
            // ...and removed, the same...
            let mut removed = plan.clone();
            let done = removed.apply_command(PlanCommand::RemoveSteps { ids: vec![gone] });
            assert!(done.is_ok(), "{done:?}");
            assert_eq!(removed.span(span), None, "{:?}", removed.spans());
            assert_eq!(removed.spans(), carried.spans());
            // ...and moved away.
            plan.move_steps(&[gone], 99);
            assert_eq!(plan.span(span), None, "{:?}", plan.spans());
        }
    }
    // A loop across a heading, left with one step as the section with
    // its other moves away, goes too.
    let (mut plan, _, [.., d, e]) = hymns();
    let sermon = plan.steps()[5].id;
    let looped = plan.loop_over(d, e).unwrap();
    let to = Place {
        index: 0,
        section: None,
    };
    let moved = plan.apply_command(PlanCommand::MoveSection {
        section: sermon,
        to,
    });
    assert!(moved.is_ok(), "{moved:?}");
    assert_eq!(plan.steps()[1].id, e);
    assert_eq!(plan.span(looped), None, "{:?}", plan.spans());
    // A loop left with two steps stays as it was, to the step before.
    let (mut plan, _, [a, _, c, ..]) = hymns();
    let looped = plan.loop_over(a, c).unwrap();
    let flow = plan.flow_of(looped);
    plan.remove(c);
    assert_eq!(over(&plan, looped), ["A", "B"]);
    assert_eq!(plan.flow_of(looped), flow);
    // A drawn order left with two keeps its draw, so the removal isn't
    // refused for ending it.
    let (mut plan, _, [a, _, c, ..]) = hymns();
    let drawn = plan.shuffle_over(a, c).unwrap();
    let removed = plan.apply_command(PlanCommand::RemoveSteps { ids: vec![c] });
    assert!(removed.is_ok(), "{removed:?}");
    assert_eq!(over(&plan, drawn), ["A", "B"]);
    assert!(plan.flow_of(drawn).unwrap().shuffle);
}

#[test]
fn a_loop_whose_steps_lie_together_after_a_move_stays_as_it_was() {
    // A loop across a heading, with an empty section after the heading's
    // and a newer join beside it.
    let (mut plan, _, [a, b, _, d, e]) = hymns();
    let sermon = plan.steps()[5].id;
    let notices = Step::new(
        "Notices",
        Action::Section {
            budget: None,
            depth: 0,
            last: None,
            done_by: None,
            color: None,
        },
    );
    let to = Place {
        index: 5,
        section: None,
    };
    let put = plan.apply_command(PlanCommand::InsertSteps {
        steps: vec![notices],
        at: to,
    });
    assert!(put.is_ok(), "{put:?}");
    let looped = plan.loop_over(d, e).unwrap();
    let flow = Flow {
        repeat: Repeat::Forever,
        ends: Ending::Sharp,
        ..Flow::default()
    };
    plan.set_flow(looped, flow).unwrap();
    plan.join_over(a, b).unwrap();
    let before = plan.clone();
    // The section moved past the empty one leaves the loop's steps
    // together as they were: it stays as it was, and the plan is
    // settled, nothing dropped on the way.
    let moved = plan
        .apply_command(PlanCommand::MoveSection {
            section: sermon,
            to,
        })
        .unwrap();
    assert!(moved.settled.is_empty(), "{:?}", moved.settled);
    assert!(moved.gone.is_empty(), "{:?}", moved.gone);
    let labels: Vec<&str> = plan.steps()[4..]
        .iter()
        .map(|step| step.label.as_str())
        .collect();
    assert_eq!(labels, ["D", "Sermon", "E", "Notices"]);
    assert_eq!(plan.flow_of(looped), Some(flow));
    assert_eq!(over(&plan, looped), ["D", "E"]);
    let (read, report) = Plan::from_json_reported(&plan.to_json()).unwrap();
    assert!(report.is_empty(), "{report:?}");
    assert_eq!(read, plan);
    // A step moved past the heading to beside the loop's other step, the
    // same, moved or carried whole.
    let mut moved = before.clone();
    let at = pos(&moved, e) - 1;
    moved.move_steps(&[d], at);
    assert_eq!(pos(&moved, d) + 1, pos(&moved, e));
    assert_eq!(moved.flow_of(looped), Some(flow));
    let mut carried = before.clone();
    let to = Place {
        index: at,
        section: Some(sermon),
    };
    let delta = carried
        .apply_command(PlanCommand::MoveSteps {
            ids: vec![d],
            to,
            how: Carry::Whole,
        })
        .unwrap();
    assert!(delta.settled.is_empty(), "{:?}", delta.settled);
    assert_eq!(carried.flow_of(looped), Some(flow));
    // A drawn order's end carried whole to where it is: it stays as it
    // was, and nothing changes.
    let (mut plan, music, [a, _, c, ..]) = hymns();
    let drawn = plan.shuffle_over(a, c).unwrap();
    let still = plan.clone();
    let to = Place {
        index: 1,
        section: Some(music),
    };
    let delta = plan
        .apply_command(PlanCommand::MoveSteps {
            ids: vec![a],
            to,
            how: Carry::Whole,
        })
        .unwrap();
    assert!(delta.settled.is_empty(), "{:?}", delta.settled);
    assert_eq!(plan, still);
    assert!(plan.flow_of(drawn).unwrap().shuffle);
    // The section put back where it is: nothing changes.
    let mut plan = before.clone();
    let to = Place {
        index: pos(&plan, sermon),
        section: None,
    };
    plan.apply_command(PlanCommand::MoveSection {
        section: sermon,
        to,
    })
    .unwrap();
    assert_eq!(plan, before);
}

#[test]
fn a_section_moved_in_among_a_drawn_orders_steps_is_refused() {
    // Its steps don't move, so nothing is put back: the heading would
    // fall among them.
    let (mut plan, music, [a, _, c, ..]) = hymns();
    let drawn = plan.shuffle_over(a, c).unwrap();
    let notices = Step::new(
        "Notices",
        Action::Section {
            budget: None,
            depth: 0,
            last: None,
            done_by: None,
            color: None,
        },
    );
    let end = Place {
        index: plan.len(),
        section: None,
    };
    plan.apply_command(PlanCommand::InsertSteps {
        steps: vec![notices],
        at: end,
    })
    .unwrap();
    let notices = plan.steps()[plan.len() - 1].id;
    let before = plan.clone();
    let to = Place {
        index: 2,
        section: Some(music),
    };
    let moved = plan.apply_command(PlanCommand::MoveSection {
        section: notices,
        to,
    });
    assert!(
        matches!(moved, Err(PlanCommandError::Cuts(id)) if id == drawn),
        "{moved:?}"
    );
    assert_eq!(plan, before);
    assert!(plan.flow_of(drawn).unwrap().shuffle);
}

#[test]
fn a_span_follows_its_steps_as_they_come_and_go() {
    let (mut plan, _, [a, b, c, d, _]) = hymns();
    let looped = plan.loop_over(a, c).unwrap();
    // Its last step moved out: it ends at the one before.
    plan.move_steps(&[c], 99);
    assert_eq!(over(&plan, looped), ["A", "B"]);
    // Its last step removed: it ends at the one before too, and left
    // with one step, it is a loop no more, so it goes.
    plan.remove(b);
    assert_eq!(plan.span(looped), None);
    // A step put between its steps is in it.
    let (mut plan, _, [a, b, c, ..]) = hymns();
    let looped = plan.loop_over(a, c).unwrap();
    let at = plan.position(b).unwrap();
    plan.move_steps(&[d], at);
    assert_eq!(over(&plan, looped), ["A", "D", "B", "C"]);
    // Its first step moved out: it starts at the next.
    plan.move_steps(&[a], 99);
    assert_eq!(over(&plan, looped), ["D", "B", "C"]);
    // Its last step moved in among the others stays in it.
    plan.move_to(c, 2);
    assert_eq!(over(&plan, looped), ["D", "C", "B"]);
    // A step put back where it is changes nothing, an end of it too.
    let before = plan.clone();
    plan.move_to(c, 2);
    plan.move_to(d, 1);
    assert_eq!(plan, before);
    // All its steps moved together: it goes with them.
    let end = plan.len() - 3;
    plan.move_steps(&[c, d, b], end);
    assert_eq!(over(&plan, looped), ["D", "C", "B"]);
    assert_eq!(plan.span_range(looped), Some((4, 6)));
    // A section moved with its steps takes the spans in it along.
    let (mut plan, music, [a, b, ..]) = hymns();
    let looped = plan.loop_over(a, b).unwrap();
    let carried = plan.carried(music);
    assert!(plan.move_group(&carried, 2, 0));
    assert_eq!(labels(&plan)[..3], ["Sermon", "E", "Music"]);
    assert_eq!(over(&plan, looped), ["A", "B"]);
}

#[test]
fn an_order_drawn_by_hand_grows_what_it_meets_and_rubs_out_what_it_is_inside() {
    let mut plan = Plan::new("Sabbath");
    let steps: Vec<StepId> = ["A", "B", "C", "D", "E", "F", "G", "H"]
        .into_iter()
        .map(|name| plan.push(name, Action::Blank))
        .collect();
    let at = |n: usize| steps[n];
    let orders = |plan: &Plan| -> Vec<(usize, usize)> {
        plan.laid_spans()
            .into_iter()
            .filter(|(span, ..)| span.flow.shuffle)
            .map(|(_, first, last)| (first, last))
            .collect()
    };
    // Over nothing drawn: an order of its own.
    assert!(matches!(plan.draw_over(at(0), at(2)), Ok(Drawn::Made(_))));
    assert_eq!(orders(&plan), vec![(0, 2)]);
    // One that only touches it stays apart: each is drawn by itself.
    assert!(matches!(plan.draw_over(at(3), at(5)), Ok(Drawn::Made(_))));
    assert_eq!(orders(&plan), vec![(0, 2), (3, 5)]);
    // One that starts on the last step of another joins it; and here
    // it meets the second too, so all three are one.
    assert!(matches!(plan.draw_over(at(2), at(3)), Ok(Drawn::Grown(_))));
    assert_eq!(orders(&plan), vec![(0, 5)]);
    // Growing on past its end.
    assert!(matches!(plan.draw_over(at(5), at(7)), Ok(Drawn::Grown(_))));
    assert_eq!(orders(&plan), vec![(0, 7)]);
    // Inside it: that part is rubbed out, and each side stays an
    // order where three are left.
    assert_eq!(plan.would_draw_over(at(3), at(4)), Ok(Drawn::Rubbed));
    assert_eq!(orders(&plan), vec![(0, 7)], "a dry run changes nothing");
    assert_eq!(plan.draw_over(at(3), at(4)), Ok(Drawn::Rubbed));
    assert_eq!(orders(&plan), vec![(0, 2), (5, 7)]);
    // Two left is no order: rubbing one step off the end of three
    // takes the order away.
    assert_eq!(plan.draw_over(at(7), at(7)), Ok(Drawn::Rubbed));
    assert_eq!(orders(&plan), vec![(0, 2)]);
    // Rubbing out all of one.
    assert_eq!(plan.draw_over(at(0), at(2)), Ok(Drawn::Rubbed));
    assert_eq!(orders(&plan), vec![]);
    // What comes again as well still does, with the order off.
    let both = plan.shuffle_over(at(0), at(3)).unwrap();
    plan.loop_over(at(0), at(3)).unwrap();
    assert_eq!(plan.draw_over(at(1), at(2)), Ok(Drawn::Rubbed));
    assert_eq!(orders(&plan), vec![]);
    assert!(
        plan.span(both)
            .is_some_and(|span| span.is_loop() && !span.is_drawn())
    );
    // What can't be changes nothing: too few steps.
    assert_eq!(plan.draw_over(at(5), at(6)), Err(SpanError::TooFew));
}

#[test]
fn a_loop_drawn_by_hand_joins_one_it_overlaps_and_can_be_rubbed_out_in_part() {
    let mut plan = Plan::new("Sabbath");
    let steps: Vec<StepId> = ["A", "B", "C", "D", "E", "F"]
        .into_iter()
        .map(|name| plan.push(name, Action::Blank))
        .collect();
    let at = |n: usize| steps[n];
    let loops = |plan: &Plan| -> Vec<(usize, usize)> {
        plan.laid_spans()
            .into_iter()
            .filter(|(span, ..)| span.is_loop())
            .map(|(_, first, last)| (first, last))
            .collect()
    };
    let Ok(Looped::Made(first)) = plan.loop_by_hand(at(0), at(2)) else {
        panic!("a loop of its own");
    };
    let mut flow = plan.flow_of(first).unwrap();
    flow.repeat = Repeat::Times(3);
    plan.set_flow(first, flow).unwrap();
    // One inside it is a loop of its own, as before.
    assert!(matches!(
        plan.loop_by_hand(at(0), at(1)),
        Ok(Looped::Made(_))
    ));
    assert_eq!(loops(&plan), vec![(0, 2), (0, 1)]);
    let inner = plan.spans_at(0)[1];
    plan.remove_span(inner);
    // One that takes in a part of it joins it: one loop round all of
    // them, coming as often as the one that was there.
    let Ok(Looped::Grown(grown)) = plan.loop_by_hand(at(2), at(4)) else {
        panic!("it grows");
    };
    assert_eq!(loops(&plan), vec![(0, 4)]);
    assert_eq!(plan.flow_of(grown).unwrap().repeat, Repeat::Times(3));
    // Rubbing its middle out leaves a loop either side, as often.
    assert_eq!(plan.would_rub_loop(grown, at(2), at(2)), Ok(()));
    assert_eq!(loops(&plan), vec![(0, 4)], "a dry run changes nothing");
    plan.rub_loop(grown, at(2), at(2)).unwrap();
    assert_eq!(loops(&plan), vec![(0, 1), (3, 4)]);
    assert!(
        plan.spans()
            .iter()
            .all(|span| span.flow.repeat == Repeat::Times(3))
    );
    // One step left is no loop.
    let left = plan.spans_at(0)[0];
    plan.rub_loop(left, at(1), at(1)).unwrap();
    assert_eq!(loops(&plan), vec![(3, 4)]);
    // Rubbing all of one out.
    let right = plan.spans_at(3)[0];
    plan.rub_loop(right, at(3), at(4)).unwrap();
    assert_eq!(loops(&plan), vec![]);
}
