//! Rehearsing: a section, or the whole plan, walked through in the
//! dashboard's preview as the service would take it, with nothing on the
//! projector.
//!
//! It follows the flow: a step that goes on stays for its length and
//! then the next comes; one that waits stays until it is moved on, as
//! it would in the service; what repeats comes round, and a shuffled
//! section comes in a drawn order. A video is a still for its length. A
//! speed runs the clock faster, so a long plan can be seen through in a
//! few minutes.
//!
//! The walk and its clock are [`lantern_engine::Rehearsal`]; here are
//! its buttons, and the plan's selection following it.

use std::time::Duration;

use iced::widget::{Space, button, column, container, row, text, tooltip};
use iced::{Alignment, Element, Fill, Task};
use lantern_engine::{Rehearsal, Step, StepId};

use crate::handlers::PlanEditMsg;
use crate::mode::ModeMsg;
use crate::plan::pane;
use crate::ui::length;
use crate::ui::look::{self, BODY, BOLD, Icon, META, Tone};
use crate::ui::widgets::hinted;
use crate::{App, Message};

impl App {
    /// How long `step` stays up in a rehearsal.
    fn rehearsed_length(&self, step: &Step) -> Duration {
        Rehearsal::stays(step, self.loaded_length(step))
    }

    /// Starts rehearsing `of`, or stops if it is what is being rehearsed.
    pub(crate) fn rehearse(&mut self, of: Option<StepId>) -> Task<Message> {
        self.service.rehearsed = None;
        if self
            .service
            .rehearsal
            .take()
            .is_some_and(|was| was.of() == of)
        {
            return Task::none();
        }
        let started = Rehearsal::start(self.engine.0.plan(), of, length::now_of_day());
        let Some(first) = started
            .as_ref()
            .and_then(Rehearsal::current)
            .map(|step| step.id)
        else {
            return Task::none();
        };
        crate::log("rehearsal: starts");
        self.service.rehearsal = started;
        self.update(Message::PlanEdit(PlanEditMsg::Select(first)))
    }

    /// On to the next step now. After the last, the rehearsal is over.
    pub(crate) fn rehearse_next(&mut self) -> Task<Message> {
        let Some(rehearsal) = &mut self.service.rehearsal else {
            return Task::none();
        };
        match rehearsal.advance(length::now_of_day()) {
            Some(next) => self.update(Message::PlanEdit(PlanEditMsg::Select(next))),
            None => {
                crate::log("rehearsal: over");
                self.service.rehearsed = Some((rehearsal.of(), rehearsal.took()));
                self.service.rehearsal = None;
                Task::none()
            }
        }
    }

    /// The clock's tick: a step that goes on, its time up, goes on.
    pub(crate) fn rehearse_tick(&mut self) -> Task<Message> {
        let due = self.service.rehearsal.as_ref().is_some_and(|rehearsal| {
            rehearsal
                .current()
                .is_some_and(|step| rehearsal.due(self.rehearsed_length(step)))
        });
        match due {
            true => self.rehearse_next(),
            false => Task::none(),
        }
    }

    pub(crate) fn rehearse_pause(&mut self) {
        if let Some(rehearsal) = &mut self.service.rehearsal {
            rehearsal.toggle_pause();
        }
    }

    /// The next speed, round again after the fastest.
    pub(crate) fn rehearse_speed(&mut self) {
        if let Some(rehearsal) = &mut self.service.rehearsal {
            rehearsal.next_speed();
        }
    }

    /// How far through `step` the rehearsal is, when it is the one up.
    pub(crate) fn rehearsed_part(&self, step: StepId) -> Option<f32> {
        let rehearsal = self.service.rehearsal.as_ref()?;
        let current = rehearsal.current().filter(|current| current.id == step)?;
        Some(rehearsal.part(self.rehearsed_length(current)))
    }

    /// Under the preview: the rehearsal's buttons, how far the step is,
    /// and what comes after it; or, just over, how long it took.
    pub(crate) fn rehearsal_controls(&self) -> Option<Element<'_, Message>> {
        let p = self.palette;
        let round = |content: Element<'static, Message>, tone, about: &str, message| {
            hinted(
                p,
                button(container(content).center_x(32).center_y(32))
                    .padding(0)
                    .on_press(message)
                    .style(look::pill(p, tone)),
                about.to_string(),
                tooltip::Position::Top,
            )
        };
        let Some(rehearsal) = &self.service.rehearsal else {
            // Over: how long it really took, and the way to run it again.
            let (of, took) = self.service.rehearsed?;
            let plan = self.engine.0.plan();
            let name = match of {
                Some(id) => plan.get(id)?.label.clone(),
                None => plan.title.clone(),
            };
            return Some(
                row![
                    round(
                        look::icon(Icon::Play, 16.0, p.on_surface).into(),
                        Tone::Plain,
                        "Rehearse it again",
                        Message::Mode(ModeMsg::Rehearse(of)),
                    ),
                    look::icon(Icon::Check, 16.0, p.primary),
                    container(text(name).size(BODY).wrapping(text::Wrapping::None))
                        .width(Fill)
                        .clip(true),
                    text(length::clock(took))
                        .size(META)
                        .color(p.on_surface_variant),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
            );
        };
        let step = rehearsal.current()?;
        let length = self.rehearsed_length(step);
        let up = rehearsal.up().min(length);
        let goes = rehearsal.goes_on();
        // Its time up and it waits: the way on is the lit one.
        let waiting = !goes && rehearsal.up() >= length;
        let ink = |lit: bool| if lit { p.on_primary } else { p.on_surface };
        let tone = |lit: bool| if lit { Tone::Solid } else { Tone::Plain };
        let playing = !rehearsal.paused() && !waiting;
        let controls = row![
            round(
                look::icon(
                    if rehearsal.paused() {
                        Icon::Play
                    } else {
                        Icon::Pause
                    },
                    16.0,
                    ink(playing)
                )
                .into(),
                tone(playing),
                if rehearsal.paused() {
                    "Go on rehearsing"
                } else {
                    "Pause"
                },
                Message::Mode(ModeMsg::RehearsePause),
            ),
            round(
                look::icon(Icon::SkipNext, 16.0, ink(waiting)).into(),
                tone(waiting),
                "On to the next step now",
                Message::Mode(ModeMsg::RehearseNext),
            ),
            container(pane::bar(
                p,
                up.as_secs_f32() / length.as_secs_f32(),
                p.primary,
                0.0
            ))
            .width(Fill),
            text(format!("{} / {}", length::clock(up), length::clock(length)))
                .size(META)
                .color(p.on_surface_variant),
            hinted(
                p,
                button(
                    text(format!("{}×", rehearsal.speed()))
                        .size(META)
                        .font(BOLD)
                        .color(p.primary)
                )
                .padding([4, 9])
                .on_press(Message::Mode(ModeMsg::RehearseSpeed))
                .style(look::pill(p, Tone::Plain)),
                "How fast its clock runs".to_string(),
                tooltip::Position::Top,
            ),
            round(
                look::icon(Icon::Stop, 16.0, p.on_surface).into(),
                Tone::Plain,
                "Stop rehearsing",
                Message::Mode(ModeMsg::Rehearse(rehearsal.of())),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        // What comes after it, and whether by itself.
        let after: Element<'_, Message> = match rehearsal.up_next() {
            Some(next) => row![
                look::icon(
                    if goes { Icon::Joined } else { Icon::Pause },
                    13.0,
                    p.primary
                ),
                container(
                    text(next.label.clone())
                        .size(META)
                        .color(p.on_surface_variant)
                        .wrapping(text::Wrapping::None)
                )
                .width(Fill)
                .clip(true),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
            None => Space::new().into(),
        };
        Some(column![controls, after].spacing(8).into())
    }
}
