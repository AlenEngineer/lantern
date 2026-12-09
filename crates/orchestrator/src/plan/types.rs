use std::fmt;

use serde::{Deserialize, Serialize};

#[cfg(doc)]
use super::Plan;
use super::StepId;

/// How many colours sections are told apart by.
pub const COLORS: u8 = 6;

/// The colour a section takes that has none of its own: its own by where
/// it is, `nth` section of the plan, going round; else the next after
/// that none of `near` has, the sections next to it and round it. So a
/// colour given to one never moves the others, unless they would match.
pub fn next_color(nth: usize, near: &[u8]) -> u8 {
    let from = (nth % usize::from(COLORS)) as u8;
    (0..COLORS)
        .map(|n| (from + n) % COLORS)
        .find(|slot| !near.contains(slot))
        .unwrap_or(from)
}

/// The furthest in a section sits: three levels of section in all.
pub const DEEPEST: u8 = 2;

/// How many times a step, a span of steps or the plan comes before the
/// plan moves past it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    /// Once: the usual.
    #[default]
    Once,
    /// This many times in all.
    Times(u16),
    /// Until the operator goes somewhere else.
    Forever,
    /// Again while it is before this time of day. How it ends when the
    /// time comes is [`Flow::ends`].
    Until(crate::timing::TimeOfDay),
}

/// How something that comes again until a time of day ends when that
/// time comes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// Once round is finished first: it ends at the time or after it,
    /// with nothing cut short.
    #[default]
    Round,
    /// The step that is on is finished, and the rest of the round is
    /// left out.
    Step,
    /// There and then: what is on is cut off.
    Sharp,
}

impl Ending {
    fn is_round(&self) -> bool {
        *self == Ending::Round
    }
}

/// How a step, a span of steps or the plan moves: how often it comes,
/// and for a span or the plan, in what order its steps do and whether
/// they wait for the operator. None of it carries down: it is about the
/// one thing it is set on.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flow {
    /// How many times it comes.
    #[serde(skip_serializing_if = "Repeat::is_once")]
    pub repeat: Repeat,
    /// Its steps come in an order drawn afresh each time round.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shuffle: bool,
    /// How it ends, coming again until a time of day.
    #[serde(skip_serializing_if = "Ending::is_round")]
    pub ends: Ending,
    /// Its steps go on by themselves, without the operator: a join. Over
    /// steps, each but the last goes on into the step after it, and the
    /// last waits unless something else joins it on. Attached to a
    /// section, every step the section holds goes on, the last too; and
    /// the plan's, every step. A step's own is never joined: a step goes
    /// on by being in a join ([`Plan::goes_on`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub joined: bool,
}

impl Repeat {
    fn is_once(&self) -> bool {
        *self == Repeat::Once
    }

    /// How many times it comes, for adding up how long a plan takes: a
    /// repeat with no number to it counts once, and is [`open`].
    ///
    /// [`open`]: Repeat::open
    pub fn times(self) -> u32 {
        match self {
            Repeat::Times(times) => u32::from(times.max(1)),
            Repeat::Once | Repeat::Forever | Repeat::Until(_) => 1,
        }
    }

    /// Whether how often it comes isn't a number: until the operator
    /// goes elsewhere, or until a time.
    pub fn open(self) -> bool {
        matches!(self, Repeat::Forever | Repeat::Until(_))
    }
}

impl Flow {
    /// Once, in order and waiting: nothing to keep.
    pub fn is_usual(&self) -> bool {
        *self == Flow::default()
    }

    /// Whether it changes the order its steps come in: they come again,
    /// or in a drawn order. A join alone does not: its steps come as
    /// they would, without waiting.
    pub fn shapes(&self) -> bool {
        self.repeat != Repeat::Once || self.shuffle
    }
}

/// Identifies a span within its plan. Stays the same as its steps move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SpanId(pub(crate) u64);

impl fmt::Display for SpanId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "~{}", self.0)
    }
}

/// What a span is laid over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Over {
    /// From one step to another, and all that is between them wherever
    /// they move to. Neither is a section's heading.
    Steps {
        /// The first of them, as the plan runs.
        first: StepId,
        /// The last of them.
        last: StepId,
    },
    /// Everything the section with this heading holds, whatever that
    /// comes to be: a step put into the section later is in the span.
    Section(StepId),
}

/// A loop, a drawn order or a join laid over a run of the plan's steps.
/// The plan is one sequence of steps, and its sections only name parts
/// of it: a span is what has some of them come again, in an order drawn
/// afresh, or go on by themselves one into the next. See
/// [`Plan::loop_over`] for the limits loops and drawn orders keep to; a
/// join keeps to none, and may lie across any other span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    /// Stable id.
    pub id: SpanId,
    /// The steps it is over.
    pub over: Over,
    /// How often they come, in what order, and whether they wait.
    pub flow: Flow,
}

impl Span {
    /// Whether its steps come again: a loop.
    pub fn is_loop(&self) -> bool {
        self.flow.repeat != Repeat::Once
    }

    /// Whether its steps come in an order drawn afresh each time round.
    pub fn is_drawn(&self) -> bool {
        self.flow.shuffle
    }

    /// Whether its steps go on by themselves: a join.
    pub fn is_joined(&self) -> bool {
        self.flow.joined
    }

    /// A join over steps and nothing else: one that goes along with its
    /// steps, is cut in two where one waits, and is one with any other
    /// such join it shares a step with.
    pub(super) fn is_bare_join(&self) -> bool {
        self.flow.joined && !self.flow.shapes() && matches!(self.over, Over::Steps { .. })
    }
}

/// What a [`Flow`] is set on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlowOf {
    /// The whole plan.
    Plan,
    /// A step by itself. For a section's heading, the span attached to
    /// that section: everything it holds.
    Step(StepId),
    /// A span.
    Span(SpanId),
}

impl From<Option<StepId>> for FlowOf {
    /// A step, or the plan for `None`.
    fn from(of: Option<StepId>) -> Self {
        of.map_or(FlowOf::Plan, FlowOf::Step)
    }
}

impl From<StepId> for FlowOf {
    fn from(id: StepId) -> Self {
        FlowOf::Step(id)
    }
}

impl From<SpanId> for FlowOf {
    fn from(id: SpanId) -> Self {
        FlowOf::Span(id)
    }
}

/// What drawing a loop by hand did: see [`Plan::loop_by_hand`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looped {
    /// A new loop, of its own.
    Made(SpanId),
    /// One that was there, now round more steps.
    Grown(SpanId),
}

/// What drawing an order by hand did: see [`Plan::draw_over`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawn {
    /// A new order, of its own.
    Made(SpanId),
    /// One that was there, now over more steps: it took in what it met.
    Grown(SpanId),
    /// A part of one that was there was rubbed out.
    Rubbed,
}

/// Why a span can't be where it was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SpanError {
    /// A step, a section or a span it names isn't in the plan.
    #[error("that is no longer in the plan")]
    Missing,
    /// A loop or a join needs two steps, and a drawn order three.
    #[error("too few steps: a loop or a join is over two or more, a drawn order three or more")]
    TooFew,
    /// A drawn order stays in one section: no heading, nor where a
    /// section ends, comes among its steps.
    #[error("a drawn order can't cross a section's heading or end")]
    AcrossHeading,
    /// It would take in a part of the span it names: two spans are
    /// apart, or one is wholly in the other.
    #[error("it would cut another loop or drawn order ({0}) in two")]
    HalfOver(SpanId),
}

/// Why a section can't be laid where it was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BracketError {
    /// A step or a section it names isn't in the plan, or isn't a section
    /// where one is wanted.
    #[error("that is no longer in the plan")]
    Missing,
    /// The last row asked for comes before the section's heading.
    #[error("a section can't end before its heading")]
    EndsBefore,
    /// It would take in a part of this section: two sections are apart,
    /// or one is wholly in the other.
    #[error("it would cut a section ({0}) in two")]
    HalfOver(StepId),
    /// A section would be further in than [`DEEPEST`].
    #[error("sections go no more than three deep")]
    TooDeep,
    /// A drawn order would have a heading or a section's end among its
    /// steps, which would end it.
    #[error("it would cut a drawn order ({0})")]
    Cuts(SpanId),
}

/// Why sections can't be laid out as asked, inside the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Misfit {
    /// A section would end before its heading.
    Backwards,
    /// Of these two sections, the second would start in the first and
    /// end after it.
    Half(StepId, StepId),
    /// A section would be further in than [`DEEPEST`].
    Deep,
}

impl Misfit {
    /// As a [`BracketError`], naming the section other than `own` where
    /// two would be half over each other.
    pub(super) fn about(self, own: StepId) -> BracketError {
        match self {
            Misfit::Backwards => BracketError::EndsBefore,
            Misfit::Half(outer, inner) if outer == own => BracketError::HalfOver(inner),
            Misfit::Half(outer, _) => BracketError::HalfOver(outer),
            Misfit::Deep => BracketError::TooDeep,
        }
    }
}

/// Where carried steps land: see [`Plan::carry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Place {
    /// Where among the rows that stay, as [`Plan::move_steps`] takes it:
    /// they go in before the row at this index once they are taken out
    /// (clamped to the end).
    pub index: usize,
    /// The section they land in: `None` for the plan's own level. Where
    /// a section ends at `index`, this says whether they go in at its
    /// end or after it ([`Plan::landings`] lists which can be). A
    /// section that holds nothing is landed in this way too.
    pub section: Option<StepId>,
}

/// What a carry does to the loops, drawn orders and joins it meets:
/// which key is held while carrying. See [`Plan::carry`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Carry {
    /// No key: the steps go only where no span is crossed.
    #[default]
    Whole,
    /// Ctrl: the steps leave every span they cross, and take along the
    /// ones wholly among them.
    CutLoose,
    /// Alt: as [`CutLoose`](Carry::CutLoose), and the spans wholly among
    /// them are taken away: they come once, in order, and wait for the
    /// operator unless they land inside a join.
    Stripped,
}

/// What a carry did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Carried {
    /// The steps carried, in their new order.
    pub steps: Vec<StepId>,
    /// The loops, drawn orders and joins they were cut loose from.
    pub left: Vec<SpanId>,
    /// The spans no longer in the plan: taken away, or left with too few
    /// steps.
    pub gone: Vec<SpanId>,
}

/// Why steps can't be carried where they were asked to go.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CarryError {
    /// A step it names isn't in the plan, or it names none.
    #[error("that is no longer in the plan")]
    Missing,
    /// It names a section's heading: a section is moved with all it
    /// holds by [`Plan::move_group`].
    #[error("a section ({0}) moves with all it holds, not as a step")]
    Heading(StepId),
    /// The section asked for can't be landed in there.
    #[error("they can't land in that section there")]
    Nowhere,
    /// Carried whole, they would cross these loops, drawn orders and
    /// joins.
    #[error("they would leave a loop, a drawn order or a join behind")]
    Crosses(Vec<SpanId>),
}
