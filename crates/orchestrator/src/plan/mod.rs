//! The order of things, as a list of steps: the [`Plan`] itself.
//!
//! Sections are flat: a section's heading holds every step after it, up to
//! the next heading. There is nothing else to keep in shape, so any list of
//! steps is a valid plan.

mod command;
mod persist;
mod step;

#[cfg(test)]
#[allow(clippy::disallowed_methods, reason = "tests of the write itself")]
mod tests;

use std::path::PathBuf;
use std::time::Duration;

use lantern_resource::{Query, Resource};
use lantern_showman::Look;
use serde::{Deserialize, Serialize};

use crate::timing::TimeOfDay;

pub use command::{PlanCommand, PlanCommandError, PlanDelta};
pub use lantern_showman::Layout;
pub use persist::{CURRENT_SCHEMA_VERSION, FileStamp, write_whole};
pub use step::{Action, Fade, Meets, Picture, SectionLoop, Step, StepId, StepSound};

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
    /// The file was saved by a newer version of the app. Nothing is read
    /// from it, so nothing in it is lost by saving over it.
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
    /// The file says it is in version 0, which no version saves: it is
    /// damaged.
    #[error("the plan is damaged: it says it is saved in format version 0, which no version saves")]
    VersionZero,
}

/// An ordered list of steps, prepared ahead of time. Saved as JSON.
///
/// Fields an older version saved that this one no longer knows (loops,
/// nested sections, notes kept apart from the steps) are ignored on load.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// How the plan is kept in its file: [`CURRENT_SCHEMA_VERSION`] for any
    /// plan made or read here.
    #[serde(default)]
    schema_version: u32,
    /// E.g. "Sunday service, March 3".
    pub title: String,
    #[serde(default)]
    steps: Vec<Step>,
    #[serde(default)]
    next_id: u64,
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
    /// How long the whole service is meant to take.
    #[serde(default, with = "seconds", skip_serializing_if = "Option::is_none")]
    pub target: Option<Duration>,
    /// Things kept ready outside the running order: a spare song, a notice
    /// to move a car. Shown when wanted, without moving the plan.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standby: Vec<Resource>,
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
            look: None,
            template: false,
            folders: Vec::new(),
            bibles: Vec::new(),
            starts: None,
            target: None,
            standby: Vec::new(),
        }
    }

    /// How this plan is kept in its file: [`CURRENT_SCHEMA_VERSION`].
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

    /// Whether the step `id` goes on by itself when done: its own
    /// [`Step::goes_on`], or its section's `auto_advance`.
    pub fn goes_on(&self, id: StepId) -> bool {
        let Some(at) = self.position(id) else {
            return false;
        };
        self.steps[at].goes_on
            || self.heading_of(at).is_some_and(|heading| {
                matches!(
                    self.steps[heading].action,
                    Action::Section {
                        auto_advance: true,
                        ..
                    }
                )
            })
    }

    /// Where a step currently is.
    pub fn position(&self, id: StepId) -> Option<usize> {
        self.steps.iter().position(|s| s.id == id)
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

    /// The step that stands for `id` in `after`, this plan as an edit left
    /// it: `id` itself while it is there; else the nearest step before it
    /// here that `after` still has, not a section. `None` where none is left
    /// before it: the walk is back before the plan's start.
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
        let mut step = Step::new(label, action);
        step.id = self.new_id();
        let id = step.id;
        self.steps.insert(index.min(self.steps.len()), step);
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
        let shown = Vec::new();
        self.push(label, Action::Live { hint, shown })
    }

    /// Appends a section, which holds the steps after it up to the next one.
    pub fn section(&mut self, title: impl Into<String>, budget: Option<Duration>) -> StepId {
        self.push(title, Action::section(budget))
    }

    /// Takes a step out. A section's heading goes alone: its steps stay
    /// where they are, in the section before it.
    pub fn remove(&mut self, id: StepId) -> Option<Step> {
        let at = self.position(id)?;
        Some(self.steps.remove(at))
    }

    /// Moves the steps `ids`, in their plan order, to `index` in the plan
    /// without them (clamped to the end). Returns whether any exist.
    pub fn move_steps(&mut self, ids: &[StepId], index: usize) -> bool {
        let (moving, mut rest): (Vec<Step>, Vec<Step>) = std::mem::take(&mut self.steps)
            .into_iter()
            .partition(|step| ids.contains(&step.id));
        let found = !moving.is_empty();
        let at = index.min(rest.len());
        rest.splice(at..at, moving);
        self.steps = rest;
        found
    }

    /// The row of the heading of the section the row `index` is in: `None`
    /// for a heading, and for a step before the first section.
    pub fn heading_of(&self, index: usize) -> Option<usize> {
        if self.steps.get(index).is_none_or(Step::is_section) {
            return None;
        }
        self.steps[..index].iter().rposition(Step::is_section)
    }

    /// The row after what the row `at` takes along when it moves: for a
    /// section's heading, the next heading or the end of the plan; for a
    /// step, the row after it.
    pub fn group_end(&self, at: usize) -> usize {
        match self.steps.get(at) {
            Some(step) if step.is_section() => self.steps[at + 1..]
                .iter()
                .position(Step::is_section)
                .map_or(self.steps.len(), |n| at + 1 + n),
            _ => (at + 1).min(self.steps.len()),
        }
    }

    /// What moving `id` takes along: the step alone, or a section with every
    /// step it holds. Empty if there's no such step.
    pub fn carried(&self, id: StepId) -> Vec<StepId> {
        let Some(at) = self.position(id) else {
            return Vec::new();
        };
        self.steps[at..self.group_end(at)]
            .iter()
            .map(|step| step.id)
            .collect()
    }

    /// The look of the step at `index`. `usual` is the look for all plans,
    /// the plan's own replaces it, then the section the step is in changes
    /// it, and last the step itself.
    pub fn look_at(&self, index: usize, usual: &Look) -> Look {
        let mut look = self.look.clone().unwrap_or_else(|| usual.clone());
        let levels = self
            .heading_of(index)
            .into_iter()
            .chain([index])
            .filter_map(|at| self.steps.get(at));
        for change in levels.filter_map(|step| step.look.as_ref()) {
            change.apply(&mut look);
        }
        look
    }

    /// Whether this plan and `other` are the same to the operator: alike but
    /// for the counter new ids come from, which only goes up. An edit and
    /// its opposite leave one the same as it was.
    pub(crate) fn same_as(&self, other: &Plan) -> bool {
        let (mut a, mut b) = (self.clone(), other.clone());
        (a.next_id, b.next_id) = (0, 0);
        a == b
    }

    /// A step id no step of the plan has had.
    fn new_id(&mut self) -> StepId {
        let id = StepId(self.next_id);
        self.next_id += 1;
        id
    }
}
