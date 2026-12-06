use std::path::Path;

use super::{Action, Flow, Over, Plan, PlanError, Span, SpanId, StepId};

/// In a plan saved before there were spans, a section could end at a
/// step: `"through"` in its action. Each such section's id, with the id
/// of that step. None in a plan saved since.
fn ends_before_spans(saved: &serde_json::Value) -> Vec<(StepId, StepId)> {
    let steps = saved.get("steps").and_then(|steps| steps.as_array());
    steps
        .into_iter()
        .flatten()
        .filter_map(|step| {
            let id = step.get("id")?.as_u64()?;
            let last = step.get("action")?.get("through")?.as_u64()?;
            Some((StepId(id), StepId(last)))
        })
        .collect()
}

/// In a plan saved before there were joins, whether steps go on by
/// themselves (`"advance"`), as the plan and each step or section that
/// said so had it. Nothing in a plan saved since.
#[derive(Debug, Default)]
struct Advances {
    /// What the plan said, for every step that nothing else said of.
    plan: bool,
    /// Each step or section that said, with what it said.
    steps: Vec<(StepId, bool)>,
}

fn advances_before_joins(saved: &serde_json::Value) -> Advances {
    let steps = saved.get("steps").and_then(|steps| steps.as_array());
    Advances {
        plan: saved
            .get("advance")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        steps: steps
            .into_iter()
            .flatten()
            .filter_map(|step| {
                let id = step.get("id")?.as_u64()?;
                let on = step.get("advance")?.as_bool()?;
                Some((StepId(id), on))
            })
            .collect(),
    }
}

/// In a plan saved before notes were kept apart from the steps, a step
/// could have one of its own: `"notes"`. Each such step's id, with what
/// its note said. None in a plan saved since.
fn notes_on_steps(saved: &serde_json::Value) -> Vec<(StepId, String)> {
    let steps = saved.get("steps").and_then(|steps| steps.as_array());
    steps
        .into_iter()
        .flatten()
        .filter_map(|step| {
            let id = step.get("id")?.as_u64()?;
            let text = step.get("notes")?.as_str()?;
            (!text.trim().is_empty()).then(|| (StepId(id), text.to_owned()))
        })
        .collect()
}

impl Plan {
    /// Brings a plan saved before there were spans to how it is kept
    /// now. `ended` is each section that ended at a step, with that step
    /// ([`ends_before_spans`]). Such a section with no name was a loop
    /// drawn round some steps: it becomes a span from the first step it
    /// held to the one it ended at, and its row is gone. Any other
    /// section that came again, or in a drawn order, hands that to a
    /// span attached to it. A plan saved since has neither.
    fn upgrade_before_spans(&mut self, ended: &[(StepId, StepId)]) {
        let mut found = Vec::new();
        let mut gone = Vec::new();
        for (at, step) in self.steps.iter().enumerate() {
            if !step.is_section() {
                continue;
            }
            let last = ended.iter().find(|(section, _)| *section == step.id);
            let over = match last {
                Some((_, last)) if step.label.is_empty() => {
                    gone.push(step.id);
                    let first = self.steps[at + 1..].iter().find(|step| !step.is_section());
                    let Some(first) = first.filter(|_| self.position(*last) > Some(at)) else {
                        continue;
                    };
                    Over::Steps {
                        first: first.id,
                        last: *last,
                    }
                }
                _ => Over::Section(step.id),
            };
            found.push((over, step.flow));
        }
        self.steps.retain(|step| !gone.contains(&step.id));
        for step in self.steps.iter_mut().filter(|step| step.is_section()) {
            step.flow = Flow::default();
        }
        for (over, flow) in found {
            if !flow.is_usual() {
                self.spans.push(Span {
                    id: SpanId(self.next_span),
                    over,
                    flow,
                });
                self.next_span += 1;
            }
        }
    }

    /// A new plan titled `title` from this one as a template: its sections,
    /// steps, notes, live slots and their searches, lengths and look, with
    /// nothing a service left in it (what the live slots showed). Not a
    /// template itself.
    pub fn from_template(&self, title: impl Into<String>) -> Plan {
        let mut plan = self.clone();
        plan.title = title.into();
        plan.template = false;
        for step in &mut plan.steps {
            if let Action::Live { shown, .. } = &mut step.action {
                shown.clear();
            }
        }
        plan
    }

    /// Serializes to pretty JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("plans always serialize")
    }

    /// Parses a plan from JSON.
    pub fn from_json(json: &str) -> Result<Self, PlanError> {
        let saved: serde_json::Value = serde_json::from_str(json)?;
        let ended = ends_before_spans(&saved);
        let advances = advances_before_joins(&saved);
        let noted = notes_on_steps(&saved);
        let mut plan: Plan = serde_json::from_value(saved)?;
        // Hand-edited files may have a stale counter; never reuse an id.
        let max = plan.steps.iter().map(|s| s.id.0 + 1).max().unwrap_or(0);
        plan.next_id = plan.next_id.max(max);
        let max = plan.spans.iter().map(|s| s.id.0 + 1).max().unwrap_or(0);
        plan.next_span = plan.next_span.max(max);
        plan.upgrade_before_spans(&ended);
        plan.upgrade_step_notes(noted);
        plan.settle();
        plan.upgrade_before_joins(&advances);
        Ok(plan)
    }

    /// Brings a plan saved before there were joins to how it is kept
    /// now, so that each step goes on by itself where it did. Then a
    /// step, a section or the plan said whether steps go on by
    /// themselves ([`Advances`]): a step for itself, a section for the
    /// steps in it that said nothing, the plan for the rest. Now the
    /// plan's flow is joined where it said so and every step went on; a
    /// section's span where it said so and every step it holds went on;
    /// and any other step that went on is joined to the step after it.
    fn upgrade_before_joins(&mut self, saved: &Advances) {
        let said = |id: StepId| {
            saved
                .steps
                .iter()
                .find(|(of, _)| *of == id)
                .map(|(_, on)| *on)
        };
        let went = |at: usize| {
            said(self.steps[at].id)
                .or_else(|| self.within(at).into_iter().rev().find_map(said))
                .unwrap_or(saved.plan)
        };
        let steps: Vec<usize> = (0..self.steps.len())
            .filter(|at| !self.steps[*at].is_section())
            .collect();
        let goes: Vec<StepId> = steps
            .iter()
            .filter(|at| went(**at))
            .map(|at| self.steps[*at].id)
            .collect();
        if goes.is_empty() {
            return;
        }
        if saved.plan && goes.len() == steps.len() {
            self.flow.joined = true;
            return;
        }
        let all_went = |section: StepId| {
            self.position(section).is_some_and(|at| {
                (at + 1..self.group_end(at))
                    .filter(|row| !self.steps[*row].is_section())
                    .all(went)
            })
        };
        let mut joined: Vec<StepId> = self
            .steps
            .iter()
            .filter(|step| step.is_section() && said(step.id) == Some(true) && all_went(step.id))
            .map(|step| step.id)
            .collect();
        // The plan's last step has no step after it to be joined to, so
        // where it went on, a section round it whose steps all went on
        // joins them: a loop at the end of a service still goes round
        // by itself.
        if let Some(&last) = steps.last()
            && went(last)
            && !joined.iter().any(|id| self.within(last).contains(id))
            && let Some(around) = self.within(last).into_iter().rev().find(|id| all_went(*id))
        {
            joined.push(around);
        }
        for section in joined {
            match self
                .spans
                .iter_mut()
                .find(|span| span.over == Over::Section(section))
            {
                Some(span) => span.flow.joined = true,
                None => {
                    self.spans.push(Span {
                        id: SpanId(self.next_span),
                        over: Over::Section(section),
                        flow: Flow {
                            joined: true,
                            ..Flow::default()
                        },
                    });
                    self.next_span += 1;
                }
            }
        }
        self.join_runs(&goes);
    }

    /// Writes the plan to a file.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), PlanError> {
        std::fs::write(path, self.to_json())?;
        Ok(())
    }

    /// Reads a plan from a file.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, PlanError> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }
}
