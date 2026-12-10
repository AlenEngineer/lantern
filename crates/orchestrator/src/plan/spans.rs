use super::{
    Action, Drawn, Ending, Flow, FlowOf, Looped, Over, Plan, Repeat, Span, SpanError, SpanId, Step,
    StepId,
};

/// Where a span is: its first and last step, or `None` over no steps.
pub(super) type Reach = Option<(usize, usize)>;

/// Whether two spans each hold a part of the other and not all of it.
pub(super) fn half_over(a: Reach, b: Reach) -> bool {
    let (Some((a, b)), Some((c, d))) = (a, b) else {
        return false;
    };
    let apart = b < c || d < a;
    let within = (a <= c && d <= b) || (c <= a && b <= d);
    !apart && !within
}

/// What drawing a loop does to a flow: twice, unless it comes again
/// already.
pub(super) fn come_again(flow: &mut Flow) {
    if flow.repeat == Repeat::Once {
        flow.repeat = Repeat::Times(2);
    }
}

impl Plan {
    /// Whether the step at `index` goes on by itself when done, without
    /// the operator, to whatever comes after it: a video when it ends,
    /// anything else after its length. It does where a join over steps
    /// holds it and the step after it, where a section it is in has its
    /// steps join, and where the plan's own flow does.
    pub fn goes_on(&self, index: usize) -> bool {
        self.flow.joined || self.spans.iter().any(|span| self.joins_on(span, index))
    }

    /// The spans that have the step at `index` go on by itself, as
    /// [`goes_on`] reads them: none where only the plan's flow does.
    ///
    /// [`goes_on`]: Plan::goes_on
    pub fn joins_of(&self, index: usize) -> Vec<SpanId> {
        self.spans
            .iter()
            .filter(|span| self.joins_on(span, index))
            .map(|span| span.id)
            .collect()
    }

    /// Whether the span `span` has the step at `index` go on by itself:
    /// a join over steps that holds it and the step after it, or one
    /// attached to a section that holds it.
    fn joins_on(&self, span: &Span, index: usize) -> bool {
        let Some((first, last)) = self.reach_of(span).filter(|_| span.flow.joined) else {
            return false;
        };
        match span.over {
            Over::Section(_) => (first..=last).contains(&index),
            Over::Steps { .. } => {
                first <= index && self.next_step(index).is_some_and(|next| next <= last)
            }
        }
    }

    /// The steps the span `id` is over, as a plan of its own, with the
    /// span's flow as the plan's: for telling how long once round it
    /// takes. The spans wholly in it come along. A section it holds only
    /// the start of has no time of its own there: its time is for all of
    /// it. `None` if there is no such span, or it is over no steps.
    pub fn span_part(&self, id: SpanId) -> Option<Plan> {
        let flow = self.span(id)?.flow;
        let (first, last) = self.span_range(id)?;
        let mut part = self.clone();
        part.flow = flow;
        part.spans.retain(|other| other.id != id);
        part.steps = self.steps[first..=last].to_vec();
        for (at, step) in part.steps.iter_mut().enumerate() {
            if let Action::Section { budget, .. } = &mut step.action
                && self.group_end(first + at) > last + 1
            {
                *budget = None;
            }
        }
        part.settle();
        Some(part)
    }

    /// Where `over` is in the plan now: its first and last step. `None`
    /// for a section that holds no step yet. An error if what it names
    /// is gone, or is not what it should be.
    pub(super) fn reach(&self, over: Over) -> Result<Reach, SpanError> {
        let step = |at: &usize| !self.steps[*at].is_section();
        match over {
            Over::Steps { first, last } => {
                let first = self.position(first).ok_or(SpanError::Missing)?;
                let last = self.position(last).ok_or(SpanError::Missing)?;
                if first > last || !step(&first) || !step(&last) {
                    return Err(SpanError::Missing);
                }
                Ok(Some((first, last)))
            }
            Over::Section(id) => {
                let at = self.position(id).ok_or(SpanError::Missing)?;
                if step(&at) {
                    return Err(SpanError::Missing);
                }
                let mut held = at + 1..self.group_end(at);
                Ok(held.clone().find(step).zip(held.rfind(step)))
            }
        }
    }

    /// Where the span `span` of this plan is now: `None` over no steps,
    /// or where what it names is gone.
    pub(super) fn reach_of(&self, span: &Span) -> Reach {
        self.reach(span.over).ok().flatten()
    }

    /// Whether a section's heading or a section's end is among the rows
    /// from one step to another: they are not all in one section.
    pub(super) fn heading_among(&self, (first, last): (usize, usize)) -> bool {
        self.steps[first..=last].iter().any(Step::is_section)
            || self.within(first) != self.within(last)
    }

    /// Whether a span over `over` that moves as `flow` says can be in
    /// the plan, beside every span there but `but`. A join alone may lie
    /// across anything.
    fn fits(&self, over: Over, flow: Flow, but: Option<SpanId>) -> Result<(), SpanError> {
        let reach = self.reach(over)?;
        if flow.shuffle && reach.is_some_and(|reach| self.heading_among(reach)) {
            return Err(SpanError::AcrossHeading);
        }
        if !flow.shapes() {
            return Ok(());
        }
        let others = self
            .spans
            .iter()
            .filter(|span| Some(span.id) != but && span.flow.shapes());
        for other in others {
            if half_over(reach, self.reach_of(other)) {
                return Err(SpanError::HalfOver(other.id));
            }
        }
        Ok(())
    }

    /// Every loop and drawn order laid over the steps.
    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// A span by id.
    pub fn span(&self, id: SpanId) -> Option<&Span> {
        self.spans.iter().find(|span| span.id == id)
    }

    /// The span attached to the section `section`, if what it holds
    /// comes again or in a drawn order.
    pub fn section_span(&self, section: StepId) -> Option<&Span> {
        self.spans
            .iter()
            .find(|span| span.over == Over::Section(section))
    }

    /// Where the span `id` is now: its first and its last step. `None`
    /// if there is no such span, or it is attached to a section that
    /// holds no step yet.
    pub fn span_range(&self, id: SpanId) -> Option<(usize, usize)> {
        self.reach_of(self.span(id)?)
    }

    /// Every span that is over some steps, with its first and its last
    /// step, outermost first: one that holds another comes before it,
    /// and otherwise they are in the plan's order.
    pub fn span_ranges(&self) -> Vec<(SpanId, usize, usize)> {
        let mut found: Vec<(Span, usize, usize)> = self
            .spans
            .iter()
            .filter_map(|span| {
                let (first, last) = self.reach_of(span)?;
                Some((*span, first, last))
            })
            .collect();
        // Over the very same steps, a section's is outside one drawn
        // from step to step, and an outer section's outside an inner's.
        found.sort_by_key(|(span, first, last)| {
            let heading = match span.over {
                Over::Section(id) => self.position(id),
                Over::Steps { .. } => None,
            };
            (
                *first,
                std::cmp::Reverse(*last),
                heading.unwrap_or(usize::MAX),
                span.id,
            )
        });
        found
            .into_iter()
            .map(|(span, first, last)| (span.id, first, last))
            .collect()
    }

    /// Every span that is over some steps, with its first and its last
    /// step as they are now, outermost first as [`span_ranges`] has
    /// them. A span attached to a section that holds no step yet is left
    /// out.
    ///
    /// [`span_ranges`]: Plan::span_ranges
    pub fn laid_spans(&self) -> Vec<(Span, usize, usize)> {
        self.span_ranges()
            .into_iter()
            .filter_map(|(id, first, last)| Some((*self.span(id)?, first, last)))
            .collect()
    }

    /// The step the plan goes to after the row at `index` when nothing
    /// comes again: the next one that isn't a section's heading, across
    /// any headings. `None` after the last step.
    pub fn next_step(&self, index: usize) -> Option<usize> {
        let from = index.saturating_add(1);
        (from..self.steps.len()).find(|&at| !self.steps[at].is_section())
    }

    /// What [`loop_over`] would say, with the plan left as it is: the
    /// span it would make or change, or why it can't.
    ///
    /// [`loop_over`]: Plan::loop_over
    pub fn would_loop_over(&self, a: StepId, b: StepId) -> Result<SpanId, SpanError> {
        self.clone().loop_over(a, b)
    }

    /// What [`shuffle_over`] would say, with the plan left as it is.
    ///
    /// [`shuffle_over`]: Plan::shuffle_over
    pub fn would_shuffle_over(&self, a: StepId, b: StepId) -> Result<SpanId, SpanError> {
        self.clone().shuffle_over(a, b)
    }

    /// What [`loop_section`] would say, with the plan left as it is.
    ///
    /// [`loop_section`]: Plan::loop_section
    pub fn would_loop_section(&self, section: StepId) -> Result<SpanId, SpanError> {
        self.clone().loop_section(section)
    }

    /// The spans the row at `index` is in, outermost first.
    pub fn spans_at(&self, index: usize) -> Vec<SpanId> {
        self.span_ranges()
            .into_iter()
            .filter(|(_, first, last)| (*first..=*last).contains(&index))
            .map(|(id, ..)| id)
            .collect()
    }

    /// Draws a loop round the steps from `a` to `b`, whichever comes
    /// first: they come twice, until that is changed. It may cross a
    /// section's heading: it is over the steps, not the sections. If a
    /// span is over just these steps already, it is that one that comes
    /// again. Returns the span.
    ///
    /// The limits every span keeps to: a loop goes round two steps or
    /// more and a drawn order three, unless it is attached to a section
    /// (a step removed from a drawn order, or moved out of it other than
    /// by carrying, may leave it fewer, #392);
    /// a drawn order has no heading among its steps; and two spans are
    /// apart, or one is wholly in the other.
    pub fn loop_over(&mut self, a: StepId, b: StepId) -> Result<SpanId, SpanError> {
        self.lay(Over::Steps { first: a, last: b }, 2, come_again)
    }

    /// Has the steps from `a` to `b` come in an order drawn afresh each
    /// time, as [`loop_over`] has them come again. They are in one
    /// section, or all at the plan's own level.
    ///
    /// [`loop_over`]: Plan::loop_over
    pub fn shuffle_over(&mut self, a: StepId, b: StepId) -> Result<SpanId, SpanError> {
        self.lay(Over::Steps { first: a, last: b }, 3, |flow| {
            flow.shuffle = true;
        })
    }

    /// What [`loop_by_hand`] would do, with the plan left as it is.
    ///
    /// [`loop_by_hand`]: Plan::loop_by_hand
    pub fn would_loop_by_hand(&self, a: StepId, b: StepId) -> Result<Looped, SpanError> {
        self.clone().loop_by_hand(a, b)
    }

    /// Draws a loop round the steps from `a` to `b` as a hand does it
    /// along the plan. Where [`loop_over`] would refuse it for taking in
    /// a part of another loop drawn from step to step, the two become
    /// one loop round all of their steps, coming as often as the one
    /// that was there. A loop wholly inside another, or round it, is a
    /// loop of its own, as before.
    ///
    /// [`loop_over`]: Plan::loop_over
    pub fn loop_by_hand(&mut self, a: StepId, b: StepId) -> Result<Looped, SpanError> {
        let met = match self.would_loop_over(a, b) {
            Ok(_) => return self.loop_over(a, b).map(Looped::Made),
            Err(SpanError::HalfOver(met)) => met,
            Err(why) => return Err(why),
        };
        let other = *self.span(met).ok_or(SpanError::Missing)?;
        let ranged = matches!(other.over, Over::Steps { .. });
        let Some((from, to)) = self
            .reach(other.over)?
            .filter(|_| ranged && !other.is_drawn())
        else {
            return Err(SpanError::HalfOver(met));
        };
        let (a, b) = (
            self.position(a).ok_or(SpanError::Missing)?,
            self.position(b).ok_or(SpanError::Missing)?,
        );
        let (first, last) = (from.min(a).min(b), to.max(a).max(b));
        let mut next = self.clone();
        next.remove_span(met);
        let (first, last) = (next.steps[first].id, next.steps[last].id);
        let grown = next.loop_over(first, last)?;
        next.set_flow(grown, other.flow)?;
        *self = next;
        Ok(Looped::Grown(grown))
    }

    /// What [`rub_loop`] would do, with the plan left as it is.
    ///
    /// [`rub_loop`]: Plan::rub_loop
    pub fn would_rub_loop(&self, id: SpanId, a: StepId, b: StepId) -> Result<(), SpanError> {
        self.clone().rub_loop(id, a, b)
    }

    /// Rubs the steps from `a` to `b` out of the loop `id`, one drawn
    /// from step to step: what is left of it either side still comes
    /// again, as often, where two steps or more are left there. A drawn
    /// order the span has as well is left as it was.
    pub fn rub_loop(&mut self, id: SpanId, a: StepId, b: StepId) -> Result<(), SpanError> {
        let span = *self.span(id).ok_or(SpanError::Missing)?;
        let ranged = matches!(span.over, Over::Steps { .. });
        let Some((from, to)) = self.reach(span.over)?.filter(|_| ranged && span.is_loop()) else {
            return Err(SpanError::Missing);
        };
        let (a, b) = (
            self.position(a).ok_or(SpanError::Missing)?,
            self.position(b).ok_or(SpanError::Missing)?,
        );
        let (first, last) = (a.min(b).max(from), a.max(b).min(to));
        if first > last {
            return Err(SpanError::Missing);
        }
        let mut next = self.clone();
        next.unloop(id);
        let steps = |plan: &Plan, of: std::ops::Range<usize>| -> Vec<StepId> {
            of.filter(|at| !plan.steps[*at].is_section())
                .map(|at| plan.steps[at].id)
                .collect()
        };
        for left in [steps(&next, from..first), steps(&next, last + 1..to + 1)] {
            if let (Some(from), Some(to), true) = (left.first(), left.last(), left.len() >= 2) {
                let again = next.loop_over(*from, *to)?;
                let mut flow = next.flow_of(again).unwrap_or_default();
                flow.repeat = span.flow.repeat;
                flow.ends = span.flow.ends;
                next.set_flow(again, flow)?;
            }
        }
        *self = next;
        Ok(())
    }

    /// What [`draw_over`] would do, with the plan left as it is.
    ///
    /// [`draw_over`]: Plan::draw_over
    pub fn would_draw_over(&self, a: StepId, b: StepId) -> Result<Drawn, SpanError> {
        self.clone().draw_over(a, b)
    }

    /// Draws an order over the steps from `a` to `b` as a hand does it
    /// along the plan, which may meet orders drawn there already (those
    /// from one step to another; one attached to a section is left to
    /// [`shuffle_over`]'s rules):
    ///
    /// - wholly inside one, it rubs that part of it out: what is left
    ///   either side stays in a drawn order where three steps or more
    ///   are left, and what came again still does;
    /// - sharing a step with one or more, without being inside one, it
    ///   and they become one order over all of their steps;
    /// - otherwise it is an order of its own, as [`shuffle_over`] makes
    ///   one: two that only touch stay two, each drawn by itself.
    ///
    /// Nothing is changed where the result can't be (see [`loop_over`]).
    ///
    /// [`shuffle_over`]: Plan::shuffle_over
    /// [`loop_over`]: Plan::loop_over
    pub fn draw_over(&mut self, a: StepId, b: StepId) -> Result<Drawn, SpanError> {
        let (a, b) = (
            self.position(a).ok_or(SpanError::Missing)?,
            self.position(b).ok_or(SpanError::Missing)?,
        );
        let step = |plan: &Plan, at: &usize| !plan.steps[*at].is_section();
        let (first, last) = (a.min(b)..=a.max(b))
            .find(|at| step(self, at))
            .zip((a.min(b)..=a.max(b)).rfind(|at| step(self, at)))
            .ok_or(SpanError::TooFew)?;
        // The orders drawn from step to step that share a step with it.
        let met: Vec<(SpanId, usize, usize)> = self
            .spans
            .iter()
            .filter(|span| span.flow.shuffle && matches!(span.over, Over::Steps { .. }))
            .filter_map(|span| {
                let (from, to) = self.reach_of(span)?;
                (from <= last && first <= to).then_some((span.id, from, to))
            })
            .collect();
        let id_at = |plan: &Plan, at: usize| plan.steps[at].id;
        let mut next = self.clone();
        let done = match met
            .iter()
            .find(|(_, from, to)| *from <= first && last <= *to)
        {
            // Inside one: that part of it is rubbed out.
            Some(&(inside, from, to)) => {
                next.unshuffle(inside);
                let steps = |plan: &Plan, of: std::ops::Range<usize>| {
                    of.filter(|at| step(plan, at)).collect::<Vec<usize>>()
                };
                for left in [steps(&next, from..first), steps(&next, last + 1..to + 1)] {
                    if let (Some(from), Some(to), true) =
                        (left.first(), left.last(), left.len() >= 3)
                    {
                        let (from, to) = (id_at(&next, *from), id_at(&next, *to));
                        next.shuffle_over(from, to)?;
                    }
                }
                Drawn::Rubbed
            }
            None if met.is_empty() => {
                let (first, last) = (id_at(&next, first), id_at(&next, last));
                Drawn::Made(next.shuffle_over(first, last)?)
            }
            // Meeting some: one order over all of them.
            None => {
                let first = met
                    .iter()
                    .map(|(_, from, _)| *from)
                    .min()
                    .unwrap_or(first)
                    .min(first);
                let last = met
                    .iter()
                    .map(|(_, _, to)| *to)
                    .max()
                    .unwrap_or(last)
                    .max(last);
                for (id, ..) in &met {
                    next.unshuffle(*id);
                }
                let (first, last) = (id_at(&next, first), id_at(&next, last));
                Drawn::Grown(next.shuffle_over(first, last)?)
            }
        };
        *self = next;
        Ok(done)
    }

    /// Has all the section `section` holds come again: twice, until that
    /// is changed. A step put into the section later is in the loop.
    /// Returns the span attached to the section.
    pub fn loop_section(&mut self, section: StepId) -> Result<SpanId, SpanError> {
        self.lay(Over::Section(section), 0, come_again)
    }

    /// Has all the section `section` holds come in an order drawn afresh
    /// each time. Not a section that holds sections with steps before
    /// them: a drawn order has no heading among its steps.
    pub fn shuffle_section(&mut self, section: StepId) -> Result<SpanId, SpanError> {
        self.lay(Over::Section(section), 0, |flow| flow.shuffle = true)
    }

    /// The span over `over`, made if there is none, with its flow
    /// changed by `set`. A span over the very same steps is the one
    /// changed, and it is attached to the section when a section is what
    /// was asked for; a join over steps is left as it is, beside it. An
    /// error with fewer than `least` steps from one step to another, or
    /// where [`fits`] says it can't be.
    ///
    /// [`fits`]: Plan::fits
    fn lay(
        &mut self,
        over: Over,
        least: usize,
        set: impl FnOnce(&mut Flow),
    ) -> Result<SpanId, SpanError> {
        // From the first step among them to the last, in the plan's
        // order: neither end is a heading.
        let over = match over {
            Over::Steps { first, last } => {
                let a = self.position(first).ok_or(SpanError::Missing)?;
                let b = self.position(last).ok_or(SpanError::Missing)?;
                let mut steps = self.steps[a.min(b)..=a.max(b)]
                    .iter()
                    .filter(|step| !step.is_section());
                let first = steps.next().ok_or(SpanError::TooFew)?;
                if steps.clone().count() + 1 < least {
                    return Err(SpanError::TooFew);
                }
                Over::Steps {
                    first: first.id,
                    last: steps.next_back().unwrap_or(first).id,
                }
            }
            Over::Section(_) => over,
        };
        let reach = self.reach(over)?;
        let ranged = matches!(over, Over::Steps { .. });
        let others = || self.spans.iter().filter(|span| !span.is_bare_join());
        let same = others()
            .find(|span| span.over == over)
            .or_else(|| {
                others().find(|span| {
                    (ranged || matches!(span.over, Over::Steps { .. }))
                        && reach.is_some()
                        && self.reach_of(span) == reach
                })
            })
            .and_then(|span| self.spans.iter().position(|other| other.id == span.id));
        let mut flow = same.map(|at| self.spans[at].flow).unwrap_or_default();
        set(&mut flow);
        self.fits(over, flow, same.map(|at| self.spans[at].id))?;
        let id = match same {
            Some(at) => {
                let span = &mut self.spans[at];
                span.flow = flow;
                if !ranged {
                    span.over = over;
                }
                span.id
            }
            None => {
                let id = SpanId(self.next_span);
                self.next_span += 1;
                self.spans.push(Span { id, over, flow });
                id
            }
        };
        self.settle();
        Ok(id)
    }

    /// How `of` moves: the plan, a step by itself, or a span. A
    /// section's heading says how the span attached to the section does,
    /// which with no such span is once, in the plan's order, waiting. A
    /// step by itself is joined where it goes on into the next
    /// ([`goes_on`]). `None` if there is no such step or span.
    ///
    /// [`goes_on`]: Plan::goes_on
    pub fn flow_of(&self, of: impl Into<FlowOf>) -> Option<Flow> {
        match of.into() {
            FlowOf::Plan => Some(self.flow),
            FlowOf::Span(id) => self.span(id).map(|span| span.flow),
            FlowOf::Step(id) => {
                let at = self.position(id)?;
                let step = &self.steps[at];
                Some(match step.is_section() {
                    true => self
                        .section_span(id)
                        .map(|span| span.flow)
                        .unwrap_or_default(),
                    false => Flow {
                        joined: self.goes_on(at),
                        ..step.flow
                    },
                })
            }
        }
    }

    /// Has `of` move as `flow` says: the plan, a step by itself, or a
    /// span. For a section's heading it is the span attached to the
    /// section, made if there is none. A span that would come once, in
    /// the plan's order and waiting, is taken away. A step by itself is
    /// joined to the step after it, or parted from it, as [`join_on`]
    /// does. An error where a span can't be so (see [`loop_over`]), or a
    /// step can't be joined, with nothing changed.
    ///
    /// [`loop_over`]: Plan::loop_over
    /// [`join_on`]: Plan::join_on
    pub fn set_flow(&mut self, of: impl Into<FlowOf>, flow: Flow) -> Result<(), SpanError> {
        let (over, id) = match of.into() {
            FlowOf::Plan => {
                self.flow = flow;
                return Ok(());
            }
            FlowOf::Span(id) => (self.span(id).ok_or(SpanError::Missing)?.over, Some(id)),
            FlowOf::Step(id) => {
                let at = self.position(id).ok_or(SpanError::Missing)?;
                if !self.steps[at].is_section() {
                    let mut next = self.clone();
                    next.steps[at].flow = Flow {
                        joined: false,
                        ..flow
                    };
                    next.join_on(id, flow.joined)?;
                    *self = next;
                    return Ok(());
                }
                let span = self.section_span(id).map(|span| span.id);
                (Over::Section(id), span)
            }
        };
        let was = id.and_then(|id| self.span(id)).map(|span| span.flow);
        // A drawn order newly asked for needs its three steps.
        if flow.shuffle
            && !was.is_some_and(|was| was.shuffle)
            && matches!(over, Over::Steps { .. })
            && self.reach(over)?.is_some_and(|(first, last)| {
                let steps = self.steps[first..=last].iter();
                steps.filter(|step| !step.is_section()).count() < 3
            })
        {
            return Err(SpanError::TooFew);
        }
        self.fits(over, flow, id)?;
        match id.and_then(|id| self.spans.iter_mut().find(|span| span.id == id)) {
            Some(span) => span.flow = flow,
            None => {
                self.spans.push(Span {
                    id: SpanId(self.next_span),
                    over,
                    flow,
                });
                self.next_span += 1;
            }
        }
        self.settle();
        Ok(())
    }

    /// Joins the steps from `a` to `b`, whichever comes first: each goes
    /// on by itself into the next, and the last as it did. A join may
    /// cross a section's heading, and lie across any loop or drawn
    /// order; one over steps that it shares a step with becomes one with
    /// it. An error for fewer than two steps.
    pub fn join_over(&mut self, a: StepId, b: StepId) -> Result<(), SpanError> {
        let a = self.position(a).ok_or(SpanError::Missing)?;
        let b = self.position(b).ok_or(SpanError::Missing)?;
        let step = |at: &usize| !self.steps[*at].is_section();
        let mut steps = (a.min(b)..=a.max(b)).filter(step);
        let first = steps.next().ok_or(SpanError::TooFew)?;
        let last = steps.next_back().ok_or(SpanError::TooFew)?;
        self.lay_join(first, last);
        self.settle();
        Ok(())
    }

    /// Has the step `id` go on by itself into the step after it (`on`),
    /// joined to it, or wait for the operator: then every join that has
    /// it go on is parted there. A join over steps is cut in two; a
    /// section's, or the plan's, gives way to joins over steps, so every
    /// other step goes on as it did, but for the plan's last, which has
    /// no step after it to be joined to. An error where there is no such
    /// step, or nothing after it to join it to, with nothing changed.
    pub fn join_on(&mut self, id: StepId, on: bool) -> Result<(), SpanError> {
        let at = self
            .position(id)
            .filter(|at| !self.steps[*at].is_section())
            .ok_or(SpanError::Missing)?;
        if self.goes_on(at) == on {
            return Ok(());
        }
        if on {
            let next = self.next_step(at).ok_or(SpanError::TooFew)?;
            self.lay_join(at, next);
            self.settle();
            return Ok(());
        }
        let goes: Vec<StepId> = (0..self.steps.len())
            .filter(|row| *row != at && !self.steps[*row].is_section() && self.goes_on(*row))
            .map(|row| self.steps[row].id)
            .collect();
        self.flow.joined = false;
        let parted: Vec<SpanId> = self
            .spans
            .iter()
            .filter(|span| self.joins_on(span, at))
            .map(|span| span.id)
            .collect();
        for span in self
            .spans
            .iter_mut()
            .filter(|span| parted.contains(&span.id))
        {
            span.flow.joined = false;
        }
        self.settle();
        self.join_runs(&goes);
        Ok(())
    }

    /// Lays a join over the steps at `first` and `last` and all between
    /// them, made one with every join over steps it shares a step with.
    /// Returns its id: the oldest of those it was made from. Nothing is
    /// settled.
    fn lay_join(&mut self, mut first: usize, mut last: usize) -> SpanId {
        let mut kept: Option<SpanId> = None;
        while let Some((at, from, to)) = self.spans.iter().enumerate().find_map(|(at, span)| {
            let (from, to) = self.reach_of(span)?;
            (span.is_bare_join() && from <= last && first <= to).then_some((at, from, to))
        }) {
            let met = self.spans.remove(at);
            (first, last) = (first.min(from), last.max(to));
            kept = Some(kept.map_or(met.id, |id| id.min(met.id)));
        }
        let id = kept.unwrap_or_else(|| {
            self.next_span += 1;
            SpanId(self.next_span - 1)
        });
        self.spans.push(Span {
            id,
            over: Over::Steps {
                first: self.steps[first].id,
                last: self.steps[last].id,
            },
            flow: Flow {
                joined: true,
                ..Flow::default()
            },
        });
        id
    }

    /// Joins each of the steps `goes` to the step after it, where
    /// nothing has it go on yet: each run of them, one after another, is
    /// one join, made one with any it meets. A step with nothing after
    /// it can't be joined. Then all is settled.
    pub(super) fn join_runs(&mut self, goes: &[StepId]) {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for at in (0..self.steps.len()).filter(|at| !self.steps[*at].is_section()) {
            let next = self
                .next_step(at)
                .filter(|_| goes.contains(&self.steps[at].id) && !self.goes_on(at));
            match (next, runs.last_mut()) {
                (Some(next), Some((_, last))) if *last == at => *last = next,
                (Some(next), _) => runs.push((at, next)),
                (None, _) => {}
            }
        }
        for (first, last) in runs {
            self.lay_join(first, last);
        }
        self.settle();
    }

    /// Takes the span `id` away: its steps come once, in the plan's
    /// order. Returns it, if it was there.
    pub fn remove_span(&mut self, id: SpanId) -> Option<Span> {
        let at = self.spans.iter().position(|span| span.id == id)?;
        let span = self.spans.remove(at);
        self.keep_notes();
        Some(span)
    }

    /// Takes away that `of` comes again: it comes once. A span is gone
    /// unless it is there for the order of its steps too. Returns
    /// whether it came again.
    pub fn unloop(&mut self, of: impl Into<FlowOf>) -> bool {
        let of = of.into();
        let Some(mut flow) = self.flow_of(of) else {
            return false;
        };
        let was = flow.repeat != Repeat::Once;
        flow.repeat = Repeat::Once;
        flow.ends = Ending::default();
        self.set_flow(of, flow).is_ok() && was
    }

    /// Takes away the drawn order of `of`: its steps come in the plan's
    /// order. A span is gone unless it comes again too. Returns whether
    /// it had one.
    pub fn unshuffle(&mut self, of: impl Into<FlowOf>) -> bool {
        let of = of.into();
        let Some(mut flow) = self.flow_of(of) else {
            return false;
        };
        let was = flow.shuffle;
        flow.shuffle = false;
        self.set_flow(of, flow).is_ok() && was
    }

    /// When the steps `leaving` go from where they are, a span drawn
    /// from or to one of them is drawn to the nearest of its steps that
    /// stays, and left with one, is a loop or a join no more: no step
    /// comes again on its own. A drawn order keeps its draw (#392). With
    /// none that stays, it is left as it is: it goes along with its steps
    /// where they all move, and the plan drops it where they are removed.
    pub(super) fn let_go(&mut self, leaving: &[StepId]) {
        for at in 0..self.spans.len() {
            let Over::Steps { first, last } = self.spans[at].over else {
                continue;
            };
            if !leaving.contains(&first) && !leaving.contains(&last) {
                continue;
            }
            let Some((from, to)) = self.reach_of(&self.spans[at]) else {
                continue;
            };
            let mut staying = self.steps[from..=to]
                .iter()
                .filter(|step| !step.is_section() && !leaving.contains(&step.id));
            let Some(first) = staying.next().map(|step| step.id) else {
                continue;
            };
            let last = staying.next_back().map_or(first, |step| step.id);
            let span = &mut self.spans[at];
            span.over = Over::Steps { first, last };
            if first == last {
                span.flow.repeat = Repeat::Once;
                span.flow.ends = Ending::default();
                span.flow.joined = false;
            }
        }
    }

    /// When the rows `leaving` go from where they are, a section whose
    /// last row is one of them ends at the nearest row before it that
    /// stays: its own heading, at the least.
    pub(super) fn end_before(&mut self, leaving: &[StepId]) {
        for at in 0..self.steps.len() {
            let Some(last) = self.steps[at].last().filter(|last| leaving.contains(last)) else {
                continue;
            };
            if leaving.contains(&self.steps[at].id) {
                continue;
            }
            let Some(last) = self.position(last).filter(|&last| last >= at) else {
                continue;
            };
            let stays = self.steps[at..last]
                .iter()
                .rev()
                .find(|step| !leaving.contains(&step.id))
                .map(|step| step.id);
            self.steps[at].set_last(stays);
        }
    }

    /// Of the steps `steps`, carried together and not stripped, the ones
    /// that go on into the next of them where they land: those that a
    /// join over steps all among them has go on, for it goes along with
    /// them; or all of them, where every step of the plan goes on.
    pub fn joined_along(&self, steps: &[StepId]) -> Vec<StepId> {
        let brought: Vec<&Span> = self
            .spans
            .iter()
            .filter(|span| matches!(span.over, Over::Steps { .. }))
            .filter(|span| {
                let held = self.span_steps(span.id);
                !held.is_empty() && held.iter().all(|id| steps.contains(id))
            })
            .collect();
        (0..self.steps.len())
            .filter(|at| steps.contains(&self.steps[*at].id))
            .filter(|at| self.flow.joined || brought.iter().any(|span| self.joins_on(span, *at)))
            .map(|at| self.steps[at].id)
            .collect()
    }

    /// Whether the steps from `first` to `last` (headings aside) are
    /// `held` and only those, in this plan.
    pub(super) fn holds_the_same(&self, first: StepId, last: StepId, held: &[StepId]) -> bool {
        let (Some(from), Some(to)) = (self.position(first), self.position(last)) else {
            return false;
        };
        if from > to {
            return false;
        }
        let between: Vec<StepId> = self.steps[from..=to]
            .iter()
            .filter(|step| !step.is_section())
            .map(|step| step.id)
            .collect();
        between.len() == held.len() && between.iter().all(|id| held.contains(id))
    }

    /// After the steps `moved` leave `before` and land in this plan, a
    /// span of `before` from step to step, some of its steps among them
    /// but not all, that from the same first to the same last holds what
    /// it did, and nothing else, stays as it was, flow and all: an end of
    /// it carried to beside its other steps stays an end, though
    /// [`let_go`](Plan::let_go) drew it shorter as they left. Run before
    /// the plan settles, which would drop such a span. Returns those
    /// spans.
    pub(super) fn put_back(&mut self, before: &Plan, moved: &[StepId]) -> Vec<SpanId> {
        let mut back = Vec::new();
        for span in &before.spans {
            let Over::Steps { first, last } = span.over else {
                continue;
            };
            let held = before.span_steps(span.id);
            let moving = held.iter().filter(|id| moved.contains(id)).count();
            if moving == 0 || moving == held.len() || !self.holds_the_same(first, last, &held) {
                continue;
            }
            if let Some(kept) = self.spans.iter_mut().find(|kept| kept.id == span.id) {
                *kept = *span;
                back.push(span.id);
            }
        }
        back
    }

    /// A drawn order from step to step left with two steps or fewer
    /// draws no more. One attached to a section keeps what it does. (A
    /// loop or join left with one: see [`let_go`](Plan::let_go).)
    pub(super) fn too_few(&mut self, id: SpanId) {
        let count = self.span_steps(id).len();
        let Some(span) = self.spans.iter_mut().find(|span| span.id == id) else {
            return;
        };
        if matches!(span.over, Over::Steps { .. }) && count < 3 {
            span.flow.shuffle = false;
        }
    }
}
