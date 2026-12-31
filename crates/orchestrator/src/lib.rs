//! The order of things.
//!
//! A [`Plan`] is what you prepare before the event: an ordered list of
//! [`Step`]s. A step either shows something concrete ([`Action::Show`]),
//! reserves a slot where you'll search live ([`Action::Live`]), blanks the
//! screen ([`Action::Blank`]), is just a reminder for you ([`Action::Note`])
//! or starts a section ([`Action::Section`]). Sections are one level deep:
//! a section holds every step up to the next one.
//!
//! A [`Session`] walks a plan: a cursor over the steps, and the plan's
//! edits kept for undo. Planned and live work can be mixed freely: showing
//! something off-plan never loses your place.
//!
//! A [`Show`] is a service as it was performed: an append-only log of what
//! was taken, moved, paused and edited, kept as a file as it happens, from
//! which where the service is, where "back to the plan" goes and the
//! service's own copy of the plan are all worked out.
//!
//! [`timing`] lays the plan out in time: when each section and step comes,
//! and how each section keeps to its budget.
//!
//! This crate knows nothing about screens; the engine connects it to the stage.

mod history;
mod plan;
mod session;
#[cfg_attr(
    test,
    allow(clippy::disallowed_methods, reason = "a test moves a show's log")
)]
mod show;
pub mod timing;

pub use history::{Edit, History, Merge, UNDO_DEPTH};
pub use plan::{
    Action, CURRENT_SCHEMA_VERSION, Fade, FileStamp, Layout, Meets, Picture, Plan, PlanCommand,
    PlanCommandError, PlanDelta, PlanError, SectionLoop, Step, StepId, StepSound, write_whole,
};
pub use session::Session;
pub use show::{
    Answer, BadLine, EventKind, Format, LineError, LookOf, Opening, Origin, PlanRef, Position,
    ReadReport, Recording, Refused, SHOW_FORMAT_VERSION, Show, ShowError, ShowEvent, ShowId,
    ShowStore, Spot, Take, Unfinished,
};
pub use timing::Coming;
