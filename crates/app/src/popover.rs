//! A small card over the dashboard that has the keyboard while it is
//! open: a step's sound picked from the library's sounds and videos
//! ([`SoundPicker`]), or the words of a text slide written on several
//! lines ([`TextDraft`]).
//!
//! It is its own [scope](crate::input::InputScope::Popover): no key under
//! it edits the plan or types into the search, a press off it closes it
//! and reaches nothing under it, and Escape closes it alone. What it
//! makes goes into the plan as any other edit does; it never touches
//! the search, the library's pick, the selection or the preview.

use std::sync::Arc;

use iced::widget::{
    Space, button, column, container, opaque, pin, row, text, text_editor, text_input,
};
use iced::{Alignment, Color, Element, Fill, Point};
use lantern_engine::{Action, Engine, Kind, Query, Resource, Step, StepId};

use crate::dashboard::{EDGE, STRIP};
use crate::plan::track;
use crate::ui::look::{self, BOLD, Icon, META, Tone};
use crate::ui::widgets::{caption, single_line};
use crate::{App, Message};

/// What is open over the dashboard.
pub(crate) enum Popover {
    Sound(SoundPicker),
    Text(TextDraft),
}

/// A step's sound being picked: what is typed, the sounds and videos it
/// finds, and the one Enter takes.
pub(crate) struct SoundPicker {
    /// The step the sound is for.
    pub(crate) step: StepId,
    pub(crate) query: String,
    pub(crate) hits: Vec<Arc<Resource>>,
    /// Which of `hits` is lit.
    pub(crate) at: usize,
    /// Where it opened, before it is kept on the window.
    pub(crate) anchor: Point,
}

/// A text slide being written.
pub(crate) struct TextDraft {
    pub(crate) content: text_editor::Content,
    pub(crate) goes: TextGoes,
    pub(crate) anchor: Point,
}

/// Where a text being written goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextGoes {
    /// A new step after this one, or where a new step goes with none.
    NewAfter(Option<StepId>),
    /// In place of what this step shows.
    Replace(StepId),
}

/// Something done in the popover, or to open one.
#[derive(Debug, Clone)]
pub(crate) enum PopoverMsg {
    /// Pick a sound for this step.
    OpenSound(StepId),
    /// Write a text slide.
    OpenText(TextGoes),
    /// What the sound picker searches, as typed.
    Query(String),
    /// The lit sound moves down (1) or up (-1).
    Move(i8),
    /// This sound of the list is the step's.
    Choose(usize),
    /// The step's sound is taken off.
    Clear,
    /// Written in the text slide.
    Edit(text_editor::Action),
    /// Done: the lit sound, or the text written.
    Commit,
    Close,
}

/// The sound picker's search field, focused as it opens.
pub(crate) const SOUND_FIELD: &str = "popover-sound";
/// The text slide's box, focused as it opens.
pub(crate) const TEXT_FIELD: &str = "popover-text";

/// How wide each card is, and about how tall: to keep it on the window.
const SOUND_WIDE: f32 = 360.0;
const SOUND_TALL: f32 = 330.0;
const TEXT_WIDE: f32 = 420.0;
const TEXT_TALL: f32 = 300.0;
/// How many sounds are in sight at once.
const IN_SIGHT: usize = 8;

/// Every sound and video in the library's index that has `query`: all of
/// them while it is empty. The index alone, at once: nothing live is
/// asked, so nothing is waited for.
pub(crate) fn sound_hits(engine: &Engine, query: &str) -> Vec<Arc<Resource>> {
    let query = Query::new(query.trim())
        .with_kind(Kind::Audio)
        .with_kind(Kind::Video)
        .with_limit(usize::MAX);
    engine
        .search_index(&query)
        .into_iter()
        .map(|hit| hit.resource)
        .collect()
}

/// The words a step shows when they were written in Lantern: a text
/// slide's, which the text box can open again.
pub(crate) fn written_text(step: &Step) -> Option<&str> {
    match &step.action {
        Action::Show { resource } if resource.kind == Kind::Text => resource.location.as_text(),
        _ => None,
    }
}

impl App {
    /// Where a popover for `step` opens: under its row as the plan last
    /// drew it, less how far the plan is scrolled; with no row in sight,
    /// toward the window's middle.
    pub(crate) fn popover_anchor(&self, step: Option<StepId>) -> Point {
        let places = self.rail.places.borrow();
        step.and_then(|id| places.get(&track::Key::Whole(id)))
            .map(|row| Point::new(row.x + 24.0, row.y + row.height - self.plan_scrolled))
            .unwrap_or_else(|| {
                let size = self.windows.dashboard_size;
                Point::new(size.width / 2.0 - TEXT_WIDE / 2.0, size.height / 4.0)
            })
    }

    /// The popover's layers, over everything: a press off it closes it,
    /// and its card takes every press on it.
    pub(crate) fn popover_layers(&self) -> Vec<Element<'_, Message>> {
        let Some(open) = &self.popover else {
            return Vec::new();
        };
        if self.settings.is_some() {
            return Vec::new();
        }
        let (card, anchor, (wide, tall)) = match open {
            Popover::Sound(picker) => {
                let plan = self.engine.0.plan();
                let Some(step) = plan.get(picker.step) else {
                    return Vec::new();
                };
                (
                    self.sound_card(picker, step),
                    picker.anchor,
                    (SOUND_WIDE, SOUND_TALL),
                )
            }
            Popover::Text(draft) => (self.text_card(draft), draft.anchor, (TEXT_WIDE, TEXT_TALL)),
        };
        let p = self.palette;
        // Kept on the window and under the strip, as the ring is.
        let size = self.windows.dashboard_size;
        const CARD: f32 = 12.0;
        let top = EDGE + STRIP + EDGE;
        let x = anchor.x.clamp(EDGE, (size.width - EDGE - wide).max(EDGE));
        let y = anchor.y.clamp(top, (size.height - EDGE - tall).max(top));
        let card = container(card)
            .width(wide)
            .padding(12)
            .style(move |_| container::Style {
                text_color: Some(p.on_surface),
                border: iced::Border {
                    color: Color::WHITE.scale_alpha(0.12),
                    width: 1.0,
                    radius: CARD.into(),
                },
                ..container::Style::default()
            });
        // On glass: the rows under it run on through it, blurred. The
        // shade around it parts it from them, as its shadow did.
        let card = lantern_ui::widgets::glass::behind(
            card,
            lantern_ui::Glass::screen()
                .filling(CARD)
                .style(lantern_ui::card_glass(p)),
        );
        let shade = container(Space::new())
            .width(Fill)
            .height(Fill)
            .style(|_| container::Style::default().background(Color::BLACK.scale_alpha(0.25)));
        vec![
            shade.into(),
            lantern_ui::scrim(Message::Popover(PopoverMsg::Close)),
            pin(opaque(card)).x(x).y(y).into(),
        ]
    }

    /// The sound picker for `step`: a search, the sounds and videos it
    /// finds, the lit one taken by Enter, and taking the sound off.
    fn sound_card<'a>(&self, picker: &'a SoundPicker, step: &Step) -> Element<'a, Message> {
        let p = self.palette;
        let head = row![
            look::icon(Icon::Music, 14.0, p.primary),
            container(single_line(format!("Sound for {}", step.label)).size(META)).width(Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let field = text_input("Search sounds and videos…", &picker.query)
            .id(SOUND_FIELD)
            .on_input(|typed| Message::Popover(PopoverMsg::Query(typed)))
            .on_submit(Message::Popover(PopoverMsg::Commit))
            .size(14)
            .padding([5, 8])
            .style(look::input(p));
        // A window of the list round the lit one, so the arrows never
        // walk out of sight.
        let first = picker
            .at
            .saturating_sub(IN_SIGHT - 1)
            .min(picker.hits.len().saturating_sub(IN_SIGHT));
        let mut list = column![].spacing(2);
        for (n, hit) in picker.hits.iter().enumerate().skip(first).take(IN_SIGHT) {
            let icon = match hit.kind {
                Kind::Video => Icon::Video,
                _ => Icon::Music,
            };
            let lit = n == picker.at;
            let now = step
                .sound
                .as_ref()
                .is_some_and(|sound| sound.resource.id == hit.id);
            let mut line = row![
                look::icon(icon, 13.0, p.on_surface_variant),
                container(single_line(hit.title.clone()).size(META)).width(Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            if now {
                line = line.push(look::icon(Icon::Check, 13.0, p.primary));
            }
            list = list.push(
                button(line)
                    .width(Fill)
                    .padding([4, 8])
                    .on_press(Message::Popover(PopoverMsg::Choose(n)))
                    .style(look::row(p, if lit { Tone::Selected } else { Tone::Plain })),
            );
        }
        let found: Element<'a, Message> = match picker.hits.len() {
            0 => text(match picker.query.trim() {
                "" => "No sounds or videos in your media folders yet",
                _ => "No sound or video has that",
            })
            .size(META)
            .color(p.on_surface_variant)
            .into(),
            n if n > IN_SIGHT => column![
                list,
                text(format!("{n} found · ↑↓ for more"))
                    .size(META)
                    .color(p.on_surface_variant)
            ]
            .spacing(4)
            .into(),
            _ => list.into(),
        };
        let mut foot = row![
            container(
                text("↑↓ pick · Enter chooses · Esc closes")
                    .size(META)
                    .color(p.on_surface_variant)
            )
            .width(Fill)
        ]
        .align_y(Alignment::Center);
        if step.sound.is_some() {
            foot = foot.push(
                button(text("Take sound off").size(META).font(BOLD))
                    .padding([2, 8])
                    .on_press(Message::Popover(PopoverMsg::Clear))
                    .style(look::pill(p, Tone::Plain)),
            );
        }
        column![head, field, found, foot].spacing(8).into()
    }

    /// The text slide's box: several lines, a blank one before a new
    /// slide. Enter is a new line; Ctrl+Enter is done.
    fn text_card<'a>(&self, draft: &'a TextDraft) -> Element<'a, Message> {
        let p = self.palette;
        // What it would make, shaped but not yet a text of its own.
        let body = lantern_source_text::written_body(&draft.content.text());
        let (title, done) = match draft.goes {
            TextGoes::NewAfter(_) => ("TEXT SLIDE", "Add to plan"),
            TextGoes::Replace(_) => ("EDIT TEXT", "Save"),
        };
        let words = text_editor(&draft.content)
            .id(TEXT_FIELD)
            .placeholder("The words to show…\n\nA blank line starts a new slide")
            .on_action(|action| Message::Popover(PopoverMsg::Edit(action)))
            .key_binding(|press| {
                // Ctrl+Enter is the plan's key, done: never a new line.
                let enter = matches!(
                    press.key,
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                );
                if enter && press.modifiers.command() {
                    return None;
                }
                text_editor::Binding::from_key_press(press)
            })
            .height(180)
            .size(14)
            .padding(8)
            // The edge and ground of every other field: iced's own box is
            // square.
            .style(move |theme, status| {
                let field = look::input(p)(
                    theme,
                    match status {
                        text_editor::Status::Focused { is_hovered } => {
                            text_input::Status::Focused { is_hovered }
                        }
                        text_editor::Status::Hovered => text_input::Status::Hovered,
                        text_editor::Status::Disabled => text_input::Status::Disabled,
                        text_editor::Status::Active => text_input::Status::Active,
                    },
                );
                text_editor::Style {
                    background: field.background,
                    border: field.border,
                    placeholder: p.on_surface_variant,
                    value: field.value,
                    selection: field.selection,
                }
            });
        let slides = body.as_ref().map_or(0, |body| body.split("\n\n").count());
        let said = match slides {
            0 => "Ctrl+Enter adds it · Esc closes".to_string(),
            1 => "1 slide · Ctrl+Enter adds it · Esc closes".to_string(),
            n => format!("{n} slides · Ctrl+Enter adds it · Esc closes"),
        };
        let foot = row![
            container(text(said).size(META).color(p.on_surface_variant)).width(Fill),
            button(text(done).size(META).font(BOLD))
                .padding([3, 10])
                .on_press_maybe(
                    body.is_some()
                        .then_some(Message::Popover(PopoverMsg::Commit))
                )
                .style(look::pill(p, Tone::Selected)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        column![caption(p, title), words, foot].spacing(8).into()
    }
}
