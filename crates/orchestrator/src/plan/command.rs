//! Typed changes to a plan: [`PlanCommand`], made whole or not at all
//! ([`Plan::apply_command`]), each saying what it did and each named for
//! undo ([`PlanCommand::edit`]).

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Action, Plan, SectionLoop, Step, StepId, StepSound};
use crate::history::{Edit, Merge};
use crate::timing::TimeOfDay;

/// A change to a plan, as one command: it is made whole or not at all.
///
/// It is saved as JSON in a show's log ([`crate::EventKind::Edited`]),
/// beside the plan it made: the log keeps it to name the edit, and never
/// runs it again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlanCommand {
    /// Puts `steps` in before the row at `at` (clamped to the end), in
    /// their order. Each is given an id of its own; the ids they come with
    /// are not kept. A section's heading among them holds the steps after
    /// it, as any heading does.
    InsertSteps {
        /// The steps, as [`Step::new`] makes them.
        steps: Vec<Step>,
        /// The row they go in before.
        at: usize,
    },
    /// Moves the steps `ids`, in their plan order, to `to` among the rows
    /// that stay ([`Plan::move_steps`]).
    MoveSteps {
        /// The steps, in any order.
        ids: Vec<StepId>,
        /// Where they go, among the rows that stay.
        to: usize,
    },
    /// Moves the section `section` with every step it holds to `to` among
    /// the rows that stay. Landing among another section's steps, it holds
    /// those after it up to the next heading, as any heading does.
    MoveSection {
        /// The section's heading.
        section: StepId,
        /// Where it goes, among the rows that stay.
        to: usize,
    },
    /// Takes the steps `ids` out of the plan, each as [`Plan::remove`]
    /// does: a section's own steps stay.
    RemoveSteps {
        /// The steps, in any order.
        ids: Vec<StepId>,
    },
    /// Names the step `id` `label`.
    RenameStep {
        /// The step.
        id: StepId,
        /// Its new name.
        label: String,
    },
    /// Gives the step `id` a sound to play with it, or with `None` takes
    /// its sound away.
    SetStepSound {
        /// The step.
        id: StepId,
        /// The sound.
        sound: Option<Box<StepSound>>,
    },
    /// Puts `step` in place of the step with its id, where that one is:
    /// any of its fields changed at once (its notes, length, fade...).
    ReplaceStep {
        /// The step as it is to be.
        step: Box<Step>,
    },
    /// Sets how the section `section` runs: its budget, and whether its
    /// steps go on by themselves, loop and shuffle. Its name stays.
    SetSection {
        /// The section's heading.
        section: StepId,
        /// How long it should take, in whole seconds.
        #[serde(default, with = "super::step::seconds")]
        budget: Option<Duration>,
        /// Its steps go on by themselves.
        #[serde(default)]
        auto_advance: bool,
        /// Whether it goes round again past its last step.
        #[serde(default)]
        loop_mode: SectionLoop,
        /// Its steps come in a new order each round.
        #[serde(default)]
        shuffle: bool,
    },
    /// Names the plan.
    SetTitle {
        /// Its name.
        title: String,
    },
    /// When the service starts, or with `None`, that it has no time.
    SetStarts {
        /// The time of day.
        starts: Option<TimeOfDay>,
    },
    /// How long the whole service is meant to take, or none.
    SetTarget {
        /// The length, in whole seconds as a plan's file keeps it.
        #[serde(default, with = "super::step::seconds")]
        target: Option<Duration>,
    },
    /// Makes the plan an order of service to start others from, or a
    /// plan again.
    SetTemplate {
        /// Whether it is one.
        template: bool,
    },
}

impl PlanCommand {
    /// How it is kept for undo: a short name for the operator, and, for
    /// one typed a key at a time, what runs together with it.
    pub fn edit(&self) -> Edit {
        let many = |n: usize, one: &'static str, more: &str| match n {
            1 => Edit::new(one),
            n => Edit::new(format!("{more} {n} steps")),
        };
        match self {
            PlanCommand::InsertSteps { steps, .. } => many(steps.len(), "Add step", "Add"),
            PlanCommand::MoveSteps { ids, .. } => many(ids.len(), "Move step", "Move"),
            PlanCommand::MoveSection { .. } => Edit::new("Move section"),
            PlanCommand::RemoveSteps { ids } => many(ids.len(), "Remove step", "Remove"),
            PlanCommand::RenameStep { id, .. } => Edit::new("Rename").merging(Merge::Step(*id)),
            PlanCommand::SetStepSound { sound: Some(_), .. } => Edit::new("Set sound"),
            PlanCommand::SetStepSound { sound: None, .. } => Edit::new("Remove sound"),
            PlanCommand::ReplaceStep { step } => {
                Edit::new("Edit step").merging(Merge::Step(step.id))
            }
            PlanCommand::SetSection { section, .. } => {
                Edit::new("Edit section").merging(Merge::Step(*section))
            }
            PlanCommand::SetTitle { .. } => Edit::new("Rename plan").merging(Merge::Title),
            PlanCommand::SetStarts { .. } => Edit::new("Set start time").merging(Merge::Starts),
            PlanCommand::SetTarget { .. } => Edit::new("Set target").merging(Merge::Target),
            PlanCommand::SetTemplate { template: true } => Edit::new("Make template"),
            PlanCommand::SetTemplate { template: false } => Edit::new("Make plan"),
        }
    }
}

/// Why a [`PlanCommand`] can't be made. Nothing is changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanCommandError {
    /// It has no steps to put in, move or remove.
    #[error("there is nothing to put in, move or remove")]
    Empty,
    /// It names a step as a section that isn't one.
    #[error("{0} is not a section")]
    NotSection(StepId),
    /// It names a step that isn't in the plan.
    #[error("there is no step {0}")]
    NoStep(StepId),
}

/// What a [`PlanCommand`] did to the plan.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PlanDelta {
    /// The steps put in, in the plan's order.
    pub created: Vec<StepId>,
    /// The rows moved, in the plan's order: for a section, its heading and
    /// every step it holds.
    pub moved: Vec<StepId>,
    /// The steps taken out.
    pub removed: Vec<StepId>,
    /// The steps changed where they are: renamed, given a sound...
    pub changed: Vec<StepId>,
}

impl Plan {
    /// Makes `command`, whole or not at all, and says what it did. Refused,
    /// with nothing changed, where it names a step the plan hasn't got or
    /// has nothing to do.
    pub fn apply_command(&mut self, command: PlanCommand) -> Result<PlanDelta, PlanCommandError> {
        let delta = match command {
            PlanCommand::InsertSteps { steps, at } => {
                if steps.is_empty() {
                    return Err(PlanCommandError::Empty);
                }
                let at = at.min(self.steps.len());
                let fresh: Vec<Step> = steps
                    .into_iter()
                    .map(|mut step| {
                        step.id = self.new_id();
                        step
                    })
                    .collect();
                let created = fresh.iter().map(|step| step.id).collect();
                self.steps.splice(at..at, fresh);
                PlanDelta {
                    created,
                    ..PlanDelta::default()
                }
            }
            PlanCommand::MoveSteps { ids, to } => {
                if ids.is_empty() {
                    return Err(PlanCommandError::Empty);
                }
                if let Some(gone) = self.missing(&ids) {
                    return Err(PlanCommandError::NoStep(gone));
                }
                self.move_steps(&ids, to);
                self.moved(&ids)
            }
            PlanCommand::MoveSection { section, to } => {
                let heading = self.get(section).ok_or(PlanCommandError::NoStep(section))?;
                if !heading.is_section() {
                    return Err(PlanCommandError::NotSection(section));
                }
                let ids = self.carried(section);
                self.move_steps(&ids, to);
                self.moved(&ids)
            }
            PlanCommand::RemoveSteps { ids } => {
                if ids.is_empty() {
                    return Err(PlanCommandError::Empty);
                }
                if let Some(gone) = self.missing(&ids) {
                    return Err(PlanCommandError::NoStep(gone));
                }
                self.steps.retain(|step| !ids.contains(&step.id));
                PlanDelta {
                    removed: ids,
                    ..PlanDelta::default()
                }
            }
            PlanCommand::RenameStep { id, label } => self.change(id, |step| step.label = label)?,
            PlanCommand::SetStepSound { id, sound } => {
                self.change(id, |step| step.sound = sound.map(|sound| *sound))?
            }
            PlanCommand::ReplaceStep { step } => {
                let id = step.id;
                self.change(id, |was| *was = *step)?
            }
            PlanCommand::SetSection {
                section,
                budget,
                auto_advance,
                loop_mode,
                shuffle,
            } => {
                let heading = self.get(section).ok_or(PlanCommandError::NoStep(section))?;
                if !heading.is_section() {
                    return Err(PlanCommandError::NotSection(section));
                }
                self.change(section, |step| {
                    step.action = Action::Section {
                        budget,
                        auto_advance,
                        loop_mode,
                        shuffle,
                    }
                })?
            }
            PlanCommand::SetTitle { title } => {
                self.title = title;
                PlanDelta::default()
            }
            PlanCommand::SetStarts { starts } => {
                self.starts = starts;
                PlanDelta::default()
            }
            PlanCommand::SetTarget { target } => {
                self.target = target;
                PlanDelta::default()
            }
            PlanCommand::SetTemplate { template } => {
                self.template = template;
                PlanDelta::default()
            }
        };
        Ok(delta)
    }

    /// The first of `ids` the plan hasn't got.
    fn missing(&self, ids: &[StepId]) -> Option<StepId> {
        ids.iter().find(|id| self.get(**id).is_none()).copied()
    }

    /// The rows `ids` as moved, in the plan's order.
    fn moved(&self, ids: &[StepId]) -> PlanDelta {
        let moved = self
            .steps
            .iter()
            .filter(|step| ids.contains(&step.id))
            .map(|step| step.id)
            .collect();
        PlanDelta {
            moved,
            ..PlanDelta::default()
        }
    }

    /// Changes the step `id` where it is with `f`, keeping its id.
    fn change(
        &mut self,
        id: StepId,
        f: impl FnOnce(&mut Step),
    ) -> Result<PlanDelta, PlanCommandError> {
        let step = self.get_mut(id).ok_or(PlanCommandError::NoStep(id))?;
        f(step);
        step.id = id;
        Ok(PlanDelta {
            changed: vec![id],
            ..PlanDelta::default()
        })
    }
}
