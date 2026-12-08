//! Typed changes to a plan's rows: [`PlanCommand`], tried without
//! changing anything ([`Plan::preview_command`]) or made
//! ([`Plan::apply_command`]), each saying what it did.

use std::ops::Range;

use super::{Action, Carry, CarryError, Place, Plan, SettleReport, SpanId, Step, StepId};

/// A change to the rows of a plan, as one command: it is made whole or
/// not at all.
#[derive(Debug, Clone, PartialEq)]
pub enum PlanCommand {
    /// Puts `steps` in at `at`, in the section it names, in their order
    /// ([`Plan::insert_at`] for several). Each is given an id of its own;
    /// the ids they come with are not kept. A section among them holds
    /// nothing.
    InsertSteps {
        /// The steps, as [`Step::new`] makes them.
        steps: Vec<Step>,
        /// Where they go.
        at: Place,
    },
    /// Puts a new section named `name` in at `at`, holding `steps` and
    /// nothing else: it ends at the last of them, so the rows after it
    /// stay where they were and are never taken into it. With no steps
    /// it holds nothing.
    CreateSectionWithSteps {
        /// The section's name.
        name: String,
        /// The steps it holds, in order.
        steps: Vec<Step>,
        /// Where it goes.
        at: Place,
    },
    /// Carries the steps `ids` to `to` ([`Plan::carry`] with
    /// [`Carry::Whole`]): refused where they would leave a loop, a drawn
    /// order or a join behind, or where one is a section's heading.
    MoveSteps {
        /// The steps, in any order: they land in the plan's.
        ids: Vec<StepId>,
        /// Where they go.
        to: Place,
    },
    /// Moves the section `section`, with all it holds, to `to`: it is
    /// in the section `to` names, and holds what it held there, sections
    /// in it too, never the rows it lands before.
    MoveSection {
        /// The section's heading.
        section: StepId,
        /// Where it goes, among the rows that stay.
        to: Place,
    },
}

/// Why a [`PlanCommand`] can't be made. Nothing is changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanCommandError {
    /// It has no steps to put in or move.
    #[error("there is nothing to put in or move")]
    Empty,
    /// It names a step as a section that isn't one.
    #[error("{0} is not a section")]
    NotSection(StepId),
    /// A heading would come among the steps of this drawn order, which
    /// would make it the plan's order again.
    #[error("it would cut a drawn order ({0})")]
    Cuts(SpanId),
    /// A step it names is gone, the section asked for can't be landed
    /// in there, or the steps would cross a span: see [`CarryError`].
    #[error(transparent)]
    Carry(#[from] CarryError),
}

/// What a [`PlanCommand`] did to the plan.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PlanDelta {
    /// The section [`PlanCommand::CreateSectionWithSteps`] made.
    pub section: Option<StepId>,
    /// The steps put in, in the plan's order; not the section's heading.
    pub created: Vec<StepId>,
    /// The rows moved, in the plan's order: for a section, its heading
    /// and all it holds.
    pub moved: Vec<StepId>,
    /// The spans still in the plan that are over other steps than they
    /// were: steps came into them, or left them.
    pub reshaped: Vec<SpanId>,
    /// The spans no longer in the plan.
    pub gone: Vec<SpanId>,
    /// What settling the plan changed besides.
    pub settled: SettleReport,
}

/// What a [`PlanCommand`] would do, found without changing the plan
/// ([`Plan::preview_command`]): for showing where a drop lands before it
/// is made, without copying the plan to compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanEffect {
    /// What [`Plan::apply_command`] would return, the same ids too.
    pub delta: PlanDelta,
    /// The rows that would move, where they are now: each run of rows
    /// next to each other, in the plan's order. Empty for one that puts
    /// rows in.
    pub from: Vec<Range<usize>>,
    /// The rows the section, steps or rows put in or moved would be,
    /// once it is made.
    pub lands: Range<usize>,
    /// The section that would hold the first of them most closely:
    /// `None` at the plan's own level.
    pub holder: Option<StepId>,
    /// How far in the first of them would be ([`Plan::level`]).
    pub depth: u8,
}

impl Plan {
    /// What [`apply_command`](Plan::apply_command) would do, with the
    /// plan left as it is; or why it can't be done.
    pub fn preview_command(&self, command: &PlanCommand) -> Result<PlanEffect, PlanCommandError> {
        let mut next = self.clone();
        let delta = next.apply_command(command.clone())?;
        let rows: Vec<StepId> = delta
            .section
            .iter()
            .chain(&delta.created)
            .chain(&delta.moved)
            .copied()
            .collect();
        let mut was: Vec<usize> = delta
            .moved
            .iter()
            .filter_map(|id| self.position(*id))
            .collect();
        was.sort_unstable();
        let mut from: Vec<Range<usize>> = Vec::new();
        for at in was {
            match from.last_mut() {
                Some(run) if run.end == at => run.end += 1,
                _ => from.push(at..at + 1),
            }
        }
        let now: Vec<usize> = rows.iter().filter_map(|id| next.position(*id)).collect();
        let lands = match (now.iter().min(), now.iter().max()) {
            (Some(&first), Some(&last)) => first..last + 1,
            _ => 0..0,
        };
        let holder = next.within(lands.start).last().copied();
        let depth = match now.is_empty() {
            true => 0,
            false => next.level(lands.start),
        };
        Ok(PlanEffect {
            delta,
            from,
            lands,
            holder,
            depth,
        })
    }

    /// Makes `command`, whole or not at all, and says what it did: the
    /// ids it gave, what moved, the spans it changed and what settling
    /// changed besides. Refused, with nothing changed, as each command
    /// says, and wherever a heading would come among a drawn order's
    /// steps ([`PlanCommandError::Cuts`]).
    pub fn apply_command(&mut self, command: PlanCommand) -> Result<PlanDelta, PlanCommandError> {
        let mut next = self.clone();
        let (made, settled) = next.recorded(|next| next.run(command));
        let mut delta = made?;
        if let Some(cut) = self.cut_order(&next) {
            return Err(PlanCommandError::Cuts(cut));
        }
        for span in &self.spans {
            if next.span(span.id).is_none() {
                delta.gone.push(span.id);
                continue;
            }
            let held = |plan: &Plan| {
                let mut steps = plan.span_steps(span.id);
                steps.sort_unstable();
                steps
            };
            if held(self) != held(&next) {
                delta.reshaped.push(span.id);
            }
        }
        delta.settled = settled;
        *self = next;
        Ok(delta)
    }

    /// Makes `command` on this plan, which may be left half changed
    /// where it is refused.
    fn run(&mut self, command: PlanCommand) -> Result<PlanDelta, PlanCommandError> {
        match command {
            PlanCommand::InsertSteps { steps, at } => {
                if steps.is_empty() {
                    return Err(PlanCommandError::Empty);
                }
                let rows = self.fresh(steps);
                let created = rows.iter().map(|step| step.id).collect();
                self.lay_in(rows, at, &[])?;
                Ok(PlanDelta {
                    created,
                    ..PlanDelta::default()
                })
            }
            PlanCommand::CreateSectionWithSteps { name, steps, at } => {
                let section = self.new_id();
                let children = self.fresh(steps);
                let created: Vec<StepId> = children.iter().map(|step| step.id).collect();
                let last = created.last().copied().unwrap_or(section);
                let mut heading = Step::new(
                    name,
                    Action::Section {
                        budget: None,
                        depth: 0,
                        last: Some(last),
                        done_by: None,
                        color: None,
                    },
                );
                heading.id = section;
                let rows = std::iter::once(heading).chain(children).collect();
                self.lay_in(rows, at, &[(section, last)])?;
                Ok(PlanDelta {
                    section: Some(section),
                    created,
                    ..PlanDelta::default()
                })
            }
            PlanCommand::MoveSteps { ids, to } => {
                if ids.is_empty() {
                    return Err(PlanCommandError::Empty);
                }
                let carried = self.carry(&ids, to, Carry::Whole)?;
                Ok(PlanDelta {
                    moved: carried.steps,
                    ..PlanDelta::default()
                })
            }
            PlanCommand::MoveSection { section, to } => {
                let heading = self.get(section).ok_or(CarryError::Missing)?;
                if !heading.is_section() {
                    return Err(PlanCommandError::NotSection(section));
                }
                let moved = self.carried(section);
                let kept: Vec<(StepId, StepId)> = self
                    .lasts()
                    .into_iter()
                    .filter(|(heading, _)| moved.contains(heading))
                    .collect();
                let (mut next, rows) = self.without(&moved);
                next.lay_in(rows, to, &kept)?;
                *self = next;
                Ok(PlanDelta {
                    moved,
                    ..PlanDelta::default()
                })
            }
        }
    }

    /// `steps` with ids of their own in this plan, as new steps: a
    /// section among them has no last row.
    fn fresh(&mut self, steps: Vec<Step>) -> Vec<Step> {
        steps
            .into_iter()
            .map(|mut step| {
                step.id = self.new_id();
                step.set_last(None);
                step
            })
            .collect()
    }
}
