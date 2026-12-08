//! Dragging into and about the plan: what a drag carries, where it is
//! aimed, and the one [`PlanCommand`] letting go makes.
//!
//! Whatever is carried (files of the library or results of a search, a
//! step the library always has, a folder of the library, rows of the
//! plan or a section with all it holds) is a [`DragPayload`]. Where it
//! would land is a [`DropTarget`], read off the list as it was last laid
//! out ([`aim`]); and the two together say what letting go does
//! ([`resolve_drop`]): a command for the plan, or why there is none.
//!
//! A step moves alone; a section brings its steps. While rows of the plan
//! are carried they leave the list and a gap opens where they'd land, so
//! positions of a move count the plan *without* them (the "rest").
//!
//! Up and down say where, and the row under the pointer how far in. Over
//! a section's header, a section lands before that section at its level,
//! or goes into it first; among steps it is in the section that holds
//! them. ← and → move it a level out or in. Moving sideways changes
//! nothing, and a section carried never takes in the sections after it.
//! A step has no such choice: it is in whatever section it lands under.
//!
//! One sound carried over the middle of a still's row plays with it
//! ([`DropTarget::OntoStep`]); over the row's edges it goes in above or
//! under it as a step of its own.

use std::sync::Arc;

use iced::{Point, Rectangle};
use lantern_engine::{
    Action, CarryError, DEEPEST, FolderPath, Kind, Place, Plan, PlanCommand, PlanCommandError,
    PlanEffect, Resource, SpanId, Step, StepId, StepSound,
};

use crate::plan::edit::{NewStep, takes_sound};
use crate::plan::track::{Key, Places};

/// Which half of a row the pointer is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Half {
    Upper,
    Lower,
}

/// What is carried, taken as it was when the button went down.
#[derive(Debug, Clone, PartialEq)]
pub enum DragPayload {
    /// Files of the library or results of a search: one at least, in the
    /// order they were listed. Each goes in as a step that shows it.
    Resources(Vec<Arc<Resource>>),
    /// A step the library always has.
    NewStep(NewStep),
    /// A folder of the library and the files under it, in the tree's
    /// order: it goes in as a section named for it that holds them.
    Folder {
        folder: FolderPath,
        items: Vec<Arc<Resource>>,
    },
    /// Steps of the plan, in the plan's order.
    PlanRows(Vec<StepId>),
    /// A section of the plan, by its header, with all it holds.
    PlanSection(StepId),
}

/// Where what is carried was picked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DragSource {
    Library,
    Search,
    Plan,
}

impl DragPayload {
    /// The rows of `plan` it takes out of the list while it is carried:
    /// none for what comes into the plan from outside it.
    pub fn carried(&self, plan: &Plan) -> Vec<StepId> {
        match self {
            DragPayload::PlanRows(ids) => plan
                .steps()
                .iter()
                .map(|step| step.id)
                .filter(|id| ids.contains(id))
                .collect(),
            DragPayload::PlanSection(section) => plan.carried(*section),
            _ => Vec::new(),
        }
    }

    /// The one sound it is, where it is one: what can play with a step.
    pub fn sound(&self) -> Option<&Arc<Resource>> {
        match self {
            DragPayload::Resources(files) if files.len() == 1 => {
                files.first().filter(|file| file.kind == Kind::Audio)
            }
            _ => None,
        }
    }

    /// How many rows letting it go into the plan puts in.
    pub fn rows(&self) -> usize {
        match self {
            DragPayload::Resources(files) => files.len(),
            DragPayload::NewStep(_) => 1,
            DragPayload::Folder { items, .. } => 1 + items.len(),
            DragPayload::PlanRows(ids) => ids.len(),
            DragPayload::PlanSection(_) => 1,
        }
    }

    /// What it goes by while it is held. Files say the first's name, a
    /// folder how many files come with it: `Sem-Consagración (7)`. Rows
    /// of `plan` say the first's name and how many more; a section how
    /// many steps it brings.
    pub fn title(&self, plan: &Plan) -> String {
        let name = |id: &StepId| plan.get(*id).map_or_else(String::new, |s| s.label.clone());
        match self {
            DragPayload::Resources(files) => files
                .first()
                .map_or_else(String::new, |file| file.title.clone()),
            DragPayload::NewStep(new) => new.step().0.to_string(),
            DragPayload::Folder { folder, items } => {
                format!("{} ({})", folder.name(), items.len())
            }
            DragPayload::PlanRows(ids) => match (ids.first(), ids.len()) {
                (None, _) => String::new(),
                (Some(first), 1) => name(first),
                (Some(first), n) => format!("{} + {}", name(first), n - 1),
            },
            DragPayload::PlanSection(section) => {
                let steps = plan
                    .carried(*section)
                    .iter()
                    .filter(|id| plan.get(**id).is_some_and(|step| !step.is_section()))
                    .count();
                match steps {
                    0 => format!("{} · empty", name(section)),
                    1 => format!("{} · 1 step", name(section)),
                    n => format!("{} · {n} steps", name(section)),
                }
            }
        }
    }

    /// The steps letting it go puts in the plan, in their order, as
    /// [`Step::new`] makes them: none for rows already in it. A folder's
    /// are its files; its section's heading is the command's own.
    pub fn steps(&self) -> Vec<Step> {
        let shown = |file: &Arc<Resource>| {
            let resource = (**file).clone();
            Step::new(file.title.clone(), Action::Show { resource })
        };
        match self {
            DragPayload::Resources(files) => files.iter().map(shown).collect(),
            DragPayload::NewStep(new) => {
                let (label, action) = new.step();
                vec![Step::new(label, action)]
            }
            DragPayload::Folder { items, .. } => items.iter().map(shown).collect(),
            DragPayload::PlanRows(_) | DragPayload::PlanSection(_) => Vec::new(),
        }
    }
}

/// How far in a heading sits.
fn heading(step: &Step) -> Option<u8> {
    step.depth()
}

/// Whether landing at `at` among `rest` is among steps: a step comes
/// right after it.
fn among(rest: &[&Step], at: usize) -> bool {
    rest.get(at).is_some_and(|step| heading(step).is_none())
}

/// How far in a step's row is drawn, landing at `at` among `rest`: one
/// further than the section it lands under.
pub fn level_at(rest: &[&Step], at: usize) -> u8 {
    rest[..at.min(rest.len())]
        .iter()
        .rev()
        .find_map(|step| heading(step))
        .map_or(0, |depth| depth + 1)
}

/// How far the pointer moves before a press on a plan row becomes a
/// drag.
const SLOP: f32 = 5.0;

/// How far it moves before a press on the library or a search result
/// becomes one.
const OUTSIDE_SLOP: f32 = 6.0;

/// Where something let go over the plan would land, said by what is
/// there and not by a number: it holds while the rows move under the
/// pointer to make room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropTarget {
    /// The plan has nothing in it: it is its first step.
    EmptyPlan,
    /// Above this row.
    Before(StepId),
    /// Under this step.
    After(StepId),
    /// In this section, first: under its header, or on the place of one
    /// that holds nothing.
    IntoSection(StepId),
    /// Under every row, in the room the pane has left.
    EndOfPlan,
    /// On this step itself: a sound carried there plays with it, and no
    /// place opens.
    OntoStep(StepId),
}

impl DropTarget {
    /// Where that is in `plan`, as an index new steps are put in at.
    /// `None` once the row it names is gone, and on a step itself.
    #[cfg(test)]
    pub fn index(self, plan: &Plan) -> Option<usize> {
        let rows: Vec<&Step> = plan.steps().iter().collect();
        self.index_in(&rows)
    }

    /// Where that is among `rows`: the plan, or the rows of it that stay
    /// while some are carried.
    pub fn index_in(self, rows: &[&Step]) -> Option<usize> {
        let at = |id: StepId| rows.iter().position(|step| step.id == id);
        match self {
            DropTarget::EmptyPlan => Some(0),
            DropTarget::Before(id) => at(id),
            DropTarget::After(id) => at(id).map(|at| at + 1),
            DropTarget::IntoSection(id) => {
                at(id).filter(|at| rows[*at].is_section()).map(|at| at + 1)
            }
            DropTarget::EndOfPlan => Some(rows.len()),
            DropTarget::OntoStep(_) => None,
        }
    }

    /// The section it names to go into: there, even where that section
    /// ends shut and a number alone would put it after it.
    pub fn section(self) -> Option<StepId> {
        match self {
            DropTarget::IntoSection(id) => Some(id),
            _ => None,
        }
    }

    /// The level the row it names asks a section carried there to be
    /// at, among `rows`: a header's own above it, one further in under
    /// it. Over a step, none.
    fn asks(self, rows: &[&Step]) -> Option<u8> {
        let depth = |id: StepId| {
            rows.iter()
                .find(|step| step.id == id)
                .and_then(|s| heading(s))
        };
        match self {
            DropTarget::Before(id) => depth(id),
            DropTarget::IntoSection(id) => depth(id).map(|depth| depth + 1),
            _ => None,
        }
    }
}

/// A row of the plan's list that something can land by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Row {
    /// A step's row, or a section's header.
    Whole(StepId),
    /// The place of a section with nothing in it.
    Place(StepId),
}

/// The plan's list as it was last laid out, in the dashboard window's own
/// space: the part of it in sight, and each row there is, top to bottom.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frames {
    /// The list as far as it shows: letting go outside it lands nowhere.
    pub view: Rectangle,
    pub rows: Vec<(Row, Rectangle)>,
    /// The place that is open for what is carried, while one is.
    pub gap: Option<Rectangle>,
    /// The place that is closing where what is carried was aimed before.
    pub closing: Option<Rectangle>,
    /// Where what is carried would land now: what the open place is for.
    pub aimed: Option<DropTarget>,
    /// What lies over the list, such as the search's panel: letting go
    /// on it lands nowhere.
    pub covered: Option<Rectangle>,
}

impl Frames {
    /// Reads them off `places`, for the `rows` the list was last built
    /// with, in their order, scrolled `scrolled` down. The rows are named
    /// because a place once said is never taken back: a step folded away
    /// still has the one it had. `None` until the list has been drawn.
    pub fn read(places: &Places, rows: &[Key], scrolled: f32) -> Option<Frames> {
        let places = places.borrow();
        let view = *places.get(&Key::PlanView)?;
        // The list is told nothing once its rows fit in it: then it is at
        // its top, whatever it was last told.
        let most = places
            .get(&Key::Canvas)
            .map_or(f32::MAX, |all| (all.height - view.height).max(0.0));
        let scrolled = scrolled.max(0.0).min(most);
        let seen = |key: &Key| {
            let at = *places.get(key)?;
            Some(Rectangle {
                y: at.y - scrolled,
                ..at
            })
        };
        let listed = |key: Key| rows.contains(&key).then(|| seen(&key)).flatten();
        Some(Frames {
            view,
            gap: listed(Key::Gap),
            closing: listed(Key::Closing),
            aimed: None,
            covered: None,
            rows: rows
                .iter()
                .filter_map(|key| {
                    let row = match *key {
                        Key::Whole(id) => Row::Whole(id),
                        Key::Place(id) => Row::Place(id),
                        _ => return None,
                    };
                    Some((row, seen(key)?))
                })
                .collect(),
        })
    }

    /// The same, with what is carried aimed at `aimed` now.
    pub fn aimed_at(self, aimed: Option<DropTarget>) -> Frames {
        Frames { aimed, ..self }
    }

    /// The same, with `covered` lying over the list.
    pub fn covered_by(self, covered: Option<Rectangle>) -> Frames {
        Frames { covered, ..self }
    }

    /// The open and the closing place, top first: the room each takes
    /// out of the list that is not a row of it.
    fn gaps(&self) -> Vec<Rectangle> {
        let mut gaps: Vec<Rectangle> = self
            .gap
            .into_iter()
            .chain(self.closing)
            .filter(|gap| gap.height > 0.0)
            .collect();
        gaps.sort_by(|a, b| a.y.total_cmp(&b.y));
        gaps
    }

    /// How far up `y` is in the list as it would be with no place open
    /// or closing in it: every place above it taken out, and one it is
    /// in shut to its top.
    fn rest_y(&self, gaps: &[Rectangle], y: f32) -> f32 {
        gaps.iter()
            .map(|gap| (y - gap.y).clamp(0.0, gap.height))
            .fold(y, |y, room| y - room)
    }
}

/// How tall the edges of a row are that a sound let go on goes in above
/// or under it, and not on it: a quarter of the row, but no less than 8
/// and no more than 16.
pub fn edge_band(height: f32) -> f32 {
    (height * 0.25).clamp(8.0, 16.0)
}

/// Where something let go at `cursor` would land among `rest`, the rows
/// of the plan that stay while it is carried, by where they are in
/// `frames`: nowhere outside the list or on what covers it; in a plan
/// with nothing in it, its first step; on a row, above or under it by the
/// half the pointer is on, and under a section's header or on its empty
/// place, in that section; in the room between two rows, by the nearer
/// of them; under them all, at the plan's end. On a step that what is
/// carried can be put `onto`, its middle is onto it, and only its edges
/// ([`edge_band`]) above or under it.
///
/// The rows are read as they would be with no place open for what is
/// carried, or closing behind it: the room either takes is taken out of
/// the rows under it, and of the pointer, so the place opening under the
/// pointer does not move what it is aimed at. Over the place open for it
/// it stays where it is aimed. Only how far down the pointer is counts:
/// the list is one column.
pub fn aim(
    cursor: Point,
    frames: &Frames,
    rest: &[&Step],
    onto: &dyn Fn(StepId) -> bool,
) -> Option<DropTarget> {
    if !frames.view.contains(cursor) || frames.covered.is_some_and(|over| over.contains(cursor)) {
        return None;
    }
    if rest.is_empty() {
        return Some(DropTarget::EmptyPlan);
    }
    if let Some(aimed) = frames.aimed.filter(|aimed| match aimed {
        DropTarget::OntoStep(_) => false,
        aimed => aimed.index_in(rest).is_some(),
    }) && frames.gap.is_some_and(|gap| gap.contains(cursor))
    {
        return Some(aimed);
    }
    let get = |id: StepId| rest.iter().find(|step| step.id == id);
    let section = |id: StepId| get(id).is_some_and(|step| step.is_section());
    let above = |row: Row| match row {
        Row::Whole(id) => DropTarget::Before(id),
        // Over an empty place is its section's header: in it either way.
        Row::Place(id) => DropTarget::IntoSection(id),
    };
    let under = |row: Row| match row {
        Row::Whole(id) if !section(id) => DropTarget::After(id),
        Row::Whole(id) | Row::Place(id) => DropTarget::IntoSection(id),
    };
    let gaps = frames.gaps();
    let y = frames.rest_y(&gaps, cursor.y);
    let rows = frames.rows.iter().filter(|(row, _)| match *row {
        Row::Whole(id) => get(id).is_some(),
        Row::Place(id) => section(id),
    });
    let mut last: Option<(Row, f32)> = None;
    for (row, at) in rows {
        let top = frames.rest_y(&gaps, at.y);
        let foot = top + at.height;
        if y < top {
            // Between two rows, where a place opens for what is carried:
            // either of them says the same place, so it stays open.
            return Some(match last {
                Some((before, end)) if y - end <= top - y => under(before),
                _ => above(*row),
            });
        }
        if y < foot {
            if let Row::Whole(id) = *row
                && !section(id)
                && onto(id)
            {
                let band = edge_band(at.height);
                return Some(if y < top + band {
                    DropTarget::Before(id)
                } else if y >= foot - band {
                    DropTarget::After(id)
                } else {
                    DropTarget::OntoStep(id)
                });
            }
            return Some(match y < top + at.height / 2.0 {
                true => above(*row),
                false => under(*row),
            });
        }
        last = Some((*row, foot));
    }
    Some(DropTarget::EndOfPlan)
}

/// What letting go does, besides the command it makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    /// New steps, or a section, go into the plan.
    Insert,
    /// Rows of the plan go somewhere else in it.
    Move,
    /// A sound plays with `step`, in place of the one it had where it
    /// `replaces` one.
    Attach { step: StepId, replaces: bool },
}

/// What letting go makes: one command for the plan, and what it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub command: PlanCommand,
    pub verb: Verb,
}

/// Why letting go there makes nothing. The plan is as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// It is over no place in the plan, or the row it was aimed at is
    /// gone.
    Nowhere,
    /// In a run, it is at or above the step the service is at.
    Behind,
    /// Let go where it was picked up: nothing would change.
    Unchanged,
    /// A folder with no files: a section of nothing is not put in.
    EmptyFolder,
    /// A section would be further in than sections go.
    TooDeep,
    /// The plan refuses the command: see [`PlanCommandError`]. A section
    /// that would cut a loop, a drawn order or a join says which in
    /// [`CarryError::Crosses`].
    Command(PlanCommandError),
}

impl Refusal {
    /// The spans letting go would cut, where that is why.
    pub fn cuts(&self) -> &[SpanId] {
        match self {
            Refusal::Command(PlanCommandError::Carry(CarryError::Crosses(spans))) => spans,
            Refusal::Command(PlanCommandError::Cuts(span)) => std::slice::from_ref(span),
            _ => &[],
        }
    }
}

/// What [`resolve_drop`] is told besides what is carried and where.
#[derive(Debug, Clone, Copy)]
pub struct DropCtx<'a> {
    /// The plan as it is.
    pub plan: &'a Plan,
    /// In a run, where the service is: only what is after it can change.
    pub reached: Option<usize>,
    /// How steps of the plan are carried, by the keys held.
    pub how: lantern_engine::Carry,
    /// How far in rows of the plan would land: for steps how far in
    /// their row is drawn, for a section its own depth. Of the sections
    /// that end where they land, they go in the one that says it.
    pub level: Option<u8>,
}

/// The section a folder's section lands in, let go at `at` in `plan`: in
/// the section named for it (`into`), or else in the one that holds the
/// row there now. A section that only ends at `at` is not that one: the
/// folder comes after it, beside it, and not inside it, so one folder let
/// go under another is the next section and not a part of the last.
pub fn folder_place(plan: &Plan, at: usize, into: Option<StepId>) -> Place {
    let around = || plan.within(at).last().copied();
    Place {
        index: at,
        section: into.or_else(around),
    }
}

/// How far in a section's heading would be landing in `section`: one
/// further than it.
fn depth_in(plan: &Plan, section: Option<StepId>) -> u8 {
    section
        .and_then(|section| plan.get(section))
        .and_then(Step::depth)
        .map_or(0, |depth| depth + 1)
}

/// Of the sections rows `carried` to `at` among the rest can land in
/// ([`Plan::landings`]), the one `level` says, or else the innermost.
fn landing_section(
    plan: &Plan,
    carried: &[StepId],
    at: usize,
    level: Option<u8>,
) -> Option<StepId> {
    let landings = plan.landings(carried, at);
    level
        .and_then(|level| {
            landings
                .iter()
                .find(|section| depth_in(plan, **section) == level)
        })
        .or(landings.first())
        .copied()
        .flatten()
}

/// What letting `payload` go on `target` does to the plan, told `ctx`:
/// the [`PlanCommand`] it makes, tried on a copy of the plan, or why it
/// makes none.
///
/// - Files, results and a step of the library go in there as new steps
///   ([`PlanCommand::InsertSteps`]); a folder as a section of its own
///   that holds its files ([`PlanCommand::CreateSectionWithSteps`]).
/// - Steps of the plan are carried there ([`PlanCommand::MoveSteps`]),
///   by the keys held ([`DropCtx::how`]); a section with all it holds
///   ([`PlanCommand::MoveSection`]), refused where it would cut a loop,
///   a drawn order or a join.
/// - One sound on a still plays with it ([`PlanCommand::SetStepSound`]).
///
/// In a run, only after the step the service is at.
pub fn resolve_drop(
    payload: &DragPayload,
    target: DropTarget,
    ctx: DropCtx<'_>,
) -> Result<Resolved, Refusal> {
    let plan = ctx.plan;
    let ahead = |at: usize| ctx.reached.is_none_or(|reached| at > reached);
    if let DropTarget::OntoStep(id) = target {
        let sound = payload.sound().ok_or(Refusal::Nowhere)?;
        let at = plan.position(id).ok_or(Refusal::Nowhere)?;
        let step = &plan.steps()[at];
        if !onto(payload, step) {
            return Err(Refusal::Nowhere);
        }
        if !ahead(at) {
            return Err(Refusal::Behind);
        }
        let command = PlanCommand::SetStepSound {
            id,
            sound: Some(Box::new(StepSound::new((**sound).clone()))),
        };
        tried(plan, &command)?;
        let replaces = step.sound.is_some();
        return Ok(Resolved {
            command,
            verb: Verb::Attach { step: id, replaces },
        });
    }
    let carried = payload.carried(plan);
    let rest: Vec<&Step> = plan
        .steps()
        .iter()
        .filter(|step| !carried.contains(&step.id))
        .collect();
    let at = target.index_in(&rest).ok_or(Refusal::Nowhere)?;
    if !ahead(at) {
        return Err(Refusal::Behind);
    }
    let insert = |command: PlanCommand| -> Result<Resolved, Refusal> {
        tried(plan, &command)?;
        Ok(Resolved {
            command,
            verb: Verb::Insert,
        })
    };
    match payload {
        DragPayload::Resources(_) | DragPayload::NewStep(_) => {
            // In the section it names, or else the one that holds where
            // it goes in: never the plan's own level inside a section.
            let section = target.section().or_else(|| plan.level_put_at(at).1);
            insert(PlanCommand::InsertSteps {
                steps: payload.steps(),
                at: Place { index: at, section },
            })
        }
        DragPayload::Folder { folder, items } => {
            if items.is_empty() {
                return Err(Refusal::EmptyFolder);
            }
            let place = folder_place(plan, at, target.section());
            if depth_in(plan, place.section) > DEEPEST {
                return Err(Refusal::TooDeep);
            }
            insert(PlanCommand::CreateSectionWithSteps {
                name: folder.name().to_string(),
                steps: payload.steps(),
                at: place,
            })
        }
        DragPayload::PlanRows(ids) => {
            let section = target
                .section()
                .or_else(|| landing_section(plan, &carried, at, ctx.level));
            let command = PlanCommand::MoveSteps {
                ids: ids.clone(),
                to: Place { index: at, section },
                how: ctx.how,
            };
            moved(plan, command, false)
        }
        DragPayload::PlanSection(section) => {
            let level = ctx.level.unwrap_or_else(|| level_at(&rest, at));
            if level > DEEPEST {
                return Err(Refusal::TooDeep);
            }
            let into = target
                .section()
                .filter(|into| depth_in(plan, Some(*into)) == level)
                .or_else(|| landing_section(plan, &carried, at, Some(level)));
            let command = PlanCommand::MoveSection {
                section: *section,
                to: Place {
                    index: at,
                    section: into,
                },
            };
            moved(plan, command, true)
        }
    }
}

/// Whether what is carried can be put onto `step`, to play with it: one
/// sound, onto a still that shows something that is not a sound itself.
pub fn onto(payload: &DragPayload, step: &Step) -> bool {
    let own_sound =
        matches!(&step.action, Action::Show { resource } if resource.kind == Kind::Audio);
    payload.sound().is_some() && takes_sound(step) && !own_sound
}

/// `command` tried on a copy of `plan`, which is left as it is.
fn tried(plan: &Plan, command: &PlanCommand) -> Result<Plan, Refusal> {
    let mut next = plan.clone();
    next.apply_command(command.clone())
        .map_err(Refusal::Command)?;
    Ok(next)
}

/// A move of rows of `plan`, tried: refused where nothing would change,
/// and for a `section` where a loop, a drawn order or a join would be
/// cut, as a section laid in amongst their steps takes them away or
/// changes how they go.
fn moved(plan: &Plan, command: PlanCommand, section: bool) -> Result<Resolved, Refusal> {
    let next = tried(plan, &command)?;
    if next == *plan {
        return Err(Refusal::Unchanged);
    }
    if section {
        let cuts: Vec<SpanId> = plan
            .spans()
            .iter()
            .filter(|span| next.span(span.id).is_none_or(|now| now.flow != span.flow))
            .map(|span| span.id)
            .collect();
        if !cuts.is_empty() {
            return Err(Refusal::Command(PlanCommandError::Carry(
                CarryError::Crosses(cuts),
            )));
        }
    }
    Ok(Resolved {
        command,
        verb: Verb::Move,
    })
}

/// Where what is carried is aimed now, and what letting go there would
/// do, worked out once as it is aimed and kept for drawing it.
#[derive(Debug, Clone, PartialEq)]
pub struct Aimed {
    pub target: DropTarget,
    /// What letting go would make, or why nothing.
    pub outcome: Result<Resolved, Refusal>,
    /// What that command would do, where there is one.
    pub effect: Option<PlanEffect>,
    /// How far in the first row it lands would be, and the section that
    /// would hold it: as the command would have it, or for rows of the
    /// plan refused there, as they would be let go there.
    pub depth: u8,
    pub holder: Option<StepId>,
    /// The loops, drawn orders and joins steps carried there would be cut
    /// loose from.
    pub left: Vec<SpanId>,
}

/// What the pointer holds on its way into the plan or about it, from the
/// press to letting go.
#[derive(Debug, Clone, PartialEq)]
pub struct Carry {
    pub payload: DragPayload,
    pub source: DragSource,
    /// The row pressed on, for rows of the plan.
    pub step: Option<StepId>,
    /// The rows of the plan that leave the list while it is carried.
    pub carried: Vec<StepId>,
    /// Where rows of the plan were picked up from, as an index in the
    /// rest: let go there, nothing has moved.
    pub home: usize,
    /// Where the pointer was when it first moved after the press.
    origin: Option<Point>,
    /// Where the pointer is, in the dashboard window.
    pub at: Point,
    /// Whether it has moved far enough to be a drag, not a click.
    pub moving: bool,
    /// Where the place for it opens, as an index in the rest; `None`
    /// off the plan, and onto a step.
    pub landing: Option<usize>,
    /// Where it is aimed, and what letting go there would do.
    pub aimed: Option<Aimed>,
    /// A section's own level when it was picked up, and how much further
    /// in the deepest section it carries is.
    own: u8,
    span: u8,
    /// The level it would land at: for a section its own depth there,
    /// for a step how far in its row would be drawn.
    pub level: u8,
    /// The least and the most a section's level can be where it would
    /// land.
    pub levels: (u8, u8),
    /// The level the row under the pointer asks a section to be at: a
    /// header's own, or one further in, going into it.
    pub into: Option<u8>,
    /// Levels in (more) or out (less) by the arrow keys.
    pub nudge: i8,
}

impl Carry {
    /// `payload` pressed on, from `source`, over `plan` as it is.
    pub fn new(payload: DragPayload, source: DragSource, plan: &Plan) -> Carry {
        let carried = payload.carried(plan);
        let step = match &payload {
            DragPayload::PlanSection(section) => Some(*section),
            DragPayload::PlanRows(ids) => ids.first().copied(),
            _ => None,
        };
        let depth = |id: &StepId| plan.get(*id).and_then(Step::depth);
        let own = step.as_ref().and_then(depth).unwrap_or(0);
        let deepest = carried.iter().filter_map(depth).max().unwrap_or(own);
        let home = carried
            .first()
            .and_then(|first| plan.position(*first))
            .unwrap_or(0);
        Carry {
            payload,
            source,
            step,
            carried,
            home,
            origin: None,
            at: Point::ORIGIN,
            moving: false,
            landing: None,
            aimed: None,
            own,
            span: deepest.saturating_sub(own),
            level: own,
            levels: (own, own),
            into: None,
            nudge: 0,
        }
    }

    /// The row `step` of `plan` pressed on: it alone, or `picked` with it
    /// where it is one of those, or a section with all it holds.
    pub fn rows(plan: &Plan, step: StepId, picked: &[StepId]) -> Carry {
        let payload = match plan.get(step) {
            Some(row) if row.is_section() => DragPayload::PlanSection(step),
            _ if picked.len() > 1 && picked.contains(&step) => {
                let rows = DragPayload::PlanRows(picked.to_vec()).carried(plan);
                DragPayload::PlanRows(rows)
            }
            _ => DragPayload::PlanRows(vec![step]),
        };
        let mut carry = Carry::new(payload, DragSource::Plan, plan);
        carry.step = Some(step);
        carry
    }

    /// Whether it carries rows of the plan.
    pub fn is_rows(&self) -> bool {
        self.source == DragSource::Plan
    }

    /// Whether it carries a section (and its steps).
    pub fn is_section(&self) -> bool {
        matches!(self.payload, DragPayload::PlanSection(_))
    }

    /// Where it is aimed.
    pub fn target(&self) -> Option<DropTarget> {
        self.aimed.as_ref().map(|aimed| aimed.target)
    }

    /// The step a sound carried would play with, let go now.
    pub fn onto(&self) -> Option<StepId> {
        match self.target() {
            Some(DropTarget::OntoStep(id)) => Some(id),
            _ => None,
        }
    }

    /// The loops, drawn orders and joins letting go now would cut.
    pub fn cuts(&self) -> &[SpanId] {
        match self.aimed.as_ref().map(|aimed| &aimed.outcome) {
            Some(Err(refusal)) => refusal.cuts(),
            _ => &[],
        }
    }

    /// The pointer moved to `at`.
    pub fn to(&mut self, at: Point) {
        let origin = *self.origin.get_or_insert(at);
        self.at = at;
        let slop = match self.source {
            DragSource::Plan => SLOP,
            DragSource::Library | DragSource::Search => OUTSIDE_SLOP,
        };
        if !self.moving && origin.distance(at) > slop {
            self.moving = true;
            // Rows start over the place they left, so the gap is there
            // and the rows under it don't jump up to fill it.
            if self.is_rows() {
                self.landing.get_or_insert(self.home);
            }
        }
    }

    /// The plan without what is carried.
    pub fn rest<'a>(&self, plan: &'a Plan) -> Vec<&'a Step> {
        plan.steps()
            .iter()
            .filter(|step| !self.carried.contains(&step.id))
            .collect()
    }

    /// Aims it at `target` in `plan`, with the service `reached` and the
    /// keys saying `how`: where its place opens, at what level, and what
    /// letting go there would do, worked out now and kept.
    pub fn aim_at(
        &mut self,
        target: Option<DropTarget>,
        plan: &Plan,
        reached: Option<usize>,
        how: lantern_engine::Carry,
    ) {
        let rest = self.rest(plan);
        self.landing = target.and_then(|target| target.index_in(&rest));
        if self.is_section() {
            self.point_into(target.and_then(|target| target.asks(&rest)));
        }
        self.aim_level(plan);
        let Some(target) = target else {
            self.aimed = None;
            return;
        };
        let ctx = DropCtx {
            plan,
            reached,
            how,
            level: self.is_rows().then_some(self.level),
        };
        let outcome = resolve_drop(&self.payload, target, ctx);
        let command = outcome.as_ref().ok().map(|resolved| &resolved.command);
        let effect = command.and_then(|command| plan.preview_command(command).ok());
        let left = match command {
            Some(PlanCommand::MoveSteps { ids, to, how }) => plan
                .would_carry(ids, *to, *how)
                .map(|carried| carried.left)
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let (depth, holder) = match (&effect, self.landing) {
            (Some(effect), _) => (effect.depth, effect.holder),
            (None, Some(at)) if self.is_rows() => (
                self.level,
                landing_section(plan, &self.carried, at, Some(self.level)),
            ),
            (None, _) => (0, None),
        };
        self.aimed = Some(Aimed {
            target,
            outcome,
            effect,
            depth,
            holder,
            left,
        });
    }

    /// Where it would land and how far in, and the section it would be
    /// in, as what letting go would make has it: the index among the
    /// rows that stay where its place opens. Nowhere onto a step, nor,
    /// for what comes in, while it is aimed at nothing it can make: rows
    /// of the plan keep their place open, refused or not.
    pub fn gap(&self) -> Option<(usize, u8, Option<StepId>)> {
        let at = self.landing?;
        let aimed = self.aimed.as_ref();
        match aimed {
            Some(aimed) if aimed.effect.is_some() || self.is_rows() => {
                Some((at, aimed.depth, aimed.holder))
            }
            // Just picked up, not aimed yet: where it was.
            None if self.is_rows() => Some((at, self.level, None)),
            _ => None,
        }
    }

    /// Works out the level it would land at, from where it would land,
    /// the row the pointer is over, and the arrow keys.
    ///
    /// A section can be at the plan's own level or a part of the section
    /// before it, no further in than that one's parts are, and no further
    /// than leaves room for the sections it carries. It is never further
    /// out than the section after it: that one would become its part.
    /// Between those it is beside the section above, unless the header it
    /// is over or the keys say otherwise.
    pub fn aim_level(&mut self, plan: &Plan) {
        let Some(at) = self.landing.filter(|_| self.is_rows()) else {
            return;
        };
        let rest = self.rest(plan);
        if !self.is_section() {
            self.level = level_at(&rest, at);
            self.levels = (self.level, self.level);
            return;
        }
        // Among steps: in the section that holds them, no further.
        if among(&rest, at) {
            self.level = level_at(&rest, at).min(DEEPEST.saturating_sub(self.span));
            self.levels = (self.level, self.level);
            return;
        }
        let before = rest[..at.min(rest.len())]
            .iter()
            .rev()
            .find_map(|step| heading(step));
        let after = rest.get(at).and_then(|step| heading(step)).unwrap_or(0);
        let most = before
            .map_or(0, |before| before + 1)
            .min(DEEPEST.saturating_sub(self.span));
        let least = after.min(most);
        let beside = before.unwrap_or(0);
        let base = self
            .into
            .filter(|into| (least..=most).contains(into))
            .unwrap_or(beside);
        let wish = i16::from(base) + i16::from(self.nudge);
        self.level = wish.clamp(i16::from(least), i16::from(most)) as u8;
        self.levels = (least, most);
    }

    /// The row under the pointer asks for `level`, or for none. The keys
    /// start over from there.
    pub fn point_into(&mut self, level: Option<u8>) {
        if self.into != level {
            self.into = level;
            self.nudge = 0;
        }
    }

    /// The arrow keys: a level in (→) or out (←), as far as there is room.
    pub fn nudge(&mut self, inward: bool) {
        let (least, most) = self.levels;
        let at = i16::from(self.level);
        let wish = if inward { at + 1 } else { at - 1 };
        if (i16::from(least)..=i16::from(most)).contains(&wish) {
            self.nudge += if inward { 1 } else { -1 };
        }
    }
}

/// Where rows hovered on say something carried would land: above the row
/// for its upper half, under it or into its section for its lower half.
/// For when the list has not been laid out where the pointer is told.
pub fn hovered_target(plan: &Plan, over: StepId, half: Half) -> DropTarget {
    let section = plan.get(over).is_some_and(Step::is_section);
    match (half, section) {
        (Half::Upper, _) => DropTarget::Before(over),
        (Half::Lower, true) => DropTarget::IntoSection(over),
        (Half::Lower, false) => DropTarget::After(over),
    }
}

#[cfg(test)]
mod tests {
    use lantern_engine::{BracketError, Carry as How, Location, ResourceId, SourceId};

    use super::*;

    fn file(title: &str, kind: Kind) -> Resource {
        let source = SourceId::new("test").unwrap();
        Resource::new(
            ResourceId::new(&source, title),
            title,
            kind,
            Location::Url(title.into()),
        )
    }

    fn resource(title: &str) -> Resource {
        file(title, Kind::Image)
    }

    /// Welcome; Worship [Song, Hymn]; Word [Reading].
    fn sunday() -> (Plan, [StepId; 6]) {
        let mut plan = Plan::new("Sunday");
        let ids = [
            plan.show(resource("Welcome")),
            plan.section("Worship", None),
            plan.show(resource("Song")),
            plan.show(resource("Hymn")),
            plan.section("Word", None),
            plan.show(resource("Reading")),
        ];
        (plan, ids)
    }

    /// Singing [Hymn]; Special [Duet]; School [Reading].
    fn sabbath() -> (Plan, [StepId; 6]) {
        let mut plan = Plan::new("Sabbath");
        let ids = [
            plan.section("Singing", None),
            plan.show(resource("Hymn")),
            plan.section("Special", None),
            plan.show(resource("Duet")),
            plan.section("School", None),
            plan.show(resource("Reading")),
        ];
        (plan, ids)
    }

    fn labels(plan: &Plan) -> Vec<&str> {
        plan.steps().iter().map(|s| s.label.as_str()).collect()
    }

    fn ctx(plan: &Plan) -> DropCtx<'_> {
        DropCtx {
            plan,
            reached: None,
            how: How::Whole,
            level: None,
        }
    }

    /// Lets `payload` go on `target` in `plan`, as the app does.
    fn drop_on(
        plan: &mut Plan,
        payload: &DragPayload,
        target: DropTarget,
    ) -> Result<Verb, Refusal> {
        let resolved = resolve_drop(payload, target, ctx(plan))?;
        plan.apply_command(resolved.command).unwrap();
        Ok(resolved.verb)
    }

    /// What a section carried with the pointer over `half` of `over` is
    /// aimed at, as the pointer does with no list laid out.
    fn hover(carry: &mut Carry, plan: &Plan, over: StepId, half: Half) {
        carry.aim_at(
            Some(hovered_target(plan, over, half)),
            plan,
            None,
            How::Whole,
        );
    }

    /// Lets `carry` go where it is aimed.
    fn let_go(carry: &Carry, plan: &mut Plan) -> Result<(), Refusal> {
        let aimed = carry.aimed.clone().ok_or(Refusal::Nowhere)?;
        let resolved = aimed.outcome?;
        plan.apply_command(resolved.command)
            .map_err(Refusal::Command)?;
        Ok(())
    }

    // ----- The old ways, kept to hold the new ones to -------------------

    /// How a section was put before [`PlanCommand::MoveSection`]: moved
    /// `level` deep, and landing `among` steps, ending at its own last.
    fn old_place_section(
        plan: &mut Plan,
        carried: &[StepId],
        at: usize,
        level: u8,
        among: bool,
    ) -> Result<bool, BracketError> {
        let mut next = plan.clone();
        if !next.move_group(carried, at, level) {
            return Ok(false);
        }
        if among && let (Some(section), Some(last)) = (carried.first(), carried.last()) {
            next.reach_section(*section, Some(*last))?;
        }
        *plan = next;
        Ok(true)
    }

    /// What that cut: the spans taken away, or changed in how they go.
    fn old_section_cuts(
        plan: &Plan,
        carried: &[StepId],
        at: usize,
        level: u8,
        among: bool,
    ) -> Vec<SpanId> {
        let mut after = plan.clone();
        if old_place_section(&mut after, carried, at, level, among) != Ok(true) {
            return Vec::new();
        }
        plan.spans()
            .iter()
            .filter(|span| after.span(span.id).is_none_or(|now| now.flow != span.flow))
            .map(|span| span.id)
            .collect()
    }

    /// Each row with the sections it is in, by their names, and how far
    /// in it is.
    fn shape(plan: &Plan) -> Vec<(String, Vec<String>, u8)> {
        let name = |id: StepId| plan.get(id).unwrap().label.clone();
        (0..plan.len())
            .map(|at| {
                let within = plan.within(at).into_iter().map(name).collect();
                (plan.steps()[at].label.clone(), within, plan.level(at))
            })
            .collect()
    }

    #[test]
    fn a_section_moves_by_command_as_it_was_put_by_hand_before() {
        // Every section of each plan, let go before every row that stays
        // and under them all, at every level it can be there.
        let (nested, [_, _, special, _, school, _]) = {
            let (mut plan, ids) = sabbath();
            plan.move_group(&plan.carried(ids[2]), 2, 1);
            (plan, ids)
        };
        let _ = (special, school);
        let mut drawn = Plan::new("Drawn");
        drawn.section("Worship", None);
        let song = drawn.show(resource("Song"));
        drawn.show(resource("Hymn"));
        let psalm = drawn.show(resource("Psalm"));
        drawn.section("Word", None);
        drawn.show(resource("Reading"));
        drawn.shuffle_over(song, psalm).unwrap();
        let mut tried = 0;
        for plan in [sunday().0, sabbath().0, nested, drawn] {
            let sections: Vec<StepId> = plan
                .steps()
                .iter()
                .filter(|step| step.is_section())
                .map(|step| step.id)
                .collect();
            for section in sections {
                let carried = plan.carried(section);
                let rest: Vec<&Step> = plan
                    .steps()
                    .iter()
                    .filter(|step| !carried.contains(&step.id))
                    .collect();
                for at in 0..=rest.len() {
                    let mut carry =
                        Carry::new(DragPayload::PlanSection(section), DragSource::Plan, &plan);
                    carry.landing = Some(at);
                    carry.aim_level(&plan);
                    let (least, most) = carry.levels;
                    let among = among(&rest, at);
                    let target = match rest.get(at) {
                        Some(row) => DropTarget::Before(row.id),
                        None => DropTarget::EndOfPlan,
                    };
                    for level in least..=most {
                        tried += 1;
                        let mut old = plan.clone();
                        let was = old_place_section(&mut old, &carried, at, level, among);
                        let cuts = old_section_cuts(&plan, &carried, at, level, among);
                        let ctx = DropCtx {
                            level: Some(level),
                            ..ctx(&plan)
                        };
                        let now = resolve_drop(&DragPayload::PlanSection(section), target, ctx);
                        let said = format!(
                            "{} at {at}, level {level}",
                            plan.get(section).unwrap().label
                        );
                        match (was, now) {
                            (Ok(true), Ok(resolved)) => {
                                assert!(cuts.is_empty(), "{said}: it cut {cuts:?}");
                                let mut new = plan.clone();
                                new.apply_command(resolved.command).unwrap();
                                assert_eq!(shape(&new), shape(&old), "{said}");
                            }
                            (Ok(true), Err(refusal)) if !cuts.is_empty() => {
                                assert_eq!(refusal.cuts(), cuts, "{said}");
                            }
                            (Ok(false), Err(Refusal::Unchanged)) => {}
                            (Ok(true), Err(Refusal::Unchanged)) => {
                                assert_eq!(shape(&old), shape(&plan), "{said}: it moved");
                            }
                            (Err(_), Err(_)) => {}
                            // Laid in amongst steps where ending it at its
                            // own last row was refused before: now it goes
                            // in, holding only its own, at that level.
                            (Err(_), Ok(resolved)) if among => {
                                let mut new = plan.clone();
                                new.apply_command(resolved.command).unwrap();
                                let at = new.position(section).unwrap();
                                assert_eq!(new.carried(section), carried, "{said}");
                                assert_eq!(new.level(at), level, "{said}");
                            }
                            (was, now) => panic!("{said}: {was:?} before, {now:?} now"),
                        }
                    }
                }
            }
        }
        assert!(tried > 40, "{tried} tried");
    }

    #[test]
    fn a_section_laid_in_amongst_a_drawn_orders_steps_would_cut_it() {
        let mut plan = Plan::new("Sunday");
        plan.section("Worship", None);
        let song = plan.show(resource("Song"));
        let hymn = plan.show(resource("Hymn"));
        let psalm = plan.show(resource("Psalm"));
        let word = plan.section("Word", None);
        plan.show(resource("Reading"));
        let drawn = plan.shuffle_over(song, psalm).unwrap();
        let section = DragPayload::PlanSection(word);
        let at = |target, level| {
            let ctx = DropCtx {
                level: Some(level),
                ..ctx(&plan)
            };
            resolve_drop(&section, target, ctx)
        };
        // Word with Reading, between Song and Hymn: the order is cut.
        let cut = at(DropTarget::Before(hymn), 1).unwrap_err();
        assert_eq!(cut.cuts(), [drawn]);
        // Back where it was, after them: nothing changes.
        assert_eq!(at(DropTarget::EndOfPlan, 0), Err(Refusal::Unchanged));
        // Before Worship, at the top: nothing is cut.
        let first = plan.steps()[0].id;
        assert!(at(DropTarget::Before(first), 0).is_ok());
    }

    #[test]
    fn a_press_becomes_a_drag_only_after_the_pointer_moves() {
        let (plan, [_, _, song, ..]) = sunday();
        let mut drag = Carry::rows(&plan, song, &[]);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(102.0, 103.0));
        assert!(!drag.moving, "a shaky click stays a click");
        drag.to(Point::new(100.0, 120.0));
        assert!(drag.moving);
        assert_eq!(drag.landing, Some(2), "over the place it left");
    }

    #[test]
    fn a_step_lands_above_or_below_the_row_a_header_too() {
        let (mut plan, [welcome, _, song, _, word, _]) = sunday();
        let mut drag = Carry::rows(&plan, welcome, &[]);
        let mut land = |over, half| {
            hover(&mut drag, &plan, over, half);
            (drag.landing, drag.into)
        };
        // Rest: Worship, Song, Hymn, Word, Reading. A step asks no level.
        assert_eq!(land(song, Half::Upper), (Some(1), None));
        assert_eq!(land(song, Half::Lower), (Some(2), None));
        assert_eq!(land(word, Half::Upper), (Some(3), None), "end of Worship");
        assert_eq!(land(word, Half::Lower), (Some(4), None), "first in Word");
        assert_eq!(land(welcome, Half::Lower), (None, None), "over itself");
        hover(&mut drag, &plan, word, Half::Lower);
        let_go(&drag, &mut plan).unwrap();
        assert_eq!(
            labels(&plan),
            ["Worship", "Song", "Hymn", "Word", "Welcome", "Reading"]
        );
        assert_eq!(plan.within(plan.position(welcome).unwrap()), [word]);
    }

    #[test]
    fn a_section_lands_before_the_header_it_is_over_or_in_it_first() {
        let (mut plan, [welcome, worship, song, hymn, word, reading]) = sunday();
        let mut drag = Carry::rows(&plan, worship, &[]);
        assert_eq!(drag.carried.len(), 3);
        assert_eq!(drag.payload.title(&plan), "Worship · 2 steps");
        assert_eq!(Carry::rows(&plan, song, &[]).payload.title(&plan), "Song");
        let mut land = |over, half| {
            hover(&mut drag, &plan, over, half);
            (drag.landing, drag.into)
        };
        // Rest: Welcome, Word, Reading. Over Word's header: before it at
        // its level, or first in it, a level in.
        assert_eq!(land(word, Half::Upper), (Some(1), Some(0)));
        assert_eq!(land(word, Half::Lower), (Some(2), Some(1)));
        // Over a step: among the steps, asking for no level.
        assert_eq!(land(reading, Half::Upper), (Some(2), None));
        assert_eq!(land(welcome, Half::Upper), (Some(0), None));
        assert_eq!(land(song, Half::Upper), (None, None), "over its own step");
        // Let go under Word's header: in Word, first, holding only its own.
        hover(&mut drag, &plan, word, Half::Lower);
        assert_eq!(drag.level, 1);
        let_go(&drag, &mut plan).unwrap();
        assert_eq!(
            labels(&plan),
            ["Welcome", "Word", "Worship", "Song", "Hymn", "Reading"]
        );
        let held = |id: StepId| plan.within(plan.position(id).unwrap());
        assert_eq!(held(hymn), [word, worship]);
        assert_eq!(held(reading), [word]);
    }

    #[test]
    fn a_section_goes_into_the_header_it_is_over_or_as_the_keys_say() {
        let (mut plan, [singing, hymn, special, _, school, _]) = sabbath();
        let mut drag = Carry::rows(&plan, special, &[]);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        assert!(drag.moving);
        drag.aim_level(&plan);
        // Where it was: beside Singing, or a part of it.
        assert_eq!((drag.level, drag.levels), (0, (0, 1)));
        // Moving sideways changes nothing.
        drag.to(Point::new(400.0, 110.0));
        drag.aim_level(&plan);
        assert_eq!(drag.level, 0);
        // Under Hymn, the last of Singing: beside Singing; → takes it in.
        // Rest: Singing, Hymn, School, Reading.
        hover(&mut drag, &plan, hymn, Half::Lower);
        assert_eq!((drag.landing, drag.level), (Some(2), 0));
        assert_eq!(
            drag.aimed.as_ref().map(|aimed| aimed.outcome.clone()),
            Some(Err(Refusal::Unchanged)),
            "let go there, nothing moves"
        );
        drag.nudge(true);
        drag.aim_level(&plan);
        assert_eq!(drag.level, 1);
        drag.aim_at(drag.target(), &plan.clone(), None, How::Whole);
        assert!(
            drag.aimed.as_ref().unwrap().outcome.is_ok(),
            "let go where it is, it still moves in"
        );
        // → can't go further: Singing has no part to be in. ← brings it
        // out again.
        drag.nudge(true);
        drag.aim_level(&plan);
        assert_eq!(drag.level, 1);
        drag.nudge(false);
        drag.aim_level(&plan);
        assert_eq!(drag.level, 0);
        // Under School's header: in School, first.
        hover(&mut drag, &plan, school, Half::Lower);
        assert_eq!((drag.landing, drag.level), (Some(3), 1));
        // Over its upper half: before it, at its level, and the keys
        // start over from there; → in, at Singing's end.
        hover(&mut drag, &plan, school, Half::Upper);
        assert_eq!((drag.landing, drag.level), (Some(2), 0));
        drag.nudge(true);
        drag.aim_at(drag.target(), &plan.clone(), None, How::Whole);
        assert_eq!(drag.level, 1);
        let_go(&drag, &mut plan).unwrap();
        assert_eq!(plan.within(plan.position(special).unwrap()), [singing]);
        // Picked up again, over School's header: back out at its level.
        let mut drag = Carry::rows(&plan, special, &[]);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        hover(&mut drag, &plan, school, Half::Upper);
        assert_eq!(drag.level, 0);
        // First in the plan there is nothing to be a part of.
        hover(&mut drag, &plan, singing, Half::Upper);
        assert_eq!(
            (drag.landing, drag.level, drag.levels),
            (Some(0), 0, (0, 0))
        );
    }

    #[test]
    fn a_section_over_an_empty_ones_header_goes_before_or_into_it() {
        let mut plan = Plan::new("Sunday");
        let empty = plan.section("Notices", None);
        let word = plan.section("Word", None);
        plan.show(resource("Reading"));
        let mut drag = Carry::rows(&plan, word, &[]);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        // Rest: Notices. Its place says the lower half of its header.
        hover(&mut drag, &plan, empty, Half::Upper);
        assert_eq!((drag.landing, drag.level), (Some(0), 0));
        hover(&mut drag, &plan, empty, Half::Lower);
        assert_eq!((drag.landing, drag.level), (Some(1), 1));
        let_go(&drag, &mut plan).unwrap();
        assert_eq!(plan.within(plan.position(word).unwrap()), [empty]);
    }

    #[test]
    fn a_section_is_never_further_out_than_the_part_after_it() {
        let (mut plan, [_, _, special, _, school, _]) = sabbath();
        // Special and School are parts of Singing.
        plan.move_group(&plan.carried(special), 2, 1);
        plan.move_group(&plan.carried(school), 4, 1);
        let mut drag = Carry::rows(&plan, school, &[]);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        // Before Special, which is a part: out at the plan's level it
        // would take Special for its own, so even pointed there it
        // stays a part.
        drag.landing = Some(2);
        drag.point_into(Some(0));
        drag.nudge(false);
        drag.aim_level(&plan);
        assert_eq!((drag.level, drag.levels), (1, (1, 1)));
    }

    #[test]
    fn a_step_is_as_far_in_as_what_it_lands_under() {
        let (mut plan, [singing, hymn, special, duet, ..]) = sabbath();
        plan.move_group(&plan.carried(special), 2, 1);
        let mut drag = Carry::rows(&plan, hymn, &[]);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        // Rest: Singing, Special, Duet, School, Reading. Under Duet.
        hover(&mut drag, &plan, duet, Half::Lower);
        assert_eq!((drag.landing, drag.level), (Some(3), 2));
        let_go(&drag, &mut plan).unwrap();
        assert_eq!(
            plan.within(plan.position(hymn).unwrap()),
            [singing, special]
        );
        // Over Singing's header: the plan's own level.
        let mut drag = Carry::rows(&plan, hymn, &[]);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        hover(&mut drag, &plan, singing, Half::Upper);
        assert_eq!((drag.landing, drag.level), (Some(0), 0));
    }

    #[test]
    fn a_section_landed_among_steps_holds_only_its_own() {
        let (mut plan, [_, worship, song, hymn, word, reading]) = sunday();
        let more = plan.show(resource("More"));
        // Welcome; Worship [Song, Hymn]; Word [Reading, More].
        let mut drag = Carry::rows(&plan, worship, &[]);
        // Rest: Welcome, Word, Reading, More. Over Reading's lower half:
        // between Reading and More, in Word.
        hover(&mut drag, &plan, reading, Half::Lower);
        assert_eq!(drag.landing, Some(3));
        assert_eq!(drag.level, 1, "in Word");
        let_go(&drag, &mut plan).unwrap();
        assert_eq!(
            labels(&plan),
            [
                "Welcome", "Word", "Reading", "Worship", "Song", "Hymn", "More"
            ]
        );
        // Worship holds its own two; More is still Word's.
        let held = |id: StepId| plan.within(plan.position(id).unwrap());
        assert_eq!(held(song), vec![word, worship]);
        assert_eq!(held(hymn), vec![word, worship]);
        assert_eq!(held(more), vec![word]);
    }

    #[test]
    fn steps_picked_together_are_carried_together_in_the_plans_order() {
        let (plan, [welcome, _, song, hymn, ..]) = sunday();
        let drag = Carry::rows(&plan, hymn, &[hymn, welcome]);
        assert_eq!(drag.carried, [welcome, hymn]);
        assert_eq!(drag.payload, DragPayload::PlanRows(vec![welcome, hymn]));
        assert_eq!(drag.payload.title(&plan), "Welcome + 1");
        assert_eq!(drag.step, Some(hymn), "pressed on Hymn");
        // Pressed on one not among them, it goes alone.
        let alone = Carry::rows(&plan, song, &[hymn, welcome]);
        assert_eq!(alone.carried, [song]);
    }

    #[test]
    fn a_ctrl_drag_cuts_its_steps_loose_and_alt_strips_them() {
        let mut plan = Plan::new("Sunday");
        let a = plan.show(resource("A"));
        let b = plan.show(resource("B"));
        let c = plan.show(resource("C"));
        let end = plan.show(resource("End"));
        let looped = plan.loop_over(a, c).unwrap();
        let rows = DragPayload::PlanRows(vec![b]);
        let target = DropTarget::After(end);
        // No key: refused, naming the loop it would cut.
        let refused = resolve_drop(&rows, target, ctx(&plan)).unwrap_err();
        assert_eq!(refused.cuts(), [looped]);
        // Ctrl: cut loose, as the command says.
        let loose = DropCtx {
            how: How::CutLoose,
            ..ctx(&plan)
        };
        let resolved = resolve_drop(&rows, target, loose).unwrap();
        assert!(matches!(
            resolved.command,
            PlanCommand::MoveSteps {
                how: How::CutLoose,
                ..
            }
        ));
        assert_eq!(resolved.verb, Verb::Move);
        let mut moved = plan.clone();
        moved.apply_command(resolved.command).unwrap();
        assert_eq!(labels(&moved), ["A", "C", "End", "B"]);
        assert_eq!(moved.span_steps(looped), [a, c], "B left the loop");
        // Held while carried, the keys are what is shown.
        let mut drag = Carry::rows(&plan, b, &[]);
        drag.aim_at(Some(target), &plan, None, How::CutLoose);
        assert_eq!(drag.aimed.as_ref().unwrap().left, [looped]);
        assert!(drag.cuts().is_empty());
        drag.aim_at(Some(target), &plan, None, How::Whole);
        assert_eq!(drag.cuts(), [looped]);
        let stripped = DropCtx {
            how: How::Stripped,
            ..ctx(&plan)
        };
        assert!(resolve_drop(&rows, target, stripped).is_ok());
    }

    /// A picture's row and a sound: what letting go of the sound on it
    /// does by where on the row.
    #[test]
    fn a_sound_on_a_pictures_edge_goes_in_beside_it_and_on_its_middle_plays_with_it() {
        let mut plan = Plan::new("Sunday");
        let picture = plan.show(resource("Sunrise"));
        let hymn = DragPayload::Resources(vec![Arc::new(file("Hymn", Kind::Audio))]);
        let frames = frames(&[(Row::Whole(picture), 60.0)]);
        let rest: Vec<&Step> = plan.steps().iter().collect();
        let can = |id: StepId| plan.get(id).is_some_and(|step| onto(&hymn, step));
        // A 60-tall row has 15 of edge, top and bottom.
        assert_eq!(edge_band(60.0), 15.0);
        assert_eq!(edge_band(20.0), 8.0, "never thinner than 8");
        assert_eq!(edge_band(200.0), 16.0, "nor thicker than 16");
        let land = |y| aim(at(y), &frames, &rest, &can);
        assert_eq!(land(5.0), Some(DropTarget::Before(picture)));
        assert_eq!(land(20.0), Some(DropTarget::OntoStep(picture)));
        assert_eq!(land(40.0), Some(DropTarget::OntoStep(picture)));
        assert_eq!(land(50.0), Some(DropTarget::After(picture)));
        // On an edge: a step of its own, the picture left as it was.
        let mut edge = plan.clone();
        assert_eq!(
            drop_on(&mut edge, &hymn, land(50.0).unwrap()),
            Ok(Verb::Insert)
        );
        assert_eq!(labels(&edge), ["Sunrise", "Hymn"]);
        assert!(edge.get(picture).unwrap().sound.is_none());
        // On its middle: the picture plays it, and no step comes.
        let resolved = resolve_drop(&hymn, land(30.0).unwrap(), ctx(&plan)).unwrap();
        assert!(matches!(
            &resolved.command,
            PlanCommand::SetStepSound { id, sound: Some(sound) }
                if *id == picture && sound.resource.title == "Hymn"
        ));
        assert_eq!(
            resolved.verb,
            Verb::Attach {
                step: picture,
                replaces: false
            }
        );
        plan.apply_command(resolved.command).unwrap();
        assert_eq!(labels(&plan), ["Sunrise"]);
        assert!(plan.get(picture).unwrap().sound.is_some());
        // Another on it now replaces that one.
        let next = DragPayload::Resources(vec![Arc::new(file("Psalm", Kind::Audio))]);
        let again = resolve_drop(&next, DropTarget::OntoStep(picture), ctx(&plan)).unwrap();
        assert_eq!(
            again.verb,
            Verb::Attach {
                step: picture,
                replaces: true
            }
        );
    }

    #[test]
    fn only_one_sound_goes_onto_a_still_that_isnt_a_sound() {
        let mut plan = Plan::new("Sunday");
        let picture = plan.show(resource("Sunrise"));
        let song = plan.show(file("Song", Kind::Audio));
        let blank = plan.push("Black", Action::Blank);
        let section = plan.section("Word", None);
        let hymn = DragPayload::Resources(vec![Arc::new(file("Hymn", Kind::Audio))]);
        let two = DragPayload::Resources(vec![
            Arc::new(file("Hymn", Kind::Audio)),
            Arc::new(file("Psalm", Kind::Audio)),
        ]);
        let photo = DragPayload::Resources(vec![Arc::new(resource("Photo"))]);
        let step = |id| plan.get(id).unwrap();
        assert!(onto(&hymn, step(picture)));
        assert!(!onto(&hymn, step(song)), "a sound plays by itself");
        assert!(!onto(&hymn, step(blank)), "a black screen takes none");
        assert!(!onto(&hymn, step(section)));
        assert!(!onto(&two, step(picture)), "one sound, not two");
        assert!(!onto(&photo, step(picture)), "a picture is no sound");
        assert_eq!(
            resolve_drop(&photo, DropTarget::OntoStep(picture), ctx(&plan)),
            Err(Refusal::Nowhere)
        );
        // Where none goes onto a row, its halves say above or under.
        let frames = frames(&[(Row::Whole(song), 60.0)]);
        let rest: Vec<&Step> = plan.steps().iter().collect();
        let can = |id: StepId| plan.get(id).is_some_and(|step| onto(&hymn, step));
        assert_eq!(
            aim(at(25.0), &frames, &rest, &can),
            Some(DropTarget::Before(song))
        );
        assert_eq!(
            aim(at(35.0), &frames, &rest, &can),
            Some(DropTarget::After(song))
        );
    }

    #[test]
    fn in_a_run_a_sound_goes_onto_a_step_only_ahead_of_the_service() {
        let mut plan = Plan::new("Sunday");
        let done = plan.show(resource("Done"));
        let on = plan.show(resource("On"));
        let ahead = plan.show(resource("Ahead"));
        let hymn = DragPayload::Resources(vec![Arc::new(file("Hymn", Kind::Audio))]);
        let run = DropCtx {
            reached: Some(1),
            ..ctx(&plan)
        };
        let onto = |id| resolve_drop(&hymn, DropTarget::OntoStep(id), run);
        assert_eq!(onto(done), Err(Refusal::Behind));
        assert_eq!(onto(on), Err(Refusal::Behind), "the step that is on");
        assert!(onto(ahead).is_ok());
        // Nor in, as a step, above or at it.
        assert_eq!(
            resolve_drop(&hymn, DropTarget::Before(on), run),
            Err(Refusal::Behind)
        );
        assert!(resolve_drop(&hymn, DropTarget::After(on), run).is_ok());
    }

    #[test]
    fn what_comes_in_lands_in_the_section_that_holds_where_it_goes() {
        let (plan, [_, worship, song, hymn, word, _]) = sunday();
        let black = DragPayload::NewStep(NewStep::BlackScreen);
        let place = |target| match resolve_drop(&black, target, ctx(&plan)).unwrap().command {
            PlanCommand::InsertSteps { at, steps } => {
                assert_eq!(steps.len(), 1);
                (at.index, at.section)
            }
            other => panic!("{other:?}"),
        };
        assert_eq!(place(DropTarget::After(song)), (3, Some(worship)));
        // Under Worship's last step, at its end: still in it.
        assert_eq!(place(DropTarget::After(hymn)), (4, Some(worship)));
        assert_eq!(place(DropTarget::Before(word)), (4, Some(worship)));
        assert_eq!(place(DropTarget::IntoSection(word)), (5, Some(word)));
        assert_eq!(place(DropTarget::EndOfPlan), (6, Some(word)));
        assert_eq!(place(DropTarget::Before(plan.steps()[0].id)), (0, None));
    }

    /// The list 400 wide and 600 tall at the window's corner, with `rows`
    /// one under the other from its top, each as tall as it says.
    fn frames(rows: &[(Row, f32)]) -> Frames {
        let mut top = 0.0;
        Frames {
            view: Rectangle::new(Point::ORIGIN, iced::Size::new(400.0, 600.0)),
            rows: rows
                .iter()
                .map(|(row, tall)| {
                    let at = Rectangle::new(Point::new(0.0, top), iced::Size::new(400.0, *tall));
                    top += tall;
                    (*row, at)
                })
                .collect(),
            ..Frames::default()
        }
    }

    fn at(y: f32) -> Point {
        Point::new(200.0, y)
    }

    /// Where something let go at `cursor` lands in `plan`, carried from
    /// outside it, where nothing goes onto a step.
    fn land_in(cursor: Point, frames: &Frames, plan: &Plan) -> Option<DropTarget> {
        let rest: Vec<&Step> = plan.steps().iter().collect();
        aim(cursor, frames, &rest, &|_| false)
    }

    #[test]
    fn let_go_outside_the_list_it_lands_nowhere() {
        let (plan, [welcome, ..]) = sunday();
        let frames = frames(&[(Row::Whole(welcome), 40.0)]);
        assert_eq!(land_in(Point::new(450.0, 20.0), &frames, &plan), None);
        assert_eq!(land_in(Point::new(200.0, 700.0), &frames, &plan), None);
        assert_eq!(land_in(Point::new(-1.0, 20.0), &frames, &plan), None);
        // An empty plan's list is no wider than any other.
        let empty = Plan::new("Empty");
        assert_eq!(land_in(Point::new(450.0, 20.0), &frames, &empty), None);
    }

    #[test]
    fn let_go_on_what_covers_the_list_it_lands_nowhere() {
        let (plan, [welcome, ..]) = sunday();
        let panel = Rectangle::new(Point::new(100.0, 0.0), iced::Size::new(300.0, 200.0));
        let frames = frames(&[(Row::Whole(welcome), 40.0)]).covered_by(Some(panel));
        assert_eq!(land_in(at(20.0), &frames, &plan), None, "on the search");
        assert_eq!(
            land_in(Point::new(50.0, 10.0), &frames, &plan),
            Some(DropTarget::Before(welcome)),
            "beside it"
        );
        assert_eq!(
            land_in(at(300.0), &frames, &plan),
            Some(DropTarget::EndOfPlan)
        );
    }

    #[test]
    fn an_empty_plan_takes_it_as_its_first_step() {
        let plan = Plan::new("Empty");
        let frames = frames(&[]);
        // Anywhere in the list: there is no row to aim at.
        for y in [0.0, 300.0, 599.0] {
            let target = land_in(at(y), &frames, &plan);
            assert_eq!(target, Some(DropTarget::EmptyPlan));
        }
        assert_eq!(DropTarget::EmptyPlan.index(&plan), Some(0));
        assert_eq!(DropTarget::EmptyPlan.section(), None);
    }

    #[test]
    fn under_the_last_row_it_lands_at_the_plans_end() {
        let mut plan = Plan::new("Sunday");
        let welcome = plan.show(resource("Welcome"));
        let song = plan.show(resource("Song"));
        // Two rows, then "+ Add a section" and the room the pane has left.
        let frames = frames(&[(Row::Whole(welcome), 40.0), (Row::Whole(song), 40.0)]);
        for y in [80.0, 110.0, 400.0, 599.0] {
            let target = land_in(at(y), &frames, &plan);
            assert_eq!(target, Some(DropTarget::EndOfPlan), "at {y}");
        }
        assert_eq!(DropTarget::EndOfPlan.index(&plan), Some(2));
        // A plan whose rows have not been laid out yet is all end.
        let unseen = Frames {
            rows: Vec::new(),
            ..frames
        };
        assert_eq!(
            land_in(at(10.0), &unseen, &plan),
            Some(DropTarget::EndOfPlan)
        );
    }

    #[test]
    fn on_a_step_it_lands_above_or_under_it_by_the_half() {
        let mut plan = Plan::new("Sunday");
        let welcome = plan.show(resource("Welcome"));
        let song = plan.show(resource("Song"));
        let hymn = plan.show(resource("Hymn"));
        let frames = frames(&[
            (Row::Whole(welcome), 40.0),
            (Row::Whole(song), 40.0),
            (Row::Whole(hymn), 40.0),
        ]);
        let land = |y| land_in(at(y), &frames, &plan);
        assert_eq!(land(5.0), Some(DropTarget::Before(welcome)));
        assert_eq!(land(35.0), Some(DropTarget::After(welcome)));
        assert_eq!(land(45.0), Some(DropTarget::Before(song)));
        assert_eq!(land(75.0), Some(DropTarget::After(song)));
        assert_eq!(land(119.0), Some(DropTarget::After(hymn)));
        // Under Welcome and above Song are the one place between them.
        let index = |target: DropTarget| target.index(&plan);
        assert_eq!(index(DropTarget::After(welcome)), Some(1));
        assert_eq!(index(DropTarget::Before(song)), Some(1));
        assert_eq!(index(DropTarget::Before(welcome)), Some(0));
        assert_eq!(index(DropTarget::After(hymn)), Some(3));
        assert_eq!(index(DropTarget::OntoStep(song)), None, "no place");
    }

    #[test]
    fn between_two_rows_it_lands_by_the_nearer_and_both_say_one_place() {
        let mut plan = Plan::new("Sunday");
        let welcome = plan.show(resource("Welcome"));
        let song = plan.show(resource("Song"));
        // Welcome, 60 of room, Song.
        let mut frames = frames(&[(Row::Whole(welcome), 40.0), (Row::Whole(song), 40.0)]);
        frames.rows[1].1.y = 100.0;
        let land = |y| land_in(at(y), &frames, &plan);
        assert_eq!(land(50.0), Some(DropTarget::After(welcome)));
        assert_eq!(land(90.0), Some(DropTarget::Before(song)));
        assert_eq!(
            land(50.0).and_then(|target| target.index(&plan)),
            land(90.0).and_then(|target| target.index(&plan)),
            "so the place stays where it opened"
        );
        // Above the first row, over the plan's title: before it.
        frames.rows[0].1.y = 30.0;
        frames.rows[0].1.height = 10.0;
        assert_eq!(
            land_in(at(5.0), &frames, &plan),
            Some(DropTarget::Before(welcome))
        );
    }

    #[test]
    fn under_a_header_or_on_an_empty_place_it_goes_into_the_section() {
        let mut plan = Plan::new("Sunday");
        let welcome = plan.show(resource("Welcome"));
        let worship = plan.section("Worship", None);
        let song = plan.show(resource("Song"));
        let notices = plan.section("Notices", None);
        // Welcome; Worship [Song]; Notices, with nothing in it.
        let frames = frames(&[
            (Row::Whole(welcome), 40.0),
            (Row::Whole(worship), 40.0),
            (Row::Whole(song), 40.0),
            (Row::Whole(notices), 40.0),
            (Row::Place(notices), 50.0),
        ]);
        let land = |y| land_in(at(y), &frames, &plan);
        // A header's upper half is the end of what comes before it.
        assert_eq!(land(45.0), Some(DropTarget::Before(worship)));
        assert_eq!(land(75.0), Some(DropTarget::IntoSection(worship)));
        assert_eq!(land(125.0), Some(DropTarget::Before(notices)));
        assert_eq!(land(155.0), Some(DropTarget::IntoSection(notices)));
        // Anywhere on the place of a section with nothing in it.
        assert_eq!(land(165.0), Some(DropTarget::IntoSection(notices)));
        assert_eq!(land(205.0), Some(DropTarget::IntoSection(notices)));
        assert_eq!(land(300.0), Some(DropTarget::EndOfPlan));
        let into = DropTarget::IntoSection(notices);
        assert_eq!(
            (into.index(&plan), into.section()),
            (Some(4), Some(notices))
        );
        assert_eq!(DropTarget::IntoSection(worship).index(&plan), Some(2));
        // A step is not a section to go into, and a row that is gone is
        // nowhere.
        assert_eq!(DropTarget::IntoSection(song).index(&plan), None);
        plan.remove(song);
        assert_eq!(DropTarget::After(song).index(&plan), None);
        assert_eq!(DropTarget::Before(song).index(&plan), None);
    }

    #[test]
    fn over_the_place_open_for_it_it_stays_where_it_is_aimed() {
        let mut plan = Plan::new("Sunday");
        let notices = plan.section("Notices", None);
        let word = plan.section("Word", None);
        let reading = plan.show(resource("Reading"));
        // Notices' own place gave way to the one open for what is
        // carried: Notices, 50 of room, Word, Reading.
        let mut frames = frames(&[
            (Row::Whole(notices), 40.0),
            (Row::Whole(word), 40.0),
            (Row::Whole(reading), 40.0),
        ]);
        frames.rows[1].1.y = 90.0;
        frames.rows[2].1.y = 130.0;
        let gap = Rectangle::new(Point::new(0.0, 40.0), iced::Size::new(400.0, 50.0));
        // Not open, the room is the nearer row's.
        assert_eq!(
            land_in(at(80.0), &frames, &plan),
            Some(DropTarget::Before(word))
        );
        // Open and aimed into Notices, it stays in Notices all over it.
        let held = Frames {
            gap: Some(gap),
            ..frames.clone()
        }
        .aimed_at(Some(DropTarget::IntoSection(notices)));
        for y in [41.0, 60.0, 89.0] {
            let target = land_in(at(y), &held, &plan);
            assert_eq!(target, Some(DropTarget::IntoSection(notices)), "at {y}");
        }
        // Off it, the rows say where again.
        assert_eq!(
            land_in(at(100.0), &held, &plan),
            Some(DropTarget::Before(word))
        );
        // Aimed at a row that is gone, the place holds nothing: shut, it
        // is the top of Word's header, as it would be with no place open.
        let stale = held.aimed_at(Some(DropTarget::After(StepId::from_raw(9_999))));
        assert_eq!(
            land_in(at(60.0), &stale, &plan),
            Some(DropTarget::Before(word)),
            "Word's header, where the place shuts"
        );
    }

    #[test]
    fn it_is_aimed_at_the_same_row_with_the_place_open_or_shut() {
        let mut plan = Plan::new("Sunday");
        let ids: Vec<StepId> = ["A", "B", "C", "D"]
            .into_iter()
            .map(|name| plan.show(resource(name)))
            .collect();
        let rows: Vec<(Row, f32)> = ids.iter().map(|id| (Row::Whole(*id), 40.0)).collect();
        // Shut: A, B, C, D one under the other.
        let shut = frames(&rows);
        // A place open under B, as tall as `tall`, and the rows under it
        // pushed down by as much; and one closing over A's.
        let open = |tall: f32| {
            let mut frames = frames(&rows);
            for (_, at) in &mut frames.rows[2..] {
                at.y += tall;
            }
            frames.gap = Some(Rectangle::new(
                Point::new(0.0, 80.0),
                iced::Size::new(400.0, tall),
            ));
            frames.aimed_at(Some(DropTarget::After(ids[1])))
        };
        // Wherever the pointer is among the rows as they would be shut,
        // the same, whatever is open: the rows under an open place are
        // as far further down as it is tall.
        for tall in [0.0, 12.0, 40.0, 75.0] {
            let open = open(tall);
            for y in [
                5.0, 25.0, 45.0, 79.0, 85.0, 105.0, 119.0, 125.0, 155.0, 300.0,
            ] {
                let seen = if y < 80.0 { y } else { y + tall };
                assert_eq!(
                    land_in(at(seen), &open, &plan),
                    land_in(at(y), &shut, &plan),
                    "{y} shut is {seen} with {tall} open"
                );
            }
            // On the open place: where it is aimed.
            if tall > 0.0 {
                assert_eq!(
                    land_in(at(80.0 + tall / 2.0), &open, &plan),
                    Some(DropTarget::After(ids[1]))
                );
            }
        }
        // A place still closing is taken out the same way.
        let mut closing = frames(&rows);
        for (_, at) in &mut closing.rows[1..] {
            at.y += 20.0;
        }
        closing.closing = Some(Rectangle::new(
            Point::new(0.0, 40.0),
            iced::Size::new(400.0, 20.0),
        ));
        for y in [25.0, 45.0, 75.0, 115.0] {
            let seen = if y < 40.0 { y } else { y + 20.0 };
            assert_eq!(
                land_in(at(seen), &closing, &plan),
                land_in(at(y), &shut, &plan),
                "{y} shut is {seen} with 20 closing"
            );
        }
    }

    #[test]
    fn rows_that_left_the_plan_are_not_landed_by() {
        let mut plan = Plan::new("Sunday");
        let welcome = plan.show(resource("Welcome"));
        let song = plan.show(resource("Song"));
        let frames = frames(&[(Row::Whole(welcome), 40.0), (Row::Whole(song), 40.0)]);
        plan.remove(welcome);
        // Where Welcome was is over Song now.
        assert_eq!(
            land_in(at(10.0), &frames, &plan),
            Some(DropTarget::Before(song))
        );
    }

    #[test]
    fn the_frames_are_the_rows_in_sight_where_the_list_is_scrolled_to() {
        use std::cell::RefCell;
        use std::collections::HashMap;
        use std::rc::Rc;

        let (plan, [welcome, worship, song, ..]) = sunday();
        let places: Places = Rc::new(RefCell::new(HashMap::new()));
        let rect =
            |y: f32, tall: f32| Rectangle::new(Point::new(300.0, y), iced::Size::new(400.0, tall));
        // Nothing drawn yet: nowhere to land.
        assert_eq!(Frames::read(&places, &[Key::Whole(welcome)], 0.0), None);
        places.borrow_mut().extend([
            (Key::PlanView, rect(100.0, 200.0)),
            (Key::Canvas, rect(100.0, 500.0)),
            (Key::Whole(welcome), rect(100.0, 40.0)),
            (Key::Whole(worship), rect(140.0, 40.0)),
            // Folded away since: its place is still the one it had.
            (Key::Whole(song), rect(180.0, 40.0)),
            (Key::Gap, rect(180.0, 40.0)),
            (Key::Closing, rect(220.0, 10.0)),
            (Key::Title, rect(60.0, 40.0)),
        ]);
        let rows = [Key::Whole(welcome), Key::Whole(worship), Key::Title];
        let frames = Frames::read(&places, &rows, 30.0).unwrap();
        assert_eq!(frames.view, rect(100.0, 200.0));
        assert_eq!(
            frames.rows,
            [
                (Row::Whole(welcome), rect(70.0, 40.0)),
                (Row::Whole(worship), rect(110.0, 40.0)),
            ],
            "only the rows named, as far up as the list is scrolled"
        );
        assert_eq!(
            (frames.gap, frames.closing),
            (None, None),
            "no place is open"
        );
        // Under Worship's header, where Song's old place still is.
        let rest: Vec<&Step> = plan.steps().iter().collect();
        assert_eq!(
            aim(Point::new(400.0, 145.0), &frames, &rest, &|_| false),
            Some(DropTarget::IntoSection(worship))
        );
        let open = [Key::Whole(welcome), Key::Gap, Key::Closing];
        let frames = Frames::read(&places, &open, 30.0).unwrap();
        assert_eq!(frames.gap, Some(rect(150.0, 40.0)));
        assert_eq!(frames.closing, Some(rect(190.0, 10.0)));
        // The list is told nothing once its rows fit: it is at its top.
        places.borrow_mut().insert(Key::Canvas, rect(100.0, 150.0));
        let frames = Frames::read(&places, &rows, 30.0).unwrap();
        assert_eq!(frames.rows[0].1, rect(100.0, 40.0));
        // And never scrolled past its end.
        places.borrow_mut().insert(Key::Canvas, rect(100.0, 210.0));
        let frames = Frames::read(&places, &rows, 30.0).unwrap();
        assert_eq!(frames.rows[0].1, rect(90.0, 40.0));
    }

    /// The files of a folder of the library, named `titles`.
    fn files(titles: &[&str]) -> Vec<Arc<Resource>> {
        titles
            .iter()
            .map(|title| Arc::new(resource(title)))
            .collect()
    }

    /// Lets a folder named `name` of `items` go on `target` in `plan`.
    fn lay_folder(
        plan: &mut Plan,
        target: DropTarget,
        name: &str,
        items: Vec<Arc<Resource>>,
    ) -> Result<(), Refusal> {
        let folder = DragPayload::Folder {
            folder: FolderPath::new(name),
            items,
        };
        drop_on(plan, &folder, target).map(|verb| assert_eq!(verb, Verb::Insert))
    }

    /// The sections each row of `plan` is in, by their names, outermost
    /// first: what it holds and where it ends, said row by row.
    fn held_by(plan: &Plan) -> Vec<(String, Vec<String>)> {
        let name = |id: StepId| plan.get(id).unwrap().label.clone();
        (0..plan.len())
            .map(|at| {
                let within = plan.within(at).into_iter().map(name).collect();
                (plan.steps()[at].label.clone(), within)
            })
            .collect()
    }

    fn row(label: &str, within: &[&str]) -> (String, Vec<String>) {
        let within = within.iter().map(|name| name.to_string()).collect();
        (label.to_string(), within)
    }

    #[test]
    fn a_folder_let_go_on_an_empty_plan_is_a_section_of_its_files() {
        let mut plan = Plan::new("Sunday");
        let consagracion = files(&["Himno 1", "Himno 2", "Lectura"]);
        lay_folder(
            &mut plan,
            DropTarget::EmptyPlan,
            "Sem-Consagración",
            consagracion,
        )
        .unwrap();
        assert_eq!(plan.len(), 4, "its heading, then each file");
        assert!(plan.steps()[0].is_section());
        assert_eq!(
            held_by(&plan),
            [
                row("Sem-Consagración", &[]),
                row("Himno 1", &["Sem-Consagración"]),
                row("Himno 2", &["Sem-Consagración"]),
                row("Lectura", &["Sem-Consagración"]),
            ]
        );
        assert!(
            plan.steps()[1..].iter().all(
                |step| matches!(&step.action, Action::Show { resource } if resource.title == step.label)
            ),
            "each file is shown, under its own name"
        );
    }

    #[test]
    fn a_folder_let_go_under_the_last_row_comes_after_what_is_there() {
        // Two steps of the plan's own, then the folder.
        let mut plan = Plan::new("Sunday");
        plan.show(resource("Welcome"));
        plan.show(resource("Notices"));
        lay_folder(
            &mut plan,
            DropTarget::EndOfPlan,
            "Songs",
            files(&["One", "Two"]),
        )
        .unwrap();
        assert_eq!(
            held_by(&plan),
            [
                row("Welcome", &[]),
                row("Notices", &[]),
                row("Songs", &[]),
                row("One", &["Songs"]),
                row("Two", &["Songs"]),
            ]
        );
        // Another under it is the next section, not a part of the last,
        // though the last runs to the plan's end.
        lay_folder(&mut plan, DropTarget::EndOfPlan, "Videos", files(&["Film"])).unwrap();
        assert_eq!(
            held_by(&plan)[2..],
            [
                row("Songs", &[]),
                row("One", &["Songs"]),
                row("Two", &["Songs"]),
                row("Videos", &[]),
                row("Film", &["Videos"]),
            ]
        );
        assert_eq!(plan.level(plan.len() - 2), 0, "beside Songs, as far out");
    }

    #[test]
    fn a_folder_let_go_between_steps_takes_in_none_of_the_steps_after_it() {
        let mut plan = Plan::new("Sunday");
        plan.show(resource("Welcome"));
        let sermon = plan.show(resource("Sermon"));
        plan.show(resource("Blessing"));
        lay_folder(
            &mut plan,
            DropTarget::Before(sermon),
            "Songs",
            files(&["One", "Two"]),
        )
        .unwrap();
        assert_eq!(
            held_by(&plan),
            [
                row("Welcome", &[]),
                row("Songs", &[]),
                row("One", &["Songs"]),
                row("Two", &["Songs"]),
                row("Sermon", &[]),
                row("Blessing", &[]),
            ],
            "Sermon and Blessing are where they were, in no section"
        );
        let section = plan.steps()[1].id;
        assert_eq!(
            plan.last_of(section),
            Some(plan.steps()[3].id),
            "it ends at its last file"
        );
        assert!(plan.ends_shut(1), "and what is put after that is not in it");
        // A step put in right after it later is not in it either.
        let after = plan.position(sermon).unwrap();
        plan.insert(after, "Prayer", Action::Blank);
        assert!(plan.within(after).is_empty());
    }

    #[test]
    fn a_folder_let_go_inside_a_section_is_a_section_in_it_and_splits_nothing() {
        // Welcome; Worship [Song, Hymn]; Word [Reading].
        let (mut plan, [_, _, _, hymn, ..]) = sunday();
        lay_folder(
            &mut plan,
            DropTarget::Before(hymn),
            "Kids",
            files(&["Clap"]),
        )
        .unwrap();
        assert_eq!(
            held_by(&plan),
            [
                row("Welcome", &[]),
                row("Worship", &[]),
                row("Song", &["Worship"]),
                row("Kids", &["Worship"]),
                row("Clap", &["Worship", "Kids"]),
                row("Hymn", &["Worship"]),
                row("Word", &[]),
                row("Reading", &["Word"]),
            ],
            "Hymn is still Worship's, and not the folder's"
        );
        // Under Worship's last step, where Worship ends at Word's
        // heading: after Worship and beside it.
        let (mut plan, [_, _, _, hymn, ..]) = sunday();
        lay_folder(&mut plan, DropTarget::After(hymn), "Kids", files(&["Clap"])).unwrap();
        assert_eq!(
            held_by(&plan)[1..],
            [
                row("Worship", &[]),
                row("Song", &["Worship"]),
                row("Hymn", &["Worship"]),
                row("Kids", &[]),
                row("Clap", &["Kids"]),
                row("Word", &[]),
                row("Reading", &["Word"]),
            ]
        );
    }

    #[test]
    fn a_folder_let_go_on_a_sections_header_is_in_that_section() {
        // Notices holds nothing and ends at its own header; After is
        // outside it.
        let mut plan = Plan::new("Sunday");
        let notices = plan.section("Notices", None);
        plan.show(resource("After"));
        plan.reach_section(notices, Some(notices)).unwrap();
        lay_folder(
            &mut plan,
            DropTarget::IntoSection(notices),
            "Slides",
            files(&["One", "Two"]),
        )
        .unwrap();
        assert_eq!(
            held_by(&plan),
            [
                row("Notices", &[]),
                row("Slides", &["Notices"]),
                row("One", &["Notices", "Slides"]),
                row("Two", &["Notices", "Slides"]),
                row("After", &[]),
            ]
        );
        // And first in a section that holds something already.
        let (mut plan, [_, worship, ..]) = sunday();
        lay_folder(
            &mut plan,
            DropTarget::IntoSection(worship),
            "Kids",
            files(&["Clap"]),
        )
        .unwrap();
        assert_eq!(
            held_by(&plan)[1..6],
            [
                row("Worship", &[]),
                row("Kids", &["Worship"]),
                row("Clap", &["Worship", "Kids"]),
                row("Song", &["Worship"]),
                row("Hymn", &["Worship"]),
            ]
        );
    }

    #[test]
    fn a_folder_that_cant_be_a_section_changes_nothing() {
        let (mut plan, [_, _, song, ..]) = sunday();
        let was = plan.clone();
        assert_eq!(
            lay_folder(&mut plan, DropTarget::Before(song), "Empty", Vec::new()),
            Err(Refusal::EmptyFolder),
            "a section of nothing is not put in"
        );
        assert_eq!(plan, was);
        // Three levels of section are all there are.
        let mut deep = Plan::new("Deep");
        let mut target = DropTarget::EmptyPlan;
        for name in ["One", "Two", "Three"] {
            lay_folder(&mut deep, target, name, files(&[name, "more"])).unwrap();
            // Between its two files: inside it.
            let at = deep.position(target_id(&deep, name)).unwrap() + 2;
            target = DropTarget::Before(deep.steps()[at].id);
        }
        let at = target.index(&deep).unwrap();
        assert_eq!(deep.level(at), DEEPEST + 1, "a step of the innermost");
        let was = deep.clone();
        assert_eq!(
            lay_folder(&mut deep, target, "Four", files(&["x"])),
            Err(Refusal::TooDeep)
        );
        assert_eq!(deep, was);
    }

    /// The id of the section named `name`.
    fn target_id(plan: &Plan, name: &str) -> StepId {
        plan.steps()
            .iter()
            .find(|step| step.is_section() && step.label == name)
            .unwrap()
            .id
    }
}
