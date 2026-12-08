//! What the plan was before each edit, for undo and redo, and which
//! state of it is the one saved: the [`History`] a [`Session`] keeps.
//!
//! Every edit made through the session is kept here, so none can be
//! missed: what is kept is the plan before it, named for the operator
//! ("Remove step"). Edits that run together, such as the keystrokes
//! typed into one step's name, are kept once ([`Merge`]).
//!
//! Each state of the plan is known by the [`revision`](Session::revision)
//! it was at, so whether the plan is saved is whether the revision now
//! is the saved one; an undo back to what was saved is saved again.
//!
//! [`Session`]: crate::Session
//! [`Session::revision`]: crate::Session::revision

use std::borrow::Cow;
use std::collections::VecDeque;

use crate::{NoteId, Plan, StepId};

/// How many edits are kept for undo; the oldest goes first.
pub const UNDO_DEPTH: usize = 50;

/// An edit as undo keeps it: what to call it, and what it runs together
/// with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// A short name for it, for the operator: "Remove step".
    pub label: Cow<'static, str>,
    /// Edits one after another with the same merge are undone as one.
    pub merge: Option<Merge>,
}

impl Edit {
    /// An edit undone by itself.
    pub fn new(label: impl Into<Cow<'static, str>>) -> Edit {
        Edit {
            label: label.into(),
            merge: None,
        }
    }

    /// The same, undone together with the edits right before and after
    /// it that have this merge too.
    pub fn merging(mut self, merge: Merge) -> Edit {
        self.merge = Some(merge);
        self
    }
}

/// What edits that run together are of. Edits one after another with
/// the same one are undone as one, until another edit, an undo or a
/// [`seal`](History::seal) comes between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Merge {
    /// Typing in, or pressing on, one step's fields.
    Step(StepId),
    /// Writing in one note.
    Note(NoteId),
    /// Typing the plan's name.
    Title,
    /// Typing the plan's start time.
    Starts,
    /// Typing or stepping the plan's target.
    Target,
    /// Pulling something across the plan, from press to release.
    Gesture,
}

/// A state of the plan kept for undo or redo.
#[derive(Debug, Clone)]
struct Kept {
    plan: Plan,
    /// The edit that leaves this state (on the undo side) or comes to it
    /// (on the redo side).
    label: Cow<'static, str>,
    /// The revision the plan had in this state.
    revision: u64,
}

/// The plans kept for undo and redo, and which revision is saved. See
/// the [module](self).
#[derive(Debug, Clone, Default)]
pub struct History {
    undo: VecDeque<Kept>,
    redo: Vec<Kept>,
    /// The revision of the state last saved, or `None` when no state
    /// still known is.
    saved: Option<u64>,
    /// The merge of the newest edit kept, while edits can still join it.
    merging: Option<Merge>,
    /// How many edits have been made, merged ones too.
    edits: u64,
}

impl History {
    /// What the next undo takes back, by name.
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.back().map(|kept| kept.label.as_ref())
    }

    /// What the next redo does again, by name.
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|kept| kept.label.as_ref())
    }

    /// How many edits can be undone.
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// How many undone edits can be done again.
    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// The plan before the newest edit kept: what an undo goes back to.
    pub fn before_last(&self) -> Option<&Plan> {
        self.undo.back().map(|kept| &kept.plan)
    }

    /// A count that goes up with every edit made, one merged into the
    /// one before it too: two readings the same say no edit came between.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    /// The revision saved, if any state still known is.
    pub fn saved(&self) -> Option<u64> {
        self.saved
    }

    /// Whether the plan at `revision` is other than the one saved.
    pub fn is_dirty(&self, revision: u64) -> bool {
        self.saved != Some(revision)
    }

    /// Ends the run of merged edits: the next edit is undone by itself.
    pub fn seal(&mut self) {
        self.merging = None;
    }

    /// The newest edit runs together with the edits after it that have
    /// `merge`, as if it had had it: a note made, then written in.
    pub fn continue_as(&mut self, merge: Merge) {
        if !self.undo.is_empty() {
            self.merging = Some(merge);
        }
    }

    /// The plan at `revision` is the one saved.
    pub(crate) fn mark_saved(&mut self, revision: u64) {
        self.saved = Some(revision);
    }

    /// No state of the plan known here is saved.
    pub(crate) fn forget_saved(&mut self) {
        self.saved = None;
    }

    /// Forgets every edit: another plan came in, at `revision`, saved.
    pub(crate) fn restart(&mut self, revision: u64) {
        let edits = self.edits;
        *self = History {
            saved: Some(revision),
            edits,
            ..History::default()
        };
    }

    /// Keeps `edit`, which took the plan from `was` at `was_at` to `now`
    /// at `now_at`. One that merges with the newest kept joins it; where
    /// that leaves the plan as it was before them (`same` says), they
    /// are gone.
    pub(crate) fn record(
        &mut self,
        (was, was_at): (Plan, u64),
        (now, now_at): (&Plan, u64),
        edit: &Edit,
        same: impl Fn(&Plan, &Plan) -> bool,
    ) {
        self.edits += 1;
        self.redo.clear();
        let joins = edit.merge.is_some() && edit.merge == self.merging;
        // The run keeps the name of the edit it began with.
        if let Some(newest) = self.undo.back_mut().filter(|_| joins) {
            if same(&newest.plan, now) {
                // Undone by hand: as if none of them had been made.
                let gone = self.undo.pop_back().map(|kept| kept.revision);
                if gone.is_some() && gone == self.saved {
                    self.saved = Some(now_at);
                }
                self.merging = None;
            }
            return;
        }
        if self.undo.len() == UNDO_DEPTH {
            self.undo.pop_front();
        }
        self.undo.push_back(Kept {
            plan: was,
            label: edit.label.clone(),
            revision: was_at,
        });
        self.merging = edit.merge;
    }

    /// Takes the newest edit back from `now`, at `now_at`: the plan to
    /// put in its place and the edit's name. Call
    /// [`arrived`](Self::arrived) with the revision it is put in at.
    pub(crate) fn undo(
        &mut self,
        now: Plan,
        now_at: u64,
    ) -> Option<(Plan, u64, Cow<'static, str>)> {
        let kept = self.undo.pop_back()?;
        self.redo.push(Kept {
            plan: now,
            label: kept.label.clone(),
            revision: now_at,
        });
        self.merging = None;
        Some((kept.plan, kept.revision, kept.label))
    }

    /// Does the newest edit undone again, from `now` at `now_at`: as
    /// [`undo`](Self::undo).
    pub(crate) fn redo(
        &mut self,
        now: Plan,
        now_at: u64,
    ) -> Option<(Plan, u64, Cow<'static, str>)> {
        let kept = self.redo.pop()?;
        self.undo.push_back(Kept {
            plan: now,
            label: kept.label.clone(),
            revision: now_at,
        });
        self.merging = None;
        Some((kept.plan, kept.revision, kept.label))
    }

    /// The state that was at `was_at` is back, at `now_at`: saved if it
    /// was.
    pub(crate) fn arrived(&mut self, was_at: u64, now_at: u64) {
        if self.saved == Some(was_at) {
            self.saved = Some(now_at);
        }
    }

    /// Changes every plan kept with `f` too: a change that is not an edit
    /// ([`Session::amend`](crate::Session::amend)) holds whatever is
    /// undone or done again.
    pub(crate) fn amend(&mut self, f: &impl Fn(&mut Plan)) {
        for kept in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            f(&mut kept.plan);
        }
    }
}
