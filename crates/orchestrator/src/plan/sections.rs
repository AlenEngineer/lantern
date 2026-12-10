use std::collections::HashMap;
use std::time::Duration;

use lantern_resource::Resource;
use lantern_showman::Look;

use super::types::{Misfit, next_color};
use super::{Action, BracketError, COLORS, DEEPEST, Over, Plan, SpanId, Step, StepId, StepSound};

/// What a page opened out of a deck or a PDF is called, `n` counted
/// from 0.
pub(super) fn page_label(n: usize) -> String {
    format!("p. {}", n + 1)
}

/// Where a section is: up to which row it holds, and how it ends there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Bound {
    /// The row after the last it holds.
    pub(super) end: usize,
    /// It ends at a last row given to it or to a section around it, not
    /// at a heading or the plan's end: what is put at its end isn't in it.
    pub(super) shut: bool,
}

/// Where each row's group ends: for a section's heading, what it holds;
/// for a step, the row after it. Sections close at the next heading no
/// further in than they are, at their own last row, or where a section
/// around them closes.
pub(super) fn bounds(steps: &[Step]) -> Vec<Bound> {
    let n = steps.len();
    let mut found: Vec<Bound> = (1..=n).map(|end| Bound { end, shut: false }).collect();
    let position = |id: StepId| steps.iter().position(|step| step.id == id);
    // Each open section: its heading, depth and the row after its last.
    let mut open: Vec<(usize, u8, Option<usize>)> = Vec::new();
    for at in 0..=n {
        let depth = steps.get(at).and_then(Step::depth);
        let closes = |(_, of, end): &(usize, u8, Option<usize>)| {
            at == n || *end == Some(at) || depth.is_some_and(|depth| depth <= *of)
        };
        if let Some(from) = open.iter().position(closes) {
            let mut shut = false;
            for (heading, _, end) in open.drain(from..) {
                shut |= end == Some(at);
                found[heading] = Bound { end: at, shut };
            }
        }
        if let Some(depth) = depth {
            let end = steps[at]
                .last()
                .and_then(position)
                .filter(|&last| last >= at)
                .map(|last| last + 1);
            open.push((at, depth, end));
        }
    }
    found
}

impl Plan {
    /// Where what the section at `at` holds ends: the row after its last
    /// row where it was given one, else the next section no further in
    /// than it, and never past where the section around it ends; or the
    /// end of the plan. `at + 1` for a step that isn't a section.
    pub fn group_end(&self, at: usize) -> usize {
        match self.steps.get(at) {
            Some(step) if step.is_section() => bounds(&self.steps)[at].end,
            _ => (at + 1).min(self.steps.len()),
        }
    }

    /// Whether the section at `at` ends at a last row given to it or to
    /// a section around it, rather than at a heading or the plan's end:
    /// then what is put at its end isn't in it. False for a step.
    pub fn ends_shut(&self, at: usize) -> bool {
        match self.steps.get(at) {
            Some(step) if step.is_section() => bounds(&self.steps)[at].shut,
            _ => false,
        }
    }

    /// The last row the section `section` holds now: its own heading
    /// when it holds nothing. `None` if it isn't a section.
    pub fn last_of(&self, section: StepId) -> Option<StepId> {
        let at = self.position(section)?;
        if !self.steps[at].is_section() {
            return None;
        }
        Some(self.steps[self.group_end(at) - 1].id)
    }

    /// The section that holds the row at `index` most closely, by where
    /// it is in the plan, with every section's bounds: `None` at the
    /// plan's own level.
    pub(super) fn holder_in(&self, bounds: &[Bound], index: usize) -> Option<usize> {
        (0..index.min(self.steps.len()))
            .rev()
            .find(|&at| self.steps[at].is_section() && bounds[at].end > index)
    }

    /// How far in the row at `index` is: a section at its depth, a step
    /// one further in than the section it is in.
    pub fn level(&self, index: usize) -> u8 {
        match self.steps.get(index).and_then(Step::depth) {
            Some(depth) => depth,
            None => self
                .holder_in(&bounds(&self.steps), index)
                .and_then(|at| self.steps[at].depth())
                .map_or(0, |depth| depth + 1),
        }
    }

    /// How far in something put at `at` would be, and the section that
    /// would hold it: a section holds what is put at its end too, unless
    /// it [ends shut](Plan::ends_shut) there.
    pub fn level_put_at(&self, at: usize) -> (u8, Option<StepId>) {
        let at = at.min(self.steps.len());
        let bounds = bounds(&self.steps);
        let holder = (0..at).rev().find(|&section| {
            let bound = bounds[section];
            self.steps[section].is_section() && (at < bound.end || (at == bound.end && !bound.shut))
        });
        match holder {
            Some(section) => (
                self.steps[section].depth().unwrap_or(0) + 1,
                Some(self.steps[section].id),
            ),
            None => (0, None),
        }
    }

    /// The sections the step at `index` is in, outermost first. A
    /// section is not in itself.
    pub fn within(&self, index: usize) -> Vec<StepId> {
        let bounds = bounds(&self.steps);
        let mut found = Vec::new();
        let mut at = index;
        while let Some(holder) = self.holder_in(&bounds, at) {
            found.push(self.steps[holder].id);
            at = holder;
        }
        found.reverse();
        found
    }

    /// Each section's colour, in plan order: its own, else one by where
    /// it is that neither the section before it, the sections round it,
    /// nor the section after it, where that has its own, are in
    /// ([`next_color`]).
    pub fn section_colors(&self) -> Vec<(StepId, u8)> {
        let mut found: Vec<(StepId, u8)> = Vec::new();
        for (at, step) in self.steps.iter().enumerate() {
            if !step.is_section() {
                continue;
            }
            let color = step.color().unwrap_or_else(|| {
                let of = |id: StepId| found.iter().find(|(was, _)| *was == id).map(|(_, c)| *c);
                let mut near: Vec<u8> = self.within(at).into_iter().filter_map(of).collect();
                near.extend(
                    self.steps[at + 1..]
                        .iter()
                        .find(|next| next.is_section())
                        .and_then(Step::color),
                );
                near.extend(found.last().map(|(_, color)| *color));
                next_color(found.len(), &near)
            });
            found.push((step.id, color % COLORS));
        }
        found
    }

    /// Gives every section with no colour of its own the one it is shown
    /// in now, so moving one, or making one, does not change the others'.
    /// Those it gave one.
    pub fn keep_section_colors(&mut self) -> Vec<StepId> {
        let mut kept = Vec::new();
        for (id, slot) in self.section_colors() {
            if let Some(Action::Section {
                color: color @ None,
                ..
            }) = self.get_mut(id).map(|step| &mut step.action)
            {
                *color = Some(slot);
                kept.push(id);
            }
        }
        kept
    }

    /// Gives the section `id` the colour `slot`; whether it is one.
    pub fn set_section_color(&mut self, id: StepId, slot: u8) -> bool {
        match self.get_mut(id).map(|step| &mut step.action) {
            Some(Action::Section { color, .. }) => {
                *color = Some(slot % COLORS);
                true
            }
            _ => false,
        }
    }

    /// What the section `id` holds, as a plan of its own: its steps and
    /// the sections in it, with the flow of the span attached to it as
    /// the plan's and its steps going on as they did in this plan. The
    /// spans wholly in it come along. For running a part of the plan by
    /// itself. `None` if `id` isn't a section.
    pub fn part(&self, id: StepId) -> Option<Plan> {
        let at = self.position(id)?;
        let depth = self.steps[at].depth()?;
        let end = self.group_end(at);
        let mut part = self.clone();
        part.flow = self.flow_of(id).unwrap_or_default();
        part.steps = self.steps[at + 1..end].to_vec();
        for step in &mut part.steps {
            if let Action::Section { depth: inner, .. } = &mut step.action {
                *inner = inner.saturating_sub(depth + 1);
            }
        }
        part.settle();
        let steps: Vec<usize> = (at + 1..end)
            .filter(|row| !self.steps[*row].is_section())
            .collect();
        let goes: Vec<StepId> = steps
            .iter()
            .filter(|row| self.goes_on(**row))
            .map(|row| self.steps[*row].id)
            .collect();
        match !steps.is_empty() && goes.len() == steps.len() {
            true => part.flow.joined = true,
            false => part.join_runs(&goes),
        }
        Some(part)
    }

    /// The look of the step at `index`. Each level changes what it is
    /// given: `usual` is the look for all plans, the plan's own replaces
    /// it, then every section the step is in changes it, outermost first,
    /// and last the step itself.
    pub fn look_at(&self, index: usize, usual: &Look) -> Look {
        let mut look = self.look.clone().unwrap_or_else(|| usual.clone());
        let levels = self
            .within(index)
            .into_iter()
            .filter_map(|id| self.get(id))
            .chain(self.steps.get(index));
        for change in levels.filter_map(|step| step.look.as_ref()) {
            change.apply(&mut look);
        }
        look
    }

    /// Moves the section `id`, with every section it holds, one level
    /// in (`true`) or out. In, it becomes a part of the section before
    /// it; nothing goes further in than [`DEEPEST`], or in with no
    /// section before it to be a part of. Returns whether it moved.
    pub fn nest(&mut self, id: StepId, inward: bool) -> bool {
        let Some(at) = self.position(id) else {
            return false;
        };
        let Some(depth) = self.steps[at].depth() else {
            return false;
        };
        let end = self.group_end(at);
        let deepest = self.steps[at..end]
            .iter()
            .filter_map(Step::depth)
            .max()
            .unwrap_or(depth);
        let before = self.steps[..at].iter().rev().find_map(Step::depth);
        let allowed = match inward {
            true => deepest < DEEPEST && before.is_some_and(|before| depth <= before),
            false => depth > 0,
        };
        if !allowed {
            return false;
        }
        // In, the section before it at its level takes it in, though
        // that one was given an end before it.
        let joins = self.steps[..at]
            .iter()
            .rposition(|step| step.depth().is_some_and(|before| before <= depth))
            .filter(|&before| self.steps[before].depth() == Some(depth));
        if let Some(before) = joins.filter(|_| inward)
            && self.steps[before].last().is_some()
        {
            let last = self.steps[end - 1].id;
            self.steps[before].set_last(Some(last));
        }
        for step in &mut self.steps[at..end] {
            if let Action::Section { depth, .. } = &mut step.action {
                *depth = if inward { *depth + 1 } else { *depth - 1 };
            }
        }
        self.settle();
        true
    }

    /// Each section's heading with the last row it holds now: its own
    /// heading for one that holds nothing.
    pub(super) fn lasts(&self) -> Vec<(StepId, StepId)> {
        let bounds = bounds(&self.steps);
        self.steps
            .iter()
            .enumerate()
            .filter(|(_, step)| step.is_section())
            .map(|(at, step)| (step.id, self.steps[bounds[at].end - 1].id))
            .collect()
    }

    /// Lays the sections out as `lasts` says: each holds from its
    /// heading to the row given with it (a section not named holds
    /// nothing). Each is as far in as there are sections around it, and
    /// keeps a last row of its own where it had one, or where it would
    /// otherwise run on past that row. Then all is settled. Nothing is
    /// changed where two would be half over each other, or a section
    /// would be further in than [`DEEPEST`].
    pub(super) fn shape(&mut self, lasts: &[(StepId, StepId)]) -> Result<(), Misfit> {
        let n = self.steps.len();
        let position: HashMap<StepId, usize> = self
            .steps
            .iter()
            .enumerate()
            .map(|(at, step)| (step.id, at))
            .collect();
        // Each section's heading and last row, in the plan's order.
        let mut laid: Vec<(usize, usize)> = Vec::new();
        for (at, step) in self.steps.iter().enumerate() {
            if !step.is_section() {
                continue;
            }
            let last = lasts
                .iter()
                .find(|(section, _)| *section == step.id)
                .and_then(|(_, last)| position.get(last).copied())
                .unwrap_or(at);
            if last < at {
                return Err(Misfit::Backwards);
            }
            laid.push((at, last));
        }
        // How far in each is, and the one around it.
        let mut depths: Vec<u8> = Vec::with_capacity(laid.len());
        let mut around: Vec<Option<usize>> = Vec::with_capacity(laid.len());
        let mut open: Vec<usize> = Vec::new();
        for (k, &(at, last)) in laid.iter().enumerate() {
            while open.last().is_some_and(|&top| laid[top].1 < at) {
                open.pop();
            }
            if let Some(&top) = open.last()
                && last > laid[top].1
            {
                let (outer, inner) = (self.steps[laid[top].0].id, self.steps[at].id);
                return Err(Misfit::Half(outer, inner));
            }
            let depth = u8::try_from(open.len()).unwrap_or(u8::MAX);
            if depth > DEEPEST {
                return Err(Misfit::Deep);
            }
            depths.push(depth);
            around.push(open.last().copied());
            open.push(k);
        }
        for (k, &(at, last)) in laid.iter().enumerate() {
            // Where it would end with no last row of its own.
            let next = laid[k + 1..]
                .iter()
                .zip(&depths[k + 1..])
                .find(|(_, depth)| **depth <= depths[k])
                .map_or(n, |((heading, _), _)| *heading);
            let outer = around[k].map_or(n, |outer| laid[outer].1 + 1);
            let runs_to = next.min(outer);
            let id = self.steps[last].id;
            let step = &mut self.steps[at];
            let given = step.last().is_some() || last + 1 < runs_to;
            step.set_depth(depths[k]);
            step.set_last(given.then_some(id));
        }
        self.settle();
        Ok(())
    }

    /// Whether every drawn order in this plan still is one in `next`;
    /// the first that isn't, if one isn't.
    pub(super) fn cut_order(&self, next: &Plan) -> Option<SpanId> {
        self.spans
            .iter()
            .filter(|span| span.flow.shuffle)
            .find(|span| !next.span(span.id).is_some_and(|span| span.flow.shuffle))
            .map(|span| span.id)
    }

    /// What [`bracket_over`] would say, with the plan left as it is: the
    /// id the new section would have, or why it can't be.
    ///
    /// [`bracket_over`]: Plan::bracket_over
    pub fn would_bracket_over(&self, a: StepId, b: StepId) -> Result<StepId, BracketError> {
        self.clone().bracket_over(a, b, "")
    }

    /// Puts a new section named `label` round the rows from `a` to `b`,
    /// whichever comes first: its heading goes in before the first, and
    /// it ends at the last. Ending on a section's heading, it takes in
    /// all that section holds. It is in whatever section those rows are
    /// in, and around the sections wholly among them, which go one level
    /// further in. Returns the new section's id.
    ///
    /// Refused, with nothing changed, where it would take in a part of
    /// a section ([`BracketError::HalfOver`]), put a section further in
    /// than [`DEEPEST`], or end a drawn order by coming among its steps.
    pub fn bracket_over(
        &mut self,
        a: StepId,
        b: StepId,
        label: impl Into<String>,
    ) -> Result<StepId, BracketError> {
        let a = self.position(a).ok_or(BracketError::Missing)?;
        let b = self.position(b).ok_or(BracketError::Missing)?;
        let (first, mut last) = (a.min(b), a.max(b));
        if self.steps[last].is_section() {
            last = self.group_end(last) - 1;
        }
        let mut next = self.clone();
        let mut lasts = next.lasts();
        let action = Action::Section {
            budget: None,
            depth: 0,
            last: Some(self.steps[last].id),
            done_by: None,
            color: None,
        };
        let heading = next.new_step(label, action);
        let id = heading.id;
        lasts.push((id, self.steps[last].id));
        next.steps.insert(first, heading);
        next.shape(&lasts).map_err(|misfit| misfit.about(id))?;
        if let Some(cut) = self.cut_order(&next) {
            return Err(BracketError::Cuts(cut));
        }
        *self = next;
        Ok(id)
    }

    /// Opens the step `id`, a paged file (a deck or a PDF) of `pages`
    /// pages, into a section of its pages, one step each, the section
    /// named as the step was. The step becomes the first page, so what
    /// was on it (notes, a loop starting at it) stays; what ended at it
    /// ends at the last page. Its sound goes with the page it started
    /// at, and its fade out with the last page. Each page is `each`
    /// long, where that is known. The section's heading.
    pub fn open_pages(
        &mut self,
        id: StepId,
        pages: usize,
        each: Option<Duration>,
    ) -> Result<StepId, BracketError> {
        let at = self.position(id).ok_or(BracketError::Missing)?;
        let resource = match &self.steps[at].action {
            Action::Show { resource } if pages > 0 && resource.page_of().is_none() => {
                resource.clone()
            }
            _ => return Err(BracketError::Missing),
        };
        let mut next = self.clone();
        let label = next.steps[at].label.clone();
        let sound = next.steps[at].sound.take();
        let fade_out = next.steps[at].fade.fade_out.take();
        let look = next.steps[at].look.clone();
        next.steps[at].action = Action::Show {
            resource: resource.page(0),
        };
        next.steps[at].label = page_label(0);
        next.steps[at].estimate = each;
        let mut ids = vec![id];
        for n in 1..pages {
            let mut step = next.new_step(
                page_label(n),
                Action::Show {
                    resource: resource.page(n),
                },
            );
            step.look.clone_from(&look);
            step.estimate = each;
            ids.push(step.id);
            next.steps.insert(at + n, step);
        }
        let last = ids[ids.len() - 1];
        if let Some(sound) = sound {
            let on = ids[sound.from.min(pages - 1)];
            if let Some(step) = next.get_mut(on) {
                step.sound = Some(StepSound { from: 0, ..sound });
            }
        }
        if let Some(step) = next.get_mut(last) {
            step.fade.fade_out = fade_out;
        }
        for span in &mut next.spans {
            if let Over::Steps { last: ends, .. } = &mut span.over
                && *ends == id
            {
                *ends = last;
            }
        }
        next.settle();
        let section = next.bracket_over(id, last, label)?;
        *self = next;
        Ok(section)
    }

    /// Takes in the paged file `file` as it is now, with `pages` pages:
    /// every run of steps opened out of it ([`Plan::open_pages`]) is its
    /// pages again, carrying what `file` says of itself now. Pages past
    /// the new last go; pages it gained come after the run's last, as it
    /// is (its look, its length), inside whatever section ended there.
    /// A loop or join over the run, left over one page, goes as it would
    /// were those pages removed ([`Plan::remove`]), and pages gained
    /// later don't bring it back. Returns how many runs there were.
    pub fn repage(&mut self, file: &Resource, pages: usize) -> usize {
        if pages == 0 {
            return 0;
        }
        let of = |step: &Step| match &step.action {
            Action::Show { resource } => resource
                .page_of()
                .filter(|n| resource.id == file.id.part(&format!("page{}", n + 1))),
            _ => None,
        };
        // Each run: its steps' ids and their pages, in plan order.
        let mut runs: Vec<Vec<(StepId, usize)>> = Vec::new();
        let mut last_at: Option<usize> = None;
        for (at, step) in self.steps.iter().enumerate() {
            let Some(n) = of(step) else {
                continue;
            };
            match runs.last_mut() {
                Some(run) if last_at == Some(at - 1) => run.push((step.id, n)),
                _ => runs.push(vec![(step.id, n)]),
            }
            last_at = Some(at);
        }
        for run in &runs {
            for (id, n) in run.iter().filter(|(_, n)| *n < pages) {
                if let Some(step) = self.get_mut(*id) {
                    step.action = Action::Show {
                        resource: file.page(*n),
                    };
                }
            }
            for (id, _) in run.iter().filter(|(_, n)| *n >= pages) {
                self.remove(*id);
            }
            let kept: Vec<(StepId, usize)> =
                run.iter().copied().filter(|(_, n)| *n < pages).collect();
            let Some(&(last, most)) = kept.iter().max_by_key(|(_, n)| *n) else {
                continue;
            };
            let Some(at) = self.position(last) else {
                continue;
            };
            let (look, each) = (self.steps[at].look.clone(), self.steps[at].estimate);
            let mut after = last;
            for n in most + 1..pages {
                let mut step = self.new_step(
                    page_label(n),
                    Action::Show {
                        resource: file.page(n),
                    },
                );
                step.look.clone_from(&look);
                step.estimate = each;
                let id = step.id;
                let Some(at) = self.position(after) else {
                    break;
                };
                self.steps.insert(at + 1, step);
                // A section that ended at its last page ends at its last
                // page still.
                for heading in &mut self.steps {
                    if matches!(heading.action, Action::Section { last: Some(ends), .. } if ends == after)
                    {
                        heading.set_last(Some(id));
                    }
                }
                // So does a loop or a join that ended there.
                for span in &mut self.spans {
                    if let Over::Steps { last: ends, .. } = &mut span.over
                        && *ends == after
                    {
                        *ends = id;
                    }
                }
                after = id;
            }
        }
        self.settle();
        runs.len()
    }

    /// Takes the section `section` away and leaves its steps where they
    /// are, in whatever section was around it; the sections it held go
    /// one level out. A loop or drawn order attached to it is laid over
    /// those steps instead, and they go on by themselves as they did.
    /// False if it isn't a section.
    pub fn unbracket(&mut self, section: StepId) -> bool {
        let Some(at) = self.position(section) else {
            return false;
        };
        if !self.steps[at].is_section() {
            return false;
        }
        let mut next = self.clone();
        let goes: Vec<StepId> = (0..self.steps.len())
            .filter(|row| !self.steps[*row].is_section() && self.goes_on(*row))
            .map(|row| self.steps[row].id)
            .collect();
        if let Some(span) = next.section_span(section).copied() {
            match next.reach_of(&span) {
                Some((first, last)) => {
                    let over = Over::Steps {
                        first: next.steps[first].id,
                        last: next.steps[last].id,
                    };
                    if let Some(span) = next.spans.iter_mut().find(|other| other.id == span.id) {
                        span.over = over;
                        span.flow.joined = false;
                    }
                }
                None => {
                    next.remove_span(span.id);
                }
            }
        }
        let lasts = next.lasts();
        next.unhead(at, lasts);
        next.join_runs(&goes);
        *self = next;
        true
    }

    /// What [`reach_section`] would say, with the plan left as it is.
    ///
    /// [`reach_section`]: Plan::reach_section
    pub fn would_reach_section(
        &self,
        section: StepId,
        last: Option<StepId>,
    ) -> Result<(), BracketError> {
        self.clone().reach_section(section, last)
    }

    /// Has the section `section` end at the row `last`, by hand: what
    /// comes after it is back in whatever holds the section. `last` may
    /// be its own heading, for a section that holds nothing, and on
    /// another section's heading it takes in all that one holds. With
    /// `None` it runs on to the next section no further in than itself,
    /// or until what holds it ends. Sections it comes to hold wholly go
    /// one level further in, and ones it no longer holds one out.
    ///
    /// Refused, with nothing changed, as [`bracket_over`] is, or where
    /// `last` comes before its heading.
    ///
    /// [`bracket_over`]: Plan::bracket_over
    pub fn reach_section(
        &mut self,
        section: StepId,
        last: Option<StepId>,
    ) -> Result<(), BracketError> {
        let at = self.position(section).ok_or(BracketError::Missing)?;
        if !self.steps[at].is_section() {
            return Err(BracketError::Missing);
        }
        let mut next = self.clone();
        match last {
            None => {
                next.steps[at].set_last(None);
                next.settle();
            }
            Some(last) => {
                let mut to = self.position(last).ok_or(BracketError::Missing)?;
                if to < at {
                    return Err(BracketError::EndsBefore);
                }
                if to > at && self.steps[to].is_section() {
                    to = self.group_end(to) - 1;
                }
                let last = self.steps[to].id;
                let mut lasts = next.lasts();
                for (own, end) in &mut lasts {
                    if *own == section {
                        *end = last;
                    }
                }
                next.steps[at].set_last(Some(last));
                next.shape(&lasts).map_err(|misfit| misfit.about(section))?;
            }
        }
        if let Some(cut) = self.cut_order(&next) {
            return Err(BracketError::Cuts(cut));
        }
        *self = next;
        Ok(())
    }
}
