//! Rehearsing: a section, or the whole plan, walked through as the
//! service would take it, with nothing put on stage.
//!
//! It follows the flow: a step that goes on stays for its length and
//! then the next comes; one that waits stays until it is moved on, as
//! it would in the service; what repeats comes round, and a shuffled
//! section comes in a drawn order. A speed runs the clock faster, so a
//! long plan can be seen through in a few minutes.
//!
//! This is the walk and its clock alone. What a step looks like while
//! it is up, and when to ask whether it is [`due`](Rehearsal::due), is
//! the caller's.

use std::time::{Duration, Instant};

use crate::{Plan, Session, Step, StepId, timing};

/// The speeds, in the order [`Rehearsal::next_speed`] goes through them.
const SPEEDS: [u32; 3] = [1, 4, 16];

/// A step is looked at this long at least, however short it is.
const LEAST: Duration = Duration::from_secs(1);

/// How long the step that is up has been up. It is told the instant at
/// each reading and never asks the time itself, so the same readings
/// give the same answers.
#[derive(Debug, Clone, Copy)]
struct Clock {
    /// How long, up to when it last stopped or changed speed.
    before: Duration,
    /// Since when it has run; `None` while stopped.
    since: Option<Instant>,
    /// How many times faster than the service it runs.
    speed: u32,
}

impl Clock {
    fn up(&self, now: Instant) -> Duration {
        self.before
            + self.since.map_or(Duration::ZERO, |since| {
                now.saturating_duration_since(since) * self.speed
            })
    }

    /// Stops it where it is, or has it run on from there.
    fn hold(&mut self, hold: bool, now: Instant) {
        self.before = self.up(now);
        self.since = (!hold).then_some(now);
    }
}

/// A rehearsal under way.
#[derive(Debug, Clone)]
pub struct Rehearsal {
    /// What is rehearsed: a section, or the plan (`None`).
    of: Option<StepId>,
    /// The part being walked, as a plan of its own.
    session: Session,
    /// How long the current step has been up.
    clock: Clock,
    /// How long the steps before this one took, on its clock.
    took: Duration,
    /// The steps it has been through and left.
    seen: Vec<StepId>,
}

impl Rehearsal {
    /// Starts rehearsing `of`, a section of `plan`, or all of it
    /// (`None`), at its first step and with the clock running.
    /// `now_of_day` is the time of day, as time since midnight, for a
    /// repeat that ends at one. `None` where `of` is not a section, or
    /// holds no step to rehearse.
    pub fn start(plan: Plan, of: Option<StepId>, now_of_day: Duration) -> Option<Self> {
        let part = match of {
            Some(id) => plan.part(id)?,
            None => plan,
        };
        let mut session = Session::new(part);
        session.tell_time(now_of_day);
        session.next()?;
        Some(Self {
            of,
            session,
            clock: Clock {
                before: Duration::ZERO,
                since: Some(Instant::now()),
                speed: SPEEDS[0],
            },
            took: Duration::ZERO,
            seen: Vec::new(),
        })
    }

    /// How long `step` stays up in a rehearsal: its length
    /// ([`timing::estimate`], `loaded` being its media's real length),
    /// and a second at least.
    pub fn stays(step: &Step, loaded: Option<Duration>) -> Duration {
        timing::estimate(step, loaded).length.max(LEAST)
    }

    /// On to the next step now, which it returns, the clock running
    /// from nothing. After the last the rehearsal is over: `None`, the
    /// clock stopped, and [`took`](Self::took) says how long it all took.
    pub fn advance(&mut self, now_of_day: Duration) -> Option<StepId> {
        self.took += self.up();
        if let Some(left) = self.current().map(|step| step.id)
            && !self.seen.contains(&left)
        {
            self.seen.push(left);
        }
        self.session.tell_time(now_of_day);
        let next = self.session.next().map(|step| step.id);
        self.clock.before = Duration::ZERO;
        self.clock.since = next.map(|_| Instant::now());
        next
    }

    /// Stops the clock where it is, or has it run on from there.
    pub fn hold(&mut self, hold: bool) {
        self.clock.hold(hold, Instant::now());
    }

    /// Stops the clock if it runs, and has it run if it is stopped.
    pub fn toggle_pause(&mut self) {
        self.hold(!self.paused());
    }

    /// The next speed, round again after the fastest.
    pub fn next_speed(&mut self) {
        // The time so far is kept at the speed it ran at.
        self.hold(self.paused());
        let at = SPEEDS.iter().position(|speed| *speed == self.clock.speed);
        self.clock.speed = SPEEDS[at.map_or(0, |at| (at + 1) % SPEEDS.len())];
    }

    /// How long the current step has been up, on the rehearsal's clock.
    pub fn up(&self) -> Duration {
        self.clock.up(Instant::now())
    }

    /// Whether the clock is stopped.
    pub fn paused(&self) -> bool {
        self.clock.since.is_none()
    }

    /// The step that is up.
    pub fn current(&self) -> Option<&Step> {
        self.session.current()
    }

    /// The step going on would come to, for saying what is next.
    pub fn up_next(&self) -> Option<&Step> {
        self.session.peek_next()
    }

    /// Whether the rehearsal has been through `step` and left it.
    pub fn seen(&self, step: StepId) -> bool {
        self.seen.contains(&step) && self.current().is_none_or(|current| current.id != step)
    }

    /// Where it is among the steps of what is rehearsed, counting from
    /// one, and how many there are: "2 / 3".
    pub fn place(&self) -> Option<(usize, usize)> {
        let steps = self.session.plan().steps();
        let at = self.session.current_index()?;
        let before = steps[..at].iter().filter(|step| !step.is_section()).count();
        let all = steps.iter().filter(|step| !step.is_section()).count();
        Some((before + 1, all))
    }

    /// Whether the current step goes on by itself.
    pub fn goes_on(&self) -> bool {
        self.session
            .current_index()
            .is_some_and(|at| self.session.plan().goes_on(at))
    }

    /// Whether the current step is to go on now: it goes on by itself,
    /// the clock runs, and it has been up `step_length`, which is how
    /// long it [`stays`](Self::stays).
    pub fn due(&self, step_length: Duration) -> bool {
        !self.paused() && self.goes_on() && self.up() >= step_length
    }

    /// How far through its `step_length` the current step is, from 0 to
    /// 1. A step of no length is through it.
    pub fn part(&self, step_length: Duration) -> f32 {
        if step_length.is_zero() {
            return 1.0;
        }
        (self.up().as_secs_f32() / step_length.as_secs_f32()).clamp(0.0, 1.0)
    }

    /// How long the steps it has left took, on its clock: once it is
    /// over, how long all of it took.
    pub fn took(&self) -> Duration {
        self.took
    }

    /// What is rehearsed: a section, or the plan (`None`).
    pub fn of(&self) -> Option<StepId> {
        self.of
    }

    /// How many times faster than the service its clock runs.
    pub fn speed(&self) -> u32 {
        self.clock.speed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Repeat};

    const SEC: Duration = Duration::from_secs(1);
    const NOON: Duration = Duration::from_secs(12 * 3600);

    /// Music { A, B }, Sermon { C }, with the two sections' ids.
    fn plan() -> (Plan, StepId, StepId) {
        let mut plan = Plan::new("Sabbath");
        let music = plan.section("Music", None);
        plan.push("A", Action::Blank);
        plan.push("B", Action::Blank);
        let sermon = plan.section("Sermon", None);
        plan.push("C", Action::Blank);
        (plan, music, sermon)
    }

    fn label(rehearsal: &Rehearsal) -> &str {
        &rehearsal.current().expect("a step is up").label
    }

    /// Stops the clock with the current step up for `up` of the time
    /// that passes outside the rehearsal.
    fn stop_after(rehearsal: &mut Rehearsal, up: Duration) {
        let since = rehearsal.clock.since.expect("the clock runs");
        rehearsal.clock.hold(true, since + up);
    }

    #[test]
    fn it_starts_at_the_first_step_of_what_is_rehearsed() {
        let (plan, music, sermon) = plan();
        let all = Rehearsal::start(plan.clone(), None, NOON).unwrap();
        assert_eq!((label(&all), all.of()), ("A", None));
        assert_eq!(all.place(), Some((1, 3)), "headings are not counted");
        assert!(!all.paused());
        assert_eq!(all.speed(), 1);

        let part = Rehearsal::start(plan.clone(), Some(sermon), NOON).unwrap();
        assert_eq!((label(&part), part.of()), ("C", Some(sermon)));
        assert_eq!(part.place(), Some((1, 1)));

        // A step is not a section, and a plan or a section with no step
        // has nothing to rehearse.
        let a = plan.steps()[1].id;
        assert!(Rehearsal::start(plan.clone(), Some(a), NOON).is_none());
        assert!(Rehearsal::start(Plan::new("Empty"), None, NOON).is_none());
        let mut bare = plan;
        let empty = bare.section("Close", None);
        assert!(Rehearsal::start(bare.clone(), Some(empty), NOON).is_none());
        assert!(Rehearsal::start(bare, Some(music), NOON).is_some());
    }

    #[test]
    fn going_on_walks_the_steps_and_ends_after_the_last() {
        let (plan, ..) = plan();
        let ids: Vec<StepId> = plan
            .steps()
            .iter()
            .filter(|step| !step.is_section())
            .map(|step| step.id)
            .collect();
        let mut rehearsal = Rehearsal::start(plan, None, NOON).unwrap();
        assert_eq!(label(&rehearsal), "A");
        assert_eq!(rehearsal.up_next().map(|step| step.id), Some(ids[1]));
        assert!(!rehearsal.seen(ids[0]), "it is up, not left");

        assert_eq!(rehearsal.advance(NOON), Some(ids[1]));
        assert_eq!(rehearsal.place(), Some((2, 3)));
        assert!(rehearsal.seen(ids[0]) && !rehearsal.seen(ids[1]));

        // Going on from a stopped clock starts it again.
        rehearsal.hold(true);
        assert_eq!(rehearsal.advance(NOON), Some(ids[2]));
        assert!(!rehearsal.paused());
        assert_eq!(rehearsal.up_next(), None);

        assert_eq!(rehearsal.advance(NOON), None);
        assert!(rehearsal.paused(), "over, its clock is stopped");
        assert_eq!(rehearsal.up(), Duration::ZERO);
    }

    #[test]
    fn a_step_that_comes_again_is_not_seen_while_it_is_up() {
        let (mut plan, ..) = plan();
        let a = plan.steps()[1].id;
        plan.get_mut(a).unwrap().flow.repeat = Repeat::Times(2);
        let mut rehearsal = Rehearsal::start(plan, None, NOON).unwrap();
        assert_eq!(rehearsal.advance(NOON), Some(a), "A a second time");
        assert!(!rehearsal.seen(a));
        rehearsal.advance(NOON);
        assert_eq!(label(&rehearsal), "B");
        assert!(rehearsal.seen(a));
    }

    #[test]
    fn the_clock_runs_at_its_speed_and_stops_while_held() {
        let start = Instant::now();
        let mut clock = Clock {
            before: Duration::ZERO,
            since: Some(start),
            speed: 1,
        };
        assert_eq!(clock.up(start + 3 * SEC), 3 * SEC);
        clock.hold(true, start + 3 * SEC);
        assert_eq!(clock.up(start + 60 * SEC), 3 * SEC, "stopped");
        clock.hold(false, start + 60 * SEC);
        assert_eq!(clock.up(start + 62 * SEC), 5 * SEC);
        // Faster from here: the five seconds so far stay five.
        clock.hold(false, start + 62 * SEC);
        clock.speed = 4;
        assert_eq!(clock.up(start + 64 * SEC), 13 * SEC);
    }

    #[test]
    fn the_speeds_go_round_and_keep_the_time_so_far() {
        let (plan, ..) = plan();
        let mut rehearsal = Rehearsal::start(plan, None, NOON).unwrap();
        stop_after(&mut rehearsal, 3 * SEC);
        let speeds: Vec<u32> = (0..SPEEDS.len() + 1)
            .map(|_| {
                rehearsal.next_speed();
                rehearsal.speed()
            })
            .collect();
        assert_eq!(speeds, [4, 16, 1, 4]);
        assert!(rehearsal.paused(), "a new speed starts no stopped clock");
        assert_eq!(rehearsal.up(), 3 * SEC);

        rehearsal.toggle_pause();
        assert!(!rehearsal.paused());
        let since = rehearsal.clock.since.unwrap();
        assert_eq!(rehearsal.clock.up(since + 2 * SEC), 11 * SEC);
        rehearsal.toggle_pause();
        assert!(rehearsal.paused());
    }

    #[test]
    fn it_took_what_each_step_was_up_for() {
        let (plan, ..) = plan();
        let mut rehearsal = Rehearsal::start(plan, None, NOON).unwrap();
        stop_after(&mut rehearsal, 3 * SEC);
        rehearsal.advance(NOON);
        assert_eq!(rehearsal.took(), 3 * SEC);
        // The next step at four times the speed, from nothing.
        stop_after(&mut rehearsal, Duration::ZERO);
        rehearsal.next_speed();
        rehearsal.toggle_pause();
        stop_after(&mut rehearsal, 2 * SEC);
        rehearsal.advance(NOON);
        assert_eq!(rehearsal.took(), 11 * SEC, "two seconds at four times");
        stop_after(&mut rehearsal, SEC);
        assert_eq!(rehearsal.advance(NOON), None);
        assert_eq!(rehearsal.took(), 15 * SEC);
        // Over: asking again adds nothing.
        assert_eq!(rehearsal.advance(NOON), None);
        assert_eq!(rehearsal.took(), 15 * SEC);
    }

    #[test]
    fn a_step_that_goes_on_is_due_when_its_time_is_up() {
        let (mut plan, ..) = plan();
        let waits = Rehearsal::start(plan.clone(), None, NOON).unwrap();
        assert!(!waits.goes_on());
        assert!(!waits.due(Duration::ZERO), "one that waits never is");

        plan.flow.joined = true;
        let mut joined = Rehearsal::start(plan, None, NOON).unwrap();
        assert!(joined.goes_on());
        assert!(!joined.due(3600 * SEC), "its time is not up");
        stop_after(&mut joined, 3 * SEC);
        assert!(!joined.due(3 * SEC), "the clock is stopped");
        joined.toggle_pause();
        assert!(joined.due(3 * SEC));
    }

    #[test]
    fn how_far_through_a_step_is_goes_from_nothing_to_all() {
        let (plan, ..) = plan();
        let mut rehearsal = Rehearsal::start(plan, None, NOON).unwrap();
        stop_after(&mut rehearsal, 3 * SEC);
        assert_eq!(rehearsal.part(6 * SEC), 0.5);
        assert_eq!(rehearsal.part(2 * SEC), 1.0, "never past the end");
        assert_eq!(rehearsal.part(Duration::ZERO), 1.0);
    }

    #[test]
    fn a_step_stays_up_a_second_at_least() {
        let (mut plan, ..) = plan();
        let a = plan.steps()[1].id;
        assert_eq!(Rehearsal::stays(plan.get(a).unwrap(), None), LEAST);
        plan.get_mut(a).unwrap().estimate = Some(90 * SEC);
        assert_eq!(Rehearsal::stays(plan.get(a).unwrap(), None), 90 * SEC);
    }
}
