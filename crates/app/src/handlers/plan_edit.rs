//! Changes to the plan's steps: picking, adding, moving, nesting, naming
//! and timing them, and their notes.

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use iced::Task;
use iced::widget::{operation, scrollable};
use lantern_engine::{Action, Edit, Merge, Plan, PlanCommand, Query, ResourceId, Step, StepId};

use crate::dashboard::RESULTS;
use crate::plan::{edit, notes, pane};
use crate::ui::length;
use crate::{App, FadeEnd, Message, log, mode};

/// How the banner names a step taken off the plan: its name, quoted, or
/// what it is when it has none.
pub(crate) fn removed_name(step: &Step) -> String {
    match step.label.trim() {
        "" if step.is_section() => "a section".into(),
        "" => "a step".into(),
        label => format!("“{label}”"),
    }
}

/// A change to the plan's steps, their notes and times, made in the plan pane.
#[derive(Debug, Clone)]
pub(crate) enum PlanEditMsg {
    /// A plan step was picked: it becomes the selection, where new steps
    /// go, and is lined up in the preview.
    Select(StepId),
    /// The steps picked together become a section.
    BracketPicked,
    /// A note's mark was pressed: it opens.
    OpenNote(lantern_engine::NoteId),
    /// A note on these: the one there is, opened, or a new one.
    NoteFor(Vec<lantern_engine::NoteOn>),
    /// Written in the open note.
    NoteEdit(iced::widget::text_editor::Action),
    /// The open note is taken away.
    NoteGone(lantern_engine::NoteId),
    /// A section's time made longer or shorter by so many seconds.
    SectionGoal(StepId, i64),
    /// The plan's target made longer or shorter by so many seconds.
    PlanGoal(i64),
    /// How long a step fades in, or out, made longer or shorter by so
    /// many seconds.
    SetFade(StepId, FadeEnd, i64),
    /// Typed in a section's time of day to be over by.
    DoneBy(StepId, String),
    /// A section's header was pressed with Ctrl: it is added to what is
    /// picked, or dropped from it.
    Grab(StepId),
    /// The foot of a section was pressed: pulled, it ends the section
    /// somewhere else.
    PressFoot(StepId),
    /// The foot of the line of a sound that keeps going was pressed, the
    /// step that set it named: pulled, it stops somewhere else.
    PressSoundEnd(StepId),
    /// The head of a section was pressed: pulled, it starts the section
    /// somewhere else.
    PressHead(StepId),
    /// A box pulled over the plan picked these steps; none, for a press
    /// where there is nothing, which lets go of whatever was picked.
    Marquee(Vec<StepId>),
    Remove(StepId),
    /// Takes this off the plan's standby shelf.
    Unstandby(ResourceId),
    /// Adds a section, live slot, black screen or note after the selection.
    AddStep(edit::NewStep),
    /// "Set a time" on a section: select it and focus its time field.
    /// Edits a part of a step in its row, or with `None` is done editing.
    EditStep(Option<(StepId, edit::Part)>),
    /// What a live slot searches when the service reaches it ("!yt", "!b").
    SlotSearch(StepId, String),
    /// A step's or section's new name.
    Rename(StepId, String),
    /// Open a deck's or a PDF's step into a section of its pages, one
    /// step each.
    OpenPages(StepId),
    /// The plan's target time is to be typed.
    EditTarget,
    /// How long the whole service is meant to take, as typed.
    PlanTarget(String),
    /// The target is typed.
    TargetDone,
    /// Gives a step a sound to play with it, or takes it away.
    StepSound(StepId, Option<Arc<lantern_engine::Resource>>),
    /// The slide a step's sound starts from, as typed: counted from 1.
    SoundFrom(StepId, String),
    /// The plan's start time is to be typed.
    EditStarts,
    /// When the open plan's service starts, as typed.
    PlanStarts(String),
    /// The start time is typed.
    StartsDone,
    /// What was typed in a step's length or a section's budget.
    Length(StepId, String),
    /// Moves a step up (-1) or down (1).
    Move(StepId, isize),
    /// Puts what is picked in a step's place.
    ReplaceStep(StepId),
    /// A line inside a step was clicked: go to the slide it is on. In a
    /// run, on the projector; while planning, in the preview.
    StepSlide(StepId, usize),
    /// Folds a section of the plan away, or opens it again.
    Fold(StepId),
    /// The section goes into the one before it (`true`), or out a level.
    Nest(StepId, bool),
}

impl App {
    pub(crate) fn handle_plan_edit(&mut self, message: PlanEditMsg) -> Task<Message> {
        match message {
            PlanEditMsg::ReplaceStep(id) => {
                let Some((step, pick)) = self.replaceable_at(id) else {
                    return Task::none();
                };
                self.engine
                    .0
                    .edit_plan_as(Edit::new("Replace step"), |plan| {
                        let Some(step) = plan.get_mut(id) else {
                            return;
                        };
                        // Picked by hand now, whatever put the step there.
                        step.filled = false;
                        // A step named after what it showed is named after
                        // what it shows now; a name the operator gave stays.
                        let named_after = matches!(
                            &step.action,
                            Action::Show { resource } if resource.title == step.label
                        );
                        if named_after || step.label.is_empty() {
                            step.label.clone_from(&pick.title);
                        }
                        // The sound that played with it stays with the step;
                        // a length set for the old content doesn't fit the new.
                        step.estimate = None;
                        step.action = Action::Show {
                            resource: (*pick).clone(),
                        };
                    });
                log(format!("plan: {} replaced with {}", step.label, pick.title));
                self.searching.search.unpick();
                self.shelf.pick = None;
                self.engine.0.preview(pick);
                return self.preload();
            }
            PlanEditMsg::StepSlide(id, slide) => {
                let Some(step) = self.engine.0.plan().get(id).cloned() else {
                    return Task::none();
                };
                let Action::Show { resource } = &step.action else {
                    return Task::none();
                };
                let on_stage = self
                    .stage
                    .picture()
                    .is_some_and(|scene| scene.resource.id == resource.id)
                    && self.engine.0.current_step().is_some_and(|at| at.id == id);
                match self.service.mode {
                    // The step is on the projector: its slide goes on.
                    mode::Mode::Run if on_stage => {
                        self.engine.0.goto_frame(slide);
                        self.searching.stepping = true;
                    }
                    // Looked at, at that slide, on this screen.
                    _ => {
                        self.selected = Some(id);
                        self.shelf.pick = None;
                        self.searching.search.unpick();
                        self.engine.0.preview_at(Arc::new(resource.clone()), slide);
                    }
                }
                return self.preload();
            }
            PlanEditMsg::Fold(section) => {
                // One over folds by itself; pressed, it stays open.
                let over = self.over(&self.timing(), section);
                let marked = match over {
                    true => &mut self.service.opened,
                    false => &mut self.plan_edit.folded,
                };
                let added = marked.insert(section);
                if !added {
                    marked.remove(&section);
                }
                let closed = added != over;
                // Its rows close up under its header, or grow out of it.
                let plan = self.engine.0.plan();
                if let Some(at) = plan.position(section) {
                    let end = plan.group_end(at);
                    let held: Vec<StepId> = plan.steps()[at + 1..end]
                        .iter()
                        .map(|step| step.id)
                        .collect();
                    match closed {
                        true if !held.is_empty() => {
                            let after = plan.steps().get(end).map(|step| step.id);
                            let tall = self.rows_tall(&held);
                            self.motion.rows_gone(after, tall);
                        }
                        true => {}
                        false => self.motion.rows_came(
                            held.into_iter()
                                .filter(|id| plan.get(*id).is_some_and(|step| !step.is_section()))
                                .collect(),
                        ),
                    }
                }
            }
            PlanEditMsg::PressHead(section) => {
                self.carry.take_if(|carry| carry.is_rows());
                // The pull is one edit, from press to release.
                self.engine.0.seal_edit();
                // Each section keeps the colour it has as the head moves:
                // the plan it is pulled from has them all said.
                let mut was = self.engine.0.plan();
                was.keep_section_colors();
                self.plan_edit.head = Some((section, was, false));
            }
            PlanEditMsg::PressFoot(section) => {
                self.carry.take_if(|carry| carry.is_rows());
                self.plan_edit.foot = Some((section, None));
            }
            PlanEditMsg::PressSoundEnd(owner) => {
                self.carry.take_if(|carry| carry.is_rows());
                let until = self
                    .engine
                    .0
                    .plan()
                    .get(owner)
                    .and_then(|step| step.sound.as_ref()?.until);
                self.plan_edit.sound_end = Some((owner, until));
            }
            PlanEditMsg::OpenNote(id) => {
                self.close_note();
                let text = self
                    .engine
                    .0
                    .plan()
                    .note(id)
                    .map(|note| note.text.clone())
                    .unwrap_or_default();
                self.plan_edit.note_text = iced::widget::text_editor::Content::with_text(&text);
                self.plan_edit.note_open = Some(id);
                self.rail.ring = None;
                return iced::widget::operation::focus(notes::NOTE_FIELD);
            }
            PlanEditMsg::NoteFor(on) => {
                let plan = self.engine.0.plan();
                // The one note there is on just this, opened.
                if let [one] = on.as_slice()
                    && let Some(note) = plan.notes_on(*one).first()
                {
                    return self.update(Message::PlanEdit(PlanEditMsg::OpenNote(note.id)));
                }
                self.close_note();
                // Made and written in, it is one edit: what it says is
                // undone with it.
                let made = self
                    .engine
                    .0
                    .edit_plan_as(Edit::new("Add note"), |plan| plan.add_note(&on, ""));
                self.plan_edit.picked.clear();
                if let Some(id) = made {
                    let opened = self.update(Message::PlanEdit(PlanEditMsg::OpenNote(id)));
                    self.engine.0.continue_edit(Merge::Note(id));
                    return opened;
                }
            }
            PlanEditMsg::NoteEdit(action) => {
                let Some(id) = self.plan_edit.note_open else {
                    return Task::none();
                };
                let edits = action.is_edit();
                self.plan_edit.note_text.perform(action);
                if edits {
                    let words = self.plan_edit.note_text.text();
                    let text = words.trim_end_matches('\n').to_string();
                    let _ = self
                        .engine
                        .0
                        .apply_command(PlanCommand::SetNoteText { id, text });
                }
            }
            PlanEditMsg::PlanGoal(by) => {
                let target = length::stepped(self.engine.0.read_plan(|plan| plan.target), by);
                let _ = self
                    .engine
                    .0
                    .apply_command(PlanCommand::SetTarget { target });
            }
            PlanEditMsg::SectionGoal(id, by) => {
                // One undo for a run of presses on the same section.
                let edit = Edit::new("Set section time").merging(Merge::Step(id));
                self.engine.0.edit_plan_as(edit, |plan| {
                    if let Some(Step {
                        action: Action::Section { budget, .. },
                        ..
                    }) = plan.get_mut(id)
                    {
                        *budget = length::stepped(*budget, by);
                    }
                });
            }
            PlanEditMsg::SetFade(id, end, by) => {
                // One undo for a run of presses on the same step.
                let edit = Edit::new("Set fade").merging(Merge::Step(id));
                self.engine.0.edit_plan_as(edit, |plan| {
                    if let Some(step) = plan.get_mut(id) {
                        let fade = match end {
                            FadeEnd::In => &mut step.fade.fade_in,
                            FadeEnd::Out => &mut step.fade.fade_out,
                        };
                        let now = fade.map_or(0, lantern_engine::FadeTime::secs);
                        *fade = lantern_engine::FadeTime::from_secs(now.saturating_add_signed(by));
                    }
                });
            }
            // Only what could still become a time of day is taken.
            PlanEditMsg::DoneBy(_, typed)
                if !typed.trim().chars().all(|c| c.is_ascii_digit() || c == ':')
                    || typed.matches(':').count() > 1 => {}
            PlanEditMsg::DoneBy(id, typed) => {
                let to = match typed.trim() {
                    "" => Some(None),
                    text => lantern_engine::TimeOfDay::parse(text).map(Some),
                };
                if let Some(to) = to {
                    let edit = Edit::new("Set end time").merging(Merge::Step(id));
                    self.engine.0.edit_plan_as(edit, |plan| {
                        if let Some(Step {
                            action: Action::Section { done_by, .. },
                            ..
                        }) = plan.get_mut(id)
                        {
                            *done_by = to;
                        }
                    });
                }
                self.plan_edit.done_typed = Some((id, typed));
            }
            PlanEditMsg::NoteGone(id) => {
                // Taken away by hand, it is an edit of its own.
                self.engine.0.seal_edit();
                let _ = self.engine.0.apply_command(PlanCommand::RemoveNote { id });
                self.plan_edit.note_open = None;
            }
            // With Ctrl, a section is added to what is picked, or dropped.
            PlanEditMsg::Grab(section) => {
                if self.plan_edit.picked.is_empty()
                    && let Some(first) = self.selected
                {
                    self.plan_edit.picked.push(first);
                }
                match self.plan_edit.picked.iter().position(|id| *id == section) {
                    Some(at) => {
                        self.plan_edit.picked.remove(at);
                    }
                    None => self.plan_edit.picked.push(section),
                }
                self.selected = self.plan_edit.picked.first().copied();
            }
            PlanEditMsg::Marquee(steps) => {
                // A press on nothing closes what is open: the note and
                // the fill.
                if steps.is_empty() {
                    self.close_note();
                    self.side_panel.close_fill();
                }
                self.rail.line_picked = None;
                self.plan_edit.editing = None;
                self.selected = steps.first().copied();
                self.plan_edit.picked = match steps.len() {
                    0 | 1 => Vec::new(),
                    _ => steps,
                };
            }
            PlanEditMsg::BracketPicked => {
                let plan = self.engine.0.plan();
                let mut picked: Vec<usize> = self
                    .plan_edit
                    .picked
                    .iter()
                    .filter_map(|id| plan.position(*id))
                    .collect();
                picked.sort_unstable();
                let (Some(first), Some(last)) = (picked.first(), picked.last()) else {
                    return Task::none();
                };
                // A picked section is taken in whole: to the last of what
                // is in it.
                let last = (*last..plan.group_end(*last)).last().unwrap_or(*last);
                let (first, last) = (plan.steps()[*first].id, plan.steps()[last].id);
                match self.engine.0.bracket_over(first, last, "New section") {
                    Ok(section) => {
                        self.plan_edit.picked.clear();
                        self.motion.changed(section);
                        // Its name is asked for at once.
                        let named = self.update(Message::PlanEdit(PlanEditMsg::Select(section)));
                        return Task::batch([
                            named,
                            self.update(Message::PlanEdit(PlanEditMsg::EditStep(Some((
                                section,
                                edit::Part::Name,
                            ))))),
                        ]);
                    }
                    Err(why) => self.refuse(match why {
                        lantern_engine::BracketError::HalfOver(_) => {
                            "It would take in a part of another section"
                        }
                        lantern_engine::BracketError::TooDeep => "Sections go no deeper than that",
                        lantern_engine::BracketError::Cuts(_) => {
                            "It would cut a drawn order in two"
                        }
                        _ => "No section can be made there",
                    }),
                }
            }
            // Ctrl on a section's header picks the section, as on its line.
            PlanEditMsg::Select(step)
                if self.mods.control()
                    && self.service.mode == mode::Mode::Plan
                    && self.can_edit()
                    && self.engine.0.plan().get(step).is_some_and(Step::is_section) =>
            {
                return self.update(Message::PlanEdit(PlanEditMsg::Grab(step)));
            }
            PlanEditMsg::Select(step) => {
                self.rail.line_picked = None;
                // Ctrl adds a step to those picked, or drops it; Shift takes
                // all from the selected step to this one; a plain click
                // picks this one alone.
                let plan = self.engine.0.plan();
                let plain = |id: StepId| plan.get(id).is_some_and(|step| !step.is_section());
                let together =
                    self.service.mode == mode::Mode::Plan && self.can_edit() && plain(step);
                match (together, self.mods.control(), self.mods.shift()) {
                    (true, true, _) => {
                        if self.plan_edit.picked.is_empty()
                            && let Some(first) = self.selected.filter(|id| plain(*id))
                        {
                            self.plan_edit.picked.push(first);
                        }
                        match self.plan_edit.picked.iter().position(|id| *id == step) {
                            Some(at) => {
                                self.plan_edit.picked.remove(at);
                            }
                            None => self.plan_edit.picked.push(step),
                        }
                    }
                    (true, false, true) => {
                        let from = self.selected.and_then(|id| plan.position(id));
                        let to = plan.position(step);
                        if let (Some(from), Some(to)) = (from, to) {
                            self.plan_edit.picked = plan.steps()[from.min(to)..=from.max(to)]
                                .iter()
                                .filter(|step| !step.is_section())
                                .map(|step| step.id)
                                .collect();
                        }
                    }
                    _ => self.plan_edit.picked.clear(),
                }
                if self.plan_edit.editing.is_some_and(|(id, _)| id != step) {
                    self.plan_edit.editing = None;
                }
                if self
                    .plan_edit
                    .from_typed
                    .as_ref()
                    .is_some_and(|(id, _)| *id != step)
                {
                    self.plan_edit.from_typed = None;
                }
                self.selected = Some(step);
                self.shelf.pick = None;
                self.shelf.folder = None;
                self.shelf.in_library = false;
                if let Some(Action::Show { resource }) = self.cued().map(|s| s.action) {
                    self.searching.search.unpick();
                    self.engine.0.preview(Arc::new(resource));
                } else {
                    self.engine.0.clear_preview();
                }
                return self.preload();
            }
            PlanEditMsg::Unstandby(id) => {
                self.engine
                    .0
                    .edit_plan_as(Edit::new("Take off standby"), |plan| {
                        plan.standby.retain(|resource| resource.id != id)
                    });
                // It was the one lined up: nothing is now.
                let preview = self.engine.0.stage().preview;
                if self.selected.is_none() && preview.is_some_and(|scene| scene.resource.id == id) {
                    self.engine.0.clear_preview();
                }
                return self.preload();
            }
            PlanEditMsg::Remove(step) => {
                if self.selected == Some(step) {
                    self.selected = None;
                }
                self.plan_edit.editing = None;
                let label = self
                    .engine
                    .0
                    .read_plan(|plan| plan.get(step).map(removed_name));
                if self
                    .engine
                    .0
                    .apply_command(PlanCommand::RemoveSteps { ids: vec![step] })
                    .is_ok()
                {
                    self.removed(label.unwrap_or_default());
                }
                return self.preload();
            }
            PlanEditMsg::AddStep(new) => {
                let (label, action) = new.step();
                let id = self.engine.0.add(self.selected, label, action);
                // A new step opens on its name, a new section too: all of
                // it picked, so what is typed next is its name.
                return self.update(Message::PlanEdit(PlanEditMsg::EditStep(Some((
                    id,
                    edit::Part::Name,
                )))));
            }
            PlanEditMsg::EditStep(None) => self.plan_edit.editing = None,
            PlanEditMsg::EditStep(Some((id, part))) => {
                if self.selected != Some(id) {
                    self.selected = Some(id);
                    self.engine.0.clear_preview();
                }
                self.plan_edit.editing = Some((id, part));
                // It is typed where it is read, in its row: the sections
                // it is folded away in open, so the field is there to take
                // the typing. Focusing a field that is not there leaves
                // nothing focused.
                let plan = self.engine.0.plan();
                for holder in plan
                    .position(id)
                    .map_or_else(Vec::new, |at| plan.within(at))
                {
                    self.plan_edit.folded.remove(&holder);
                }
                // The time of day starts from what it is.
                if part == edit::Part::DoneBy {
                    let now = self
                        .engine
                        .0
                        .plan()
                        .get(id)
                        .and_then(Step::done_by)
                        .map(|time| time.to_string())
                        .unwrap_or_default();
                    self.plan_edit.done_typed = Some((id, now));
                }
                let field = edit::part_id(id, part);
                return Task::batch([
                    operation::focus(field.clone()),
                    operation::select_all(field),
                ]);
            }
            PlanEditMsg::SlotSearch(id, text) => {
                let edit = Edit::new("Set search").merging(Merge::Step(id));
                self.engine.0.edit_plan_as(edit, |plan| {
                    if let Some(Step {
                        action: Action::Live { hint, .. },
                        ..
                    }) = plan.get_mut(id)
                    {
                        *hint = Some(text).filter(|t| !t.trim().is_empty()).map(Query::new);
                    }
                })
            }
            PlanEditMsg::EditStarts => {
                let starts = self.engine.0.plan().starts;
                self.plan_edit.starts_typed =
                    Some(starts.map(|starts| starts.to_string()).unwrap_or_default());
                return operation::focus(pane::STARTS_BOX);
            }
            PlanEditMsg::StartsDone => self.plan_edit.starts_typed = None,
            PlanEditMsg::PlanStarts(text) => {
                // Only what a time is made of; kept as typed until it
                // reads as one. Emptied, the plan has no start time.
                if length::typeable(&text) {
                    let starts = lantern_engine::TimeOfDay::parse(&text);
                    if starts.is_some() || text.trim().is_empty() {
                        let _ = self
                            .engine
                            .0
                            .apply_command(PlanCommand::SetStarts { starts });
                    }
                    self.plan_edit.starts_typed = Some(text);
                }
            }
            PlanEditMsg::Rename(id, label) => {
                let _ = self
                    .engine
                    .0
                    .apply_command(PlanCommand::RenameStep { id, label });
            }
            PlanEditMsg::StepSound(id, sound) => {
                let sound = sound
                    .map(|resource| Box::new(lantern_engine::StepSound::new((*resource).clone())));
                if self
                    .engine
                    .0
                    .apply_command(PlanCommand::SetStepSound { id, sound })
                    .is_ok()
                {
                    self.plan_edit.from_typed = None;
                }
            }
            PlanEditMsg::SoundFrom(id, typed) => {
                // A slide's number: digits, a few. Anything else isn't
                // typed. Empty stands for the first slide while it lasts.
                let typed = typed.trim().to_string();
                if typed.len() > 3 || !typed.bytes().all(|b| b.is_ascii_digit()) {
                    return Task::none();
                }
                let from = typed.parse::<usize>().unwrap_or(1).max(1);
                let edit = Edit::new("Set sound start").merging(Merge::Step(id));
                self.engine.0.edit_plan_as(edit, |plan| {
                    if let Some(sound) = plan.get_mut(id).and_then(|s| s.sound.as_mut()) {
                        sound.from = from - 1;
                    }
                });
                self.plan_edit.from_typed = Some((id, typed));
            }
            PlanEditMsg::OpenPages(step) => return self.open_pages(step),
            PlanEditMsg::EditTarget => {
                let target = self.engine.0.plan().target;
                self.plan_edit.target_typed = Some(target.map(length::typed).unwrap_or_default());
                return operation::focus(pane::TARGET_BOX);
            }
            PlanEditMsg::PlanTarget(text) => {
                // Kept as typed until it reads as a length. Emptied, the
                // plan has no target.
                if length::typeable(&text) {
                    if let Some(target) = length::parse(&text) {
                        let _ = self
                            .engine
                            .0
                            .apply_command(PlanCommand::SetTarget { target });
                    }
                    self.plan_edit.target_typed = Some(text);
                }
            }
            PlanEditMsg::TargetDone => self.plan_edit.target_typed = None,
            // A length field takes only what a length is made of.
            PlanEditMsg::Length(_, typed) if !length::typeable(typed.trim()) => {}
            PlanEditMsg::Length(id, typed) => {
                if let Some(value) = length::parse(&typed) {
                    let edit = Edit::new("Set length").merging(Merge::Step(id));
                    self.engine
                        .0
                        .edit_plan_as(edit, |plan| set_length(plan, id, value));
                }
                self.plan_edit.drafts.insert(id, typed);
            }
            PlanEditMsg::Move(id, by) => {
                // In a run, never up past the step the service is at.
                let reached = (self.service.mode == mode::Mode::Run)
                    .then(|| self.engine.0.current_step())
                    .flatten();
                self.engine.0.edit_plan_as(Edit::new("Move step"), |plan| {
                    let floor = reached
                        .and_then(|step| plan.position(step.id))
                        .map_or(0, |reached| reached + 1);
                    if let Some(at) = plan.position(id) {
                        plan.move_to(id, at.saturating_add_signed(by).max(floor));
                    }
                });
                return self.preload();
            }
            PlanEditMsg::Nest(id, inward) => {
                // Asked before the edit is kept for undo: one that moves
                // nothing leaves nothing to take back.
                let mut tried = self.engine.0.plan();
                if tried.get(id).is_some_and(|step| !step.is_section()) {
                    self.refuse("only a section goes inside another");
                } else if !tried.nest(id, inward) {
                    self.refuse(match inward {
                        true => "it can't go further in",
                        false => "it is as far out as it goes",
                    });
                } else {
                    let edit = Edit::new(match inward {
                        true => "Move section in",
                        false => "Move section out",
                    });
                    self.engine.0.edit_plan_as(edit, |plan| {
                        plan.nest(id, inward);
                    });
                }
            }
        }
        Task::none()
    }

    /// Makes an edit that may be refused, kept for undo as `label` once
    /// it changes the plan: refused, undo and redo are as they were.
    pub(crate) fn checked_edit<T, E>(
        &mut self,
        label: &'static str,
        edit: impl FnOnce(&mut Plan) -> Result<T, E>,
    ) -> Result<T, E> {
        self.engine.0.edit_plan_as(Edit::new(label), edit)
    }

    /// The same, saying why in the edit's own words when it is refused.
    pub(crate) fn try_edit<T, E: std::fmt::Display>(
        &mut self,
        label: &'static str,
        edit: impl FnOnce(&mut Plan) -> Result<T, E>,
    ) -> Option<T> {
        match self.checked_edit(label, edit) {
            Ok(done) => Some(done),
            Err(why) => {
                self.refuse(why.to_string());
                None
            }
        }
    }

    /// Something called `what` was just taken off the plan: a banner
    /// offers to bring it back, until the next edit.
    pub(crate) fn removed(&mut self, what: String) {
        self.plan_edit.removed = Some((what, self.engine.0.plan_edits()));
    }

    /// Undoes the newest edit of the plan (`redo`: does the newest undone
    /// again). Nothing is mid-edit any more, and a step that is gone isn't
    /// selected. Returns whether there was one.
    pub(crate) fn step_history(&mut self, redo: bool) -> bool {
        let done = match redo {
            true => self.engine.0.redo(),
            false => self.engine.0.undo(),
        };
        let Some(label) = done else {
            return false;
        };
        log(format!(
            "plan: {} {label}",
            if redo { "redid" } else { "undid" }
        ));
        self.plan_edit.editing = None;
        self.plan_edit.drafts.clear();
        self.plan_edit.from_typed = None;
        self.plan_edit.removed = None;
        // A note written in, or the head being pulled, is as it was.
        if let Some(id) = self.plan_edit.note_open {
            match self
                .engine
                .0
                .read_plan(|plan| plan.note(id).map(|n| n.text.clone()))
            {
                Some(text) => {
                    self.plan_edit.note_text = iced::widget::text_editor::Content::with_text(&text);
                }
                None => self.plan_edit.note_open = None,
            }
        }
        let plan = self.engine.0.plan();
        self.selected = self.selected.filter(|id| plan.get(*id).is_some());
        self.plan_edit.picked.retain(|id| plan.get(*id).is_some());
        true
    }

    pub(crate) fn close_note(&mut self) {
        let Some(id) = self.plan_edit.note_open.take() else {
            return;
        };
        let empty = self
            .engine
            .0
            .plan()
            .note(id)
            .is_some_and(|note| note.text.trim().is_empty());
        // Left empty, it is not kept: undone with the writing that
        // emptied it, or with its making when nothing was written.
        if empty {
            let _ = self.engine.0.apply_command(PlanCommand::RemoveNote { id });
        }
    }

    /// Says why something can't be done: the mode's note shakes and says
    /// so. What shook for a refusal before is let go; one about steps or
    /// lines says which after this.
    pub(crate) fn refuse(&mut self, why: impl Into<Cow<'static, str>>) {
        self.alarm = (Vec::new(), Vec::new());
        self.rail.alarm_pull = None;
        self.motion.refuse(why);
    }

    /// The same, about the step `step`: it shakes with the note.
    pub(crate) fn refuse_on(&mut self, step: StepId, why: &'static str) {
        self.refuse(why);
        self.alarm.0 = vec![step];
    }

    pub(crate) fn scroll_to_pick(&self) -> Task<Message> {
        match self.searching.search.picked_offset() {
            Some(y) => operation::snap_to(
                RESULTS,
                scrollable::RelativeOffset {
                    x: None,
                    y: Some(y),
                },
            ),
            None => Task::none(),
        }
    }
}

/// What was typed into `old` to make `new`: the text between what the two
/// share at the start and at the end. `None` when nothing was added to a
/// box that had text, as when deleting.
pub(crate) fn typed_into(old: &str, new: &str) -> Option<String> {
    if old.is_empty() || new.len() <= old.len() {
        return None;
    }
    let start: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let end: usize = old[start..]
        .chars()
        .rev()
        .zip(new[start..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    (start + end == old.len()).then(|| new[start..new.len() - end].to_string())
}

/// Sets a section's budget or a step's length.
pub(crate) fn set_length(plan: &mut Plan, id: StepId, value: Option<Duration>) {
    let Some(step) = plan.get_mut(id) else { return };
    match &mut step.action {
        Action::Section { budget, .. } => *budget = value,
        _ => step.estimate = value,
    }
}

/// Where the section `section` would end with its foot pulled
/// to the row `over`: at that row; or, where the row is in a section that
/// starts after this one and is not round it, at the end of all of that
/// section, so that a section is taken in whole. `None` at or above its
/// own start.
pub(crate) fn foot_end(plan: &Plan, section: StepId, over: StepId) -> Option<StepId> {
    let at = plan.position(section)?;
    let row = plan.position(over)?;
    if row <= at {
        return None;
    }
    let round = plan.within(at);
    let whole = plan
        .within(row)
        .into_iter()
        .find(|id| plan.position(*id).is_some_and(|start| start > at) && !round.contains(id));
    Some(whole.unwrap_or(over))
}

/// `plan` with the section `section` starting at the row `over` and
/// ending where it ends: pulled up, it takes in the rows between, a
/// section whole where `over` is in one that is not round it; pulled
/// down, it lets go of its rows before `over`, which stay in the section
/// round it. `None` where it can't start there, or `over` is after its
/// last row.
pub(crate) fn pull_head(plan: &Plan, section: StepId, over: StepId) -> Option<Plan> {
    let mut plan = plan.clone();
    let at = plan.position(section)?;
    let last = plan.last_of(section)?;
    let row = plan.position(over)?;
    if row == at || row > plan.position(last)? {
        return None;
    }
    let depth = plan.get(section)?.depth()?;
    let round = plan.within(at);
    // Above it, in a section that is not round it: before all of that one.
    let before = match row < at {
        true => plan
            .within(row)
            .into_iter()
            .find(|id| !round.contains(id))
            .unwrap_or(over),
        false => over,
    };
    // What ends right before it is ended where it ends now: pulled down,
    // the rows it lets go of stay out of that; pulled up, a section it
    // takes in keeps to its own rows.
    if let Some(above) = at.checked_sub(1) {
        for id in plan.within(above) {
            if !round.contains(&id) {
                let ends = plan.last_of(id);
                plan.reach_section(id, ends).ok()?;
            }
        }
    }
    // Where it goes, among the rows other than its heading.
    let to = plan.position(before)? - usize::from(plan.position(before)? > at);
    if !plan.move_group(&[section], to, depth) {
        return None;
    }
    plan.reach_section(section, Some(last)).ok()?;
    Some(plan)
}

#[cfg(test)]
mod tests {
    use super::typed_into;

    use super::PlanEditMsg;
    use crate::handlers::PointerMsg;
    use crate::handlers::tests::app;
    use crate::keys::Op;
    use crate::mode::Mode;
    use crate::plan::edit::{NewStep, Part};
    use crate::{Clicked, Message};

    #[test]
    fn a_new_section_opens_on_its_name_and_so_does_one_renamed_by_its_key() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        // In the plan, not in the list of plans the app starts on.
        app.plan_files.plans.mode = crate::plan::files::Mode::Steps;
        let _ = app.update(Message::PlanEdit(PlanEditMsg::AddStep(NewStep::Section)));
        let plan = app.engine.0.plan();
        let [section] = plan.steps() else {
            panic!("one section was added: {:?}", plan.steps());
        };
        assert!(section.is_section());
        assert_eq!(section.label, "New section");
        let id = section.id;
        assert_eq!(app.selected, Some(id), "it is the one selected");
        assert_eq!(app.plan_edit.editing, Some((id, Part::Name)));
        // What is typed is its name; Enter is done.
        let _ = app.update(Message::PlanEdit(PlanEditMsg::Rename(id, "Welcome".into())));
        let _ = app.update(Message::PlanEdit(PlanEditMsg::EditStep(None)));
        assert_eq!(app.plan_edit.editing, None);
        assert_eq!(app.engine.0.plan().steps()[0].label, "Welcome");
        // Its key renames the selected section as it does a step, and
        // closes a ring left open over the plan.
        app.rail.ring = Some(crate::plan::rail::Ring {
            on: crate::plan::rail::RingOn::All(id),
            at: iced::Point::ORIGIN,
            colors: false,
        });
        let _ = app.update(Message::Key {
            op: Op::Rename,
            only_if_empty: false,
        });
        assert_eq!(app.plan_edit.editing, Some((id, Part::Name)));
        assert_eq!(app.rail.ring, None);
    }

    #[test]
    fn twice_on_a_section_renames_it_while_planning_and_folds_it_in_a_service() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let _ = app.update(Message::PlanEdit(PlanEditMsg::AddStep(NewStep::Section)));
        let id = app.selected.expect("the new section");
        let _ = app.update(Message::PlanEdit(PlanEditMsg::EditStep(None)));
        let click = || Message::Pointer(PointerMsg::Click(Clicked::Step(id)));
        // Once picks it, and no more.
        let _ = app.update(click());
        assert_eq!(app.plan_edit.editing, None);
        // Twice: its name is typed over, and it stays open.
        let _ = app.update(click());
        assert_eq!(app.plan_edit.editing, Some((id, Part::Name)));
        assert!(!app.plan_edit.folded.contains(&id));
        // In a service a name can't change: twice folds it, as it did.
        let _ = app.update(Message::PlanEdit(PlanEditMsg::EditStep(None)));
        app.service.mode = Mode::Run;
        let _ = app.update(click());
        let _ = app.update(click());
        assert_eq!(app.plan_edit.editing, None);
        assert!(app.plan_edit.folded.contains(&id));
    }

    #[test]
    fn what_is_renamed_folded_away_comes_into_sight_to_be_typed_in() {
        let home = tempfile::tempdir().unwrap();
        let mut app = app(home.path());
        let _ = app.update(Message::PlanEdit(PlanEditMsg::AddStep(NewStep::Section)));
        let outer = app.selected.expect("the new section");
        let _ = app.update(Message::PlanEdit(PlanEditMsg::EditStep(None)));
        let _ = app.update(Message::PlanEdit(PlanEditMsg::Fold(outer)));
        assert!(app.plan_edit.folded.contains(&outer));
        // Added with the folded section selected, the new one is in it:
        // it opens, or the name would be typed nowhere.
        let _ = app.update(Message::PlanEdit(PlanEditMsg::AddStep(NewStep::Section)));
        let inner = app.selected.expect("the section in it");
        assert_ne!(inner, outer);
        let plan = app.engine.0.plan();
        let holders = plan.within(plan.position(inner).unwrap());
        assert_eq!(app.plan_edit.editing, Some((inner, Part::Name)));
        for holder in holders {
            assert!(!app.plan_edit.folded.contains(&holder));
        }
    }

    #[test]
    fn a_sections_head_pulled_up_takes_in_and_down_lets_go() {
        use super::pull_head;
        use lantern_engine::{Action, Plan};
        let mut plan = Plan::new("Sabbath");
        let a = plan.push("A", Action::Blank);
        let music = plan.section("Music", None);
        let b = plan.push("B", Action::Blank);
        let school = plan.section("School", None);
        let c = plan.push("C", Action::Blank);
        let d = plan.push("D", Action::Blank);
        let holds =
            |plan: &Plan, id: lantern_engine::StepId| plan.within(plan.position(id).unwrap());
        // School's head up over B: Music is taken in whole.
        let up = pull_head(&plan, school, b).unwrap();
        assert_eq!(holds(&up, b), vec![school, music]);
        assert_eq!(holds(&up, c), vec![school]);
        // Up over A, a step at the plan's own level: it is taken in.
        let up = pull_head(&plan, school, a).unwrap();
        assert!(holds(&up, a).contains(&school));
        // Down over D: C is let go, and stays out of School and of Music.
        let down = pull_head(&plan, school, d).unwrap();
        assert!(!holds(&down, c).contains(&school));
        assert!(!holds(&down, c).contains(&music));
        assert_eq!(holds(&down, d), vec![school]);
        // Not below its last row, nor on its own heading.
        assert!(pull_head(&plan, music, d).is_none());
        let _ = &mut plan;
    }

    #[test]
    fn a_sections_foot_pulled_down_takes_in_a_section_whole() {
        use super::foot_end;
        use lantern_engine::{Action, Plan};
        let mut plan = Plan::new("Sabbath");
        let music = plan.section("Music", None);
        let a = plan.push("A", Action::Blank);
        let school = plan.section("School", None);
        let b = plan.push("B", Action::Blank);
        let c = plan.push("C", Action::Blank);
        // Over a step of the section after it: all of that section.
        assert_eq!(foot_end(&plan, music, c), Some(school));
        assert_eq!(foot_end(&plan, music, b), Some(school));
        // Over its own step: there.
        assert_eq!(foot_end(&plan, music, a), Some(a));
        // At or above its own start: nowhere.
        assert_eq!(foot_end(&plan, school, a), None);
        // And the plan agrees: Music now holds School.
        plan.reach_section(music, foot_end(&plan, music, c))
            .unwrap();
        assert!(plan.within(plan.position(c).unwrap()).contains(&music));
    }

    #[test]
    fn typing_after_a_show_keeps_only_what_was_typed() {
        let typed = |old, new| typed_into(old, new);
        assert_eq!(typed("jn 3 16", "jn 3 16s").as_deref(), Some("s"));
        assert_eq!(typed("jn 3 16", "sjn 3 16").as_deref(), Some("s"));
        assert_eq!(typed("jn 3 16", "jn sal 3 16").as_deref(), Some("sal "));
        assert_eq!(typed("amén", "aménñ").as_deref(), Some("ñ"));
        assert_eq!(typed("aa", "aaa").as_deref(), Some("a"));
        assert_eq!(
            typed("jn 3 16", "jn 3 1"),
            None,
            "deleting edits the old search"
        );
        assert_eq!(typed("", "s"), None, "an empty box has nothing to replace");
        assert_eq!(typed("jn 3", "salmo 23"), None, "replaced, not added to");
    }
}
