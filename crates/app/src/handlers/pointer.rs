//! The pointer over the dashboard. The button's and the cursor's arms stay
//! in one match, in the order they are tried: each goes to the first arm
//! whose guard holds. What happens on the stage window is let be; then a
//! pane's seam being pulled comes first, then what is carried (from the
//! library, the search or the plan itself), a section's head, a sound's
//! line, a section's foot and a rail pull. [`App::gesture`] says which of
//! them holds the pointer, in that order.
//!
//! What is carried lands by where the pointer is among the plan's rows as
//! they were laid out ([`App::drop_target`]), not by the row it last came
//! onto: so it lands under the last row too, and in a plan with no rows.
//! Where it is aimed is worked out as it moves, with what letting go there
//! would make ([`drag::resolve_drop`]); letting go makes that one command.

use std::time::{Duration, Instant};

use iced::{Task, window};
use lantern_engine::{Step, StepId};

use crate::handlers::PlanEditMsg;
use crate::handlers::plan_edit::{foot_end, pull_head};
use crate::keys::Op;
use crate::library::search::SearchMsg;
use crate::plan::drag::{Carry, DragPayload, DragSource, DropCtx, Half, Refusal, Resolved, Verb};
use crate::plan::{drag, edit, rail};
use crate::windows::Role;
use crate::{App, Clicked, Message, mode};

/// The pointer over the dashboard: its button, where it moves, and the
/// rows and things it is over or clicks.
#[derive(Debug, Clone)]
pub(crate) enum PointerMsg {
    /// A result or plan step was clicked: a single click lines it up, a
    /// double click also shows it.
    Click(Clicked),
    /// The pointer went over half of a plan row, or off it.
    Hover(Option<(StepId, Half)>),
    /// The pointer left this plan row. Only clears the hover if it's still
    /// this row's: entering the next row may come first.
    Unhover(StepId),
    /// The pointer left the plan list: a drag let go now goes nowhere.
    LeftPlan,
    /// The left button went down (`true`) or up in a window; `None` for a
    /// script, which has no window.
    Button(Option<window::Id>, bool),
    /// The pointer moved in a window, while a row is held.
    Cursor(Option<window::Id>, iced::Point),
}

impl App {
    pub(crate) fn handle_pointer(&mut self, message: PointerMsg) -> Task<Message> {
        // Under an open popover no row is hovered, pressed or clicked: a
        // press off its card only closes it.
        if self.input_scope() == crate::input::InputScope::Popover
            && matches!(
                message,
                PointerMsg::Hover(_) | PointerMsg::Click(_) | PointerMsg::Button(_, true)
            )
        {
            return Task::none();
        }
        match message {
            PointerMsg::Hover(row) => {
                // Ignore background hover updates while a modal overlay is open.
                if self.rail.ring.is_some() {
                    return Task::none();
                }
                self.hovered = row;
                // A section's head pulled over a row: the section starts
                // there, or where it was if it can't. Its header moves as it
                // goes, so the header coming under the pointer is no row.
                if let Some((section, was, refused)) = &mut self.plan_edit.head
                    && let Some((over, _)) = row.filter(|(over, _)| *over != *section)
                {
                    let pulled = pull_head(was, *section, over);
                    *refused = pulled.is_none();
                    let to = pulled.unwrap_or_else(|| was.clone());
                    // The whole pull, press to release, is one edit.
                    let edit = lantern_engine::Edit::new("Move section start")
                        .merging(lantern_engine::Merge::Gesture);
                    self.engine.0.edit_plan_as(edit, |plan| *plan = to);
                }
                // A sound's line pulled over a row: it stops there, where
                // it can, under a step after its own.
                if let Some((owner, to)) = &mut self.plan_edit.sound_end
                    && let Some((over, _)) = row
                {
                    let plan = self.engine.0.plan();
                    let at = |id| plan.position(id);
                    let can = plan.get(over).is_some_and(|step| !step.is_section())
                        && at(over).zip(at(*owner)).is_some_and(|(o, w)| o >= w);
                    *to = can.then_some(over);
                }
                // A section's foot pulled over a row: where it would end.
                if let Some((section, last)) = &mut self.plan_edit.foot
                    && let Some((over, _)) = row
                {
                    *last = foot_end(&self.engine.0.plan(), *section, over);
                }
                self.aim();
                self.aim_pull();
            }
            PointerMsg::Unhover(row) => {
                if self.hovered.is_some_and(|(over, _)| over == row) {
                    self.hovered = None;
                }
            }
            PointerMsg::LeftPlan => {
                if let Some(carry) = &mut self.carry {
                    carry.landing = None;
                    carry.aimed = None;
                }
            }
            // Only the dashboard's pointer: not the stage's, nor a stray
            // window's.
            PointerMsg::Button(Some(window), _) | PointerMsg::Cursor(Some(window), _)
                if self.windows.role(window) != Role::Dashboard => {}
            PointerMsg::Cursor(_, at) if self.windows.resizing.is_some() => {
                let side = self.windows.resizing.expect("checked above");
                self.drag_side(side, Some(at.x));
            }
            PointerMsg::Button(_, false) if self.windows.resizing.is_some() => {
                self.windows.resizing = None;
                self.carry.take_if(|carry| carry.is_rows());
                self.keep_layout();
            }
            PointerMsg::Cursor(_, at) => {
                // Pulling at a row the run won't let move is refused where
                // it can be seen, once.
                if let Some((from, pulled)) = &mut self.balk {
                    let from = *from.get_or_insert(at);
                    if !*pulled && from.distance(at) > 6.0 {
                        *pulled = true;
                        self.refuse(match self.service.unlocked {
                            Some(_) => "only what is still ahead can change",
                            None => "the plan is locked while it runs",
                        });
                    }
                }
                // What is carried lands by where the pointer is among the
                // rows, or under them all.
                if let Some(carry) = &mut self.carry {
                    carry.to(at);
                }
                if let Some(pull) = &mut self.rail.pull {
                    pull.to(at);
                }
                self.aim();
                self.aim_pull();
            }
            // Pressed on a file of the library, on a step it always has,
            // on a folder of its tree, or on a result of the search: it may
            // be carried into the plan. Until it is pulled past its slop it
            // is a click still, and its row's to take.
            PointerMsg::Button(_, true) if self.shelf.hover.is_some() && self.can_edit() => {
                let held = self
                    .shelf
                    .hover
                    .clone()
                    .and_then(|grip| self.held_payload(&grip));
                self.held_press(held);
            }
            // Let go over the plan: it lands where it was aimed. Pulled far
            // enough to be carried, it was no click, wherever it was let
            // go; not pulled, it is its row's click and nothing here.
            PointerMsg::Button(_, false) if self.carry.is_some() => return self.let_go_carry(),
            // A dot let go: where it was pressed it is a click, and the
            // step goes on or waits. Pulled to another step's, a loop is
            // drawn back up to it, or the steps down to it are joined.
            // A section's head let go: it starts where it was
            // pulled to, as it is shown already.
            PointerMsg::Button(_, false) if self.plan_edit.head.is_some() => {
                if let Some((section, was, refused)) = self.plan_edit.head.take() {
                    if refused {
                        self.refuse("It can't start there");
                    }
                    // The pull is over: the next edit is one of its own.
                    // Pulled back where it began, it left nothing to undo.
                    self.engine.0.seal_edit();
                    let mut now = self.engine.0.plan();
                    now.keep_section_colors();
                    if now != was {
                        self.motion.changed(section);
                    }
                    return self.preload();
                }
            }
            // A sound's line let go: it keeps going to where it was pulled,
            // or plays for its step alone, pulled back up to it.
            PointerMsg::Button(_, false) if self.plan_edit.sound_end.is_some() => {
                if let Some((owner, to)) = self.plan_edit.sound_end.take() {
                    let was = self
                        .engine
                        .0
                        .plan()
                        .get(owner)
                        .and_then(|step| step.sound.as_ref()?.until);
                    match to.map(|to| (to != owner).then_some(to)) {
                        Some(until) if until == was => {}
                        Some(until) => self.set_until(owner, until),
                        None => self.refuse("It keeps going only under the steps after its own"),
                    }
                }
            }
            // A section's foot let go: it ends where it was
            // pulled to.
            PointerMsg::Button(_, false) if self.plan_edit.foot.is_some() => {
                if let Some((section, Some(last))) = self.plan_edit.foot.take() {
                    match self.checked_edit("End section", |plan| {
                        plan.reach_section(section, Some(last))
                    }) {
                        Ok(()) => self.motion.changed(section),
                        Err(why) => self.refuse(match why {
                            lantern_engine::BracketError::HalfOver(_) => {
                                "It would take in a part of another section"
                            }
                            lantern_engine::BracketError::Cuts(_) => {
                                "It would cut a drawn order in two"
                            }
                            lantern_engine::BracketError::TooDeep => {
                                "Sections go no deeper than that"
                            }
                            _ => "It can't end there",
                        }),
                    }
                    return self.preload();
                }
            }
            PointerMsg::Button(_, false) if self.rail.pull.is_some() => {
                let pull = self.rail.pull.take().expect("checked above");
                match (pull.moving, pull.would, pull.toggle) {
                    (false, _, Some(on)) => {
                        let step = lantern_engine::FlowOf::Step(pull.from);
                        return self.update(Message::Rail(rail::Act::SetJoined(step, on)));
                    }
                    // A line let go where it was pressed: the steps it holds
                    // are picked together, to be carried as one.
                    (false, _, None) if pull.line.is_some() => {
                        let steps = pull
                            .line
                            .map(|line| self.engine.0.plan().span_steps(line))
                            .unwrap_or_default();
                        if let Some(first) = steps.first() {
                            self.selected = Some(*first);
                            self.plan_edit.picked = steps;
                        }
                        // The line itself is what Delete would take away.
                        self.rail.line_picked = pull.line;
                    }
                    // Out of the loop whose line it began on.
                    (true, Some(rail::Would::Rub { first, last }), _) if pull.rubs => {
                        if let Some(line) = pull.line {
                            let rubbed = self.try_edit("Take out of loop", |plan| {
                                let (a, b) = (plan.steps()[first].id, plan.steps()[last].id);
                                plan.rub_loop(line, a, b)
                            });
                            if rubbed.is_some() {
                                self.motion.changed(pull.from);
                            }
                        }
                        return self.preload();
                    }
                    (true, Some(rail::Would::Loop { first, last }), _) => {
                        let looped = self.try_edit("Repeat", |plan| {
                            let (a, b) = (plan.steps()[last].id, plan.steps()[first].id);
                            plan.loop_by_hand(a, b)
                        });
                        if looped.is_some() {
                            self.motion.changed(pull.from);
                        }
                        return self.preload();
                    }
                    (true, Some(rail::Would::Join { first, last }), _) => {
                        self.try_edit("Join", |plan| {
                            let (a, b) = (plan.steps()[first].id, plan.steps()[last].id);
                            plan.join_over(a, b)
                        });
                    }
                    (
                        true,
                        Some(
                            rail::Would::Shuffle { first, last } | rail::Would::Rub { first, last },
                        ),
                        _,
                    ) => {
                        let drawn = self.try_edit("Shuffle", |plan| {
                            let (a, b) = (plan.steps()[first].id, plan.steps()[last].id);
                            plan.draw_over(a, b)
                        });
                        if drawn.is_some() {
                            self.motion.changed(pull.from);
                        }
                        return self.preload();
                    }
                    // What can't be: its line shakes and flashes where it
                    // was pulled, while why is said.
                    (true, Some(rail::Would::Not { why, first, last }), _) => {
                        self.refuse(rail::why_not(why, pull.side));
                        self.rail.alarm_pull = Some((pull.side, first, last));
                    }
                    _ => {}
                }
            }
            PointerMsg::Button(_, true) => {
                // A press off the library: nothing of it is held, and what
                // the last press there was pulled into is over.
                self.held_press(None);
                let plan = self.engine.0.plan();
                // Only a step the mode lets change is picked up: in a run,
                // one still ahead, once the plan is unlocked. A section, by
                // its header, only while planning.
                let running = self.plays_a_plan();
                let section = |step: StepId| plan.get(step).is_some_and(Step::is_section);
                // Not from the rail: a dot pressed there is its own thing.
                // With Shift held a press on a row begins a box, not a
                // carry.
                if self.plan_edit.foot.is_none()
                    && self.plan_edit.sound_end.is_none()
                    && self.plan_edit.head.is_none()
                    && self.plan_edit.editing.is_none()
                    && !self.mods.shift()
                {
                    // One of the steps picked together carries them all.
                    let picked = &self.plan_edit.picked;
                    self.carry = self
                        .hovered
                        .filter(|_| self.rail.over.is_none() && self.rail.pull.is_none())
                        .filter(|(step, _)| {
                            self.can_edit()
                                && (!running || (self.ahead(&plan, *step) && !section(*step)))
                        })
                        .map(|(step, _)| Carry::rows(&plan, step, picked));
                }
                // A section's loop or drawn order picked by its line is
                // the section's: one of its steps carries the section.
                if let Some(section) = self
                    .rail
                    .line_picked
                    .and_then(|line| plan.span(line))
                    .and_then(|span| match span.over {
                        lantern_engine::Over::Section(id) => Some(id),
                        _ => None,
                    })
                    && self.carry.as_ref().is_some_and(|carry| {
                        carry
                            .step
                            .is_some_and(|step| self.plan_edit.picked.contains(&step))
                    })
                {
                    self.carry = Some(Carry::rows(&plan, section, &[]));
                }
                if running && self.carry.is_none() && self.hovered.is_some() {
                    self.balk = Some((None, false));
                }
            }
            PointerMsg::Button(_, false) => {}
            PointerMsg::Click(target) => {
                // A file's or a result's row pulled far enough to be
                // carried was not clicked, let go on itself or not.
                if matches!(target, Clicked::Shelf(_) | Clicked::Result(_)) && !self.held_clicked()
                {
                    return Task::none();
                }
                let now = Instant::now();
                let double = self.last_click.take().is_some_and(|(last, at)| {
                    last == target && now.duration_since(at) < DOUBLE_CLICK
                });
                if !double {
                    self.last_click = Some((target.clone(), now));
                }
                // Twice on a section renames it where its name is, while
                // planning: its arrow folds it. In a service it folds, and
                // must not also go live.
                let section = match &target {
                    Clicked::Step(id) => Some(*id)
                        .filter(|id| self.engine.0.plan().get(*id).is_some_and(Step::is_section)),
                    _ => None,
                };
                let lined_up = match target {
                    Clicked::Result(id) => {
                        let (ctrl, shift) = (self.mods.control(), self.mods.shift());
                        let anchored = shift && self.searching.search.picked().is_some();
                        self.searching.search.pick_many(&id, ctrl, shift);
                        // Shift keeps where it was taken from.
                        match anchored {
                            true => Task::none(),
                            false => self.update(Message::Search(SearchMsg::Pick(id))),
                        }
                    }
                    // On the spine a second click on the step looked at
                    // lets go of it; twice at once still shows it.
                    Clicked::Step(step)
                        if !double && self.spine_shown() && self.selected == Some(step) =>
                    {
                        self.selected = None;
                        Task::none()
                    }
                    Clicked::Step(step) => {
                        self.update(Message::PlanEdit(PlanEditMsg::Select(step)))
                    }
                    Clicked::Standby(id) => self.line_up_standby(&id),
                    // Looked at on this screen; the plan's selection
                    // stays, so it is added after the selected step.
                    Clicked::Shelf(id) => {
                        let (ctrl, shift) = (self.mods.control(), self.mods.shift());
                        self.shelf_pick_many(&id, ctrl, shift);
                        if let Some(file) = self.shelf_file(&id) {
                            self.searching.search.unpick();
                            // Shift keeps where it was taken from.
                            if !shift || self.shelf.pick.is_none() {
                                self.shelf.pick = Some(id);
                            }
                            self.shelf.folder = None;
                            self.shelf.in_library = true;
                            self.engine.0.preview(file);
                        }
                        self.preload()
                    }
                };
                if double && let Some(section) = section {
                    let planning = self.service.mode == mode::Mode::Plan && self.can_edit();
                    let does = match planning {
                        true => PlanEditMsg::EditStep(Some((section, edit::Part::Name))),
                        false => PlanEditMsg::Fold(section),
                    };
                    return Task::batch([lined_up, self.update(Message::PlanEdit(does))]);
                }
                if double
                    && self.shelf.many.len() < 2
                    && self.searching.search.together().is_empty()
                {
                    return Task::batch([lined_up, self.op(Op::Take)]);
                }
                return lined_up;
            }
        }
        Task::none()
    }

    /// Lets go of what is carried: where it was pulled into a carry, it
    /// lands where it was aimed, as the one command letting go there
    /// makes, or it is refused, saying why. Not pulled, it was a click.
    fn let_go_carry(&mut self) -> Task<Message> {
        let carry = match self.carry.as_ref().is_some_and(Carry::is_rows) {
            true => self.carry.take().filter(|carry| carry.moving),
            false => self.held_let_go(),
        };
        let Some(carry) = carry else {
            return Task::none();
        };
        // Worked out again on the plan as it is now, which may have
        // changed since it was aimed.
        let plan = self.engine.0.plan();
        let outcome = carry.target().ok_or(Refusal::Nowhere).and_then(|target| {
            let ctx = DropCtx {
                plan: &plan,
                reached: self.reached(&plan),
                how: self.carry_how(),
                level: carry.is_rows().then_some(carry.level),
            };
            drag::resolve_drop(&carry.payload, target, ctx)
        });
        match outcome {
            Ok(resolved) => self.make_drop(carry, resolved),
            Err(refusal) => {
                self.refuse_drop(&carry, refusal);
                Task::none()
            }
        }
    }

    /// Makes what letting `carry` go made, and picks what came of it.
    fn make_drop(&mut self, carry: Carry, resolved: Resolved) -> Task<Message> {
        // A folder and its files are one edit: one undo takes all back.
        let edit = match carry.payload {
            DragPayload::Folder { .. } => lantern_engine::Edit::new("Add folder"),
            _ => resolved.command.edit(),
        };
        let command = resolved.command;
        let made = self
            .engine
            .0
            .edit_plan_as(edit, |plan| plan.apply_command(command));
        let delta = match made {
            Ok(delta) => delta,
            Err(why) => {
                self.refuse_drop(&carry, Refusal::Command(why));
                return Task::none();
            }
        };
        match (resolved.verb, &carry.payload) {
            (Verb::Attach { step, .. }, _) => {
                self.plan_edit.from_typed = None;
                self.selected = Some(step);
                self.plan_edit.picked = Vec::new();
                self.motion.changed(step);
            }
            (Verb::Move, _) => {
                if let Some(first) = delta.moved.first() {
                    self.motion.changed(*first);
                }
            }
            (Verb::Insert, DragPayload::Folder { .. }) => {
                self.selected = delta.section.or(delta.created.first().copied());
                self.plan_edit.picked = Vec::new();
            }
            // A new step opens on its name, as pressing it does.
            (Verb::Insert, DragPayload::NewStep(_)) => {
                self.plan_edit.picked = Vec::new();
                if let Some(id) = delta.created.first().copied() {
                    self.selected = Some(id);
                    return self.update(Message::PlanEdit(PlanEditMsg::EditStep(Some((
                        id,
                        edit::Part::Name,
                    )))));
                }
            }
            (Verb::Insert, payload) => {
                self.selected = delta.created.first().copied();
                self.plan_edit.picked = match delta.created.len() {
                    1 => Vec::new(),
                    _ => delta.created.clone(),
                };
                // What the library carried in is looked at, as its click
                // would; the search keeps what it has picked.
                if carry.source == DragSource::Library
                    && let DragPayload::Resources(files) = payload
                    && let Some(first) = files.first()
                {
                    self.shelf.pick = None;
                    self.shelf.many.clear();
                    self.engine.0.preview(first.clone());
                }
            }
        }
        self.preload()
    }

    /// Says why letting `carry` go made nothing, where that is worth
    /// saying: what would be cut shakes and flashes as it is said.
    fn refuse_drop(&mut self, carry: &Carry, refusal: Refusal) {
        let cuts = "It would cut a loop, a drawn order or a join";
        match refusal {
            // Let go where it was picked up, or off the plan with rows of
            // it: put back, nothing to say.
            Refusal::Unchanged => {}
            Refusal::Nowhere if carry.is_rows() => {}
            Refusal::Nowhere => self.refuse("Drop inside the plan"),
            Refusal::Behind => self.refuse("Only what is still ahead can change"),
            Refusal::EmptyFolder => self.refuse("That folder has nothing to put in"),
            Refusal::TooDeep => self.refuse("Sections go no deeper than that"),
            Refusal::Command(lantern_engine::PlanCommandError::Carry(
                lantern_engine::CarryError::Crosses(spans),
            )) => {
                // The plan's own words for this don't name the keys: steps
                // can be cut loose, or stripped of their flows; a section
                // can't.
                match carry.is_section() {
                    true => self.refuse(cuts),
                    false => {
                        self.refuse(format!("{cuts}. Ctrl cuts it loose, Alt strips its flows"))
                    }
                }
                self.alarm = (carry.carried.clone(), spans);
            }
            Refusal::Command(lantern_engine::PlanCommandError::Cuts(span)) => {
                self.refuse(cuts);
                self.alarm = (carry.carried.clone(), vec![span]);
            }
            Refusal::Command(why) => {
                self.refuse(why.to_string());
                if carry.is_rows() {
                    self.alarm = (carry.carried.clone(), Vec::new());
                }
            }
        }
    }

    /// How steps are carried, by the keys held: as they are, cut loose
    /// from what they are in with others (Ctrl), or stripped of every
    /// flow (Alt).
    pub(crate) fn carry_how(&self) -> lantern_engine::Carry {
        match (self.mods.alt(), self.mods.control()) {
            (true, _) => lantern_engine::Carry::Stripped,
            (false, true) => lantern_engine::Carry::CutLoose,
            (false, false) => lantern_engine::Carry::Whole,
        }
    }

    /// What is carried, while it is pulled past its slop.
    pub(crate) fn carrying(&self) -> Option<&Carry> {
        self.carry.as_ref().filter(|carry| carry.moving)
    }

    /// Rows of the plan carried about it, while they are pulled.
    pub(crate) fn carrying_rows(&self) -> Option<&Carry> {
        self.carrying().filter(|carry| carry.is_rows())
    }

    /// What is carried in from the library or the search, while it is
    /// pulled.
    pub(crate) fn carrying_in(&self) -> Option<&Carry> {
        self.carrying().filter(|carry| !carry.is_rows())
    }

    /// Where what is carried would land if let go now, as what letting go
    /// would make has it: the index among the rows that stay, how far in,
    /// and the section it would be a part of. Worked out as it was aimed,
    /// not as it is drawn.
    pub(crate) fn carry_gap(&self) -> Option<(usize, u8, Option<StepId>)> {
        self.carrying()?.gap()
    }

    /// Works out what a dot held down would do, let go where the
    /// pointer is: over a step's rail, or over its row.
    pub(crate) fn aim_pull(&mut self) {
        let over = self.rail.over.or(self.hovered.map(|(step, _)| step));
        let plan = self.engine.0.plan();
        if let Some(pull) = &mut self.rail.pull {
            pull.aim(&plan, over);
        }
    }

    /// Aims what is carried where the pointer is among the plan's rows as
    /// they were last laid out, and works out what letting go there would
    /// do. Before the list is laid out, the row half under the pointer
    /// says, and off every row it stays where it was aimed.
    pub(crate) fn aim(&mut self) {
        let Some(carry) = self.carrying() else {
            return;
        };
        let plan = self.engine.0.plan();
        let target = match self.plan_laid_out() {
            true => self.drop_target(carry.at, &plan, carry),
            false => self
                .hovered
                .map(|(over, half)| drag::hovered_target(&plan, over, half))
                .or(carry.target()),
        };
        let (reached, how) = (self.reached(&plan), self.carry_how());
        if let Some(carry) = self.carry.as_mut() {
            carry.aim_at(target, &plan, reached, how);
        }
    }
}

/// Two clicks on the same thing this close together are a double click.
pub(crate) const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// The left button going down or up, for dragging plan rows. Every press
/// counts, even one a button took: the row's button takes it.
pub(crate) fn pointer_event(
    event: iced::Event,
    _: iced::event::Status,
    window: window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
            Some(Message::Pointer(PointerMsg::Button(Some(window), true)))
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
            Some(Message::Pointer(PointerMsg::Button(Some(window), false)))
        }
        // Where the pointer is, is only noted: nothing is told, so a
        // moving pointer draws nothing again. A right click reads it.
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            POINTER_X.store(position.x.to_bits(), std::sync::atomic::Ordering::Relaxed);
            POINTER_Y.store(position.y.to_bits(), std::sync::atomic::Ordering::Relaxed);
            None
        }
        _ => None,
    }
}

/// Where the pointer last was, in whichever window it was in.
pub(crate) static POINTER_X: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub(crate) static POINTER_Y: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub(crate) fn pointer_at() -> iced::Point {
    let read = |at: &std::sync::atomic::AtomicU32| {
        f32::from_bits(at.load(std::sync::atomic::Ordering::Relaxed))
    };
    iced::Point::new(read(&POINTER_X), read(&POINTER_Y))
}

/// Where the pointer moved, while a plan row or a pane's edge is held.
pub(crate) fn cursor_event(
    event: iced::Event,
    _: iced::event::Status,
    window: window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::Pointer(PointerMsg::Cursor(Some(window), position)))
        }
        _ => None,
    }
}
