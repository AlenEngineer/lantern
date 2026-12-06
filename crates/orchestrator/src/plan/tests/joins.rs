use super::*;

#[test]
fn a_join_has_each_of_its_steps_but_the_last_go_on_into_the_next() {
    let (mut plan, _, [a, b, c, d, e]) = hymns();
    assert!(goers(&plan).is_empty(), "every step waits at first");
    // Pulled down from A to C: A and B go on, C waits as it did.
    plan.join_over(a, c).unwrap();
    assert_eq!(goers(&plan), ["A", "B"]);
    let join = *plan.spans().last().unwrap();
    assert!(join.is_joined() && !join.is_loop() && !join.is_drawn());
    assert_eq!(join.over, Over::Steps { first: a, last: c });
    let at = |id| plan.position(id).unwrap();
    assert_eq!(plan.joins_of(at(b)), [join.id]);
    assert!(plan.joins_of(at(c)).is_empty(), "C waits");
    // It reads back the same.
    let json = plan.to_json();
    assert!(json.contains("\"joined\": true"), "{json}");
    assert_eq!(Plan::from_json(&json).unwrap(), plan);
    // A click on C's dot joins it to the next: one join, grown.
    plan.join_on(c, true).unwrap();
    assert_eq!(goers(&plan), ["A", "B", "C"]);
    assert_eq!(plan.spans().len(), 1, "one join");
    assert_eq!(over(&plan, join.id), ["A", "B", "C", "D"]);
    // Across Sermon's heading too.
    plan.join_on(d, true).unwrap();
    assert_eq!(goers(&plan), ["A", "B", "C", "D"]);
    assert_eq!(
        plan.join_on(e, true),
        Err(SpanError::TooFew),
        "nothing after E"
    );
    // A click on B's dot parts it from C: the join is cut in two.
    plan.join_on(b, false).unwrap();
    assert_eq!(goers(&plan), ["A", "C", "D"]);
    assert_eq!(plan.spans().len(), 2);
    // A step by itself says the same through its flow.
    assert!(plan.flow_of(a).is_some_and(|flow| flow.joined));
    assert!(plan.flow_of(b).is_some_and(|flow| !flow.joined));
    let mut again = plan.flow_of(b).unwrap();
    again.repeat = Repeat::Times(2);
    plan.set_flow(b, again).unwrap();
    assert_eq!(goers(&plan), ["A", "C", "D"], "a repeat leaves joins be");
    again.joined = true;
    plan.set_flow(b, again).unwrap();
    assert_eq!(goers(&plan), ["A", "B", "C", "D"]);
    assert_eq!(plan.get(b).unwrap().flow.repeat, Repeat::Times(2));
    // Too few, or gone.
    assert_eq!(plan.join_over(a, a), Err(SpanError::TooFew));
    assert_eq!(plan.join_over(a, StepId(99)), Err(SpanError::Missing));
}

#[test]
fn a_sections_join_has_every_step_it_holds_go_on_the_last_too() {
    let (mut plan, music, [_, b, _, d, _]) = hymns();
    let joined = Flow {
        joined: true,
        ..Flow::default()
    };
    plan.set_flow(music, joined).unwrap();
    // D, Music's last, goes on into E in Sermon.
    assert_eq!(goers(&plan), ["A", "B", "C", "D"]);
    assert_eq!(plan.flow_of(music), Some(joined));
    // Its loop taken away, as Delete on the loop's line does, its join
    // stays: they are one span.
    let looped = plan.loop_section(music).unwrap();
    assert_eq!(plan.joins_of(plan.position(d).unwrap()), [looped]);
    assert!(plan.unloop(looped));
    assert!(!plan.unshuffle(looped));
    assert_eq!(plan.flow_of(music), Some(joined));
    // A step put into Music later goes on too.
    let new = plan.insert(plan.position(d).unwrap() + 1, "New", Action::Blank);
    assert_eq!(plan.within(plan.position(new).unwrap()), [music]);
    assert!(plan.goes_on(plan.position(new).unwrap()));
    // B waits: Music's join gives way to joins over its other steps,
    // which go on as they did.
    plan.join_on(b, false).unwrap();
    assert_eq!(goers(&plan), ["A", "C", "D", "New"]);
    assert_eq!(plan.flow_of(music), Some(Flow::default()));
    // Without its heading, its steps go on as they did.
    let (mut plan, music, _) = hymns();
    plan.set_flow(music, joined).unwrap();
    assert!(plan.unbracket(music));
    assert_eq!(goers(&plan), ["A", "B", "C", "D"]);
    // The plan's own: every step, the last too.
    let (mut plan, ..) = hymns();
    plan.flow = joined;
    assert_eq!(goers(&plan), ["A", "B", "C", "D", "E"]);
}

#[test]
fn a_join_and_a_loop_over_the_same_steps_are_two_spans() {
    let (mut plan, _, [a, b, c, d, _]) = hymns();
    plan.join_over(a, c).unwrap();
    let join = plan.spans()[0].id;
    let looped = plan.loop_over(a, c).unwrap();
    // One comes again, the other goes on: neither is the other.
    assert!(
        plan.span(looped)
            .is_some_and(|span| span.is_loop() && !span.is_joined())
    );
    assert!(
        plan.span(join)
            .is_some_and(|span| span.is_joined() && !span.is_loop())
    );
    assert_eq!(over(&plan, looped), over(&plan, join));
    assert_eq!(goers(&plan), ["A", "B"], "C waits, as the join's last");
    // Its round is as before: the join changes nothing of the order.
    let mut session = crate::Session::new(plan.clone());
    let walk: Vec<String> = (0..8)
        .map(|_| {
            session
                .next()
                .map_or("-", |step| step.label.as_str())
                .to_string()
        })
        .collect();
    assert_eq!(walk, ["A", "B", "C", "A", "B", "C", "D", "E"]);
    // Taking the loop away leaves the join, and the join the loop.
    let mut unlooped = plan.clone();
    assert!(unlooped.unloop(looped));
    assert_eq!(goers(&unlooped), ["A", "B"]);
    let mut unjoined = plan.clone();
    unjoined.join_on(a, false).unwrap();
    unjoined.join_on(b, false).unwrap();
    assert!(unjoined.span(looped).is_some_and(|span| span.is_loop()));
    assert!(goers(&unjoined).is_empty());
    // Carried out, both are crossed; carried whole and stripped,
    // both are taken away.
    let sermon = plan.steps()[5].id;
    let end = Place {
        index: plan.len() - 1,
        section: Some(sermon),
    };
    assert_eq!(
        plan.would_carry(&[b], end, Carry::Whole),
        Err(CarryError::Crosses(vec![join, looped]))
    );
    let carried = plan.carry(&[a, b, c], end, Carry::Stripped).unwrap();
    assert_eq!(carried.gone, [join, looped]);
    assert!(plan.spans().is_empty());
    let _ = d;
}

#[test]
fn a_join_lies_across_a_loop_and_leaves_the_plans_round_and_time_alone() {
    // B to D twice, and A joined into B and on to C: half over the
    // loop, which a loop or a drawn order could not be.
    let mut plan = Plan::new("Sabbath");
    let ids = ["A", "B", "C", "D", "E"].map(|name| plan.show(resource(name)));
    let [a, b, c, d, _] = ids;
    let looped = plan.loop_over(b, d).unwrap();
    let length = |plan: &Plan| crate::timing::schedule(plan, &|_| None).total;
    let alone = plan.clone();
    plan.join_over(a, c).unwrap();
    assert_eq!(plan.loop_over(a, c), Err(SpanError::HalfOver(looped)));
    assert_eq!(goers(&plan), ["A", "B"]);
    let walk = |plan: Plan| -> Vec<String> {
        let mut session = crate::Session::new(plan);
        (0..9)
            .map(|_| {
                session
                    .next()
                    .map_or("-", |step| step.label.as_str())
                    .to_string()
            })
            .collect()
    };
    assert_eq!(walk(plan.clone()), walk(alone.clone()));
    assert_eq!(
        walk(plan.clone()),
        ["A", "B", "C", "D", "B", "C", "D", "E", "-"]
    );
    assert_eq!(length(&plan), length(&alone));
    // Nor does one across a section's end change its time.
    let (mut plan, music, [_, _, c, _, e]) = hymns();
    if let Action::Section { budget, .. } = &mut plan.get_mut(music).unwrap().action {
        *budget = Some(Duration::from_secs(600));
    }
    let alone = plan.clone();
    plan.join_over(c, e).unwrap();
    assert_eq!(length(&plan), length(&alone));
    assert!(length(&alone) > Duration::from_secs(600));
}
