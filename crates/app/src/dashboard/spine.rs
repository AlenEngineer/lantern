//! The show's screen: the spine, and the column beside it.
//!
//! In a show the dashboard is one list read top to bottom. What was shown
//! is above, what is on now is open on it in the stage's amber, and what
//! comes is under it. A line runs down its left, the spine, and the search
//! is always a row on it, where the next thing shown would go in: under
//! what is on, inside a step that is a slot for searching, or under a
//! detour before the way back to the plan. Beside the list are the show's
//! clock, what is on the projector, and the preview: what Enter or the
//! next press would put on.
//!
//! Amber is what goes on the stage, violet what is lined up or chosen and
//! changes nothing there: the search's own hint says which Enter is here.

use iced::widget::{Space, button, column, container, mouse_area, row, stack, text};
use iced::{Alignment, Color, Element, Fill, Length, Task};
use lantern_engine::{Media, Scene, Step, Timing};

use super::{Frame, empty_monitor, unit};
use crate::keys::{self, Op};
use crate::mode::{ModeMsg, ShowMsg};
use crate::press::NextPress;
use crate::stage::Content;
use crate::ui::length;
use crate::ui::look::{self, BADGE, BODY, BOLD, Edge, HEADING, Icon, MEDIUM, META, PILL, Tone};
use crate::ui::palette::Palette;
use crate::ui::widgets::{chip, hinted, pill, scrolling, single_line};
use crate::{App, Message};

/// How wide the spine is: its line down the middle, a row's dot on it.
pub(crate) const LINE: f32 = 22.0;
/// How wide a page or slide is in the strip of what is on.
const PAGE: f32 = 132.0;
/// How tall the results under the search grow before they scroll.
const RESULTS_TALL: f32 = 360.0;
/// How far down the spine's list what is on is kept: its reading line,
/// with what was just shown in sight over it.
const READING: f32 = 120.0;
/// How far the spine can be scrolled from the reading line before it
/// offers to come back to now.
const AWAY: f32 = 60.0;

/// A name over a part of the column beside the spine, in small capitals.
fn label<'a>(p: Palette, words: &str) -> Element<'a, Message> {
    text(words.to_uppercase())
        .size(META)
        .font(BOLD)
        .color(p.on_surface_variant)
        .into()
}

/// A key as a small boxed label, inside the words of what it does.
fn key_box<'a>(op: Op, ink: Color) -> Element<'a, Message> {
    container(text(keys::label(op)).size(BADGE).font(BOLD).color(ink))
        .padding([1, 6])
        .style(move |_| container::Style {
            border: iced::Border {
                color: ink.scale_alpha(0.7),
                width: 1.0,
                radius: 5.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// The ground of the row of what is on: the stage's amber, quietly.
fn now_card(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Palette::tint(p.tertiary, lantern_ui::tokens::SELECTED).into()),
        border: iced::Border {
            radius: look::ROW_RADIUS.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    }
}

/// A row outlined in `ink`: the way back to the plan, what is lined up.
fn outlined(p: Palette, ink: Color, fill: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Palette::tint(ink, fill).into()),
        border: iced::Border {
            color: ink.scale_alpha(0.8),
            width: 1.5,
            radius: look::ROW_RADIUS.into(),
        },
        text_color: Some(p.on_surface),
        ..container::Style::default()
    }
}

/// The spine's own line through a row with no dot, as tall as the row.
pub(crate) fn line_only<'a>(ink: Color) -> Element<'a, Message> {
    container(
        container(Space::new())
            .width(2)
            .height(Fill)
            .style(move |_| container::Style::default().background(ink)),
    )
    .center_x(LINE)
    .height(Fill)
    .into()
}

/// The spine's line with a dot on it `down` from the row's top: solid for
/// what was shown, ringed for what is on, hollow for what comes.
fn line_dot<'a>(ink: Color, dot: Color, solid: bool, down: f32) -> Element<'a, Message> {
    let size = if solid { 8.0 } else { 12.0 };
    let mark = container(Space::new().width(size).height(size)).style(move |_| container::Style {
        background: solid.then_some(dot.into()),
        border: iced::Border {
            color: dot,
            width: if solid { 0.0 } else { 2.0 },
            radius: (size / 2.0).into(),
        },
        ..container::Style::default()
    });
    stack![
        line_only(ink),
        column![
            Space::new().height(down - size / 2.0),
            container(mark).center_x(LINE)
        ]
    ]
    .width(LINE)
    .height(Fill)
    .into()
}

impl App {
    /// Beside the spine, `width` wide: the show's clock, what is on the
    /// projector, and the preview, each under its name.
    pub(super) fn show_side(&self, width: f32, timing: &Timing) -> Element<'_, Message> {
        let p = self.palette;
        let mut side = column![self.show_clock(timing)].spacing(10).width(Fill);
        let mut head = row![label(p, "On the projector"), self.on_stage_chip()]
            .spacing(10)
            .align_y(Alignment::Center);
        // The phone moved the stage a moment ago: it wasn't this keyboard.
        if self.motion.by_phone() {
            head = head.push(
                container(
                    row![
                        look::icon(Icon::Phone, 12.0, p.tertiary),
                        text("from the phone").size(META).font(BOLD),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([3, 10])
                .style(look::chip(p, Tone::Live)),
            );
        }
        side = side.push(Space::new().height(4)).push(head);
        side = side.push(
            container(self.on_stage_picture())
                .width(Fill)
                .height((width * 9.0 / 16.0).round()),
        );
        let scene = self.stage.program.as_ref();
        if let Some(scene) = scene {
            side = side.push(self.caption(scene));
        }
        if let Some(apart) = self.apart_line() {
            side = side.push(apart);
        }
        side = side.push(row![hinted(
            p,
            pill(
                p,
                &keys::with_key("Clear the stage", Op::Clear),
                Tone::Plain,
                PILL,
                scene.is_some().then_some(Message::Key {
                    op: Op::Clear,
                    only_if_empty: false,
                })
            ),
            format!(
                "Take it off the projector; {} puts it back",
                keys::label(Op::Undo)
            ),
            iced::widget::tooltip::Position::Top,
        )]);
        // The preview: what Enter or the next press puts on.
        let (chip_words, tone) = self.preview_says();
        side = side.push(Space::new().height(8)).push(
            row![label(p, "Preview"), chip(p, &chip_words, tone)]
                .spacing(10)
                .align_y(Alignment::Center),
        );
        let small = (width * 0.42).round();
        let (picture, words) = self.side_preview();
        side = side.push(
            row![
                container(picture)
                    .width(small)
                    .height((small * 9.0 / 16.0).round()),
                column(words).spacing(4).width(Fill),
            ]
            .spacing(12),
        );
        if self.stage.preview.is_some() {
            for act in self.preview_acts(Length::Fill) {
                side = side.push(act);
            }
        }
        for problem in self.problems() {
            side = side.push(text(problem).size(META).color(p.error));
        }
        scrolling(side.width(width))
            .width(width)
            .height(Fill)
            .into()
    }

    /// The show's clock over the column: with a plan, how long it has run,
    /// what was planned, how it stands and when it ends, and each of its
    /// sections; with none, since when it runs.
    fn show_clock(&self, timing: &Timing) -> Element<'_, Message> {
        let p = self.palette;
        if self.plays_a_plan() {
            let plan = self.engine.0.plan();
            let mut clock = column![self.run_time_row(&plan, timing)].spacing(4);
            let colors = plan.section_colors();
            for section in timing.sections.iter().filter(|section| {
                plan.get(section.id)
                    .is_some_and(|step| step.depth() == Some(0))
            }) {
                let Some(step) = plan.get(section.id) else {
                    continue;
                };
                let (said, _) = crate::plan::pane::section_status(section);
                clock = clock.push(
                    row![
                        container(
                            single_line(step.label.clone())
                                .size(BODY)
                                .font(BOLD)
                                .color(crate::plan::pane::section_hue(p, &colors, section.id))
                        )
                        .width(Length::FillPortion(2))
                        .clip(true),
                        container(single_line(said).size(META).color(p.on_surface_variant))
                            .width(Length::FillPortion(3))
                            .clip(true),
                    ]
                    .spacing(8)
                    .padding([0, 8])
                    .align_y(Alignment::Center),
                );
            }
            return clock.into();
        }
        let since = self
            .engine
            .0
            .started()
            .and_then(|then| std::time::SystemTime::now().duration_since(then).ok())
            .unwrap_or_default();
        column![
            text("Show clock").size(META).color(p.on_surface_variant),
            row![
                text(length::clock(since)).size(22).font(BOLD),
                text("no plan, no target")
                    .size(META)
                    .color(p.on_surface_variant),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        ]
        .spacing(2)
        .padding([0, 8])
        .into()
    }

    /// What the preview's chip says, and in which colour: what Enter does
    /// to what is looked at, or that it is what the next press shows.
    fn preview_says(&self) -> (String, Tone) {
        let picked = self.searching.search.picked().is_some() && self.stage.preview.is_some();
        match (picked, self.enter_hint()) {
            (true, Some((words, true))) => (format!("highlighted · {words}"), Tone::Live),
            (true, Some((words, false))) if self.lined_up() => {
                (format!("lined up · {words}"), Tone::Selected)
            }
            (true, Some((words, false))) => (format!("highlighted · {words}"), Tone::Selected),
            _ if self.stage.preview.is_some() => ("looked at".to_string(), Tone::Selected),
            _ => (
                format!("○ next press · {}", keys::label(Op::Next)),
                Tone::Selected,
            ),
        }
    }

    /// The preview's picture and the words beside it: what is looked at,
    /// else what the next press shows.
    fn side_preview(&self) -> (Element<'_, Message>, Vec<Element<'_, Message>>) {
        let p = self.palette;
        let ring = Edge::Ring(p.primary);
        if let Some(scene) = self.stage.preview.as_ref() {
            let cued = self.cued_alone();
            return (
                self.preview_picture(cued.as_ref(), ring),
                vec![self.caption(scene)],
            );
        }
        if let Some(step) = self.cued_alone() {
            return (
                self.preview_picture(Some(&step), ring),
                vec![single_line(step.label.clone()).size(BODY).font(BOLD).into()],
            );
        }
        let title = |words: String| -> Element<'_, Message> {
            single_line(words)
                .size(BODY)
                .font(BOLD)
                .color(p.primary)
                .into()
        };
        let quiet = |words: String| -> Element<'_, Message> {
            text(words).size(META).color(p.on_surface_variant).into()
        };
        match self.next_press() {
            NextPress::Frame { unit, number } => {
                let scene = self.stage.picture().or(self.stage.program.as_ref());
                let picture = scene
                    .and_then(|scene| self.page_picture(scene, number.saturating_sub(1)))
                    .unwrap_or_else(|| empty_monitor(p, &format!("Next {unit}"), ring));
                let mut words = Vec::new();
                if let Some(scene) = scene {
                    words.push(title(scene.resource.title.clone()));
                }
                words.push(quiet(format!("{unit} {number}")));
                (picture, words)
            }
            NextPress::BackToPlan(_) | NextPress::BackToSlides { .. } => {
                let step = self.engine.0.off_plan();
                // The page or slide the plan was left at, where it is
                // loaded; else the step's own picture.
                let left = self.engine.0.return_point().and_then(|spot| {
                    let resource = spot.resource.as_ref()?;
                    let frame = self.frames_in(resource, None).into_iter().nth(spot.frame)?;
                    Some(super::framed(self.frame_face(frame, 240.0, 135.0), ring))
                });
                let picture = match (left, &step) {
                    (Some(left), _) => left,
                    (None, Some(step)) => self.step_picture(step, ring),
                    (None, None) => empty_monitor(p, "Back to the plan", ring),
                };
                let mut words = vec![title("Back to the plan".to_string())];
                if let Some(step) = step {
                    words.push(quiet(format!(
                        "{}{}, where you left it",
                        step.label,
                        self.left_at()
                            .map(|at| format!(" · {at}"))
                            .unwrap_or_default()
                    )));
                }
                (picture, words)
            }
            NextPress::Lift => (
                empty_monitor(p, "The black lifts", ring),
                vec![
                    title("Lift the black".to_string()),
                    quiet("back onto what was on, as it was".to_string()),
                ],
            ),
            NextPress::Counting(_) => (
                empty_monitor(p, "Counting its pages", ring),
                vec![quiet("Next waits until they are counted".to_string())],
            ),
            NextPress::PickUp => (
                empty_monitor(p, "Pick up there", ring),
                vec![title("Pick up there".to_string())],
            ),
            NextPress::Begin | NextPress::Step(_) => match self.engine.0.up_next() {
                Some(step) => (
                    self.step_picture(&step, ring),
                    vec![title(step.label.clone())],
                ),
                None => (empty_monitor(p, "The end of the plan", ring), Vec::new()),
            },
            NextPress::End => (empty_monitor(p, "The end of the plan", ring), Vec::new()),
            NextPress::Nothing => (
                empty_monitor(p, "Nothing lined up", Edge::None),
                vec![quiet(format!(
                    "Look something up: {} shows it.",
                    keys::label(Op::Enter)
                ))],
            ),
        }
    }

    /// Page or slide `n` of `scene`, small, as far as it is loaded.
    fn page_picture<'a>(&'a self, scene: &Scene, n: usize) -> Option<Element<'a, Message>> {
        let frame = self.frames_of(scene).into_iter().nth(n)?;
        Some(super::framed(
            self.frame_face(frame, 240.0, 135.0),
            Edge::Ring(self.palette.primary),
        ))
    }

    /// A page's picture or a slide drawn small, `wide` by `tall`.
    fn frame_face<'a>(&self, frame: Frame<'a>, wide: f32, tall: f32) -> Element<'a, Message> {
        match frame {
            Frame::Page(page) => iced::widget::image(page.clone())
                .width(Fill)
                .height(Fill)
                .content_fit(iced::ContentFit::Contain)
                .into(),
            Frame::Slide { body, kind, .. } => self.slide_thumbnail(body, kind, wide, tall),
        }
    }

    /// Where the plan was left for a detour, as the way back says it:
    /// "page 2 of 3", "3:12 of 5:51".
    pub(crate) fn left_at(&self) -> Option<String> {
        let spot = self.engine.0.return_point()?;
        if let Some(at) = spot.media_at(std::time::SystemTime::now()) {
            return Some(match spot.duration() {
                Some(whole) => format!("{} of {}", length::clock(at), length::clock(whole)),
                None => length::clock(at),
            });
        }
        let resource = spot.resource.as_ref()?;
        let count = self.page_count(resource)?;
        (count > 1).then(|| format!("{} {} of {count}", unit(resource), spot.frame + 1))
    }

    /// How many pages or slides `resource` has, where that is known.
    fn page_count(&self, resource: &lantern_engine::Resource) -> Option<usize> {
        if let Some(Content::Pages(pages)) = self.media.preloaded(&resource.id) {
            return Some(pages.len());
        }
        resource
            .location
            .as_text()
            .map(|body| self.slides.slides(body).len())
    }

    /// The row of what is on, open on the spine: a chip saying it is on
    /// stage (and off the plan, on a detour), its name, then its pages to
    /// click, or its player, and the undo of the take that put it there.
    pub(crate) fn spine_now(&self) -> Option<Element<'_, Message>> {
        let p = self.palette;
        let scene = self.stage.program.as_ref()?;
        let blackout = self.stage.blackout;
        let mut chips = row![match blackout {
            true => chip(p, "■ behind the black", Tone::Danger),
            false => chip(p, "● on stage", Tone::Live),
        }]
        .spacing(8)
        .align_y(Alignment::Center);
        if self.engine.0.off_plan().is_some() {
            chips = chips.push(chip(p, "off the plan", Tone::Live));
        }
        let shown = self.stage.picture().unwrap_or(scene);
        let mut about = Vec::new();
        if let Media::Frames {
            frame,
            count: Some(count),
        } = &shown.media
            && count.get() > 1
        {
            about.push(format!(
                "{} {} of {count}",
                unit(&shown.resource),
                frame + 1
            ));
        }
        about.extend(shown.resource.subtitle.iter().cloned());
        let head = row![
            chips,
            container(
                single_line(scene.resource.title.clone())
                    .size(HEADING + 4.0)
                    .font(BOLD)
                    .color(p.tertiary)
            )
            .clip(true),
            container(
                single_line(about.join(" · "))
                    .size(BODY)
                    .color(p.on_surface)
            )
            .width(Fill)
            .clip(true),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let mut body = column![head].spacing(10);
        let undo = self.undo_take_words().map(|words| {
            pill(
                p,
                &words,
                Tone::Plain,
                look::PILL_SMALL,
                Some(Message::Key {
                    op: Op::Undo,
                    only_if_empty: false,
                }),
            )
        });
        match self.page_strip(shown) {
            Some((caption, strip)) => {
                body = body.push(
                    row![
                        container(caption).width(Fill).clip(true),
                        undo.map_or_else(|| Space::new().into(), Element::from),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
                body = body.push(strip);
            }
            None => {
                let mut beside = column![].spacing(8).width(Fill);
                if let Some(timed) = scene.timed() {
                    beside = beside.push(self.transport(timed));
                }
                if let Some(undo) = undo {
                    beside = beside.push(row![Space::new().width(Fill), undo]);
                }
                body = body.push(match self.now_face(shown, blackout) {
                    Some(face) => row![face, beside].spacing(14).into(),
                    None => Element::from(beside),
                });
            }
        }
        if let Some(attachments) = self.attachments(scene) {
            body = body.push(attachments);
        }
        if let Some(back) = self.back_to_slides() {
            body = body.push(back);
        }
        Some(
            container(body)
                .padding([12, 14])
                .width(Fill)
                .style(now_card(p))
                .into(),
        )
    }

    /// The picture of what is on, when it is one page or slide: ringed
    /// as on stage, or as behind the black.
    fn now_face<'a>(&'a self, scene: &Scene, blackout: bool) -> Option<Element<'a, Message>> {
        let n = match &scene.media {
            Media::Frames { frame, .. } => *frame,
            _ => 0,
        };
        let frame = self.frames_of(scene).into_iter().nth(n)?;
        let (wide, tall) = (1.6 * PAGE, (1.6 * PAGE * 9.0 / 16.0).round());
        let ink = match blackout {
            true => self.palette.error,
            false => self.palette.tertiary,
        };
        let face = container(self.frame_face(frame, wide - 4.0, tall - 4.0))
            .center_x(wide)
            .center_y(tall)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(Color::BLACK.into()),
                border: iced::Border {
                    color: ink,
                    width: 2.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            });
        Some(face.into())
    }

    /// The pages, slides or verses of what is on, to click: the one on
    /// stage marked live, the one the next press shows marked next, and
    /// those before it shown. A click goes to it, and while the stage is
    /// black lifts the black onto it. With its caption, or `None` for
    /// what has one.
    fn page_strip<'a>(
        &'a self,
        scene: &Scene,
    ) -> Option<(Element<'a, Message>, Element<'a, Message>)> {
        let p = self.palette;
        let Media::Frames {
            frame,
            count: Some(count),
        } = &scene.media
        else {
            return None;
        };
        let (frame, count) = (*frame, count.get());
        if count < 2 {
            return None;
        }
        let blackout = self.stage.blackout;
        let next = match self.next_press() {
            NextPress::Frame { .. } => Some(frame + 1),
            _ => None,
        };
        let units = format!("{}s", unit(&scene.resource));
        let mut words = units[..1].to_uppercase() + &units[1..];
        words.push_str(match blackout {
            true => " · click one to lift the black onto it",
            false => " · click to jump",
        });
        let caption = label(p, &words);
        let frames = self.frames_of(scene);
        if frames.len() != count {
            return self.slide_strip(scene).map(|strip| (caption, strip));
        }
        let tall = (PAGE * 9.0 / 16.0).round();
        let cells = frames.into_iter().enumerate().map(|(n, frame_of)| {
            let (ink, badge, under) = if n == frame {
                match blackout {
                    true => (p.error, Some("■ black"), format!("{} · black", n + 1)),
                    false => (p.tertiary, Some("● live"), format!("{} · on stage", n + 1)),
                }
            } else if Some(n) == next {
                (p.primary, Some("○ next"), format!("○ {} · next", n + 1))
            } else if n < frame {
                (
                    Color::WHITE.scale_alpha(0.10),
                    None,
                    format!("{} · shown", n + 1),
                )
            } else {
                (Color::WHITE.scale_alpha(0.10), None, (n + 1).to_string())
            };
            let thick = if badge.is_some() { 2.0 } else { 1.0 };
            let face = container(self.frame_face(frame_of, PAGE - 4.0, tall - 4.0))
                .center_x(PAGE)
                .center_y(tall)
                .clip(true)
                .style(move |_| container::Style {
                    background: Some(Color::BLACK.into()),
                    border: iced::Border {
                        color: ink,
                        width: thick,
                        radius: 6.0.into(),
                    },
                    ..container::Style::default()
                });
            let face: Element<'_, Message> = match badge {
                Some(badge) => stack![
                    face,
                    container(
                        container(text(badge).size(BADGE).font(BOLD).color(ink))
                            .padding([1, 6])
                            .style(move |_| container::Style {
                                background: Some(Color::BLACK.scale_alpha(0.75).into()),
                                border: iced::Border {
                                    radius: 4.0.into(),
                                    ..iced::Border::default()
                                },
                                ..container::Style::default()
                            })
                    )
                    .padding(5)
                ]
                .into(),
                None => face.into(),
            };
            let mut under_row = row![
                text(under)
                    .size(META)
                    .font(if badge.is_some() { BOLD } else { MEDIUM })
                    .color(if badge.is_some() {
                        ink
                    } else {
                        p.on_surface_variant
                    })
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            if Some(n) == next {
                under_row = under_row.push(key_box(Op::Next, p.primary));
            }
            mouse_area(column![face, under_row].spacing(4).width(PAGE))
                .on_press(Message::Show(ShowMsg::GotoFrame(n)))
                .interaction(iced::mouse::Interaction::Pointer)
                .into()
        });
        let strip = row(cells).spacing(10).wrap().vertical_spacing(10);
        Some((
            caption,
            container(
                iced::widget::scrollable(strip)
                    .direction(iced::widget::scrollable::Direction::Vertical(look::slim(
                        4.0,
                    )))
                    .style(look::scrollbar),
            )
            .max_height(2.0 * (tall + 30.0) + 10.0)
            .into(),
        ))
    }

    /// The search as a row on the spine: the box, saying what Enter does
    /// there, and what it found under it while it is open.
    pub(crate) fn spine_search(&self) -> Element<'_, Message> {
        let mut found = column![self.search_box()].spacing(6);
        if self.searching.open
            && (!self.searching.search.query.trim().is_empty()
                || self.searching.search.bang().is_some())
        {
            found = found.push(container(self.results()).max_height(RESULTS_TALL));
        }
        container(found).width(Fill).padding([4, 0]).into()
    }

    /// How far the spine's list scrolls to have what is on at its reading
    /// line, from where they were last laid out.
    fn reading_offset(&self) -> Option<f32> {
        let on = self.engine.0.current_step()?.id;
        let places = self.rail.places.borrow();
        let view = places.get(&crate::plan::track::Key::SpineView)?;
        let now = places.get(&crate::plan::track::Key::Now(on))?;
        Some((now.y - view.y - READING).max(0.0))
    }

    /// Scrolls what is on to the spine's reading line, once it is laid
    /// out after the show moved on or its road was drawn again: until
    /// then it is asked again each frame, which the app's `subscription`
    /// sends while it is asked and the road is drawn
    /// ([`road_drawn`](Self::road_drawn)), motion or none. While the
    /// road isn't drawn (the plan unlocked, the settings over the panes)
    /// the ask waits, with no frames, for it to be. Outside a show of a
    /// plan, or with nothing on, there is nothing to bring to the line,
    /// and it is no longer asked: the next step reached asks again.
    pub(crate) fn keep_reading_line(&mut self) -> Task<Message> {
        if !self.service.reading {
            return Task::none();
        }
        if !self.plays_a_plan() || self.engine.0.current_step().is_none() {
            self.service.reading = false;
            return Task::none();
        }
        if !self.road_drawn() || self.reading_offset().is_none() {
            return Task::none();
        }
        self.service.reading = false;
        self.back_to_now()
    }

    /// Scrolls the spine back to what is on, at its reading line.
    pub(crate) fn back_to_now(&mut self) -> Task<Message> {
        match self.reading_offset() {
            Some(y) => iced::widget::operation::scroll_to(
                crate::plan::pane::ROWS,
                iced::widget::scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ),
            None => Task::none(),
        }
    }

    /// "Back to now · Home", over the spine, while it is scrolled away
    /// from what is on.
    pub(crate) fn back_to_now_button(&self) -> Option<Element<'_, Message>> {
        let p = self.palette;
        let at = self.reading_offset()?;
        if (self.plan_scrolled - at).abs() < AWAY {
            return None;
        }
        Some(
            container(look::behind(
                pill(
                    p,
                    &keys::with_key("Back to now", Op::PickFirst),
                    Tone::Live,
                    look::PILL_SMALL,
                    Some(Message::Mode(ModeMsg::BackToNow)),
                ),
                look::PILL_SMALL / 2.0,
                look::floating_glass(p),
            ))
            .align_right(Fill)
            .padding([8, 16])
            .into(),
        )
    }

    /// What the plan keeps ready outside its order, along the foot of the
    /// spine: each pressed is lined up, as a result is.
    pub(crate) fn standby_bar(&self, plan: &lantern_engine::Plan) -> Option<Element<'_, Message>> {
        let p = self.palette;
        if plan.standby.is_empty() {
            return None;
        }
        let lined = self.standby_lined_up();
        let mut bar = row![label(p, "Standby")]
            .spacing(14)
            .align_y(Alignment::Center);
        for (at, resource) in plan.standby.iter().enumerate() {
            let tone = match lined == Some(at) {
                true => Tone::Selected,
                false => Tone::Plain,
            };
            bar = bar.push(
                button(
                    row![
                        self.thumbnail(resource, 52.0),
                        container(single_line(resource.title.clone()).size(BODY))
                            .max_width(180)
                            .clip(true),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([4, 8])
                .on_press(Message::Pointer(crate::handlers::PointerMsg::Click(
                    crate::Clicked::Standby(resource.id.clone()),
                )))
                .style(look::row(p, tone)),
            );
        }
        bar = bar.push(Space::new().width(Fill)).push(
            text(format!(
                "{} lines one up · {} keeps a result",
                keys::label(Op::Enter),
                keys::label(Op::Standby)
            ))
            .size(META)
            .color(p.on_surface_variant),
        );
        Some(
            container(iced::widget::scrollable(bar).direction(
                iced::widget::scrollable::Direction::Horizontal(look::slim(4.0)),
            ))
            .padding([10, 16])
            .width(Fill)
            .style(move |_| container::Style {
                background: Some(p.surface.into()),
                ..container::Style::default()
            })
            .into(),
        )
    }

    /// Whether what is on is a slot for searching, waiting for what is
    /// asked for: Enter there puts a result straight on.
    pub(crate) fn slot_waits(&self) -> bool {
        self.plays_a_plan() && self.engine.0.on_enter() == lantern_engine::Enter::Show
    }

    /// What sits on the spine under the step that is on: on a detour,
    /// what is on now, the search and the way back; inside a slot for
    /// searching, nothing more (the search is in the step); otherwise
    /// what is lined up and the search. Then what the next press does.
    pub(crate) fn spine_after_on(&self) -> Element<'_, Message> {
        let mut after = column![].spacing(8);
        let detour = self.engine.0.off_plan().is_some();
        if detour && let Some(now) = self.spine_now() {
            after = after.push(now);
        }
        if !self.slot_waits() || detour {
            if let Some(lined) = self.spine_lined_up() {
                after = after.push(lined);
            }
            after = after.push(self.spine_search());
        }
        if let Some(back) = self.spine_back() {
            after = after.push(back);
        }
        if let Some(line) = self.next_line() {
            after = after.push(line);
        }
        after.into()
    }

    /// What the next press (PgDn, Space, a clicker) does, in words, as a
    /// button that does it. Not where the spine marks it already: the
    /// next page in the strip of what is on, the next step with its ring,
    /// the way back to the plan as its own row.
    pub(crate) fn next_line(&self) -> Option<Element<'_, Message>> {
        let p = self.palette;
        let press = self.next_press();
        let said = match &press {
            NextPress::Frame { .. } if self.stage.program.is_some() => return None,
            NextPress::Step(_) | NextPress::BackToPlan(_) => return None,
            NextPress::PickUp => "puts back what was on, where it was".to_string(),
            NextPress::Begin => match self.engine.0.up_next() {
                Some(step) => format!("begins the plan with {}", step.label),
                None => "begins the plan".to_string(),
            },
            NextPress::Lift => "only lifts the black, onto what was on".to_string(),
            NextPress::Counting(_) => "waits until the pages are counted".to_string(),
            NextPress::BackToSlides { slide, .. } => format!("back to slide {slide}"),
            NextPress::Frame { unit, number } => format!("{unit} {number}"),
            NextPress::End => "ends the plan".to_string(),
            NextPress::Nothing => match self.stage.program.as_ref() {
                Some(scene) => format!("nothing lined up: it stays on {}", scene.resource.title),
                None => "nothing lined up".to_string(),
            },
        };
        let (label, moves) = self.next_label();
        Some(
            row![
                text("○ Next press").size(META).font(BOLD).color(p.primary),
                container(single_line(said).size(META).color(p.on_surface))
                    .width(Fill)
                    .clip(true),
                pill(
                    p,
                    &label,
                    Tone::Selected,
                    look::PILL_SMALL,
                    moves.then_some(Message::Key {
                        op: Op::Next,
                        only_if_empty: false,
                    }),
                ),
            ]
            .spacing(10)
            .padding([0, 10])
            .align_y(Alignment::Center)
            .into(),
        )
    }

    /// What the search would put on, there, as its placeholder says: on
    /// the spine the box says where a take goes.
    pub(crate) fn spine_placeholder(&self) -> String {
        if !self.plays_a_plan() {
            return "Look something up to show it".to_string();
        }
        match self.engine.0.on_enter() {
            lantern_engine::Enter::Show => "Search for this step: it goes straight on".to_string(),
            lantern_engine::Enter::LineUp if self.engine.0.off_plan().is_some() => {
                "Type to show something more; it joins this detour".to_string()
            }
            lantern_engine::Enter::LineUp => "Type to show something off the plan".to_string(),
        }
    }

    /// A search result lined up while a plan plays: on the spine as a
    /// row of its own, a dashed ring on the line, waiting for Enter while
    /// the next press goes on with the plan.
    pub(crate) fn spine_lined_up(&self) -> Option<Element<'_, Message>> {
        let p = self.palette;
        if !self.plays_a_plan() || !self.lined_up() {
            return None;
        }
        let scene = self.stage.preview.as_ref()?;
        let (words, _) = self.enter_hint()?;
        let ring =
            crate::ui::drawn::dashed(container(Space::new().width(14).height(14)), p.primary, 7.0);
        let body = row![
            ring,
            column![
                single_line(format!("{} · off the plan", scene.resource.title))
                    .size(BODY)
                    .font(BOLD)
                    .color(p.primary),
                text(format!(
                    "in the preview, not on the projector · {} drops it",
                    keys::label(Op::ClearSearch)
                ))
                .size(META)
                .color(p.on_surface_variant),
            ]
            .spacing(2)
            .width(Fill),
            chip(p, &words, Tone::Selected),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        Some(
            container(body)
                .padding([8, 12])
                .width(Fill)
                .style(outlined(p, p.primary, 0.06))
                .into(),
        )
    }

    /// On a detour, the way back to the plan: where it was left, as a
    /// row with the next press's mark when the next press takes it, and
    /// a button whenever it doesn't yet.
    pub(crate) fn spine_back(&self) -> Option<Element<'_, Message>> {
        let p = self.palette;
        let step = self.engine.0.off_plan()?;
        let next = matches!(self.next_press(), NextPress::BackToPlan(_));
        let at = self.left_at();
        let title = match &at {
            Some(at) => format!("Back to the plan: {}, {at}", step.label),
            None => format!("Back to the plan: {}", step.label),
        };
        let ring = container(Space::new().width(12).height(12)).style(move |_| container::Style {
            border: iced::Border {
                color: p.primary,
                width: 2.0,
                radius: 6.0.into(),
            },
            ..container::Style::default()
        });
        let mut words = row![
            ring,
            look::icon(Icon::Undo, 16.0, p.primary),
            column![
                single_line(title).size(BODY).font(BOLD).color(p.primary),
                text("exactly where you left it")
                    .size(META)
                    .color(p.on_surface_variant),
            ]
            .spacing(2)
            .width(Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if next {
            words = words.push(
                row![
                    text("○ next press").size(META).font(BOLD).color(p.primary),
                    key_box(Op::Next, p.primary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        let back = button(words)
            .padding([8, 12])
            .width(Fill)
            .on_press(Message::Show(ShowMsg::Resume))
            .style(look::row(p, Tone::Selected));
        Some(back.into())
    }

    /// The row on the spine of the step the plan was left at for a
    /// detour, under its name: where, and that its place is kept.
    pub(crate) fn left_words(&self) -> Option<String> {
        self.engine.0.off_plan()?;
        Some(match self.left_at() {
            Some(at) => format!("left at {at} · its place is kept"),
            None => "left for a detour · its place is kept".to_string(),
        })
    }

    /// The spine of a show with no plan: what was shown, each a row with
    /// its time on the line; what is on, open; and the search under it,
    /// where the next thing shown goes on. Over it, how many were shown
    /// and the button that keeps them as a plan.
    pub(crate) fn session_pane(&self) -> Element<'_, Message> {
        let p = self.palette;
        let takes = self.engine.0.takes();
        let on = self.stage.program.as_ref().map(|scene| &scene.resource);
        let line = p.outline.scale_alpha(0.6);
        let mut list = column![].spacing(2);
        let last_on = takes
            .last()
            .is_some_and(|entry| on.is_some_and(|on| on.shows_same(&entry.resource)));
        let before = match last_on {
            true => &takes[..takes.len() - 1],
            false => &takes[..],
        };
        for entry in before {
            let at = chrono::DateTime::<chrono::Local>::from(entry.at)
                .format("%H:%M")
                .to_string();
            list = list.push(
                row![
                    container(text(at).size(META).color(p.on_surface_variant))
                        .align_right(44)
                        .center_y(34),
                    line_dot(line, p.outline, true, 17.0),
                    look::icon(Icon::of(&entry.resource.kind), 14.0, p.on_surface_variant),
                    container(
                        single_line(entry.resource.title.clone())
                            .size(BODY)
                            .color(p.on_surface_variant)
                    )
                    .width(Fill)
                    .clip(true),
                ]
                .spacing(10)
                .height(34)
                .align_y(Alignment::Center),
            );
        }
        if let Some(now) = self.spine_now() {
            let at = takes
                .last()
                .filter(|_| last_on)
                .map_or_else(String::new, |entry| {
                    chrono::DateTime::<chrono::Local>::from(entry.at)
                        .format("%H:%M")
                        .to_string()
                });
            list = list.push(
                row![
                    container(text(at).size(META).font(BOLD).color(p.tertiary))
                        .align_right(44)
                        .padding(iced::Padding::default().top(14.0)),
                    line_dot(line, p.tertiary, false, 22.0),
                    now,
                ]
                .spacing(10),
            );
        }
        list = list.push(
            row![
                container(text("add").size(META).color(p.on_surface_variant))
                    .align_right(44)
                    .padding(iced::Padding::default().top(14.0)),
                line_only(line),
                self.spine_search(),
            ]
            .spacing(10),
        );
        if let Some(next) = self.next_line() {
            list = list.push(
                row![Space::new().width(44), line_only(line), next]
                    .spacing(10)
                    .height(Length::Shrink),
            );
        }
        if takes.is_empty() {
            list = list.push(
                row![
                    Space::new().width(44),
                    line_only(line),
                    container(
                        text(format!(
                            "Nothing shown yet. Look something up and press {}: it goes straight on.",
                            keys::label(Op::Enter)
                        ))
                        .size(META)
                        .color(p.on_surface_variant)
                    )
                    .padding([8, 0])
                    .width(Fill),
                ]
                .spacing(10)
                .height(Length::Shrink),
            );
        }
        let count = takes.len();
        let head = row![
            label(p, &format!("The show · {count} shown")),
            Space::new().width(Fill),
            pill(
                p,
                &keys::with_key("Keep it as a plan", Op::Save),
                Tone::Selected,
                look::PILL_SMALL,
                (count > 0).then_some(Message::Mode(ModeMsg::SaveSession)),
            ),
        ]
        .padding(iced::Padding::default().left(62.0))
        .align_y(Alignment::Center);
        let body: Element<'_, Message> = match self.plans_listed() {
            Some(entries) => self.spine_plans(entries),
            // Held at its end, where what is on and the search are, as
            // what was shown grows over them.
            None => scrolling(list).anchor_bottom().height(Fill).into(),
        };
        let pane = column![self.mode_note(), head, body]
            .spacing(10)
            .padding([16, 16])
            .height(Fill);
        stack![pane, self.refusal_over()]
            .width(Fill)
            .height(Fill)
            .into()
    }

    /// The plans to play, on the spine where a show with no plan would go
    /// on (Ctrl+O): the one open in Plan first, then the templates and
    /// the rest as the list has them. Enter or a click plays the one
    /// picked; it waits at its first step, and what is on the projector
    /// stays until then.
    fn spine_plans<'a>(&'a self, entries: &'a [crate::plan::files::Entry]) -> Element<'a, Message> {
        let p = self.palette;
        let mut list = column![].spacing(2);
        for entry in self.plan_files.plans.listed(entries, true) {
            let picked = self.plan_files.list_pick.as_ref() == Some(&entry.path);
            let (title, about, readable) = match &entry.summary {
                Ok(summary) => (
                    summary.title.clone(),
                    match summary.template {
                        true => "template: a new plan from it plays".to_string(),
                        false => crate::plan::pane::count(summary.steps, "step"),
                    },
                    true,
                ),
                Err(why) => (
                    entry
                        .path
                        .file_stem()
                        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned()),
                    why.clone(),
                    false,
                ),
            };
            let mut line = row![
                look::icon(Icon::Play, 14.0, p.primary),
                container(single_line(title.clone()).size(BODY).font(BOLD))
                    .width(Length::FillPortion(3))
                    .clip(true),
                container(single_line(about).size(META).color(p.on_surface_variant))
                    .width(Length::FillPortion(2))
                    .clip(true),
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            if picked {
                line = line.push(chip(
                    p,
                    &format!("Play {title} · {}", keys::label(Op::Enter)),
                    Tone::Selected,
                ));
            }
            let play = readable.then(|| {
                Message::PlanFiles(crate::plan::files::PlanFilesMsg::Open(entry.path.clone()))
            });
            list = list.push(
                button(line)
                    .padding([8, 12])
                    .width(Fill)
                    .on_press_maybe(play)
                    .style(look::row(
                        p,
                        if picked { Tone::Selected } else { Tone::Plain },
                    )),
            );
        }
        let head = row![
            chip(p, &keys::with_key("Plans", Op::Open), Tone::Selected),
            text(format!(
                "Pick one to play: it waits at its first step. {} goes back.",
                keys::label(Op::ClearSearch)
            ))
            .size(META)
            .color(p.on_surface_variant),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        column![head, scrolling(list).height(Fill)]
            .spacing(10)
            .padding(iced::Padding::default().left(62.0))
            .height(Fill)
            .into()
    }

    /// A step that is a slot for searching, while it is on and nothing
    /// was shown from it yet: open on the spine with the search inside it.
    pub(crate) fn spine_slot(&self, step: &Step) -> Element<'_, Message> {
        let p = self.palette;
        let hold = self.stage.program.as_ref().map_or_else(
            || "Until then the projector stays as it is.".to_string(),
            |scene| format!("Until then the projector holds {}.", scene.resource.title),
        );
        let body = column![
            row![
                chip(p, "● this step · free search", Tone::Live),
                container(
                    single_line(step.label.clone())
                        .size(HEADING + 4.0)
                        .font(BOLD)
                        .color(p.tertiary)
                )
                .clip(true),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            text(format!(
                "The slot is for searching: pick what is asked for and {} puts it straight on. {hold}",
                keys::label(Op::Enter)
            ))
            .size(BODY),
            self.search_box(),
        ]
        .spacing(10);
        let mut body = body;
        if self.searching.open
            && (!self.searching.search.query.trim().is_empty()
                || self.searching.search.bang().is_some())
        {
            body = body.push(container(self.results()).max_height(RESULTS_TALL));
        }
        let skip = match self.next_press() {
            NextPress::Step(label) => format!(
                "with nothing picked, {} skips the slot to {label}",
                keys::label(Op::Next)
            ),
            _ => String::new(),
        };
        if !skip.is_empty() {
            body = body.push(
                row![
                    text("○ Next press").size(META).font(BOLD).color(p.primary),
                    text(skip).size(META).color(p.on_surface),
                ]
                .spacing(8),
            );
        }
        container(body)
            .padding([12, 14])
            .width(Fill)
            .style(now_card(p))
            .into()
    }
}
