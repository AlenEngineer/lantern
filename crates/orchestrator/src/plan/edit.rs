use super::sections::bounds;
use super::{Action, DEEPEST, Over, Plan, Span, SpanId, Step, StepId};

impl Plan {
    /// Copies `ids` (steps; a section with all it holds), putting the
    /// copies right after the last row copied, in the same order and as
    /// far in. A loop or a drawn order wholly among what is copied is
    /// copied with it, onto the copies. A section that ended at the last
    /// row copied ends at its copy, so the copies stay in it. Returns the
    /// copies of `ids`, in the plan's order; empty where none is in the
    /// plan.
    pub fn duplicate(&mut self, ids: &[StepId]) -> Vec<StepId> {
        let mut rows: Vec<usize> = Vec::new();
        for id in ids {
            let Some(at) = self.position(*id) else {
                continue;
            };
            let end = match self.steps[at].is_section() {
                true => self.group_end(at),
                false => at + 1,
            };
            for row in at..end {
                if !rows.contains(&row) {
                    rows.push(row);
                }
            }
        }
        rows.sort_unstable();
        let Some(&anchor) = rows.last() else {
            return Vec::new();
        };
        let anchor_id = self.steps[anchor].id;
        // The copies, with new ids.
        let mut made: Vec<(StepId, StepId)> = Vec::new();
        let mut copies: Vec<Step> = Vec::new();
        for row in &rows {
            let mut step = self.steps[*row].clone();
            let new = StepId(self.next_id);
            self.next_id += 1;
            made.push((step.id, new));
            step.id = new;
            copies.push(step);
        }
        let copy_of = |id: StepId| made.iter().find(|(was, _)| *was == id).map(|(_, new)| *new);
        // A copied section ends at the copy of where it ended.
        for step in &mut copies {
            if let Action::Section {
                last: Some(last), ..
            } = &mut step.action
                && let Some(new) = copy_of(*last)
            {
                *last = new;
            }
        }
        // A section round them that ended at the last row copied ends at
        // its copy now.
        let anchor_copy = copy_of(anchor_id);
        for step in &mut self.steps {
            if let Action::Section { last, .. } = &mut step.action
                && *last == Some(anchor_id)
                && !made.iter().any(|(was, _)| *was == step.id)
            {
                *last = anchor_copy;
            }
        }
        self.steps.splice(anchor + 1..anchor + 1, copies);
        // The loops and drawn orders wholly among them, onto the copies.
        let mut spans: Vec<Span> = Vec::new();
        for span in &self.spans {
            let over = match span.over {
                Over::Steps { first, last } => match (copy_of(first), copy_of(last)) {
                    (Some(first), Some(last)) => Over::Steps { first, last },
                    _ => continue,
                },
                Over::Section(id) => match copy_of(id) {
                    Some(id) => Over::Section(id),
                    None => continue,
                },
            };
            let id = SpanId(self.next_span);
            self.next_span += 1;
            spans.push(Span {
                id,
                over,
                flow: span.flow,
            });
        }
        self.spans.extend(spans);
        self.settle();
        let mut found: Vec<StepId> = ids.iter().filter_map(|id| copy_of(*id)).collect();
        found.sort_by_key(|id| self.position(*id));
        found
    }

    /// Removes a step. A section's own steps stay, in the section before
    /// it where that one ran on to its heading, and otherwise in what
    /// was around it; the sections it held move out one level, to where
    /// it was. A span attached to it is gone. A span drawn from or to it
    /// is drawn to the nearest of its steps that stays, and left with one,
    /// is a loop or a join no more, as when that step is carried out. A
    /// drawn order keeps its draw: ending one is refused, as carrying a
    /// step out of one is (#392).
    pub fn remove(&mut self, id: StepId) -> Option<Step> {
        let ends: Vec<SpanId> = self
            .spans
            .iter()
            .filter(|span| {
                matches!(span.over, Over::Steps { first, last } if first == id || last == id)
            })
            .map(|span| span.id)
            .collect();
        self.let_go(&[id]);
        self.end_before(&[id]);
        let index = self.position(id)?;
        let Some(depth) = self.steps[index].depth() else {
            let step = self.steps.remove(index);
            for span in ends {
                self.left_with(span, 0);
            }
            self.settle();
            return Some(step);
        };
        let bounds = bounds(&self.steps);
        let end = bounds[index].end;
        let mut lasts = self.lasts();
        // The section before it at its level, that ran on to its heading,
        // takes its own steps up to the first section in it.
        let before = (0..index).rev().find(|&at| {
            self.steps[at].depth() == Some(depth) && bounds[at].end == index && !bounds[at].shut
        });
        let own = self.steps[index + 1..end]
            .iter()
            .take_while(|step| !step.is_section())
            .last()
            .map(|step| step.id);
        if let Some((before, own)) = before.zip(own) {
            let before = self.steps[before].id;
            for (section, last) in &mut lasts {
                if *section == before {
                    *last = own;
                }
            }
        }
        Some(self.unhead(index, lasts))
    }

    /// Takes the heading at `index` out, every other section holding
    /// what `lasts` says, or what it held where that can't be. What
    /// ended at the heading ends at the row before it.
    pub(super) fn unhead(&mut self, index: usize, mut lasts: Vec<(StepId, StepId)>) -> Step {
        let id = self.steps[index].id;
        lasts.retain(|(section, _)| *section != id);
        if let Some(before) = index.checked_sub(1).map(|at| self.steps[at].id) {
            for (_, last) in &mut lasts {
                if *last == id {
                    *last = before;
                }
            }
        }
        let step = self.steps.remove(index);
        if self.shape(&lasts).is_err() {
            self.settle();
        }
        step
    }

    /// Moves a step to `index` in the plan without it (clamped to the
    /// end). Returns whether it exists.
    pub fn move_to(&mut self, id: StepId, index: usize) -> bool {
        self.move_steps(&[id], index)
    }

    /// What moving `id` takes along: the step alone, or a section with
    /// everything it holds, sections in it too. Empty if there's no such
    /// step.
    pub fn carried(&self, id: StepId) -> Vec<StepId> {
        let Some(at) = self.position(id) else {
            return Vec::new();
        };
        self.steps[at..self.group_end(at)]
            .iter()
            .map(|step| step.id)
            .collect()
    }

    /// Moves the steps `ids`, in their plan order, to `index` in the plan
    /// without them (clamped to the end). Returns whether any exist.
    ///
    /// A span is over what is between its two steps, so a step moved in
    /// between them is in it, and one moved out is not. A span whose
    /// steps all move goes with them.
    pub fn move_steps(&mut self, ids: &[StepId], index: usize) -> bool {
        let moved = self.place(ids, index);
        self.settle();
        moved
    }

    /// Moves the section `ids` begins with, and all it holds, to `index`
    /// in the plan without them, with the section at `depth`: the
    /// sections it holds go in or out as far as it does. Then every
    /// section and span is kept where it can be, as after any move.
    /// Returns whether any of `ids` exist.
    pub fn move_group(&mut self, ids: &[StepId], index: usize, depth: u8) -> bool {
        let own = ids
            .first()
            .and_then(|id| self.get(*id))
            .and_then(Step::depth);
        if let Some(own) = own {
            for step in self.steps.iter_mut().filter(|step| ids.contains(&step.id)) {
                if let Action::Section { depth: at, .. } = &mut step.action {
                    // In by as much as the first goes in, or out.
                    *at = (i16::from(*at) + i16::from(depth) - i16::from(own))
                        .clamp(0, i16::from(DEEPEST)) as u8;
                }
            }
        }
        let moved = self.place(ids, index);
        self.settle();
        moved
    }

    /// Puts `ids`, in their plan order, at `index` in the plan without
    /// them. Sections are left at whatever depth they have. Put where
    /// they already are, nothing changes.
    fn place(&mut self, ids: &[StepId], index: usize) -> bool {
        let before: Vec<StepId> = self.steps.iter().map(|step| step.id).collect();
        let (moving, mut after): (Vec<StepId>, Vec<StepId>) =
            before.iter().partition(|id| ids.contains(*id));
        let at = index.min(after.len());
        after.splice(at..at, moving.iter().copied());
        if after == before {
            return !moving.is_empty();
        }
        self.let_go(ids);
        self.end_before(ids);
        let (moving, mut rest): (Vec<Step>, Vec<Step>) = std::mem::take(&mut self.steps)
            .into_iter()
            .partition(|step| ids.contains(&step.id));
        rest.splice(at..at, moving);
        self.steps = rest;
        true
    }
}
