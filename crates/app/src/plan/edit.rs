//! Editing the plan in place, in the plan pane: the selected step opens a
//! strip with its name, its length (or a section's time, or a live slot's
//! search) and buttons to move or remove it, and new steps go right after
//! it.

use std::sync::Arc;
use std::time::Duration;

use iced::widget::{Space, button, container, row, text, text_input, tooltip};
use iced::{Alignment, Element, Fill};
use lantern_engine::{Action, Kind, Plan, Step, StepId};

use crate::handlers::PlanEditMsg;
use crate::keys::{self, Op};
use crate::plan::files::PlanFilesMsg;
use crate::plan::pane::TIP_GAP;
use crate::plan::rail;
use crate::ui::length;
use crate::ui::look::{self, Icon, META, Tone};
use crate::ui::palette::Palette;
use crate::{App, Message};

/// What editing the plan holds while it is under way: the steps picked
/// together, the note open, what is typed and not yet taken, the section
/// ends being pulled, and the plans kept for undo and redo.
#[derive(Default)]
pub(crate) struct PlanEditState {
    /// The steps picked together, with the selected one: Ctrl and a
    /// click adds or drops one, Shift and a click takes all from the
    /// selected step to there. Empty when only one is selected.
    pub(crate) picked: Vec<StepId>,
    /// The note open, what it says as it is written, and whether an undo
    /// step was kept for this writing.
    pub(crate) note_open: Option<lantern_engine::NoteId>,
    pub(crate) note_text: iced::widget::text_editor::Content,
    pub(crate) note_kept: bool,
    /// The time of day a section should be over by, as it is typed.
    pub(crate) done_typed: Option<(StepId, String)>,
    /// How many edits have been kept for undo: one more says the plan
    /// was just edited.
    pub(crate) edits: u64,
    /// The foot of a section held: the section, and the row it
    /// would end at if let go now.
    pub(crate) foot: Option<(StepId, Option<StepId>)>,
    /// The end of a sound's line being pulled: the step that set the
    /// sound, and the row it would stop at (that step itself for its
    /// step alone), while over one it can.
    pub(crate) sound_end: Option<(StepId, Option<StepId>)>,
    /// The head of a section held: the section, the plan as it
    /// was when it was taken hold of (it is changed as it is pulled, and
    /// put back where it can't start), and whether it can't start where
    /// it is now.
    pub(crate) head: Option<(StepId, Plan, bool)>,
    /// The plan's start time as typed, while its field is open: it may
    /// not read as one yet ("10:").
    pub(crate) starts_typed: Option<String>,
    /// The plan's target time as typed, while its field is open.
    pub(crate) target_typed: Option<String>,
    /// The part of a step being edited in its row.
    pub(crate) editing: Option<(StepId, Part)>,
    /// The plan before each edit, newest last, for Ctrl+Z.
    pub(crate) undo: Vec<Plan>,
    /// The plans Ctrl+Z took back from, newest last, for doing again.
    /// A new edit empties it.
    pub(crate) redo: Vec<Plan>,
    /// The step whose fields are being typed in, so its keystrokes undo as
    /// one edit.
    pub(crate) typing: Option<StepId>,
    /// Lengths being typed that don't read as one yet ("4:"), by step.
    pub(crate) drafts: std::collections::HashMap<StepId, String>,
    /// The slide a step's sound starts at, as it is being typed: it may
    /// be empty for a moment, on the way from one number to another.
    pub(crate) from_typed: Option<(StepId, String)>,
    /// The sections of the plan that are folded away.
    pub(crate) folded: std::collections::HashSet<StepId>,
}

const LENGTH_FIELD: f32 = 56.0;

/// A step the Add buttons make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewStep {
    Section,
    LiveSlot,
    BlackScreen,
}

impl NewStep {
    /// Its label and action, ready to rename. A section starts without a
    /// time; its row offers to set one.
    pub fn step(self) -> (&'static str, Action) {
        match self {
            NewStep::Section => (
                "New section",
                Action::Section {
                    budget: None,
                    depth: 0,
                    last: None,
                    done_by: None,
                    color: None,
                },
            ),
            NewStep::LiveSlot => (
                "Live search",
                Action::Live {
                    hint: None,
                    shown: Vec::new(),
                },
            ),
            NewStep::BlackScreen => ("Black screen", Action::Blank),
        }
    }
}

/// What of a step is being edited, in its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Name,
    /// A step's length, or a section's time.
    Length,
    /// What a live slot searches.
    Search,
    /// The time of day a section should be over by.
    DoneBy,
}

/// The widget id of the field that edits `part` of step `id`, to focus it.
pub fn part_id(id: StepId, part: Part) -> String {
    format!("step-{id}-{part:?}")
}

impl App {
    /// Whether `part` of step `id` is being edited.
    pub(crate) fn editing(&self, id: StepId, part: Part) -> bool {
        self.plan_edit.editing == Some((id, part))
    }

    /// A step's name or a section's, where it is read: `read`, the name
    /// as its row says it, or while it is renamed the field that takes
    /// it, `size` large, in the same place. Enter is done. Rows and
    /// headers both say their names through this, so the field a rename
    /// focuses is there to be focused whichever it is.
    pub(crate) fn inline_name_or_text<'a>(
        &self,
        step: &Step,
        size: f32,
        read: impl FnOnce() -> Element<'a, Message>,
    ) -> Element<'a, Message> {
        if !self.editing(step.id, Part::Name) {
            return read();
        }
        let id = step.id;
        text_input("Name", &step.label)
            .id(part_id(id, Part::Name))
            .on_input(move |label| Message::PlanEdit(PlanEditMsg::Rename(id, label)))
            .on_submit(Message::PlanEdit(PlanEditMsg::EditStep(None)))
            .size(size)
            .padding([3, 6])
            .style(look::input(self.palette))
            .into()
    }

    /// What a live slot searches as a field, in place of its second line.
    pub(crate) fn search_field(&self, step: &Step) -> Element<'_, Message> {
        let id = step.id;
        let typed = match &step.action {
            Action::Live { hint, .. } => hint.as_ref().map(|q| q.text.as_str()),
            _ => None,
        };
        text_input("searches… (!yt, !b)", typed.unwrap_or_default())
            .id(part_id(id, Part::Search))
            .on_input(move |text| Message::PlanEdit(PlanEditMsg::SlotSearch(id, text)))
            .on_submit(Message::PlanEdit(PlanEditMsg::EditStep(None)))
            .size(META)
            .padding([3, 6])
            .style(look::input(self.palette))
            .into()
    }

    /// A step's length as a field, in place of the length in its row. It
    /// suggests the length the plan uses, or says what goes in it.
    pub(crate) fn step_length_field(&self, step: &Step) -> Element<'_, Message> {
        let estimate = self.estimate(step);
        let hint = match estimate.basis {
            lantern_engine::Basis::Guess if estimate.length.is_zero() => "min".into(),
            _ => length::typed(estimate.length),
        };
        self.length_field(step.id, step.estimate, hint)
    }

    /// A section's time as a field, in place of its time in its row.
    pub(crate) fn section_time_field(
        &self,
        id: StepId,
        budget: Option<Duration>,
    ) -> Element<'_, Message> {
        let p = self.palette;
        row![self.length_field(id, budget, "15".into()), note(p, "min")]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
    }

    /// What can be done to the selected step, small, for its row: what a
    /// live slot searches, going on by itself, rename, move and remove.
    pub(crate) fn step_actions(&self, step: &Step) -> Element<'_, Message> {
        let p = self.palette;
        let id = step.id;
        // Nothing to do to a step the mode won't let change: a locked
        // plan, or in a run a step the service has reached or passed.
        let running = self.service.mode == crate::mode::Mode::Run;
        if !self.can_edit() || (running && !self.ahead(&self.engine.0.plan(), id)) {
            return Space::new().into();
        }
        let tip = |about: String| {
            container(text(about).size(META))
                .padding([4, 8])
                .style(look::tip(p))
        };
        let small = |content: Element<'static, Message>, tone, about: String, message| {
            tooltip(
                button(content)
                    .padding([2, 6])
                    .on_press(message)
                    .style(look::row(p, tone)),
                tip(about),
                tooltip::Position::Top,
            )
            .delay(look::TIP_DELAY)
            .gap(TIP_GAP)
        };
        let sign = |label: &'static str| -> Element<'static, Message> {
            text(label).size(META).color(p.primary).into()
        };
        let mut actions = row![].spacing(2).align_y(Alignment::Center);
        if matches!(step.action, Action::Live { .. }) {
            actions = actions.push(small(
                look::icon(Icon::Search, 13.0, p.primary).into(),
                Tone::Plain,
                "What it searches when you get there".into(),
                Message::PlanEdit(PlanEditMsg::EditStep(Some((id, Part::Search)))),
            ));
        }
        if takes_sound(step) {
            let picked = self
                .searching
                .search
                .picked()
                .filter(|resource| resource.kind == Kind::Audio);
            let note = |color| -> Element<'static, Message> {
                look::icon(Icon::Music, 13.0, color).into()
            };
            actions = actions.push(match (&step.sound, picked) {
                (Some(sound), _) => small(
                    note(p.primary),
                    Tone::Selected,
                    format!(
                        "Plays {} with it, from slide {}. Click to take it off",
                        sound.resource.title,
                        sound.from + 1
                    ),
                    Message::PlanEdit(PlanEditMsg::StepSound(id, None)),
                ),
                (None, Some(sound)) => small(
                    note(p.primary),
                    Tone::Plain,
                    format!("Play {} with this step", sound.title),
                    Message::PlanEdit(PlanEditMsg::StepSound(id, Some(Arc::clone(sound)))),
                ),
                // Nothing to give it yet: the button says how.
                (None, None) => tooltip(
                    button(note(p.on_surface_variant))
                        .padding([2, 6])
                        .style(look::row(p, Tone::Plain)),
                    tip("To play a sound with this step: find it in search, pick it, then click here".into()),
                    tooltip::Position::Top,
                )
.delay(look::TIP_DELAY).gap(TIP_GAP),
            });
            // Where in the step it starts: the slide's number.
            if let Some(sound) = &step.sound {
                actions = actions.push(
                    tooltip(
                        text_input(
                            "1",
                            &match &self.plan_edit.from_typed {
                                Some((typing, typed)) if *typing == id => typed.clone(),
                                _ => (sound.from + 1).to_string(),
                            },
                        )
                        .on_input(move |typed| Message::PlanEdit(PlanEditMsg::SoundFrom(id, typed)))
                        .size(META)
                        .padding([2, 4])
                        .width(30)
                        .style(look::input(p)),
                        tip("The slide the sound starts at".into()),
                        tooltip::Position::Top,
                    )
                    .delay(look::TIP_DELAY)
                    .gap(TIP_GAP),
                );
            }
        }
        // A file from outside the media folders may move or be deleted:
        // a copy kept with the plan won't.
        if self.loose(step).is_some() {
            actions = actions.push(small(
                text("keep a copy").size(META).color(p.tertiary).into(),
                Tone::Plain,
                "This file is outside your media folders. Copy it to where Lantern keeps plans' media, so the plan still has it if the original moves".into(),
                Message::PlanFiles(PlanFilesMsg::KeepCopy(id)),
            ));
        }
        // A step comes once, or again: a section has that on its row.
        if !step.is_section() {
            actions = actions.push(small(
                look::icon(Icon::Repeat, 13.0, p.primary).into(),
                if step.flow.repeat == lantern_engine::Repeat::Once {
                    Tone::Plain
                } else {
                    Tone::Selected
                },
                "Comes again, or once. Right click its dot for how often".into(),
                Message::Rail(rail::Act::SetRepeat(
                    lantern_engine::FlowOf::Step(id),
                    if step.flow.repeat == lantern_engine::Repeat::Once {
                        lantern_engine::Repeat::Times(2)
                    } else {
                        lantern_engine::Repeat::Once
                    },
                )),
            ));
        }
        actions = actions
            .push(small(
                look::icon(Icon::Pencil, 13.0, p.primary).into(),
                Tone::Plain,
                keys::with_key("Rename", Op::Rename),
                Message::PlanEdit(PlanEditMsg::EditStep(Some((id, Part::Name)))),
            ))
            .push(small(
                look::icon(Icon::Note, 13.0, crate::plan::notes::INK).into(),
                Tone::Plain,
                "A note on it".to_string(),
                Message::PlanEdit(PlanEditMsg::NoteFor(vec![lantern_engine::NoteOn::Step(id)])),
            ))
            .push(small(
                sign("↑"),
                Tone::Plain,
                keys::with_key("Move up", Op::MoveUp),
                Message::PlanEdit(PlanEditMsg::Move(id, -1)),
            ))
            .push(small(
                sign("↓"),
                Tone::Plain,
                keys::with_key("Move down", Op::MoveDown),
                Message::PlanEdit(PlanEditMsg::Move(id, 1)),
            ))
            .push(small(
                sign("✕"),
                Tone::Plain,
                keys::with_key("Remove", Op::RemoveStep),
                Message::PlanEdit(PlanEditMsg::Remove(id)),
            ));
        actions.into()
    }

    /// A length or time field: what was typed, else the value, else `hint`
    /// (the length the plan uses).
    fn length_field<'a>(
        &self,
        id: StepId,
        value: Option<Duration>,
        hint: String,
    ) -> Element<'a, Message> {
        let typed = self
            .plan_edit
            .drafts
            .get(&id)
            .cloned()
            .unwrap_or_else(|| value.map(length::typed).unwrap_or_default());
        text_input(&hint, &typed)
            .id(part_id(id, Part::Length))
            .on_input(move |text| Message::PlanEdit(PlanEditMsg::Length(id, text)))
            .on_submit(Message::PlanEdit(PlanEditMsg::EditStep(None)))
            .size(META)
            .padding([3, 6])
            .width(LENGTH_FIELD)
            .style(look::input(self.palette))
            .into()
    }

    pub(crate) fn estimate(&self, step: &Step) -> lantern_engine::Estimate {
        lantern_engine::timing::estimate(step, self.loaded_length(step))
    }

    /// Whether the length of `step` is only a guess: a still, a page, a
    /// live slot, until it is set.
    pub(crate) fn guessed_length(&self, step: &Step) -> bool {
        let estimate = self.estimate(step);
        estimate.basis == lantern_engine::Basis::Guess && !estimate.length.is_zero()
    }

    /// Whether what a section's steps add up to has a guess in it.
    pub(crate) fn section_guessed(&self, plan: &Plan, section: StepId) -> bool {
        let Some(start) = plan.position(section) else {
            return false;
        };
        plan.steps()[start + 1..plan.group_end(start)]
            .iter()
            .filter(|step| !step.is_section())
            .any(|step| self.guessed_length(step))
    }

    /// What a section's steps add up to.
    pub(crate) fn planned(&self, plan: &Plan, section: StepId) -> Duration {
        let Some(start) = plan.position(section) else {
            return Duration::ZERO;
        };
        // All it holds, the steps of what is in it too.
        plan.steps()[start + 1..plan.group_end(start)]
            .iter()
            .filter(|s| !s.is_section())
            .map(|s| self.estimate(s).length)
            .sum()
    }
}

fn note<'a>(p: Palette, words: &'a str) -> Element<'a, Message> {
    text(words).size(META).color(p.on_surface_variant).into()
}

/// How tall [`insertion_mark`] is, and so the room [`insertion_gap`] keeps
/// for it: the line, and a little air over and under it.
const MARK: f32 = 6.0;

/// Where Ctrl+Enter puts the result: a `primary` line across the plan,
/// between its rows. Drawn only while a search has a result to add; the
/// words that say what it is are at the plan's foot, so the line is all
/// that comes between the rows.
pub fn insertion_mark(p: Palette, indent: f32) -> Element<'static, Message> {
    container(
        container(Space::new())
            .width(Fill)
            .height(2)
            .style(move |_| container::Style::default().background(p.primary)),
    )
    .padding(
        iced::Padding::default()
            .left(indent + 10.0)
            .right(10.0)
            .top(2.0)
            .bottom(2.0),
    )
    .width(Fill)
    .height(MARK)
    .into()
}

/// The room [`insertion_mark`] takes, kept empty where it would go, so
/// the rows don't move as a search finds something or loses it.
pub fn insertion_gap() -> Element<'static, Message> {
    Space::new().height(MARK).into()
}

/// What the plan's foot says while the line is there.
pub fn insertion_words() -> String {
    format!("{} adds the result at the line", keys::label(Op::AddToPlan))
}

/// Whether a step can have a sound play with it: one that shows something
/// still. A video or a sound has its own.
fn takes_sound(step: &Step) -> bool {
    matches!(&step.action, Action::Show { .. })
}

/// When a step that goes on by itself would: a video when it ends, a still
/// after its length. `None` for steps that can't (sections, live slots,
/// notes), which wait for the operator.
/// The deck or PDF the step `id` shows, whole: one that can open into
/// its pages.
pub(crate) fn paged(plan: &Plan, id: StepId) -> Option<lantern_engine::Resource> {
    match &plan.get(id)?.action {
        Action::Show { resource }
            if matches!(resource.kind, Kind::Document | Kind::Presentation)
                && resource.page_of().is_none() =>
        {
            Some(resource.clone())
        }
        _ => None,
    }
}

pub(crate) fn goes_on_when(step: &Step) -> Option<&'static str> {
    match &step.action {
        Action::Show { resource } if matches!(resource.kind, Kind::Video | Kind::Audio) => {
            Some("when it ends")
        }
        Action::Show { .. } | Action::Blank => Some("after its length"),
        Action::Section { .. } | Action::Live { .. } | Action::Note => None,
    }
}
