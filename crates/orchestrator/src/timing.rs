//! How long things take, and whether a section is keeping to its budget.
//!
//! A step's length comes, in order, from the operator's
//! [estimate](crate::Step::estimate), the length its source gives
//! ([`Resource::DURATION`]), the length of its media once the app has loaded
//! it, and otherwise a guess by kind. A section is running from when its
//! first step was reached; its pace adds what's left of the current step
//! and the lengths of the steps after it, and compares that with the budget.
//! Nothing here stops the service: it only reports.
//!
//! Every length of more than one step is added up in one place, the walk
//! of [`Told`]: a step as often as it comes itself, a loop over steps or
//! round a section as often as it comes, a section in another. The
//! [schedule] is that walk over the whole plan and the [timing] of a
//! service under way is that walk over what is ahead, so what the plan
//! comes to, what a section says it holds and when each ends can't
//! disagree. What a section with a time of its own counts for is said
//! once too, in [`Counts`].

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fmt;
use std::ops::{Add, Mul};
use std::time::{Duration, SystemTime};

use lantern_resource::{Kind, Resource};
use serde::{Deserialize, Serialize};

use crate::{Action, FlowOf, Over, Plan, Repeat, Step, StepId};

/// Guesses for steps nobody gave a length.
const PER_SLIDE: Duration = Duration::from_secs(30);
const MEDIA: Duration = Duration::from_secs(4 * 60);
const DOCUMENT: Duration = Duration::from_secs(2 * 60);
const STILL: Duration = Duration::from_secs(30);
const LIVE_SLOT: Duration = Duration::from_secs(4 * 60);

/// How a step's length was found, so a guess can look like one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    /// The operator set it.
    Set,
    /// The source or the loaded media said so.
    Known,
    /// A guess by kind, or nothing to show (a note, a blank screen).
    Guess,
}

/// A step's expected length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Estimate {
    /// How long it should take.
    pub length: Duration,
    /// Where that came from.
    pub basis: Basis,
}

/// The length of `step`. `loaded` is its media's real length, if the app
/// has loaded it.
pub fn estimate(step: &Step, loaded: Option<Duration>) -> Estimate {
    let guess = |length| Estimate {
        length,
        basis: Basis::Guess,
    };
    if let Some(length) = step.estimate {
        return Estimate {
            length,
            basis: Basis::Set,
        };
    }
    match &step.action {
        Action::Show { resource } => media_length(resource, loaded),
        Action::Live { .. } => guess(LIVE_SLOT),
        Action::Blank | Action::Note | Action::Section { .. } => guess(Duration::ZERO),
    }
}

/// How long `resource` itself takes, whatever length a step showing it
/// is given: what its source says, its media's length once `loaded`, or
/// a guess by kind.
pub fn media_length(resource: &Resource, loaded: Option<Duration>) -> Estimate {
    match source_length(resource).or(loaded) {
        Some(length) => Estimate {
            length,
            basis: Basis::Known,
        },
        None => Estimate {
            length: guess_for(resource),
            basis: Basis::Guess,
        },
    }
}

fn source_length(resource: &Resource) -> Option<Duration> {
    let seconds = resource.meta.get(Resource::DURATION)?.parse().ok()?;
    Some(Duration::from_secs(seconds))
}

fn guess_for(resource: &Resource) -> Duration {
    match resource.kind {
        Kind::Text => {
            let slides = resource.location.as_text().map_or(1, |text| {
                text.split("\n\n").filter(|s| !s.trim().is_empty()).count()
            });
            PER_SLIDE * slides.max(1) as u32
        }
        Kind::Video | Kind::Audio => MEDIA,
        Kind::Document | Kind::Presentation => DOCUMENT,
        _ => STILL,
    }
}

/// A time of day to the minute, such as the 10:30 a service starts at.
/// Saved as it reads: `"10:30"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
#[serde(try_from = "String", into = "String")]
pub struct TimeOfDay(u16);

impl TimeOfDay {
    /// Reads `10:30`, `9:05`, or `10` for ten o'clock, on a 24-hour clock.
    /// `None` for anything else.
    pub fn parse(text: &str) -> Option<TimeOfDay> {
        let (hour, minute) = match text.trim().split_once(':') {
            Some((hour, minute)) if minute.len() == 2 => (hour, minute.parse::<u16>().ok()?),
            Some(_) => return None,
            None => (text.trim(), 0),
        };
        let hour = hour.parse::<u16>().ok()?;
        (hour < 24 && minute < 60).then_some(TimeOfDay(hour * 60 + minute))
    }

    /// How long after midnight it is.
    pub fn since_midnight(self) -> Duration {
        Duration::from_secs(u64::from(self.0) * 60)
    }

    /// The time of day `after` later, to the minute below, past midnight
    /// if need be.
    pub fn plus(self, after: Duration) -> TimeOfDay {
        let minutes = (u64::from(self.0) + after.as_secs() / 60) % (24 * 60);
        TimeOfDay(minutes as u16)
    }
}

impl fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{:02}", self.0 / 60, self.0 % 60)
    }
}

impl TryFrom<String> for TimeOfDay {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        TimeOfDay::parse(&text).ok_or_else(|| format!("“{text}” isn't a time of day like 10:30"))
    }
}

impl From<TimeOfDay> for String {
    fn from(time: TimeOfDay) -> String {
        time.to_string()
    }
}

/// The plan as it was meant to go: how long after the start each section
/// begins, and how long the whole of it takes. A section counts for its
/// budget, or without one for its steps. A section a span cuts across,
/// taking in some of its steps and steps outside it, counts for its
/// steps: its time can't be told apart from the loop's.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Schedule {
    /// Each section's marker and how long after the start it begins.
    pub sections: Vec<(StepId, Duration)>,
    /// Each section's marker and how long after the start it ends, the
    /// first time round: for its budget, or without one its steps.
    pub ends: Vec<(StepId, Duration)>,
    /// Each section's marker and what its steps come to: each as often
    /// as it comes itself and as the loops in the section, and the one
    /// attached to it, have it come. No section's own time counts, its
    /// own or that of one in it; nor does a loop that takes in steps
    /// outside it.
    pub held: Vec<(StepId, Duration)>,
    /// Each step and how long after the start it first comes.
    pub steps: Vec<(StepId, Duration)>,
    /// From the start to the end. What repeats a number of times counts
    /// that many times.
    pub total: Duration,
    /// What the steps alone come to, as often as they come: the total
    /// with every section's own time left out.
    pub filled: Duration,
    /// Something in the plan repeats with no number to it (until the
    /// operator goes elsewhere, or until a time): the total counts it
    /// once and the service may take longer.
    pub open: bool,
}

impl Schedule {
    /// How long after the start the section `id` begins.
    pub fn start_of(&self, id: StepId) -> Option<Duration> {
        self.sections
            .iter()
            .find(|(section, _)| *section == id)
            .map(|(_, after)| *after)
    }

    /// How long after the start the section `id` ends, the first time
    /// round.
    pub fn end_of(&self, id: StepId) -> Option<Duration> {
        self.ends
            .iter()
            .find(|(section, _)| *section == id)
            .map(|(_, after)| *after)
    }

    /// What the steps of the section `id` come to, as often as they
    /// come: see [`Schedule::held`].
    pub fn held_of(&self, id: StepId) -> Option<Duration> {
        self.held
            .iter()
            .find(|(section, _)| *section == id)
            .map(|(_, held)| *held)
    }

    /// How long after the start `id` first comes: a section, or a step.
    pub fn first_at(&self, id: StepId) -> Option<Duration> {
        self.start_of(id).or_else(|| {
            self.steps
                .iter()
                .find(|(step, _)| *step == id)
                .map(|(_, after)| *after)
        })
    }
}

/// How something that comes again until a time of day comes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lands {
    /// How long once round takes.
    pub round: Duration,
    /// When and how it ends. `None` in a plan with no start time, which
    /// can't say when it begins, and for something that takes no time.
    pub ends: Option<Ends>,
}

/// When and how something that comes again until a time of day ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ends {
    /// How many times round it goes, the last one counted though it may
    /// not be finished.
    pub rounds: u32,
    /// The time of day it ends, to the minute below.
    pub at: TimeOfDay,
    /// How long after the time asked for that is.
    pub over: Duration,
    /// The step that is cut off, and how far into it, when it ends
    /// there and then with a step on.
    pub cut: Option<(StepId, Duration)>,
}

/// How `of` (a step, a section, a span or the plan) comes out if it
/// comes again until `time` and ends as `ending` says. `loaded` is a
/// step's media length, once loaded. `None` if `of` isn't in the plan,
/// or is a span over no steps.
///
/// It goes round again while it is before the time. Then it finishes
/// the round ([`Ending::Round`]), or the step that is on
/// ([`Ending::Step`]), or stops there ([`Ending::Sharp`]). When it
/// begins is taken from the plan's start time and what comes before it,
/// each thing once round where it has no number of times. Its steps are
/// taken in the plan's order, each once.
pub fn lands(
    plan: &Plan,
    of: impl Into<FlowOf>,
    time: TimeOfDay,
    ending: crate::Ending,
    loaded: &dyn Fn(&Step) -> Option<Duration>,
) -> Option<Lands> {
    use crate::Ending;
    // Once round: the thing by itself, coming once. With it, where each
    // of its steps starts in a round.
    let once = |mut part: Plan| {
        part.flow.repeat = Repeat::Once;
        let schedule = schedule(&part, loaded);
        (schedule.total, schedule.steps)
    };
    let (after, round, steps) = match of.into() {
        FlowOf::Plan => {
            let (round, steps) = once(plan.clone());
            (Duration::ZERO, round, steps)
        }
        FlowOf::Span(id) => {
            let (first, _) = plan.span_range(id)?;
            let (round, steps) = once(plan.span_part(id)?);
            let first = plan.steps()[first].id;
            (schedule(plan, loaded).first_at(first)?, round, steps)
        }
        FlowOf::Step(id) => {
            let step = plan.get(id)?;
            let (round, steps) = match plan.part(id) {
                Some(part) => once(part),
                None => (
                    estimate(step, loaded(step)).length,
                    vec![(id, Duration::ZERO)],
                ),
            };
            (schedule(plan, loaded).first_at(id)?, round, steps)
        }
    };
    let ends = plan.starts.filter(|_| !round.is_zero()).map(|starts| {
        let begins = starts.since_midnight() + after;
        let until = time.since_midnight();
        // What is left of the time when it begins: none, when the time
        // has come already.
        let left = until.saturating_sub(begins);
        let whole = (left.as_secs_f64() / round.as_secs_f64()).floor() as u32;
        let into = left.saturating_sub(round * whole);
        let lands = |rounds: u32, took: Duration, cut| Ends {
            rounds: rounds.max(1),
            at: starts.plus(after + took),
            over: (begins + took).saturating_sub(until),
            cut,
        };
        // Ending right on the time, nothing is on to finish or cut. It
        // comes once at the least: begun after the time, it is the
        // first round that is on.
        if into.is_zero() && whole > 0 {
            return lands(whole, round * whole, None);
        }
        // The step that is on when the time comes, and when it ends.
        let on = steps
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (_, start))| *start <= into)
            .map(|(at, (id, start))| {
                let end = steps.get(at + 1).map_or(round, |(_, next)| *next);
                (*id, *start, end)
            });
        match (ending, on) {
            (Ending::Sharp, Some((id, start, _))) => lands(
                whole + 1,
                round * whole + into,
                (left > Duration::ZERO).then_some((id, into - start)),
            ),
            (Ending::Step, Some((_, _, end))) => lands(whole + 1, round * whole + end, None),
            _ => lands(whole + 1, round * (whole + 1), None),
        }
    });
    Some(Lands { round, ends })
}

/// The schedule of `plan`. `loaded` is a step's media length, once loaded.
pub fn schedule(plan: &Plan, loaded: &dyn Fn(&Step) -> Option<Duration>) -> Schedule {
    let mut told = Told::new(plan, loaded, Counts::Meant);
    let took = told.takes(0, plan.len(), Took::default());
    let mut schedule = told.told(0, took);
    schedule.open |= plan.flow.repeat.open();
    let times = plan.flow.repeat.times();
    schedule.total = took.time * times;
    schedule.filled = took.steps * times;
    schedule
}

/// What a section with a time of its own counts for. Without one it
/// counts for what it holds, either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Counts {
    /// Its time, whatever its steps come to: the plan as it was meant to
    /// go, which a service is held against.
    Meant,
    /// Its time, or what it holds where that takes longer: what to
    /// expect of a service under way. The time is the section's to use.
    Expected,
}

impl Counts {
    /// What a section given `budget` counts for, holding `held`.
    fn section(self, budget: Option<Duration>, held: Duration) -> Duration {
        match (self, budget) {
            (_, None) => held,
            (Counts::Meant, Some(budget)) => budget,
            (Counts::Expected, Some(budget)) => budget.max(held),
        }
    }
}

/// How long some rows take, both ways it is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Took {
    /// What their steps come to, as often as they come: every section's
    /// own time left out.
    steps: Duration,
    /// That, with each section that has a time of its own counting as
    /// [`Counts`] has it.
    time: Duration,
}

impl Add for Took {
    type Output = Took;
    fn add(self, more: Took) -> Took {
        Took {
            steps: self.steps + more.steps,
            time: self.time + more.time,
        }
    }
}

impl Mul<u32> for Took {
    type Output = Took;
    fn mul(self, times: u32) -> Took {
        Took {
            steps: self.steps * times,
            time: self.time * times,
        }
    }
}

/// A section the service is in.
#[derive(Debug, Clone, Copy)]
struct UnderWay {
    id: StepId,
    /// The row after the last it holds.
    stop: usize,
    /// How long from now it lasts at the least: what is left of its
    /// time, where it has one that is its own.
    at_least: Duration,
}

/// Every span of `plan` that has its steps come again or in a drawn
/// order, with its first and its last row and how often it comes,
/// outermost first. A join takes no time of its own, and may lie across
/// the rest. A section's span is round all the section holds, from the
/// row after its heading: the headings before its first step too, so a
/// section in it is wholly in it.
fn shaping(plan: &Plan) -> Vec<(usize, usize, Repeat)> {
    let mut spans: Vec<(usize, usize, Repeat)> = plan
        .span_ranges()
        .into_iter()
        .filter_map(|(id, first, last)| {
            let span = plan.span(id)?;
            let first = match span.over {
                Over::Section(heading) => plan.position(heading)? + 1,
                Over::Steps { .. } => first,
            };
            span.flow
                .shapes()
                .then_some((first, last, span.flow.repeat))
        })
        .collect();
    // As they were among those over the very same rows: outermost first.
    spans.sort_by_key(|&(first, last, _)| (first, Reverse(last)));
    spans
}

/// A schedule as it is told, row by row: the one place lengths are added
/// up.
struct Told<'a> {
    plan: &'a Plan,
    loaded: &'a dyn Fn(&Step) -> Option<Duration>,
    /// What a section with a time of its own counts for.
    counts: Counts,
    /// Every span's first and last row and how often it comes,
    /// outermost first.
    spans: Vec<(usize, usize, Repeat)>,
    /// The first span not come to yet.
    next: usize,
    /// The sections the service is in and has not come to the end of,
    /// outermost first. None, telling the whole plan.
    under_way: Vec<UnderWay>,
    /// Each section under way come to the end of, and what was left of
    /// its steps.
    left: Vec<(StepId, Duration)>,
    schedule: Schedule,
}

impl<'a> Told<'a> {
    /// Ready to tell `plan` from its first row.
    fn new(
        plan: &'a Plan,
        loaded: &'a dyn Fn(&Step) -> Option<Duration>,
        counts: Counts,
    ) -> Told<'a> {
        Told {
            plan,
            loaded,
            counts,
            spans: shaping(plan),
            next: 0,
            under_way: Vec::new(),
            left: Vec::new(),
            schedule: Schedule::default(),
        }
    }

    /// How long the rows from `from` up to `to` take, coming after
    /// `start`: each step with its repeats, each span as many times as
    /// it comes, each section for what it holds and, where it has a time
    /// of its own, as [`Counts`] has it. Notes when each step and
    /// section first comes, what each section holds, and when it ends.
    fn takes(&mut self, from: usize, to: usize, start: Took) -> Took {
        let steps = self.plan.steps();
        let mut took = Took::default();
        let mut at = from;
        while at < to {
            self.close(at, start, &mut took);
            let step = &steps[at];
            // A span that starts here: all of it, as often as it comes.
            let span = self.spans.get(self.next).copied();
            if let Some((_, last, repeat)) = span.filter(|(first, ..)| *first == at) {
                self.next += 1;
                self.schedule.open |= repeat.open();
                took = took + self.takes(at, last + 1, start + took) * repeat.times();
                at = last + 1;
            } else if let Action::Section { budget, .. } = step.action {
                self.schedule.sections.push((step.id, (start + took).time));
                let end = self.plan.group_end(at);
                if self.cut_across(at, end) {
                    // Only a heading here: its steps count as they come.
                    let held = self.held_alone(at, end);
                    self.schedule.held.push((step.id, held));
                    at += 1;
                } else {
                    // A section's time is for all of it, however often
                    // it comes round.
                    let held = self.takes(at + 1, end, start + took);
                    took.steps += held.steps;
                    took.time += self.counts.section(budget, held.time);
                    self.schedule.held.push((step.id, held.steps));
                    self.schedule.ends.push((step.id, (start + took).time));
                    at = end;
                }
            } else {
                self.schedule.steps.push((step.id, (start + took).time));
                self.schedule.open |= step.flow.repeat.open();
                let all = estimate(step, (self.loaded)(step)).length * step.flow.repeat.times();
                took.steps += all;
                took.time += all;
                at += 1;
            }
        }
        took
    }

    /// Ends each section under way that holds the rows up to `at`,
    /// innermost first, `took` after `start`: it is over when its steps
    /// are, or when its time is up where that is later, and what comes
    /// after it waits till then.
    fn close(&mut self, at: usize, start: Took, took: &mut Took) {
        while let Some(section) = self.under_way.pop_if(|section| section.stop == at) {
            let so_far = start + *took;
            let end = so_far.time.max(section.at_least);
            took.time += end - so_far.time;
            self.left.push((section.id, so_far.steps));
            self.schedule.ends.push((section.id, end));
        }
    }

    /// What the steps of the section at `at`, which holds the rows up to
    /// `end`, come to where a span cuts across it: told by themselves,
    /// with the spans wholly in it and not the one that takes in steps
    /// outside it.
    fn held_alone(&self, at: usize, end: usize) -> Duration {
        let mut alone = Told {
            plan: self.plan,
            loaded: self.loaded,
            counts: self.counts,
            spans: self
                .spans
                .iter()
                .copied()
                .filter(|&(from, to, _)| at < from && to < end)
                .collect(),
            next: 0,
            under_way: Vec::new(),
            left: Vec::new(),
            schedule: Schedule::default(),
        };
        alone.takes(at + 1, end, Took::default()).steps
    }

    /// What was told of the rows from `from` on, which `all` is the
    /// length of. A section a span cuts across ends when what follows it
    /// begins.
    fn told(self, from: usize, all: Took) -> Schedule {
        let (plan, mut schedule) = (self.plan, self.schedule);
        for (at, step) in plan.steps().iter().enumerate().skip(from) {
            if !step.is_section() || schedule.end_of(step.id).is_some() {
                continue;
            }
            let end = plan.group_end(at);
            let after = plan.steps()[end..]
                .iter()
                .find_map(|next| schedule.first_at(next.id))
                .unwrap_or(all.time);
            schedule.ends.push((step.id, after));
        }
        schedule.total = all.time;
        schedule.filled = all.steps;
        schedule
    }

    /// Whether a span takes in some of the steps of the section at
    /// `at`, which holds the rows up to `end`, and steps outside it: one
    /// neither wholly in the section nor round all of it, from its
    /// heading or before.
    fn cut_across(&self, at: usize, end: usize) -> bool {
        cut_across(self.plan, &self.spans, at, end)
    }
}

/// Whether one of `spans` takes in some of the steps of the section at
/// `at` of `plan`, which holds the rows up to `end`, and steps outside
/// it: one neither wholly in the section nor round all of it, from its
/// heading or before.
fn cut_across(plan: &Plan, spans: &[(usize, usize, Repeat)], at: usize, end: usize) -> bool {
    let steps = plan.steps();
    let step = |row: &usize| !steps[*row].is_section();
    let mut held = at + 1..end;
    let Some((first, last)) = held.clone().find(step).zip(held.rfind(step)) else {
        return false;
    };
    spans.iter().any(|&(from, to, _)| {
        let apart = to < first || last < from;
        let within = at < from && to <= last;
        let round = from <= at && last <= to;
        !apart && !within && !round
    })
}

/// The time the section at the row `at` of `plan` holds out for once it
/// begins: its budget, where that is its own. A section a span cuts
/// across has none: its time can't be told apart from the loop's.
/// `None` for a step, and for a section with no budget.
///
/// A service under way waits for it: what follows the section begins
/// when its steps are over, or when this is up where that is later. The
/// [timing] of a service and the road ahead of a
/// [`Session`](crate::Session) both go by it, so they can't disagree.
pub fn own_time(plan: &Plan, at: usize) -> Option<Duration> {
    let Action::Section { budget, .. } = plan.steps().get(at)?.action else {
        return None;
    };
    budget.filter(|_| !cut_across(plan, &shaping(plan), at, plan.group_end(at)))
}

/// How far behind its schedule a service runs (negative: ahead), in
/// seconds. `now` is the time of day as time since midnight, `ends_in` how
/// long until the service is expected to end, and the schedule says it
/// should end `total` after `starts`. A service around midnight reads
/// right: the difference is taken the short way round the clock.
pub fn behind(starts: TimeOfDay, total: Duration, now: Duration, ends_in: Duration) -> i64 {
    const DAY: i64 = 24 * 60 * 60;
    let scheduled_end = (starts.since_midnight() + total).as_secs() as i64;
    let expected_end = (now + ends_in).as_secs() as i64;
    (expected_end - scheduled_end + DAY / 2).rem_euclid(DAY) - DAY / 2
}

/// How a section is doing against its budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Expected to finish with time to spare.
    OnTrack,
    /// Expected to finish within the last minute or tenth of the budget.
    Tight,
    /// Past the budget, or expected to be.
    Over,
}

impl Pace {
    /// The pace of `expected` against `budget`: tight within a margin of a
    /// minute or a tenth of the budget, whichever is more.
    pub fn of(expected: Duration, budget: Duration) -> Pace {
        let margin = Duration::from_secs(60).max(budget / 10);
        if expected > budget {
            Pace::Over
        } else if expected + margin > budget {
            Pace::Tight
        } else {
            Pace::OnTrack
        }
    }
}

/// Where a section is in the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Not reached yet.
    Coming {
        /// What its steps come to, as often as they come: as the
        /// schedule has it ([`Schedule::held`]).
        planned: Duration,
    },
    /// Under way: `elapsed` since its first step was reached, and the
    /// `expected` total once the rest of it is done.
    Running {
        /// Since its first step was reached.
        elapsed: Duration,
        /// The total, once the rest of its steps are done: what is left
        /// of the step that is on and the steps after it, each as often
        /// as it comes. A loop the service is in counts for the rest of
        /// this time round.
        expected: Duration,
    },
    /// Over.
    Done {
        /// How long it took, when that's known.
        took: Option<Duration>,
    },
}

/// One section's timing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionTiming {
    /// The section's marker step.
    pub id: StepId,
    /// The marker's label.
    pub title: String,
    /// How long it should take, if the operator said.
    pub budget: Option<Duration>,
    /// Where it is in the service.
    pub phase: Phase,
    /// The time of day it should be over by, if the operator said.
    pub done_by: Option<TimeOfDay>,
    /// The time of day it is over, to the minute below: as planned from
    /// the plan's start time before the service runs, as expected from
    /// now while it runs, and once done, when it was. While it runs, a
    /// section with a time of its own is over when that is up, or when
    /// its steps are where they take longer, as the end of the service
    /// has it ([`Timing::end`]). `None` where that can't be told: no
    /// start time before the service, or no time of day while it runs.
    pub ends: Option<TimeOfDay>,
}

impl SectionTiming {
    /// How it's doing against its budget: by what it's expected to take
    /// while it runs, by what it took once done. `None` before it starts or
    /// without a budget.
    pub fn pace(&self) -> Option<Pace> {
        let budget = self.budget?;
        match self.phase {
            Phase::Running { expected, .. } => Some(Pace::of(expected, budget)),
            Phase::Done { took } => took.map(|took| Pace::of(took, budget)),
            Phase::Coming { .. } => None,
        }
    }

    /// How far past the time it should be over by it ends, to the
    /// minute: `None` when it ends by then, or either time isn't known.
    /// The difference is taken the short way round the clock.
    pub fn late(&self) -> Option<Duration> {
        const DAY: i64 = 24 * 60 * 60;
        let (ends, by) = (self.ends?, self.done_by?);
        let secs = |time: TimeOfDay| time.since_midnight().as_secs() as i64;
        let past = (secs(ends) - secs(by) + DAY / 2).rem_euclid(DAY) - DAY / 2;
        (past > 0).then(|| Duration::from_secs(past as u64))
    }
}

/// The whole plan's timing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Timing {
    /// Every section, in order.
    pub sections: Vec<SectionTiming>,
    /// When the service is expected to end, once it has started: when
    /// its last section does, or its last step. A section under way or
    /// still to come counts for its budget or its steps, whichever is
    /// more.
    pub end: Option<SystemTime>,
}

impl Timing {
    /// The section the service is in.
    pub fn running(&self) -> Option<&SectionTiming> {
        self.sections
            .iter()
            .find(|s| matches!(s.phase, Phase::Running { .. }))
    }
}

/// What the timing is computed from.
pub struct Clock<'a> {
    /// Now.
    pub now: SystemTime,
    /// The step the session is at.
    pub current: Option<StepId>,
    /// When a step was first reached.
    pub entered: &'a dyn Fn(StepId) -> Option<SystemTime>,
    /// What's left of the current step, when the stage knows exactly (a
    /// playing video). Otherwise its estimate less the time spent on it.
    pub current_left: Option<Duration>,
    /// A step's media length, once loaded.
    pub loaded: &'a dyn Fn(&Step) -> Option<Duration>,
    /// The time of day now, as time since midnight, when it is known:
    /// for saying at what time each section ends.
    pub of_day: Option<Duration>,
}

/// The time of day `since_midnight` is, past midnight if need be.
fn of_day(since_midnight: Duration) -> TimeOfDay {
    TimeOfDay(0).plus(since_midnight)
}

/// The time of day each section of `plan` is over, where that can be
/// told. Before the service, at no step, it is as the [schedule] `told`
/// has it from the plan's start time. While the service runs it is from
/// now, as `told` has what is [ahead]; a section done says when it was.
fn section_ends(
    plan: &Plan,
    clock: &Clock<'_>,
    at: Option<usize>,
    told: &Schedule,
) -> HashMap<StepId, TimeOfDay> {
    let steps = plan.steps();
    let mut found = HashMap::new();
    let Some(at) = at else {
        if let Some(starts) = plan.starts {
            for (id, after) in &told.ends {
                found.insert(*id, starts.plus(*after));
            }
        }
        return found;
    };
    let Some(now) = clock.of_day else {
        return found;
    };
    let since = |time: SystemTime| clock.now.duration_since(time).unwrap_or_default();
    let day = Duration::from_secs(24 * 60 * 60);
    // Those done: when the first step after them was reached.
    for (start, step) in steps.iter().enumerate().take(at) {
        if !step.is_section() || plan.group_end(start) > at {
            continue;
        }
        let ended = steps[plan.group_end(start)..]
            .iter()
            .filter_map(|s| (clock.entered)(s.id))
            .min();
        if let Some(ended) = ended {
            found.insert(step.id, of_day(now + day - since(ended).min(day)));
        }
    }
    // Those under way, and all that comes after.
    for (id, after) in &told.ends {
        found.insert(*id, of_day(now + *after));
    }
    found
}

/// What is ahead of a service that is at a step.
struct Ahead {
    /// From now, as the [schedule] is from the start: when each section
    /// still to come begins, what it holds, when it and each section
    /// under way ends, and as its total how long until the service ends.
    schedule: Schedule,
    /// Each section under way and what is left of its steps: of the step
    /// that is on, and the steps after it.
    left: Vec<(StepId, Duration)>,
}

/// What is ahead of a service that is at the row `at` of `plan`: what is
/// left of the step that is on, then the rows after it as the [schedule]
/// counts them, loops and all, but each section with a time of its own
/// for that or for what it holds, whichever is more ([`Counts::Expected`]).
/// A section under way is over when its steps are, or when the time it
/// was given is up where that is later. A loop the service is in counts
/// for the rest of this time round: the clock doesn't say which round it
/// is.
fn ahead(plan: &Plan, clock: &Clock<'_>, at: usize) -> Ahead {
    let steps = plan.steps();
    let since = |time: SystemTime| clock.now.duration_since(time).unwrap_or_default();
    let on = &steps[at];
    // What's left of the step that is on: what repeats a number of times
    // counts that many times.
    let current_left = clock.current_left.unwrap_or_else(|| {
        let length = estimate(on, (clock.loaded)(on)).length * on.flow.repeat.times();
        let spent = (clock.entered)(on.id).map(since).unwrap_or_default();
        length.saturating_sub(spent)
    });
    // At a heading, the section it heads is still to come.
    let from = if on.is_section() { at } else { at + 1 };
    let mut told = Told::new(plan, clock.loaded, Counts::Expected);
    // The loops under way are not gone round again.
    told.next = told.spans.partition_point(|&(first, ..)| first < from);
    let under_way = plan
        .within(at)
        .into_iter()
        .filter_map(|id| {
            let start = plan.position(id)?;
            let stop = plan.group_end(start);
            if !steps[start].is_section() {
                return None;
            }
            let began = steps[start + 1..stop]
                .iter()
                .filter_map(|s| (clock.entered)(s.id))
                .min();
            let elapsed = began.map(since).unwrap_or_default();
            let at_least =
                own_time(plan, start).map_or(Duration::ZERO, |own| own.saturating_sub(elapsed));
            Some(UnderWay { id, stop, at_least })
        })
        .collect();
    told.under_way = under_way;
    let start = Took {
        steps: current_left,
        time: current_left,
    };
    let mut took = told.takes(from, steps.len(), start);
    told.close(steps.len(), start, &mut took);
    let left = std::mem::take(&mut told.left);
    Ahead {
        schedule: told.told(from, start + took),
        left,
    }
}

/// The timing of every section of `plan`: before the service from its
/// [schedule], and in it from what is [ahead].
pub fn timing(plan: &Plan, clock: &Clock<'_>) -> Timing {
    let steps = plan.steps();
    let since = |time: SystemTime| clock.now.duration_since(time).unwrap_or_default();
    let at = clock.current.and_then(|id| plan.position(id));
    let (told, left) = match at {
        Some(at) => {
            let Ahead { schedule, left } = ahead(plan, clock, at);
            (schedule, left)
        }
        None => (schedule(plan, clock.loaded), Vec::new()),
    };
    let end = at.map(|_| clock.now + told.total);
    let ends = section_ends(plan, clock, at, &told);

    let mut sections = Vec::new();
    let markers = steps
        .iter()
        .enumerate()
        .filter_map(|(i, step)| match step.action {
            Action::Section { budget, .. } => Some((i, step, budget)),
            _ => None,
        });
    for (start, step, budget) in markers {
        let stop = plan.group_end(start);
        // A section holds the sections in it: their steps are its steps.
        let members = &steps[start + 1..stop];
        let began = members.iter().filter_map(|s| (clock.entered)(s.id)).min();
        let phase = match at {
            Some(i) if (start + 1..stop).contains(&i) => {
                let elapsed = began.map(since).unwrap_or_default();
                let left = left
                    .iter()
                    .find(|(id, _)| *id == step.id)
                    .map_or(Duration::ZERO, |(_, left)| *left);
                Phase::Running {
                    elapsed,
                    expected: elapsed + left,
                }
            }
            Some(i) if i >= stop => {
                let ended = steps[stop..]
                    .iter()
                    .filter_map(|s| (clock.entered)(s.id))
                    .min();
                let took = began
                    .zip(ended)
                    .map(|(began, ended)| ended.duration_since(began).unwrap_or_default());
                Phase::Done { took }
            }
            _ => Phase::Coming {
                planned: told.held_of(step.id).unwrap_or_default(),
            },
        };
        sections.push(SectionTiming {
            id: step.id,
            title: step.label.clone(),
            budget,
            phase,
            done_by: step.done_by(),
            ends: ends.get(&step.id).copied(),
        });
    }
    Timing { sections, end }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use lantern_resource::{Location, ResourceId, SourceId};

    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    fn video(title: &str, seconds: Option<u64>) -> Resource {
        let source = SourceId::new("test").unwrap();
        let resource = Resource::new(
            ResourceId::new(&source, title),
            title,
            Kind::Video,
            Location::Url(title.into()),
        );
        match seconds {
            Some(s) => resource.with_meta(Resource::DURATION, s.to_string()),
            None => resource,
        }
    }

    fn verses(title: &str, slides: usize) -> Resource {
        let source = SourceId::new("test").unwrap();
        let body = vec!["verse"; slides].join("\n\n");
        Resource::new(
            ResourceId::new(&source, title),
            title,
            Kind::Text,
            Location::Inline(body),
        )
    }

    /// Alabanza (15 min): three 4-minute songs. Palabra (30 min): a sermon.
    fn service() -> (Plan, Vec<StepId>) {
        let mut plan = Plan::new("Sunday");
        let worship = plan.section("Alabanza", Some(15 * MIN));
        let a = plan.show(video("A", Some(240)));
        let b = plan.show(video("B", Some(240)));
        let c = plan.show(video("C", Some(240)));
        let word = plan.section("Palabra", Some(30 * MIN));
        let sermon = plan.push("Sermon", Action::Blank);
        (plan, vec![worship, a, b, c, word, sermon])
    }

    #[test]
    fn a_time_of_day_reads_and_writes_as_people_do() {
        let half_ten = TimeOfDay::parse("10:30").unwrap();
        assert_eq!(half_ten.to_string(), "10:30");
        assert_eq!(TimeOfDay::parse(" 9:05 ").unwrap().to_string(), "9:05");
        assert_eq!(TimeOfDay::parse("19").unwrap().to_string(), "19:00");
        for bad in ["", "10:", "10:3", "24:00", "10:60", "ten", "1030"] {
            assert_eq!(TimeOfDay::parse(bad), None, "{bad}");
        }
        assert_eq!(half_ten.plus(50 * MIN).to_string(), "11:20");
        assert_eq!(
            TimeOfDay::parse("23:50")
                .unwrap()
                .plus(20 * MIN)
                .to_string(),
            "0:10"
        );
        let json = serde_json::to_string(&half_ten).unwrap();
        assert_eq!(json, "\"10:30\"");
        assert_eq!(serde_json::from_str::<TimeOfDay>(&json).unwrap(), half_ten);
        assert!(serde_json::from_str::<TimeOfDay>("\"late\"").is_err());
    }

    #[test]
    fn the_schedule_counts_a_section_for_its_budget_or_else_its_steps() {
        let (mut plan, ids) = service();
        // A welcome before any section, and a section without a budget.
        plan.insert(
            0,
            "Welcome",
            Action::Show {
                resource: video("W", Some(120)),
            },
        );
        plan.section("Cierre", None);
        plan.show(video("Z", Some(180)));
        let close = plan.steps()[plan.len() - 2].id;
        let schedule = schedule(&plan, &|_| None);
        assert_eq!(schedule.start_of(ids[0]), Some(2 * MIN));
        // Alabanza counts for its 15 minutes, not the 12 its songs add up to.
        assert_eq!(schedule.start_of(ids[4]), Some(17 * MIN));
        assert_eq!(schedule.start_of(close), Some(47 * MIN));
        assert_eq!(schedule.total, 50 * MIN);
        assert_eq!(schedule.start_of(ids[1]), None, "a step isn't a section");
    }

    #[test]
    fn behind_is_the_expected_end_against_the_scheduled_one() {
        let starts = TimeOfDay::parse("10:30").unwrap();
        let of_day = |text: &str| TimeOfDay::parse(text).unwrap().since_midnight();
        // Should end at 11:20. At 10:50 with 35 minutes to go: 5 behind.
        assert_eq!(behind(starts, 50 * MIN, of_day("10:50"), 35 * MIN), 300);
        assert_eq!(behind(starts, 50 * MIN, of_day("10:50"), 30 * MIN), 0);
        assert_eq!(behind(starts, 50 * MIN, of_day("10:50"), 28 * MIN), -120);
        // A vigil over midnight: should end at 0:20, expected at 0:25.
        let late = TimeOfDay::parse("23:30").unwrap();
        assert_eq!(behind(late, 50 * MIN, of_day("23:55"), 30 * MIN), 300);
        assert_eq!(behind(late, 50 * MIN, of_day("0:05"), 10 * MIN), -300);
    }

    fn at(
        plan: &Plan,
        now: SystemTime,
        current: Option<StepId>,
        entered: &HashMap<StepId, SystemTime>,
    ) -> Timing {
        let entered = |id| entered.get(&id).copied();
        let loaded = |_: &Step| None;
        timing(
            plan,
            &Clock {
                now,
                current,
                entered: &entered,
                current_left: None,
                loaded: &loaded,
                of_day: None,
            },
        )
    }

    #[test]
    fn lengths_come_from_the_operator_the_source_the_media_then_a_guess() {
        let (mut plan, ids) = service();
        let step = |plan: &Plan, i: usize| plan.get(ids[i]).unwrap().clone();
        assert_eq!(estimate(&step(&plan, 1), None).length, 4 * MIN);
        assert_eq!(estimate(&step(&plan, 1), None).basis, Basis::Known);
        plan.get_mut(ids[1]).unwrap().estimate = Some(5 * MIN);
        assert_eq!(estimate(&step(&plan, 1), None).basis, Basis::Set);
        let Action::Show { resource } = &step(&plan, 1).action else {
            panic!("a video step")
        };
        assert_eq!(
            media_length(resource, None),
            Estimate {
                length: 4 * MIN,
                basis: Basis::Known
            },
            "what the video takes stays its own"
        );

        let mut unknown = Plan::new("x");
        let id = unknown.show(video("D", None));
        let d = unknown.get(id).unwrap();
        assert_eq!(
            estimate(d, None),
            Estimate {
                length: MEDIA,
                basis: Basis::Guess
            }
        );
        assert_eq!(estimate(d, Some(MIN)).basis, Basis::Known);

        let id = unknown.show(verses("Juan 3:16-18", 3));
        assert_eq!(
            estimate(unknown.get(id).unwrap(), None).length,
            3 * PER_SLIDE
        );
    }

    #[test]
    fn before_the_start_sections_are_coming_and_there_is_no_end() {
        let (plan, _) = service();
        let timing = at(&plan, SystemTime::now(), None, &HashMap::new());
        assert_eq!(
            timing.sections[0].phase,
            Phase::Coming { planned: 12 * MIN }
        );
        assert_eq!(timing.sections[0].pace(), None);
        assert_eq!(timing.end, None);
    }

    #[test]
    fn a_running_section_adds_what_is_left_to_what_has_passed() {
        let (plan, ids) = service();
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        // Song A took 6 minutes; song B started 1 minute ago.
        let entered = HashMap::from([(ids[1], start), (ids[2], start + 6 * MIN)]);
        let now = start + 7 * MIN;
        let timing = at(&plan, now, Some(ids[2]), &entered);
        let worship = &timing.sections[0];
        // 7 elapsed + 3 left of B + 4 of C = 14 of 15: within the margin.
        assert_eq!(
            worship.phase,
            Phase::Running {
                elapsed: 7 * MIN,
                expected: 14 * MIN
            }
        );
        assert_eq!(worship.pace(), Some(Pace::Tight));
        assert_eq!(timing.running().map(|s| s.title.as_str()), Some("Alabanza"));
        // The minute of its budget the songs leave over, then the sermon's
        // 30-minute budget, more than its steps.
        assert_eq!(timing.end, Some(now + 7 * MIN + MIN + 30 * MIN));
        // So a service that started 6 minutes late, and has kept to its
        // times since, is 6 minutes behind: not ahead by the spare minute.
        let starts = TimeOfDay::parse("10:00").unwrap();
        let schedule = schedule(&plan, &|_| None);
        let of_day = TimeOfDay::parse("10:13").unwrap().since_midnight();
        let ends_in = timing.end.unwrap().duration_since(now).unwrap();
        assert_eq!(behind(starts, schedule.total, of_day, ends_in), 6 * 60);
    }

    /// The timing at `now`, which is `of_day` by the clock.
    fn at_day(
        plan: &Plan,
        now: SystemTime,
        current: Option<StepId>,
        entered: &HashMap<StepId, SystemTime>,
        of_day: &str,
    ) -> Timing {
        let entered = |id| entered.get(&id).copied();
        let loaded = |_: &Step| None;
        timing(
            plan,
            &Clock {
                now,
                current,
                entered: &entered,
                current_left: None,
                loaded: &loaded,
                of_day: TimeOfDay::parse(of_day).map(TimeOfDay::since_midnight),
            },
        )
    }

    #[test]
    fn a_section_says_when_it_ends_and_how_far_past_its_time_that_is() {
        let (mut plan, ids) = service();
        let time = |text: &str| TimeOfDay::parse(text);
        for (section, by) in [(ids[0], "10:12"), (ids[4], "11:00")] {
            if let Action::Section { done_by, .. } = &mut plan.get_mut(section).unwrap().action {
                *done_by = time(by);
            }
        }
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let none = HashMap::new();
        // No start time, nothing running: no time it ends.
        let timing = at(&plan, start, None, &none);
        assert_eq!(timing.sections[0].done_by, time("10:12"));
        assert_eq!(timing.sections[0].ends, None);
        assert_eq!(timing.sections[0].late(), None);
        // From the start time, by the schedule: Alabanza for its 15
        // minutes, three past its time; Palabra in time.
        plan.starts = time("10:00");
        assert_eq!(schedule(&plan, &|_| None).end_of(ids[0]), Some(15 * MIN));
        let timing = at(&plan, start, None, &none);
        assert_eq!(timing.sections[0].ends, time("10:15"));
        assert_eq!(timing.sections[0].late(), Some(3 * MIN));
        assert_eq!(timing.sections[1].ends, time("10:45"));
        assert_eq!(timing.sections[1].late(), None);
        // Running, from now: B started a minute ago at 10:13, so 3 left
        // of it and C's 4, till 10:20. Alabanza began 10:06 and its 15
        // minutes are its to use, till 10:21; then Palabra's 30.
        let now = start + 7 * MIN;
        let entered = HashMap::from([(ids[1], start), (ids[2], start + 6 * MIN)]);
        let timing = at_day(&plan, now, Some(ids[2]), &entered, "10:13");
        assert_eq!(timing.sections[0].ends, time("10:21"));
        assert_eq!(timing.sections[0].late(), Some(9 * MIN));
        assert_eq!(timing.sections[1].ends, time("10:51"));
        // The service ends when its last section does.
        assert_eq!(timing.end, Some(now + 38 * MIN));
        // Without the time of day while it runs, it can't be told.
        let timing = at(&plan, now, Some(ids[2]), &entered);
        assert_eq!(timing.sections[0].ends, None);
        // Done: when the step after it was reached, four minutes ago.
        let entered = HashMap::from([(ids[1], start), (ids[5], start + 16 * MIN)]);
        let timing = at_day(&plan, start + 20 * MIN, Some(ids[5]), &entered, "10:20");
        assert_eq!(timing.sections[0].ends, time("10:16"));
        assert_eq!(timing.sections[0].late(), Some(4 * MIN));
    }

    #[test]
    fn a_step_after_a_sections_own_end_counts_toward_the_end_of_the_service() {
        let (mut plan, ids) = service();
        // Alabanza ends at B: C is the plan's own, after it.
        plan.reach_section(ids[0], Some(ids[2])).unwrap();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let entered = HashMap::from([(ids[1], now)]);
        let timing = at(&plan, now, Some(ids[1]), &entered);
        // A's 4 and B's, the 7 Alabanza leaves over, C's 4, Palabra's 30.
        assert_eq!(
            timing.end,
            Some(now + 4 * MIN + 4 * MIN + 7 * MIN + 4 * MIN + 30 * MIN)
        );
        // Each section ends by the same count: Alabanza when its 15
        // minutes are up, Palabra with the service, 49 minutes on.
        let timing = at_day(&plan, now, Some(ids[1]), &entered, "10:00");
        assert_eq!(timing.sections[0].ends, TimeOfDay::parse("10:15"));
        assert_eq!(timing.sections[1].ends, TimeOfDay::parse("10:49"));
    }

    #[test]
    fn a_done_section_reports_what_it_took() {
        let (plan, ids) = service();
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let entered = HashMap::from([(ids[1], start), (ids[5], start + 16 * MIN)]);
        let timing = at(&plan, start + 20 * MIN, Some(ids[5]), &entered);
        assert_eq!(
            timing.sections[0].phase,
            Phase::Done {
                took: Some(16 * MIN)
            }
        );
        assert_eq!(timing.sections[0].pace(), Some(Pace::Over));
        assert_eq!(timing.running().map(|s| s.title.as_str()), Some("Palabra"));
    }

    #[test]
    fn pace_has_a_margin_of_a_minute_or_a_tenth() {
        assert_eq!(Pace::of(10 * MIN, 15 * MIN), Pace::OnTrack);
        assert_eq!(Pace::of(14 * MIN, 15 * MIN), Pace::Tight);
        assert_eq!(Pace::of(16 * MIN, 15 * MIN), Pace::Over);
        assert_eq!(Pace::of(26 * MIN, 30 * MIN), Pace::OnTrack);
        assert_eq!(
            Pace::of(28 * MIN, 30 * MIN),
            Pace::Tight,
            "a tenth of 30 is 3"
        );
    }

    #[test]
    fn a_section_in_another_counts_once() {
        let mut plan = Plan::new("Sabbath");
        let music = plan.section("Music", None);
        let praise = plan.section("Praise", Some(10 * MIN));
        plan.show(video("A", Some(120)));
        let reading = plan.section("Reading", None);
        plan.show(video("B", Some(60)));
        let sermon = plan.section("Sermon", None);
        plan.show(video("C", Some(300)));
        assert!(plan.nest(praise, true));
        assert!(plan.nest(reading, true));

        // Music has no budget: Praise for its 10 min, Reading for its step.
        let schedule = schedule(&plan, &|_| None);
        assert_eq!(schedule.start_of(music), Some(Duration::ZERO));
        assert_eq!(schedule.start_of(praise), Some(Duration::ZERO));
        assert_eq!(schedule.start_of(reading), Some(10 * MIN));
        assert_eq!(schedule.start_of(sermon), Some(11 * MIN));
        assert_eq!(schedule.total, 16 * MIN);

        // Before the service, Music says what all its steps add up to.
        let entered = |_| None;
        let loaded = |_: &Step| None;
        let clock = Clock {
            now: SystemTime::UNIX_EPOCH,
            current: None,
            entered: &entered,
            current_left: None,
            loaded: &loaded,
            of_day: None,
        };
        let timing = timing(&plan, &clock);
        let planned = |id| match timing.sections.iter().find(|s| s.id == id).unwrap().phase {
            Phase::Coming { planned } => planned,
            other => panic!("{other:?}"),
        };
        assert_eq!(planned(music), 3 * MIN);
        assert_eq!(planned(praise), 2 * MIN);
        assert_eq!(planned(reading), MIN);
    }

    #[test]
    fn until_a_time_says_how_many_rounds_and_how_far_past_it_ends() {
        use crate::Ending;
        let mut plan = Plan::new("Sabbath");
        let welcome = plan.show(video("Welcome", Some(240)));
        let music = plan.section("Music", None);
        let a = plan.show(video("A", Some(180)));
        let b = plan.show(video("B", Some(120)));
        let at = |text: &str| TimeOfDay::parse(text).unwrap();
        let ends = |plan: &Plan, of, time: &str, ending| {
            lands(plan, of, at(time), ending, &|_| None).unwrap().ends
        };
        let came = |rounds, time: &str, over, cut| {
            Some(Ends {
                rounds,
                at: at(time),
                over,
                cut,
            })
        };
        // With no start time: only how long once round takes.
        let got = lands(&plan, Some(music), at("10:30"), Ending::Round, &|_| None).unwrap();
        assert_eq!((got.round, got.ends), (5 * MIN, None));
        // Starting 10:00, Music begins 10:04 and takes 5 min a round: A
        // from :04, B from :07. 10:30 comes a minute into the sixth A.
        plan.starts = Some(at("10:00"));
        // The round is finished: 10:34.
        assert_eq!(
            ends(&plan, Some(music), "10:30", Ending::Round),
            came(6, "10:34", 4 * MIN, None)
        );
        // The step is finished: A ends 10:32, and B is left out.
        assert_eq!(
            ends(&plan, Some(music), "10:30", Ending::Step),
            came(6, "10:32", 2 * MIN, None)
        );
        // There and then: A is cut a minute in.
        assert_eq!(
            ends(&plan, Some(music), "10:30", Ending::Sharp),
            came(6, "10:30", Duration::ZERO, Some((a, MIN)))
        );
        // Into B: its end is the round's.
        assert_eq!(
            ends(&plan, Some(music), "10:33", Ending::Step),
            came(6, "10:34", MIN, None)
        );
        assert_eq!(
            ends(&plan, Some(music), "10:33", Ending::Sharp),
            came(6, "10:33", Duration::ZERO, Some((b, MIN)))
        );
        // Ending right on the time is not gone round again, however it ends.
        for ending in [Ending::Round, Ending::Step, Ending::Sharp] {
            assert_eq!(
                ends(&plan, Some(music), "10:29", ending),
                came(5, "10:29", Duration::ZERO, None),
                "{ending:?}"
            );
        }
        // A time already past when it begins: once round, or its first
        // step, or nothing of it.
        assert_eq!(
            ends(&plan, Some(music), "10:02", Ending::Round),
            came(1, "10:09", 7 * MIN, None)
        );
        assert_eq!(
            ends(&plan, Some(music), "10:02", Ending::Step),
            came(1, "10:07", 5 * MIN, None)
        );
        assert_eq!(
            ends(&plan, Some(music), "10:02", Ending::Sharp),
            came(1, "10:04", 2 * MIN, None)
        );
        // A step by itself: A begins 10:04, three minutes a time.
        assert_eq!(
            ends(&plan, Some(a), "10:12", Ending::Round),
            came(3, "10:13", MIN, None)
        );
        // The plan: nine minutes round, from 10:00.
        assert_eq!(
            ends(&plan, None, "10:20", Ending::Round),
            came(3, "10:27", 7 * MIN, None)
        );
        // What is before it counts where it sits.
        assert_eq!(
            schedule(&plan, &|_| None).first_at(welcome),
            Some(Duration::ZERO)
        );
    }

    #[test]
    fn what_repeats_counts_as_often_as_it_comes() {
        use crate::{Flow, Repeat};
        let mut plan = Plan::new("Sabbath");
        let music = plan.section("Music", None);
        let a = plan.show(video("A", Some(120)));
        plan.show(video("B", Some(60)));
        let sermon = plan.section("Sermon", Some(20 * MIN));
        plan.show(video("C", Some(300)));
        // A twice each time, Music three times round: (2+2+1) x 3.
        let times = |times| Flow {
            repeat: Repeat::Times(times),
            ..Flow::default()
        };
        plan.get_mut(a).unwrap().flow.repeat = Repeat::Times(2);
        plan.set_flow(music, times(3)).unwrap();
        // A section's time is for all of it, repeats and all.
        plan.set_flow(sermon, times(2)).unwrap();
        let got = schedule(&plan, &|_| None);
        assert_eq!(got.start_of(sermon), Some(15 * MIN));
        assert_eq!(got.total, 35 * MIN);
        assert!(!got.open);
        // Until you go elsewhere has no number: counted once, and said.
        let forever = Flow {
            repeat: Repeat::Forever,
            ..Flow::default()
        };
        plan.set_flow(music, forever).unwrap();
        let got = schedule(&plan, &|_| None);
        assert_eq!(got.total, 25 * MIN);
        assert!(got.open);
        // Before the service, Music says its steps as often as it comes.
        plan.set_flow(music, times(3)).unwrap();
        let entered = |_| None;
        let loaded = |_: &Step| None;
        let clock = Clock {
            now: SystemTime::UNIX_EPOCH,
            current: None,
            entered: &entered,
            current_left: None,
            loaded: &loaded,
            of_day: None,
        };
        assert_eq!(
            timing(&plan, &clock).sections[0].phase,
            Phase::Coming { planned: 15 * MIN }
        );
    }

    /// Music: A (2 min), B (1 min). Sermon (20 min): C (5 min), D (3 min).
    fn two_parts() -> (Plan, [StepId; 6]) {
        let mut plan = Plan::new("Sabbath");
        let music = plan.section("Music", None);
        let a = plan.show(video("A", Some(120)));
        let b = plan.show(video("B", Some(60)));
        let sermon = plan.section("Sermon", Some(20 * MIN));
        let c = plan.show(video("C", Some(300)));
        let d = plan.show(video("D", Some(180)));
        (plan, [music, a, b, sermon, c, d])
    }

    #[test]
    fn a_loop_across_a_heading_counts_its_steps_as_often_as_they_come() {
        use crate::{Flow, Repeat};
        let (mut plan, [music, a, b, sermon, c, d]) = two_parts();
        // B and C three times round: Sermon is cut across, so it counts
        // for its steps and not its 20 minutes.
        let looped = plan.loop_over(b, c).unwrap();
        let thrice = Flow {
            repeat: Repeat::Times(3),
            ..Flow::default()
        };
        plan.set_flow(looped, thrice).unwrap();
        let got = schedule(&plan, &|_| None);
        // A 2, then (B 1 + C 5) x 3, then D 3.
        assert_eq!(got.total, 23 * MIN);
        assert_eq!(got.start_of(music), Some(Duration::ZERO));
        assert_eq!(got.first_at(b), Some(2 * MIN));
        // Sermon's heading is among the loop's rows: it first comes
        // after B, the first time round.
        assert_eq!(got.start_of(sermon), Some(3 * MIN));
        assert_eq!(got.first_at(c), Some(3 * MIN));
        assert_eq!(got.first_at(d), Some(20 * MIN));
        // A loop round all of Sermon and more leaves Sermon whole: its
        // 20 minutes, each time round.
        plan.remove_span(looped);
        plan.loop_over(a, d).unwrap();
        let got = schedule(&plan, &|_| None);
        assert_eq!(got.total, (3 + 20) * 2 * MIN);
        assert_eq!(got.start_of(sermon), Some(3 * MIN));
        // And one wholly in Sermon is inside its 20 minutes.
        let (mut plan, [.., c, d]) = two_parts();
        plan.loop_over(c, d).unwrap();
        assert_eq!(schedule(&plan, &|_| None).total, 23 * MIN);
    }

    #[test]
    fn a_span_until_a_time_says_how_it_comes_out_as_a_section_does() {
        use crate::Ending;
        let (mut plan, [_, a, b, _, c, _]) = two_parts();
        let at = |text: &str| TimeOfDay::parse(text).unwrap();
        plan.starts = Some(at("10:00"));
        // B and C, across the heading: it begins 10:02 after A, and once
        // round takes 6 minutes, not Sermon's 20: it holds only C of it.
        // 10:17 comes two minutes into the third C.
        let looped = plan.loop_over(b, c).unwrap();
        let got = lands(&plan, looped, at("10:17"), Ending::Sharp, &|_| None).unwrap();
        assert_eq!(got.round, 6 * MIN);
        assert_eq!(
            got.ends,
            Some(Ends {
                rounds: 3,
                at: at("10:17"),
                over: Duration::ZERO,
                cut: Some((c, 2 * MIN)),
            })
        );
        // A span in it counts in its round: A to C, with B and C twice.
        let outer = plan.loop_over(a, c).unwrap();
        let got = lands(&plan, outer, at("10:15"), Ending::Round, &|_| None).unwrap();
        assert_eq!(got.round, (2 + 6 * 2) * MIN);
        assert_eq!(got.ends.map(|ends| ends.rounds), Some(2));
    }

    const SONG: Duration = Duration::from_secs(68);

    /// A welcome (2 min); Worship: three songs of 1:08, so 3:24; Word: a
    /// sermon (5 min).
    fn worship() -> (Plan, [StepId; 7]) {
        let mut plan = Plan::new("Sunday");
        let welcome = plan.show(video("Welcome", Some(120)));
        let worship = plan.section("Worship", None);
        let a = plan.show(video("A", Some(68)));
        let b = plan.show(video("B", Some(68)));
        let c = plan.show(video("C", Some(68)));
        let word = plan.section("Word", None);
        let sermon = plan.show(video("Sermon", Some(300)));
        (plan, [welcome, worship, a, b, c, word, sermon])
    }

    fn give(plan: &mut Plan, section: StepId, time: Option<Duration>) {
        if let Action::Section { budget, .. } = &mut plan.get_mut(section).unwrap().action {
            *budget = time;
        }
    }

    fn planned(timing: &Timing, id: StepId) -> Duration {
        match timing.sections.iter().find(|s| s.id == id).unwrap().phase {
            Phase::Coming { planned } => planned,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_loop_in_a_section_counts_in_the_total_and_in_what_the_section_says() {
        let (mut plan, [_, worship, a, _, c, word, _]) = worship();
        plan.starts = TimeOfDay::parse("10:00");
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let none = HashMap::new();
        // Once through: Worship is its three songs, 3:24.
        let once = schedule(&plan, &|_| None);
        assert_eq!(once.total, 7 * MIN + 3 * SONG);
        assert_eq!(once.held_of(worship), Some(3 * SONG));
        let timing = at(&plan, now, None, &none);
        assert_eq!(planned(&timing, worship), 3 * SONG);
        assert_eq!(timing.sections[0].ends, TimeOfDay::parse("10:05"));
        // The songs twice round: 6:48, in the plan's total and in what
        // the section says it holds, and it ends that much later.
        plan.loop_over(a, c).unwrap();
        let twice = schedule(&plan, &|_| None);
        assert_eq!(twice.total, once.total + 3 * SONG);
        assert_eq!(twice.filled, twice.total);
        assert_eq!(twice.held_of(worship), Some(6 * SONG));
        assert_eq!(twice.start_of(word), Some(2 * MIN + 6 * SONG));
        let timing = at(&plan, now, None, &none);
        assert_eq!(planned(&timing, worship), 6 * SONG);
        assert_eq!(planned(&timing, word), 5 * MIN);
        assert_eq!(timing.sections[0].ends, TimeOfDay::parse("10:08"));
        assert_eq!(timing.sections[1].ends, TimeOfDay::parse("10:13"));
    }

    #[test]
    fn a_loop_ahead_counts_in_a_service_under_way() {
        let (mut plan, [welcome, worship, a, _, c, word, _]) = worship();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        // A minute into the welcome, at 10:01: a minute of it is left.
        let entered = HashMap::from([(welcome, now - MIN)]);
        let entered_at = |id| entered.get(&id).copied();
        let loaded = |_: &Step| None;
        let clock = Clock {
            now,
            current: Some(welcome),
            entered: &entered_at,
            current_left: None,
            loaded: &loaded,
            of_day: None,
        };
        let once = ahead(&plan, &clock, 0).schedule;
        assert_eq!(once.end_of(worship), Some(MIN + 3 * SONG));
        assert_eq!(once.total, 6 * MIN + 3 * SONG);
        let end = timing(&plan, &clock).end;
        assert_eq!(end, Some(now + 6 * MIN + 3 * SONG));
        // The songs twice round: Worship holds and ends 3:24 more, and
        // so do what follows it and the service.
        plan.loop_over(a, c).unwrap();
        let twice = ahead(&plan, &clock, 0).schedule;
        assert_eq!(twice.held_of(worship), Some(6 * SONG));
        assert_eq!(twice.end_of(worship), Some(MIN + 6 * SONG));
        assert_eq!(twice.end_of(word), Some(6 * MIN + 6 * SONG));
        assert_eq!(twice.total, once.total + 3 * SONG);
        let timing = at_day(&plan, now, Some(welcome), &entered, "10:01");
        assert_eq!(planned(&timing, worship), 6 * SONG);
        assert_eq!(timing.sections[0].ends, TimeOfDay::parse("10:08"));
        assert_eq!(timing.sections[1].ends, TimeOfDay::parse("10:13"));
        assert_eq!(timing.end, Some(now + 6 * MIN + 6 * SONG));
        // Which is what the schedule has left, a minute in: on time.
        let total = schedule(&plan, &|_| None).total;
        assert_eq!(timing.end, Some(now - MIN + total));
    }

    #[test]
    fn a_running_section_counts_a_loop_ahead_and_the_rest_of_one_under_way() {
        let mut plan = Plan::new("Sunday");
        let worship = plan.section("Worship", None);
        let intro = plan.show(video("Intro", Some(60)));
        let a = plan.show(video("A", Some(68)));
        let b = plan.show(video("B", Some(68)));
        plan.section("Word", None);
        plan.show(video("Sermon", Some(300)));
        plan.loop_over(a, b).unwrap();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        // At the intro, just begun: its minute, then the songs twice.
        let entered = HashMap::from([(intro, now)]);
        let timing = at(&plan, now, Some(intro), &entered);
        assert_eq!(
            timing.sections[0].phase,
            Phase::Running {
                elapsed: Duration::ZERO,
                expected: MIN + 4 * SONG
            }
        );
        assert_eq!(timing.end, Some(now + MIN + 4 * SONG + 5 * MIN));
        // In the loop, at A just begun: the rest of this time round. The
        // clock doesn't say which round it is.
        let entered = HashMap::from([(intro, now - MIN), (a, now)]);
        let timing = at(&plan, now, Some(a), &entered);
        assert_eq!(
            timing.sections[0].phase,
            Phase::Running {
                elapsed: MIN,
                expected: MIN + 2 * SONG
            }
        );
        assert_eq!(worship, timing.sections[0].id);
        assert_eq!(timing.end, Some(now + 2 * SONG + 5 * MIN));
    }

    #[test]
    fn every_way_of_coming_again_counts_together() {
        use crate::{Flow, Repeat};
        // Music: Praise (A, a minute, twice itself; B, a minute), then C.
        let mut plan = Plan::new("Sabbath");
        let music = plan.section("Music", None);
        let praise = plan.section("Praise", None);
        let a = plan.show(video("A", Some(60)));
        let b = plan.show(video("B", Some(60)));
        let c = plan.show(video("C", Some(60)));
        assert!(plan.nest(praise, true));
        plan.reach_section(praise, Some(b)).unwrap();
        let times = |times| Flow {
            repeat: Repeat::Times(times),
            ..Flow::default()
        };
        plan.get_mut(a).unwrap().flow.repeat = Repeat::Times(2);
        // A and B three times round, Praise twice, Music twice.
        let looped = plan.loop_over(a, b).unwrap();
        plan.set_flow(looped, times(3)).unwrap();
        plan.set_flow(praise, times(2)).unwrap();
        plan.set_flow(music, times(2)).unwrap();
        // Praise: (2 + 1) x 3 x 2. Music: that and C, twice.
        let got = schedule(&plan, &|_| None);
        assert_eq!(got.held_of(praise), Some(18 * MIN));
        assert_eq!(got.held_of(music), Some(38 * MIN));
        assert_eq!((got.total, got.filled), (38 * MIN, 38 * MIN));
        assert_eq!(got.first_at(c), Some(18 * MIN));
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let timing = at(&plan, now, None, &HashMap::new());
        assert_eq!(planned(&timing, praise), 18 * MIN);
        assert_eq!(planned(&timing, music), 38 * MIN);
        // Given 10 minutes, Praise is meant to take them, each time
        // round Music: it holds what it held.
        give(&mut plan, praise, Some(10 * MIN));
        let got = schedule(&plan, &|_| None);
        assert_eq!(got.first_at(c), Some(10 * MIN));
        assert_eq!((got.total, got.filled), (22 * MIN, 38 * MIN));
        assert_eq!(got.held_of(praise), Some(18 * MIN));
        assert_eq!(got.end_of(praise), Some(10 * MIN));
    }

    #[test]
    fn a_section_over_its_time_is_meant_to_take_it_and_expected_to_take_longer() {
        let (mut plan, [welcome, worship, a, _, c, word, _]) = worship();
        plan.loop_over(a, c).unwrap();
        give(&mut plan, worship, Some(5 * MIN));
        // As it was meant to go: Worship for its 5 minutes, though it
        // holds 6:48.
        let got = schedule(&plan, &|_| None);
        assert_eq!(got.total, 12 * MIN);
        assert_eq!(got.filled, 7 * MIN + 6 * SONG);
        assert_eq!(got.held_of(worship), Some(6 * SONG));
        assert_eq!(got.start_of(word), Some(7 * MIN));
        // Under way, it is expected to take what it holds: the service
        // ends 1:48 behind.
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let entered = HashMap::from([(welcome, now)]);
        let timing = at(&plan, now, Some(welcome), &entered);
        assert_eq!(planned(&timing, worship), 6 * SONG);
        assert_eq!(timing.end, Some(now + 7 * MIN + 6 * SONG));
    }

    #[test]
    fn the_service_ends_when_its_last_section_does() {
        // Music holds Praise (10 min: A, 2 min) and Reading (B, 1 min);
        // then Sermon (C, 5 min).
        let mut plan = Plan::new("Sabbath");
        let music = plan.section("Music", None);
        let praise = plan.section("Praise", Some(10 * MIN));
        let a = plan.show(video("A", Some(120)));
        let reading = plan.section("Reading", None);
        plan.show(video("B", Some(60)));
        let sermon = plan.section("Sermon", None);
        plan.show(video("C", Some(300)));
        assert!(plan.nest(praise, true));
        assert!(plan.nest(reading, true));
        // At A, just begun at 10:00: Praise has its 10 minutes, and all
        // after it waits for them, as the schedule has it.
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let entered = HashMap::from([(a, now)]);
        let timing = at_day(&plan, now, Some(a), &entered, "10:00");
        let ends = |id| timing.sections.iter().find(|s| s.id == id).unwrap().ends;
        assert_eq!(ends(praise), TimeOfDay::parse("10:10"));
        assert_eq!(ends(reading), TimeOfDay::parse("10:11"));
        assert_eq!(ends(music), TimeOfDay::parse("10:11"));
        assert_eq!(ends(sermon), TimeOfDay::parse("10:16"));
        assert_eq!(timing.end, Some(now + 16 * MIN));
        assert_eq!(schedule(&plan, &|_| None).total, 16 * MIN);
        // What Music is expected to take is its steps: 2 and 1.
        let music = timing.sections.iter().find(|s| s.id == music).unwrap();
        assert_eq!(
            music.phase,
            Phase::Running {
                elapsed: Duration::ZERO,
                expected: 3 * MIN
            }
        );
    }

    #[test]
    fn a_section_a_loop_cuts_across_holds_its_steps_once() {
        use crate::{Flow, Repeat};
        let (mut plan, [music, _, b, sermon, c, d]) = two_parts();
        let looped = plan.loop_over(b, c).unwrap();
        let thrice = Flow {
            repeat: Repeat::Times(3),
            ..Flow::default()
        };
        plan.set_flow(looped, thrice).unwrap();
        // The loop's rounds are neither section's own. A loop wholly in
        // Sermon is.
        let got = schedule(&plan, &|_| None);
        assert_eq!(got.held_of(music), Some(3 * MIN));
        assert_eq!(got.held_of(sermon), Some(8 * MIN));
        plan.remove_span(looped);
        plan.loop_over(c, d).unwrap();
        let got = schedule(&plan, &|_| None);
        assert_eq!(got.held_of(sermon), Some(16 * MIN));
        let timing = at(&plan, SystemTime::UNIX_EPOCH, None, &HashMap::new());
        assert_eq!(planned(&timing, sermon), 16 * MIN);
    }

    /// What `session` says is on the road ahead, `now`, with each step
    /// as long as it is estimated and `left` of the step that is on;
    /// and what the timing of the service has for when each of them
    /// first comes. The two are the same.
    fn road_and_timing(
        session: &crate::Session,
        now: SystemTime,
        left: Duration,
    ) -> Vec<(String, Duration)> {
        let plan = session.plan();
        let entered = |id| session.entered(id);
        let loaded = |_: &Step| None;
        let clock = Clock {
            now,
            current: session.current().map(|step| step.id),
            entered: &entered,
            current_left: Some(left),
            loaded: &loaded,
            of_day: None,
        };
        let at = session.current_index().unwrap();
        let told = ahead(plan, &clock, at).schedule;
        let road = session.ahead(|step| estimate(step, None).length, left, now, 100);
        assert!(!road.is_empty());
        road.iter()
            .map(|coming| {
                let step = plan.get(coming.step).unwrap();
                assert_eq!(
                    told.first_at(coming.step),
                    Some(coming.after),
                    "{} on the road and in the timing",
                    step.label
                );
                (step.label.clone(), coming.after)
            })
            .collect()
    }

    #[test]
    fn the_road_ahead_waits_for_a_section_budget_as_the_timing_does() {
        // A welcome; Alabanza, 15 minutes for 12 of songs; Palabra, 30
        // minutes for a sermon; Anuncios, 5 minutes with no steps; and
        // the close.
        let (mut plan, ids) = service();
        plan.insert(
            0,
            "Welcome",
            Action::Show {
                resource: video("W", Some(120)),
            },
        );
        plan.section("Anuncios", Some(5 * MIN));
        plan.section("Cierre", None);
        plan.show(video("Z", Some(180)));
        let sermon = estimate(plan.get(ids[5]).unwrap(), None).length;
        let palabra = (30 * MIN).max(sermon);
        let mut session = crate::Session::new(plan);

        // At the welcome, two minutes of it left: Alabanza begins after
        // it and holds the sermon back to its 15 minutes, not the songs'
        // 12; Anuncios takes its 5 though it has nothing in it.
        session.next();
        let now = session.entered(session.current().unwrap().id).unwrap();
        let road = road_and_timing(&session, now, 2 * MIN);
        let names: Vec<&str> = road.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["A", "B", "C", "Sermon", "Z"]);
        let times: Vec<Duration> = road.iter().map(|(_, after)| *after).collect();
        assert_eq!(
            times,
            [
                2 * MIN,
                6 * MIN,
                10 * MIN,
                17 * MIN,
                17 * MIN + palabra + 5 * MIN
            ]
        );

        // Five minutes into Alabanza, at B with four minutes of it left:
        // the sermon still waits for the ten minutes Alabanza has left.
        session.next();
        session.next();
        let now = session.entered(ids[1]).unwrap() + 5 * MIN;
        let road = road_and_timing(&session, now, 4 * MIN);
        let times: Vec<Duration> = road.iter().map(|(_, after)| *after).collect();
        assert_eq!(
            times,
            [4 * MIN, 10 * MIN, 10 * MIN + palabra + 5 * MIN],
            "C, the sermon, Z"
        );
    }
}
