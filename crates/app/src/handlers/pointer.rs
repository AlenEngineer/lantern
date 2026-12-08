//! The pointer over the dashboard. The button's and the cursor's arms stay
//! in one match, in the order they are tried: each goes to the first arm
//! whose guard holds. What happens on the stage window is let be; then a
//! pane's seam being pulled comes first, then something carried from the
//! library, a section's head, a sound's line, a section's foot and a rail
//! pull, and a plan row comes last. [`App::gesture`] says which of them
//! holds the pointer, in that order.
//!
//! What is carried from the library lands by where the pointer is among
//! the plan's rows as they were laid out ([`App::drop_target`]), not by
//! the row it last came onto: so it lands under the last row too, and in
//! a plan with no rows.

use std::time::{Duration, Instant};

use iced::{Task, window};
use lantern_engine::{Plan, Step, StepId};

use crate::handlers::PlanEditMsg;
use crate::handlers::plan_edit::{foot_end, pull_head};
use crate::keys::Op;
use crate::library::search::SearchMsg;
use crate::library::shelf;
use crate::plan::drag::{Drag, Half};
use crate::plan::{drag, edit, rail};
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
                if let Some(drag) = &mut self.drag {
                    drag.landing = None;
                }
                if let Some(carried) = &mut self.shelf.carried {
                    carried.target = None;
                }
            }
            PointerMsg::Button(window, _) | PointerMsg::Cursor(window, _)
                if window.is_some() && window == self.windows.stage => {}
            PointerMsg::Cursor(_, at) if self.windows.resizing.is_some() => {
                let side = self.windows.resizing.expect("checked above");
                self.drag_side(side, Some(at.x));
            }
            PointerMsg::Button(_, false) if self.windows.resizing.is_some() => {
                self.windows.resizing = None;
                self.drag = None;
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
                if let Some(carried) = &mut self.shelf.carried {
                    carried.to(at);
                }
                // What is carried in lands by where the pointer is among
                // the rows, or under them all.
                if let Some(aimed) = self
                    .shelf
                    .carried
                    .as_ref()
                    .filter(|held| held.moving)
                    .map(|held| held.target)
                {
                    let target = self.drop_target(at, &self.engine.0.plan(), aimed);
                    if let Some(carried) = &mut self.shelf.carried {
                        carried.target = target;
                    }
                }
                if let Some(drag) = &mut self.drag {
                    drag.to(at);
                }
                if let Some(pull) = &mut self.rail.pull {
                    pull.to(at);
                }
                self.aim();
                self.aim_pull();
            }
            // Pressed on a file of the library, on a step it always has,
            // or on a folder of its tree: it may be carried into the plan.
            // Until it is pulled past its slop it is a click still, and
            // its row's to take.
            PointerMsg::Button(_, true) if self.shelf.hover.is_some() && self.can_edit() => {
                let held = match &self.shelf.hover {
                    Some(shelf::Grip::File(id)) => self.shelf_file(id).map(shelf::Held::File),
                    Some(shelf::Grip::New(new)) => Some(shelf::Held::New(*new)),
                    // A folder with its files, as its row counts them. One
                    // with none has nothing to carry: its press is a click.
                    Some(shelf::Grip::Folder(folder)) => {
                        let items: Vec<_> = self
                            .shelf_folder_files(folder)
                            .iter()
                            .map(|file| (**file).clone())
                            .collect();
                        let folder = folder.clone();
                        (!items.is_empty()).then_some(shelf::Held::Folder { folder, items })
                    }
                    None => None,
                }
                .map(shelf::Carried::new);
                self.shelf.press(held);
                // One of the files picked together carries them all, in
                // their order.
                let together: Vec<_> = self
                    .shelf
                    .many
                    .iter()
                    .filter_map(|id| self.shelf_file(id))
                    .collect();
                if let Some(carried) = self.shelf.carried.as_mut()
                    && let Some(held) = carried.file()
                    && together.len() > 1
                    && together.iter().any(|file| file.id == held.id)
                {
                    let mut all = together.into_iter();
                    if let Some(first) = all.next() {
                        carried.what = shelf::Held::File(first);
                        carried.more = all.collect();
                    }
                }
            }
            // Let go over the plan: it goes in where the gap showed. Pulled
            // far enough to be carried, it was no click, wherever it was
            // let go; not pulled, it is its row's click and nothing here.
            PointerMsg::Button(_, false) if self.shelf.carried.is_some() => {
                // Where it would land, asked while it is still held.
                let plan = self.engine.0.plan();
                let was_moving = self
                    .shelf
                    .carried
                    .as_ref()
                    .is_some_and(|carried| carried.moving);
                let landing = self.carried_place(&plan);
                let carried = self.shelf.let_go();
                // Dropping a single audio file directly onto a picture/still
                // step pairs the sound with that step instead of inserting a
                // separate audio step.
                if let Some(carried) = carried.as_ref()
                    && carried.more.is_empty()
                    && let shelf::Held::File(audio) = &carried.what
                    && audio.kind == lantern_engine::Kind::Audio
                    && let Some((target_id, _)) = self.hovered
                    && plan
                        .get(target_id)
                        .is_some_and(crate::plan::edit::takes_sound)
                {
                    let sound = Some(Box::new(lantern_engine::StepSound::new((**audio).clone())));
                    let set = lantern_engine::PlanCommand::SetStepSound {
                        id: target_id,
                        sound,
                    };
                    if self.engine.0.apply_command(set).is_ok() {
                        self.plan_edit.from_typed = None;
                    }
                    self.selected = Some(target_id);
                    self.plan_edit.picked = Vec::new();
                    self.motion.changed(target_id);
                    return self.preload();
                }
                // A folder goes in as a section of its own, named for it,
                // that holds its files and none of the rows after them.
                if let Some((carried, (at, section))) = carried.as_ref().zip(landing)
                    && let shelf::Held::Folder { folder, items } = &carried.what
                {
                    let laid = self.checked_edit("Add folder", |plan| {
                        drag::lay_folder(plan, at, section, folder.name(), items)
                    });
                    match laid {
                        Ok(ids) => {
                            self.selected = ids.first().copied();
                            self.plan_edit.picked = Vec::new();
                        }
                        Err(why) => self.refuse(why.why()),
                    }
                    return self.preload();
                }
                if was_moving && landing.is_none() {
                    self.refuse("Drop inside the plan");
                    return Task::none();
                }
                if let Some((carried, (at, section))) = carried.zip(landing) {
                    let steps = carried.steps();
                    let edit = lantern_engine::Edit::new(match steps.len() {
                        1 => "Add step".to_string(),
                        n => format!("Add {n} steps"),
                    });
                    let ids = self.engine.0.edit_plan_as(edit, |plan| {
                        steps
                            .into_iter()
                            .enumerate()
                            .map(|(n, (label, action))| {
                                // In the section it was let go in, where it
                                // names one: a section that ends shut takes
                                // nothing put at its end by number alone.
                                let index = at + n;
                                let to = lantern_engine::Place { index, section };
                                section
                                    .and_then(|_| {
                                        plan.insert_at(to, label.clone(), action.clone()).ok()
                                    })
                                    .unwrap_or_else(|| plan.insert(index, label, action))
                            })
                            .collect::<Vec<_>>()
                    });
                    self.selected = ids.first().copied();
                    self.plan_edit.picked = match ids.len() {
                        1 => Vec::new(),
                        _ => ids,
                    };
                    match carried.what {
                        shelf::Held::File(file) => {
                            self.shelf.pick = None;
                            self.shelf.many.clear();
                            self.engine.0.preview(file);
                            return self.preload();
                        }
                        // A new step opens on its name, as pressing it does.
                        shelf::Held::New(_) => {
                            let id = self.selected.expect("one step was put in");
                            return self.update(Message::PlanEdit(PlanEditMsg::EditStep(Some((
                                id,
                                edit::Part::Name,
                            )))));
                        }
                        // Put in above, as a section.
                        shelf::Held::Folder { .. } => {}
                    }
                }
            }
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
                self.shelf.press(None);
                let plan = self.engine.0.plan();
                // Only a step the mode lets change is picked up: in a run,
                // one still ahead, once the plan is unlocked. A section, by
                // its header, only while planning.
                let running = self.service.mode == mode::Mode::Run;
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
                    self.drag = self
                        .hovered
                        .filter(|_| self.rail.over.is_none() && self.rail.pull.is_none())
                        .filter(|(step, _)| {
                            self.can_edit()
                                && (!running || (self.ahead(&plan, *step) && !section(*step)))
                        })
                        .map(|(step, _)| Drag::new(&plan, step));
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
                    && self
                        .drag
                        .as_ref()
                        .is_some_and(|drag| self.plan_edit.picked.contains(&drag.step))
                {
                    self.drag = Some(Drag::new(&plan, section));
                }
                // One of the steps picked together carries them all.
                if let Some(drag) = self.drag.as_mut()
                    && !drag.is_section()
                    && self.plan_edit.picked.len() > 1
                    && self.plan_edit.picked.contains(&drag.step)
                {
                    let mut all: Vec<(usize, StepId)> = self
                        .plan_edit
                        .picked
                        .iter()
                        .filter_map(|id| Some((plan.position(*id)?, *id)))
                        .collect();
                    all.sort_unstable();
                    drag.carried = all.into_iter().map(|(_, id)| id).collect();
                }
                if running && self.drag.is_none() && self.hovered.is_some() {
                    self.balk = Some((None, false));
                }
            }
            PointerMsg::Button(_, false) => {
                let dropped = self.drag.take().filter(|drag| drag.moving);
                // In a run it lands after the step the service is at, or
                // not at all.
                let reached = (self.service.mode == mode::Mode::Run)
                    .then(|| self.engine.0.current_step())
                    .flatten()
                    .and_then(|step| self.engine.0.plan().position(step.id));
                let dropped = dropped.filter(|drag| {
                    drag.landing
                        .is_none_or(|at| reached.is_none_or(|reached| at > reached))
                });
                // Let go where it was picked up, nothing moved: unless a
                // section went in or out a level there.
                let dropped = dropped
                    .and_then(|d| d.landing.map(|at| (d, at)))
                    .filter(|(drag, at)| *at != drag.home || drag.nests());
                if let Some((drag, at)) = dropped {
                    // Steps are carried by the rules for what they are in
                    // a flow with: refused where a loop, a drawn order or
                    // a join would be cut, unless a key says to cut it.
                    if !drag.is_section() {
                        let plan = self.engine.0.plan();
                        let (place, how) = (self.carry_place(&plan, &drag, at), self.carry_how());
                        let carried =
                            self.checked_edit("Move", |plan| plan.carry(&drag.carried, place, how));
                        if let Err(why) = carried {
                            // The plan's own words for this don't name the keys.
                            let spans = match why {
                                lantern_engine::CarryError::Crosses(spans) => {
                                    self.refuse(
                                        "It would cut a loop, a drawn order or a join. Ctrl cuts it loose, Alt strips its flows",
                                    );
                                    spans
                                }
                                why => {
                                    self.refuse(why.to_string());
                                    Vec::new()
                                }
                            };
                            self.alarm = (drag.carried.clone(), spans);
                            return Task::none();
                        }
                        if let Some(first) = drag.carried.first() {
                            self.motion.changed(*first);
                        }
                        return self.preload();
                    }
                    // A section laid in amongst the steps of a loop, a
                    // drawn order or a join would cut it: refused.
                    let plan = self.engine.0.plan();
                    let among = drag.among(&plan);
                    let cuts = drag::section_cuts(&plan, &drag.carried, at, drag.level, among);
                    if !cuts.is_empty() {
                        self.refuse("It would cut a loop, a drawn order or a join");
                        self.alarm = (drag.carried.clone(), cuts);
                        return Task::none();
                    }
                    let placed = self.try_edit("Move section", |plan| {
                        drag::place_section(plan, &drag.carried, at, drag.level, among)
                    });
                    if placed.is_none() {
                        self.alarm = (drag.carried.clone(), Vec::new());
                        return Task::none();
                    }
                    if let Some(first) = drag.carried.first() {
                        self.motion.changed(*first);
                    }
                    return self.preload();
                }
            }
            PointerMsg::Click(target) => {
                // A file's row pulled far enough to be carried was not
                // clicked, let go on itself or not.
                if matches!(target, Clicked::Shelf(_)) && !self.shelf.clicked() {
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

    /// Where in `plan` what is carried from the library would land, and
    /// the section it would go into where the pointer names one: by where
    /// the pointer is among the plan's rows. Nowhere while it isn't over
    /// the plan's list, or isn't being carried. In a run, only after the
    /// step the service is at.
    pub(crate) fn carried_place(&self, plan: &Plan) -> Option<(usize, Option<StepId>)> {
        let target = self
            .shelf
            .carried
            .as_ref()
            .filter(|carried| carried.moving)?
            .target?;
        self.drop_place(plan, target)
    }

    /// Where in `plan` what is carried from the library would land.
    pub(crate) fn carry_landing(&self, plan: &Plan) -> Option<usize> {
        self.carried_place(plan).map(|(at, _)| at)
    }

    /// Where steps carried to `at` among the rows that stay would land:
    /// in the section as far in as the drag is held, of those that end
    /// there, or else the innermost.
    pub(crate) fn carry_place(&self, plan: &Plan, drag: &Drag, at: usize) -> lantern_engine::Place {
        let landings = plan.landings(&drag.carried, at);
        let level = |section: &Option<StepId>| {
            section
                .and_then(|id| plan.get(id))
                .and_then(|step| step.depth())
                .map_or(0, |depth| depth + 1)
        };
        let section = landings
            .iter()
            .find(|section| level(section) == drag.level)
            .or(landings.first())
            .copied()
            .flatten();
        lantern_engine::Place { index: at, section }
    }

    /// Where what is held would land if let go now, as the plan has it:
    /// the index among the rows that stay, how far in, and the section it
    /// would be a part of. Steps land as [`App::carry_place`] puts them, a
    /// section as a dry run of its drop has it, and a file from the
    /// library in the section that holds where it goes in; a section that
    /// ends shut takes nothing at its end. A folder from the library
    /// lands as [`drag::folder_place`] puts its section.
    pub(crate) fn carry_target(&self, plan: &Plan) -> Option<(usize, u8, Option<StepId>)> {
        let level = |section: Option<StepId>| {
            section
                .and_then(|id| plan.get(id))
                .and_then(Step::depth)
                .map_or(0, |depth| depth + 1)
        };
        let Some(drag) = self.drag.as_ref().filter(|drag| drag.moving) else {
            let (at, into) = self.carried_place(plan)?;
            // A folder lands as a section: beside the one that ends
            // there, not in it.
            let folder = self
                .shelf
                .carried
                .as_ref()
                .is_some_and(|carried| matches!(carried.what, shelf::Held::Folder { .. }));
            if folder {
                let place = drag::folder_place(plan, at, into);
                return Some((at, drag::folder_level(plan, place), place.section));
            }
            // In the section the pointer names, or else the one that
            // holds where it goes in.
            let (level, section) = match into.and_then(|id| plan.get(id)).and_then(Step::depth) {
                Some(depth) => (depth + 1, into),
                None => plan.level_put_at(at),
            };
            return Some((at, level, section));
        };
        let at = drag.landing?;
        if !drag.is_section() {
            let section = self.carry_place(plan, drag, at).section;
            return Some((at, level(section), section));
        }
        let mut after = plan.clone();
        let placed =
            drag::place_section(&mut after, &drag.carried, at, drag.level, drag.among(plan));
        let section = (placed == Ok(true))
            .then(|| after.within(after.position(drag.step)?).last().copied())
            .flatten();
        Some((at, drag.level, section))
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

    /// What letting go of the steps being carried would do, where they
    /// are over a place to land.
    pub(crate) fn carry_check(
        &self,
        plan: &Plan,
    ) -> Option<Result<lantern_engine::Carried, lantern_engine::CarryError>> {
        let drag = self.drag.as_ref().filter(|drag| drag.moving)?;
        let at = drag.landing?;
        if drag.is_section() {
            let cuts = drag::section_cuts(plan, &drag.carried, at, drag.level, drag.among(plan));
            return (!cuts.is_empty()).then_some(Err(lantern_engine::CarryError::Crosses(cuts)));
        }
        Some(plan.would_carry(
            &drag.carried,
            self.carry_place(plan, drag, at),
            self.carry_how(),
        ))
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

    /// Points a moving drag at the row half under the pointer, at the
    /// level that row asks for. Over the gap (no row) it keeps aiming
    /// where it was, so the gap stays put; under every row, in the room
    /// the list has left, it aims at the plan's end.
    pub(crate) fn aim(&mut self) {
        let Some(held) = self.drag.as_ref().filter(|drag| drag.moving) else {
            return;
        };
        let plan = self.engine.0.plan();
        let over = self
            .hovered
            .and_then(|(over, half)| held.landing(&plan, over, half));
        // No row to come onto there: where the pointer is says it.
        let under_all = over.is_none()
            && self.drop_target(held.at, &plan, None) == Some(drag::DropTarget::EndOfPlan);
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        if let Some((landing, level)) = over {
            drag.landing = Some(landing);
            drag.point_into(level);
        } else if under_all {
            drag.landing = Some(drag.rest(&plan).len());
            drag.point_into(None);
        }
        drag.aim_level(&plan);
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
