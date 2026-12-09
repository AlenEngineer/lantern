//! The performance of a service: a [`Show`].
//!
//! A [`Plan`] is what was prepared. A show is what happened when it was
//! run: an append-only log of [`ShowEvent`]s, each stamped with when it
//! happened, under a header that says when the show started and which plan
//! it ran. Everything else (where the service is now, where "back to the
//! plan" goes, when each step was reached, what was shown, the service's
//! own copy of its plan) is worked out from the log, so nothing about the
//! run lives anywhere else and a log read back after a crash gives all of
//! it again.
//!
//! The service's copy of the plan is the plan as it was when the show
//! started with every [`EventKind::Edited`] command applied in order. Edits
//! made during the service change that copy only: the plan's file is
//! never written from here.
//!
//! A show is kept as one JSON Lines file ([`ShowStore`], [`ShowWriter`]):
//! the header, then one line per event, each written and flushed as it
//! happens.

mod file;
#[cfg(test)]
mod tests;

use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lantern_resource::Resource;
use serde::{Deserialize, Serialize};

use crate::{Plan, PlanCommand, PlanCommandError, StepId};

pub use file::{BadLine, ReadReport, Resumed, ShowEntry, ShowError, ShowStore, ShowWriter};

/// The version of the show file format this build writes, and the newest
/// it reads.
pub const SHOW_FORMAT_VERSION: u32 = 1;

/// Names a show. Made from the moment the show started, in UTC, as
/// `YYYYMMDD-HHMMSS-mmm`, so sorting ids as text sorts shows by when they
/// started. It is also the show's file name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ShowId(String);

impl ShowId {
    /// The id of a show started at `at`. A time before 1970 is taken as
    /// 1970 itself.
    pub fn from_time(at: SystemTime) -> ShowId {
        let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
        let secs = since.as_secs();
        let (year, month, day) = civil_from_days((secs / 86_400) as i64);
        let of_day = secs % 86_400;
        ShowId(format!(
            "{year:04}{month:02}{day:02}-{:02}{:02}{:02}-{:03}",
            of_day / 3600,
            of_day / 60 % 60,
            of_day % 60,
            since.subsec_millis(),
        ))
    }

    /// Reads an id written as [`from_time`](Self::from_time) writes it.
    /// `None` for anything else, so an id never names a path elsewhere.
    pub fn parse(text: &str) -> Option<ShowId> {
        let digits = |range: std::ops::Range<usize>| {
            text.get(range)
                .is_some_and(|part| part.bytes().all(|b| b.is_ascii_digit()))
        };
        let shaped = text.len() == 19
            && digits(0..8)
            && text.as_bytes()[8] == b'-'
            && digits(9..15)
            && text.as_bytes()[15] == b'-'
            && digits(16..19);
        shaped.then(|| ShowId(text.to_owned()))
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ShowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for ShowId {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        ShowId::parse(&text).ok_or_else(|| format!("{text:?} is not a show id"))
    }
}

impl From<ShowId> for String {
    fn from(id: ShowId) -> String {
        id.0
    }
}

/// The date `days` after 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The plan a show runs, as it was when the show started.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanRef {
    /// The plan's file, if it had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    /// Its title when the show started.
    pub title: String,
    /// The whole plan when the show started. Read back the way a plan
    /// file is, so a snapshot from an older version is brought up to date.
    #[serde(with = "snapshot")]
    pub plan: Plan,
}

impl PlanRef {
    /// `plan`, kept from `path` if it has a file, titled as it is.
    pub fn new(path: Option<PathBuf>, plan: Plan) -> PlanRef {
        PlanRef {
            path,
            title: plan.title.clone(),
            plan,
        }
    }
}

/// A plan in a show's header: written as a plan file is, and read as
/// [`Plan::from_json`] reads one.
mod snapshot {
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::Plan;

    pub fn serialize<S: Serializer>(plan: &Plan, s: S) -> Result<S::Ok, S::Error> {
        plan.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Plan, D::Error> {
        let saved = serde_json::Value::deserialize(d)?;
        Plan::from_json(&saved.to_string()).map_err(D::Error::custom)
    }
}

/// Where something the operator took came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// A step of the plan.
    Plan,
    /// A search.
    Search,
    /// The things kept ready beside the plan ([`Plan::standby`]).
    Shelf,
    /// Something shown earlier.
    History,
}

/// A place within what is on stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    /// A frame, from 0: a stanza, a slide, a page.
    Frame(usize),
    /// A point on the timeline of audio or video.
    Media(Duration),
}

/// What happened, in a [`ShowEvent`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    /// `resource` went on stage, at `frame`.
    Took {
        /// What went on stage.
        resource: Resource,
        /// The step of the plan it is shown for: a step that shows it,
        /// or a live slot it was found for. `None` for a detour off the
        /// plan, which leaves the place on the plan to come back to.
        step: Option<StepId>,
        /// Where the operator took it from.
        from: Origin,
        /// The frame it went on at, from 0.
        frame: usize,
    },
    /// The operator went to `step`, which puts nothing new on stage (a
    /// note, a live slot not yet filled, a section's time). What is on
    /// stage stays.
    Reached {
        /// The step.
        step: StepId,
    },
    /// What is on stage went to another frame or point on its timeline.
    /// A point recorded for something not paused means it plays from
    /// there.
    Moved {
        /// Where it went.
        to: Position,
    },
    /// What is on stage started playing, from where it was. Something
    /// with a timeline records this when it starts, as well as when it
    /// starts again.
    Played,
    /// What is on stage stopped playing, where it was.
    Paused,
    /// The stage went black, or came back. What is on it stays.
    Black {
        /// Whether it is black now.
        on: bool,
    },
    /// The stage was cleared: nothing is on it. The place in the plan
    /// stays.
    Cleared,
    /// The operator went back from a detour to the place on the plan it
    /// left ([`Show::return_point`]).
    BackToPlan,
    /// The service's copy of the plan was changed.
    Edited {
        /// The change.
        command: PlanCommand,
    },
    /// The service ended. Nothing more is recorded.
    Ended,
}

/// Something that happened during a show, and when.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShowEvent {
    /// When it happened.
    pub at: SystemTime,
    /// What happened.
    #[serde(flatten)]
    pub kind: EventKind,
}

/// Where a show is: the step it is at, and what is on stage there. Also
/// what [`Show::return_point`] keeps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spot {
    /// The step of the plan it is at; `None` before the first step and on
    /// a detour off the plan.
    pub step: Option<StepId>,
    /// What is on stage; `None` before anything was taken and after the
    /// stage was cleared.
    pub resource: Option<Resource>,
    /// Where what is on stage was taken from.
    pub from: Option<Origin>,
    /// The frame of what is on stage, from 0.
    pub frame: usize,
    /// The point its timeline was at when last recorded; `None` until
    /// one is recorded ([`EventKind::Moved`], [`EventKind::Played`]).
    pub media: Option<Duration>,
    /// Whether its timeline was paused. A timeline with a point recorded
    /// that is not paused is playing.
    pub paused: bool,
    /// Since when its timeline has been running from `media`: `None`
    /// while paused, before it plays, and in a spot kept to come back to.
    pub playing_since: Option<SystemTime>,
}

impl Spot {
    /// Whether it is a place on the plan.
    pub fn on_plan(&self) -> bool {
        self.step.is_some()
    }

    /// Where the timeline of what is on stage is at `now`: where it was
    /// last recorded, plus how long it has played since. `None` where
    /// none was recorded.
    pub fn media_at(&self, now: SystemTime) -> Option<Duration> {
        let played = self
            .playing_since
            .map(|since| now.duration_since(since).unwrap_or_default())
            .unwrap_or_default();
        self.media.map(|at| at + played)
    }

    /// The spot as it is at `at`, held still: its timeline stops there.
    fn held(&self, at: SystemTime) -> Spot {
        Spot {
            media: self.media_at(at),
            playing_since: None,
            ..self.clone()
        }
    }
}

/// Something taken onto the stage during a show: one [`EventKind::Took`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Take<'a> {
    /// When.
    pub at: SystemTime,
    /// What.
    pub resource: &'a Resource,
    /// The step it was shown for; `None` off the plan.
    pub step: Option<StepId>,
    /// Where it was taken from.
    pub from: Origin,
    /// The frame it went on at.
    pub frame: usize,
}

/// Why an event can't be recorded. Nothing is changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// The show has ended.
    #[error("the show has ended")]
    Ended,
    /// An edit, in a show that runs no plan.
    #[error("the show runs no plan to edit")]
    NoPlan,
    /// An edit the service's copy of the plan refuses.
    #[error(transparent)]
    Edit(#[from] PlanCommandError),
}

/// A service as it was performed.
///
/// A [`Plan`] is what was prepared. A show is what happened when it was
/// run: an append-only log of [`ShowEvent`]s, each stamped with when it
/// happened, after a header that says when the show started and which
/// plan it ran ([`PlanRef`]). Everything else is worked out from the log:
/// where the service is ([`place`](Self::place)), where "back to the plan"
/// goes ([`return_point`](Self::return_point)), when each step was reached,
/// what was shown ([`takes`](Self::takes)), and the service's own copy of
/// its plan ([`plan`](Self::plan)). Nothing about the run lives anywhere
/// else, so a log read back after a crash gives all of it again.
///
/// The copy is the plan as it was at the start with every
/// [`EventKind::Edited`] command applied in order. Edits made during the
/// service change it only: the plan's file is never written from here.
///
/// It is kept as one JSON Lines file ([`ShowStore`], [`ShowWriter`]): the
/// header, then one line per event, each written and flushed as it
/// happens.
#[derive(Debug, Clone)]
pub struct Show {
    id: ShowId,
    started: SystemTime,
    plan_ref: Option<PlanRef>,
    events: Vec<ShowEvent>,
    /// The start snapshot with every edit applied.
    copy: Option<Plan>,
    here: Spot,
    back: Option<Spot>,
    /// Each step reached, in the order first reached, with when.
    reached: Vec<(StepId, SystemTime)>,
    black: bool,
    ended: Option<SystemTime>,
}

impl Show {
    /// A show that started at `started`, running `plan` if there is one.
    pub fn new(started: SystemTime, plan: Option<PlanRef>) -> Show {
        Show::with_id(ShowId::from_time(started), started, plan)
    }

    fn with_id(id: ShowId, started: SystemTime, plan: Option<PlanRef>) -> Show {
        Show {
            id,
            started,
            copy: plan.as_ref().map(|plan| plan.plan.clone()),
            plan_ref: plan,
            events: Vec::new(),
            here: Spot::default(),
            back: None,
            reached: Vec::new(),
            black: false,
            ended: None,
        }
    }

    /// Its id.
    pub fn id(&self) -> &ShowId {
        &self.id
    }

    /// When it started.
    pub fn started(&self) -> SystemTime {
        self.started
    }

    /// The plan it runs, as it was when it started.
    pub fn plan_ref(&self) -> Option<&PlanRef> {
        self.plan_ref.as_ref()
    }

    /// Everything that happened, in the order it was recorded.
    pub fn events(&self) -> &[ShowEvent] {
        &self.events
    }

    /// Records that `kind` happened at `at`, and returns the event to be
    /// written ([`ShowWriter::append`]). Refused once the show has ended,
    /// and for an edit the service's copy of the plan refuses.
    ///
    /// Events are kept in the order recorded, whatever their times say,
    /// so a clock set back mid-service changes no order.
    pub fn record(&mut self, at: SystemTime, kind: EventKind) -> Result<&ShowEvent, Refused> {
        self.apply(ShowEvent { at, kind })?;
        Ok(self.events.last().expect("an event was just recorded"))
    }

    /// Folds `event` into what the show knows, then keeps it.
    fn apply(&mut self, event: ShowEvent) -> Result<(), Refused> {
        if self.ended.is_some() {
            return Err(Refused::Ended);
        }
        let at = event.at;
        match &event.kind {
            EventKind::Took {
                resource,
                step,
                from,
                frame,
            } => {
                if step.is_none() && self.here.on_plan() {
                    self.back = Some(self.here.held(at));
                }
                self.here = Spot {
                    step: *step,
                    resource: Some(resource.clone()),
                    from: Some(*from),
                    frame: *frame,
                    ..Spot::default()
                };
                if let Some(step) = step {
                    self.reach(*step, at);
                }
            }
            EventKind::Reached { step } => {
                self.here.step = Some(*step);
                self.reach(*step, at);
            }
            EventKind::Moved {
                to: Position::Frame(frame),
            } => self.here.frame = *frame,
            EventKind::Moved {
                to: Position::Media(point),
            } => {
                self.here.media = Some(*point);
                self.here.playing_since = (!self.here.paused).then_some(at);
            }
            EventKind::Played => {
                self.here.media = Some(self.here.media_at(at).unwrap_or_default());
                self.here.paused = false;
                self.here.playing_since = Some(at);
            }
            EventKind::Paused => {
                self.here.media = Some(self.here.media_at(at).unwrap_or_default());
                self.here.paused = true;
                self.here.playing_since = None;
            }
            EventKind::Black { on } => self.black = *on,
            EventKind::Cleared => {
                self.here = Spot {
                    step: self.here.step,
                    ..Spot::default()
                };
            }
            EventKind::BackToPlan => {
                if let Some(back) = &self.back {
                    self.here = back.clone();
                    if self.here.media.is_some() && !self.here.paused {
                        self.here.playing_since = Some(at);
                    }
                }
            }
            EventKind::Edited { command } => {
                let copy = self.copy.as_mut().ok_or(Refused::NoPlan)?;
                copy.apply_command(command.clone())?;
            }
            EventKind::Ended => self.ended = Some(at),
        }
        self.events.push(event);
        Ok(())
    }

    fn reach(&mut self, step: StepId, at: SystemTime) {
        if !self.reached.iter().any(|(id, _)| *id == step) {
            self.reached.push((step, at));
        }
    }

    /// Where the show is now: the step, and what is on stage there.
    pub fn place(&self) -> &Spot {
        &self.here
    }

    /// The last place on the plan before the latest detour off it, held
    /// as it was when the detour began: where [`EventKind::BackToPlan`]
    /// goes. `None` before any detour from a place on the plan.
    pub fn return_point(&self) -> Option<&Spot> {
        self.back.as_ref()
    }

    /// Whether the stage is black.
    pub fn is_black(&self) -> bool {
        self.black
    }

    /// When `step` was first reached.
    pub fn entered(&self, step: StepId) -> Option<SystemTime> {
        self.reached
            .iter()
            .find(|(id, _)| *id == step)
            .map(|(_, at)| *at)
    }

    /// Each step reached, in the order first reached, with when.
    pub fn reached(&self) -> &[(StepId, SystemTime)] {
        &self.reached
    }

    /// How long the show has run at `now`, or ran, if it has ended. Zero
    /// where the clock reads before the start.
    pub fn elapsed(&self, now: SystemTime) -> Duration {
        self.ended
            .unwrap_or(now)
            .duration_since(self.started)
            .unwrap_or_default()
    }

    /// When it ended, if it has.
    pub fn ended(&self) -> Option<SystemTime> {
        self.ended
    }

    /// Whether it has ended.
    pub fn is_ended(&self) -> bool {
        self.ended.is_some()
    }

    /// Everything taken onto the stage, oldest first: what was shown this
    /// service, for usage and song reports.
    pub fn takes(&self) -> impl Iterator<Item = Take<'_>> {
        self.events.iter().filter_map(|event| match &event.kind {
            EventKind::Took {
                resource,
                step,
                from,
                frame,
            } => Some(Take {
                at: event.at,
                resource,
                step: *step,
                from: *from,
                frame: *frame,
            }),
            _ => None,
        })
    }

    /// The service's copy of its plan: the plan as it was at the start,
    /// with every edit made since. `None` for a show that runs no plan.
    pub fn plan(&self) -> Option<&Plan> {
        self.copy.as_ref()
    }
}
