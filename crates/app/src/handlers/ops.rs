//! The keyboard's operations ([`Op`]): a key, a button or a script press,
//! done as the mode in force lets it.

use iced::Task;
use iced::widget::{operation, scrollable};
use lantern_engine::{Action, Plan, PlanCommand, StepId};

use crate::dashboard::SEARCH_BOX;
use crate::handlers::PlanEditMsg;
use crate::handlers::search::live_search;
use crate::keys::Op;
use crate::library::search::Live;
use crate::library::shelf;
use crate::mode::ShowMsg;
use crate::plan::files::Switch;
use crate::plan::{edit, files, pane};
use crate::press::NextPress;
use crate::{App, Message, keys, log, mode, settings};

impl App {
    /// A key or button press. `only_if_empty`: it only counts while the
    /// search box is empty.
    ///
    /// The topmost of what is open owns the keyboard ([`InputScope`](crate::input::InputScope)): a
    /// press it doesn't admit does nothing, so nothing hidden behind the
    /// settings or a ring is changed by it. (A script's `press` goes
    /// straight to [`App::op`]: it drives the app, as a test does.)
    pub(crate) fn key(&mut self, op: Op, only_if_empty: bool) -> Task<Message> {
        if !self.input_scope().admits(op) {
            return Task::none();
        }
        if !only_if_empty || self.searching.search.query.is_empty() || self.searching.stepping {
            return self.op(op);
        }
        Task::none()
    }

    pub(crate) fn op(&mut self, op: Op) -> Task<Message> {
        // What a removal or an undo changes, the rows show moving: those
        // gone close up where they were, those back grow in.
        let before =
            matches!(op, Op::RemoveStep | Op::Undo | Op::Redo).then(|| self.engine.0.plan());
        let task = self.op_now(op);
        if let Some(before) = before {
            let after = self.engine.0.plan();
            self.rows_changed(&before, &after);
        }
        task
    }

    /// The clicker's next press (PgDn, Space, →): what
    /// [`next_press`](Self::next_press) says it does, as the Next button,
    /// the call to action and the preview say it.
    pub(crate) fn press_next(&mut self) -> Task<Message> {
        self.next_by(false)
    }

    /// The plan going on by itself, its step's time up or cut off at its
    /// time of day ([`go_on`](Self::go_on)): what the clicker's press does,
    /// except that a document whose pages the stage hasn't counted yet is
    /// the one page its step's time was given to. It goes on rather than
    /// turn to a page that may not be there (#471). When the step's own
    /// sound or video ends, the engine goes on the same way by itself
    /// ([`Engine::report`](lantern_engine::Engine::report)).
    pub(crate) fn go_on_by_itself(&mut self) -> Task<Message> {
        // In a rehearsal, as Space does.
        if self.service.rehearsal.is_some() {
            return self.rehearse_next();
        }
        // Where the mode refuses the clicker's Next, it refuses this too.
        if self.op_or_refuse(Op::Next).is_none() {
            return Task::none();
        }
        self.next_by(true)
    }

    /// Next, from the clicker or `by_itself`.
    fn next_by(&mut self, by_itself: bool) -> Task<Message> {
        let engine = self.engine.0.clone();
        match self.next_press_as(by_itself) {
            // A service cut short is picked up where it was: what was on
            // goes back on, at its slide, a video paused where it was.
            NextPress::PickUp => {
                engine.pick_up();
                self.searching.stepping = true;
                Task::batch([self.preload(), self.arrive()])
            }
            // From what a slide played, back to the slides: on to the one
            // after, or back to the one it was on.
            NextPress::BackToSlides { .. } => {
                self.update(Message::Show(ShowMsg::BackToSlides { next: true }))
            }
            // Back to exactly where the plan was left: the step, its
            // slide, a video paused where it was. Never on to the plan's
            // next step from a detour.
            NextPress::BackToPlan(_) => {
                engine.back_to_plan();
                self.searching.stepping = true;
                Task::batch([self.preload(), self.arrive()])
            }
            // With no plan, at the last slide of what is on: nothing
            // moves, and the arrows stay the stage's.
            NextPress::Nothing => {
                if self.stage.picture().is_some() {
                    self.searching.stepping = true;
                }
                Task::none()
            }
            // The black lifted, or the next slide of what is on, off the
            // plan as the operator works the stage. With no plan, the
            // arrows are the stage's even at the last slide.
            NextPress::Lift | NextPress::Frame { .. } if self.unplanned() => {
                if engine.next_frame() || self.stage.picture().is_some() {
                    self.searching.stepping = true;
                }
                Task::none()
            }
            // On a detour. Pressed faster than the dashboard heard of the
            // last slide, that was the detour's last: back to the plan.
            NextPress::Lift | NextPress::Frame { .. } if self.on_a_detour() => {
                if !engine.next_frame() {
                    engine.back_to_plan();
                }
                self.searching.stepping = true;
                Task::batch([self.preload(), self.arrive()])
            }
            // The plan's press: its slides, the black lifted, Begin, the
            // next step, and at its end what is on comes off.
            NextPress::Lift
            | NextPress::Frame { .. }
            | NextPress::Begin
            | NextPress::Step(_)
            | NextPress::End => {
                let moved = match by_itself {
                    true => engine.go_on_by_itself(),
                    false => engine.next(),
                };
                self.moved_on(moved)
            }
        }
    }

    /// After the plan was moved by a press: the step that was being
    /// looked at lets go if the plan went on, or began to as the step
    /// fades out, so the row on stage is the only one lit and Up next
    /// shows what follows. A step going on by itself leaves the selection
    /// alone: it may be mid-edit.
    fn moved_on(&mut self, moved: lantern_engine::Moved) -> Task<Message> {
        if matches!(
            moved,
            lantern_engine::Moved::Step(_) | lantern_engine::Moved::FadingOut(_)
        ) && self.selected.take().is_some()
            && self.searching.search.picked().is_none()
        {
            self.engine.0.clear_preview();
        }
        Task::batch([self.preload(), self.arrive()])
    }

    /// The rows that went from `before` to `after` close up where they
    /// were; those that came grow in.
    pub(crate) fn rows_changed(&mut self, before: &Plan, after: &Plan) {
        let kept = |plan: &Plan, id: StepId| plan.get(id).is_some();
        let gone: Vec<(usize, StepId)> = before
            .steps()
            .iter()
            .enumerate()
            .filter(|(_, step)| !step.is_section() && !kept(after, step.id))
            .map(|(at, step)| (at, step.id))
            .collect();
        if let Some((first, _)) = gone.first() {
            // Before the first row after them that is still there.
            let anchor = before.steps()[*first..]
                .iter()
                .find(|step| !step.is_section() && kept(after, step.id))
                .map(|step| step.id);
            let ids: Vec<StepId> = gone.iter().map(|(_, id)| *id).collect();
            self.motion.rows_gone(anchor, self.rows_tall(&ids));
        }
        let came: Vec<StepId> = after
            .steps()
            .iter()
            .filter(|step| !step.is_section() && !kept(before, step.id))
            .map(|step| step.id)
            .collect();
        if !came.is_empty() {
            self.motion.rows_came(came);
        }
    }

    /// `op` as the mode in force has it ([`op_in_mode`](Self::op_in_mode)),
    /// or `None` when the mode refuses it, saying why.
    fn op_or_refuse(&mut self, op: Op) -> Option<Op> {
        match self.op_in_mode(op) {
            Ok(op) => Some(op),
            Err(why) => {
                log(format!("mode: {why}"));
                self.refuse(why);
                None
            }
        }
    }

    pub(crate) fn op_now(&mut self, op: Op) -> Task<Message> {
        let engine = self.engine.0.clone();
        // In a rehearsal, Space moves it on as it would the service.
        if op == Op::Next && self.service.rehearsal.is_some() {
            return self.rehearse_next();
        }
        let Some(op) = self.op_or_refuse(op) else {
            return Task::none();
        };
        match op {
            // Behind the settings nothing of the switch is in sight.
            Op::Mode(_) if self.settings.is_some() => {}
            Op::Mode(to) => return self.set_mode(to),
            Op::Unlock => self.toggle_unlock(),
            Op::Stage => self.toggle_stage(),
            Op::Pane => return self.switch_pane(),
            // While a section is carried, → and ← take it a level in or
            // out, even with the keys in the library: a header carried
            // off is never let go over, so it was never pressed.
            Op::In | Op::Out if self.carrying_rows().is_some_and(|carry| carry.is_section()) => {
                let plan = engine.plan();
                let (reached, how) = (self.reached(&plan), self.carry_how());
                if let Some(carry) = self.carry.as_mut() {
                    carry.nudge(op == Op::In);
                    carry.aim_at(carry.target(), &plan, reached, how);
                }
            }
            // The library has the arrows: they walk its tree.
            Op::PickNext | Op::PickPrev | Op::PickFirst | Op::PickLast
                if !self.searching() && self.keys_in_library() =>
            {
                return self.shelf_move(go(op));
            }
            Op::In | Op::Out if !self.searching() && self.keys_in_library() => {
                return self.shelf_side(op == Op::In);
            }
            Op::Enter if !self.searching() && self.keys_in_library() && self.shelf_enter() => {}
            // In the plan, → opens a section and then steps into it; ←
            // closes it, and from a step goes up to its heading.
            Op::In | Op::Out => {
                let plan = engine.plan();
                let steps = plan.steps();
                let in_plan = !matches!(self.plan_files.plans.mode, files::Mode::Browsing(_));
                let at = self
                    .selected
                    .filter(|_| in_plan && !self.searching())
                    .and_then(|id| plan.position(id));
                let Some(at) = at else {
                    return Task::none();
                };
                let into = op == Op::In;
                let step = &steps[at];
                if step.is_section() {
                    let folded = self.shut(&self.timing(), step.id);
                    // Into it: its first row, a step or a section in it.
                    let inside = steps.get(at + 1).filter(|_| plan.group_end(at) > at + 1);
                    match (into, folded, inside) {
                        (true, true, _) | (false, false, _) => {
                            return self.update(Message::PlanEdit(PlanEditMsg::Fold(step.id)));
                        }
                        (true, false, Some(inside)) => {
                            return self.update(Message::PlanEdit(PlanEditMsg::Select(inside.id)));
                        }
                        _ => {}
                    }
                } else if !into && let Some(above) = plan.within(at).last() {
                    return self.update(Message::PlanEdit(PlanEditMsg::Select(*above)));
                }
            }
            // What the next press does is decided once, by what says it.
            Op::Next => return self.press_next(),
            // In a show with no plan there is no plan to step through:
            // Prev turns back the slides of what is on stage, and no more.
            Op::Prev if self.unplanned() && !self.left_for_program() => {
                if engine.prev_frame() {
                    self.searching.stepping = true;
                }
            }
            // Without a search, Enter takes what the arrows are on in the
            // plan pane: a saved plan.
            Op::Enter if self.plan_files.list_pick.is_some() && self.plans_listed().is_some() => {
                let Some(path) = self.plan_files.list_pick.take() else {
                    return Task::none();
                };
                let template = self.plans_listed().is_some_and(|entries| {
                    entries
                        .iter()
                        .find(|entry| entry.path == path)
                        .is_some_and(|entry| entry.summary.as_ref().is_ok_and(|s| s.template))
                });
                return self.switch_plan(if template {
                    Switch::FromTemplate(path)
                } else {
                    Switch::Open(path)
                });
            }
            Op::Enter => {
                if self.searching.search.completion(&engine).is_some() {
                    return self.op(Op::Complete);
                }
                if let Some(stream) = self.searching.search.start_on_enter(&engine) {
                    return live_search(stream);
                }
                // With nothing searched, Enter shows the selected plan step;
                // while searching, the result. A show with no plan has no
                // step to select: what it grew is history, not a plan.
                if self.searching.search.text().is_empty()
                    && !self.unplanned()
                    && self.cued().is_some()
                {
                    return self.op(Op::Take);
                }
                if self.searching.search.picked().is_none() {
                    if let Some(first) = self.searching.search.pick_nth(0) {
                        engine.preview(first);
                        // Where no plan someone made runs, or its step is
                        // a slot for searching, it goes on at once; else
                        // it is lined up, for a second Enter to show.
                        if self.service.mode != mode::Mode::Plan
                            && engine.on_enter() == lantern_engine::Enter::Show
                        {
                            return self.op(Op::Take);
                        }
                        return self.scroll_to_pick();
                    }
                    // Nothing found, or still searching: Enter has nothing
                    // to show, and must not show what was looked at before.
                    if self.searching.search.live != Live::Idle
                        || !self.searching.search.query.trim().is_empty()
                    {
                        return Task::none();
                    }
                }
                return self.op(Op::Take);
            }
            Op::Take => {
                // The selected plan step, if it's what's lined up: going to
                // it keeps the plan, the timer and PgDn in step.
                let preview = engine.stage().preview;
                let cued = self.cued().filter(|step| match (&step.action, &preview) {
                    (Action::Show { resource }, Some(scene)) => {
                        resource.shows_same(&scene.resource)
                    }
                    (_, Some(_)) => false,
                    (action, None) => !matches!(action, Action::Show { .. }),
                });
                if let Some(step) = cued {
                    self.selected = None;
                    self.searching.spent = !self.searching.search.query.is_empty();
                    if let Err(err) = engine.go_to(step.id) {
                        log(format!("dashboard: {err}"));
                    }
                    // The step was only lined up to look at: Next goes
                    // back to the plan's next step.
                    engine.clear_preview();
                    return Task::batch([self.preload(), self.arrive()]);
                }
                if engine.take() {
                    self.searching.search.unpick();
                    self.searching.stepping = true;
                    self.searching.spent = !self.searching.search.query.is_empty();
                }
            }
            // Results picked together go in together, in their order,
            // after the selected step.
            Op::AddToPlan if self.searching() && !self.searching.search.together().is_empty() => {
                let together: Vec<lantern_engine::Resource> = self
                    .searching
                    .search
                    .together()
                    .into_iter()
                    .map(|resource| (*resource).clone())
                    .collect();
                // One undo takes them all back.
                let ids = engine.add_resources(self.selected, &together);
                self.motion.rows_came(ids.clone());
                self.selected = ids.first().copied();
                self.plan_edit.picked = ids;
                self.searching.search.unpick();
                return self.preload();
            }
            Op::AddToPlan => {
                if let Some(resource) = self.to_add() {
                    let id = engine.add_resource(self.selected, &resource);
                    // Lined up as a click on its row would, so its slides
                    // are there to see: see `sync_preview`.
                    self.selected = Some(id);
                    // It travels from where it was found, or looked at, to
                    // its row.
                    let from = match self.searching() {
                        true => iced::Point::new(
                            self.windows.dashboard_size.width * 0.8,
                            self.windows.dashboard_size.height * 0.2,
                        ),
                        false => iced::Point::new(
                            self.windows.dashboard_size.width * 0.45,
                            self.windows.dashboard_size.height * 0.3,
                        ),
                    };
                    self.motion.flies(id, resource.title.clone(), from);
                    return self.preload();
                }
            }
            Op::Standby => {
                // While searching, the result picked or else the first;
                // otherwise what's lined up, such as the selected step's.
                let found = self
                    .searching
                    .search
                    .picked()
                    .cloned()
                    .or_else(|| self.searching.search.first())
                    .filter(|_| self.searching() && !self.searching.search.query.trim().is_empty());
                let resource =
                    found.or_else(|| engine.stage().preview.map(|scene| scene.resource.clone()));
                if let Some(resource) = resource {
                    let resource = (*resource).clone();
                    engine.edit_plan_as(lantern_engine::Edit::new("Put on standby"), |plan| {
                        plan.keep_ready(resource)
                    });
                    return self.preload();
                }
            }
            // From what a slide played, Prev goes back to the slide it was
            // on.
            Op::Prev if self.left_for_program() => {
                return self.update(Message::Show(ShowMsg::BackToSlides { next: false }));
            }
            // Off the plan, Prev goes back through what was shown on the
            // fly, and then back to exactly where the plan was left.
            Op::Prev if self.on_a_detour() => {
                if !engine.prev_frame() {
                    engine.back_to_plan();
                }
                self.searching.stepping = true;
                return Task::batch([self.preload(), self.arrive()]);
            }
            Op::Prev => {
                let moved = engine.prev();
                return self.moved_on(moved);
            }
            Op::PlayPause => {
                engine.toggle_playback();
            }
            Op::Blackout => {
                engine.toggle_blackout();
            }
            Op::Clear => engine.clear(),
            // Without a search the arrows are the plan pane's: the kinds
            // of step while Add step is open, the saved plans in the list,
            // the steps in a plan.
            // In a show of a plan, Home brings the spine back to now.
            Op::PickFirst if !self.searching() && self.plays_a_plan() && self.spine_shown() => {
                return self.back_to_now();
            }
            // In a show with no plan the arrows are the search's or the
            // list of plans': the rows it grew draw no pick to move.
            Op::PickNext | Op::PickPrev | Op::PickFirst | Op::PickLast
                if !self.searching() && self.unplanned() && self.plans_listed().is_none() => {}
            Op::PickNext | Op::PickPrev | Op::PickFirst | Op::PickLast if !self.searching() => {
                let go = go(op);
                let around = |at: Option<usize>, len: usize| go.from(at, len);
                // Home and End bring their end of the pane into sight.
                let ends = match go {
                    shelf::Go::First => {
                        operation::snap_to(pane::ROWS, scrollable::RelativeOffset::START)
                    }
                    shelf::Go::Last => {
                        operation::snap_to(pane::ROWS, scrollable::RelativeOffset::END)
                    }
                    _ => Task::none(),
                };
                if let Some(entries) = self.plans_listed() {
                    // As the list draws them: on the spine, the plan open first.
                    let order = self.plan_files.plans.listed(entries, self.unplanned());
                    let at = self
                        .plan_files
                        .list_pick
                        .as_ref()
                        .and_then(|pick| order.iter().position(|entry| &entry.path == pick));
                    self.plan_files.list_pick =
                        around(at, order.len()).map(|at| order[at].path.clone());
                } else {
                    // The steps in sight, then what's on standby under
                    // them. A folded section's steps are passed over.
                    let plan = engine.plan();
                    let current = engine.current_step().map(|step| step.id);
                    let mut hidden_to = 0;
                    let timing = self.timing();
                    let seen: Vec<StepId> = plan
                        .steps()
                        .iter()
                        .enumerate()
                        .filter(|(index, step)| {
                            let hidden = *index < hidden_to;
                            if step.is_section() {
                                if !hidden && self.shut(&timing, step.id) {
                                    hidden_to = plan.group_end(*index);
                                }
                                return !hidden;
                            }
                            !hidden || Some(step.id) == current || Some(step.id) == self.selected
                        })
                        .map(|(_, step)| step.id)
                        .collect();
                    let steps = seen.len();
                    let at = match self
                        .selected
                        .and_then(|id| seen.iter().position(|seen| *seen == id))
                    {
                        Some(at) => Some(at),
                        None => self.standby_lined_up().map(|at| steps + at),
                    };
                    match around(at, steps + plan.standby.len()) {
                        Some(at) if at < steps => {
                            return Task::batch([
                                self.update(Message::PlanEdit(PlanEditMsg::Select(seen[at]))),
                                ends,
                            ]);
                        }
                        Some(at) => {
                            return Task::batch([
                                self.line_up_standby(&plan.standby[at - steps].id),
                                ends,
                            ]);
                        }
                        None => {}
                    }
                }
            }
            Op::PickNext | Op::PickPrev => {
                if let Some(resource) = self.searching.search.step(op == Op::PickNext) {
                    engine.preview(resource);
                    return self.scroll_to_pick();
                }
            }
            // In a search Home and End are the box's own.
            Op::PickFirst | Op::PickLast => {}
            // Escape closes the topmost of what is open, and only that.
            Op::ClearSearch => return self.escape(),
            Op::Save if self.settings.is_some() => self.save_settings(),
            // A show with no plan keeps the plan it grew.
            Op::Save if self.unplanned() => return self.save_session(),
            // Closing with changes unsaved asks once: the first press says
            // so, the second discards them.
            Op::Settings
                if self
                    .settings
                    .as_ref()
                    .is_some_and(|draft| draft.is_dirty() && !draft.leaving) =>
            {
                keys::record(false);
                if let Some(draft) = &mut self.settings {
                    draft.leaving = true;
                    draft.notice = Some(Err(format!(
                        "Unsaved changes: {} again discards them.",
                        keys::label(Op::ClearSearch)
                    )));
                }
            }
            Op::Settings => {
                keys::record(false);
                self.plan_edit.starts_typed = None;
                self.plan_files.deleting_plan = false;
                self.settings = match self.settings {
                    Some(_) => None,
                    None => Some(self.settings_draft()),
                };
                if self.settings.is_none() {
                    return operation::focus(SEARCH_BOX);
                }
            }
            Op::DropBang => {
                let edit = self.searching.search.drop_bang(&engine);
                return self.searched(edit);
            }
            Op::Save => {
                // The tick says it's saved: only when it is.
                if self.plan_files.plans.save(&engine) {
                    self.motion.saved();
                }
            }
            Op::Search => {
                // In a show with no plan the search and the list of plans
                // take turns in one place on the spine: the list goes.
                if self.unplanned() && self.plans_listed().is_some() {
                    self.plan_files.plans.cancel();
                    self.plan_files.list_pick = None;
                }
                self.searching.open = true;
                self.end_inline_edit(true);
                return Task::batch([
                    operation::focus(SEARCH_BOX),
                    operation::move_cursor_to_end(SEARCH_BOX),
                ]);
            }
            Op::Rename
                if self.searching()
                    || matches!(self.plan_files.plans.mode, files::Mode::Browsing(_)) => {}
            Op::Rename => match self.selected {
                Some(step) => {
                    // A step's name or a section's is typed in its row:
                    // a ring open over the plan would be in the way.
                    self.rail.ring = None;
                    return self.update(Message::PlanEdit(PlanEditMsg::EditStep(Some((
                        step,
                        edit::Part::Name,
                    )))));
                }
                // With nothing selected, the plan's own name.
                None if self.service.mode == mode::Mode::Plan => return self.name_plan(),
                None => {}
            },
            // A copy of what is selected, right after it: the steps picked
            // together, or the selected step or section; and selected.
            Op::Duplicate if !self.searching() => {
                let ids: Vec<StepId> = match self.plan_edit.picked.len() > 1 {
                    true => self.plan_edit.picked.clone(),
                    false => self.selected.into_iter().collect(),
                };
                if ids.is_empty() {
                    return Task::none();
                }
                let copies = engine
                    .apply_command(PlanCommand::DuplicateSteps { ids })
                    .map(|delta| delta.created)
                    .unwrap_or_default();
                if let Some(first) = copies.first() {
                    self.motion.changed(*first);
                    self.selected = Some(*first);
                    self.plan_edit.picked = match copies.len() > 1 {
                        true => copies,
                        false => Vec::new(),
                    };
                }
                return self.preload();
            }
            Op::Duplicate => {}
            // Delete takes away what is selected, whatever it is: the loop
            // or drawn order whose line was pressed (its steps stay); the
            // steps picked together; the selected step; a section (its
            // steps stay, and with Shift they go too). One undo brings it
            // all back.
            Op::RemoveStep if !self.searching() => {
                if let Some(line) = self.rail.line_picked.take() {
                    // A section's join is on the same span, and stays.
                    engine.edit_plan_as(lantern_engine::Edit::new("Remove line"), |plan| {
                        plan.unloop(line);
                        plan.unshuffle(line);
                    });
                    self.plan_edit.picked.clear();
                    return self.preload();
                }
                let ids: Vec<StepId> = match self.plan_edit.picked.len() > 1 {
                    true => self.plan_edit.picked.clone(),
                    false => self.selected.into_iter().collect(),
                };
                if !ids.is_empty() {
                    let whole = self.mods.shift();
                    let named = engine.read_plan(|plan| match ids.as_slice() {
                        [one] => plan.get(*one).map(crate::handlers::plan_edit::removed_name),
                        many => Some(format!("{} steps", many.len())),
                    });
                    let edit = lantern_engine::Edit::new(match ids.len() {
                        1 => "Remove step".to_string(),
                        n => format!("Remove {n} steps"),
                    });
                    let edits = engine.plan_edits();
                    engine.edit_plan_as(edit, |plan| {
                        for id in &ids {
                            let section = plan.get(*id).is_some_and(|step| step.is_section());
                            match (section, whole) {
                                (true, false) => {
                                    plan.unbracket(*id);
                                }
                                (true, true) => {
                                    let rows: Vec<StepId> = plan
                                        .position(*id)
                                        .map(|at| {
                                            plan.steps()[at..plan.group_end(at)]
                                                .iter()
                                                .map(|step| step.id)
                                                .collect()
                                        })
                                        .unwrap_or_default();
                                    for row in rows.into_iter().rev() {
                                        plan.remove(row);
                                    }
                                }
                                (false, _) => {
                                    plan.remove(*id);
                                }
                            }
                        }
                    });
                    if engine.plan_edits() != edits
                        && let Some(named) = named
                    {
                        self.removed(named);
                    }
                    self.selected = None;
                    self.plan_edit.picked.clear();
                    self.close_note();
                    return self.preload();
                }
                // With no step selected, what's lined up from standby.
                if let Some(at) = self.standby_lined_up().filter(|_| !self.searching()) {
                    let id = engine.edit_plan(|plan| plan.standby[at].id.clone());
                    return self.update(Message::PlanEdit(PlanEditMsg::Unstandby(id)));
                }
            }
            // With no edit to take back, a plan just deleted comes back.
            Op::RemoveStep => {}
            // What was on before the last take goes back on, held as it
            // was: the plan's edits have their own undo, while unlocked.
            Op::Undo if self.undoes_takes() => {
                match engine.undo_take() {
                    Some(what) => log(format!("dashboard: put back {what}")),
                    None => self.refuse("nothing to put back"),
                }
                self.searching.stepping = true;
                return Task::batch([self.preload(), self.arrive()]);
            }
            Op::Undo
                if engine.undo_label().is_none() && self.plan_files.plans.undelete(&engine) =>
            {
                return self.switched(true);
            }
            Op::Undo | Op::Redo => {
                if self.step_history(op == Op::Redo) {
                    return self.preload();
                }
            }
            Op::Open => {
                // The panel is for the plan, not the list: it is put
                // away, so it isn't back when the list is closed.
                self.side_panel.close_plan_settings();
                self.plan_files.list_pick = None;
                self.plan_files.plans.browse();
                // In a show with no plan the list takes the search's
                // place on the spine, and the arrows and Enter with it.
                if self.unplanned() {
                    self.searching.open = false;
                }
            }
            // In the list of plans it's a new plan; in a plan, a new step.
            Op::New if matches!(self.plan_files.plans.mode, files::Mode::Browsing(_)) => {
                return self.switch_plan(Switch::New);
            }
            Op::New => {
                return self.update(Message::PlanEdit(PlanEditMsg::AddStep(
                    edit::NewStep::Section,
                )));
            }
            Op::MoveUp | Op::MoveDown => {
                if let Some(step) = self.selected {
                    let by = if op == Op::MoveUp { -1 } else { 1 };
                    return self.update(Message::PlanEdit(PlanEditMsg::Move(step, by)));
                }
            }
            Op::NestIn | Op::NestOut => {
                if let Some(step) = self.selected {
                    return self
                        .update(Message::PlanEdit(PlanEditMsg::Nest(step, op == Op::NestIn)));
                }
            }
            Op::Complete if self.settings.is_some() => {
                return self.update(Message::Settings(settings::Edit::ChooseFirst));
            }
            Op::Complete => {
                if let Some(text) = self.searching.search.completion(&engine) {
                    return self.complete(text);
                }
            }
        }
        Task::none()
    }

    /// Escape with nothing open over the dashboard: lets go of the list
    /// of plans and of what the search holds.
    pub(crate) fn clear_search(&mut self) -> Task<Message> {
        let engine = self.engine.0.clone();
        // With nothing else to let go of, Esc leaves the list of plans
        // for the plan that's open, or in a show with no plan for the
        // search.
        let idle = self.plan_files.importing.is_none() && !self.searching();
        if idle
            && matches!(self.plan_files.plans.mode, files::Mode::Browsing(_))
            && (self.unplanned() || self.plan_files.plans.has_plan(&engine.plan()))
        {
            self.plan_files.plans.cancel();
        }
        // Esc empties the search and keeps its bang, for the next search
        // of the same source; on an empty box it closes the search, and
        // the bang goes with it.
        let closing = !self.searching.open || self.searching.search.query.is_empty();
        if closing {
            self.searching.open = false;
        }
        self.plan_files.list_pick = None;
        self.plan_files.importing = None;
        if closing {
            self.searching.search.clear(&engine);
        } else {
            self.searching.search.empty(&engine);
        }
        operation::focus(SEARCH_BOX)
    }
}

/// Where an arrow, Home or End takes a list's selection.
pub(crate) fn go(op: Op) -> shelf::Go {
    match op {
        Op::PickPrev => shelf::Go::Prev,
        Op::PickFirst => shelf::Go::First,
        Op::PickLast => shelf::Go::Last,
        _ => shelf::Go::Next,
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use iced::window;

    use crate::handlers::tests::app;
    use crate::keys::Op;
    use crate::mode::Mode;
    use crate::{App, Message};

    fn press(app: &mut App) {
        let _ = app.update(Message::Key {
            op: Op::Stage,
            only_if_empty: false,
        });
    }

    /// An app in `mode` whose stage window was opened by hand.
    fn opened(mode: Mode) -> (tempfile::TempDir, App) {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        app.service.mode = mode;
        app.windows.stage_mode = mode;
        app.windows.stage = Some(window::Id::unique());
        app.windows.stage_wish = Some(true);
        (home, app)
    }

    #[test]
    fn in_a_show_the_stage_closes_only_on_the_second_press() {
        let (_home, mut app) = opened(Mode::Show);
        press(&mut app);
        assert!(app.windows.stage.is_some(), "the first press arms");
        assert!(
            app.service.closing_stage.is_armed(Instant::now()),
            "it says so"
        );
        press(&mut app);
        assert!(app.windows.stage.is_none(), "the second closes");
        assert!(!app.windows.stage_lost, "closed by hand, no alarm");
        assert!(
            !app.service.closing_stage.is_armed(Instant::now()),
            "disarmed"
        );
    }

    #[test]
    fn while_planning_the_stage_closes_on_one_press() {
        let (_home, mut app) = opened(Mode::Plan);
        press(&mut app);
        assert!(app.windows.stage.is_none());
    }

    #[test]
    fn the_stage_opens_on_one_press_in_every_mode() {
        for mode in Mode::ALL {
            let (_home, mut app) = opened(mode);
            app.windows.stage = None;
            app.windows.stage_wish = Some(false);
            press(&mut app);
            assert!(app.windows.stage.is_some(), "{mode:?}");
        }
    }

    #[test]
    fn a_first_press_to_close_the_stage_is_forgotten_after_a_while() {
        let (_home, mut app) = opened(Mode::Show);
        let long_ago = Instant::now().checked_sub(Duration::from_secs(5)).unwrap();
        app.service.closing_stage.arm(long_ago);
        press(&mut app);
        assert!(app.windows.stage.is_some(), "a late second press only arms");
        assert!(app.service.closing_stage.is_armed(Instant::now()));

        app.service.closing_stage.arm(long_ago);
        let _ = app.update(Message::Pointer(crate::handlers::PointerMsg::Button(
            None, false,
        )));
        assert!(
            !app.service.closing_stage.is_armed(Instant::now()),
            "the strip stops asking for the second press"
        );
    }

    #[test]
    fn opening_your_plans_puts_this_plan_away_for_good() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let _ = app.plan_edit(crate::plan::settings_panel::PlanEdit::Toggle);
        assert!(app.plan_panel_open());

        let open = |app: &mut App| {
            let _ = app.update(Message::Key {
                op: Op::Open,
                only_if_empty: false,
            });
        };
        open(&mut app);
        assert!(!app.plan_panel_open(), "the list covers the plan");
        assert!(
            !app.side_panel.plan_settings(),
            "and the panel is closed, not hidden"
        );

        open(&mut app);
        assert!(
            !app.plan_panel_open(),
            "closing the list doesn't bring This plan back"
        );
    }
}
