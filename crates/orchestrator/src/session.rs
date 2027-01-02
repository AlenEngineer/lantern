use std::borrow::Cow;

use crate::history::{Edit, History, Merge};
use crate::{Action, Plan, Step, StepId};

/// A plan being walked: where the walk is, and the plan's edits kept for
/// undo.
///
/// The cursor points at a step *id*, not an index, so the plan can be edited
/// mid-session (add a song the pastor just asked for) without losing your
/// place. It never rests on a section's heading: stepping passes over them.
///
/// A section that loops ([`SectionLoop`](crate::SectionLoop)) is walked
/// round again from its first step; one that shuffles, in an order of its
/// own each round, the same for the same round every time.
///
/// A service keeps its place in its [`Show`](crate::Show), and whoever runs
/// it puts the session there ([`stand_at`](Self::stand_at)) before asking
/// where to go next.
#[derive(Debug, Clone)]
pub struct Session {
    plan: Plan,
    cursor: Option<StepId>,
    /// The section the walk is in, by its heading, and the round of it the
    /// walk is on, from 0.
    round: Option<(StepId, u32)>,
    /// How many times the plan has changed: [`revision`](Self::revision).
    revision: u64,
    /// Each edit's plan before it, for undo and redo, and which revision
    /// is saved.
    history: History,
}

impl Session {
    /// A session that hasn't started yet, its plan counted as saved.
    pub fn new(plan: Plan) -> Self {
        let mut session = Self {
            plan,
            cursor: None,
            round: None,
            revision: 0,
            history: History::default(),
        };
        session.history.mark_saved(0);
        session
    }

    /// The plan.
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// A count that goes up each time the plan changes: by an edit that
    /// changed something, an undo or redo, or another plan swapped in.
    /// Moving through the plan leaves it alone.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Edits the plan, kept for undo as "Edit": see
    /// [`edit_as`](Self::edit_as).
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Plan) -> R) -> R {
        self.edit_as(&Edit::new("Edit"), f)
    }

    /// Edits the plan. If the current step is removed, the cursor moves to
    /// the step before it, so the next [`next`](Self::next) lands on what
    /// followed. An edit that changes the plan is kept for undo as `edit`
    /// says ([`History`]); one that changes nothing is not.
    pub fn edit_as<R>(&mut self, edit: &Edit, f: impl FnOnce(&mut Plan) -> R) -> R {
        let was = self.plan.clone();
        let result = f(&mut self.plan);
        if self.plan != was {
            self.keep_cursor(&was);
            let was_at = self.revision;
            self.revision += 1;
            self.history.record(
                (was, was_at),
                (&self.plan, self.revision),
                edit,
                Plan::same_as,
            );
        }
        result
    }

    /// After a change from `before`, a cursor whose step is gone is on the
    /// step that stands for it ([`Plan::kept_before`]), the rule a
    /// service's show follows too.
    fn keep_cursor(&mut self, before: &Plan) {
        if let Some(id) = self.cursor
            && self.plan.get(id).is_none()
        {
            self.cursor = before.kept_before(id, &self.plan);
        }
    }

    /// Takes the newest edit back. Returns its name, or `None` with nothing
    /// to undo.
    pub fn undo(&mut self) -> Option<Cow<'static, str>> {
        let (plan, at, label) = self.history.undo(self.plan.clone(), self.revision)?;
        self.put_back(plan, at);
        Some(label)
    }

    /// Does the newest edit undone again. Returns its name, or `None` with
    /// nothing to redo.
    pub fn redo(&mut self) -> Option<Cow<'static, str>> {
        let (plan, at, label) = self.history.redo(self.plan.clone(), self.revision)?;
        self.put_back(plan, at);
        Some(label)
    }

    /// Makes the plan `plan`, the state that was at revision `at`.
    fn put_back(&mut self, plan: Plan, at: u64) {
        let before = std::mem::replace(&mut self.plan, plan);
        self.keep_cursor(&before);
        self.revision += 1;
        self.history.arrived(at, self.revision);
    }

    /// The edits kept for undo and redo, and which revision is saved.
    pub fn history(&self) -> &History {
        &self.history
    }

    /// Ends a run of merged edits: the next is undone by itself.
    pub fn seal(&mut self) {
        self.history.seal();
    }

    /// The newest edit runs together with the next ones that have `merge`
    /// ([`History::continue_as`]).
    pub fn continue_as(&mut self, merge: Merge) {
        self.history.continue_as(merge);
    }

    /// The plan as it is now is the one saved.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved(self.revision);
    }

    /// The plan as it was at `revision` is the one saved: written out from
    /// a copy taken then. Changed since, it is not saved as it is.
    pub fn mark_saved_at(&mut self, revision: u64) {
        self.history.mark_saved(revision);
    }

    /// Whether the plan is other than the one saved.
    pub fn is_dirty(&self) -> bool {
        self.history.is_dirty(self.revision)
    }

    /// Swaps in a different plan and starts over. The edits of the plan
    /// before are forgotten, and the new plan counts as saved.
    pub fn replace_plan(&mut self, plan: Plan) {
        self.plan = plan;
        self.revision += 1;
        self.history.restart(self.revision);
        self.reset();
    }

    /// The plan becomes `plan`, as the service's copy of it is after an edit
    /// recorded in its log: the edits kept for undo stay. Counted as a
    /// change where it is one.
    pub fn follow_plan(&mut self, plan: &Plan) {
        if self.plan != *plan {
            let was_at = self.revision;
            self.plan = plan.clone();
            self.revision += 1;
            self.history.arrived(was_at, self.revision);
        }
    }

    /// The step we're at, if the session has started.
    pub fn current(&self) -> Option<&Step> {
        self.plan.get(self.cursor?)
    }

    /// Position of the current step.
    pub fn current_index(&self) -> Option<usize> {
        self.plan.position(self.cursor?)
    }

    /// The step [`next`](Self::next) would move to, for an "up next" panel.
    pub fn peek_next(&self) -> Option<&Step> {
        self.plan.steps().get(self.following()?.0)
    }

    /// Moves to the next step (or the first, if not started), passing over
    /// sections' headings. Past a looping section's last step it goes
    /// round again while it has rounds left. At the end, stays on the last
    /// step and returns `None`.
    #[allow(clippy::should_implement_trait)] // a cursor, not an iterator: it moves both ways
    pub fn next(&mut self) -> Option<&Step> {
        let (index, round) = self.following()?;
        self.move_to(index, round)
    }

    /// The step [`prev`](Self::prev) would move to.
    pub fn peek_prev(&self) -> Option<&Step> {
        self.plan.steps().get(self.preceding()?)
    }

    /// Moves to the previous step. At the first step, stays and returns
    /// `None`.
    pub fn prev(&mut self) -> Option<&Step> {
        let index = self.preceding()?;
        self.move_to(index, self.round_at(index))
    }

    /// Jumps to a step, or to the first step of a section.
    pub fn goto(&mut self, id: StepId) -> Option<&Step> {
        let at = self.plan.position(id)?;
        let (index, round) = match self.plan.steps()[at].is_section() {
            true => self.enter(at)?,
            false => (at, self.round_at(at)),
        };
        self.move_to(index, round)
    }

    /// Goes back to "not started".
    pub fn reset(&mut self) {
        self.cursor = None;
        self.round = None;
    }

    /// Puts the walk at `step`, as a service's show says it is. `None` is
    /// before the start.
    pub fn stand_at(&mut self, step: Option<StepId>) {
        self.cursor = step;
    }

    /// Where [`next`](Self::next) would go, and the round of its section
    /// it would be on.
    fn following(&self) -> Option<(usize, u32)> {
        let Some(at) = self.current_index() else {
            return self.enter(0);
        };
        let Some(heading) = self.plan.heading_of(at) else {
            return self.enter(at + 1);
        };
        let round = self.round_at(at);
        let order = self.order(heading, round);
        let place = order.iter().position(|&row| row == at)?;
        if let Some(&row) = order.get(place + 1) {
            return Some((row, round));
        }
        let rounds = match self.plan.steps()[heading].action {
            Action::Section { loop_mode, .. } => loop_mode.rounds(),
            _ => Some(1),
        };
        let next_round = round.saturating_add(1);
        match rounds.is_some_and(|rounds| next_round >= rounds) {
            true => self.enter(self.plan.group_end(heading)),
            false => Some((self.order(heading, next_round)[0], next_round)),
        }
    }

    /// Where [`prev`](Self::prev) would go.
    fn preceding(&self) -> Option<usize> {
        let before = self.current_index()?;
        self.plan.steps()[..before]
            .iter()
            .rposition(|s| !s.is_section())
    }

    /// The first row at or after `index` that isn't a section's heading, in
    /// the first round: where it starts a section, the first of that
    /// section's own order.
    fn enter(&self, index: usize) -> Option<(usize, u32)> {
        let row = self.forward(index)?;
        let first = self
            .plan
            .heading_of(row)
            .filter(|&heading| heading + 1 == row)
            .map_or(row, |heading| self.order(heading, 0)[0]);
        Some((first, 0))
    }

    /// The round the walk is on of the section the row `index` is in: 0
    /// for one it isn't in.
    fn round_at(&self, index: usize) -> u32 {
        let heading = self
            .plan
            .heading_of(index)
            .map(|at| self.plan.steps()[at].id);
        match self.round {
            Some((section, round)) if Some(section) == heading => round,
            _ => 0,
        }
    }

    /// The rows of the section headed at `heading`, in the order its round
    /// `round` walks them: shuffled where it shuffles and goes on by itself
    /// or loops, by a splitmix64 seeded from the section and the round.
    fn order(&self, heading: usize, round: u32) -> Vec<usize> {
        let mut rows: Vec<usize> = (heading + 1..self.plan.group_end(heading)).collect();
        let step = &self.plan.steps()[heading];
        if let Action::Section {
            auto_advance,
            loop_mode,
            shuffle: true,
            ..
        } = step.action
            && (auto_advance || loop_mode.rounds() != Some(1))
        {
            let mut state = (step.id.get() << 32) | u64::from(round);
            for i in (1..rows.len()).rev() {
                state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut z = state;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                z ^= z >> 31;
                rows.swap(i, (z % (i as u64 + 1)) as usize);
            }
        }
        rows
    }

    /// The first row at or after `index` that isn't a section's heading.
    fn forward(&self, index: usize) -> Option<usize> {
        let steps = self.plan.steps();
        (index..steps.len()).find(|&i| !steps[i].is_section())
    }

    /// Puts the walk at the row `index`, on the round `round` of its
    /// section.
    fn move_to(&mut self, index: usize, round: u32) -> Option<&Step> {
        let steps = self.plan.steps();
        let step = steps.get(index)?;
        self.cursor = Some(step.id);
        self.round = self
            .plan
            .heading_of(index)
            .map(|heading| (steps[heading].id, round));
        Some(step)
    }
}
