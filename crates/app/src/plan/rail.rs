//! The rail by hand: a step's dot pulled to another step's.
//!
//! Pulled up, a loop is drawn from the step it was taken from back to
//! the one it is let go on: they come again. Pulled down, the steps
//! between go on by themselves, one into the next. Let go where it was
//! pressed, it is a click: the step goes on, or waits.
//!
//! A right click on a dot, on the line between two, or on a loop opens
//! a ring of what can be done to that one thing: only what fits it. A
//! step can come again but has no order to draw; a loop has both.

use iced::widget::{Space, button, container, pin, text, tooltip};
use iced::{Element, Length, Point, Rectangle, Size};
use lantern_engine::{FlowOf, Plan, Repeat, StepId};

use crate::handlers::{PlanEditMsg, SidePanelMsg};
use crate::plan::track;
use crate::ui::look::{self, BOLD, Icon, META};
use crate::ui::palette::Palette;
use crate::ui::widgets::hinted;
use crate::{App, Message};

/// What is done on the rail.
#[derive(Debug, Clone)]
pub enum Act {
    /// A dot was pressed. `toggle` is what a click there would make of
    /// whether the step goes on by itself, where a click may.
    Press {
        step: StepId,
        toggle: Option<bool>,
    },
    /// The line of a drawn order was pressed beside a step: pulled along
    /// from there, it draws more of the order or rubs some of it out;
    /// let go where it was pressed, the steps it holds are picked.
    PressOrder(StepId, Option<lantern_engine::SpanId>),
    /// The same for the line of a loop: pulled along, that part of the
    /// loop is rubbed out.
    PressLoop(StepId, lantern_engine::SpanId),
    /// The pointer came onto a step's rail, or left it.
    Over(StepId),
    Left(StepId),
    /// A right click: the ring of what can be done to that thing.
    Ring(RingOn),
    RingClose,
    /// A section's ring: its colours fan out round its swatch, or fold.
    Colors,
    /// From the ring: what a key does to what is selected, done to the
    /// step or section the ring is open on.
    Do(StepId, crate::keys::Op),
    /// Takes a loop away: one drawn round some steps, or how often a
    /// step, a section or the plan comes.
    Unloop(FlowOf),
    /// Takes a drawn order away: of a span drawn round some steps, of a
    /// section, or of the plan.
    Unshuffle(FlowOf),
    /// How something that comes again until a time ends when it comes.
    Ends(FlowOf, lantern_engine::Ending),
    /// Whether a step goes on by itself into the next, joined to it; or
    /// whether every step of a section or of the plan goes on.
    SetJoined(FlowOf, bool),
    /// How many times a step, a section, a span or the plan comes.
    SetRepeat(FlowOf, Repeat),
    /// Whether a section's steps, a span's or the plan's come in a drawn
    /// order.
    SetShuffle(FlowOf, bool),
    /// Gives a section the colour it is told apart by.
    SectionColor(StepId, u8),
    /// The time of day a repeat ends at, as typed in the ring that is
    /// open: it holds as soon as it reads as one.
    RepeatUntil(String),
}

/// Which way a pull has gone from the dot it began on, sideways: it
/// says which line is being drawn, as the pull goes, and can change as
/// it goes on. The lines are on the sides they are pulled to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// To the left of the dots: a loop, whichever way it runs.
    Left,
    /// Straight along the dots: up it draws a loop, down it joins.
    Along,
    /// To the right of the dots: a drawn order.
    Right,
}

/// How far to a side the pointer goes before the pull is to that side.
const ASIDE: f32 = 12.0;

/// What a ring is about. Each holds only what is that thing's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingOn {
    /// A step, by its dot.
    Dot(StepId),
    /// The line from a step to the next: goes on, or waits.
    Line(StepId),
    /// A loop's line: how often it comes. Of a loop drawn round some
    /// steps, of a section, or of the plan.
    Loop(FlowOf),
    /// A drawn order's line: of a span, a section, or the plan.
    Shuffle(FlowOf),
    /// A section, by its header: what holds for all of it.
    All(StepId),
}

/// A ring that is open, and where: round the pointer as it was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    pub on: RingOn,
    pub at: Point,
    /// A section's colours are fanned out to pick from.
    pub colors: bool,
}

/// The rail's own state: the pull and ring under way, the line picked,
/// and where its dots were drawn.
#[derive(Default)]
pub(crate) struct RailState {
    /// A step's dot held down on the rail.
    pub(crate) pull: Option<Pull>,
    /// The step whose rail the pointer is on.
    pub(crate) over: Option<StepId>,
    /// The ring open on the rail.
    pub(crate) ring: Option<Ring>,
    /// The time a repeat ends at, as typed so far.
    pub(crate) repeat_until: String,
    /// The loop or drawn order whose line was pressed last: Delete takes
    /// it away, its steps staying.
    pub(crate) line_picked: Option<lantern_engine::SpanId>,
    /// The line that was pulled where none can be: which side it was on,
    /// and from which row to which. It shakes and flashes while the
    /// refusal is said.
    pub(crate) alarm_pull: Option<(Side, usize, usize)>,
    /// Where the plan's dots and rows were when last drawn: what is
    /// laid over the list beside one of them is put there.
    pub(crate) places: track::Places,
}

/// Where a section's swatch sits on its ring, out past the inner row:
/// between the name over the ring's top button and the first of the
/// inner row, clear of both. How big it is, and how far round it its
/// colours fan out.
const SWATCH_ANGLE: f32 = -56.0;
const SWATCH_FAR: f32 = 88.0;
const SWATCH: f32 = 26.0;
const FAN_FAR: f32 = 40.0;
const FAN: f32 = 22.0;

/// How big a ring's buttons are, and the ones of its outer row.
const PETAL: f32 = 34.0;
/// How far out the buttons on a ring's left are (what is done to it,
/// its note, its pages), 45° apart: far enough that two never touch.
const LEFT: f32 = 58.0;
/// How far out a section's inner row is, on its right: what holds for
/// all of it. How far round they are from each other is worked out
/// from that, see [`apart`].
const ROW: f32 = 50.0;
/// Where a step's two are, on its right: how far out, and how far round
/// from level.
const DOT_ROW: f32 = 46.0;
const DOT_TURN: f32 = 30.0;
/// The least room between two buttons of a row.
const BETWEEN: f32 = 6.0;
/// The name beside a button: how tall it is, how much room its words
/// keep from its ends, and how far it stands off its button. It is as
/// wide as its words are, see [`name_wide`].
const NAME_TALL: f32 = 22.0;
const NAME_PAD: f32 = 8.0;
const NAME_OFF: f32 = 4.0;
/// The least room between a name and another name, or a button not its
/// own.
const CLEAR: f32 = 2.0;
/// How far a ring's buttons and names are kept in from the window's
/// sides and from the strip.
const EDGE: f32 = 8.0;
/// How tall the pills are that say how often, and how far the card
/// round the time stands off its pill.
const PILL: f32 = 30.0;
const CARD: f32 = 6.0;
/// How wide a section's card is under its ring, how far under the
/// ring's middle it hangs, and how wide the card is that says how a
/// step fades.
const CARD_WIDE: f32 = 170.0;
const UNDER: f32 = LEFT + PETAL / 2.0 + 6.0;
const FADES: f32 = 300.0;

impl App {
    /// How often `of` comes, beside the ring's repeat button: a number
    /// of times with fewer and more, until you move on, or until a time
    /// of day typed there. With a time, under it: how it ends when the
    /// time comes, and what that comes to.
    fn how_often<'a>(
        &self,
        plan: &Plan,
        of: FlowOf,
        flow: lantern_engine::Flow,
    ) -> Element<'a, Message> {
        use lantern_engine::Ending;
        // The ring keeps its colours while all under it goes dim.
        let p = self.bright;
        let ground = move |lit: bool| match lit {
            true => p.primary,
            false => crate::ui::motion::blend(p.surface_container_highest, p.on_surface, 0.1),
        };
        let ink = move |lit: bool| if lit { p.on_primary } else { p.on_surface };
        let pill = move |lit: bool| {
            move |_: &iced::Theme| container::Style {
                background: Some(ground(lit).into()),
                border: iced::Border {
                    radius: (PILL / 2.0).into(),
                    ..iced::Border::default()
                },
                shadow: iced::Shadow {
                    color: iced::Color::BLACK.scale_alpha(0.45),
                    offset: iced::Vector::new(0.0, 2.0),
                    blur_radius: 8.0,
                },
                ..container::Style::default()
            }
        };
        // A button inside a pill: no ground of its own.
        // Its words sit in the middle of its room, `wide` across, whatever
        // their shape: a minus is not a letter's height.
        let bare = move |lit: bool, words: String, wide: f32, size: f32, message: Message| {
            button(
                container(text(words).size(size).font(BOLD).color(ink(lit)))
                    .center_x(wide)
                    .center_y(PILL),
            )
            .padding(0)
            .width(wide)
            .height(PILL)
            .on_press(message)
            .style(move |_, status| button::Style {
                background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                    .then(|| p.on_surface.scale_alpha(0.12).into()),
                border: iced::Border {
                    radius: (PILL / 2.0).into(),
                    ..iced::Border::default()
                },
                ..button::Style::default()
            })
        };
        // A number of times, with fewer and more.
        let (times, counted) = match flow.repeat {
            Repeat::Times(times) => (times, true),
            _ => (2, false),
        };
        let set = |times: u16| Message::Rail(Act::SetRepeat(of, Repeat::Times(times)));
        let stepper = hinted(
            p,
            container(
                iced::widget::row![
                    bare(
                        counted,
                        "−".into(),
                        PILL,
                        look::BODY,
                        // Fewer than twice is once: no repeat at all.
                        match counted && times <= 2 {
                            true => Message::Rail(Act::Unloop(of)),
                            false => set(times.saturating_sub(1).max(2)),
                        }
                    ),
                    bare(counted, format!("×{times}"), 30.0, META, set(times)),
                    bare(
                        counted,
                        "+".into(),
                        PILL,
                        look::BODY,
                        set(times.saturating_add(1).min(99))
                    ),
                ]
                .align_y(iced::Alignment::Center),
            )
            .style(pill(counted)),
            "A number of times".to_string(),
            tooltip::Position::Top,
        );
        let forever = flow.repeat == Repeat::Forever;
        let endless = hinted(
            p,
            container(bare(
                forever,
                "∞".into(),
                PILL,
                look::HEADING,
                Message::Rail(Act::SetRepeat(of, Repeat::Forever)),
            ))
            .style(pill(forever)),
            "Until you move on".to_string(),
            tooltip::Position::Top,
        );
        // A time of day, typed here: it holds once it reads as one.
        let time = match flow.repeat {
            Repeat::Until(time) => Some(time),
            _ => None,
        };
        let shown = match (&self.rail.repeat_until, time) {
            (typed, _) if !typed.is_empty() => typed.clone(),
            (_, Some(time)) => time.to_string(),
            _ => String::new(),
        };
        let timed = time.is_some();
        let field = iced::widget::text_input("10:30", &shown)
            .on_input(|typed| Message::Rail(Act::RepeatUntil(typed)))
            .size(META)
            .font(BOLD)
            .padding(0)
            .width(40)
            .style(move |_, _| iced::widget::text_input::Style {
                background: iced::Color::TRANSPARENT.into(),
                border: iced::Border::default(),
                icon: ink(timed),
                placeholder: ink(timed).scale_alpha(0.5),
                value: ink(timed),
                selection: p.on_surface.scale_alpha(0.3),
            });
        let until = hinted(
            p,
            container(
                iced::widget::row![look::icon(Icon::Clock, 14.0, ink(timed)), field]
                    .spacing(6)
                    .align_y(iced::Alignment::Center),
            )
            .padding([0, 10])
            .center_y(PILL)
            .style(pill(timed)),
            "Until a time of day, such as 10:30".to_string(),
            tooltip::Position::Top,
        );
        // The pills sit level, with the room a card round the time takes
        // over them: the time's pill grows into that card once a time is
        // set, with what belongs to the time inside it.
        let level = |pill: Element<'a, Message>| {
            container(pill).padding(iced::Padding::default().top(CARD))
        };
        let Some(time) = time else {
            return iced::widget::row![level(stepper), level(endless), level(until)]
                .spacing(8)
                .into();
        };
        // How it ends when the time comes: there and then, with the step
        // that is on, or with the round.
        let ends = |ending: Ending, icon: Icon, about: &str| {
            let lit = flow.ends == ending;
            crate::ui::widgets::place(
                p,
                look::icon(icon, 14.0, ink(lit)),
                lit,
                6,
                about,
                Message::Rail(Act::Ends(of, ending)),
            )
        };
        let ending = crate::ui::widgets::places(
            p,
            [
                ends(
                    Ending::Sharp,
                    Icon::Stop,
                    "Ends at the time, cutting off what is on",
                ),
                ends(
                    Ending::Step,
                    Icon::SkipNext,
                    "Ends when the step that is on ends",
                ),
                ends(
                    Ending::Round,
                    Icon::Replay,
                    "Ends when once round is finished",
                ),
            ],
            PILL / 2.0,
        )
        .width(112);
        // What that comes to.
        let said = |words: String, colour: iced::Color, bold: bool| {
            text(words)
                .size(META)
                .font(if bold { BOLD } else { look::MEDIUM })
                .color(colour)
        };
        let lands = lantern_engine::timing::lands(plan, of, time, flow.ends, &|step| {
            self.loaded_length(step)
        });
        let mut readout = iced::widget::row![]
            .spacing(8)
            .align_y(iced::Alignment::Center);
        match lands.map(|lands| (lands.round, lands.ends)) {
            Some((_, Some(ends))) => {
                readout = readout
                    .push(said(format!("×{}", ends.rounds), p.primary, true))
                    .push(said(format!("ends {}", ends.at), p.on_surface, false));
                if ends.over >= std::time::Duration::from_secs(1) {
                    readout = readout.push(said(
                        format!("+{}", crate::ui::length::clock(ends.over)),
                        p.tertiary,
                        true,
                    ));
                }
                if let Some((_, into)) = ends.cut {
                    readout = readout
                        .push(look::icon(Icon::Stop, 12.0, p.tertiary))
                        .push(said(crate::ui::length::clock(into), p.tertiary, true));
                }
            }
            // No start time to count from: only how long once round is.
            Some((round, None)) => {
                readout = readout
                    .push(look::icon(Icon::Repeat, 12.0, p.on_surface_variant))
                    .push(said(crate::ui::length::clock(round), p.on_surface, false))
                    .push(said("?".into(), p.on_surface_variant, true));
            }
            None => {}
        }
        // The time's own card: the time on top, then how it ends, then
        // what that comes to.
        let card = container(
            iced::widget::column![until, ending, container(readout).padding([2, 8]),].spacing(8),
        )
        .padding(CARD)
        .style(move |_| container::Style {
            background: Some(p.surface_container.into()),
            border: iced::Border {
                radius: (PILL / 2.0 + CARD).into(),
                ..iced::Border::default()
            },
            shadow: iced::Shadow {
                color: iced::Color::BLACK.scale_alpha(0.45),
                offset: iced::Vector::new(0.0, 2.0),
                blur_radius: 10.0,
            },
            ..container::Style::default()
        });
        iced::widget::row![level(stepper), level(endless), card]
            .spacing(8)
            .into()
    }

    /// The buttons of the ring `ring`, in the order they pop out, each
    /// with where it goes round the middle: only what fits the thing the
    /// ring is about. `None` when what it was about is gone. In `p`, the
    /// ring's colours.
    fn ring_petals(&self, ring: Ring, plan: &Plan, p: Palette) -> Option<Vec<Petal>> {
        let mut petals: Vec<Petal> = Vec::new();
        let ink = |lit: bool| if lit { p.on_primary } else { p.on_surface };
        let glyph = |icon: Icon, lit: bool| -> Element<'static, Message> {
            look::icon(icon, 16.0, ink(lit)).into()
        };
        match ring.on {
            RingOn::Dot(id) => {
                let at = plan.position(id)?;
                let step = &plan.steps()[at];
                let goes = plan.goes_on(at);
                let again = step.flow.repeat != Repeat::Once;
                // Joined only to a step after it: the last has none.
                let joins = crate::plan::edit::goes_on_when(step).is_some()
                    && (goes || plan.next_step(at).is_some());
                petals.push(
                    petal(
                        -DOT_TURN,
                        DOT_ROW,
                        PETAL,
                        goes,
                        glyph(Icon::Joined, goes),
                        if goes {
                            "Goes straight on to the next step. Press to make it wait here"
                        } else {
                            "Waits here until you advance. Press to make it go straight on to the next step"
                        },
                        joins.then_some(Message::Rail(Act::SetJoined(FlowOf::Step(id), !goes))),
                    )
                    .named("Goes on"),
                );
                petals.push(
                    petal(
                        DOT_TURN,
                        DOT_ROW,
                        PETAL,
                        again,
                        glyph(Icon::Repeat, again),
                        if again {
                            "Comes again. Press for once"
                        } else {
                            "Come again"
                        },
                        Some(Message::Rail(Act::SetRepeat(
                            FlowOf::Step(id),
                            if again {
                                Repeat::Once
                            } else {
                                Repeat::Times(2)
                            },
                        ))),
                    )
                    // Once it comes again, its choices are beside it instead.
                    .named(if again { "" } else { "Repeat" }),
                );
            }
            RingOn::Line(id) => {
                let at = plan.position(id)?;
                let goes = plan.goes_on(at);
                petals.push(
                    petal(
                        -30.0,
                        44.0,
                        PETAL,
                        goes,
                        glyph(Icon::Joined, goes),
                        "Goes straight on to the next step",
                        Some(Message::Rail(Act::SetJoined(FlowOf::Step(id), true))),
                    )
                    .named("Goes on"),
                );
                petals.push(
                    petal(
                        30.0,
                        44.0,
                        PETAL,
                        !goes,
                        glyph(Icon::Pause, !goes),
                        "Waits here until you advance",
                        Some(Message::Rail(Act::SetJoined(FlowOf::Step(id), false))),
                    )
                    .named("Waits"),
                );
            }
            // A loop's line holds only how often it comes: there, by the
            // pointer, with no button of the ring to hang from.
            RingOn::Loop(of) => {
                plan.flow_of(of)
                    .filter(|flow| flow.repeat != Repeat::Once)?;
            }
            // A drawn order's line holds one thing: that it is there.
            RingOn::Shuffle(of) => {
                plan.flow_of(of).filter(|flow| flow.shuffle)?;
                petals.push(
                    petal(
                        0.0,
                        34.0,
                        PETAL,
                        true,
                        glyph(Icon::Shuffle, true),
                        "In a drawn order. Press for the plan's order",
                        Some(Message::Rail(Act::Unshuffle(of))),
                    )
                    .named("Shuffle"),
                );
            }
            // A section: what holds for all of it, the span attached to
            // it. How often it comes again is its loop's line's. The
            // three are a row on its right, as close round as they go.
            RingOn::All(of) => {
                let flow = plan.flow_of(of)?;
                let of_flow = FlowOf::from(of);
                let again = flow.repeat != Repeat::Once;
                let turn = apart(ROW, PETAL);
                petals.push(
                    petal(
                        -turn,
                        ROW,
                        PETAL,
                        flow.joined,
                        glyph(Icon::Joined, flow.joined),
                        if flow.joined {
                            "Every step in it goes straight on. Press to take that away"
                        } else {
                            "Every step in it goes straight on"
                        },
                        Some(Message::Rail(Act::SetJoined(of_flow, !flow.joined))),
                    )
                    .named("All go on"),
                );
                petals.push(
                    petal(
                        0.0,
                        ROW,
                        PETAL,
                        again,
                        glyph(Icon::Repeat, again),
                        if again {
                            "All of it comes again. Press for once"
                        } else {
                            "All of it comes again"
                        },
                        Some(match again {
                            true => Message::Rail(Act::Unloop(of_flow)),
                            false => Message::Rail(Act::SetRepeat(of_flow, Repeat::Times(2))),
                        }),
                    )
                    .named("Repeat"),
                );
                petals.push(
                    petal(
                        turn,
                        ROW,
                        PETAL,
                        flow.shuffle,
                        glyph(Icon::Shuffle, flow.shuffle),
                        if flow.shuffle {
                            "All of it in a drawn order. Press for the plan's order"
                        } else {
                            "All of it in an order drawn afresh each time"
                        },
                        Some(match flow.shuffle {
                            true => Message::Rail(Act::Unshuffle(of_flow)),
                            false => Message::Rail(Act::SetShuffle(of_flow, true)),
                        }),
                    )
                    .named("Shuffle"),
                );
            }
        }
        // A section's fill is a button of its ring, while planning.
        if let RingOn::All(id) = ring.on
            && self.service.mode == crate::mode::Mode::Plan
        {
            petals.push(
                petal(
                    90.0,
                    LEFT,
                    PETAL,
                    false,
                    glyph(Icon::Fill, false),
                    "Fill it from the library",
                    Some(Message::SidePanel(SidePanelMsg::Fill(
                        crate::plan::fill::panel::FillEdit::Open(id),
                    ))),
                )
                .named("Fill"),
            );
        }
        // A deck or a PDF opens into its pages, while planning or in a
        // service, once its pages are known.
        if let RingOn::Dot(id) = ring.on
            && let Some(resource) = crate::plan::edit::paged(plan, id)
        {
            let pages = self.media.pages(&resource.id).filter(|pages| *pages > 1);
            let words = match pages {
                Some(pages) => format!("Open it into its {pages} pages"),
                None => "Its pages are still being read".to_string(),
            };
            petals.push(
                petal(
                    90.0,
                    LEFT,
                    PETAL,
                    false,
                    glyph(Icon::Document, false),
                    &words,
                    pages
                        .filter(|_| self.can_edit())
                        .map(|_| Message::PlanEdit(PlanEditMsg::OpenPages(id))),
                )
                .named("Pages"),
            );
        }
        // A section's colour: its swatch, out past the inner row. Pressed,
        // the colours fan out round it, and one pressed is the section's.
        if let RingOn::All(id) = ring.on {
            let slot = plan
                .section_colors()
                .into_iter()
                .find(|(section, _)| *section == id)
                .map_or(0, |(_, slot)| slot);
            let mut swatch = petal(
                SWATCH_ANGLE,
                SWATCH_FAR,
                SWATCH,
                ring.colors,
                Space::new().into(),
                "Its colour",
                Some(Message::Rail(Act::Colors)),
            );
            swatch.fill = Some(p.section(slot));
            petals.push(swatch.named("Colour"));
            if ring.colors {
                let (sin, cos) = SWATCH_ANGLE.to_radians().sin_cos();
                let swatch = Point::new(SWATCH_FAR * cos, SWATCH_FAR * sin);
                for n in 0..lantern_engine::COLORS {
                    // Round the far side of the swatch, from the middle.
                    let turn = (SWATCH_ANGLE + 34.0 * (f32::from(n) - 2.5)).to_radians();
                    let at = Point::new(
                        swatch.x + FAN_FAR * turn.cos(),
                        swatch.y + FAN_FAR * turn.sin(),
                    );
                    let face: Element<'static, Message> = match n == slot {
                        true => look::icon(Icon::Check, 12.0, p.surface).into(),
                        false => Space::new().into(),
                    };
                    let mut color = petal(
                        at.y.atan2(at.x).to_degrees(),
                        at.x.hypot(at.y),
                        FAN,
                        false,
                        face,
                        "This colour",
                        Some(Message::Rail(Act::SectionColor(id, n))),
                    );
                    color.fill = Some(p.section(n));
                    petals.push(color);
                }
            }
        }
        // A step's ring and a section's have, on the left, what is done
        // to it: renamed, copied, taken away. Its note is between. Each
        // closes the ring: a name is typed in its row, a step's or a
        // section's.
        if let RingOn::Dot(id) | RingOn::All(id) = ring.on {
            let section = matches!(ring.on, RingOn::All(_));
            for (angle, icon, name, words, op) in [
                (
                    -90.0,
                    Icon::Pencil,
                    "Rename",
                    match section {
                        true => "Rename it",
                        false => "Rename it, set its length",
                    },
                    crate::keys::Op::Rename,
                ),
                (
                    -135.0,
                    Icon::Copy,
                    "Copy",
                    match section {
                        true => "A copy of all of it, after it",
                        false => "A copy of it, after it",
                    },
                    crate::keys::Op::Duplicate,
                ),
                (
                    135.0,
                    Icon::Close,
                    "Remove",
                    match section {
                        true => "Take the section away; its steps stay",
                        false => "Take it away",
                    },
                    crate::keys::Op::RemoveStep,
                ),
            ] {
                petals.push(
                    petal(
                        angle,
                        LEFT,
                        PETAL,
                        false,
                        glyph(icon, false),
                        words,
                        Some(Message::Rail(Act::Do(id, op))),
                    )
                    .named(name),
                );
            }
        }
        // Every ring has a note's place, on the left: what is noted of
        // what it is open on, opened, or a note for it made.
        let noted = match ring.on {
            RingOn::Dot(id) => Some(lantern_engine::NoteOn::Step(id)),
            RingOn::Loop(FlowOf::Span(id)) | RingOn::Shuffle(FlowOf::Span(id)) => {
                Some(lantern_engine::NoteOn::Span(id))
            }
            RingOn::Loop(FlowOf::Step(id))
            | RingOn::Shuffle(FlowOf::Step(id))
            | RingOn::All(id) => Some(lantern_engine::NoteOn::Step(id)),
            _ => None,
        };
        if let Some(on) = noted {
            let has = !plan.notes_on(on).is_empty();
            let mut note = petal(
                180.0,
                LEFT,
                PETAL,
                has,
                glyph(Icon::Note, has),
                if has { "Its note" } else { "A note on it" },
                Some(Message::PlanEdit(PlanEditMsg::NoteFor(vec![on]))),
            );
            note.seen = Some(crate::plan::track::Key::RingNote);
            petals.push(note.named("Note"));
        }
        Some(petals)
    }

    /// The ring that is open, as layers over the dashboard: something
    /// behind it to press to close it, then each of its buttons where it
    /// goes, and its name where [`lay_out`] found it room. Empty when
    /// none is open, or what it was about is gone.
    pub(crate) fn ring_layers(&self) -> Vec<Element<'_, Message>> {
        let Some(ring) = self.rail.ring else {
            return Vec::new();
        };
        // The ring keeps its colours while all under it goes dim. A
        // section's is in the section's colour.
        let plan = self.engine.0.plan();
        let p = match ring.on {
            RingOn::All(id) => {
                let hue = crate::plan::pane::section_hue(self.bright, &plan.section_colors(), id);
                crate::ui::palette::Palette {
                    primary: hue,
                    ..self.bright
                }
            }
            _ => self.bright,
        };
        let Some(petals) = self.ring_petals(ring, &plan, p) else {
            return Vec::new();
        };
        let spots: Vec<Spot> = petals.iter().map(Petal::spot).collect();
        let laid = lay_out(&spots);
        // They fan out from the middle as it opens.
        let out = self.motion.lift();
        let close = Message::Rail(Act::RingClose);
        let mut layers: Vec<Element<'_, Message>> = vec![lantern_ui::scrim(close)];
        // Kept on the window and under the strip: near an edge the ring
        // moves in, as far as its buttons and their names reach, all of
        // them in sight.
        let (wide, tall) = (
            self.windows.dashboard_size.width,
            self.windows.dashboard_size.height,
        );
        let under_strip = crate::dashboard::EDGE + crate::dashboard::STRIP;
        let reach = laid.reach;
        let top = under_strip + EDGE - reach.y;
        let (left, right) = (EDGE - reach.x, wide - EDGE - (reach.x + reach.width));
        let middle = Point::new(
            ring.at.x.clamp(left, right.max(left)),
            ring.at.y.clamp(top, (tall - 120.0).max(top)),
        );
        // What comes again, and where its button is: how often is set
        // beside it.
        let mut again_at: Option<(FlowOf, lantern_engine::Flow, Point)> = None;
        match ring.on {
            RingOn::Dot(id) => {
                let Some(step) = plan.get(id) else {
                    return Vec::new();
                };
                if step.flow.repeat != Repeat::Once {
                    let (sin, cos) = DOT_TURN.to_radians().sin_cos();
                    let at = Point::new(
                        middle.x + DOT_ROW * out * cos,
                        middle.y + DOT_ROW * out * sin,
                    );
                    again_at = Some((FlowOf::Step(id), step.flow, at));
                }
                // How it fades, under the ring and clear of its buttons:
                // in and out, a second a press.
                if matches!(step.action, lantern_engine::Action::Show { .. }) {
                    let card = container(crate::plan::pane::fade_steppers(p, step, Length::Shrink))
                        .padding([6, 12])
                        .center_x(FADES)
                        .style(move |_| container::Style {
                            background: Some(p.surface_container.into()),
                            border: iced::Border {
                                radius: (PILL / 2.0).into(),
                                ..iced::Border::default()
                            },
                            shadow: iced::Shadow {
                                color: iced::Color::BLACK.scale_alpha(0.45),
                                offset: iced::Vector::new(0.0, 2.0),
                                blur_radius: 8.0,
                            },
                            ..container::Style::default()
                        });
                    layers.push(
                        pin(card)
                            .x((middle.x - FADES / 2.0).max(8.0))
                            .y(middle.y + LEFT + PETAL / 2.0 + 4.0)
                            .into(),
                    );
                }
            }
            // A loop's line holds only how often it comes: there, by the
            // pointer, with no button of the ring to hang from.
            RingOn::Loop(of) => {
                let Some(flow) = plan.flow_of(of) else {
                    return Vec::new();
                };
                layers.push(
                    pin(self.how_often(&plan, of, flow))
                        .x(middle.x + 14.0)
                        .y(middle.y - PILL / 2.0 - CARD)
                        .into(),
                );
            }
            _ => {}
        }
        // A section's ring has its card under it: its name, its times,
        // what it takes.
        let timing = self.timing();
        let card = match ring.on {
            RingOn::All(id) => plan.get(id).map(|step| {
                let section = timing.sections.iter().find(|section| section.id == id);
                self.section_card(p, &plan, step, section)
            }),
            _ => None,
        };
        // The card comes last, rising into place as the buttons settle.
        let rise = crate::ui::motion::bubble(self.motion.ring_open(), 1, 2);
        if let Some(card) = card.filter(|_| rise > 0.05) {
            let card = container(card)
                .padding([8, 12])
                .width(CARD_WIDE)
                .style(move |_| container::Style {
                    background: Some(p.surface_container.into()),
                    border: iced::Border {
                        radius: 12.0.into(),
                        ..iced::Border::default()
                    },
                    shadow: iced::Shadow {
                        color: iced::Color::BLACK.scale_alpha(0.45),
                        offset: iced::Vector::new(0.0, 2.0),
                        blur_radius: 8.0,
                    },
                    ..container::Style::default()
                });
            layers.push(
                pin(card)
                    .x((middle.x - CARD_WIDE / 2.0).max(8.0))
                    .y(middle.y + UNDER + 16.0 * (1.0 - rise))
                    .into(),
            );
        }
        if let Some((of, flow, at)) = again_at {
            let clear = (at.x + PETAL / 2.0 + 8.0).max(middle.x + 50.0 + PETAL / 2.0 + 8.0);
            layers.push(
                // Clear of the ring's buttons, level with the repeat one.
                pin(self.how_often(&plan, of, flow))
                    .x(clear)
                    .y(at.y - PILL / 2.0 - CARD)
                    .into(),
            );
            // A thin line from the repeat button to its choices: they
            // are its own.
            let from = at.x + PETAL / 2.0;
            layers.push(
                pin(
                    container(Space::new().width((clear - from).max(0.0)).height(1.5)).style(
                        move |_| {
                            container::Style::default()
                                .background(p.primary.scale_alpha(0.55 * out))
                        },
                    ),
                )
                .x(from)
                .y(at.y - 0.75)
                .into(),
            );
        }
        // They pop out one after another, like bubbles.
        let open = self.motion.ring_open();
        let count = petals.len();
        for (n, (petal, named)) in petals.into_iter().zip(laid.names).enumerate() {
            let pop = crate::ui::motion::bubble(open, n, count);
            let Petal {
                angle,
                far,
                size,
                lit,
                face,
                about,
                message,
                fill,
                seen,
                name,
            } = petal;
            let (sin, cos) = angle.to_radians().sin_cos();
            let far = far * out * pop.max(0.0);
            // It grows as it comes: a bubble, not a button sliding out.
            let size = size * (0.4 + 0.6 * pop).max(0.0);
            let shown = pop.clamp(0.0, 1.0);
            let ground = match (fill, lit) {
                (Some(fill), _) => fill,
                (None, true) => p.primary,
                (None, false) => {
                    crate::ui::motion::blend(p.surface_container_highest, p.on_surface, 0.1)
                }
            };
            // A colour's own button is ringed while its choices are open.
            let edge = match (fill, lit) {
                (Some(_), true) => iced::Border {
                    color: p.on_surface.scale_alpha(out * shown),
                    width: 2.0,
                    radius: (size / 2.0).into(),
                },
                _ => iced::Border {
                    radius: (size / 2.0).into(),
                    ..iced::Border::default()
                },
            };
            let round = button(container(face).center_x(size).center_y(size))
                .width(size)
                .height(size)
                .padding(0)
                .on_press_maybe(message)
                .style(move |_, status| button::Style {
                    background: Some(
                        match status {
                            button::Status::Hovered | button::Status::Pressed => {
                                crate::ui::motion::blend(ground, p.on_surface, 0.15)
                            }
                            _ => ground,
                        }
                        .scale_alpha(out * shown)
                        .into(),
                    ),
                    border: edge,
                    shadow: iced::Shadow {
                        color: iced::Color::BLACK.scale_alpha(0.45 * out * shown),
                        offset: iced::Vector::new(0.0, 2.0),
                        blur_radius: 8.0,
                    },
                    ..button::Style::default()
                });
            let round: Element<'_, Message> = match seen {
                Some(key) => crate::plan::track::seen(key, &self.rail.places, round),
                None => round.into(),
            };
            let (at_x, at_y) = (middle.x + far * cos, middle.y + far * sin);
            // Radiate tooltips outward away from the ring centre so they never
            // cross over inner labels or repeat controls.
            let tip_pos = if cos < -0.35 {
                tooltip::Position::Left
            } else if cos > 0.35 {
                tooltip::Position::Right
            } else if sin < 0.0 {
                tooltip::Position::Top
            } else {
                tooltip::Position::Bottom
            };
            layers.push(
                pin(hinted(p, round, about, tip_pos))
                    .x(at_x - size / 2.0)
                    .y(at_y - size / 2.0)
                    .into(),
            );
            // Its name, once it is out, where it was found room: as wide
            // as its words on one line, which never break.
            if let Some((name, at)) = name.zip(named).filter(|_| pop > 0.95) {
                let words = text(name)
                    .size(META)
                    .font(BOLD)
                    .color(p.on_surface)
                    .wrapping(iced::advanced::text::Wrapping::None);
                let tag = container(
                    container(words)
                        .padding([2.0, NAME_PAD])
                        .style(look::tip(p)),
                )
                .center_x(at.width)
                .center_y(at.height);
                layers.push(pin(tag).x(middle.x + at.x).y(middle.y + at.y).into());
            }
        }
        layers
    }
}

/// How far round from each other, in degrees, the buttons of a row are:
/// `size` big and `far` out, as close as leaves [`BETWEEN`] between two.
fn apart(far: f32, size: f32) -> f32 {
    let half = ((size + BETWEEN) / (2.0 * far)).min(1.0);
    (2.0 * half.asin()).to_degrees()
}

/// How wide the name `name` is beside its button: its words as they are
/// drawn, on one line, and the room at their ends.
fn name_wide(name: &str) -> f32 {
    use iced::advanced::text::{self, Paragraph as _};
    let line = iced::advanced::graphics::text::Paragraph::with_text(text::Text {
        content: name,
        bounds: Size::new(f32::INFINITY, f32::INFINITY),
        size: iced::Pixels(META),
        line_height: text::LineHeight::default(),
        font: BOLD,
        align_x: text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::None,
    });
    (line.min_bounds().width + 2.0 * NAME_PAD).ceil()
}

/// One button of a ring as it is laid out: where it is round the middle
/// once it is out (`angle` in degrees from the right, `far` out), how
/// big, and how wide its name is, if it has one.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Spot {
    angle: f32,
    far: f32,
    size: f32,
    name: Option<f32>,
}

impl Spot {
    /// Its middle, from the ring's.
    fn at(self) -> Point {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        Point::new(self.far * cos, self.far * sin)
    }

    /// The square it is drawn in.
    fn bounds(self) -> Rectangle {
        let at = self.at();
        Rectangle::new(
            Point::new(at.x - self.size / 2.0, at.y - self.size / 2.0),
            Size::new(self.size, self.size),
        )
    }

    /// Whether it, round as it is, comes nearer `name` than [`CLEAR`].
    fn crowds(self, name: Rectangle) -> bool {
        let at = self.at();
        let nearest = Point::new(
            at.x.clamp(name.x, name.x + name.width),
            at.y.clamp(name.y, name.y + name.height),
        );
        at.distance(nearest) < self.size / 2.0 + CLEAR
    }

    /// Where its name, `wide` across, would go: on the side of it away
    /// from the middle. To the right of the ring's right, to the left of
    /// its left, over its top. Straight under the ring is where a card
    /// hangs, so the name there is to the right, let down clear of the
    /// `others` beside it.
    fn name_at(self, wide: f32, others: impl Iterator<Item = Spot>) -> Rectangle {
        let at = self.at();
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let off = self.size / 2.0 + NAME_OFF;
        let level = at.y - NAME_TALL / 2.0;
        let (x, y) = match (cos, sin) {
            (cos, _) if cos > 0.3 => (at.x + off, level),
            (cos, _) if cos < -0.3 => (at.x - off - wide, level),
            (_, sin) if sin < 0.0 => (at.x - wide / 2.0, at.y - off - NAME_TALL),
            _ => {
                let beside =
                    Rectangle::new(Point::new(at.x + off, level), Size::new(wide, NAME_TALL));
                let down = others
                    .filter(|other| other.crowds(beside))
                    .map(|other| other.at().y + other.size / 2.0 + CLEAR)
                    .fold(level, f32::max);
                (at.x + off, down)
            }
        };
        Rectangle::new(Point::new(x, y), Size::new(wide, NAME_TALL))
    }
}

/// A ring laid out: where the name of each of its buttons goes, from
/// the ring's middle, or `None` for one that has none or no room; and
/// how far the buttons and names reach, to keep them on the window.
#[derive(Debug, Clone, PartialEq)]
struct Laid {
    names: Vec<Option<Rectangle>>,
    reach: Rectangle,
}

/// Lays a ring's names out beside its buttons, see [`Spot::name_at`]. A
/// name gives way: one that would come nearer than [`CLEAR`] to a button
/// not its own, or to a name before it, is not said. No button is ever
/// under a name, and no name cut by another. (A section's ring says all
/// nine of its names; with its colours fanned out, those in their way
/// give way.)
fn lay_out(spots: &[Spot]) -> Laid {
    let mut names: Vec<Option<Rectangle>> = Vec::with_capacity(spots.len());
    for (n, spot) in spots.iter().enumerate() {
        let others = || {
            spots
                .iter()
                .enumerate()
                .filter(move |(other, _)| *other != n)
                .map(|(_, other)| *other)
        };
        let name = spot
            .name
            .map(|wide| spot.name_at(wide, others()))
            .filter(|name| {
                !others().any(|other| other.crowds(*name))
                    && !names
                        .iter()
                        .flatten()
                        .any(|taken| taken.expand(CLEAR).intersects(name))
            });
        names.push(name);
    }
    // The middle has room of its own: what hangs level with it, with no
    // button to hang from.
    let own = PILL / 2.0 + CARD;
    let middle = Rectangle::new(Point::new(-own, -own), Size::new(2.0 * own, 2.0 * own));
    let reach = spots
        .iter()
        .map(|spot| spot.bounds())
        .chain(names.iter().flatten().copied())
        .fold(middle, |reach, part| reach.union(&part));
    Laid { names, reach }
}

/// One button of a ring: where it is round the middle (`angle` in
/// degrees from the right, `far` out), how big, whether it is lit, what
/// is on it, what it says of itself, and what pressing it does.
struct Petal {
    angle: f32,
    far: f32,
    size: f32,
    lit: bool,
    face: Element<'static, Message>,
    about: String,
    message: Option<Message>,
    /// Its ground, where it is a colour.
    fill: Option<iced::Color>,
    /// The key it says its place under, for a script's pointer.
    seen: Option<crate::plan::track::Key>,
    /// What it is called, said beside it: a ring of bare glyphs says
    /// nothing until the pointer rests on one.
    name: Option<&'static str>,
}

impl Petal {
    fn named(mut self, name: &'static str) -> Self {
        self.name = Some(name).filter(|name| !name.is_empty());
        self
    }

    /// Where it goes, and how wide its name is, to be laid out.
    fn spot(&self) -> Spot {
        Spot {
            angle: self.angle,
            far: self.far,
            size: self.size,
            name: self.name.map(name_wide),
        }
    }
}

fn petal(
    angle: f32,
    far: f32,
    size: f32,
    lit: bool,
    face: Element<'static, Message>,
    about: &str,
    message: Option<Message>,
) -> Petal {
    Petal {
        angle,
        far,
        size,
        lit,
        face,
        about: about.to_string(),
        message,
        fill: None,
        seen: None,
        name: None,
    }
}

/// What letting go would do, to the rows from `first` to `last`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Would {
    /// A loop round them.
    Loop { first: usize, last: usize },
    /// Each goes on into the next.
    Join { first: usize, last: usize },
    /// They come in a drawn order.
    Shuffle { first: usize, last: usize },
    /// They leave the drawn order they are in: it is rubbed out there.
    Rub { first: usize, last: usize },
    /// Nothing: no loop or drawn order can be there, and why not.
    Not {
        first: usize,
        last: usize,
        why: lantern_engine::SpanError,
    },
}

/// Why a pull to `side` is refused, in a few words.
pub fn why_not(why: lantern_engine::SpanError, side: Side) -> &'static str {
    use lantern_engine::SpanError;
    match (why, side) {
        (SpanError::TooFew, Side::Right) => "A drawn order takes three steps or more",
        (SpanError::TooFew, _) => "A loop takes two steps or more",
        (SpanError::AcrossHeading, _) => "A drawn order can't cross a heading",
        (SpanError::HalfOver(_), Side::Right) => "It would cut another drawn order or loop in two",
        (SpanError::HalfOver(_), _) => "It would cut another loop or drawn order in two",
        (SpanError::Missing, _) => "That is no longer in the plan",
    }
}

impl Would {
    /// The rows it is about.
    pub fn rows(self) -> (usize, usize) {
        match self {
            Would::Loop { first, last }
            | Would::Join { first, last }
            | Would::Shuffle { first, last }
            | Would::Rub { first, last }
            | Would::Not { first, last, .. } => (first, last),
        }
    }
}

/// A dot held down.
#[derive(Debug, Clone, PartialEq)]
pub struct Pull {
    pub from: StepId,
    /// Which way it has gone, sideways, from where it began.
    pub side: Side,
    /// The side it keeps whichever way it goes: one begun on a line, not
    /// on a dot, is about that line.
    held: Option<Side>,
    /// The loop or drawn order whose line it began on.
    pub line: Option<lantern_engine::SpanId>,
    /// It began on a loop's line: what it goes over is rubbed out of
    /// that loop.
    pub rubs: bool,
    /// The step it was last over: it stays the one, past the rail's
    /// edge where there is no row under the pointer.
    over: Option<StepId>,
    /// What a click would do: see [`Act::Press`].
    pub toggle: Option<bool>,
    origin: Option<Point>,
    /// Where the pointer is, in the dashboard window.
    pub at: Point,
    /// Whether it has moved far enough to be a pull, not a click.
    pub moving: bool,
    /// What letting go now would do.
    pub would: Option<Would>,
}

/// How far the pointer moves before a press becomes a pull.
const SLOP: f32 = 5.0;

impl Pull {
    pub fn new(from: StepId, toggle: Option<bool>) -> Pull {
        Pull {
            from,
            side: Side::Along,
            held: None,
            line: None,
            rubs: false,
            over: None,
            toggle,
            origin: None,
            at: Point::ORIGIN,
            moving: false,
            would: None,
        }
    }

    /// A press on the line of a drawn order beside `from`: a pull from
    /// there is to that side, wherever it goes.
    pub fn on_order(from: StepId, line: Option<lantern_engine::SpanId>) -> Pull {
        Pull {
            side: Side::Right,
            held: Some(Side::Right),
            line,
            ..Pull::new(from, None)
        }
    }

    /// A press on the line of the loop `line` beside `from`: a pull from
    /// there rubs what it goes over out of that loop.
    pub fn on_loop(from: StepId, line: lantern_engine::SpanId) -> Pull {
        Pull {
            side: Side::Left,
            held: Some(Side::Left),
            line: Some(line),
            rubs: true,
            ..Pull::new(from, None)
        }
    }

    /// The pointer moved to `at`.
    pub fn to(&mut self, at: Point) {
        let origin = *self.origin.get_or_insert(at);
        self.at = at;
        if origin.distance(at) > SLOP {
            self.moving = true;
        }
        self.side = self.held.unwrap_or(match at.x - origin.x {
            aside if aside < -ASIDE => Side::Left,
            aside if aside > ASIDE => Side::Right,
            _ => Side::Along,
        });
    }

    /// Works out what letting go over `over` would do. To the left a
    /// loop, to the right a drawn order, whichever way it runs; straight
    /// along the dots, a loop back up or a join on down.
    pub fn aim(&mut self, plan: &Plan, over: Option<StepId>) {
        self.over = over.or(self.over);
        self.would = self
            .moving
            .then_some(self.over)
            .flatten()
            .filter(|over| *over != self.from)
            .and_then(|over| {
                let (from, to) = (plan.position(self.from)?, plan.position(over)?);
                if plan.steps()[to].is_section() {
                    return None;
                }
                let (first, last) = (from.min(to), from.max(to));
                let or_not = |can: Result<_, lantern_engine::SpanError>, would: Would| match can {
                    Ok(_) => would,
                    Err(why) => Would::Not { first, last, why },
                };
                Some(match self.side {
                    // An order drawn by hand: new, joined to one it
                    // meets, or rubbed out of one it is inside.
                    Side::Right => match plan.would_draw_over(self.from, over) {
                        Ok(lantern_engine::Drawn::Rubbed) => Would::Rub { first, last },
                        Ok(_) => Would::Shuffle { first, last },
                        Err(why) => Would::Not { first, last, why },
                    },
                    Side::Along if to > from => Would::Join { first, last },
                    // Begun on a loop's line: out of that loop.
                    Side::Left if self.rubs => match self.line {
                        Some(line) => or_not(
                            plan.would_rub_loop(line, self.from, over),
                            Would::Rub { first, last },
                        ),
                        None => return None,
                    },
                    // A loop drawn by hand: new, or one with a loop it
                    // takes in a part of.
                    Side::Left | Side::Along => or_not(
                        plan.would_loop_by_hand(self.from, over).map(|_| ()),
                        Would::Loop { first, last },
                    ),
                })
            });
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use iced::advanced::text::{self, Paragraph as _};
    use lantern_engine::Action;

    use super::*;
    use crate::plan::edit::NewStep;

    /// Inter, as the app loads it when it starts: a name is measured in
    /// the font it is drawn in.
    fn fonts() {
        let mut system = iced::advanced::graphics::text::font_system()
            .write()
            .expect("the font system");
        for font in look::FONTS {
            system.load_font(Cow::Borrowed(font));
        }
    }

    /// How many lines a name's words take in `room`, were they let break
    /// as they were before a name was as wide as its words.
    fn lines(name: &str, room: f32) -> f32 {
        let line_height = text::LineHeight::default();
        let set = iced::advanced::graphics::text::Paragraph::with_text(text::Text {
            content: name,
            bounds: Size::new(room, f32::INFINITY),
            size: iced::Pixels(META),
            line_height,
            font: BOLD,
            align_x: text::Alignment::Default,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::default(),
            wrapping: text::Wrapping::Word,
        });
        let line = line_height.to_absolute(iced::Pixels(META)).0;
        (set.min_bounds().height / line).round()
    }

    /// The ring of a `new` step or section, the only thing in a plan,
    /// with its colours fanned out or not: the names of its buttons,
    /// where the buttons go, and where their names do.
    fn ring_of(new: NewStep, colors: bool) -> (Vec<Option<&'static str>>, Vec<Spot>, Laid) {
        fonts();
        let home = tempfile::tempdir().unwrap();
        let mut app = crate::handlers::tests::app(home.path());
        let _ = app.update(Message::PlanEdit(PlanEditMsg::AddStep(new)));
        let id = app.selected.expect("what is added is selected");
        let on = match new {
            NewStep::Section => RingOn::All(id),
            _ => RingOn::Dot(id),
        };
        let ring = Ring {
            on,
            at: Point::new(640.0, 360.0),
            colors,
        };
        let petals = app
            .ring_petals(ring, &app.engine.0.plan(), app.bright)
            .expect("it is in the plan");
        let spots: Vec<Spot> = petals.iter().map(Petal::spot).collect();
        let laid = lay_out(&spots);
        (petals.iter().map(|petal| petal.name).collect(), spots, laid)
    }

    /// The names that are said, in the ring's order.
    fn said(names: &[Option<&'static str>], laid: &Laid) -> Vec<&'static str> {
        names
            .iter()
            .zip(&laid.names)
            .filter_map(|(name, at)| name.filter(|_| at.is_some()))
            .collect()
    }

    /// Whether `reach` takes all of `part` in, to a hair.
    fn reaches(reach: Rectangle, part: Rectangle) -> bool {
        let hair = 0.01;
        part.x >= reach.x - hair
            && part.y >= reach.y - hair
            && part.x + part.width <= reach.x + reach.width + hair
            && part.y + part.height <= reach.y + reach.height + hair
    }

    /// Nothing of a ring is in the way of anything else of it: no two
    /// buttons touch, no name is on a button or on another name, and all
    /// of it is within what the ring says it reaches.
    fn assert_clear(spots: &[Spot], laid: &Laid) {
        for (n, one) in spots.iter().enumerate() {
            for other in &spots[n + 1..] {
                assert!(
                    one.at().distance(other.at()) >= (one.size + other.size) / 2.0,
                    "two buttons touch: {one:?} and {other:?}"
                );
            }
            assert!(reaches(laid.reach, one.bounds()), "{one:?}");
        }
        let names: Vec<Rectangle> = laid.names.iter().flatten().copied().collect();
        for (n, name) in names.iter().enumerate() {
            for spot in spots {
                assert!(!spot.crowds(*name), "{name:?} is on {spot:?}");
            }
            for other in &names[n + 1..] {
                assert!(!name.intersects(other), "{name:?} is on {other:?}");
            }
            assert!(reaches(laid.reach, *name), "{name:?}");
        }
    }

    #[test]
    fn a_sections_ring_says_its_nine_names_each_on_one_line_and_none_in_anothers_way() {
        let (names, spots, laid) = ring_of(NewStep::Section, false);
        assert_eq!(
            said(&names, &laid),
            [
                "All go on",
                "Repeat",
                "Shuffle",
                "Fill",
                "Colour",
                "Rename",
                "Copy",
                "Remove",
                "Note"
            ],
            "every button of the nine has a name, and room for it"
        );
        assert_eq!(spots.len(), 9);
        for (name, at) in names.iter().zip(&laid.names) {
            let (name, at) = (name.unwrap(), at.unwrap());
            assert_eq!(at.height, NAME_TALL, "{name}");
            // As wide as its words and the room at their ends: in the
            // room its words have, they take one line.
            let room = at.width - 2.0 * NAME_PAD;
            assert_eq!(lines(name, room), 1.0, "{name} breaks in {room}");
        }
        // The room every name had once, whatever its words: the longest
        // broke in two there, over the name behind it.
        assert_eq!(lines("All go on", 50.0), 2.0);
        assert_clear(&spots, &laid);
    }

    #[test]
    fn a_sections_colours_fanned_out_are_never_under_a_name() {
        let (names, spots, laid) = ring_of(NewStep::Section, true);
        assert_eq!(spots.len(), 9 + usize::from(lantern_engine::COLORS));
        assert_clear(&spots, &laid);
        // The names in the colours' way give way; the others are said.
        let said = said(&names, &laid);
        for name in ["Repeat", "Shuffle", "Fill", "Copy", "Remove", "Note"] {
            assert!(said.contains(&name), "{name} is clear of the colours");
        }
    }

    #[test]
    fn a_steps_ring_says_all_its_names_too() {
        let (names, spots, laid) = ring_of(NewStep::BlackScreen, false);
        assert_eq!(
            said(&names, &laid),
            ["Goes on", "Repeat", "Rename", "Copy", "Remove", "Note"]
        );
        assert_clear(&spots, &laid);
    }

    #[test]
    fn a_name_goes_on_the_side_away_from_the_middle_and_gives_way_to_a_button() {
        let spot = |angle: f32, far: f32, name: Option<f32>| Spot {
            angle,
            far,
            size: PETAL,
            name,
        };
        let at = |angle: f32| {
            let laid = lay_out(&[spot(angle, LEFT, Some(40.0))]);
            laid.names[0].expect("alone, it has room")
        };
        let edge = LEFT + PETAL / 2.0 + NAME_OFF;
        // To the right of the right, to the left of the left, over the
        // top; and to the right of the one straight under.
        assert_eq!(at(0.0).x, edge);
        assert_eq!(at(180.0).x + 40.0, -edge);
        let over = at(-90.0);
        assert!((over.x + 20.0).abs() < 0.001 && (over.y + NAME_TALL + edge).abs() < 0.001);
        let under = at(90.0);
        assert!((under.x - (PETAL / 2.0 + NAME_OFF)).abs() < 0.001);
        assert!((under.y - (LEFT - NAME_TALL / 2.0)).abs() < 0.001);
        // Under the ring, beside a button of the right's row, it is let
        // down clear of that one.
        let turn = apart(ROW, PETAL);
        let row = spot(turn, ROW, None);
        let laid = lay_out(&[spot(90.0, LEFT, Some(40.0)), row]);
        let let_down = laid.names[0].expect("let down, it has room");
        assert_eq!(let_down.y, row.at().y + PETAL / 2.0 + CLEAR);
        // A button where the name would go: the name is not said, the
        // button is not hidden.
        let laid = lay_out(&[spot(0.0, LEFT, Some(40.0)), spot(0.0, LEFT + 50.0, None)]);
        assert_eq!(laid.names, [None, None]);
        // And a name where another is already: the second gives way.
        let laid = lay_out(&[spot(0.0, LEFT, Some(40.0)), spot(10.0, LEFT, Some(40.0))]);
        assert!(laid.names[0].is_some() && laid.names[1].is_none());
    }

    #[test]
    fn the_buttons_of_a_row_are_as_close_round_as_leaves_room_between_them() {
        let turn = apart(ROW, PETAL).to_radians();
        let chord = 2.0 * ROW * (turn / 2.0).sin();
        assert!((chord - (PETAL + BETWEEN)).abs() < 0.001, "{chord}");
        // Too big to be that far apart so near the middle: across from
        // each other is as far as they go.
        assert_eq!(apart(10.0, PETAL), 180.0);
    }

    #[test]
    fn the_way_a_pull_goes_says_which_line_it_draws() {
        let mut plan = Plan::new("Sabbath");
        plan.section("Music", None);
        let [a, b, c] = ["A", "B", "C"].map(|name| plan.push(name, Action::Blank));
        plan.section("Sermon", None);
        let d = plan.push("D", Action::Blank);
        let x = 100.0;
        let pull = |from, to: (f32, f32), over| {
            let mut pull = Pull::new(from, Some(true));
            pull.to(Point::new(x, 100.0));
            pull.aim(&plan, over);
            assert_eq!(pull.would, None, "not moved yet: a click");
            pull.to(Point::new(to.0, to.1));
            pull.aim(&plan, over);
            pull
        };
        // Straight up from C to A: a loop. Back on itself, nothing.
        let mut up = pull(c, (x, 40.0), Some(a));
        assert_eq!(up.would, Some(Would::Loop { first: 1, last: 3 }));
        up.aim(&plan, Some(c));
        assert_eq!(up.would, None);
        // Straight down from A to C: A and B go on.
        assert_eq!(
            pull(a, (x, 160.0), Some(c)).would,
            Some(Would::Join { first: 1, last: 3 })
        );
        // Down and to the left: a loop all the same.
        assert_eq!(
            pull(a, (x - 20.0, 160.0), Some(c)).would,
            Some(Would::Loop { first: 1, last: 3 })
        );
        // To the right, up or down: a drawn order; over two, none.
        assert_eq!(
            pull(a, (x + 20.0, 160.0), Some(c)).would,
            Some(Would::Shuffle { first: 1, last: 3 })
        );
        assert_eq!(
            pull(c, (x + 20.0, 40.0), Some(a)).would,
            Some(Would::Shuffle { first: 1, last: 3 })
        );
        assert_eq!(
            pull(a, (x + 20.0, 130.0), Some(b)).would,
            Some(Would::Not {
                first: 1,
                last: 2,
                why: lantern_engine::SpanError::TooFew
            })
        );
        // It changes as it goes: back to the middle, down is a join again.
        let mut wandering = pull(a, (x + 20.0, 160.0), Some(c));
        wandering.to(Point::new(x + 2.0, 160.0));
        wandering.aim(&plan, Some(c));
        assert_eq!(wandering.would, Some(Would::Join { first: 1, last: 3 }));
        // Past the rail's edge, with no row under the pointer, it is
        // still over the last one it was.
        wandering.to(Point::new(x - 40.0, 160.0));
        wandering.aim(&plan, None);
        assert_eq!(wandering.would, Some(Would::Loop { first: 1, last: 3 }));
        // From D up to B, across Sermon's heading: a loop goes there, a
        // drawn order does not.
        assert_eq!(
            pull(d, (x, 60.0), Some(b)).would,
            Some(Would::Loop { first: 2, last: 5 })
        );
        plan.push("E", Action::Blank);
        let pull = |from, to: (f32, f32), over| {
            let mut pull = Pull::new(from, Some(true));
            pull.to(Point::new(x, 100.0));
            pull.to(Point::new(to.0, to.1));
            pull.aim(&plan, over);
            pull
        };
        assert_eq!(
            pull(d, (x + 20.0, 60.0), Some(a)).would,
            Some(Would::Not {
                first: 1,
                last: 5,
                why: lantern_engine::SpanError::AcrossHeading
            })
        );
    }
}
