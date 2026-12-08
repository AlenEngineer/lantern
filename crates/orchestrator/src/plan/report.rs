//! What settling a plan changed: [`SettleReport`].

use crate::note::NoteId;

#[cfg(doc)]
use super::Plan;
use super::{SpanId, StepId};

/// A section [`Plan::settle`] moved out, because it was further in than
/// the sections around it allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DepthClamped {
    /// The section's heading.
    pub section: StepId,
    /// How far in it was.
    pub from: u8,
    /// How far in it is now.
    pub to: u8,
}

/// A section's last row that [`Plan::settle`] took away, because the
/// section no longer held it: it was gone, moved before the heading, or
/// past where the section ends. The section runs on now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastCleared {
    /// The section's heading.
    pub section: StepId,
    /// The last row it had.
    pub was: StepId,
}

/// Why [`Plan::settle`] took a span away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanDropped {
    /// What it was over is gone from the plan.
    Missing,
    /// It came once, in the plan's order, and waiting: it did nothing.
    Usual,
    /// A loop or drawn order left half over an older one.
    HalfOver,
    /// A join over steps left with a single step.
    Alone,
}

/// A span [`Plan::settle`] took away, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DroppedSpan {
    /// The span.
    pub span: SpanId,
    /// Why it went.
    pub why: SpanDropped,
}

/// What [`Plan::settle`] changed to keep every section and span where it
/// can be. Empty when the plan was settled already. Each list is in the
/// order the changes were made; a report gathered over several settles
/// ([`absorb`](SettleReport::absorb)) lists them all, earliest first.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SettleReport {
    /// Sections moved out to the deepest their place allows.
    pub depths: Vec<DepthClamped>,
    /// Sections whose last row was taken away.
    pub lasts: Vec<LastCleared>,
    /// Spans from step to step whose two ends had swapped places, put
    /// back in the plan's order.
    pub turned: Vec<SpanId>,
    /// Drawn orders that a heading came among, made the plan's order
    /// again.
    pub flattened: Vec<SpanId>,
    /// Spans taken away.
    pub dropped: Vec<DroppedSpan>,
    /// Notes taken away because nothing they were on is left.
    pub notes: Vec<NoteId>,
}

impl SettleReport {
    /// Whether settling changed nothing.
    pub fn is_empty(&self) -> bool {
        self.depths.is_empty()
            && self.lasts.is_empty()
            && self.turned.is_empty()
            && self.flattened.is_empty()
            && self.dropped.is_empty()
            && self.notes.is_empty()
    }

    /// Adds what a later settle changed to this report.
    pub fn absorb(&mut self, later: SettleReport) {
        self.depths.extend(later.depths);
        self.lasts.extend(later.lasts);
        self.turned.extend(later.turned);
        self.flattened.extend(later.flattened);
        self.dropped.extend(later.dropped);
        self.notes.extend(later.notes);
    }
}

/// Where a plan gathers what its settles change while a command runs
/// on it ([`Plan::recorded`]). Never saved, and never makes two plans
/// unequal: it is about how the plan came to be, not what it is.
#[derive(Debug, Default, Clone)]
pub(super) struct Recorder(pub(super) Option<SettleReport>);

impl PartialEq for Recorder {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
