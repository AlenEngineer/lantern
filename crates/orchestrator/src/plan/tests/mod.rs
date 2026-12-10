mod brackets;
mod carry;
mod commands;
pub(crate) mod edit_run;
mod joins;
mod persistence;
mod sections;
mod spans;

use lantern_resource::{Kind, Location, ResourceId, SourceId};
use lantern_showman::{FadeTime, LookChange};

use super::types::next_color;
use super::*;

fn resource(title: &str) -> Resource {
    let source = SourceId::new("test").unwrap();
    Resource::new(
        ResourceId::new(&source, title),
        title,
        Kind::Image,
        Location::Url(title.into()),
    )
}

fn labels(plan: &Plan) -> Vec<&str> {
    plan.steps().iter().map(|s| s.label.as_str()).collect()
}

#[test]
fn every_resource_a_plan_holds_is_visited() {
    let mut plan = Plan::default();
    let shows = plan.push(
        "a",
        Action::Show {
            resource: resource("shown"),
        },
    );
    plan.push(
        "live",
        Action::Live {
            hint: None,
            shown: vec![resource("live")],
        },
    );
    let step = plan.get_mut(shows).unwrap();
    step.sound = Some(StepSound::new(resource("sound")));
    step.picture = Picture::File(resource("picture"));
    step.layout = Layout::LowerThird(resource("band"));
    plan.standby.push(resource("standby"));

    let mut seen = Vec::new();
    plan.each_resource_mut(|r| {
        seen.push(r.title.clone());
        r.title.push('!');
    });
    seen.sort();
    assert_eq!(
        seen,
        ["band", "live", "picture", "shown", "sound", "standby"]
    );
    let again: Vec<String> = {
        let mut titles = Vec::new();
        plan.each_resource_mut(|r| titles.push(r.title.clone()));
        titles
    };
    assert!(again.iter().all(|t| t.ends_with('!')), "{again:?}");
}

#[test]
fn a_step_id_is_the_number_it_is_saved_as() {
    let mut plan = Plan::default();
    let first = plan.push("a", Action::Blank);
    let second = plan.push("b", Action::Note);
    assert_ne!(first.get(), second.get());
    for id in [first, second] {
        assert_eq!(
            serde_json::to_value(id).unwrap(),
            serde_json::json!(id.get())
        );
        assert_eq!(id.to_string(), format!("#{}", id.get()));
    }
}

#[test]
fn a_step_shows_its_own_or_the_picture_in_its_place() {
    let mut plan = Plan::default();
    let hymn = plan.show(resource("hymn"));
    let (own, other) = (resource("hymn"), resource("other"));
    let shows = |plan: &Plan, seen| plan.get(hymn).unwrap().shows(seen);
    assert!(shows(&plan, &own) && !shows(&plan, &other));

    plan.get_mut(hymn).unwrap().picture = Picture::File(resource("other"));
    assert!(!shows(&plan, &own) && shows(&plan, &other));

    plan.get_mut(hymn).unwrap().picture = Picture::Keep;
    assert!(shows(&plan, &own) && shows(&plan, &other), "whatever stays");

    plan.get_mut(hymn).unwrap().picture = Picture::Black;
    assert!(!shows(&plan, &own) && !shows(&plan, &other));

    let prayer = plan.push("Prayer", Action::Blank);
    assert!(!plan.get(prayer).unwrap().shows(&own), "it shows nothing");

    // Its own with other words since is not what it shows now.
    plan.get_mut(hymn).unwrap().picture = Picture::Own;
    let mut before = own.clone();
    before.location = Location::Inline("the words before".into());
    assert!(shows(&plan, &own) && !shows(&plan, &before));
}

#[test]
fn editing_keeps_ids_stable() {
    let mut plan = Plan::new("Sunday");
    let welcome = plan.show(resource("Welcome"));
    let worship = plan.live("Worship", None);
    let prayer = plan.push("Prayer", Action::Blank);
    assert_eq!(labels(&plan), ["Welcome", "Worship", "Prayer"]);

    assert!(plan.move_to(prayer, 0));
    assert_eq!(labels(&plan), ["Prayer", "Welcome", "Worship"]);
    assert_eq!(plan.position(welcome), Some(1));

    plan.remove(worship);
    let notes = plan.insert(99, "Notes", Action::Note);
    assert_eq!(labels(&plan), ["Prayer", "Welcome", "Notes"]);
    assert_ne!(notes, worship);
}

/// Music { Praise { A, B }, Reading { C } }, Sermon { D }.
fn nested() -> (Plan, [StepId; 4]) {
    let mut plan = Plan::new("Sabbath");
    let music = plan.section("Music", None);
    let praise = plan.section("Praise", None);
    plan.show(resource("A"));
    plan.show(resource("B"));
    let reading = plan.section("Reading", None);
    plan.show(resource("C"));
    let sermon = plan.section("Sermon", None);
    plan.show(resource("D"));
    assert!(plan.nest(praise, true));
    assert!(plan.nest(reading, true));
    (plan, [music, praise, reading, sermon])
}

/// Music: A B C D; Sermon: E.
fn hymns() -> (Plan, StepId, [StepId; 5]) {
    let mut plan = Plan::new("Sabbath");
    let music = plan.section("Music", None);
    let steps = ["A", "B", "C", "D"].map(|name| plan.show(resource(name)));
    plan.section("Sermon", None);
    let e = plan.show(resource("E"));
    (plan, music, [steps[0], steps[1], steps[2], steps[3], e])
}

/// The steps a span is over, by their labels.
fn over(plan: &Plan, span: SpanId) -> Vec<&str> {
    let (first, last) = plan.span_range(span).expect("over some steps");
    plan.steps()[first..=last]
        .iter()
        .filter(|step| !step.is_section())
        .map(|step| step.label.as_str())
        .collect()
}

/// The spans a step is in, outermost first.
fn spans_of(plan: &Plan, id: StepId) -> Vec<SpanId> {
    plan.spans_at(plan.position(id).unwrap())
}

/// Where a step is now.
fn pos(plan: &Plan, id: StepId) -> usize {
    plan.position(id).unwrap()
}

/// The labels of the rows each section holds, by section.
fn holds(plan: &Plan, section: StepId) -> Vec<&str> {
    let at = plan.position(section).unwrap();
    plan.steps()[at + 1..plan.group_end(at)]
        .iter()
        .map(|step| step.label.as_str())
        .collect()
}

/// Whether each step goes on by itself, in the plan's order, by label.
fn going(plan: &Plan) -> Vec<(&str, bool)> {
    (0..plan.len())
        .filter(|at| !plan.steps()[*at].is_section())
        .map(|at| (plan.steps()[at].label.as_str(), plan.goes_on(at)))
        .collect()
}

/// The labels of the steps that go on by themselves.
fn goers(plan: &Plan) -> Vec<&str> {
    going(plan)
        .into_iter()
        .filter(|(_, goes)| *goes)
        .map(|(label, _)| label)
        .collect()
}

#[test]
fn a_copy_comes_right_after_with_its_flows() {
    let mut plan = Plan::new("Sabbath");
    let music = plan.section("Music", None);
    let a = plan.push("A", Action::Blank);
    let b = plan.push("B", Action::Blank);
    let c = plan.push("C", Action::Blank);
    let school = plan.section("School", None);
    let d = plan.push("D", Action::Blank);
    plan.loop_over(a, b).unwrap();
    // A and B, with their loop: the copies after B, in Music, looped.
    let copies = plan.duplicate(&[b, a]);
    assert_eq!(copies.len(), 2);
    assert_eq!(
        labels(&plan),
        ["Music", "A", "B", "A", "B", "C", "School", "D"]
    );
    assert_eq!(plan.within(plan.position(copies[0]).unwrap()), vec![music]);
    let loops: Vec<(usize, usize)> = plan
        .laid_spans()
        .into_iter()
        .filter(|(span, ..)| span.is_loop())
        .map(|(_, first, last)| (first, last))
        .collect();
    assert_eq!(loops, vec![(1, 2), (3, 4)]);
    // A section, with all it holds: the copy right after it.
    let copies = plan.duplicate(&[school]);
    assert_eq!(copies.len(), 1);
    assert_eq!(&labels(&plan)[6..], ["School", "D", "School", "D"]);
    let copy = copies[0];
    let d2 = plan.steps()[9].id;
    assert_eq!(plan.within(plan.position(d2).unwrap()), vec![copy]);
    assert_eq!(plan.within(plan.position(d).unwrap()), vec![school]);
    // Nothing in the plan: nothing copied.
    assert!(plan.duplicate(&[StepId(999)]).is_empty());
    let _ = c;
}
