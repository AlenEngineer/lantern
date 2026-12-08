//! Dragging plan rows: what a drag carries and where it lands.
//!
//! A step moves alone; a section brings its steps. While a drag moves, the
//! carried rows leave the list and a gap opens where they'd land, so
//! positions here count the plan *without* them (the "rest").
//!
//! Up and down say where, and the row under the pointer how far in. Over
//! a section's header, a section lands before that section at its level,
//! or goes into it first; among steps it is in the section that holds
//! them. ← and → move it a level out or in. Moving sideways changes
//! nothing, and a section carried never takes in the sections after it.
//! A step has no such choice: it is in whatever section it lands under.
//!
//! Where something let go would land is also read off the list itself
//! ([`resolve_drop`]): the rows as they were last laid out, and the
//! pointer among them. So the room under the last row is a place too, and
//! a plan with no rows at all.

use iced::{Point, Rectangle};
use lantern_engine::{BracketError, DEEPEST, Plan, Step, StepId};

use crate::plan::track::{Key, Places};

/// Which half of a row the pointer is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Half {
    Upper,
    Lower,
}

/// A row held down with the left button.
#[derive(Debug, Clone, PartialEq)]
pub struct Drag {
    /// The row pressed on.
    pub step: StepId,
    /// What moves with it.
    pub carried: Vec<StepId>,
    /// Whether the row is a section's header.
    section: bool,
    /// Where it was picked up from, as an index in the rest: let go
    /// there, nothing has moved.
    pub home: usize,
    /// Where the pointer was when it first moved after the press.
    origin: Option<Point>,
    /// Where the pointer is, in the dashboard window.
    pub at: Point,
    /// Whether it has moved far enough to be a drag, not a click.
    pub moving: bool,
    /// Where the carried rows would land if let go now, as an index in
    /// the rest; `None` until the pointer is over a row, and after it
    /// leaves the plan.
    pub landing: Option<usize>,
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

/// How far in a heading sits.
fn heading(step: &Step) -> Option<u8> {
    step.depth()
}

/// Whether landing at `at` among `rest` is among steps: a step comes
/// right after it.
fn among(rest: &[&Step], at: usize) -> bool {
    rest.get(at).is_some_and(|step| heading(step).is_none())
}

/// Puts the section `carried` (its heading first, then all it holds) at
/// `at` among the rows that stay, `level` deep, as [`Plan::move_group`]
/// does. Landing `among` steps, it ends after its own rows, so the steps
/// after it stay in the section around it. Whether anything moved: where
/// it can't end there it is an error, with nothing changed.
pub fn place_section(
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

/// The loops, drawn orders and joins that putting the section `carried`
/// at `at` (see [`place_section`]) would cut: those it would take away or
/// change, as a section is laid in amongst their steps.
pub fn section_cuts(
    plan: &Plan,
    carried: &[StepId],
    at: usize,
    level: u8,
    among: bool,
) -> Vec<lantern_engine::SpanId> {
    let mut after = plan.clone();
    if place_section(&mut after, carried, at, level, among) != Ok(true) {
        return Vec::new();
    }
    plan.spans()
        .iter()
        .filter(|span| after.span(span.id).is_none_or(|now| now.flow != span.flow))
        .map(|span| span.id)
        .collect()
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

/// How far the pointer moves before a press becomes a drag.
const SLOP: f32 = 5.0;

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
}

impl DropTarget {
    /// Where that is in `plan`, as an index new steps are put in at.
    /// `None` once the row it names is gone.
    pub fn index(self, plan: &Plan) -> Option<usize> {
        match self {
            DropTarget::EmptyPlan => Some(0),
            DropTarget::Before(id) => plan.position(id),
            DropTarget::After(id) => plan.position(id).map(|at| at + 1),
            DropTarget::IntoSection(id) => plan
                .position(id)
                .filter(|at| plan.steps()[*at].is_section())
                .map(|at| at + 1),
            DropTarget::EndOfPlan => Some(plan.len()),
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
    /// Where what is carried would land now: what the open place is for.
    pub aimed: Option<DropTarget>,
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
        Some(Frames {
            view,
            gap: rows.contains(&Key::Gap).then(|| seen(&Key::Gap)).flatten(),
            aimed: None,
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
}

/// Where something let go at `cursor` would land in `plan`, by where the
/// rows are: nowhere outside the list; in a plan with nothing in it, its
/// first step; on a row, above or under it by the half the pointer is on,
/// and under a section's header or on its empty place, in that section;
/// in the room between two rows, by the nearer of them; under them all,
/// at the plan's end. Over the place that is open for it already it
/// stays where it is aimed, so the place stays put. Only how far down the
/// pointer is counts: the list is one column.
pub fn resolve_drop(cursor: Point, frames: &Frames, plan: &Plan) -> Option<DropTarget> {
    if !frames.view.contains(cursor) {
        return None;
    }
    if plan.is_empty() {
        return Some(DropTarget::EmptyPlan);
    }
    if let Some(aimed) = frames.aimed.filter(|aimed| aimed.index(plan).is_some())
        && frames.gap.is_some_and(|gap| gap.contains(cursor))
    {
        return Some(aimed);
    }
    let section = |id: StepId| plan.get(id).is_some_and(Step::is_section);
    let above = |row: Row| match row {
        Row::Whole(id) => DropTarget::Before(id),
        // Over an empty place is its section's header: in it either way.
        Row::Place(id) => DropTarget::IntoSection(id),
    };
    let under = |row: Row| match row {
        Row::Whole(id) if !section(id) => DropTarget::After(id),
        Row::Whole(id) | Row::Place(id) => DropTarget::IntoSection(id),
    };
    let rows = frames.rows.iter().filter(|(row, _)| match *row {
        Row::Whole(id) => plan.get(id).is_some(),
        Row::Place(id) => section(id),
    });
    let mut last: Option<(Row, f32)> = None;
    for (row, at) in rows {
        let (top, foot) = (at.y, at.y + at.height);
        if cursor.y < top {
            // Between two rows, where a place opens for what is carried:
            // either of them says the same place, so it stays open.
            return Some(match last {
                Some((before, end)) if cursor.y - end <= top - cursor.y => under(before),
                _ => above(*row),
            });
        }
        if cursor.y < foot {
            return Some(match cursor.y < at.center_y() {
                true => above(*row),
                false => under(*row),
            });
        }
        last = Some((*row, foot));
    }
    Some(DropTarget::EndOfPlan)
}

impl Drag {
    pub fn new(plan: &Plan, step: StepId) -> Drag {
        let carried = plan.carried(step);
        let depth = |id: &StepId| plan.get(*id).and_then(Step::depth);
        let own = depth(&step).unwrap_or(0);
        let deepest = carried.iter().filter_map(depth).max().unwrap_or(own);
        Drag {
            step,
            own,
            span: deepest - own,
            level: own,
            levels: (own, own),
            carried,
            section: plan
                .steps()
                .iter()
                .find(|s| s.id == step)
                .is_some_and(|s| s.is_section()),
            home: plan.position(step).unwrap_or(0),
            origin: None,
            at: Point::ORIGIN,
            moving: false,
            landing: None,
            into: None,
            nudge: 0,
        }
    }

    /// Whether it carries a section (and its steps).
    pub fn is_section(&self) -> bool {
        self.section
    }

    /// What it carries, in words: "Hymn", or "Worship · 3 steps".
    pub fn label(&self, plan: &Plan) -> String {
        let name = plan
            .steps()
            .iter()
            .find(|step| step.id == self.step)
            .map_or_else(String::new, |step| step.label.clone());
        match self.carried.len() - 1 {
            0 if !self.section => name,
            more if !self.section => format!("{name} + {more}"),
            0 => format!("{name} · empty"),
            1 => format!("{name} · 1 step"),
            n => format!("{name} · {n} steps"),
        }
    }

    /// The pointer moved to `at`.
    pub fn to(&mut self, at: Point) {
        let origin = *self.origin.get_or_insert(at);
        self.at = at;
        if !self.moving && origin.distance(at) > SLOP {
            self.moving = true;
            // It starts over the place it left, so the gap is there and
            // the rows under it don't jump up to fill it.
            self.landing.get_or_insert(self.home);
        }
    }

    /// The plan without what is carried.
    pub fn rest<'a>(&self, plan: &'a Plan) -> Vec<&'a Step> {
        plan.steps()
            .iter()
            .filter(|step| !self.carried.contains(&step.id))
            .collect()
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
        let Some(at) = self.landing else {
            return;
        };
        let rest = self.rest(plan);
        if !self.section {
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

    /// Whether a section carried would land among steps, where it is put
    /// in the section that holds them and holds only its own.
    pub fn among(&self, plan: &Plan) -> bool {
        self.section && self.landing.is_some_and(|at| among(&self.rest(plan), at))
    }

    /// Whether letting go would change how far in a section is, even
    /// where it was picked up.
    pub fn nests(&self) -> bool {
        self.section && self.level != self.own
    }

    /// Where the carried rows land with the pointer over `half` of row
    /// `over`, as an index in the rest, and the level that row asks a
    /// section to be at; `None` over a carried row.
    ///
    /// Anything goes above or below the row. Over a section's header,
    /// above is the end of what comes before it and below is first in the
    /// section: a section carried there lands before that section, at
    /// its level, or goes into it, first. Over a step, a section lands
    /// among the steps in the section that holds them, or under the last
    /// of them beside that section, and asks for no level.
    pub fn landing(&self, plan: &Plan, over: StepId, half: Half) -> Option<(usize, Option<u8>)> {
        let rest = self.rest(plan);
        let at = rest.iter().position(|step| step.id == over)?;
        let below = half == Half::Lower;
        let level = heading(rest[at])
            .filter(|_| self.section)
            .map(|depth| depth + u8::from(below));
        Some((at + usize::from(below), level))
    }
}

#[cfg(test)]
mod tests {
    use lantern_engine::{Kind, Location, Resource, ResourceId, SourceId};

    use super::*;

    fn resource(title: &str) -> Resource {
        let source = SourceId::new("test").unwrap();
        Resource::new(
            ResourceId::new(&source, title),
            title,
            Kind::Image,
            Location::Url(title.into()),
        )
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

    fn labels(plan: &Plan) -> Vec<&str> {
        plan.steps().iter().map(|s| s.label.as_str()).collect()
    }

    #[test]
    fn a_section_laid_in_amongst_a_drawn_orders_steps_would_cut_it() {
        let mut plan = Plan::new("Sunday");
        plan.section("Worship", None);
        let song = plan.show(resource("Song"));
        plan.show(resource("Hymn"));
        let psalm = plan.show(resource("Psalm"));
        let word = plan.section("Word", None);
        let reading = plan.show(resource("Reading"));
        plan.shuffle_over(song, psalm).unwrap();
        let word_at = plan.position(word).unwrap();
        // Word with Reading, between Song and Hymn: the order is cut.
        assert_eq!(section_cuts(&plan, &[word, reading], 3, 1, false).len(), 1);
        // Back where it was, after them: nothing is.
        assert!(section_cuts(&plan, &[word, reading], word_at, 0, false).is_empty());
        // Before Worship, at the top: nothing is.
        assert!(section_cuts(&plan, &[word, reading], 0, 0, false).is_empty());
    }

    #[test]
    fn a_press_becomes_a_drag_only_after_the_pointer_moves() {
        let (plan, [_, _, song, ..]) = sunday();
        let mut drag = Drag::new(&plan, song);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(102.0, 103.0));
        assert!(!drag.moving, "a shaky click stays a click");
        drag.to(Point::new(100.0, 120.0));
        assert!(drag.moving);
    }

    #[test]
    fn a_step_lands_above_or_below_the_row_a_header_too() {
        let (mut plan, [welcome, worship, song, _, word, reading]) = sunday();
        let drag = Drag::new(&plan, welcome);
        let land = |over, half| drag.landing(&plan, over, half);
        // Rest: Worship, Song, Hymn, Word, Reading. A step asks no level.
        assert_eq!(land(song, Half::Upper), Some((1, None)));
        assert_eq!(land(song, Half::Lower), Some((2, None)));
        assert_eq!(land(word, Half::Upper), Some((3, None)), "end of Worship");
        assert_eq!(land(word, Half::Lower), Some((4, None)), "first in Word");
        assert_eq!(land(welcome, Half::Lower), None, "over itself");
        let (at, _) = land(word, Half::Lower).unwrap();
        plan.move_steps(&drag.carried, at);
        assert_eq!(
            labels(&plan),
            ["Worship", "Song", "Hymn", "Word", "Welcome", "Reading"]
        );
        assert_eq!(plan.within(plan.position(welcome).unwrap()), [word]);
        let _ = (worship, reading);
    }

    #[test]
    fn a_section_lands_before_the_header_it_is_over_or_in_it_first() {
        let (mut plan, [welcome, worship, song, hymn, word, reading]) = sunday();
        let drag = Drag::new(&plan, worship);
        assert_eq!(drag.carried.len(), 3);
        assert_eq!(drag.label(&plan), "Worship · 2 steps");
        assert_eq!(Drag::new(&plan, song).label(&plan), "Song");
        let land = |over, half| drag.landing(&plan, over, half);
        // Rest: Welcome, Word, Reading. Over Word's header: before it at
        // its level, or first in it, a level in.
        assert_eq!(land(word, Half::Upper), Some((1, Some(0))));
        assert_eq!(land(word, Half::Lower), Some((2, Some(1))));
        // Over a step: among the steps, asking for no level.
        assert_eq!(land(reading, Half::Upper), Some((2, None)));
        assert_eq!(land(welcome, Half::Upper), Some((0, None)));
        assert_eq!(land(song, Half::Upper), None, "over its own step");
        // Let go under Word's header: in Word, first, holding only its own.
        let mut drag = drag.clone();
        drag.landing = Some(2);
        drag.point_into(Some(1));
        drag.aim_level(&plan);
        assert_eq!(drag.level, 1);
        let among = drag.among(&plan);
        assert_eq!(
            place_section(&mut plan, &drag.carried, 2, drag.level, among),
            Ok(true)
        );
        assert_eq!(
            labels(&plan),
            ["Welcome", "Word", "Worship", "Song", "Hymn", "Reading"]
        );
        let held = |id: StepId| plan.within(plan.position(id).unwrap());
        assert_eq!(held(hymn), [word, worship]);
        assert_eq!(held(reading), [word]);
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

    /// Points `drag` at `half` of the row `over`, as the pointer does.
    fn aim(drag: &mut Drag, plan: &Plan, over: StepId, half: Half) {
        let (at, level) = drag.landing(plan, over, half).unwrap();
        drag.landing = Some(at);
        drag.point_into(level);
        drag.aim_level(plan);
    }

    #[test]
    fn a_section_goes_into_the_header_it_is_over_or_as_the_keys_say() {
        let (mut plan, [singing, hymn, special, _, school, _]) = sabbath();
        let mut drag = Drag::new(&plan, special);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        assert!(drag.moving);
        drag.aim_level(&plan);
        // Where it was: beside Singing, or a part of it.
        assert_eq!((drag.level, drag.levels), (0, (0, 1)));
        assert!(!drag.nests());
        // Moving sideways changes nothing.
        drag.to(Point::new(400.0, 110.0));
        drag.aim_level(&plan);
        assert_eq!(drag.level, 0);
        // Under Hymn, the last of Singing: beside Singing; → takes it in.
        // Rest: Singing, Hymn, School, Reading.
        aim(&mut drag, &plan, hymn, Half::Lower);
        assert_eq!((drag.landing, drag.level), (Some(2), 0));
        drag.nudge(true);
        drag.aim_level(&plan);
        assert_eq!(drag.level, 1);
        assert!(drag.nests(), "let go where it is, it still moves in");
        // → can't go further: Singing has no part to be in. ← brings it
        // out again.
        drag.nudge(true);
        drag.aim_level(&plan);
        assert_eq!(drag.level, 1);
        drag.nudge(false);
        drag.aim_level(&plan);
        assert_eq!(drag.level, 0);
        // Under School's header: in School, first.
        aim(&mut drag, &plan, school, Half::Lower);
        assert_eq!((drag.landing, drag.level), (Some(3), 1));
        // Over its upper half: before it, at its level, and the keys
        // start over from there; → in, at Singing's end.
        aim(&mut drag, &plan, school, Half::Upper);
        assert_eq!((drag.landing, drag.level), (Some(2), 0));
        drag.nudge(true);
        drag.aim_level(&plan);
        assert_eq!(drag.level, 1);
        plan.move_group(&drag.carried, 2, drag.level);
        assert_eq!(plan.within(plan.position(special).unwrap()), [singing]);
        // Picked up again, over School's header: back out at its level.
        let mut drag = Drag::new(&plan, special);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        aim(&mut drag, &plan, school, Half::Upper);
        assert_eq!(drag.level, 0);
        // First in the plan there is nothing to be a part of.
        aim(&mut drag, &plan, singing, Half::Upper);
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
        let mut drag = Drag::new(&plan, word);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        // Rest: Notices. Its place says the lower half of its header.
        aim(&mut drag, &plan, empty, Half::Upper);
        assert_eq!((drag.landing, drag.level), (Some(0), 0));
        aim(&mut drag, &plan, empty, Half::Lower);
        assert_eq!((drag.landing, drag.level), (Some(1), 1));
        plan.move_group(&drag.carried, 1, drag.level);
        assert_eq!(plan.within(plan.position(word).unwrap()), [empty]);
    }

    #[test]
    fn a_section_is_never_further_out_than_the_part_after_it() {
        let (mut plan, [_, _, special, _, school, _]) = sabbath();
        // Special and School are parts of Singing.
        plan.move_group(&plan.carried(special), 2, 1);
        plan.move_group(&plan.carried(school), 4, 1);
        let mut drag = Drag::new(&plan, school);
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
        let mut drag = Drag::new(&plan, hymn);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        // Rest: Singing, Special, Duet, School, Reading. Under Duet.
        aim(&mut drag, &plan, duet, Half::Lower);
        assert_eq!((drag.landing, drag.level), (Some(3), 2));
        plan.move_steps(&drag.carried, 3);
        assert_eq!(
            plan.within(plan.position(hymn).unwrap()),
            [singing, special]
        );
        // Over Singing's header: the plan's own level.
        let mut drag = Drag::new(&plan, hymn);
        drag.to(Point::new(100.0, 100.0));
        drag.to(Point::new(100.0, 110.0));
        aim(&mut drag, &plan, singing, Half::Upper);
        assert_eq!((drag.landing, drag.level), (Some(0), 0));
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

    #[test]
    fn let_go_outside_the_list_it_lands_nowhere() {
        let (plan, [welcome, ..]) = sunday();
        let frames = frames(&[(Row::Whole(welcome), 40.0)]);
        assert_eq!(resolve_drop(Point::new(450.0, 20.0), &frames, &plan), None);
        assert_eq!(resolve_drop(Point::new(200.0, 700.0), &frames, &plan), None);
        assert_eq!(resolve_drop(Point::new(-1.0, 20.0), &frames, &plan), None);
        // An empty plan's list is no wider than any other.
        let empty = Plan::new("Empty");
        assert_eq!(resolve_drop(Point::new(450.0, 20.0), &frames, &empty), None);
    }

    #[test]
    fn an_empty_plan_takes_it_as_its_first_step() {
        let plan = Plan::new("Empty");
        let frames = frames(&[]);
        // Anywhere in the list: there is no row to aim at.
        for y in [0.0, 300.0, 599.0] {
            let target = resolve_drop(at(y), &frames, &plan);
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
            let target = resolve_drop(at(y), &frames, &plan);
            assert_eq!(target, Some(DropTarget::EndOfPlan), "at {y}");
        }
        assert_eq!(DropTarget::EndOfPlan.index(&plan), Some(2));
        // A plan whose rows have not been laid out yet is all end.
        let unseen = Frames {
            rows: Vec::new(),
            ..frames
        };
        assert_eq!(
            resolve_drop(at(10.0), &unseen, &plan),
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
        let land = |y| resolve_drop(at(y), &frames, &plan);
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
    }

    #[test]
    fn between_two_rows_it_lands_by_the_nearer_and_both_say_one_place() {
        let mut plan = Plan::new("Sunday");
        let welcome = plan.show(resource("Welcome"));
        let song = plan.show(resource("Song"));
        // Welcome, 60 of room (a place open for what is carried), Song.
        let mut frames = frames(&[(Row::Whole(welcome), 40.0), (Row::Whole(song), 40.0)]);
        frames.rows[1].1.y = 100.0;
        let land = |y| resolve_drop(at(y), &frames, &plan);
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
            resolve_drop(at(5.0), &frames, &plan),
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
        let land = |y| resolve_drop(at(y), &frames, &plan);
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
            resolve_drop(at(80.0), &frames, &plan),
            Some(DropTarget::Before(word))
        );
        // Open and aimed into Notices, it stays in Notices all over it.
        let held = Frames {
            gap: Some(gap),
            ..frames.clone()
        }
        .aimed_at(Some(DropTarget::IntoSection(notices)));
        for y in [41.0, 60.0, 89.0] {
            let target = resolve_drop(at(y), &held, &plan);
            assert_eq!(target, Some(DropTarget::IntoSection(notices)), "at {y}");
        }
        // Off it, the rows say where again.
        assert_eq!(
            resolve_drop(at(100.0), &held, &plan),
            Some(DropTarget::Before(word))
        );
        // Aimed at a row that is gone, the place holds nothing.
        let stale = held.aimed_at(Some(DropTarget::After(StepId::from_raw(9_999))));
        assert_eq!(
            resolve_drop(at(60.0), &stale, &plan),
            Some(DropTarget::IntoSection(notices)),
            "the nearer row, Notices' header"
        );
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
            resolve_drop(at(10.0), &frames, &plan),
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
        assert_eq!(frames.gap, None, "no place is open");
        // Under Worship's header, where Song's old place still is.
        assert_eq!(
            resolve_drop(Point::new(400.0, 145.0), &frames, &plan),
            Some(DropTarget::IntoSection(worship))
        );
        let open = [Key::Whole(welcome), Key::Gap];
        let frames = Frames::read(&places, &open, 30.0).unwrap();
        assert_eq!(frames.gap, Some(rect(150.0, 40.0)));
        // The list is told nothing once its rows fit: it is at its top.
        places.borrow_mut().insert(Key::Canvas, rect(100.0, 150.0));
        let frames = Frames::read(&places, &rows, 30.0).unwrap();
        assert_eq!(frames.rows[0].1, rect(100.0, 40.0));
        // And never scrolled past its end.
        places.borrow_mut().insert(Key::Canvas, rect(100.0, 210.0));
        let frames = Frames::read(&places, &rows, 30.0).unwrap();
        assert_eq!(frames.rows[0].1, rect(90.0, 40.0));
    }

    #[test]
    fn a_section_landed_among_steps_holds_only_its_own() {
        let (mut plan, [_, worship, song, hymn, word, reading]) = sunday();
        let more = plan.show(resource("More"));
        // Welcome; Worship [Song, Hymn]; Word [Reading, More].
        let mut drag = Drag::new(&plan, worship);
        // Rest: Welcome, Word, Reading, More. Over Reading's lower half:
        // between Reading and More, in Word.
        aim(&mut drag, &plan, reading, Half::Lower);
        assert_eq!(drag.landing, Some(3));
        assert!(drag.among(&plan));
        assert_eq!(drag.level, 1, "in Word");
        let at = drag.landing.unwrap();
        assert_eq!(
            place_section(&mut plan, &drag.carried, at, drag.level, true),
            Ok(true)
        );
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
}
