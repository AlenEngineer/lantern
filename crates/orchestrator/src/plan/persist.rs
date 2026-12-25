use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;
use serde::de::IgnoredAny;

use super::{Action, Plan, PlanError, SectionLoop, StepId};
use crate::show::sync_dir;

/// The version every plan is saved in now (`"schema_version"`). A file in
/// a newer one is refused ([`PlanError::UnknownVersion`]) rather than read
/// in part and lost when saved over. Version 3 keeps sections flat, and has
/// each section say how it loops and each step whether it goes on by
/// itself. An older plan's loops, drawn orders and joins are brought to
/// that where it can say them; what else older versions
/// kept (nested sections, notes kept apart from the steps) is ignored.
pub const CURRENT_SCHEMA_VERSION: u32 = 3;

/// The version `saved`, a plan as its file holds it, says it is in, where
/// that is newer than this version reads: a plan a newer version saved,
/// whether in its own file or in a show's log.
pub(crate) fn newer_schema(saved: &serde_json::Value) -> Option<u64> {
    version(saved).filter(|found| *found > u64::from(CURRENT_SCHEMA_VERSION))
}

/// The version `saved` says it is in, where it says one as a number.
fn version(saved: &serde_json::Value) -> Option<u64> {
    saved
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
}

/// Refused where `saved` is in a version this one doesn't read: a newer
/// one ([`newer_schema`]) or 0, which no plan is in. A file that doesn't
/// say is read as the oldest.
fn check_version(saved: &serde_json::Value) -> Result<(), PlanError> {
    let none = version(saved).filter(|found| *found == 0);
    match newer_schema(saved).or(none) {
        Some(found) => Err(PlanError::UnknownVersion {
            found,
            supported: CURRENT_SCHEMA_VERSION,
        }),
        None => Ok(()),
    }
}

/// What a plan saved before version 3 says of how it moves, in the three
/// ways such plans said it: loops, drawn orders and joins laid over the
/// steps (`spans`, and the plan's own `flow`); before those, joins as
/// `advance`; and before spans, loops as a section's own `flow`.
#[derive(Deserialize)]
struct Old {
    #[serde(default)]
    steps: Vec<OldStep>,
    #[serde(default)]
    spans: Vec<OldSpan>,
    #[serde(default)]
    flow: OldFlow,
    /// Whether the steps that nothing else says of go on by themselves.
    #[serde(default)]
    advance: bool,
}

#[derive(Deserialize)]
struct OldStep {
    id: StepId,
    action: OldAction,
    #[serde(default)]
    flow: OldFlow,
    /// Whether it goes on by itself, or for a section what it holds does.
    advance: Option<bool>,
}

/// What an old section says of where it ends.
#[derive(Deserialize)]
struct OldAction {
    /// How far in it sits: it holds what follows, up to the next section no
    /// further in.
    #[serde(default)]
    depth: u8,
    /// The last row it holds, where it ends before that.
    last: Option<StepId>,
    /// Before spans: the last step of a loop drawn round some steps, which
    /// was kept as a section with no name.
    through: Option<StepId>,
}

#[derive(Deserialize)]
struct OldSpan {
    over: OldOver,
    flow: OldFlow,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum OldOver {
    Steps { first: StepId, last: StepId },
    Section(StepId),
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(default)]
struct OldFlow {
    repeat: OldRepeat,
    shuffle: bool,
    joined: bool,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum OldRepeat {
    #[default]
    Once,
    Times(u16),
    Forever,
    /// Until a time of day.
    #[allow(dead_code, reason = "a section can't loop until a time")]
    Until(IgnoredAny),
}

impl From<OldRepeat> for SectionLoop {
    /// A loop until a time of day is one without end: it stays on until the
    /// operator leaves it, rather than going on into the service early.
    fn from(repeat: OldRepeat) -> Self {
        match repeat {
            OldRepeat::Once | OldRepeat::Times(0 | 1) => SectionLoop::Once,
            OldRepeat::Times(n) => SectionLoop::Count(n.into()),
            OldRepeat::Forever | OldRepeat::Until(_) => SectionLoop::Forever,
        }
    }
}

impl Old {
    /// Has `plan`, read from the same file, move as this says, where its
    /// sections can say it. Every step goes on by itself where it did. A
    /// loop or a drawn order is kept where it was over just the steps one
    /// section holds now; one over some of a section's steps, over several
    /// sections, or over a step by itself has no section to say it, and is
    /// let go.
    fn upgrade(mut self, plan: &mut Plan) {
        let mut gone = Vec::new();
        for (at, step) in plan.steps.iter().enumerate() {
            if !step.is_section() {
                continue;
            }
            let old = &self.steps[at];
            let over = match old.action.through {
                Some(last) if step.label.is_empty() => {
                    gone.push(step.id);
                    let first = plan.steps[at + 1..].iter().find(|step| !step.is_section());
                    first.map(|first| OldOver::Steps {
                        first: first.id,
                        last,
                    })
                }
                _ => Some(OldOver::Section(step.id)),
            };
            let flow = old.flow;
            self.spans.extend(over.map(|over| OldSpan { over, flow }));
        }
        self.steps.retain(|step| !gone.contains(&step.id));
        plan.steps.retain(|step| !gone.contains(&step.id));

        let rows = plan.steps.len();
        let ends = self.ends(plan);
        // Each flow, with the rows it is over and the rows it can have go
        // on: a join from step to step leaves its last one waiting.
        let mut laid = vec![(0..rows, 0..rows, self.flow)];
        laid.extend(self.spans.iter().filter_map(|span| match span.over {
            OldOver::Section(id) => {
                let at = plan.position(id)?;
                Some((at + 1..ends[at], at..ends[at], span.flow))
            }
            OldOver::Steps { first, last } => {
                let (first, last) = (plan.position(first)?, plan.position(last)?);
                Some((first..last + 1, first..last, span.flow))
            }
        }));

        for (over, _, flow) in &laid {
            let steps: Vec<usize> = over
                .clone()
                .filter(|&row| !plan.steps[row].is_section())
                .collect();
            let section = (over.start.saturating_sub(1)..rows).find(|&at| {
                plan.steps[at].is_section()
                    && (at + 1..plan.group_end(at)).eq(steps.iter().copied())
                    // A section still empty is told only by its own heading.
                    && (!steps.is_empty() || at + 1 == over.start)
            });
            if let Some(at) = section
                && let Action::Section {
                    loop_mode, shuffle, ..
                } = &mut plan.steps[at].action
            {
                let rounds = SectionLoop::from(flow.repeat);
                if rounds != SectionLoop::Once {
                    *loop_mode = rounds;
                }
                *shuffle |= flow.shuffle;
            }
        }

        // Whether each row goes on; for a heading, whether a step put under
        // it would. `advance` is said by the row, else by the closest
        // section round it that says, else by the plan.
        let goes: Vec<bool> = (0..rows)
            .map(|at| {
                let joined = laid
                    .iter()
                    .any(|(_, joins, flow)| flow.joined && joins.contains(&at));
                let said = (0..=at)
                    .rev()
                    .filter(|&row| ends[row] > at)
                    .find_map(|row| self.steps[row].advance);
                joined || said.unwrap_or(self.advance)
            })
            .collect();
        // A section whose every step goes on says it for them.
        let mut by_section = false;
        for at in 0..rows {
            let held = at + 1..plan.group_end(at);
            let step = &mut plan.steps[at];
            if let Action::Section { auto_advance, .. } = &mut step.action {
                by_section = match held.is_empty() {
                    true => goes[at],
                    false => goes[held].iter().all(|on| *on),
                };
                *auto_advance |= by_section;
            } else {
                step.goes_on |= goes[at] && !by_section;
            }
        }
    }

    /// The row after the last each row of `plan` held, sections nested and
    /// ended early as they were; for a step, the row after it.
    fn ends(&self, plan: &Plan) -> Vec<usize> {
        let rows = plan.steps.len();
        let mut ends: Vec<usize> = Vec::with_capacity(rows);
        for at in 0..rows {
            let OldAction { depth, last, .. } = self.steps[at].action;
            let next = (at + 1..rows).find(|&row| {
                !plan.steps[at].is_section()
                    || (plan.steps[row].is_section() && self.steps[row].action.depth <= depth)
            });
            let own = last
                .and_then(|last| plan.position(last))
                .filter(|&last| last >= at)
                .map(|last| last + 1);
            let around = ends.iter().copied().filter(|&end| end > at);
            let end = around.chain(next).chain(own).min().unwrap_or(rows);
            ends.push(end);
        }
        ends
    }
}

/// Tells apart the temporary files of saves running at once.
static SAVES: AtomicU64 = AtomicU64::new(0);

impl Plan {
    /// A new plan titled `title` from this one as a template: its sections,
    /// steps, live slots and their searches, lengths and look, with nothing
    /// a service left in it (what the live slots showed). Not a template
    /// itself.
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

    /// Parses a plan from JSON, in the current version whatever version it
    /// was saved in: what an older one says of how it moves is kept where
    /// the current one can say it ([`CURRENT_SCHEMA_VERSION`]). Refused, with [`PlanError::UnknownVersion`], where the
    /// file is in a newer one than [`CURRENT_SCHEMA_VERSION`].
    pub fn from_json(json: &str) -> Result<Self, PlanError> {
        let saved: serde_json::Value = serde_json::from_str(json)?;
        check_version(&saved)?;
        let old = match version(&saved) {
            Some(3..) => None,
            _ => Some(Old::deserialize(&saved)?),
        };
        let mut plan: Plan = serde_json::from_value(saved)?;
        // Hand-edited files may have a stale counter; never reuse an id.
        let max = plan.steps.iter().map(|s| s.id.0 + 1).max().unwrap_or(0);
        plan.next_id = plan.next_id.max(max);
        if let Some(old) = old {
            old.upgrade(&mut plan);
        }
        plan.schema_version = CURRENT_SCHEMA_VERSION;
        Ok(plan)
    }

    /// Writes the plan to a file, whole or not at all: to a new file beside
    /// it, flushed to the disk, which then takes its place. A crash or a
    /// full disk leaves the file as it was.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), PlanError> {
        let path = path.as_ref();
        let name = path.file_name().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "a plan's path names no file")
        })?;
        let dir = match path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        let mut temp = OsString::from(".");
        temp.push(name);
        temp.push(format!(
            ".{}-{}.tmp",
            std::process::id(),
            SAVES.fetch_add(1, Ordering::Relaxed)
        ));
        let temp = dir.join(temp);
        let written = File::create(&temp)
            .and_then(|mut file| {
                file.write_all(self.to_json().as_bytes())?;
                file.sync_all()
            })
            .and_then(|()| std::fs::rename(&temp, path))
            .and_then(|()| sync_dir(dir));
        if written.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        Ok(written?)
    }

    /// Reads a plan from a file.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, PlanError> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }
}
