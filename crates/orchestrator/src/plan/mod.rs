//! The order of things, as a list of steps: the [`Plan`] itself.
//!
//! This module holds the plan and its core accessors. Each other part of
//! what a plan does lives in its own submodule: sections, spans, row
//! edits, carries and saving.

mod carry;
mod command;
mod edit;
mod persist;
mod report;
mod sections;
mod spans;
mod step;
mod types;

#[cfg(test)]
pub(crate) mod tests;

use std::path::PathBuf;
use std::time::Duration;

use lantern_resource::{Query, Resource};
use lantern_showman::Look;
use serde::{Deserialize, Serialize};

use crate::timing::TimeOfDay;

pub use command::{PlanCommand, PlanCommandError, PlanDelta, PlanEffect};
pub use lantern_showman::Layout;
pub(crate) use persist::newer_schema;
pub use persist::{CURRENT_SCHEMA_VERSION, LEGACY_SCHEMA_VERSION};
pub use report::{DepthClamped, DroppedSpan, LastCleared, SettleReport, SpanDropped};
pub use step::{Action, Fade, Meets, Picture, Step, StepId, StepSound};
pub use types::{
    BracketError, COLORS, Carried, Carry, CarryError, DEEPEST, Drawn, Ending, Flow, FlowOf, Looped,
    Over, Place, Repeat, Span, SpanError, SpanId,
};

use sections::bounds;
use spans::{Reach, half_over};
use step::seconds;

/// Errors loading or saving a plan.
#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    /// Reading or writing the file failed.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    /// The file is not a valid plan.
    #[error("invalid plan: {0}")]
    Format(#[from] serde_json::Error),
    /// The file says it is kept in a way this version doesn't know: it
    /// was saved by a newer version of the app, or is damaged. Nothing
    /// is read from it, so nothing in it is lost by saving over it here.
    #[error(
        "the plan is saved in format version {found}, and this version reads up to {supported}: \
         open it with a newer version"
    )]
    UnknownVersion {
        /// The version the file says it is in.
        found: u64,
        /// The newest version this one reads: [`CURRENT_SCHEMA_VERSION`].
        supported: u32,
    },
}

fn is_none_yet(next: &u64) -> bool {
    *next == 0
}

/// An ordered list of steps, prepared ahead of time. Saved as JSON.
///
/// It is one flow: the steps come one after another, each going on by
/// itself or waiting ([`Plan::goes_on`]). Sections name parts of it and
/// say nothing of how it moves. What comes again, in a drawn order, or
/// goes on by itself, is a [`Span`] laid over some of the steps, or the
/// plan's own [`flow`](Plan::flow) for all of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// How the plan is kept in its file: [`CURRENT_SCHEMA_VERSION`] for
    /// one made or read here; a file that doesn't say is
    /// [`LEGACY_SCHEMA_VERSION`].
    #[serde(default = "persist::legacy_version")]
    schema_version: u32,
    /// E.g. "Sunday service, March 3".
    pub title: String,
    steps: Vec<Step>,
    #[serde(default)]
    next_id: u64,
    /// The loops, drawn orders and joins laid over the steps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    spans: Vec<Span>,
    #[serde(default, skip_serializing_if = "is_none_yet")]
    next_span: u64,
    /// Notes for the operator, on what they are about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) notes: Vec<crate::note::Note>,
    #[serde(default, skip_serializing_if = "is_none_yet")]
    pub(crate) next_note: u64,
    /// How the stage looks while this plan runs; `None` uses the app's
    /// default look. Saved with the plan, so it looks the same anywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// An order of service to start new plans from, such as "Domingo".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub template: bool,
    /// Folders of media only this plan needs, as typed (`~/Church/Campaña`).
    /// An app indexes them while the plan is open, beside its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<PathBuf>,
    /// The Bibles this plan searches, by name (`RV1909`), out of the ones
    /// an app has. Empty searches them all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bibles: Vec<String>,
    /// When the service starts, such as 10:30. With it an app can say at
    /// what time each section comes, and how far behind the service runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts: Option<TimeOfDay>,
    /// How long the whole service is meant to take. An app sets what is
    /// planned against it, as a section's steps against its time.
    #[serde(default, with = "seconds", skip_serializing_if = "Option::is_none")]
    pub target: Option<Duration>,
    /// Things kept ready outside the running order: a spare song, a notice
    /// to move a car. Shown when wanted, without moving the plan.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standby: Vec<Resource>,
    /// How many times the plan comes, in what order its steps do, and
    /// whether every one of them goes on by itself.
    #[serde(default, skip_serializing_if = "Flow::is_usual")]
    pub flow: Flow,
    /// What settling changes while a command runs ([`Plan::recorded`]).
    #[serde(skip)]
    recorder: report::Recorder,
}

impl Default for Plan {
    /// An empty plan titled "Untitled".
    fn default() -> Self {
        Self::new("Untitled")
    }
}

impl Plan {
    /// An empty plan.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            title: title.into(),
            steps: Vec::new(),
            next_id: 0,
            spans: Vec::new(),
            next_span: 0,
            notes: Vec::new(),
            next_note: 0,
            look: None,
            template: false,
            folders: Vec::new(),
            bibles: Vec::new(),
            starts: None,
            target: None,
            standby: Vec::new(),
            flow: Flow::default(),
            recorder: report::Recorder::default(),
        }
    }

    /// How this plan is kept in its file: [`CURRENT_SCHEMA_VERSION`],
    /// unless it was deserialized by hand from a file that predates it.
    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// All steps, in order.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// Number of steps.
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Whether there are no steps.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// A step by id.
    pub fn get(&self, id: StepId) -> Option<&Step> {
        self.steps.iter().find(|s| s.id == id)
    }

    /// A step by id, for editing its label, notes or action.
    pub fn get_mut(&mut self, id: StepId) -> Option<&mut Step> {
        self.steps.iter_mut().find(|s| s.id == id)
    }

    /// Calls `f` on every resource the plan holds: what each step shows,
    /// what a live slot showed, a step's sound, the picture in a step's
    /// place, what's laid out with it, and the standby shelf.
    pub fn each_resource_mut(&mut self, mut f: impl FnMut(&mut Resource)) {
        for step in &mut self.steps {
            match &mut step.action {
                Action::Show { resource } => f(resource),
                Action::Live { shown, .. } => shown.iter_mut().for_each(&mut f),
                _ => {}
            }
            if let Some(sound) = &mut step.sound {
                f(&mut sound.resource);
            }
            if let Picture::File(picture) = &mut step.picture {
                f(picture);
            }
            if let Layout::Beside(second) | Layout::LowerThird(second) = &mut step.layout {
                f(second);
            }
        }
        self.standby.iter_mut().for_each(f);
    }

    /// Where a step currently is.
    pub fn position(&self, id: StepId) -> Option<usize> {
        self.steps.iter().position(|s| s.id == id)
    }

    /// The step that stands for `id` in `after`, this plan as an edit
    /// left it: `id` itself while it is there; else the nearest step
    /// before it here that `after` still has, not a section. `None` where
    /// none is left before it: the walk is back before the plan's start.
    pub fn kept_before(&self, id: StepId, after: &Plan) -> Option<StepId> {
        if after.get(id).is_some() {
            return Some(id);
        }
        let at = self.position(id)?;
        self.steps[..at]
            .iter()
            .rev()
            .find(|step| !step.is_section() && after.get(step.id).is_some())
            .map(|step| step.id)
    }

    /// Appends a step.
    pub fn push(&mut self, label: impl Into<String>, action: Action) -> StepId {
        self.insert(self.steps.len(), label, action)
    }

    /// Inserts a step at `index` (clamped to the end).
    pub fn insert(&mut self, index: usize, label: impl Into<String>, action: Action) -> StepId {
        let step = self.new_step(label, action);
        let id = step.id;
        self.steps.insert(index.min(self.steps.len()), step);
        self.settle();
        id
    }

    /// Puts `resource` on standby, after what's there. False if it already
    /// is.
    pub fn keep_ready(&mut self, resource: Resource) -> bool {
        let new = !self.standby.iter().any(|r| r.id == resource.id);
        if new {
            self.standby.push(resource);
        }
        new
    }

    /// Appends a step showing `resource`, labeled with its title.
    pub fn show(&mut self, resource: Resource) -> StepId {
        let label = resource.title.clone();
        self.push(label, Action::Show { resource })
    }

    /// Appends a live slot.
    pub fn live(&mut self, label: impl Into<String>, hint: Option<Query>) -> StepId {
        self.push(
            label,
            Action::Live {
                hint,
                shown: Vec::new(),
            },
        )
    }

    /// Appends a section, which runs until the next one.
    pub fn section(&mut self, title: impl Into<String>, budget: Option<Duration>) -> StepId {
        let action = Action::Section {
            budget,
            depth: 0,
            last: None,
            done_by: None,
            color: None,
        };
        self.push(title, action)
    }

    /// Keeps every section and span where it can be. No section is more
    /// than one level further in than the section that holds it, and the
    /// plan's own are at the plan's level. A span that comes once, in
    /// the plan's order and waiting, is nothing and is gone, as is one
    /// whose steps or section are gone, and a join over steps left with
    /// one step. A drawn order a heading has come into is the plan's
    /// order again. Of two loops or drawn orders left half over each
    /// other, the newer goes. Moving or removing steps can leave any of
    /// these.
    ///
    /// Every change made to the plan settles it, so this changes nothing
    /// on a plan that came from one. Returns what it changed: see
    /// [`settle_report`](Plan::settle_report) to ask without changing.
    pub fn settle(&mut self) -> SettleReport {
        let report = self.settle_here();
        if let Some(gathered) = &mut self.recorder.0 {
            gathered.absorb(report.clone());
        }
        report
    }

    /// What [`settle`](Plan::settle) would change, with the plan left as
    /// it is: empty for any plan made by this crate's methods, and the
    /// way to find what is unsettled in one deserialized by hand.
    pub fn settle_report(&self) -> SettleReport {
        self.clone().settle_here()
    }

    /// Runs `f` on the plan, gathering what every settle in it changes.
    /// Nested, the outer gathering gets the inner's too.
    pub(super) fn recorded<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> (R, SettleReport) {
        let outer = self.recorder.0.replace(SettleReport::default());
        let result = f(self);
        let report = self.recorder.0.take().unwrap_or_default();
        self.recorder.0 = outer;
        if let Some(outer) = &mut self.recorder.0 {
            outer.absorb(report.clone());
        }
        (result, report)
    }

    /// [`settle`](Plan::settle), without telling a recording.
    fn settle_here(&mut self) -> SettleReport {
        let mut report = SettleReport::default();
        // Each section's depth, outermost first: the sections still open
        // where it is are those around it.
        let mut open: Vec<(u8, Option<usize>)> = Vec::new();
        for at in 0..self.steps.len() {
            open.retain(|(_, end)| end.is_none_or(|end| end > at));
            let Some(depth) = self.steps[at].depth() else {
                continue;
            };
            let close = |open: &mut Vec<(u8, Option<usize>)>, depth: u8| {
                if let Some(from) = open.iter().position(|(of, _)| depth <= *of) {
                    open.truncate(from);
                }
            };
            close(&mut open, depth);
            let most = open.last().map_or(0, |(holder, _)| holder + 1).min(DEEPEST);
            let clamped = depth.min(most);
            if clamped != depth {
                report.depths.push(DepthClamped {
                    section: self.steps[at].id,
                    from: depth,
                    to: clamped,
                });
            }
            let depth = clamped;
            close(&mut open, depth);
            self.steps[at].set_depth(depth);
            // Where it ends by its own last row, if that is after it.
            let own = self.steps[at]
                .last()
                .and_then(|last| self.position(last))
                .filter(|&last| last >= at)
                .map(|last| last + 1);
            // It ends where a section around it ends, at the latest.
            let around = open.iter().filter_map(|(_, end)| *end).min();
            let end = match (own, around) {
                (Some(own), Some(around)) => Some(own.min(around)),
                (own, around) => own.or(around),
            };
            open.push((depth, end));
        }
        // A last row it no longer holds is none: one moved before its
        // heading, or past where it ends by a heading or what is around.
        let bounds = bounds(&self.steps);
        for (at, bound) in bounds.into_iter().enumerate() {
            let Some(last) = self.steps[at].last() else {
                continue;
            };
            let held = self
                .position(last)
                .is_some_and(|last| last >= at && last < bound.end);
            if !held {
                report.lasts.push(LastCleared {
                    section: self.steps[at].id,
                    was: last,
                });
                self.steps[at].set_last(None);
            }
        }
        let mut spans = std::mem::take(&mut self.spans);
        spans.sort_by_key(|span| span.id);
        let mut kept: Vec<(Span, Reach)> = Vec::new();
        for mut span in spans {
            // Its two steps in the plan's order, whichever way they moved.
            if let Over::Steps { first, last } = span.over
                && self.position(first) > self.position(last)
            {
                span.over = Over::Steps {
                    first: last,
                    last: first,
                };
                report.turned.push(span.id);
            }
            let dropped = |why| DroppedSpan { span: span.id, why };
            let Ok(reach) = self.reach(span.over) else {
                report.dropped.push(dropped(SpanDropped::Missing));
                continue;
            };
            if span.flow.shuffle && reach.is_some_and(|reach| self.heading_among(reach)) {
                span.flow.shuffle = false;
                report.flattened.push(span.id);
            }
            let fits = !span.flow.shapes()
                || kept
                    .iter()
                    .filter(|(other, _)| other.flow.shapes())
                    .all(|(_, other)| !half_over(reach, *other));
            let alone = span.is_bare_join() && reach.is_none_or(|(first, last)| first == last);
            let why = if span.flow.is_usual() {
                Some(SpanDropped::Usual)
            } else if !fits {
                Some(SpanDropped::HalfOver)
            } else if alone {
                Some(SpanDropped::Alone)
            } else {
                None
            };
            match why {
                Some(why) => report.dropped.push(dropped(why)),
                None => kept.push((span, reach)),
            }
        }
        self.spans = kept.into_iter().map(|(span, _)| span).collect();
        // And a note that was on what is gone is on what is left.
        let notes: Vec<crate::NoteId> = self.notes.iter().map(|note| note.id).collect();
        self.keep_notes();
        report.notes = notes
            .into_iter()
            .filter(|id| !self.notes.iter().any(|note| note.id == *id))
            .collect();
        report
    }

    /// Whether this plan and `other` are the same to the operator: alike
    /// but for the colours sections are shown in and the counters new ids
    /// come from, which only go up. An edit and its opposite (a note made
    /// and taken away again) leave one the same as it was.
    pub(crate) fn same_as(&self, other: &Plan) -> bool {
        let (mut a, mut b) = (self.clone(), other.clone());
        a.keep_section_colors();
        b.keep_section_colors();
        for plan in [&mut a, &mut b] {
            (plan.next_id, plan.next_span, plan.next_note) = (0, 0, 0);
        }
        a == b
    }

    /// A step with a new id, not yet in the plan.
    fn new_step(&mut self, label: impl Into<String>, action: Action) -> Step {
        let mut step = Step::new(label, action);
        step.id = self.new_id();
        step
    }

    /// A step id no step of the plan has had.
    fn new_id(&mut self) -> StepId {
        let id = StepId(self.next_id);
        self.next_id += 1;
        id
    }
}
