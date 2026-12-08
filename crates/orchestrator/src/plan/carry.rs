use super::sections::bounds;
use super::{Action, Carried, Carry, CarryError, Over, Place, Plan, SpanId, Step, StepId};

impl Plan {
    /// The sections that end at `index` in this plan, innermost first,
    /// and the one around `index` that runs on past it.
    fn ending_at(&self, index: usize) -> (Vec<StepId>, Option<StepId>) {
        let index = index.min(self.steps.len());
        let bounds = bounds(&self.steps);
        let ending = (0..index)
            .rev()
            .filter(|&at| self.steps[at].is_section() && bounds[at].end == index)
            .map(|at| self.steps[at].id)
            .collect();
        let around = self.holder_in(&bounds, index).map(|at| self.steps[at].id);
        (ending, around)
    }

    /// The plan with the rows `ids` taken out: sections that ended at
    /// one end at the row before it that stays, and spans drawn from or
    /// to one are drawn to the nearest that stays. Nothing is settled.
    pub(super) fn without(&self, ids: &[StepId]) -> (Plan, Vec<Step>) {
        let mut rest = self.clone();
        rest.let_go(ids);
        rest.end_before(ids);
        let (taken, kept) = std::mem::take(&mut rest.steps)
            .into_iter()
            .partition(|step| ids.contains(&step.id));
        rest.steps = kept;
        (rest, taken)
    }

    /// The sections steps carried to `index` among the rows that stay
    /// (without `steps`) can land in, innermost first, for a
    /// [`Place`]: each section that ends there, landing at its end, and
    /// last the section around `index`, or `None` at the plan's own
    /// level.
    pub fn landings(&self, steps: &[StepId], index: usize) -> Vec<Option<StepId>> {
        let (rest, _) = self.without(steps);
        let (ending, around) = rest.ending_at(index);
        ending.into_iter().map(Some).chain([around]).collect()
    }

    /// Puts `rows` in at `to` in this plan, which they are not in: in
    /// the section it names, and in every section around that one that
    /// would otherwise end where they go in. A section among them holds
    /// up to the row `kept` gives it, and nothing where it gives none.
    pub(super) fn lay_in(
        &mut self,
        rows: Vec<Step>,
        to: Place,
        kept: &[(StepId, StepId)],
    ) -> Result<(), CarryError> {
        let index = to.index.min(self.steps.len());
        let (ending, around) = self.ending_at(index);
        let grows = match ending.iter().position(|id| Some(*id) == to.section) {
            Some(from) => &ending[from..],
            None if around == to.section => &[],
            None => return Err(CarryError::Nowhere),
        };
        let Some(last) = rows.last().map(|step| step.id) else {
            return Ok(());
        };
        let mut lasts = self.lasts();
        for (section, end) in &mut lasts {
            if grows.contains(section) {
                *end = last;
            }
        }
        lasts.extend(rows.iter().filter(|step| step.is_section()).map(|step| {
            let last = kept
                .iter()
                .find(|(section, _)| *section == step.id)
                .map_or(step.id, |(_, last)| *last);
            (step.id, last)
        }));
        self.steps.splice(index..index, rows);
        self.shape(&lasts).map_err(|_| CarryError::Nowhere)
    }

    /// Puts a new step in at `to`, in the section it names: see
    /// [`Place`]. A new section put in so holds nothing. Returns its id,
    /// or with nothing changed, [`CarryError::Nowhere`] where that
    /// section can't be landed in there.
    pub fn insert_at(
        &mut self,
        to: Place,
        label: impl Into<String>,
        action: Action,
    ) -> Result<StepId, CarryError> {
        let mut next = self.clone();
        let step = next.new_step(label, action);
        let id = step.id;
        next.lay_in(vec![step], to, &[])?;
        *self = next;
        Ok(id)
    }

    /// The steps the span `id` is over now, in the plan's order: what
    /// carrying it along its line takes. Carrying just these never
    /// crosses it. Empty if there is no such span.
    pub fn span_steps(&self, id: SpanId) -> Vec<StepId> {
        let Some((first, last)) = self.span_range(id) else {
            return Vec::new();
        };
        self.steps[first..=last]
            .iter()
            .filter(|step| !step.is_section())
            .map(|step| step.id)
            .collect()
    }

    /// What [`carry`] would do, with the plan left as it is.
    ///
    /// [`carry`]: Plan::carry
    pub fn would_carry(
        &self,
        steps: &[StepId],
        to: Place,
        how: Carry,
    ) -> Result<Carried, CarryError> {
        self.clone().carry(steps, to, how)
    }

    /// Carries the steps `steps`, a selection that need not be together,
    /// to `to`: they land together there, in the plan's order. A
    /// selection that names a section's heading is refused: a section
    /// with all it holds is moved by [`move_group`], which keeps to no
    /// span's rules, and `carry` is for the steps themselves.
    ///
    /// A loop, a drawn order or a join is crossed when some of its steps
    /// are carried and others are not, unless the carried ones land
    /// inside it again: moving about inside a loop crosses nothing. One
    /// attached to a section is crossed too when all its steps leave
    /// the section. One drawn from step to step wholly among the carried
    /// steps goes with them. Steps that land inside a span are in it:
    /// between two joined steps, they are joined too. By `how`:
    ///
    /// - [`Carry::Whole`]: refused if any is crossed, naming them all.
    /// - [`Carry::CutLoose`]: the steps leave each one crossed, which
    ///   keeps its other steps, and is a loop or a join no more with one
    ///   step left, nor a drawn order with two.
    /// - [`Carry::Stripped`]: as `CutLoose`, and those wholly among them
    ///   are taken away: each step comes once, and waits for the
    ///   operator unless it lands inside a join.
    ///
    /// [`move_group`]: Plan::move_group
    pub fn carry(
        &mut self,
        steps: &[StepId],
        to: Place,
        how: Carry,
    ) -> Result<Carried, CarryError> {
        if steps.is_empty() {
            return Err(CarryError::Missing);
        }
        for id in steps {
            let step = self.get(*id).ok_or(CarryError::Missing)?;
            if step.is_section() {
                return Err(CarryError::Heading(*id));
            }
        }
        let carried: Vec<StepId> = self
            .steps
            .iter()
            .map(|step| step.id)
            .filter(|id| steps.contains(id))
            .collect();
        let (mut next, rows) = self.without(&carried);
        next.lay_in(rows, to, &[])?;
        // Each span's carried steps, and whether it is crossed.
        let mut crossed = Vec::new();
        let mut among = Vec::new();
        for span in &self.spans {
            let held = self.span_steps(span.id);
            let moving: Vec<StepId> = held
                .iter()
                .copied()
                .filter(|id| carried.contains(id))
                .collect();
            if moving.is_empty() {
                continue;
            }
            let ranged = matches!(span.over, Over::Steps { .. });
            if ranged && moving.len() == held.len() {
                among.push(span.id);
                continue;
            }
            // Carried to beside its other steps, an end of it stays an
            // end: from the same first to the same last it holds what it
            // did, and nothing else, so it stays as it was.
            if let Over::Steps { first, last } = span.over
                && next.holds_the_same(first, last, &held)
            {
                match next.spans.iter_mut().find(|kept| kept.id == span.id) {
                    Some(kept) => *kept = *span,
                    // Left with one step as it was lifted, it went.
                    None => next.spans.push(*span),
                }
                continue;
            }
            let after = next.span_steps(span.id);
            if !moving.iter().all(|id| after.contains(id)) {
                crossed.push(span.id);
            }
        }
        if how == Carry::Whole && !crossed.is_empty() {
            return Err(CarryError::Crosses(crossed));
        }
        for id in &crossed {
            next.too_few(*id);
        }
        if how == Carry::Stripped {
            for id in &among {
                next.remove_span(*id);
            }
        }
        next.settle();
        let gone = self
            .spans
            .iter()
            .map(|span| span.id)
            .filter(|id| next.span(*id).is_none())
            .collect();
        *self = next;
        Ok(Carried {
            steps: carried,
            left: crossed,
            gone,
        })
    }
}
