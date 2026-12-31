//! The performance of a service: a [`Show`], and its file.

mod file;
#[cfg(test)]
mod tests;

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lantern_resource::Resource;
use lantern_showman::{Playback, Scene, StageState, Timed};
use serde::{Deserialize, Serialize};

use crate::{Plan, PlanCommand, PlanCommandError, StepId};

pub(crate) use file::sync_dir;
pub use file::{
    BadLine, Format, LineError, ReadReport, Recording, ShowError, ShowStore, Unfinished,
};

/// The version of the show file format this build writes, and the newest
/// it reads. A change to how an event or a [`PlanCommand`] is written, the
/// steps and resources they hold included, makes it a new one. A change to
/// what a command does to a plan doesn't: an edit's line holds the plan it
/// made, and reading it back never runs the command again. Each plan in a
/// log is read as a plan file is, under the plan's own `schema_version`.
/// See ADR 11 in `ARCHITECTURE.md`.
///
/// Format 2 places steps by row alone, as sections are flat. A format 1
/// log still reads: an edit whose command this version no longer makes
/// keeps the plan it made, and no command.
pub const SHOW_FORMAT_VERSION: u32 = 2;

/// The last moment a [`ShowId`] can name: 9999-12-31 23:59:59 UTC.
const LAST: Duration = Duration::from_secs(253_402_300_799);

/// `at`, brought within the times a show can start at and be written:
/// from 1970 to the end of 9999.
fn within_ids(at: SystemTime) -> SystemTime {
    let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    UNIX_EPOCH + since.min(LAST)
}

/// Names a show. Made from the moment the show started, in UTC, as
/// `YYYYMMDD-HHMMSS-mmm`, so sorting ids as text sorts shows by when they
/// started. It is also the show's file name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ShowId(String);

impl ShowId {
    /// The id of a show started at `at`. A time before 1970 is taken as
    /// 1970 itself, and one after 9999 as the end of 9999.
    pub fn from_time(at: SystemTime) -> ShowId {
        let since = within_ids(at)
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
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
    /// The whole plan when the show started. [`Show::from_jsonl`] reads it
    /// back the way a plan file is, so a snapshot from an older version is
    /// brought up to date; `Deserialize` alone doesn't.
    pub plan: Plan,
}

impl PlanRef {
    /// `plan`, kept from `path` if it has a file.
    pub fn new(path: Option<PathBuf>, plan: Plan) -> PlanRef {
        PlanRef { path, plan }
    }

    /// The plan's title when the show started.
    pub fn title(&self) -> &str {
        &self.plan.title
    }
}

/// What was on stage as a show started, left there by what ran before it.
/// It is no take of the show's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resource: Option<Resource>,
    #[serde(default)]
    frame: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    timeline: Option<Timed>,
    #[serde(default)]
    black: bool,
}

impl Opening {
    /// What `stage` has on program, and whether it is black.
    pub fn of(stage: &StageState) -> Opening {
        let program = stage.program.as_ref();
        Opening {
            resource: program.map(|scene| (*scene.resource).clone()),
            frame: program.map_or(0, Scene::frame),
            timeline: program.and_then(Scene::timed).copied(),
            black: stage.blackout,
        }
    }
}

/// A command as an edit's line holds it: `None` for one this version
/// doesn't make, so the edit's plan is still read.
fn known_command<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<PlanCommand>, D::Error> {
    let saved = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(saved).ok())
}

/// A point on a timeline, written in whole milliseconds, as the stage
/// writes its scenes' positions.
mod millis {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(at: &Duration, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u64(u64::try_from(at.as_millis()).unwrap_or(u64::MAX))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Duration, D::Error> {
        u64::deserialize(d).map(Duration::from_millis)
    }

    /// A length that may be unknown, the same way.
    pub mod opt {
        use std::time::Duration;

        use serde::{Deserialize, Deserializer, Serializer};

        pub fn serialize<S: Serializer>(at: &Option<Duration>, s: S) -> Result<S::Ok, S::Error> {
            match at {
                Some(at) => super::serialize(at, s),
                None => s.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Duration>, D::Error> {
            Option::<u64>::deserialize(d).map(|at| at.map(Duration::from_millis))
        }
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
    /// A point on the timeline of audio or video, to the millisecond.
    Media(#[serde(with = "millis")] Duration),
}

/// What happened, in a [`ShowEvent`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum EventKind {
    /// `resource` went on stage, at `frame`. Audio and video go on
    /// playing from the start, as the stage plays them.
    Took {
        /// What went on stage.
        resource: Resource,
        /// The step of the plan it is shown for: a step that shows it,
        /// or a live slot it was found for. `None` for a detour off the
        /// plan, which keeps the place on the plan to come back to. Not
        /// checked against the copy, here or in `Reached`: an older log
        /// may name a step an edit removed later, and must read as it
        /// did. The engine names only steps the copy has.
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
    /// What is on stage went to another frame or point on its timeline,
    /// or was found there: a turned slide, a sought point, and the point
    /// a playing timeline was seen at (every few seconds while it plays,
    /// on a drift, on a restart), which no operator did. A timeline that
    /// had played to its end is paused there; one playing plays on.
    Moved {
        /// Where it went.
        to: Position,
    },
    /// What is on stage started playing, from where it was, or from the
    /// start if it had played to its end. Changes nothing for what has no
    /// timeline.
    Played,
    /// What is on stage stopped playing, where it was. Changes nothing
    /// once it has played to its end.
    Paused,
    /// What is on stage played to its end, as the stage reports.
    Finished,
    /// The stage found the timeline of what is on stage, and its length
    /// where it knows it: something guessed as frames turns out to play,
    /// or a video's length becomes known. Recorded only for a report on
    /// the program's scene that the stage took
    /// (`Showman::report` returned `true`), never for a preview or a bed.
    Timeline {
        /// Its length, to the millisecond; `None` where unknown, as for
        /// a stream.
        #[serde(default, with = "millis::opt")]
        duration: Option<Duration>,
    },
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
    /// The service's copy of the plan was changed. Recorded only with
    /// [`Recording::edit`], which works out `plan` from the command, or
    /// [`Recording::restore`], for an undo or a redo.
    Edited {
        /// The change, kept for the show's history and to name it, as for
        /// undo. Reading the show back never runs it again. `None` for an
        /// undo or a redo, which put back a plan kept, and for a command
        /// this version no longer makes, read from an older log.
        #[serde(
            default,
            deserialize_with = "known_command",
            skip_serializing_if = "Option::is_none"
        )]
        command: Option<PlanCommand>,
        /// The copy as the change left it. It becomes the copy as it is,
        /// so what an old log's edits made never depends on what commands
        /// do now. Read back as the header's snapshot is
        /// ([`PlanRef::plan`]).
        plan: Box<Plan>,
    },
    /// The service ended. Nothing more is recorded but the operator's
    /// answer to whether its changes to its plan are kept
    /// ([`Kept`](Self::Kept), [`LetGo`](Self::LetGo)).
    Ended,
    /// The operator kept the copy of the plan, as it is, in the plan file
    /// `into`: the plan the show ran, or, for a show with no plan, the
    /// one its grown plan was kept as. During the show or after its end.
    /// Edits after it are asked about again ([`Show::waits_for_answer`]).
    Kept {
        /// The plan file the copy was written to.
        into: PathBuf,
    },
    /// The operator let the copy's changes go: the plan file stays as it
    /// was.
    LetGo,
}

impl EventKind {
    /// Whether it is the operator's answer about the copy's changes,
    /// which a show takes after its end too.
    pub fn is_answer(&self) -> bool {
        matches!(self, EventKind::Kept { .. } | EventKind::LetGo)
    }
}

/// What the operator answered about the changes a show made to its copy
/// of the plan: recorded as [`EventKind::Kept`] or [`EventKind::LetGo`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Kept in the plan file it names.
    Kept(PathBuf),
    /// Let go.
    LetGo,
}

impl From<Answer> for EventKind {
    fn from(answer: Answer) -> EventKind {
        match answer {
            Answer::Kept(into) => EventKind::Kept { into },
            Answer::LetGo => EventKind::LetGo,
        }
    }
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

/// Whose look something went on stage in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LookOf {
    /// That of the show before: what was on as this one started.
    #[default]
    Left,
    /// The plan's own: something taken before its first step.
    Plan,
    /// The step's that the show was at when it was taken.
    Step(StepId),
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
    /// Whose look it went on in: for a text, the look its slides, and so
    /// `frame`, are counted in.
    pub look: LookOf,
    /// The timeline of what is on stage, if it has one: audio and video,
    /// or what the stage found one in ([`EventKind::Timeline`]). Audio
    /// and video go on playing, and it changes by showman's own rules
    /// ([`Timed::reported`], [`Timed::play`], [`Timed::pause`],
    /// [`Timed::seek`], [`Timed::end`]), its position as of
    /// `playing_since` while it plays: read through
    /// [`playback`](Self::playback), [`media_at`](Self::media_at) and
    /// [`duration`](Self::duration), as its position alone is stale
    /// while it plays.
    timeline: Option<Timed>,
    /// Since when the timeline has run on from its position: `None`
    /// unless it is playing on stage. A spot kept to come back to is held
    /// still.
    playing_since: Option<SystemTime>,
}

impl Spot {
    /// Whether it is a place on the plan.
    pub fn on_plan(&self) -> bool {
        self.step.is_some()
    }

    /// How long its timeline is, where the stage has said.
    pub fn duration(&self) -> Option<Duration> {
        self.timeline.and_then(|timeline| timeline.duration)
    }

    /// Whether its timeline is playing, paused, or played to its end;
    /// `None` without one.
    pub fn playback(&self) -> Option<Playback> {
        self.timeline.map(|timeline| timeline.playback)
    }

    /// Where the timeline of what is on stage is at `now`: where it was
    /// last recorded, plus how long it has played since, up to its length
    /// where known. `None` without a timeline.
    pub fn media_at(&self, now: SystemTime) -> Option<Duration> {
        let played = self
            .playing_since
            .map(|since| now.duration_since(since).unwrap_or_default())
            .unwrap_or_default();
        self.timeline
            .map(|timeline| timeline.within(timeline.position + played))
    }

    /// Whether the room can't tell it from `other`: the same thing at the
    /// same frame. A timeline starts over or stops as it is taken again,
    /// which it can.
    fn looks_like(&self, other: &Spot) -> bool {
        let both = self.resource.as_ref().zip(other.resource.as_ref());
        both.is_some_and(|(on, other)| on.shows_same(other))
            && self.frame == other.frame
            && self.timeline.is_none()
            && other.timeline.is_none()
    }

    /// The spot kept to come back to, put back at `at`: a timeline that
    /// was playing plays on from where it was held.
    fn resumed(mut self, at: SystemTime) -> Spot {
        self.restart_clock(at);
        self
    }

    /// Runs the clock from `at` if the timeline plays, else stops it.
    fn restart_clock(&mut self, at: SystemTime) {
        self.playing_since = (self.playback() == Some(Playback::Playing)).then_some(at);
    }

    /// The stage found a timeline `duration` long in what is on stage, at
    /// `at`, as showman takes the report ([`Timed::reported`]).
    fn found_timeline(&mut self, at: SystemTime, duration: Option<Duration>) {
        self.run_to(at);
        if let Some(resource) = &self.resource
            && let Some(found) = Timed::reported(resource, self.timeline, duration)
        {
            self.timeline = Some(found);
        }
        self.restart_clock(at);
    }

    /// The spot as it is at `at`, held still: its timeline stops there.
    fn held(&self, at: SystemTime) -> Spot {
        let mut held = self.clone();
        held.run_to(at);
        held.playing_since = None;
        held
    }

    /// Brings the timeline's position up to `at`, then changes it by
    /// `change`; its clock runs from `at` while it plays.
    fn change_timeline(&mut self, at: SystemTime, change: impl FnOnce(&mut Timed)) {
        self.run_to(at);
        if let Some(timeline) = &mut self.timeline {
            change(timeline);
        }
        self.restart_clock(at);
    }

    /// Brings the timeline's position up to `at`.
    fn run_to(&mut self, at: SystemTime) {
        if let Some(now) = self.media_at(at)
            && let Some(timeline) = &mut self.timeline
        {
            timeline.position = now;
        }
        self.playing_since = self.playing_since.map(|_| at);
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
    /// An edit or an answer, in a show that runs no plan.
    #[error("the show runs no plan")]
    NoPlan,
    /// An edit the service's copy of the plan refuses.
    #[error(transparent)]
    Edit(#[from] PlanCommandError),
    /// An edit passed to [`Recording::record`]: edits are recorded with
    /// [`Recording::edit`], which works out the plan they make.
    #[error("an edit is recorded with `edit`, which works out its plan")]
    EditByHand,
    /// A change no [`PlanCommand`] makes, such as the plan's look: the
    /// service's copy changes only by one, so that its log can name it.
    #[error("that can't change while the service runs")]
    NoCommand,
    /// It can't be written to the show's file, as a time before 1970
    /// can't.
    #[error("it can't be written: {0}")]
    Unwritable(String),
}

impl Refused {
    /// [`Refused::Unwritable`], for why.
    fn unwritable(why: impl fmt::Display) -> Refused {
        Refused::Unwritable(why.to_string())
    }
}

/// An event made ready to keep: its line in the file, and the event as
/// that line reads back.
struct Prepared {
    line: Vec<u8>,
    event: ShowEvent,
}

/// A service as it was performed.
///
/// A [`Plan`] is what was prepared. A show is what happened when it was
/// run: an append-only log of [`ShowEvent`]s, each stamped with when it
/// happened, after a header that says when the show started and which
/// plan it ran ([`PlanRef`]). Where the service is ([`place`](Self::place)),
/// where "back to the plan" goes ([`return_point`](Self::return_point)),
/// when each step was reached, what was shown ([`takes`](Self::takes)),
/// and the service's own copy of its plan ([`plan`](Self::plan)) are all
/// worked out from the log, so a log read back after a crash gives them
/// all again.
///
/// The copy is the plan as it was at the start, or as the last
/// [`EventKind::Edited`] left it: each edit holds the copy it made, so
/// reading a show back never runs a command again. Edits made during the
/// service change the copy only: the plan's file is never written from
/// here.
///
/// Events are added only through a [`Recording`], which writes each one
/// to the show's file before the show takes it, and keeps it as its line
/// reads back, so the show in memory and the one read from its file are
/// the same. Events are kept in the order recorded, whatever their times
/// say, so a clock set back mid-service changes no order.
#[derive(Debug, Clone)]
pub struct Show {
    id: ShowId,
    started: SystemTime,
    plan_ref: Option<PlanRef>,
    opening: Opening,
    events: Vec<ShowEvent>,
    /// The start snapshot, or the plan the last edit holds.
    copy: Option<Plan>,
    /// The copy as the last answer found it, or the start snapshot: what
    /// the copy's changes are changes from.
    settled: Option<Plan>,
    /// The plan file the copy was last kept in ([`EventKind::Kept`]).
    kept_into: Option<PathBuf>,
    here: Spot,
    back: Option<Spot>,
    /// What undoing the latest take puts back, held as it was
    /// ([`put_on`](Self::put_on)).
    before_take: Option<Spot>,
    /// Each step reached, in the order first reached, with when.
    reached: Vec<(StepId, SystemTime)>,
    black: bool,
    ended: Option<SystemTime>,
}

impl Show {
    /// A show that started at `started` on an empty stage, running `plan`
    /// if there is one. A start before 1970 is taken as 1970 itself, and
    /// the plan is kept as its file reads back. Refused where the plan
    /// can't be written or read back, as a path that isn't Unicode can't.
    pub fn new(started: SystemTime, plan: Option<PlanRef>) -> Result<Show, Refused> {
        Show::over(started, plan, Opening::default())
    }

    /// [`new`](Self::new), on a stage with `opening` on it. Refused where
    /// that can't be written either.
    pub fn over(
        started: SystemTime,
        plan: Option<PlanRef>,
        opening: Opening,
    ) -> Result<Show, Refused> {
        let started = within_ids(started);
        // Kept as it reads back from its line, as events are.
        let line = file::line(&(plan, opening)).map_err(Refused::unwritable)?;
        let (plan, opening) = serde_json::from_slice(&line).map_err(Refused::unwritable)?;
        let id = ShowId::from_time(started);
        Ok(Show::with_id(id, started, plan, opening))
    }

    fn with_id(id: ShowId, started: SystemTime, plan: Option<PlanRef>, opening: Opening) -> Show {
        let mut here = Spot {
            resource: opening.resource.clone(),
            frame: opening.frame,
            timeline: opening.timeline,
            ..Spot::default()
        };
        here.restart_clock(started);
        Show {
            id,
            started,
            copy: plan.as_ref().map(|plan| plan.plan.clone()),
            settled: plan.as_ref().map(|plan| plan.plan.clone()),
            kept_into: None,
            plan_ref: plan,
            events: Vec::new(),
            here,
            back: None,
            before_take: None,
            reached: Vec::new(),
            black: opening.black,
            opening,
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

    /// Records that `kind` happened at `at`, in memory only, as
    /// [`Recording::record`] does with the file: for tests here, so that
    /// no show outside a recording can drift from its file.
    #[cfg(test)]
    pub(crate) fn record(
        &mut self,
        at: SystemTime,
        kind: EventKind,
    ) -> Result<&ShowEvent, Refused> {
        let Prepared { event, .. } = self.prepare(ShowEvent { at, kind })?;
        Ok(self.commit(event))
    }

    /// Records that `command` changed the copy at `at`, in memory only, as
    /// [`Recording::edit`] does with the file: for tests here.
    #[cfg(test)]
    pub(crate) fn edit(
        &mut self,
        at: SystemTime,
        command: PlanCommand,
    ) -> Result<&ShowEvent, Refused> {
        let Prepared { event, .. } = self.prepare_edit(at, command)?;
        Ok(self.commit(event))
    }

    /// `event` made ready to keep, or why it can't be: never an edit,
    /// which [`prepare_edit`](Self::prepare_edit) makes. Changes nothing.
    fn prepare(&self, event: ShowEvent) -> Result<Prepared, Refused> {
        if let EventKind::Edited { .. } = event.kind {
            return Err(Refused::EditByHand);
        }
        self.ready(event)
    }

    /// The edit `command` makes at `at`, made ready to keep, or why it
    /// can't be: the show has ended, runs no plan, or its copy refuses the
    /// command. The event holds the command and the copy it makes. Changes
    /// nothing.
    fn prepare_edit(&self, at: SystemTime, command: PlanCommand) -> Result<Prepared, Refused> {
        if self.ended.is_some() {
            return Err(Refused::Ended);
        }
        let mut plan = self.copy.clone().ok_or(Refused::NoPlan)?;
        plan.apply_command(command.clone())?;
        self.prepare_change(at, Some(command), plan)
    }

    /// The copy becoming `plan` at `at`, made ready to keep: an edit named
    /// by `command`, or with none an undo or a redo putting back a plan
    /// kept. Refused where the show has ended or runs no plan. Changes
    /// nothing.
    fn prepare_change(
        &self,
        at: SystemTime,
        command: Option<PlanCommand>,
        plan: Plan,
    ) -> Result<Prepared, Refused> {
        let plan = Box::new(plan);
        self.ready(ShowEvent {
            at,
            kind: EventKind::Edited { command, plan },
        })
    }

    /// `event` as its line, and as that line reads back, if the show can
    /// take it. Changes nothing.
    fn ready(&self, event: ShowEvent) -> Result<Prepared, Refused> {
        let line = file::line(&event).map_err(Refused::unwritable)?;
        let event = file::parse_event(&line).map_err(Refused::unwritable)?;
        self.check(&event)?;
        Ok(Prepared { line, event })
    }

    /// Whether the show can take `event`: after its end, only an answer.
    /// An edit is taken as the plan it holds: no command is run, so what
    /// an edit made reads back the same whatever commands do now. Changes
    /// nothing.
    fn check(&self, event: &ShowEvent) -> Result<(), Refused> {
        let answer = event.kind.is_answer();
        if self.ended.is_some() && !answer {
            return Err(Refused::Ended);
        }
        if (answer || matches!(event.kind, EventKind::Edited { .. })) && self.copy.is_none() {
            return Err(Refused::NoPlan);
        }
        Ok(())
    }

    /// Checks `event` and, if the show can take it, folds it in: how a
    /// show read from its file takes each line.
    fn apply(&mut self, event: ShowEvent) -> Result<(), Refused> {
        self.check(&event)?;
        self.commit(event);
        Ok(())
    }

    /// `next` is on in place of what was, at `at`: the one place that says
    /// what undoing a take puts back. That is what was on, held as it was;
    /// where the room can't tell the two apart, what undoing put back
    /// already; and after an emptied stage, nothing.
    fn put_on(&mut self, at: SystemTime, next: Spot) {
        let was = std::mem::replace(&mut self.here, next);
        if self.here.resource.is_none() {
            self.before_take = None;
        } else if !was.looks_like(&self.here) {
            self.before_take = Some(was.held(at));
        }
    }

    /// Folds `event` into what the show knows, then keeps it.
    fn commit(&mut self, event: ShowEvent) -> &ShowEvent {
        let at = event.at;
        let here = &mut self.here;
        match &event.kind {
            EventKind::Took {
                resource,
                step,
                from,
                frame,
            } => {
                if step.is_none() && here.on_plan() {
                    self.back = Some(here.held(at));
                }
                let back = self.back.as_ref().and_then(|back| back.step);
                let look = match from {
                    // Undone: the look it was on in before.
                    Origin::History => self.before_take.as_ref().map(|on| on.look),
                    _ => step.or(back).map(LookOf::Step),
                };
                let mut next = Spot {
                    step: *step,
                    resource: Some(resource.clone()),
                    from: Some(*from),
                    frame: *frame,
                    look: look.unwrap_or(LookOf::Plan),
                    timeline: None,
                    playing_since: None,
                };
                if let Some(timeline) = Timed::guessed(resource) {
                    next.timeline = Some(timeline);
                    next.change_timeline(at, Timed::play);
                }
                self.put_on(at, next);
                if let Some(step) = step {
                    self.back = None;
                    reach(&mut self.reached, *step, at);
                }
            }
            EventKind::Reached { step } => {
                here.step = Some(*step);
                self.back = None;
                reach(&mut self.reached, *step, at);
            }
            EventKind::Moved {
                to: Position::Frame(frame),
            } => here.frame = *frame,
            EventKind::Moved {
                to: Position::Media(point),
            } => here.change_timeline(at, |timeline| timeline.seek(*point)),
            EventKind::Played => here.change_timeline(at, Timed::play),
            EventKind::Paused => here.change_timeline(at, Timed::pause),
            EventKind::Finished => here.change_timeline(at, Timed::end),
            EventKind::Timeline { duration } => here.found_timeline(at, *duration),
            EventKind::Black { on } => self.black = *on,
            EventKind::Cleared => {
                let empty = Spot {
                    step: here.step,
                    ..Spot::default()
                };
                self.put_on(at, empty);
            }
            EventKind::BackToPlan => {
                if let Some(back) = self.back.take() {
                    self.put_on(at, back.resumed(at));
                }
            }
            EventKind::Edited { plan, .. } => self.copy = Some(Plan::clone(plan)),
            EventKind::Ended => self.ended = Some(at),
            EventKind::Kept { into } => {
                self.settled.clone_from(&self.copy);
                self.kept_into = Some(into.clone());
            }
            EventKind::LetGo => self.settled.clone_from(&self.copy),
        }
        self.events.push(event);
        self.events.last().expect("an event was just kept")
    }

    /// Where the show is now: the step, and what is on stage there.
    pub fn place(&self) -> &Spot {
        &self.here
    }

    /// Where a detour off the plan goes back to: the last place on the
    /// plan before it, held as it was when the detour began. `None` while
    /// on the plan, and on a detour that began before any step.
    pub fn return_point(&self) -> Option<&Spot> {
        self.back.as_ref()
    }

    /// What undoing the latest take puts back: what was on stage just
    /// before it, held as it was then, the step, what was on and where it
    /// was, its timeline still. Going back to the plan counts as a take
    /// here, of the detour it left; taking what is already on, as it is,
    /// doesn't. `None` before anything was taken, and once the stage is
    /// empty.
    pub fn before_last_take(&self) -> Option<&Spot> {
        self.before_take.as_ref()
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

    /// What the copy's changes are changes from: the copy as the last
    /// answer found it ([`EventKind::Kept`], [`EventKind::LetGo`]), or,
    /// with none, the plan at the start. `None` for a show that runs no
    /// plan.
    pub fn settled(&self) -> Option<&Plan> {
        self.settled.as_ref()
    }

    /// Whether the copy differs from what it was last
    /// [`settled`](Self::settled) as: changes no answer has kept or let go.
    pub fn has_unanswered_changes(&self) -> bool {
        self.copy != self.settled
    }

    /// Whether the show started with a plan of no steps, so its copy
    /// grows one as things are shown, rather than running a plan made.
    pub fn grows(&self) -> bool {
        self.plan_ref
            .as_ref()
            .is_some_and(|plan| plan.plan.is_empty())
    }

    /// Whether the show has ended with changes to its copy that the
    /// operator hasn't answered yet: whether to keep them is still to ask.
    pub fn waits_for_answer(&self) -> bool {
        self.is_ended() && self.has_unanswered_changes()
    }

    /// The plan file the copy was last kept in, if it was
    /// ([`EventKind::Kept`]).
    pub fn kept_into(&self) -> Option<&Path> {
        self.kept_into.as_deref()
    }
}

/// Notes that `step` was reached at `at`, unless it was before.
fn reach(reached: &mut Vec<(StepId, SystemTime)>, step: StepId, at: SystemTime) {
    if !reached.iter().any(|(id, _)| *id == step) {
        reached.push((step, at));
    }
}
