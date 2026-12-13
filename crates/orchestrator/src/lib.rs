//! The order of things.
//!
//! A [`Plan`] is what you prepare before the event: an ordered list of
//! [`Step`]s. A step either shows something concrete ([`Action::Show`]),
//! reserves a slot where you'll search live ([`Action::Live`]), blanks the
//! screen ([`Action::Blank`]) or is just a reminder for you ([`Action::Note`]).
//!
//! A [`Session`] walks a plan: a cursor over the steps, and how many
//! times round each thing that comes again has gone. Planned and live
//! work can be mixed freely: showing something off-plan never loses your
//! place.
//!
//! A [`Show`] is a service as it was performed: an append-only log of what
//! was taken, moved, paused and edited, kept as a file as it happens, from
//! which where the service is, where "back to the plan" goes and the
//! service's own copy of the plan are all worked out.
//!
//! [`Action::Section`] markers split a plan into parts with a time budget,
//! and [`timing`] reports how each part is keeping to it. Sections only
//! name parts: what comes again, or in an order drawn afresh, is a
//! [`Span`] laid over some of the steps.
//!
//! Two things are worked out here for whoever shows them: [`fill`] chooses
//! what could go into a section, and a [`Rehearsal`] walks a plan on a
//! clock of its own.
//!
//! This crate knows nothing about screens; the engine connects it to the stage.

pub mod fill;
mod history;
mod note;
mod plan;
mod rehearse;
mod session;
mod show;
pub mod timing;

pub use history::{Edit, History, Merge, UNDO_DEPTH};
pub use note::{Note, NoteId, NoteOn};
pub use plan::{
    Action, BracketError, COLORS, CURRENT_SCHEMA_VERSION, Carried, Carry, CarryError, DEEPEST,
    DepthClamped, Drawn, DroppedSpan, Ending, Fade, Flow, FlowOf, LEGACY_SCHEMA_VERSION,
    LastCleared, Layout, Looped, Meets, Over, Picture, Place, Plan, PlanCommand, PlanCommandError,
    PlanDelta, PlanEffect, PlanError, Repeat, SettleReport, Span, SpanDropped, SpanError, SpanId,
    Step, StepId, StepSound,
};
pub use rehearse::Rehearsal;
pub use session::{Coming, Session};
pub use show::{
    Answer, BadLine, EventKind, Format, Listed, Origin, PlanRef, Position, ReadReport, Recording,
    Refused, SHOW_FORMAT_VERSION, Show, ShowEntry, ShowError, ShowEvent, ShowId, ShowStore, Spot,
    Take,
};
