//! Typed changes to a plan: [`PlanCommand`], tried without changing
//! anything ([`Plan::preview_command`]) or made ([`Plan::apply_command`]),
//! each saying what it did, and each named for undo ([`PlanCommand::edit`]).

use std::ops::Range;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{
    Action, Carry, CarryError, Place, Plan, SettleReport, SpanId, Step, StepId, StepSound,
};
use crate::NoteId;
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
    /// Carries the steps `ids` to `to` ([`Plan::carry`]), by `how`: with
    /// [`Carry::Whole`] refused where they would leave a loop, a drawn
    /// order or a join behind; with [`Carry::CutLoose`] or
    /// [`Carry::Stripped`] they leave it. Refused where one is a
    /// section's heading.
    MoveSteps {
        /// The steps, in any order: they land in the plan's.
        ids: Vec<StepId>,
        /// Where they go.
        to: Place,
        /// What they do to the loops, drawn orders and joins they cross.
        how: Carry,
    },
    /// Moves the section `section`, with all it holds, to `to`: it is
    /// in the section `to` names, and holds what it held there, sections
    /// in it too, never the rows it lands before. A span it takes only
    /// some steps of is drawn to the rest, as a removal draws it, unless
    /// its steps lie together as they did once moved.
    MoveSection {
        /// The section's heading.
        section: StepId,
        /// Where it goes, among the rows that stay.
        to: Place,
    },
    /// Takes the steps `ids` out of the plan, each as [`Plan::remove`]
    /// does: a section's own steps stay.
    RemoveSteps {
        /// The steps, in any order.
        ids: Vec<StepId>,
    },
    /// Copies the steps `ids` ([`Plan::duplicate`]).
    DuplicateSteps {
        /// The steps, in any order; a section with all it holds.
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
    /// any of its fields changed at once (its length, fade, layout...).
    ReplaceStep {
        /// The step as it is to be.
        step: Box<Step>,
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
    /// What the note `id` says.
    SetNoteText {
        /// The note.
        id: NoteId,
        /// What it says.
        text: String,
    },
    /// Takes the note `id` away.
    RemoveNote {
        /// The note.
        id: NoteId,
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
            PlanCommand::CreateSectionWithSteps { .. } => Edit::new("Add section"),
            PlanCommand::MoveSteps { ids, .. } => many(ids.len(), "Move step", "Move"),
            PlanCommand::MoveSection { .. } => Edit::new("Move section"),
            PlanCommand::RemoveSteps { ids } => many(ids.len(), "Remove step", "Remove"),
            PlanCommand::DuplicateSteps { ids } => many(ids.len(), "Duplicate step", "Duplicate"),
            PlanCommand::RenameStep { id, .. } => Edit::new("Rename").merging(Merge::Step(*id)),
            PlanCommand::SetStepSound { sound: Some(_), .. } => Edit::new("Set sound"),
            PlanCommand::SetStepSound { sound: None, .. } => Edit::new("Remove sound"),
            PlanCommand::ReplaceStep { step } => {
                Edit::new("Edit step").merging(Merge::Step(step.id))
            }
            PlanCommand::SetTitle { .. } => Edit::new("Rename plan").merging(Merge::Title),
            PlanCommand::SetStarts { .. } => Edit::new("Set start time").merging(Merge::Starts),
            PlanCommand::SetTarget { .. } => Edit::new("Set target").merging(Merge::Target),
            PlanCommand::SetTemplate { template: true } => Edit::new("Make template"),
            PlanCommand::SetTemplate { template: false } => Edit::new("Make plan"),
            PlanCommand::SetNoteText { id, .. } => Edit::new("Edit note").merging(Merge::Note(*id)),
            // Emptied and let go, a note goes with the writing that
            // emptied it.
            PlanCommand::RemoveNote { id } => Edit::new("Remove note").merging(Merge::Note(*id)),
        }
    }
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
    /// It names a step that isn't in the plan.
    #[error("there is no step {0}")]
    NoStep(StepId),
    /// It names a note that isn't in the plan.
    #[error("there is no note {0:?}")]
    NoNote(NoteId),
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
    /// The steps taken out.
    pub removed: Vec<StepId>,
    /// The steps changed where they are: renamed, given a sound...
    pub changed: Vec<StepId>,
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
    /// The commands that make this plan `after`, made in order: what an
    /// edit made some other way did, as commands a show's log can keep
    /// ([`crate::EventKind::Edited`]). Plan-wide fields first, then the
    /// steps taken out, those put in, those moved, those changed, and
    /// the notes changed or taken away. `None` where no commands make it
    /// exactly: a change to the loops, drawn orders or joins, the look,
    /// the shelf, the folders or Bibles, or a note made. Empty where the
    /// two are the same.
    pub fn commands_to(&self, after: &Plan) -> Option<Vec<PlanCommand>> {
        let mut now = self.clone();
        let mut made = Vec::new();
        let mut make = |now: &mut Plan, command: PlanCommand| -> Option<()> {
            now.apply_command(command.clone()).ok()?;
            made.push(command);
            Some(())
        };
        if now.title != after.title {
            let title = after.title.clone();
            make(&mut now, PlanCommand::SetTitle { title })?;
        }
        if now.starts != after.starts {
            let starts = after.starts;
            make(&mut now, PlanCommand::SetStarts { starts })?;
        }
        if now.target != after.target {
            let target = after.target;
            make(&mut now, PlanCommand::SetTarget { target })?;
        }
        if now.template != after.template {
            let template = after.template;
            make(&mut now, PlanCommand::SetTemplate { template })?;
        }
        let gone: Vec<StepId> = now
            .steps()
            .iter()
            .filter(|step| after.get(step.id).is_none())
            .map(|step| step.id)
            .collect();
        if !gone.is_empty() {
            make(&mut now, PlanCommand::RemoveSteps { ids: gone })?;
        }
        // Each step put in goes before the first row after it that is
        // there already, in the section it is in, and must come out with
        // the id it has.
        for (index, step) in after.steps().iter().enumerate() {
            if now.get(step.id).is_some() {
                continue;
            }
            let at = Place {
                index: after.steps()[index + 1..]
                    .iter()
                    .find_map(|next| now.position(next.id))
                    .unwrap_or(now.len()),
                section: after.within(index).last().copied(),
            };
            let steps = vec![step.clone()];
            make(&mut now, PlanCommand::InsertSteps { steps, at })?;
            now.get(step.id)?;
        }
        // The rows out of order are carried, one at a time and the last
        // first, each before the row that follows it: every other row
        // keeps its place, the longest run already in order.
        let rows: Vec<usize> = after
            .steps()
            .iter()
            .map(|step| now.position(step.id))
            .collect::<Option<_>>()?;
        let kept = in_order(&rows);
        for index in (0..rows.len()).rev().filter(|index| !kept[*index]) {
            let step = &after.steps()[index];
            let without = |id: StepId| {
                let at = now.position(id)?;
                let from = now.position(step.id)?;
                Some(if from < at { at - 1 } else { at })
            };
            let to = Place {
                index: after
                    .steps()
                    .get(index + 1)
                    .and_then(|next| without(next.id))
                    .unwrap_or(now.len().saturating_sub(1)),
                section: after.within(index).last().copied(),
            };
            let command = match step.is_section() {
                true => PlanCommand::MoveSection {
                    section: step.id,
                    to,
                },
                false => PlanCommand::MoveSteps {
                    ids: vec![step.id],
                    to,
                    how: Carry::Whole,
                },
            };
            make(&mut now, command)?;
        }
        for step in after.steps() {
            if now.get(step.id) != Some(step) {
                let step = Box::new(step.clone());
                make(&mut now, PlanCommand::ReplaceStep { step })?;
            }
        }
        for note in self.notes() {
            match after.note(note.id) {
                None if now.note(note.id).is_some() => {
                    make(&mut now, PlanCommand::RemoveNote { id: note.id })?;
                }
                Some(kept) if now.note(note.id).is_some_and(|at| at.text != kept.text) => {
                    let text = kept.text.clone();
                    make(&mut now, PlanCommand::SetNoteText { id: note.id, text })?;
                }
                _ => {}
            }
        }
        (now == *after).then_some(made)
    }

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
                self.lay_in(rows, at, &[], None)?;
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
                self.lay_in(rows, at, &[(section, last)], None)?;
                Ok(PlanDelta {
                    section: Some(section),
                    created,
                    ..PlanDelta::default()
                })
            }
            PlanCommand::MoveSteps { ids, to, how } => {
                if ids.is_empty() {
                    return Err(PlanCommandError::Empty);
                }
                let carried = self.carry(&ids, to, how)?;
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
                next.lay_in(rows, to, &kept, Some(self))?;
                *self = next;
                Ok(PlanDelta {
                    moved,
                    ..PlanDelta::default()
                })
            }
            PlanCommand::RemoveSteps { ids } => {
                if ids.is_empty() {
                    return Err(PlanCommandError::Empty);
                }
                let mut removed = Vec::new();
                for id in ids {
                    self.remove(id).ok_or(PlanCommandError::NoStep(id))?;
                    removed.push(id);
                }
                Ok(PlanDelta {
                    removed,
                    ..PlanDelta::default()
                })
            }
            PlanCommand::DuplicateSteps { ids } => {
                if let Some(gone) = ids.iter().find(|id| self.get(**id).is_none()) {
                    return Err(PlanCommandError::NoStep(*gone));
                }
                let created = self.duplicate(&ids);
                if created.is_empty() {
                    return Err(PlanCommandError::Empty);
                }
                Ok(PlanDelta {
                    created,
                    ..PlanDelta::default()
                })
            }
            PlanCommand::RenameStep { id, label } => {
                self.change_step(id, |step| step.label = label)
            }
            PlanCommand::SetStepSound { id, sound } => {
                self.change_step(id, |step| step.sound = sound.map(|sound| *sound))
            }
            PlanCommand::ReplaceStep { step } => {
                let id = step.id;
                self.change_step(id, |was| *was = *step)
            }
            PlanCommand::SetTitle { title } => {
                self.title = title;
                Ok(PlanDelta::default())
            }
            PlanCommand::SetStarts { starts } => {
                self.starts = starts;
                Ok(PlanDelta::default())
            }
            PlanCommand::SetTarget { target } => {
                self.target = target;
                Ok(PlanDelta::default())
            }
            PlanCommand::SetTemplate { template } => {
                self.template = template;
                Ok(PlanDelta::default())
            }
            PlanCommand::SetNoteText { id, text } => match self.set_note_text(id, text) {
                true => Ok(PlanDelta::default()),
                false => Err(PlanCommandError::NoNote(id)),
            },
            PlanCommand::RemoveNote { id } => match self.remove_note(id) {
                Some(_) => Ok(PlanDelta::default()),
                None => Err(PlanCommandError::NoNote(id)),
            },
        }
    }

    /// Changes the step `id` where it is with `f`, and settles the plan:
    /// a step whose id `f` changed is refused.
    fn change_step(
        &mut self,
        id: StepId,
        f: impl FnOnce(&mut Step),
    ) -> Result<PlanDelta, PlanCommandError> {
        let step = self.get_mut(id).ok_or(PlanCommandError::NoStep(id))?;
        f(step);
        step.id = id;
        self.settle();
        Ok(PlanDelta {
            changed: vec![id],
            ..PlanDelta::default()
        })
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

/// Which of `rows` stay where they are: the longest run of them already
/// in order, the first such where there are several.
fn in_order(rows: &[usize]) -> Vec<bool> {
    // The longest run ending at each row, and the row before it in it.
    let mut runs: Vec<(usize, Option<usize>)> = Vec::with_capacity(rows.len());
    for (at, row) in rows.iter().enumerate() {
        let best = (0..at)
            .filter(|before| rows[*before] < *row)
            .max_by_key(|before| (runs[*before].0, std::cmp::Reverse(*before)));
        runs.push(match best {
            Some(before) => (runs[before].0 + 1, Some(before)),
            None => (1, None),
        });
    }
    let mut kept = vec![false; rows.len()];
    let mut at = (0..rows.len()).max_by_key(|at| (runs[*at].0, std::cmp::Reverse(*at)));
    while let Some(row) = at {
        kept[row] = true;
        at = runs[row].1;
    }
    kept
}
