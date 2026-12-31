//! How long things take, and whether a section is keeping to its budget.
//!
//! A step's length comes, in order, from the operator's
//! [estimate](crate::Step::estimate), the length its source gives
//! ([`Resource::DURATION`]), the length of its media once the app has loaded
//! it, and otherwise a guess by kind. Nothing here stops the service: it
//! only reports.
//!
//! Every length of more than one step is added up in one place, one walk
//! over the rows: the [schedule] of the plan as it was meant to go, and the
//! [timing] of a service under way with the road ahead, are both that walk,
//! so what the plan comes to, when each section ends and when each step
//! comes can't disagree.

use std::collections::HashMap;
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use lantern_resource::{Kind, Resource};
use lantern_showman::{Layout, Look, TextLayout, text_slides};
use serde::{Deserialize, Serialize};

use crate::{Action, Plan, Step, StepId};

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
        Kind::Text => PER_SLIDE * slides(resource),
        Kind::Video | Kind::Audio => MEDIA,
        Kind::Document | Kind::Presentation => DOCUMENT,
        _ => STILL,
    }
}

/// How many slides a text takes in the usual look. Counted once for its
/// words: every snapshot asks for each text of the plan several times over,
/// and to split a page of text takes a quarter of a millisecond.
fn slides(resource: &Resource) -> u32 {
    static COUNTED: LazyLock<Mutex<HashMap<u64, u32>>> = LazyLock::new(Mutex::default);
    let mut words = DefaultHasher::new();
    (resource.location.as_text(), TextLayout::of(resource).name()).hash(&mut words);
    let mut counted = COUNTED.lock().unwrap_or_else(PoisonError::into_inner);
    if counted.len() >= 10_000 {
        counted.clear();
    }
    *counted.entry(words.finish()).or_insert_with(|| {
        let split = text_slides(resource, &Layout::One, &Look::default());
        let count: usize = split.iter().flatten().map(Vec::len).sum();
        count.max(1) as u32
    })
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

/// What a section with a budget counts for. Without one it counts for
/// its steps, either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Counts {
    /// Its budget, whatever its steps come to: the plan as it was meant to
    /// go, which a service is held against.
    Meant,
    /// Its budget or its steps, whichever is longer: what to expect of a
    /// service under way. The budget is the section's to use.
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

/// A section laid out in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Laid {
    /// Its heading.
    pub id: StepId,
    /// When it starts.
    pub start: Duration,
    /// When it ends: after its budget, or its steps.
    pub end: Duration,
    /// What its steps come to, its budget left out.
    pub held: Duration,
}

/// The plan, or what is left of it, laid out in time: how long after the
/// start (or after now, for a service under way) each section and step
/// comes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Schedule {
    /// Each section, in order.
    pub sections: Vec<Laid>,
    /// Each step, in order, with when it starts.
    pub steps: Vec<(StepId, Duration)>,
    /// From the start to the end.
    pub total: Duration,
    /// What the steps alone come to: every budget left out.
    pub filled: Duration,
}

impl Schedule {
    /// The section with the heading `id`.
    pub fn section(&self, id: StepId) -> Option<&Laid> {
        self.sections.iter().find(|section| section.id == id)
    }

    /// When `id` starts: a section, or a step.
    pub fn start_of(&self, id: StepId) -> Option<Duration> {
        self.section(id).map(|section| section.start).or_else(|| {
            self.steps
                .iter()
                .find(|(step, _)| *step == id)
                .map(|(_, at)| *at)
        })
    }
}

/// A section the walk is in: one it came to, or the one a service is in.
#[derive(Debug, Clone, Copy)]
struct Open {
    id: StepId,
    start: Duration,
    budget: Option<Duration>,
    held: Duration,
}

/// The one walk: the rows of `plan` from `from` on, the first `start` after
/// the point the walk counts from, each step for its `length` and each
/// section as `counts` says. `open` is the section the walk begins in,
/// part-way through.
fn lay_out(
    plan: &Plan,
    from: usize,
    start: Duration,
    mut open: Option<Open>,
    counts: Counts,
    length: &dyn Fn(&Step) -> Duration,
) -> Schedule {
    let mut schedule = Schedule::default();
    let mut time = start;
    let close = |open: Option<Open>, time: &mut Duration, sections: &mut Vec<Laid>| {
        let Some(open) = open else {
            return;
        };
        let end = open.start + counts.section(open.budget, open.held);
        *time = end;
        sections.push(Laid {
            id: open.id,
            start: open.start,
            end,
            held: open.held,
        });
    };
    let steps = plan.steps();
    for step in &steps[from.min(steps.len())..] {
        if let Action::Section { budget, .. } = step.action {
            close(open.take(), &mut time, &mut schedule.sections);
            open = Some(Open {
                id: step.id,
                start: time,
                budget,
                held: Duration::ZERO,
            });
            continue;
        }
        let took = length(step);
        schedule.steps.push((step.id, time));
        time += took;
        schedule.filled += took;
        if let Some(open) = &mut open {
            open.held += took;
        }
    }
    close(open, &mut time, &mut schedule.sections);
    schedule.total = time;
    schedule
}

/// The schedule of `plan` as it was meant to go: each section for its
/// budget, or without one its steps. `loaded` is a step's media length,
/// once loaded.
pub fn schedule(plan: &Plan, loaded: &dyn Fn(&Step) -> Option<Duration>) -> Schedule {
    let length = |step: &Step| estimate(step, loaded(step)).length;
    lay_out(plan, 0, Duration::ZERO, None, Counts::Meant, &length)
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
        /// What its steps come to ([`Laid::held`]).
        planned: Duration,
    },
    /// Under way: `elapsed` since its first step was reached, and the
    /// `expected` total once the rest of it is done.
    Running {
        /// Since its first step was reached.
        elapsed: Duration,
        /// The total, once what is left of the step that is on and the
        /// steps after it in the section are done.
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
    /// The section's heading.
    pub id: StepId,
    /// The heading's label.
    pub title: String,
    /// How long it should take, if the operator said.
    pub budget: Option<Duration>,
    /// Where it is in the service.
    pub phase: Phase,
    /// The time of day it is over, to the minute below: as planned from
    /// the plan's start time before the service runs, as expected from now
    /// while it runs, and once done, when it was. `None` where that can't
    /// be told: no start time before the service, or no time of day while
    /// it runs.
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
}

/// A step still to come, as the service will reach it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coming {
    /// The step.
    pub step: StepId,
    /// How long from now until it starts; before the service, from the
    /// start.
    pub after: Duration,
    /// Whether the step before it goes on to it by itself
    /// ([`Step::goes_on`]); if not, it waits for the operator.
    pub joined: bool,
}

/// The whole plan's timing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Timing {
    /// Every section, in order.
    pub sections: Vec<SectionTiming>,
    /// When the service is expected to end, once it has started.
    pub end: Option<SystemTime>,
    /// The road ahead: every step after the one that is on, or every step
    /// before the service, in order, with when it comes.
    pub ahead: Vec<Coming>,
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
    /// The step the service is at.
    pub current: Option<StepId>,
    /// When a step was first reached.
    pub entered: &'a dyn Fn(StepId) -> Option<SystemTime>,
    /// What's left of the current step, when the stage knows exactly (a
    /// playing video). Otherwise its estimate less the time spent on it.
    pub current_left: Option<Duration>,
    /// A step's media length, once loaded.
    pub loaded: &'a dyn Fn(&Step) -> Option<Duration>,
    /// The time of day now, as time since midnight, when it is known: for
    /// saying at what time each section ends.
    pub of_day: Option<Duration>,
}

/// The time of day `since_midnight` is, past midnight if need be.
fn of_day(since_midnight: Duration) -> TimeOfDay {
    TimeOfDay(0).plus(since_midnight)
}

/// What is ahead of a service at the row `at` of `plan`, from now: what is
/// left of the step that is on, then the rows after it, each section for
/// its budget or its steps, whichever is longer ([`Counts::Expected`]). The
/// section under way counts for what is left of its budget.
fn from_now(
    plan: &Plan,
    clock: &Clock<'_>,
    at: usize,
    length: &dyn Fn(&Step) -> Duration,
) -> Schedule {
    let steps = plan.steps();
    let since = |time: SystemTime| clock.now.duration_since(time).unwrap_or_default();
    let on = &steps[at];
    let left = clock.current_left.unwrap_or_else(|| {
        let spent = (clock.entered)(on.id).map(since).unwrap_or_default();
        length(on).saturating_sub(spent)
    });
    if on.is_section() {
        // At a heading, the section it heads is still to come.
        return lay_out(plan, at, left, None, Counts::Expected, length);
    }
    let open = plan.heading_of(at).map(|heading| {
        let began = steps[heading + 1..plan.group_end(heading)]
            .iter()
            .filter_map(|step| (clock.entered)(step.id))
            .min();
        let elapsed = began.map(since).unwrap_or_default();
        let budget = match steps[heading].action {
            Action::Section { budget, .. } => budget,
            _ => None,
        };
        Open {
            id: steps[heading].id,
            start: Duration::ZERO,
            budget: budget.map(|budget| budget.saturating_sub(elapsed)),
            held: left,
        }
    });
    lay_out(plan, at + 1, left, open, Counts::Expected, length)
}

/// The timing of every section of `plan`, and the road ahead: before the
/// service from its [schedule], and in it from what is ahead.
pub fn timing(plan: &Plan, clock: &Clock<'_>) -> Timing {
    let steps = plan.steps();
    let since = |time: SystemTime| clock.now.duration_since(time).unwrap_or_default();
    let length = |step: &Step| estimate(step, (clock.loaded)(step)).length;
    let at = clock.current.and_then(|id| plan.position(id));
    let meant = schedule(plan, clock.loaded);
    let expected = match at {
        Some(at) => from_now(plan, clock, at, &length),
        None => lay_out(plan, 0, Duration::ZERO, None, Counts::Expected, &length),
    };
    let first_reached = |rows: &[Step]| rows.iter().filter_map(|s| (clock.entered)(s.id)).min();
    let day = Duration::from_secs(24 * 60 * 60);

    let mut sections = Vec::new();
    for (start, step) in steps.iter().enumerate() {
        let Action::Section { budget, .. } = step.action else {
            continue;
        };
        let stop = plan.group_end(start);
        let began = first_reached(&steps[start + 1..stop]);
        let (phase, ends) = match at {
            Some(i) if (start + 1..stop).contains(&i) => {
                let elapsed = began.map(since).unwrap_or_default();
                let laid = expected.section(step.id);
                let left = laid.map_or(Duration::ZERO, |laid| laid.held);
                let ends = clock
                    .of_day
                    .zip(laid)
                    .map(|(now, laid)| of_day(now + laid.end));
                let phase = Phase::Running {
                    elapsed,
                    expected: elapsed + left,
                };
                (phase, ends)
            }
            Some(i) if i >= stop => {
                let ended = first_reached(&steps[stop..]);
                let took = began
                    .zip(ended)
                    .map(|(began, ended)| ended.duration_since(began).unwrap_or_default());
                let ends = clock
                    .of_day
                    .zip(ended)
                    .map(|(now, ended)| of_day(now + day - since(ended).min(day)));
                (Phase::Done { took }, ends)
            }
            _ => {
                let planned = meant.section(step.id).map_or(Duration::ZERO, |s| s.held);
                let ends = match at {
                    Some(_) => clock
                        .of_day
                        .zip(expected.section(step.id))
                        .map(|(now, laid)| of_day(now + laid.end)),
                    None => plan
                        .starts
                        .zip(meant.section(step.id))
                        .map(|(starts, laid)| starts.plus(laid.end)),
                };
                (Phase::Coming { planned }, ends)
            }
        };
        sections.push(SectionTiming {
            id: step.id,
            title: step.label.clone(),
            budget,
            phase,
            ends,
        });
    }

    let mut joined = at.is_some_and(|at| plan.goes_on(steps[at].id));
    let ahead = expected
        .steps
        .iter()
        .map(|&(step, after)| {
            let coming = Coming {
                step,
                after,
                joined,
            };
            joined = plan.goes_on(step);
            coming
        })
        .collect();
    Timing {
        sections,
        end: at.map(|_| clock.now + expected.total),
        ahead,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use lantern_resource::{Location, ResourceId, SourceId};

    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    fn video(title: &str, seconds: Option<u64>) -> Resource {
        let source = SourceId::new("test").unwrap();
        let id = ResourceId::new(&source, title);
        let resource = Resource::new(id, title, Kind::Video, Location::Url(title.into()));
        match seconds {
            Some(s) => resource.with_meta(Resource::DURATION, s.to_string()),
            None => resource,
        }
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

    /// The timing at `now`, which is `of_day` by the clock if given.
    fn at(
        plan: &Plan,
        now: SystemTime,
        current: Option<StepId>,
        entered: &HashMap<StepId, SystemTime>,
        of_day: Option<&str>,
    ) -> Timing {
        let entered = |id| entered.get(&id).copied();
        let loaded = |_: &Step| None;
        let of_day = of_day
            .and_then(TimeOfDay::parse)
            .map(TimeOfDay::since_midnight);
        let clock = Clock {
            now,
            current,
            entered: &entered,
            current_left: None,
            loaded: &loaded,
            of_day,
        };
        timing(plan, &clock)
    }

    fn epoch() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000)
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
        let late = TimeOfDay::parse("23:50").unwrap();
        assert_eq!(late.plus(20 * MIN).to_string(), "0:10");
        let json = serde_json::to_string(&half_ten).unwrap();
        assert_eq!(json, "\"10:30\"");
        assert_eq!(serde_json::from_str::<TimeOfDay>(&json).unwrap(), half_ten);
        assert!(serde_json::from_str::<TimeOfDay>("\"late\"").is_err());
    }

    #[test]
    fn lengths_come_from_the_operator_the_source_the_media_then_a_guess() {
        let mut plan = Plan::new("x");
        let known = plan.show(video("A", Some(240)));
        let unknown = plan.show(video("D", None));
        let source = SourceId::new("test").unwrap();
        let mut text = |name: &str, body: String| {
            let id = ResourceId::new(&source, name);
            plan.show(Resource::new(id, name, Kind::Text, Location::Inline(body)))
        };
        let verses = text("v", "one\n\ntwo\n\nthree".into());
        let long = text("long", "Tu palabra es lámpara. ".repeat(90));
        let step = |id| plan.get(id).unwrap().clone();
        let cases = [
            (step(known), None, 4 * MIN, Basis::Known),
            (step(unknown), None, MEDIA, Basis::Guess),
            (step(unknown), Some(MIN), MIN, Basis::Known),
            (step(verses), None, 3 * PER_SLIDE, Basis::Guess),
            (step(long), None, 2 * PER_SLIDE, Basis::Guess),
        ];
        for (step, loaded, length, basis) in cases {
            assert_eq!(
                estimate(&step, loaded),
                Estimate { length, basis },
                "{}",
                step.label
            );
        }
        let mut set = step(known);
        set.estimate = Some(5 * MIN);
        assert_eq!(estimate(&set, None).basis, Basis::Set);
    }

    #[test]
    fn the_schedule_counts_a_section_for_its_budget_or_else_its_steps() {
        let (mut plan, ids) = service();
        plan.insert(
            0,
            "Welcome",
            Action::Show {
                resource: video("W", Some(120)),
            },
        );
        plan.section("Fin", None);
        let last = plan.show(video("Out", Some(60)));
        let schedule = schedule(&plan, &|_| None);
        let laid = |id| *schedule.section(id).unwrap();
        // Welcome 2, Alabanza its 15 (its songs 12), Palabra its 30, Fin its
        // song's 1.
        assert_eq!(
            laid(ids[0]),
            Laid {
                id: ids[0],
                start: 2 * MIN,
                end: 17 * MIN,
                held: 12 * MIN
            }
        );
        assert_eq!(laid(ids[4]).end, 47 * MIN);
        assert_eq!(schedule.start_of(ids[3]), Some(10 * MIN));
        assert_eq!(schedule.start_of(last), Some(47 * MIN));
        assert_eq!((schedule.total, schedule.filled), (48 * MIN, 15 * MIN));
    }

    #[test]
    fn behind_is_the_expected_end_against_the_scheduled_one() {
        let starts = TimeOfDay::parse("10:30").unwrap();
        let of_day = |text: &str| TimeOfDay::parse(text).unwrap().since_midnight();
        // Should end at 11:20. At 10:50 with 35 minutes to go: 5 behind.
        assert_eq!(behind(starts, 50 * MIN, of_day("10:50"), 35 * MIN), 300);
        assert_eq!(behind(starts, 50 * MIN, of_day("10:50"), 28 * MIN), -120);
        // A vigil over midnight: should end at 0:20, expected at 0:25.
        let late = TimeOfDay::parse("23:30").unwrap();
        assert_eq!(behind(late, 50 * MIN, of_day("23:55"), 30 * MIN), 300);
        assert_eq!(behind(late, 50 * MIN, of_day("0:05"), 10 * MIN), -300);
    }

    #[test]
    fn a_running_section_adds_what_is_left_to_what_has_passed() {
        let (mut plan, ids) = service();
        plan.starts = TimeOfDay::parse("10:00");
        let none = HashMap::new();
        let before = at(&plan, epoch(), None, &none, None);
        assert_eq!(
            before.sections[0].phase,
            Phase::Coming { planned: 12 * MIN }
        );
        assert_eq!(before.sections[0].ends, TimeOfDay::parse("10:15"));
        assert_eq!(before.sections[1].ends, TimeOfDay::parse("10:45"));
        assert_eq!(before.end, None);

        // Song A took 6 minutes; song B started 1 minute ago, at 10:13.
        let entered = HashMap::from([(ids[1], epoch()), (ids[2], epoch() + 6 * MIN)]);
        let now = epoch() + 7 * MIN;
        let timing = at(&plan, now, Some(ids[2]), &entered, Some("10:13"));
        let worship = &timing.sections[0];
        // 7 elapsed + 3 left of B + 4 of C = 14 of 15: within the margin.
        let expected = Phase::Running {
            elapsed: 7 * MIN,
            expected: 14 * MIN,
        };
        assert_eq!(worship.phase, expected);
        assert_eq!(worship.pace(), Some(Pace::Tight));
        assert_eq!(timing.running().map(|s| s.title.as_str()), Some("Alabanza"));
        // Its budget is its to use, till 10:21; then Palabra's 30.
        assert_eq!(worship.ends, TimeOfDay::parse("10:21"));
        assert_eq!(timing.sections[1].ends, TimeOfDay::parse("10:51"));
        assert_eq!(timing.end, Some(now + 38 * MIN));
        // Started 6 minutes late and kept to its times since: 6 behind.
        let total = schedule(&plan, &|_| None).total;
        let ends_in = timing.end.unwrap().duration_since(now).unwrap();
        let of_day = TimeOfDay::parse("10:13").unwrap().since_midnight();
        assert_eq!(behind(plan.starts.unwrap(), total, of_day, ends_in), 6 * 60);

        // Done: when the step after it was reached, four minutes ago.
        let entered = HashMap::from([(ids[1], epoch()), (ids[5], epoch() + 16 * MIN)]);
        let timing = at(
            &plan,
            epoch() + 20 * MIN,
            Some(ids[5]),
            &entered,
            Some("10:20"),
        );
        let worship = &timing.sections[0];
        assert_eq!(
            worship.phase,
            Phase::Done {
                took: Some(16 * MIN)
            }
        );
        assert_eq!(worship.pace(), Some(Pace::Over));
        assert_eq!(worship.ends, TimeOfDay::parse("10:16"));
        assert_eq!(timing.running().map(|s| s.title.as_str()), Some("Palabra"));
    }

    #[test]
    fn the_road_ahead_says_when_each_step_comes_and_whether_it_waits() {
        let (mut plan, ids) = service();
        plan.get_mut(ids[1]).unwrap().goes_on = true;
        let none = HashMap::new();
        let road = |timing: Timing| -> Vec<(StepId, Duration, bool)> {
            timing
                .ahead
                .iter()
                .map(|c| (c.step, c.after, c.joined))
                .collect()
        };
        assert_eq!(
            road(at(&plan, epoch(), None, &none, None))[..2],
            [(ids[1], Duration::ZERO, false), (ids[2], 4 * MIN, true)]
        );
        // At A, just begun: the sermon waits for Alabanza's whole 15.
        let entered = HashMap::from([(ids[1], epoch())]);
        assert_eq!(
            road(at(&plan, epoch(), Some(ids[1]), &entered, None)),
            [
                (ids[2], 4 * MIN, true),
                (ids[3], 8 * MIN, false),
                (ids[5], 15 * MIN, false)
            ]
        );
    }

    #[test]
    fn pace_has_a_margin_of_a_minute_or_a_tenth() {
        assert_eq!(Pace::of(10 * MIN, 15 * MIN), Pace::OnTrack);
        assert_eq!(Pace::of(14 * MIN, 15 * MIN), Pace::Tight);
        assert_eq!(Pace::of(16 * MIN, 15 * MIN), Pace::Over);
        assert_eq!(Pace::of(52 * MIN, 60 * MIN), Pace::OnTrack);
        assert_eq!(Pace::of(55 * MIN, 60 * MIN), Pace::Tight);
    }
}
