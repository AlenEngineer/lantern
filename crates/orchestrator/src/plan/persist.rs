use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Action, Plan, PlanError};
use crate::show::sync_dir;

/// The version every plan is saved in now (`"schema_version"`). A file in
/// a newer one is refused ([`PlanError::UnknownVersion`]) rather than read
/// in part and lost when saved over. Version 3 keeps sections flat and has
/// each step say whether it goes on by itself; what older versions kept
/// besides (loops, drawn orders, nested sections, notes kept apart from the
/// steps) is ignored when they are read.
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
    /// was saved in. Refused, with [`PlanError::UnknownVersion`], where the
    /// file is in a newer one than [`CURRENT_SCHEMA_VERSION`].
    pub fn from_json(json: &str) -> Result<Self, PlanError> {
        let saved: serde_json::Value = serde_json::from_str(json)?;
        check_version(&saved)?;
        let mut plan: Plan = serde_json::from_value(saved)?;
        // Hand-edited files may have a stale counter; never reuse an id.
        let max = plan.steps.iter().map(|s| s.id.0 + 1).max().unwrap_or(0);
        plan.next_id = plan.next_id.max(max);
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
