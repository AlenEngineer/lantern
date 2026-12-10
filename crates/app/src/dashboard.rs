//! The operator's window: a strip across the top (the plan, the service's
//! time, the tools), and under it three panes that each mode lays out (see
//! [`Layout::of`]). While planning: the library, the plan and the preview,
//! told apart by brightness. In a run: the plan, the stage (what the
//! audience sees) and beside it what's next, as panes of one card. The
//! search drops from the strip as a panel.

use std::time::{Duration, SystemTime};

use iced::widget::{
    Space, button, column, container, image, pin, row, scrollable, slider, stack, text, text_input,
    tooltip,
};
use iced::{Alignment, Color, Element, Fill, Length};
use lantern_engine::{
    Action, Bang, Media, Playback, Resource, Scene, Scope, Step, StepId, Timed, Timing,
};

use crate::handlers::{FeedMsg, PlanEditMsg, PointerMsg, SidePanelMsg};
use crate::keys::{self, Op};
use crate::library::search::SearchMsg;
use crate::library::search::{Group, Live, supported};
use crate::media::youtube::YoutubeVideo;
use crate::mode::{ModeMsg, ShowMsg};
use crate::own::{OWN_SOURCES, TEXT_BANG};
use crate::plan::pane::{
    Facts, Says, Under, item_facts, section_hue, section_status, step_facts, under_name,
};
use crate::plan::sources::CardAt;
use crate::run::ready::{self, Issue, Level};
use crate::stage;
use crate::stage::Content;
use crate::ui::length;
use crate::ui::look::{
    self, BODY, BOLD, Edge, HEADING, Icon, MEDIUM, META, PILL, PILL_SMALL, Tone,
};
use crate::ui::palette::Palette;
use crate::ui::widgets::{caption, chip, hinted, pill, primary_cta, rule, scrolling, single_line};
use crate::windows::WindowMsg;
use crate::{App, Clicked, Message};

pub const SEARCH_BOX: &str = "search";
pub const RESULTS: &str = "results";
/// The id of the preview while planning, to scroll it.
pub const PREVIEW: &str = "plan-preview";
/// The room under the last of a pane that scrolls, so scrolled to its
/// end it stands clear of the pane's foot.
pub(crate) const SCROLL_FOOT: f32 = 12.0;
pub const NAME_BOX: &str = "plan-name";
/// The field for the path of a plan to import.
pub const IMPORT_BOX: &str = "plan-import";

/// A side pane dragged to a width stays between these, and leaves the
/// centre at least its own.
const PANE_LEAST: f32 = 200.0;
const PANE_MOST: f32 = 560.0;
const CENTRE_LEAST: f32 = 320.0;
/// How wide the line between panes is to the pointer.
/// How far short of a card's top and foot the line between two of its
/// panes stops.
/// About how wide the strip's right end is (search, the stage window,
/// blackout, settings and what isn't ready): the plan's part of the strip
/// leaves it this.
const STRIP_RIGHT: f32 = 380.0;
/// About how wide the middle of the strip is while the stage is in use:
/// the modes, and in a run the way out of it.
const STRIP_MIDDLE: f32 = 340.0;
/// About how wide a bang's button in the strip is, with the room after it.
const STRIP_BANG: f32 = 40.0;
/// How wide one of the strip's icon buttons is: its icon and padding.
const TOOL: f32 = 39.0;
/// The way to show the plan, in the strip while planning.
const START: &str = "Play the plan";
/// [`START`] once pressed: the start is armed, and asked again it starts.
/// No wider than it, so the strip keeps its places.
const AGAIN_TO_START: &str = "Again to play";
/// Blackout's button while the projector is black.
const BLACKOUT_ON: &str = "● Blackout ON";
/// How wide Blackout's button is, on or off: as wide as it is on.
const BLACKOUT_WIDE: f32 = 150.0;

const SEAM_INSET: f32 = 20.0;

const SEAM_GRIP: f32 = 10.0;
/// The window's padding, the gap between its cards, a card's padding, and
/// the strip's height.
pub(crate) const EDGE: f32 = 12.0;
const GAP: f32 = 10.0;
const CARD_PADDING: f32 = 16.0;
pub(crate) const STRIP: f32 = 48.0;
/// How wide the search panel is, where the window has the room.
const SEARCH_PANEL: f32 = 460.0;
/// The least the search panel is where it lies over the plan: all of it
/// in a run, its edge while planning in a window too narrow for both.
const SEARCH_LEAST: f32 = 300.0;
/// How far in from the card's edge the search starts in a run.
const RUN_SEARCH_INSET: f32 = 6.0;
/// The least the plan keeps while planning with the search open: its
/// rows' pictures, names and lengths, whole. The search narrows first,
/// and then lies over the plan's edge rather than squeeze its rows.
const PLAN_LEAST: f32 = 380.0;

/// What a bang's tip says: who answers it, and how to type it.
pub(crate) fn bang_about(bang: &Bang) -> String {
    format!("{} · !{}", bang.sources.join(", "), bang.bang)
}

/// A side pane, by the side it's on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// What a pane under the strip shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pane {
    /// The plan's steps.
    Plan,
    /// In Live, where the plan would be: what was shown.
    Session,
    /// What the audience sees, large.
    Stage,
    /// In a run, beside the stage: what is picked, else what comes next.
    Next,
    /// In Live, beside the stage: what is picked, while something is.
    Picked,
    /// The library, and the lenses on what is selected.
    Library,
    /// While planning: what is selected or picked, as it will look.
    Preview,
}

impl Pane {
    /// The room round what it shows. The plan and the session list pad
    /// their own rows.
    fn padding(self) -> f32 {
        match self {
            Pane::Plan | Pane::Session => 0.0,
            _ => CARD_PADDING,
        }
    }
}

/// A pane at one side: how wide it is with room to spare, the least it
/// narrows to, and the name a width it's dragged to is kept under.
#[derive(Debug, Clone, Copy)]
struct Beside {
    pane: Pane,
    full: f32,
    least: f32,
    kept: &'static str,
}

/// What tells the panes apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Apart {
    /// They are panes of one card, with a line under the strip and
    /// room between each two.
    Lines,
    /// The sides are the window's own ground, run to its edges, and the
    /// centre the one brighter surface on it: no card, line or frame, and
    /// the strip floats on the ground.
    Brightness,
}

impl Apart {
    /// How far the panes are kept in from the window's edges.
    fn frame(self) -> f32 {
        match self {
            Apart::Lines => EDGE,
            Apart::Brightness => 0.0,
        }
    }

    /// The window's ground.
    fn window(self, p: Palette, see_through: f32) -> Color {
        match self {
            Apart::Lines => look::window_colour(p, see_through),
            Apart::Brightness => look::margin_colour(p, see_through),
        }
    }

    /// The centre's own ground. On a card it has none.
    fn page(self, p: Palette, see_through: f32) -> Option<Color> {
        match self {
            Apart::Lines => None,
            Apart::Brightness => Some(look::page_colour(p, see_through)),
        }
    }
}

/// What the strip holds round the modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Strip {
    /// Planning. Nothing reaches the projector, so there is no Blackout:
    /// the way into a service ends the tools. The plan's name opens the
    /// list of plans and has the plan's facts beside it, and the modes are
    /// over the middle of the plan.
    Planning,
    /// The stage is in use: Blackout ends the tools. The modes start over
    /// the stage, and the plan's name, or Lantern's, is over the pane
    /// beside it.
    Showing,
}

/// The panes under the strip in one mode, left to right: one at each side
/// with its own width, and the centre with what they leave.
#[derive(Debug, Clone, Copy)]
struct Layout {
    left: Beside,
    centre: Pane,
    right: Beside,
    /// What the centre keeps before the sides narrow.
    room: f32,
    apart: Apart,
    strip: Strip,
}

impl Layout {
    /// Each mode's panes. While planning, things come from the library on
    /// the left, go into the plan, and come out on the stage on the right.
    /// In a show of a plan, `planned`, the plan is beside the stage it
    /// drives; with none, what was shown is.
    fn of(mode: crate::mode::Mode, planned: bool) -> Layout {
        // "plan" and "stage" are the names layouts were kept under before
        // each pane had its own.
        let running = |left: Pane, right: Pane| Layout {
            left: Beside {
                pane: left,
                full: 340.0,
                least: 280.0,
                kept: "plan",
            },
            centre: Pane::Stage,
            right: Beside {
                pane: right,
                full: 280.0,
                least: 220.0,
                kept: "stage",
            },
            room: 560.0,
            apart: Apart::Lines,
            strip: Strip::Showing,
        };
        match mode {
            crate::mode::Mode::Plan => Layout {
                left: Beside {
                    pane: Pane::Library,
                    full: 264.0,
                    least: 244.0,
                    kept: "library",
                },
                centre: Pane::Plan,
                right: Beside {
                    pane: Pane::Preview,
                    full: 252.0,
                    least: 212.0,
                    kept: "preview",
                },
                room: 720.0,
                apart: Apart::Brightness,
                strip: Strip::Planning,
            },
            crate::mode::Mode::Show if planned => running(Pane::Plan, Pane::Next),
            // What was shown has the plan's place, and its width.
            crate::mode::Mode::Show => running(Pane::Session, Pane::Picked),
        }
    }

    /// The side panes' widths inside their padding in a window `width`
    /// wide: their full widths while the centre has its room, then both
    /// narrower by the same share, down to their least.
    fn widths(&self, width: f32) -> (f32, f32) {
        let (left, right) = (self.left, self.right);
        let share = ((width - self.room) / (left.full + right.full)).min(1.0);
        (
            (left.full * share).max(left.least).round(),
            (right.full * share).max(right.least).round(),
        )
    }

    /// What of a window's width is none of the panes' own: the frame,
    /// each pane's padding, and the handles between them.
    fn between(&self) -> f32 {
        2.0 * self.apart.frame()
            + 2.0 * self.left.pane.padding()
            + GAP
            + 2.0 * self.centre.padding()
            + SEAM_GRIP
            + 2.0 * self.right.pane.padding()
    }

    /// The centre's width inside its padding in a window `width` wide,
    /// with the sides `left` and `right` wide inside theirs.
    fn centre_width(&self, width: f32, left: f32, right: f32) -> f32 {
        (width - self.between() - left - right).max(120.0)
    }

    /// The most a side pane is in a window `width` wide while the `other`
    /// side is as wide as given: the centre keeps its least, counted with
    /// the padding and handles between the panes.
    fn most_beside(&self, width: f32, other: f32) -> f32 {
        (width - self.between() - other - CENTRE_LEAST).max(PANE_LEAST)
    }

    /// The search open beside the centre, in a window `width` wide with
    /// the left pane `left` wide inside its padding: how wide its panel
    /// is, and how much room the right side gives it.
    ///
    /// The two are the same wherever the window has the room. While
    /// planning the plan's rows are read as things are searched for, so
    /// the plan keeps [`PLAN_LEAST`]: the panel narrows to its own least
    /// and past that keeps it, lying over the plan's edge by what the
    /// right side can't give. Elsewhere the centre keeps its least and
    /// the panel is never over it.
    fn search_widths(&self, width: f32, left: f32) -> (f32, f32) {
        let spare = |centre: f32| width - self.between() - left - centre;
        match self.centre {
            Pane::Plan => {
                let spare = spare(PLAN_LEAST);
                let panel = SEARCH_PANEL.min(spare).max(SEARCH_LEAST);
                (panel, panel.min(spare).max(0.0))
            }
            _ => {
                let panel = SEARCH_PANEL.min(spare(CENTRE_LEAST)).max(PANE_LEAST);
                (panel, panel)
            }
        }
    }
}
/// How many of the parts, most wanted first and each as wide as given,
/// fit whole in `room`: the rest are left out, never cut.
fn fitting(room: f32, parts: impl IntoIterator<Item = f32>) -> usize {
    let mut taken = 0.0;
    parts
        .into_iter()
        .take_while(|wide| {
            taken += wide;
            taken <= room
        })
        .count()
}

/// How much of the dashboard's ground lies over the live monitor while the
/// stage window is closed.
const CLOSED_DIM: f32 = 0.6;
/// What the stage pane's estimate of its own height may be short by.
const FIT_SLACK: f32 = 24.0;
/// How wide a result's thumbnail is.
const RESULT_THUMB: f32 = 96.0;

impl App {
    /// The panes this mode has.
    fn layout(&self) -> Layout {
        Layout::of(self.service.mode, self.plays_a_plan())
    }

    /// The side panes' widths inside their padding: as dragged, else as
    /// they come for the window, and never so wide that the centre loses
    /// its room.
    fn side_widths(&self) -> (f32, f32) {
        let window = self.windows.dashboard_size.width;
        let layout = self.layout();
        let (left, right) = layout.widths(window);
        let dragged = |side: Beside, width: f32| {
            self.windows
                .dragged
                .get(side.kept)
                .map_or(width, |w| w.clamp(PANE_LEAST, PANE_MOST))
        };
        let (left, right) = (dragged(layout.left, left), dragged(layout.right, right));
        let most = |other: f32| layout.most_beside(window, other);
        (left.min(most(right)), right.min(most(left)))
    }

    /// How wide the left pane is, its padding and all. The strip's part
    /// over it is as wide.
    fn left_width(&self) -> f32 {
        self.side_widths().0 + 2.0 * self.layout().left.pane.padding()
    }

    /// The right pane's width: what it shows, or the room it gives the
    /// search while that is open over it.
    fn side_width(&self) -> f32 {
        if self.searching.open && !self.search_over_plan() {
            self.search_room()
        } else {
            self.side_widths().1
        }
    }

    /// Whether the search lies over the plan rather than over the pane
    /// beside the stage: in a run, where the live picture and what comes
    /// next stay in view while it's open.
    fn search_over_plan(&self) -> bool {
        self.plays_a_plan()
    }

    /// The search panel's left and right edges: in a run from the card's
    /// edge across the plan, otherwise clear of the strip's round end.
    fn search_span(&self) -> (f32, f32) {
        let window = self.windows.dashboard_size.width;
        match self.search_over_plan() {
            true => {
                let left = EDGE + RUN_SEARCH_INSET;
                (left, (EDGE + self.left_width()).max(left + SEARCH_LEAST))
            }
            false => (
                window - EDGE - CARD_PADDING - self.search_width() + look::SHOULDER,
                window - EDGE - STRIP / 2.0 - look::SHOULDER,
            ),
        }
    }

    /// Whether the search panel shows what is previewed and what can be
    /// done with it: only the search's own pick, never a plan step
    /// selected before it opened, with that step's own acts.
    pub(crate) fn search_previews(&self) -> bool {
        self.stage.preview.is_some() && self.searching.search.picked().is_some()
    }

    /// Whether the pane beside the stage in a run shows what is previewed
    /// rather than what comes next. While the search is open its panel
    /// shows its pick, and Up next and its button stay.
    pub(crate) fn next_previews(&self) -> bool {
        self.stage.preview.is_some() && !self.searching.open
    }

    /// The search panel's width beside the centre: its own, less in a
    /// narrow window so the centre keeps its room (see
    /// [`Layout::search_widths`]).
    fn search_width(&self) -> f32 {
        let left = self.side_widths().0;
        self.layout()
            .search_widths(self.windows.dashboard_size.width, left)
            .0
    }

    /// The room the right side gives the search panel. Less than the
    /// panel only while planning in a narrow window, where the panel lies
    /// over the plan's edge rather than squeeze its rows.
    fn search_room(&self) -> f32 {
        let left = self.side_widths().0;
        self.layout()
            .search_widths(self.windows.dashboard_size.width, left)
            .1
    }

    /// Drags the edge of the pane at `side` to `x`, or with `None` lets
    /// it size itself for the window again. The width is kept under the
    /// pane's own name, so one mode's panes don't size another's.
    pub(crate) fn drag_side(&mut self, side: Side, x: Option<f32>) {
        let layout = self.layout();
        let window = self.windows.dashboard_size.width;
        let (pane, width) = match side {
            Side::Left => (
                layout.left,
                x.map(|x| x - layout.apart.frame() - 2.0 * layout.left.pane.padding()),
            ),
            Side::Right => (
                layout.right,
                x.map(|x| window - x - layout.apart.frame() - layout.right.pane.padding()),
            ),
        };
        match width {
            Some(width) => {
                let width = width.clamp(PANE_LEAST, PANE_MOST);
                self.windows.dragged.insert(pane.kept.to_string(), width);
            }
            None => {
                self.windows.dragged.remove(pane.kept);
            }
        }
    }

    /// The centre's width inside its padding: what the side panes and the
    /// handles between leave of the window's.
    fn centre_width(&self) -> f32 {
        let left = self.side_widths().0;
        self.layout()
            .centre_width(self.windows.dashboard_size.width, left, self.side_width())
    }

    /// How wide the plan's rows have to be in, inside its pane's padding:
    /// the centre while planning, the left pane in a run.
    pub(crate) fn plan_width(&self) -> f32 {
        match self.layout().centre {
            Pane::Plan => self.centre_width(),
            _ => self.side_widths().0,
        }
    }

    /// How far the middle of the centre pane is from the window's left
    /// edge with the search closed, so what is over it stays put as the
    /// search opens.
    fn centre_middle(&self) -> f32 {
        let layout = self.layout();
        let (left, right) = self.side_widths();
        let centre = layout.centre_width(self.windows.dashboard_size.width, left, right)
            + 2.0 * layout.centre.padding();
        layout.apart.frame() + self.left_width() + GAP + centre / 2.0
    }

    /// How see-through the dashboard is now, from 0 (solid) to 1: as the
    /// settings' slider has it while they're open, else as saved.
    pub(crate) fn see_through(&self) -> f32 {
        let percent = match &self.settings {
            Some(draft) => draft.see_through,
            None => self.config.see_through,
        };
        f32::from(percent.min(crate::config::MOST_SEE_THROUGH)) / 100.0
    }

    pub(crate) fn dashboard_view(&self) -> Element<'_, Message> {
        let p = self.palette;
        let glass = self.see_through();
        let layout = self.layout();
        let timing = self.timing();
        // Under the strip, across the card, a thin line short of its
        // sides, as between the panes.
        let rule = container(
            container(Space::new())
                .width(Fill)
                .height(1)
                .style(|_| container::Style::default().background(Color::WHITE.scale_alpha(0.10))),
        )
        .width(Fill)
        .padding(iced::Padding::default().left(SEAM_INSET).right(SEAM_INSET));
        let (inside, frame, floats) = match (&self.settings, layout.apart) {
            // Panes told apart by brightness are on the window's ground,
            // under the strip floating on it.
            (None, Apart::Brightness) => (
                Element::from(column![
                    Space::new().height(EDGE + STRIP + GAP),
                    self.panes(layout, &timing),
                ]),
                layout.apart.frame(),
                true,
            ),
            // The strip and the panes are one card. The strip's room is kept
            // here; the strip itself is drawn last, over what drops from it.
            (settings, _) => (
                container(
                    column![
                        Space::new().height(STRIP),
                        rule,
                        match settings {
                            // The settings are not the plan's: they have the window.
                            Some(draft) => Element::from(
                                row![
                                    container(self.settings_view(draft))
                                        .center_x(Fill)
                                        .height(Fill)
                                        .padding(CARD_PADDING)
                                ]
                                .height(Fill),
                            ),
                            None => self.panes(layout, &timing),
                        }
                    ]
                    .spacing(GAP / 2.0),
                )
                .height(Fill)
                .style(look::card(p, glass, look::CARD_RADIUS))
                .into(),
                EDGE,
                false,
            ),
        };
        let window = container(inside)
            .width(Fill)
            .height(Fill)
            .padding(frame)
            .style(look::window(p, layout.apart.window(p, glass)));
        let mut layers = stack![window];
        // The search drops from the strip: over the room the stage's card
        // leaves it beside the live picture, or in a run over the plan.
        if self.searching.open && self.settings.is_none() {
            let size = self.windows.dashboard_size;
            // It hangs from the strip's straight underside, clear of its
            // round end, and is as tall as what's in it up to the window's
            // foot; past that its list scrolls.
            let most = (size.height - EDGE - STRIP - EDGE).max(160.0);
            let (left, right) = self.search_span();
            let top = EDGE + STRIP;
            let colour = look::float_colour(p, glass);
            // What is pressed on it is its own: the plan's rows under it
            // are not, and what is carried let go on it lands nowhere.
            let panel = crate::plan::track::seen(
                crate::plan::track::Key::SearchPanel,
                &self.rail.places,
                iced::widget::opaque(
                    container(self.search_panel(most - 2.0 * CARD_PADDING))
                        .width(right - left)
                        .max_height(most)
                        .padding(CARD_PADDING)
                        .style(look::panel(p, glass)),
                ),
            );
            // The panel first, so its shadow falls on the cards and not
            // on its own shoulders or the strip. Over the plan it starts
            // at the card's edge, with no room for a shoulder there.
            layers = layers.push(pin(panel).x(left).y(top));
            if !self.search_over_plan() {
                layers = layers.push(
                    pin(look::shoulder(true, colour))
                        .x(left - look::SHOULDER)
                        .y(top),
                );
            }
            layers = layers.push(pin(look::shoulder(false, colour)).x(right).y(top));
        }
        // The strip, over all of that: what drops from it comes out from
        // under its edge.
        let mut strip =
            container(self.strip(&timing)).width(self.windows.dashboard_size.width - 2.0 * EDGE);
        if floats {
            strip = strip.style(look::floating_strip(
                p,
                glass,
                STRIP / 2.0,
                self.searching.open,
            ));
        }
        layers = layers.push(pin(strip).x(EDGE).y(EDGE));
        // What is carried from the library or the search follows the
        // pointer the same way, until it is let go over the plan. Over the
        // middle of a still, a sound says it would play with it.
        if let Some(carried) = self.carrying_in() {
            let plan = self.engine.0.plan();
            let onto = carried
                .onto()
                .and_then(|step| plan.get(step))
                .map(|step| format!("♪ plays with {}", step.label));
            let title = match &carried.payload {
                crate::plan::drag::DragPayload::Resources(files) => files
                    .first()
                    .map_or_else(String::new, |file| file.title.clone()),
                payload => payload.title(&plan),
            };
            let mut words = row![
                look::icon(
                    crate::library::shelf::held_icon(&carried.payload),
                    14.0,
                    p.primary
                ),
                container(
                    single_line(onto.clone().unwrap_or(title))
                        .size(BODY)
                        .font(BOLD)
                        .color(p.primary)
                )
                .max_width(240)
                .clip(true),
            ];
            // How many more come with it, never cut off.
            let more = match &carried.payload {
                crate::plan::drag::DragPayload::Resources(files) => files.len().saturating_sub(1),
                _ => 0,
            };
            if more > 0 && onto.is_none() {
                words = words.push(
                    text(format!("+ {more}"))
                        .size(BODY)
                        .font(BOLD)
                        .color(p.primary),
                );
            }
            let card = container(words.spacing(8).align_y(Alignment::Center))
                .padding([10, 14])
                .max_width(320)
                .style(move |_| container::Style {
                    background: Some(p.surface_container_highest.into()),
                    border: iced::Border {
                        color: p.primary,
                        width: 1.0,
                        radius: 14.0.into(),
                    },
                    shadow: iced::Shadow {
                        color: Color::BLACK.scale_alpha(0.4),
                        offset: iced::Vector::new(0.0, 4.0),
                        blur_radius: 12.0,
                    },
                    ..container::Style::default()
                });
            layers = layers.push(pin(card).x(carried.at.x + 16.0).y(carried.at.y + 8.0));
        }
        // A search result just put in the plan travels to its row.
        if let Some((step, title, from, t)) = self.motion.flight()
            && let Some(row) = self
                .rail
                .places
                .borrow()
                .get(&crate::plan::track::Key::Whole(step))
                .copied()
        {
            let to = iced::Point::new(row.x + 30.0, row.y + 4.0);
            let at = iced::Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            let card = container(
                single_line(title.to_string())
                    .size(BODY)
                    .font(BOLD)
                    .color(p.primary.scale_alpha(1.0 - t * t)),
            )
            .padding([8, 12])
            .max_width(260)
            .style(move |_| container::Style {
                background: Some(p.surface_container_highest.scale_alpha(1.0 - t * t).into()),
                border: iced::Border {
                    color: p.primary.scale_alpha(1.0 - t * t),
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            });
            layers = layers.push(pin(card).x(at.x).y(at.y));
        }
        // A moving drag's card follows the pointer, just off to its side so
        // the rows under the pointer still know it's there.
        if let Some(drag) = self.carrying_rows() {
            // It rises as it is picked up: fainter and a little lower at
            // first, then held.
            let lift = self.motion.lift();
            let ground = crate::ui::motion::blend(p.surface_container_highest, p.primary, 0.2);
            // Where letting go would cut a loop or a drawn order, it says
            // so, and which keys would let it: as it was worked out when
            // it was aimed, not again for each frame.
            let plan = self.engine.0.plan();
            let cuts = !drag.cuts().is_empty();
            // What it is: a section is in its colour, as on its header;
            // steps that bring a loop or a drawn order whole have its mark.
            let ink = match (drag.is_section(), drag.step) {
                (true, Some(section)) => {
                    crate::plan::pane::section_hue(p, &plan.section_colors(), section)
                }
                _ => p.primary,
            };
            let mut said = row![
                single_line(drag.payload.title(&plan))
                    .size(BODY)
                    .font(BOLD)
                    .color(ink.scale_alpha(lift)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            if !drag.is_section() && self.carry_how() != lantern_engine::Carry::Stripped {
                // Steps that go on into one another come joined.
                let joined = drag.carried.len() > 1 && !plan.joined_along(&drag.carried).is_empty();
                if joined {
                    said = said.push(look::icon(Icon::Joined, 14.0, p.primary));
                }
                let whole = |shuffle: bool| {
                    plan.laid_spans().into_iter().any(|(span, first, last)| {
                        (match shuffle {
                            true => span.is_drawn(),
                            false => span.is_loop(),
                        }) && (first..=last)
                            .filter(|at| !plan.steps()[*at].is_section())
                            .all(|at| drag.carried.contains(&plan.steps()[at].id))
                    })
                };
                if whole(false) {
                    said = said.push(look::icon(Icon::Repeat, 14.0, p.primary));
                }
                if whole(true) {
                    said = said.push(look::icon(Icon::Shuffle, 14.0, p.primary));
                }
            }
            if cuts {
                said = said.push(look::icon(Icon::Warning, 14.0, p.error));
            }
            // Steps can be cut loose, or stripped of their flows; a
            // section can't.
            if cuts && !drag.is_section() {
                for key in ["Ctrl", "Alt"] {
                    said = said.push(
                        container(text(key).size(META).font(BOLD).color(p.on_surface_variant))
                            .padding([1, 6])
                            .style(move |_| container::Style {
                                border: iced::Border {
                                    color: p.outline,
                                    width: 1.0,
                                    radius: 5.0.into(),
                                },
                                ..container::Style::default()
                            }),
                    );
                }
            }
            let card = container(said)
                .padding([9, 14])
                .max_width(300)
                .clip(true)
                .style(move |_| container::Style {
                    background: Some(
                        Color {
                            a: 0.94 * lift,
                            ..ground
                        }
                        .into(),
                    ),
                    border: iced::Border {
                        radius: 12.0.into(),
                        ..iced::Border::default()
                    },
                    shadow: iced::Shadow {
                        color: Color::BLACK.scale_alpha(0.5 * lift),
                        offset: iced::Vector::new(0.0, 4.0 + 4.0 * lift),
                        blur_radius: 8.0 + 16.0 * lift,
                    },
                    ..container::Style::default()
                });
            layers = layers.push(
                pin(card)
                    .x(drag.at.x + 14.0)
                    .y(drag.at.y + 6.0 + 6.0 * (1.0 - lift)),
            );
        }
        // A dot pulled along the rail says what letting go would do, in
        // a mark beside the pointer.
        if let Some(pull) = self.rail.pull.as_ref().filter(|pull| pull.moving)
            && let Some(would) = pull.would
        {
            use crate::plan::rail::Would;
            let (ink, mark): (Color, Element<'_, Message>) = match would {
                Would::Loop { .. } => (
                    p.primary,
                    row![
                        look::icon(Icon::Repeat, 14.0, p.primary),
                        text("×2").size(META).font(BOLD).color(p.primary)
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                ),
                Would::Join { .. } => (p.primary, look::icon(Icon::Joined, 14.0, p.primary).into()),
                Would::Shuffle { .. } => {
                    (p.primary, look::icon(Icon::Shuffle, 14.0, p.primary).into())
                }
                // Out of the order they are in.
                Would::Rub { .. } => (
                    p.on_surface_variant,
                    row![
                        look::icon(
                            match pull.side {
                                crate::plan::rail::Side::Right => Icon::Shuffle,
                                _ => Icon::Repeat,
                            },
                            14.0,
                            p.on_surface_variant
                        ),
                        text("−").size(META).font(BOLD).color(p.on_surface_variant)
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .into(),
                ),
                // What can't be says why, beside the pointer.
                Would::Not { why, .. } => (
                    p.error,
                    row![
                        look::icon(Icon::Warning, 14.0, p.error),
                        text(crate::plan::rail::why_not(why, pull.side))
                            .size(META)
                            .font(BOLD)
                            .color(p.error)
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into(),
                ),
            };
            let ground = crate::ui::motion::blend(p.surface_container_highest, ink, 0.2);
            let chip = container(mark)
                .padding([4, 10])
                .style(move |_| container::Style {
                    background: Some(ground.into()),
                    border: iced::Border {
                        radius: 12.0.into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                });
            layers = layers.push(pin(chip).x(pull.at.x + 16.0).y(pull.at.y - 30.0));
        }
        // The ring open on the rail, over everything.
        for layer in self.ring_layers() {
            layers = layers.push(layer);
        }
        // A popover over it all: it has the keyboard.
        for layer in self.popover_layers() {
            layers = layers.push(layer);
        }
        layers.into()
    }

    // The launcher

    /// The plan's timing now, with the lengths of the videos loaded so far.
    pub(crate) fn timing(&self) -> Timing {
        self.engine.0.timing(&|step| self.loaded_length(step))
    }

    /// What in `plan` isn't ready to show (see [`ready`](crate::run::ready)).
    pub(crate) fn issues(&self, plan: &lantern_engine::Plan) -> Vec<Issue> {
        ready::check(
            plan,
            self.config.youtube,
            |video| self.downloads.0.state(&video.id),
            stage::image_cached,
        )
    }

    /// The plan's readiness as a chip ("ready", "1 problem"), coloured by
    /// how bad it is; `None` for a plan that shows nothing.
    pub(crate) fn readiness<'a>(
        &self,
        plan: &lantern_engine::Plan,
        issues: &[Issue],
    ) -> Option<Element<'a, Message>> {
        let (text, level) = ready::summary(plan, issues)?;
        Some(chip(self.palette, &text, level_tone(level)))
    }

    /// A step's media length, once the stage has loaded it.
    pub(crate) fn loaded_length(&self, step: &Step) -> Option<Duration> {
        match &step.action {
            Action::Show { resource } => self.resource_length(resource),
            _ => None,
        }
    }

    /// How long `resource` plays: what the stage has loaded says first;
    /// before that, what the file was measured at.
    pub(crate) fn resource_length(&self, resource: &Resource) -> Option<Duration> {
        self.media
            .length(&resource.id)
            .or_else(|| self.file_length(resource))
    }

    /// How long a video or sound file plays, measured once and kept.
    /// `None` for anything else, and for a file not measured yet (it is
    /// then asked for).
    pub(crate) fn file_length(&self, resource: &Resource) -> Option<Duration> {
        self.lengths
            .of(&crate::library::lengths::measured_file(resource)?)
    }

    /// The strip across the top: every item says how something stands
    /// and opens what changes it. The plan and its place on the left, the
    /// service's time in the middle, the tools on the right.
    fn strip(&self, timing: &Timing) -> Element<'_, Message> {
        let p = self.palette;
        let wide = self.windows.dashboard_size.width;
        let layout = self.layout();
        let plan = self.engine.0.plan();
        let tool = |icon: Icon, label: &str, tone: Tone, message: Message| {
            let colour = match tone {
                Tone::Plain => p.on_surface_variant,
                tone => tone.text(p),
            };
            let mut inside = row![look::icon(icon, 15.0, colour)]
                .spacing(8)
                .align_y(Alignment::Center);
            if !label.is_empty() {
                inside = inside.push(
                    text(label.to_string())
                        .size(BODY)
                        .font(MEDIUM)
                        .color(colour)
                        .wrapping(text::Wrapping::None),
                );
            }
            button(inside)
                .padding([9, 12])
                .on_press(message)
                .style(look::strip_item(p, tone))
        };
        // The running section and how the service stands against its
        // schedule: behind or ahead with a start time, else when it ends.
        let ends_in = |end: SystemTime| end.duration_since(SystemTime::now()).unwrap_or_default();
        let (starts, scheduled) = self.engine.0.edit_plan(|plan| {
            let total = plan.starts.map(|_| {
                lantern_engine::timing::schedule(plan, &|step| self.loaded_length(step)).total
            });
            (plan.starts, total.filter(|_| !plan.is_empty()))
        });
        let drift = starts
            .zip(scheduled)
            .zip(timing.end)
            .map(|((starts, total), end)| {
                let behind = lantern_engine::timing::behind(
                    starts,
                    total,
                    length::now_of_day(),
                    ends_in(end),
                );
                length::drift(behind)
            });
        // Each as wide as its widest figures, so nothing beside it moves
        // as it counts.
        let said = |words: String| {
            let wide = crate::ui::widgets::steady(&words, BODY);
            text(words)
                .size(BODY)
                .color(p.on_surface)
                .wrapping(text::Wrapping::None)
                .width(wide)
        };
        // The goal of where the service is: the innermost section with
        // one, else the plan's; how far it has gone against it.
        let goal = self.engine.0.started().and_then(|started| {
            let so_far = SystemTime::now()
                .duration_since(started)
                .unwrap_or_default();
            let expected = so_far + timing.end.map_or(Duration::ZERO, ends_in);
            self.engine.0.edit_plan(|plan| {
                let colors = plan.section_colors();
                let whole = plan
                    .target
                    .map(|target| (plan.title.as_str(), target, so_far, expected));
                crate::plan::pane::goal_of(timing, whole).map(|goal| {
                    let hue = goal
                        .section
                        .map(|id| crate::plan::pane::section_hue(p, &colors, id));
                    (goal, hue)
                })
            })
        });
        let goal_chip = |(goal, hue): (crate::plan::pane::Goal, Option<iced::Color>)| {
            let against = format!(
                "{} / {}",
                length::clock(goal.so_far),
                length::clock(goal.goal)
            );
            let done = (goal.so_far.as_secs_f32() / goal.goal.as_secs_f32().max(1.0)).min(1.0);
            let ink = goal.tone.text(p);
            let filled = (done * 1000.0) as u16;
            let bar = row![
                container(Space::new().height(2))
                    .width(Length::FillPortion(filled.max(1)))
                    .style(move |_| container::Style::default().background(ink)),
                container(Space::new().height(2))
                    .width(Length::FillPortion((1000 - filled).max(1)))
                    .style(move |_| {
                        container::Style::default()
                            .background(crate::ui::palette::Palette::tint(ink, 0.25))
                    }),
            ];
            // A section's colour beside its name, as on its rows.
            let mark = hue.map(|hue| {
                container(Space::new().width(3).height(12)).style(move |_| container::Style {
                    background: Some(crate::ui::palette::Palette::tint(hue, 0.8).into()),
                    border: iced::Border {
                        radius: 1.5.into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                })
            });
            container(
                column![
                    row![
                        mark,
                        hue.map(|_| Space::new().width(6)),
                        text(goal.name.clone())
                            .size(META)
                            .font(BOLD)
                            .wrapping(text::Wrapping::None),
                        Space::new().width(10),
                        text(against.clone())
                            .size(META)
                            .font(BOLD)
                            .wrapping(text::Wrapping::None)
                            .width(crate::ui::widgets::steady(&against, META)),
                    ]
                    .align_y(Alignment::Center),
                    bar,
                ]
                .spacing(2)
                .width(Length::Shrink),
            )
            .padding([2, 10])
            .style(look::chip(p, goal.tone))
        };
        // How the service stands: its section or goal as a chip, then a
        // line of words (how far behind or ahead, when it ends, or when it
        // should start). Each with about how wide it is.
        let status_chip = |section| {
            let (status, tone) = section_status(section);
            let wide = crate::ui::widgets::steady(&status, META) + 20.0;
            let chip: Element<'_, Message> = container(
                text(status.clone())
                    .size(META)
                    .font(BOLD)
                    .wrapping(text::Wrapping::None)
                    .width(crate::ui::widgets::steady(&status, META)),
            )
            .padding([3, 10])
            .style(look::chip(p, tone))
            .into();
            (chip, wide)
        };
        let goal_part = |goal: (crate::plan::pane::Goal, Option<iced::Color>)| {
            let against = format!(
                "{} / {}",
                length::clock(goal.0.so_far),
                length::clock(goal.0.goal)
            );
            let wide = crate::ui::widgets::steady(&goal.0.name, META)
                + 10.0
                + crate::ui::widgets::steady(&against, META)
                + 20.0
                + if goal.1.is_some() { 9.0 } else { 0.0 };
            (goal_chip(goal).into(), wide)
        };
        let (chip_part, words): (Option<(Element<'_, Message>, f32)>, Option<String>) =
            match (timing.running(), timing.end) {
                (Some(section), end) => (
                    Some(goal.clone().map_or_else(|| status_chip(section), goal_part)),
                    drift.clone().or_else(|| {
                        end.map(|end| {
                            format!(
                                "ends in {}",
                                length::rough(ends_in(end)).trim_start_matches('~')
                            )
                        })
                    }),
                ),
                // Under way outside any section.
                (None, Some(_)) => (goal.clone().map(goal_part), drift.clone()),
                // Not begun: how long until it should.
                (None, None) => (
                    None,
                    starts.zip(scheduled).and_then(|(starts, _)| {
                        let now = length::now_of_day().as_secs() as i64;
                        let until = starts.since_midnight().as_secs() as i64 - now;
                        length::starting(&starts.to_string(), until)
                    }),
                ),
            };
        let words_wide = words
            .as_ref()
            .map(|words| crate::ui::widgets::steady(words, BODY) + 20.0);
        // The time of day has its own place at the right, so it is never
        // what gives way. Running the service it is always there.
        let clock_shown = layout.strip == Strip::Showing || wide >= 1100.0;
        let clock = length::clock_of_day(length::now_of_day());
        let clock_wide = crate::ui::widgets::steady(&clock, BODY) + 20.0;
        // One button a source: the Bible, YouTube, the folders, the clock…
        // At most as many as the window's width allows, and fewer if the
        // service's time needs the room.
        let mut bangs = match self.settings.is_none() && wide >= 1280.0 {
            true => self.engine.0.searcher().bangs(),
            false => Vec::new(),
        };
        bangs.sort_by_key(|bang| {
            let place = OWN_SOURCES.iter().position(|own| own.bang == bang.bang);
            (place.unwrap_or(OWN_SOURCES.len()), bang.bang.clone())
        });
        bangs.truncate(((wide - 1280.0).max(0.0) / STRIP_BANG) as usize + 1);
        let search_named = wide >= 1000.0;
        let tool_wide = |label: &str| match label {
            "" => TOOL,
            label => TOOL + 8.0 + crate::ui::widgets::steady(label, BODY),
        };
        // Asked once to close in a show: it says the next press
        // closes it.
        let closing = self
            .service
            .closing_stage
            .is_armed(std::time::Instant::now());
        let stage_label = if closing { "Again to close" } else { "" };
        let act_wide = match layout.strip {
            Strip::Planning => 15.0 + 8.0 + crate::ui::widgets::steady(START, BODY) + 28.0,
            Strip::Showing => BLACKOUT_WIDE,
        };
        let right_wide = [
            if clock_shown { clock_wide } else { 0.0 },
            tool_wide(if search_named { "Search" } else { "" }),
            tool_wide(stage_label),
            act_wide,
            TOOL,
        ]
        .iter()
        .map(|wide| wide + 4.0)
        .sum::<f32>();
        // The modes start over the stage, with the plan's name and buttons,
        // or Lantern's, over the pane beside it. While planning the plan is
        // the centre: the modes are over its middle, and the plan's name
        // and facts have the room left of them. Either way the name gives
        // way to the modes and to what is right of them.
        let header_room = match layout.strip {
            Strip::Planning => {
                let beside =
                    crate::mode::SWITCH + 12.0 + right_wide + STRIP_BANG * bangs.len() as f32;
                (self.centre_middle() - crate::mode::SWITCH / 2.0 - EDGE - 12.0)
                    .min(wide - 2.0 * EDGE - 24.0 - beside)
            }
            Strip::Showing => (self.left_width() + layout.apart.frame() - EDGE - 8.0)
                .min(wide - 2.0 * EDGE - 16.0 - STRIP_RIGHT - STRIP_MIDDLE),
        }
        .max(120.0);
        // What is left between the name and the right end, less the modes,
        // has what the service says, then the sources' buttons, as many as
        // fit whole: what doesn't fit is left out, never cut.
        let room = wide - 16.0 - header_room - 8.0 - right_wide - self.switch_wide() - 8.0;
        let parts = [chip_part.as_ref().map(|(_, wide)| *wide), words_wide]
            .into_iter()
            .flatten()
            .map(|wide| wide + 4.0)
            .chain(bangs.iter().map(|_| STRIP_BANG));
        let mut fit = fitting(room, parts);
        let mut take = || {
            let kept = fit > 0;
            fit = fit.saturating_sub(1);
            kept
        };
        let chip_part = chip_part.filter(|_| take());
        let words = words.filter(|_| take());
        // A lone source's button would stand for none of the others.
        bangs.truncate(match fit {
            1 => 0,
            n => n,
        });
        let mut strip = row![self.mode_switch(), Space::new().width(Fill)]
            .spacing(4)
            .align_y(Alignment::Center);
        if let Some((chip, _)) = chip_part {
            strip = strip.push(chip);
        }
        if let Some(words) = words {
            strip = strip.push(container(said(words)).padding([0, 10]));
        }
        strip = strip.push(Space::new().width(Fill));
        // Right of that, what is always wanted: it has its room first,
        // and what is between gives way.
        let mut right = row![].spacing(4).align_y(Alignment::Center);
        if clock_shown {
            right = right.push(
                container(
                    text(clock)
                        .size(BODY)
                        .font(BOLD)
                        .color(p.on_surface_variant)
                        .wrapping(text::Wrapping::None),
                )
                .width(clock_wide)
                .center_x(clock_wide),
            );
        }
        // Each only opens the search on its bang, as typing `!b ` would;
        // a folder's own bang, which has no picture, shows as it's typed.
        // The one being searched is lit.
        for bang in bangs {
            let lit =
                self.searching.open && self.searching.search.bang() == Some(bang.bang.as_str());
            let tone = if lit { Tone::Selected } else { Tone::Plain };
            let colour = if lit { p.primary } else { p.on_surface_variant };
            let face: Element<'_, Message> =
                match OWN_SOURCES.iter().find(|own| own.bang == bang.bang) {
                    Some(own) => look::icon(own.icon, 16.0, colour).into(),
                    None => text(format!("!{}", bang.bang))
                        .size(META)
                        .font(BOLD)
                        .color(colour)
                        .wrapping(text::Wrapping::None)
                        .into(),
                };
            let about = bang_about(&bang);
            right = right.push(hinted(
                p,
                button(face)
                    .padding([9, 10])
                    .on_press(Message::Search(SearchMsg::Bang(bang.bang.clone())))
                    .style(look::strip_item(p, tone)),
                about,
                iced::widget::tooltip::Position::Bottom,
            ));
        }
        let search_tone = if self.searching.open {
            Tone::Selected
        } else {
            Tone::Plain
        };
        right = right.push(hinted(
            p,
            tool(
                Icon::Search,
                if search_named { "Search" } else { "" },
                search_tone,
                op(Op::Search),
            ),
            keys::with_key("Search", Op::Search),
            tooltip::Position::Bottom,
        ));
        // The stage window: lit while it is open. Closed with a service
        // or Live going, nothing reaches the projector: it is the alarm's
        // colour, and the picture's label says so in words.
        let open = self.windows.stage.is_some();
        let missing = !open && (self.windows.stage_lost || self.stage_missing());
        right = right.push(hinted(
            p,
            tool(
                Icon::Screen,
                stage_label,
                match (open, missing) {
                    (true, _) if closing => Tone::Alarm,
                    (true, _) => Tone::Selected,
                    (false, true) => Tone::Alarm,
                    (false, false) => Tone::Plain,
                },
                op(Op::Stage),
            ),
            keys::with_key(
                &match (open, self.config.stage_output.as_deref()) {
                    (true, _) if closing => "Press again to close the stage window".to_string(),
                    (true, Some(screen)) => format!("The stage prefers {screen}. Close it"),
                    (true, None) => "Close the stage window".to_string(),
                    (false, _) => "Open the stage window".to_string(),
                },
                Op::Stage,
            ),
            tooltip::Position::Bottom,
        ));
        right = right.push(match layout.strip {
            // The way to show the plan, in the stage's colour: an act, not
            // a third mode.
            Strip::Planning => {
                let starts = self.has_steps();
                // The same ask as the switch's Run: the first press arms it.
                let armed = starts
                    && self
                        .service
                        .arming_start
                        .is_armed(std::time::Instant::now());
                let ink = match starts {
                    true => p.tertiary,
                    false => crate::ui::palette::Palette::tint(p.tertiary, 0.38),
                };
                hinted(
                    p,
                    button(
                        row![
                            look::icon(Icon::Play, 15.0, ink),
                            text(if armed { AGAIN_TO_START } else { START })
                                .size(BODY)
                                .font(BOLD)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([9, 14])
                    .on_press_maybe(starts.then_some(Message::Mode(ModeMsg::Start)))
                    .style(look::pill(p, Tone::Live)),
                    match (starts, armed) {
                        (true, true) => "Press again to play: the plan waits at its first step",
                        (true, false) => {
                            "Show this plan. Asked twice, so a stray press never starts it"
                        }
                        (false, _) => "Add a step to the plan before showing it",
                    }
                    .to_string(),
                    tooltip::Position::Bottom,
                )
            }
            // Blackout: solid while the projector is black. As wide either
            // way, so what is beside it stays put as it turns on and off.
            Strip::Showing => {
                let blackout = self.stage.blackout;
                hinted(
                    p,
                    button(
                        container(
                            text(if blackout { BLACKOUT_ON } else { "Blackout" })
                                .size(BODY)
                                .font(MEDIUM)
                                .wrapping(text::Wrapping::None),
                        )
                        .center_x(Fill),
                    )
                    .width(BLACKOUT_WIDE)
                    .padding([9, 14])
                    .on_press(Message::Key {
                        op: Op::Blackout,
                        only_if_empty: false,
                    })
                    .style(look::pill(
                        p,
                        if blackout { Tone::Alarm } else { Tone::Danger },
                    )),
                    keys::with_key(
                        if blackout {
                            "Bring the projector back"
                        } else {
                            "Make the projector black"
                        },
                        Op::Blackout,
                    ),
                    tooltip::Position::Bottom,
                )
            }
        });
        right = right.push(hinted(
            p,
            tool(
                Icon::Settings,
                "",
                // Lit while they are open.
                match self.settings {
                    Some(_) => Tone::Solid,
                    None => Tone::Plain,
                },
                op(Op::Settings),
            ),
            keys::with_key("Settings", Op::Settings),
            tooltip::Position::Bottom,
        ));
        // The plan's name and buttons, or in a show with none, that it is
        // the show's own, unsaved.
        let header: Element<'_, Message> = match self.unplanned() {
            true => container(
                text("Unsaved show")
                    .size(HEADING)
                    .font(BOLD)
                    .color(p.on_surface_variant),
            )
            .padding([4, 8])
            .into(),
            _ => self.plan_header(&plan, layout.strip == Strip::Planning, header_room),
        };
        let strip = row![
            container(header).width(header_room).clip(true),
            container(strip).width(Fill).clip(true),
            right,
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        container(strip)
            .height(STRIP)
            .padding([0, 8])
            .align_y(Alignment::Center)
            .style(look::strip(p))
            .into()
    }

    /// The search, as the panel that drops from the strip: the box, what
    /// it found, and under them the result being looked at with what can
    /// be done with it.
    ///
    /// It's as tall as what's in it, up to `most`: the list takes what the
    /// box and the picked result leave, and scrolls past that.
    fn search_panel(&self, most: f32) -> Element<'_, Message> {
        let roomy = self.windows.dashboard_size.height >= 640.0;
        // The box, and under the list the picked result: its picture (in
        // a window with the room), its name, and its two buttons.
        let picked = match (self.search_previews(), roomy) {
            (false, _) => 0.0,
            (true, true) => 135.0 + 40.0 + 2.0 * PILL + 4.0 + 2.0 * 8.0 + 10.0,
            (true, false) => 40.0 + 2.0 * PILL + 4.0 + 8.0 + 10.0,
        };
        let list = container(self.results()).max_height((most - 46.0 - 10.0 - picked).max(80.0));
        let mut panel = column![self.search_box(), list].spacing(10);
        if self.search_previews() {
            let mut preview = self.preview_section();
            // The picture small: the list above is what's being read. In
            // a short window it's left out, and the list keeps its room.
            let monitor = std::mem::replace(&mut preview[1], Space::new().into());
            preview[1] = match roomy {
                true => container(container(monitor).width(240).height(135))
                    .center_x(Fill)
                    .into(),
                false => Space::new().into(),
            };
            panel = panel.push(column(preview.into_iter().skip(1)).spacing(8));
        }
        panel.into()
    }

    /// The config, the index and the colours, only when something is wrong
    /// or still loading.
    fn problems(&self) -> Vec<String> {
        let mut problems: Vec<String> = self.config_status.problem().into_iter().collect();
        problems.extend(self.library.0.problems());
        problems.extend(self.palette_error.clone());
        problems
    }

    pub(crate) fn search_box(&self) -> Element<'_, Message> {
        let p = self.palette;
        // A bang that became the chip; an unknown one stays as text, and
        // the results say no source answers it.
        let (scope, placeholder): (Element<'_, Message>, String) =
            match (&self.searching.search.scope, self.searching.search.bang()) {
                (Scope::Bang(bang), Some(_)) => {
                    let sources = bang.sources.join(", ");
                    let placeholder = if bang.bang == TEXT_BANG {
                        "Write a slide".to_string()
                    } else {
                        format!("Search {sources}")
                    };
                    (chip(p, &sources, Tone::Plain), placeholder)
                }
                // The whole hint only where it fits.
                _ if self.search_width() < 520.0 => (
                    Space::new().into(),
                    "Search, ! for one source, or a link".into(),
                ),
                _ => (
                    Space::new().into(),
                    "Search everything, ! for one source, or paste a link".into(),
                ),
            };
        let input = text_input(&placeholder, &self.searching.search.query)
            .id(SEARCH_BOX)
            // No `on_submit`: Enter comes through the keymap, so Ctrl+Enter
            // can mean something else and Enter can be another key.
            .on_input(|query| Message::Search(SearchMsg::Query(query)))
            .size(15)
            .padding([10, 0])
            .style(move |theme, status| text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: iced::Border::default(),
                ..look::input(p)(theme, status)
            });
        // In a show, what Enter does here, in its colour: the stage's
        // where it goes straight on, the selection's where it lines up.
        let enter: Element<'_, Message> = match self.enter_hint() {
            Some((words, true)) => chip(p, &words, Tone::Live),
            Some((words, false)) => chip(p, &words, Tone::Selected),
            None => Space::new().into(),
        };
        // The box keeps the focus, so its ring stays on.
        container(
            row![
                look::icon(Icon::Search, 18.0, p.on_surface_variant),
                scope,
                input,
                enter
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([0, 14])
        .style(move |theme| container::Style {
            border: iced::Border {
                color: p.primary,
                width: 2.0,
                radius: look::ROW_RADIUS.into(),
            },
            ..container::Style::default()
                .background(look::input(p)(theme, text_input::Status::Active).background)
        })
        .into()
    }

    pub(crate) fn results(&self) -> Element<'_, Message> {
        let p = self.palette;
        let search = &self.searching.search;
        let bangs = search.bangs(&self.engine.0);
        let offered = bangs.len();
        let mut list = column![].spacing(2);
        if offered > 0 {
            list = list.push(group_heading(p, "Search one source", offered));
            for bang in bangs {
                list = list.push(bang_row(p, bang));
            }
        }
        for group in search.groups() {
            list = list.push(self.group(group));
        }
        if let Some(note) = self.results_note(offered) {
            list = list.push(
                container(text(note).size(BODY).color(p.on_surface_variant)).padding([8, 12]),
            );
        }
        // As tall as its rows, up to the room it's given.
        scrolling(list).height(Length::Shrink).id(RESULTS).into()
    }

    /// What to say when there are no results to show, or not yet.
    fn results_note(&self, bangs_offered: usize) -> Option<String> {
        let search = &self.searching.search;
        if search.query.trim().is_empty() && search.bang().is_none() {
            return Some("Type to search everything at once.".into());
        }
        if let Some(bang) = search.typing_bang() {
            return (bangs_offered == 0).then(|| format!("No source answers !{bang}."));
        }
        match (&search.scope, search.live) {
            (Scope::Unknown(bang), _) => Some(format!(
                "No source answers !{bang}. Clear the box to see the bangs."
            )),
            (Scope::Bang(bang), Live::OnEnter) => Some(format!(
                "Press {} to search {}.",
                keys::label(Op::Enter),
                bang.sources.join(", ")
            )),
            (_, Live::Waiting(_) | Live::Running(_)) => Some("Still searching…".into()),
            (Scope::Bang(bang), _) if search.text().is_empty() => {
                if bang.bang == TEXT_BANG {
                    Some("Type the words for the slide.".into())
                } else {
                    Some(format!(
                        "Type what to look for in {}.",
                        bang.sources.join(", ")
                    ))
                }
            }
            (_, Live::Idle) if search.groups().is_empty() => {
                Some(format!("Nothing found for “{}”.", search.query.trim()))
            }
            _ => None,
        }
    }

    fn group<'a>(&'a self, group: &'a Group) -> Element<'a, Message> {
        let p = self.palette;
        let setup = group.source() == "youtube"
            && group
                .error
                .as_deref()
                .is_some_and(|e| e.contains(lantern_source_youtube::key::NEEDS_SETUP));
        // Videos picked on YouTube's own site: listed like results.
        if group.picked {
            let mut rows = column![
                container(
                    text(format!("{} · {} picked", group.name, group.hits.len()))
                        .size(META)
                        .color(p.on_surface_variant),
                )
                .padding([4, 12])
            ]
            .spacing(2);
            for resource in &group.hits {
                rows = rows.push(self.result_row(resource));
            }
            return rows
                .push(
                    container(crate::ui::widgets::pill(
                        p,
                        "+ Pick more on YouTube",
                        Tone::Plain,
                        look::PILL_SMALL,
                        Some(Message::Search(SearchMsg::PickOnYoutube)),
                    ))
                    .padding([6, 12]),
                )
                .into();
        }
        let mut rows = column![group_heading(p, &group.name, group.hits.len())].spacing(2);
        // YouTube search with nothing set up: pick on YouTube's own site,
        // in a window of lantern's, or search it in the browser. A link
        // pasted back from there plays like any other.
        let typed = self.searching.search.text().trim();
        if setup && !typed.is_empty() {
            let browser = lantern_source_youtube::key::browser_search(typed);
            rows = rows.push(
                column![
                    text(
                        "YouTube search inside lantern needs a key or yt-dlp (Settings → YouTube). Without one, pick videos on YouTube itself:"
                    )
                    .size(BODY)
                    .color(p.on_surface),
                    button(
                        row![
                            look::icon(Icon::Play, 16.0, p.on_primary),
                            text("Pick on YouTube").size(BODY).font(BOLD).color(p.on_primary),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([10, 18])
                    .style(look::pill(p, Tone::Solid))
                    .on_press(Message::Search(SearchMsg::PickOnYoutube)),
                    text(format!(
                        "Opens YouTube's search for “{typed}” in a lantern window. Click videos to add them here."
                    ))
                    .size(META)
                    .color(p.on_surface_variant),
                    button(
                        text("Or search in your browser and paste a link")
                            .size(META)
                            .color(p.primary),
                    )
                    .padding(0)
                    .style(look::pill_clear(p.primary))
                    .on_press(Message::OpenLink(browser)),
                ]
                .spacing(8)
                .padding([4, 12]),
            );
        } else if let Some(error) = &group.error {
            rows = rows.push(
                container(text(format!("Failed: {error}")).size(BODY).color(p.error))
                    .padding([4, 12]),
            );
        }
        for resource in &group.hits {
            rows = rows.push(self.result_row(resource));
        }
        rows.into()
    }

    /// A search result's row: its picture with its size and state in its
    /// corners, its title, and where it's from or the one warning that
    /// matters, as a planned step's row has them.
    fn result_row<'a>(&'a self, resource: &'a Resource) -> Element<'a, Message> {
        let p = self.palette;
        let ok = supported(resource);
        let tone = if self.searching.search.is_picked(resource) {
            Tone::Selected
        } else {
            Tone::Plain
        };
        let facts = self.result_facts(resource);
        let under = match facts.under {
            // A passage says how it starts: that's what tells two verses
            // apart.
            Under::What(what) => Under::What(
                Some(what)
                    .filter(|what| !what.is_empty())
                    .into_iter()
                    .chain(resource.location.as_text().and_then(opening))
                    .collect::<Vec<_>>()
                    .join(" · "),
            ),
            under => under,
        };
        let title_color = match (ok, tone) {
            (false, _) => p.outline,
            (true, Tone::Selected) => p.primary,
            (true, _) => p.on_surface,
        };
        let line = row![
            self.row_picture(&facts.thumb, RESULT_THUMB),
            column![
                single_line(&resource.title)
                    .size(BODY)
                    .font(if tone == Tone::Selected { BOLD } else { MEDIUM })
                    .color(title_color),
                under_name(p, &under),
            ]
            .spacing(2),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let row =
            button(container(line).clip(true))
                .width(Fill)
                .padding([8, 12])
                .on_press_maybe(ok.then(|| {
                    Message::Pointer(PointerMsg::Click(Clicked::Result(resource.id.clone())))
                }))
                .style(look::row(p, tone));
        // A result that can be shown can be pulled into the plan, as a
        // file of the library can: not in a run, where the search lies
        // over the plan and there is nowhere in sight to let it go.
        if !ok || self.plays_a_plan() {
            return row.into();
        }
        let grip = crate::library::shelf::Grip::Result(resource.id.clone());
        iced::widget::mouse_area(row)
            .on_enter(Message::Shelf(crate::library::shelf::ShelfMsg::Hover(
                grip.clone(),
            )))
            .on_exit(Message::Shelf(crate::library::shelf::ShelfMsg::Left(grip)))
            .into()
    }

    /// A small picture of `resource`, `width` wide at 16:9: a picture, page
    /// or video still once it's made, and the kind's icon until then or
    /// when there's none. A text has the icon: its slide at this size is
    /// unreadable, so every passage looked the same.
    pub(crate) fn thumbnail<'a>(&self, resource: &Resource, width: f32) -> Element<'a, Message> {
        let height = width * 9.0 / 16.0;
        let made = match resource.location.as_text() {
            Some(body) => {
                // Text has no picture made of it: its first slide, drawn
                // small as the stage would show it. A clock's time moves,
                // so it keeps its icon.
                let first = self.slides.slides(body).first().cloned();
                if let Some(first) =
                    first.filter(|_| lantern_source_clock::Clock::of(resource).is_none())
                {
                    return self.slide_thumbnail(
                        first,
                        self.slide_kind(resource, 0),
                        width,
                        height,
                    );
                }
                None
            }
            None => self.thumbs.get(resource),
        };
        self.thumbnail_frame(resource, made, width, height)
    }

    /// `body`, a slide of `kind`, drawn `width` by `height` on the stage's
    /// look, its colour and picture, with a thumbnail's rounded corners.
    fn slide_thumbnail<'a>(
        &self,
        body: String,
        kind: crate::stage_view::Slide,
        width: f32,
        height: f32,
    ) -> Element<'a, Message> {
        let look = &self.look;
        let colour = crate::output::fit::color(look.background);
        let mut layers = stack![];
        if let Some(path) = &look.image {
            layers = layers.push(
                image(image::Handle::from_path(path))
                    .width(Fill)
                    .height(Fill)
                    .content_fit(iced::ContentFit::Cover)
                    .border_radius(look::THUMB_RADIUS),
            );
            let dim = colour.scale_alpha(look.dimming());
            layers = layers.push(container(Space::new()).width(Fill).height(Fill).style(
                move |_| container::Style {
                    background: Some(dim.into()),
                    border: iced::border::rounded(look::THUMB_RADIUS),
                    ..container::Style::default()
                },
            ));
        }
        layers = layers.push(container(crate::slide(look, body, &kind)).center(Fill));
        container(layers)
            .width(width)
            .height(height)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(colour.into()),
                border: iced::border::rounded(look::THUMB_RADIUS),
                ..container::Style::default()
            })
            .into()
    }

    /// The same picture of `resource` whole, `width` by `height`, which is
    /// its own shape: a tile of the library's Shapes.
    pub(crate) fn whole_thumbnail<'a>(
        &self,
        resource: &Resource,
        width: f32,
        height: f32,
    ) -> Element<'a, Message> {
        let made = self.thumbs.whole(resource).map(|(handle, _)| handle);
        self.thumbnail_frame(resource, made, width, height)
    }

    /// `made`, a picture of `resource`, framed `width` by `height`; the
    /// kind's icon while there is none.
    fn thumbnail_frame<'a>(
        &self,
        resource: &Resource,
        made: Option<iced::widget::image::Handle>,
        width: f32,
        height: f32,
    ) -> Element<'a, Message> {
        let Some(handle) = made else {
            // What shows time has a clock, not a passage's book.
            return self.icon_thumbnail(
                match lantern_source_clock::Clock::of(resource) {
                    Some(_) => Icon::Clock,
                    None => Icon::of(&resource.kind),
                },
                width,
                height,
            );
        };
        container(
            container(
                image(handle)
                    .width(Fill)
                    .height(Fill)
                    .content_fit(iced::ContentFit::Cover)
                    .border_radius(look::THUMB_RADIUS),
            )
            .style(|_| container::Style {
                background: Some(Color::BLACK.into()),
                border: iced::border::rounded(look::THUMB_RADIUS),
                ..container::Style::default()
            }),
        )
        .width(width)
        .height(height)
        .clip(true)
        .style(look::thumb(self.palette))
        .into()
    }

    /// A small picture that is only `icon`, `width` by `height`, framed as
    /// [`thumbnail`] frames one: for what has no picture of its own.
    ///
    /// [`thumbnail`]: App::thumbnail
    pub(crate) fn icon_thumbnail<'a>(
        &self,
        icon: Icon,
        width: f32,
        height: f32,
    ) -> Element<'a, Message> {
        let p = self.palette;
        container(look::icon(icon, height * 0.4, p.on_surface_variant))
            .center_x(width)
            .center_y(height)
            .style(look::thumb(p))
            .into()
    }

    // The panes

    /// The mode's panes under the strip, left to right, with a handle
    /// between each two. A side with nothing to show is left out, and the
    /// centre has its room. While the search is open its panel lies over
    /// the right pane, which is left empty for it (and while planning in
    /// a narrow window over the plan's edge too, so the plan's rows are
    /// not squeezed), or in a run over the plan. Room, not lines, sets
    /// them apart.
    fn panes<'a>(&'a self, layout: Layout, timing: &Timing) -> Element<'a, Message> {
        let p = self.palette;
        let page = layout.apart.page(p, self.see_through());
        // The room between two panes is a handle: drag it to size the side
        // it bounds, double-click it to let that size itself again. A line
        // shows in it, short of its top and foot, only while it's held.
        let seam = |side: Side, width: f32| {
            let held = self.windows.resizing == Some(side);
            let line = container(Space::new())
                .width(2)
                .height(Fill)
                .style(move |_| match held {
                    true => container::Style::default().background(p.primary),
                    false => container::Style::default(),
                });
            iced::widget::mouse_area(
                container(line)
                    .center_x(width)
                    .height(Fill)
                    .padding(iced::Padding::default().top(SEAM_INSET).bottom(SEAM_INSET)),
            )
            .on_press(Message::Window(WindowMsg::ResizePane(side)))
            .interaction(iced::mouse::Interaction::ResizingHorizontally)
        };
        let left = self.side_widths().0;
        let right = match self.searching.open && !self.search_over_plan() {
            true => Some(Space::new().width(self.search_room()).into()),
            false => self.pane(layout.right.pane, self.side_width(), timing),
        };
        let mut panes = row![].height(Fill);
        if let Some(content) = self.pane(layout.left.pane, left, timing) {
            let padding = layout.left.pane.padding();
            panes = panes
                .push(
                    container(content)
                        .width(left + 2.0 * padding)
                        .height(Fill)
                        .padding(padding),
                )
                .push(seam(Side::Left, GAP));
        }
        panes = panes.push(
            container(
                self.pane(layout.centre, self.centre_width(), timing)
                    .unwrap_or_else(|| Space::new().into()),
            )
            .width(Fill)
            .height(Fill)
            .padding(layout.centre.padding())
            .style(look::ground(page, iced::border::Radius::default())),
        );
        if let Some(content) = right {
            panes = panes.push(seam(Side::Right, SEAM_GRIP)).push(
                container(content)
                    .height(Fill)
                    .padding(layout.right.pane.padding()),
            );
        }
        panes.into()
    }

    /// What `pane` shows, `width` wide inside its padding; nothing when it
    /// has nothing to show.
    fn pane<'a>(&'a self, pane: Pane, width: f32, timing: &Timing) -> Option<Element<'a, Message>> {
        Some(match pane {
            Pane::Plan => self.plan_pane(width, timing),
            Pane::Session => self.session_pane(),
            Pane::Stage => self.stage_pane(width),
            // What Enter or PgDn would show: the result or step being
            // looked at, or the plan's next step.
            Pane::Next => beside(
                if self.next_previews() {
                    self.preview_section()
                } else {
                    self.next_section()
                },
                width,
            )
            .height(Fill)
            .into(),
            // No plan to say what is next.
            Pane::Picked => {
                self.stage.preview.as_ref()?;
                beside(self.preview_section(), width).into()
            }
            Pane::Library => self.side_panel(width),
            // While planning, nothing is on the projector: the picture here
            // is what is being looked at, seen on this screen only.
            Pane::Preview => self.plan_preview(width),
        })
    }

    /// What the audience sees, large, in a pane `width` wide.
    fn stage_pane(&self, width: f32) -> Element<'_, Message> {
        let p = self.palette;
        let mut live = self.on_stage_section();
        // The picture is 16:9 of its column where the card is tall enough
        // for the rest too; in a shorter one it takes what the rest leaves.
        let scene = self.stage.program.as_ref();
        let rest = [
            (true, 36.0 + PILL),
            (scene.is_some(), 36.0),
            (
                self.stage
                    .picture()
                    .is_some_and(|s| self.slide_strip(s).is_some()),
                STRIP_HEIGHT,
            ),
            (scene.is_some_and(|s| s.timed().is_some()), PILL),
        ]
        .iter()
        .filter(|(there, _)| *there)
        .map(|(_, height)| height)
        .sum::<f32>()
            + 10.0 * live.len() as f32
            + FIT_SLACK;
        let room =
            self.windows.dashboard_size.height - 2.0 * EDGE - STRIP - GAP - 2.0 * CARD_PADDING;
        let full = (width * 9.0 / 16.0).round();
        let monitor = std::mem::replace(&mut live[1], Space::new().into());
        let slot = container(monitor).width(Fill);
        live[1] = if rest + full <= room {
            slot.height(full).into()
        } else {
            slot.height(Fill).into()
        };
        let mut live = column(live).spacing(10).width(Fill).height(Fill);
        for problem in self.problems() {
            live = live.push(text(problem).size(META).color(p.error));
        }
        live.into()
    }

    /// The stage window should be open by the mode and the screens, and
    /// isn't: it was closed by hand or from outside.
    fn stage_missing(&self) -> bool {
        self.windows.stage.is_none()
            && self.service.mode != crate::mode::Mode::Plan
            && self.stage_expected()
    }

    fn on_stage_section(&self) -> Vec<Element<'_, Message>> {
        let p = self.palette;
        let scene = self.stage.program.as_ref();
        let blackout = self.stage.blackout;
        // With the stage window closed nothing here is in front of anyone.
        let closed = self.windows.stage.is_none() && self.service.mode != crate::mode::Mode::Plan;
        let state = match (scene, blackout) {
            _ if closed && self.windows.stage_lost => chip(p, "the projector is gone", Tone::Alarm),
            _ if closed && self.stage_missing() => chip(p, "the stage is closed", Tone::Alarm),
            // No second screen: this picture is all there is to see.
            (Some(_), false) if closed => chip(p, "● this screen only", Tone::Plain),
            (_, true) => chip(p, "blackout", Tone::Danger),
            (Some(_), false) if self.engine.0.off_plan().is_some() => {
                chip(p, "● live · off the plan", Tone::Live)
            }
            (Some(_), false) => chip(p, "● live", Tone::Live),
            // Without a program the projector still shows the look's image.
            (None, false) if self.look.image.is_some() => chip(p, "background", Tone::Plain),
            (None, false) => chip(p, "empty", Tone::Plain),
        };
        let mut says = row![state, Space::new().width(Fill)].align_y(Alignment::Center);
        // The phone moved the stage a moment ago: it wasn't this keyboard.
        if self.motion.by_phone() {
            says = says.push(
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
        let mut section: Vec<Element<'_, Message>> = vec![says.into()];
        // The ring says it is in front of everyone: with the stage window
        // closed it isn't, so there is none.
        let on_air = match closed {
            true => Edge::Hairline,
            false => Edge::Ring(p.tertiary),
        };
        let live: Element<'_, Message> = match scene {
            _ if blackout => empty_monitor(
                p,
                &format!(
                    "The projector is black. {} brings it back.",
                    keys::label(Op::Blackout)
                ),
                Edge::None,
            ),
            // A sound that can't play says why where its picture would be.
            Some(scene) if matches!(scene.media, Media::Failed { .. }) => {
                self.monitor(scene, None, on_air)
            }
            // What the audience sees: under a sound, the picture it was
            // started over.
            // Laid out with a second thing: a miniature of the stage.
            Some(_)
                if self
                    .stage
                    .picture()
                    .is_some_and(|seen| !seen.layout.is_one()) =>
            {
                let seen = self.stage.picture().expect("checked just above");
                let (content, over) = self.stage_content(seen);
                framed_with(
                    crate::stage_view::backdrop(&self.look, content, over),
                    on_air,
                    2,
                )
            }
            _ if self.stage.picture().is_some() => {
                let seen = self.stage.picture().expect("checked just above");
                match self.media.content(seen.id) {
                    // A video on the projector plays here too, as it
                    // plays there.
                    Some(Content::Video { player, .. })
                        if scene.is_some_and(|scene| scene.id == seen.id) =>
                    {
                        self.playing(seen.id, player, on_air)
                    }
                    content => self.monitor(seen, content, on_air),
                }
            }
            // What the audience sees with nothing on: the look's image.
            _ if self.look.image.is_some() => framed_with(
                crate::stage_view::backdrop(
                    &self.look,
                    Space::new(),
                    crate::stage_view::Over::Nothing,
                ),
                Edge::None,
                SQUARE_INSET,
            ),
            _ => empty_monitor(p, "Nothing on the projector", Edge::None),
        };
        // And it is dimmed, so it never reads as what the room sees.
        let live = match closed {
            true => stack![
                live,
                container(Space::new())
                    .width(Fill)
                    .height(Fill)
                    .style(move |_| container::Style {
                        background: Some(Palette::tint(p.surface, CLOSED_DIM).into()),
                        border: iced::Border {
                            radius: look::ROW_RADIUS.into(),
                            ..iced::Border::default()
                        },
                        ..container::Style::default()
                    }),
            ]
            .into(),
            false => live,
        };
        // What was just taken comes over from Up next and settles.
        section.push(match self.motion.ring() {
            Some(t) => iced::widget::float(live)
                .scale(0.94 + 0.06 * t)
                .translate(move |_, _| iced::Vector::new(48.0 * (1.0 - t), 0.0))
                .into(),
            None => live,
        });
        if let Some(scene) = scene {
            section.push(self.caption(scene));
            // Under a sound, the slides are those of the picture it plays
            // over: they go on turning.
            if let Some(strip) = self.stage.picture().and_then(|s| self.slide_strip(s)) {
                section.push(strip);
            }
            if let Some(attachments) = self.attachments(scene) {
                section.push(attachments);
            }
            if let Some(timed) = scene.timed() {
                section.push(self.transport(timed));
            }
            if let Some(back) = self.back_to_slides() {
                section.push(back);
            }
        }
        if let Some(apart) = self.apart_line() {
            section.push(apart);
        }
        // Blackout is in the strip; what's left here empties the stage,
        // and puts back what the last take took off, saying what.
        let undo: Element<'_, Message> = match self.undo_take_words() {
            Some(words) => pill(
                p,
                &words,
                Tone::Plain,
                PILL,
                Some(Message::Key {
                    op: Op::Undo,
                    only_if_empty: false,
                }),
            )
            .into(),
            None => Space::new().into(),
        };
        section.push(
            row![
                container(undo).width(Fill).clip(true),
                hinted(
                    p,
                    pill(
                        p,
                        "Clear the stage",
                        Tone::Plain,
                        PILL,
                        scene.is_some().then_some(Message::Key {
                            op: Op::Clear,
                            only_if_empty: false,
                        })
                    ),
                    keys::with_key("Take it off the projector", Op::Clear),
                    tooltip::Position::Top,
                ),
            ]
            .into(),
        );
        section
    }

    /// What is being looked at, beside the stage in a show and at
    /// the foot of the search panel: its picture, its name, and what can
    /// be done with it.
    fn preview_section(&self) -> Vec<Element<'_, Message>> {
        let scene = self.stage.preview.as_ref();
        let cued = self.cued_alone();
        let mut section: Vec<Element<'_, Message>> = vec![
            heading(self.palette, "Preview"),
            self.preview_picture(cued.as_ref(), Edge::Ring(self.palette.primary)),
        ];
        match (scene, &cued) {
            (Some(scene), _) => section.push(self.caption(scene)),
            (None, Some(step)) => {
                section.push(single_line(step.label.clone()).size(BODY).font(BOLD).into());
            }
            (None, None) => {}
        }
        // A rehearsal's buttons sit under what it shows.
        if let Some(controls) = self.rehearsal_controls() {
            section.push(controls);
        }
        section.extend(self.preview_acts(Length::Fill));
        section
    }

    /// While planning, what is being looked at, on this screen only, in a
    /// pane `width` wide: its picture in its own frame, its slides or
    /// pages, its name, a table of what it is, and what can be done with
    /// it.
    fn plan_preview(&self, width: f32) -> Element<'_, Message> {
        let p = self.palette;
        // The bar has its own room beside what scrolls, as in every pane.
        let inside = width - lantern_ui::SCROLLBAR_GUTTER;
        let mut head = row![
            caption(p, "PREVIEW"),
            hinted(
                p,
                look::icon(Icon::ScreenOff, 13.0, p.on_surface_variant),
                "Seen here only: nothing reaches the projector while planning".to_string(),
                tooltip::Position::Bottom,
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        // In a rehearsal: which step of how many this is.
        if let Some((at, all)) = self.service.rehearsal.as_ref().and_then(|r| r.place()) {
            head = head.push(Space::new().width(Fill)).push(chip(
                p,
                &format!("{at} / {all}"),
                Tone::Selected,
            ));
        }
        // The step whose name and facts are under it, as lined up.
        let mut preview: Vec<Element<'_, Message>> = vec![
            head.into(),
            self.preview_picture(self.previewed_step().as_ref(), Edge::Hairline),
        ];
        if let Some(controls) = self.rehearsal_controls() {
            preview.push(controls);
        }
        let frames = self.frames();
        let count = (!frames.is_empty()).then_some(frames.len());
        if let Some(film) = self.filmstrip(frames, inside) {
            preview.push(film);
        }
        // Its name, a step of the plan's in `primary`, and its facts.
        let plan = self.engine.0.plan();
        let named = match (self.previewed_step(), self.stage.preview.as_ref()) {
            (Some(step), _) => plan.position(step.id).map(|at| {
                let facts = step_facts(&plan, at, &self.step_length(&step), self.known(&step));
                (step.label, p.primary, facts)
            }),
            (None, Some(scene)) => {
                let facts = item_facts(&scene.resource, self.known_of(&scene.resource), count);
                Some((scene.resource.title.clone(), p.on_surface, facts))
            }
            (None, None) => None,
        };
        if let Some((name, colour, facts)) = named {
            preview.push(single_line(name).size(BODY).font(BOLD).color(colour).into());
            if !facts.is_empty() {
                preview.push(facts_table(p, &plan.section_colors(), facts));
            }
        }
        if let Some(listen) = self.listen() {
            preview.push(listen);
        }
        preview.push(
            row(self.preview_acts(Length::Shrink))
                .spacing(6)
                .wrap()
                .vertical_spacing(6)
                .into(),
        );
        let mut preview = beside(preview, inside);
        for problem in self.problems() {
            preview = preview.push(text(problem).size(META).color(p.error));
        }
        if let Some((id, CardAt::Preview)) = self.card_open()
            && let Some(step) = self.previewed_step().filter(|step| step.id == id)
        {
            preview = preview.push(self.look_and_timing_card(&step, CardAt::Preview));
        }
        scrolling(preview.padding(iced::Padding::default().bottom(SCROLL_FOOT)))
            .width(width)
            .id(PREVIEW)
            .into()
    }

    /// Listen, under what is looked at while planning when it is a sound
    /// or a video file: it plays on the audition, apart from the stage, and
    /// pressed again it stops. Nothing outside planning, where the room
    /// would hear it.
    fn listen(&self) -> Option<Element<'_, Message>> {
        if self.service.mode != crate::mode::Mode::Plan {
            return None;
        }
        let resource = match (self.previewed_step(), self.stage.preview.as_ref()) {
            (Some(step), _) => match step.action {
                Action::Show { resource } => resource,
                _ => return None,
            },
            (None, Some(scene)) => (*scene.resource).clone(),
            (None, None) => return None,
        };
        let path = crate::media::audition::auditionable(&resource)?;
        let p = self.palette;
        let playing = self.audition.playing() == Some(path.as_path());
        let (icon, label, tone, about) = match playing {
            true => (Icon::Stop, "Stop", Tone::Selected, "Stop listening"),
            false => (
                Icon::Sound,
                "Listen",
                Tone::Plain,
                "Hear it here, while planning: nothing reaches the stage",
            ),
        };
        let ink = look::pill_colours(p, tone).1;
        Some(hinted(
            p,
            button(
                row![
                    look::icon(icon, 13.0, ink),
                    text(label).size(META).font(MEDIUM),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .height(PILL_SMALL)
            .padding([0, 12])
            .on_press(Message::Audition(
                crate::media::audition::AuditionMsg::Toggle(path),
            ))
            .style(look::pill(p, tone)),
            about.to_string(),
            tooltip::Position::Top,
        ))
    }

    /// The selected plan step when it shows nothing of its own (a black
    /// screen, a live slot): it still lines up in the preview, ready to
    /// show.
    fn cued_alone(&self) -> Option<Step> {
        self.cued()
            .filter(|step| !matches!(step.action, Action::Show { .. }))
    }

    /// What is being looked at, as a monitor with `edge`: what the
    /// preview holds, else the picture of `cued`, the step the caller
    /// shows when nothing is lined up, else an empty monitor.
    fn preview_picture(&self, cued: Option<&Step>, edge: Edge) -> Element<'_, Message> {
        match (self.stage.preview.as_ref(), cued) {
            (Some(scene), _) => {
                let content = self.media.preloaded(&scene.resource.id);
                self.monitor(scene, content, edge)
            }
            (None, Some(step)) => self.step_picture(step, edge),
            (None, None) => empty_monitor(self.palette, "", edge.empty()),
        }
    }

    /// The plan's step being looked at: the selected one, while the
    /// preview shows it or nothing, and no search result is picked.
    fn previewed_step(&self) -> Option<Step> {
        if self.searching.search.picked().is_some() {
            return None;
        }
        let step = self.cued()?;
        match (&self.stage.preview, &step.action) {
            (None, _) => Some(step),
            (Some(scene), Action::Show { resource }) if resource.shows_same(&scene.resource) => {
                Some(step)
            }
            (Some(_), _) => None,
        }
    }

    /// The resource [`Op::AddToPlan`] would add: while searching, the
    /// result picked or else the first; otherwise what the preview holds.
    pub(crate) fn to_add(&self) -> Option<std::sync::Arc<lantern_engine::Resource>> {
        let search = &self.searching.search;
        if search.text().is_empty() {
            self.engine
                .0
                .stage()
                .preview
                .map(|scene| scene.resource.clone())
        } else {
            search.picked().cloned().or_else(|| search.first())
        }
    }

    /// Whether [`Op::AddToPlan`] has something to add.
    fn addable(&self) -> bool {
        self.to_add().is_some()
    }

    /// What can be done with what is being looked at, as pills `wide`:
    /// planning adds it (a step of the plan has its own: see
    /// [`App::step_acts`]), a run or Live shows it, and a run unlocked for
    /// a change does either. With a step selected and something else picked,
    /// the pick takes the step's place, keeping where it is and how long
    /// it has. Each says its key once the pointer rests on it.
    fn preview_acts(&self, wide: Length) -> Vec<Element<'_, Message>> {
        let p = self.palette;
        if self.service.mode == crate::mode::Mode::Plan
            && let Some(step) = self.previewed_step()
        {
            return vec![self.step_acts(&step)];
        }
        let has = self.stage.preview.is_some() || self.cued_alone().is_some();
        // Looking at a step of the plan (not a search result): adding it
        // would add it a second time, so the button says so.
        let in_plan = self.previewed_step().is_some();
        let add = if in_plan { "Add again" } else { "Add" };
        let show = hinted(
            p,
            pill(
                p,
                "Show now",
                Tone::Selected,
                PILL,
                has.then_some(op(Op::Take)),
            )
            .width(wide),
            keys::with_key("Put it on the projector", Op::Enter),
            tooltip::Position::Top,
        );
        let together = match self.searching() {
            true => self.searching.search.together().len(),
            false => 0,
        };
        let can_add = together > 0 || self.addable();
        let adds = |tone, label: &str, key: Op| {
            hinted(
                p,
                pill(p, label, tone, PILL, can_add.then_some(op(Op::AddToPlan))).width(wide),
                keys::with_key("After the selected step", key),
                tooltip::Position::Top,
            )
        };
        let add_together = format!("Add {together} to the plan");
        let mut acts = vec![match (self.service.mode, self.can_edit()) {
            (crate::mode::Mode::Plan, _) if together > 1 => {
                adds(Tone::Selected, &add_together, Op::AddToPlan)
            }
            (crate::mode::Mode::Plan, _) => adds(Tone::Selected, "Add to the plan", Op::Enter),
            (crate::mode::Mode::Show, true) => column![show, adds(Tone::Plain, add, Op::AddToPlan)]
                .spacing(4)
                .into(),
            _ => show,
        }];
        if let Some((step, _)) = self.replaceable() {
            acts.push(
                pill(
                    p,
                    &format!("Replace “{}” with it", step.label),
                    Tone::Plain,
                    PILL,
                    Some(Message::PlanEdit(PlanEditMsg::ReplaceStep(step.id))),
                )
                .width(wide)
                .into(),
            );
        }
        acts
    }

    /// What can be done to the plan's step looked at while planning, as
    /// pills on a line, wherever the step is looked at: Replace opens the
    /// search for what goes in its place (picked there, it offers to
    /// replace it), Look & timing opens how it looks and fades, and Remove
    /// takes it out, last and in the colour of what is wrong.
    fn step_acts(&self, step: &Step) -> Element<'_, Message> {
        let p = self.palette;
        let can = self.can_edit();
        // Small, as the strip's Save, so the three fit across the pane.
        let act = |label: &str, tone: Tone, message: Message| {
            button(container(text(label.to_string()).size(META).font(MEDIUM)).center_y(Fill))
                .height(PILL_SMALL)
                .padding([0, 12])
                .on_press_maybe(can.then_some(message))
                .style(look::pill(p, tone))
        };
        let mut acts = vec![hinted(
            p,
            act("Replace", Tone::Plain, op(Op::Search)),
            format!(
                "Find what goes here instead, then Replace “{}” with it",
                step.label
            ),
            tooltip::Position::Top,
        )];
        if matches!(step.action, Action::Show { .. }) {
            let tone = match self.card_open() == Some((step.id, CardAt::Preview)) {
                true => Tone::Selected,
                false => Tone::Plain,
            };
            acts.push(hinted(
                p,
                act(
                    "Look & timing",
                    tone,
                    Message::SidePanel(SidePanelMsg::LookAndTiming(step.id)),
                ),
                "Where its picture and sound come from, and how it fades".to_string(),
                tooltip::Position::Top,
            ));
        }
        acts.push(hinted(
            p,
            button(container(text("Remove").size(META).font(MEDIUM)).center_y(Fill))
                .height(PILL_SMALL)
                .padding([0, 8])
                .on_press_maybe(can.then_some(Message::PlanEdit(PlanEditMsg::Remove(step.id))))
                .style(look::pill_clear(p.error)),
            keys::with_key("Remove", Op::RemoveStep),
            tooltip::Position::Top,
        ));
        row(acts).spacing(6).wrap().vertical_spacing(6).into()
    }

    /// The selected step and what is picked to put in its place: a search
    /// result or a file of the library, other than what the step shows
    /// already. Nothing when the mode wouldn't let the step change.
    pub(crate) fn replaceable(&self) -> Option<(Step, std::sync::Arc<Resource>)> {
        self.replaceable_at(self.selected?)
    }

    /// The same for any step: the row under the pointer offers it too.
    pub(crate) fn replaceable_at(&self, id: StepId) -> Option<(Step, std::sync::Arc<Resource>)> {
        let plan = self.engine.0.plan();
        let step = plan.get(id)?.clone();
        let Action::Show { resource: shown } = &step.action else {
            return None;
        };
        let running = self.plays_a_plan();
        if !self.can_edit() || (running && !self.ahead(&plan, step.id)) {
            return None;
        }
        let pick = self
            .searching
            .search
            .picked()
            .cloned()
            .or_else(|| self.shelf.pick.as_ref().and_then(|id| self.shelf_file(id)))?;
        (!pick.shows_same(shown)).then_some((step, pick))
    }

    fn next_section(&self) -> Vec<Element<'_, Message>> {
        let p = self.palette;
        // Off the plan, what matters is the way back: the step the plan is
        // waiting at, and a button that shows it again.
        if let Some(step) = self.engine.0.off_plan() {
            // One way on, on the clicker: through what is shown on the
            // fly, then back to where the plan was left. While the detour
            // has slides left, going straight back is a button of its own.
            let (label, moves) = self.next_label();
            let mut section = vec![
                heading(p, "The plan is waiting"),
                self.step_picture(&step, Edge::Ring(p.primary)),
                single_line(step.label.clone()).size(BODY).font(BOLD).into(),
            ];
            if !matches!(self.next_press(), crate::press::NextPress::BackToPlan(_)) {
                section.push(
                    pill(
                        p,
                        "Back to the plan",
                        Tone::Plain,
                        PILL,
                        Some(Message::Show(ShowMsg::Resume)),
                    )
                    .width(Fill)
                    .into(),
                );
            }
            section.push(Space::new().height(Fill).into());
            section.push(
                primary_cta(p, None, &label, moves.then_some(op(Op::Next)))
                    .width(Fill)
                    .into(),
            );
            return section;
        }
        let next = self.engine.0.up_next();
        // Its heading wears the rail's mark for what is next, and counts
        // down when the step on now goes on by itself.
        let ring = container(Space::new().width(10).height(10)).style(move |_| container::Style {
            border: iced::Border {
                color: p.tertiary,
                width: 2.0,
                radius: 5.0.into(),
            },
            ..container::Style::default()
        });
        let mut head = row![ring, heading(p, "Up next"), Space::new().width(Fill)]
            .spacing(8)
            .align_y(Alignment::Center);
        if let Some(left) = self.goes_on_in().filter(|_| next.is_some()) {
            head = head
                .push(look::icon(Icon::Joined, 13.0, p.tertiary))
                .push(text(length::clock(left)).size(META).color(p.tertiary));
        }
        let mut section: Vec<Element<'_, Message>> = vec![head.into()];
        section.push(match &next {
            Some(step) => self.step_picture(step, Edge::Ring(p.primary)),
            // Nothing next isn't always the end: there may be no plan, or
            // one with nothing in it to show yet.
            None => {
                let plan = self.engine.0.plan();
                let steps = plan.steps().iter().any(|step| !step.is_section());
                empty_monitor(
                    p,
                    if !self.plan_files.plans.has_plan(&plan) {
                        "No plan open"
                    } else if !steps {
                        "This plan has no steps yet"
                    } else {
                        "The end of the plan"
                    },
                    Edge::None,
                )
            }
        });
        if let Some(step) = &next {
            section.push(single_line(step.label.clone()).size(BODY).font(BOLD).into());
            // What is noted of it, read before it comes: and of a section
            // it begins.
            let plan = self.engine.0.plan();
            let reached = |id| self.engine.0.reached(id);
            let mut noted = crate::plan::notes::on_step(&plan, step.id, true, &reached);
            noted.retain(|(note, ..)| {
                plan.note(*note).is_some_and(|note| {
                    note.on
                        .iter()
                        .all(|on| matches!(on, lantern_engine::NoteOn::Step(_)))
                })
            });
            for (_, n, words) in noted {
                section.push(crate::plan::notes::said(p, n, words));
            }
        }
        // The one solid button of a run, at the foot of its pane where
        // the hand finds it.
        let (label, moves) = self.next_label();
        section.push(Space::new().height(Fill).into());
        section.push(
            primary_cta(p, None, &label, moves.then_some(op(Op::Next)))
                .width(Fill)
                .into(),
        );
        section
    }

    /// A sound playing apart from the program that the step `id` set: in
    /// the bed, or as the background track.
    pub(crate) fn apart_of(&self, id: StepId) -> Option<&Scene> {
        self.aparts()
            .into_iter()
            .find_map(|(scene, owner, _)| (owner == id).then_some(scene))
    }

    /// How much of the sound the step `id` set has played, 0 to 1, while
    /// it plays apart from the program, its own or kept going.
    pub(crate) fn apart_played(&self, id: StepId) -> Option<f32> {
        let scene = self.apart_of(id)?;
        crate::plan::pane::progress(&scene.media, &scene.resource).map(|(_, done)| done)
    }

    /// The sounds playing apart from the program that the plan put on,
    /// each with the step that set it and whether it is the background
    /// track.
    fn aparts(&self) -> Vec<(&Scene, StepId, bool)> {
        let engine = &self.engine.0;
        [
            (self.stage.bed.as_ref(), engine.plays_apart(), false),
            (self.stage.track.as_ref(), engine.background(), true),
        ]
        .into_iter()
        .filter_map(|(scene, of, track)| {
            let scene = scene?;
            let (_, owner) = of.filter(|(playing, _)| *playing == scene.id)?;
            Some((scene, owner, track))
        })
        .collect()
    }

    /// What plays apart from the program, said under what is on, one
    /// line each: its name, how far it has played, and whether it is the
    /// background track, came from an earlier step, or plays lowered.
    fn apart_line(&self) -> Option<Element<'_, Message>> {
        let p = self.palette;
        let plan = self.engine.0.plan();
        let current = self.engine.0.current_step().map(|step| step.id);
        let mut all = column![].spacing(8);
        let aparts = self.aparts();
        if aparts.is_empty() {
            return None;
        }
        for (scene, owner, track) in aparts {
            let mut how = Vec::new();
            if track {
                how.push("background track".to_string());
            }
            if let Some(owner) = plan.get(owner).filter(|owner| Some(owner.id) != current) {
                how.push(format!("from {}", owner.label));
            }
            if track && self.stage.lowered {
                how.push("lowered".to_string());
            }
            let progress = crate::plan::pane::progress(&scene.media, &scene.resource);
            let mut line = row![
                look::icon(Icon::Music, 14.0, p.on_surface_variant),
                single_line(scene.resource.title.clone())
                    .size(BODY)
                    .font(BOLD),
                Space::new().width(Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            if let Some((far, _)) = &progress {
                line = line.push(text(far.clone()).size(META).color(p.on_surface_variant));
            }
            let mut lines = column![line].spacing(3);
            if !how.is_empty() {
                lines = lines.push(text(how.join(" · ")).size(META).color(p.on_surface_variant));
            }
            if let Some((_, done)) = progress {
                lines = lines.push(crate::plan::pane::bar(p, done, p.tertiary, 0.0));
            }
            all = all.push(lines);
        }
        Some(all.into())
    }

    /// What PgDn does now, for its button, and whether it does anything:
    /// the next slide or page of what's on stage while it has one, and
    /// only then the plan's next step.
    /// What Enter on a search result does in a show, as the search says
    /// it, and whether it goes straight on the projector: the engine
    /// decides ([`lantern_engine::Engine::on_enter`]). With no plan, or in
    /// a plan's slot for searching, it shows it; in a show of a plan it
    /// lines it up, and a second Enter shows what is lined up. `None`
    /// while planning, where Enter adds to the plan.
    pub(crate) fn enter_hint(&self) -> Option<(String, bool)> {
        if self.service.mode != crate::mode::Mode::Show {
            return None;
        }
        let key = keys::label(Op::Enter);
        Some(match self.engine.0.on_enter() {
            lantern_engine::Enter::Show => (format!("{key} shows it"), true),
            lantern_engine::Enter::LineUp
                if self.searching.search.picked().is_some() && self.stage.preview.is_some() =>
            {
                (format!("{key} again shows it"), false)
            }
            lantern_engine::Enter::LineUp => (format!("{key} lines it up"), false),
        })
    }

    /// The undo of a take, as its button says it: "Undo take · put back
    /// page 1 of Sermon Notes · Ctrl+Z". `None` where undo is not of
    /// takes, or there is nothing to put back.
    pub(crate) fn undo_take_words(&self) -> Option<String> {
        if !self.undoes_takes() {
            return None;
        }
        let what = self.engine.0.undo_take_label()?;
        Some(keys::with_key(
            &format!("Undo take · put back {what}"),
            Op::Undo,
        ))
    }

    /// What the next press does, as its button says it with its key, and
    /// whether it does anything ([`App::next_press`]).
    pub(crate) fn next_label(&self) -> (String, bool) {
        let press = self.next_press();
        (keys::with_key(&press.words(), Op::Next), press.moves())
    }

    /// A plan step as a monitor: its first slide or picture, or what kind
    /// of step it is.
    fn step_picture(&self, step: &Step, edge: Edge) -> Element<'_, Message> {
        let p = self.palette;
        match &step.action {
            Action::Show { resource } => self.picture(
                // A countdown still to come shows where it will start.
                match lantern_source_clock::Clock::of(resource) {
                    Some(clock) => Some(clock.text(None, length::now_of_day())),
                    None => resource
                        .location
                        .as_text()
                        .and_then(|body| self.slides.slides(body).first().cloned()),
                },
                self.slide_kind(resource, 0),
                0,
                self.media.preloaded(&resource.id),
                self.thumbs.get(resource),
                self.loading_note(resource),
                edge,
            ),
            Action::Live { hint, .. } => {
                match hint.as_ref().filter(|q| !q.text.trim().is_empty()) {
                    Some(query) => empty_monitor(
                        p,
                        &format!(
                            "A live slot: “{}” opens when you get there",
                            query.text.trim()
                        ),
                        edge.empty(),
                    ),
                    None => {
                        empty_monitor(p, "A live slot: search when you get there", edge.empty())
                    }
                }
            }
            Action::Blank => empty_monitor(p, "A black screen", edge.empty()),
            Action::Note | Action::Section { .. } => {
                empty_monitor(p, "A note for you, nothing on stage", edge.empty())
            }
        }
    }

    /// The selected plan step, ready to show (a section stands for its
    /// first step).
    pub(crate) fn cued(&self) -> Option<Step> {
        let selected = self.selected?;
        // Read in place: this runs on every message, and only the step
        // found is copied, not the plan.
        self.engine.0.read_plan(|plan| {
            let at = plan.position(selected)?;
            plan.steps()[at..].iter().find(|s| !s.is_section()).cloned()
        })
    }

    /// A picture of a scene: its image or page, its current slide, or a label.
    pub(crate) fn monitor<'a>(
        &'a self,
        scene: &'a Scene,
        content: Option<&'a Content>,
        edge: Edge,
    ) -> Element<'a, Message> {
        if let Media::Failed { reason } = &scene.media {
            return framed(
                text(format!("Can't show this: {reason}"))
                    .size(BODY)
                    .color(self.palette.error),
                edge,
            );
        }
        let loading = self.loading_note(&scene.resource);
        self.picture(
            self.scene_text(scene),
            self.slide_kind(&scene.resource, scene.frame()),
            scene.frame(),
            content,
            self.thumbs.get(&scene.resource),
            loading,
            edge,
        )
    }

    /// The video on the projector, playing in the live monitor: the same
    /// player the stage draws, so it costs no second decode. It carries
    /// the stage's own end and error messages, because whichever of the
    /// two is drawn first hears of them, and with the stage window closed
    /// this is the only one there is.
    fn playing<'a>(
        &'a self,
        scene: lantern_engine::SceneId,
        player: &'a iced_video_player::Video,
        edge: Edge,
    ) -> Element<'a, Message> {
        framed_with(
            stage::picture(player, Message::Feed(FeedMsg::Ended(scene)), move |why| {
                Message::Feed(FeedMsg::Broke(scene, why))
            }),
            edge,
            SQUARE_INSET,
        )
    }

    /// What a monitor shows: the slide's text, the loaded image or page, a
    /// video's `still` (its thumbnail) marked as a video, or `loading`
    /// until something has loaded, over the still when there is one.
    // Each is a different thing the picture may be made of.
    #[allow(clippy::too_many_arguments)]
    fn picture<'a>(
        &'a self,
        slide: Option<String>,
        kind: crate::stage_view::Slide,
        frame: usize,
        content: Option<&'a Content>,
        still: Option<image::Handle>,
        loading: String,
        edge: Edge,
    ) -> Element<'a, Message> {
        let p = self.palette;
        // A still with a few words in its corner: which video this is
        // matters more than that it is one.
        let marked = |still: &image::Handle, icon: Option<Icon>, words: String| {
            let mut mark = row![].spacing(4).align_y(Alignment::Center);
            if let Some(icon) = icon {
                mark = mark.push(look::icon(icon, 14.0, Color::WHITE));
            }
            // White on a dark scrim: it reads over any still.
            let mark = container(
                mark.push(
                    text(words)
                        .size(META)
                        .color(Color::WHITE)
                        .wrapping(text::Wrapping::None),
                ),
            )
            .padding([3, 8])
            .style(|_| container::Style {
                background: Some(Color::BLACK.scale_alpha(0.7).into()),
                border: iced::Border {
                    radius: look::PILL_RADIUS.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            });
            framed_with(
                stack![
                    thumb(still),
                    container(mark)
                        .align_left(Fill)
                        .align_bottom(Fill)
                        .padding(8),
                ],
                edge,
                ROUND_INSET,
            )
        };
        let picture: Element<'a, Message> = match (slide, content) {
            (None, Some(Content::Video { .. })) if still.is_some() => {
                return marked(still.as_ref().unwrap(), Some(Icon::Play), "video".into());
            }
            // YouTube's player shows in a window of its own: here, its still.
            (None, Some(Content::Official { .. })) if still.is_some() => {
                return marked(
                    still.as_ref().unwrap(),
                    Some(Icon::Play),
                    "in YouTube's player".into(),
                );
            }
            (None, None) if still.is_some() => {
                return marked(still.as_ref().unwrap(), None, loading);
            }
            // A slide is a miniature of the stage.
            (Some(body), _) => {
                let look = &self.look;
                return framed_with(
                    crate::stage_view::backdrop(
                        look,
                        crate::slide(look, body, &kind),
                        crate::stage_view::Over::Text,
                    ),
                    edge,
                    SQUARE_INSET,
                );
            }
            // A picture fills its frame, as a still does.
            (None, Some(Content::Image(handle))) => {
                return framed_with(thumb(handle), edge, ROUND_INSET);
            }
            (None, Some(Content::Pages(pages))) => {
                return framed_with(thumb(&pages[frame.min(pages.len() - 1)]), edge, ROUND_INSET);
            }
            (None, Some(Content::Video { .. })) => row![
                look::icon(Icon::Play, 18.0, p.on_surface_variant),
                text("video").size(BODY).color(p.on_surface_variant),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            (None, Some(Content::Official { .. })) => row![
                look::icon(Icon::Play, 18.0, p.on_surface_variant),
                text("in YouTube's player")
                    .size(BODY)
                    .color(p.on_surface_variant),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            (None, Some(Content::Sound(_))) => row![
                look::icon(Icon::Music, 18.0, p.on_surface_variant),
                text("sound").size(BODY).color(p.on_surface_variant),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            (None, None) => text(loading).size(BODY).color(p.on_surface_variant).into(),
        };
        framed(picture, edge)
    }

    fn loading_note(&self, resource: &Resource) -> String {
        self.download_state(resource)
            .unwrap_or_else(|| "loading…".into())
    }

    /// A YouTube video's download state while it's worth saying ("queued",
    /// "downloading 42%", why it failed), or `None`. Ready is how things
    /// should be, so it goes without saying.
    /// How far a step's download has come, from 0 to 1, while it is
    /// queued or under way: what its ring shows.
    pub(crate) fn download_part(&self, resource: &Resource) -> Option<f32> {
        let video = YoutubeVideo::of(resource)?;
        match self.downloads.0.state(&video.id)? {
            crate::media::youtube::Download::Queued => Some(0.0),
            crate::media::youtube::Download::Running(percent) => Some(percent / 100.0),
            _ => None,
        }
    }

    pub(crate) fn download_state(&self, resource: &Resource) -> Option<String> {
        let video = YoutubeVideo::of(resource)?;
        self.downloads
            .0
            .state(&video.id)
            .filter(|state| !matches!(state, crate::media::youtube::Download::Ready(_)))
            .map(|state| state.to_string())
    }

    /// The scene's title, and one line of what it is and where in it the
    /// stage is: "Juan 3:16-17 / RV1909 · slide 1 of 2".
    fn caption<'a>(&self, scene: &'a Scene) -> Element<'a, Message> {
        let p = self.palette;
        let resource = &scene.resource;
        let mut facts: Vec<String> = resource.subtitle.iter().cloned().collect();
        match &scene.media {
            // One page of a deck or a PDF, opened into a step of its own:
            // its title says which.
            Media::Frames { .. } if resource.page_of().is_some() => {}
            Media::Frames { frame, count } => facts.extend(match count {
                Some(count) if count.get() == 1 => None,
                Some(count) => Some(format!("{} {} of {count}", unit(resource), frame + 1)),
                None => Some(format!("{} {}", unit(resource), frame + 1)),
            }),
            Media::Timed(_) => {}
            Media::Failed { .. } => facts.push("failed".into()),
        }
        if let Some(download) = self.download_state(resource) {
            facts.push(download);
        }
        // A sound says what it plays over, and where in it the stage is.
        if let Some(under) = self.stage.under.as_ref().filter(|_| scene.sounds_only())
            && self
                .stage
                .program
                .as_ref()
                .is_some_and(|on| on.id == scene.id)
        {
            let at = match &under.media {
                Media::Frames {
                    frame,
                    count: Some(count),
                } if count.get() > 1 => {
                    format!(" · {} {} of {count}", unit(&under.resource), frame + 1)
                }
                _ => String::new(),
            };
            facts.push(format!("over {}{at}", under.resource.title));
        }
        column![
            single_line(&resource.title).size(BODY).font(BOLD),
            single_line(facts.join(" · "))
                .size(META)
                .color(p.on_surface_variant),
        ]
        .spacing(2)
        .into()
    }

    /// A button for each thing the slide on stage plays or links to: a
    /// video kept in the deck, a YouTube video, a picture.
    fn attachments<'a>(&self, scene: &Scene) -> Option<Element<'a, Message>> {
        let p = self.palette;
        let (deck, slides) = self.attached.as_ref()?;
        let on_slide = slides
            .get(scene.frame())
            .filter(|_| *deck == scene.resource.id)?;
        if on_slide.is_empty() {
            return None;
        }
        let buttons = on_slide.iter().enumerate().map(|(n, resource)| {
            let (icon, label) = attachment_name(resource, n, on_slide.len());
            button(
                container(
                    row![
                        look::icon(icon, 16.0, p.primary),
                        text(label).size(BODY).font(BOLD),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .center_y(Fill),
            )
            .height(PILL)
            .padding([0, 16])
            .on_press(Message::Show(ShowMsg::Attachment(n)))
            .style(look::pill(p, Tone::Selected))
            .into()
        });
        Some(
            row![
                text("On this slide").size(META).color(p.on_surface_variant),
                row(buttons).spacing(6).wrap(),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
        )
    }

    /// The way back to the deck, while what one of its slides played or
    /// linked to is on stage.
    fn back_to_slides<'a>(&self) -> Option<Element<'a, Message>> {
        let p = self.palette;
        let left = self.left.as_ref().filter(|_| self.left_for_program())?;
        Some(
            row![
                pill(
                    p,
                    &format!("Back to slide {}", left.frame + 1),
                    Tone::Selected,
                    PILL,
                    Some(Message::Show(ShowMsg::BackToSlides { next: false })),
                ),
                text(if left.more {
                    format!(
                        "{} goes on to slide {}",
                        keys::label(Op::Next),
                        left.frame + 2
                    )
                } else {
                    "It was the last slide".to_string()
                })
                .size(META)
                .color(p.on_surface_variant),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
        )
    }

    fn transport(&self, timed: &Timed) -> Element<'_, Message> {
        let p = self.palette;
        let icon = match timed.playback {
            Playback::Playing => Icon::Pause,
            Playback::Paused => Icon::Play,
            Playback::Ended => Icon::Replay,
        };
        let play = button(
            container(look::icon(icon, 18.0, p.on_primary))
                .center_x(Fill)
                .center_y(Fill),
        )
        .width(PILL)
        .height(PILL)
        .on_press(op(Op::PlayPause))
        .style(look::pill(p, Tone::Solid));
        let play = hinted(
            p,
            play,
            keys::with_key(
                match timed.playback {
                    Playback::Playing => "Pause",
                    Playback::Paused => "Play",
                    Playback::Ended => "Play it again",
                },
                Op::PlayPause,
            ),
            tooltip::Position::Top,
        );
        let position = self.scrub.unwrap_or(timed.position.as_secs_f64());
        let timeline: Element<'_, Message> = match timed.duration {
            Some(duration) if !duration.is_zero() => {
                slider(0.0..=duration.as_secs_f64(), position, |seconds| {
                    Message::Show(ShowMsg::Scrub(seconds))
                })
                .step(0.1)
                .on_release(Message::Show(ShowMsg::Scrubbed))
                .style(look::timeline(p))
                .width(Fill)
                .into()
            }
            _ => Space::new().width(Fill).into(),
        };
        // Only a live video has no length, and its position is the time
        // it has been live, which says nothing to who is showing it.
        let times = match timed.duration {
            Some(duration) => format!(
                "{} / {}",
                length::clock(Duration::from_secs_f64(position)),
                length::clock(duration)
            ),
            None => "live".to_string(),
        };
        row![
            play,
            timeline,
            text(times).size(META).color(p.on_surface_variant)
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    }
}

/// The middle pane's content, at the launcher's width.
pub(crate) fn op(op: Op) -> Message {
    Message::Key {
        op,
        only_if_empty: false,
    }
}

/// "slide" for text and decks, "page" for documents, "frame" for anything else.
/// The tint for an issue: amber for what may sort itself out, red for what
/// won't, plain when ready.
pub(crate) fn level_tone(level: Option<Level>) -> Tone {
    match level {
        None => Tone::Plain,
        Some(Level::Waiting) => Tone::Live,
        Some(Level::Problem) => Tone::Danger,
    }
}

impl App {
    /// The slides (verses, stanzas, pages) of what's on stage, the current
    /// one marked; clicking one shows it. A passage's slides are named by
    /// its verses. Nothing for a scene of one slide or a timeline.
    fn slide_strip<'a>(&self, scene: &Scene) -> Option<Element<'a, Message>> {
        let p = self.palette;
        let Media::Frames {
            frame,
            count: Some(count),
        } = &scene.media
        else {
            return None;
        };
        let count = count.get();
        if count < 2 {
            return None;
        }
        let labels = self.slide_labels(scene, count);
        let chips = labels.into_iter().enumerate().map(|(n, label)| {
            let tone = if n == *frame {
                Tone::Selected
            } else {
                Tone::Plain
            };
            button(
                text(label)
                    .size(META)
                    .font(if n == *frame { BOLD } else { MEDIUM })
                    .color(if n == *frame {
                        p.primary
                    } else {
                        p.on_surface_variant
                    }),
            )
            .padding([4, 9])
            .on_press(Message::Show(ShowMsg::GotoFrame(n)))
            .style(look::row(p, tone))
            .into()
        });
        let strip = row(chips).spacing(4).wrap();
        Some(
            container(
                scrollable(strip)
                    .direction(scrollable::Direction::Vertical(look::slim(4.0)))
                    .style(look::scrollbar),
            )
            .max_height(STRIP_HEIGHT)
            .into(),
        )
    }
}

/// How tall the slide strip grows before it scrolls: about three rows.
const STRIP_HEIGHT: f32 = 96.0;

impl App {
    /// A name for each of the `count` slides of `scene`: a passage's by
    /// its verses, a text's by its stanzas, anything else by number.
    fn slide_labels(&self, scene: &Scene, count: usize) -> Vec<String> {
        let verses: Vec<String> = scene
            .resource
            .meta
            .get("verses")
            .map(|list| list.split(',').map(|v| v.trim().to_string()).collect())
            .unwrap_or_default();
        let labels = match scene.resource.location.as_text() {
            Some(body) => self.slides.labels(body, &verses),
            None => Vec::new(),
        };
        match labels.len() == count {
            true => labels,
            false => (1..=count).map(|n| n.to_string()).collect(),
        }
    }

    /// What the preview holds, slide by slide or page by page, as far as
    /// it is loaded already: a PDF is never opened here for it.
    fn frames(&self) -> Vec<Frame<'_>> {
        let Some(scene) = self.stage.preview.as_ref() else {
            return Vec::new();
        };
        match (
            self.media.preloaded(&scene.resource.id),
            scene.resource.location.as_text(),
        ) {
            (Some(Content::Pages(pages)), _) => pages.iter().map(Frame::Page).collect(),
            (_, Some(body)) => {
                let slides = self.slides.slides(body);
                let names = self.slide_labels(scene, slides.len());
                slides
                    .iter()
                    .zip(names)
                    .enumerate()
                    .map(|(n, (body, name))| Frame::Slide {
                        body: body.clone(),
                        kind: self.slide_kind(&scene.resource, n),
                        name,
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// `frames` small under the preview's picture, four to a row, the one
    /// shown ringed in `primary`; pressed, one is shown. Nothing for what
    /// has only one.
    fn filmstrip<'a>(&self, frames: Vec<Frame<'a>>, width: f32) -> Option<Element<'a, Message>> {
        if frames.len() < 2 {
            return None;
        }
        let p = self.palette;
        let shown = self.stage.preview.as_ref().map_or(0, Scene::frame);
        let wide = ((width - 3.0 * FILM_GAP) / 4.0).floor();
        let tall = (wide * 9.0 / 16.0).round();
        let cells = frames.into_iter().enumerate().map(|(n, frame)| {
            let (edge, thick) = match n == shown {
                true => (p.primary, 2.0),
                false => (Color::WHITE.scale_alpha(0.10), 1.0),
            };
            let (face, name): (Element<'a, Message>, _) = match frame {
                Frame::Page(page) => (
                    image(page.clone())
                        .width(Fill)
                        .height(Fill)
                        .content_fit(iced::ContentFit::Contain)
                        .border_radius(FILM_RADIUS)
                        .into(),
                    None,
                ),
                // Drawn small as the stage shows it, inside its edge so
                // the ring of the one shown stays in sight.
                Frame::Slide { body, kind, name } => (
                    self.slide_thumbnail(body, kind, wide - 2.0 * thick, tall - 2.0 * thick),
                    // A name that is only its number says nothing more.
                    Some(name).filter(|name| *name != (n + 1).to_string()),
                ),
            };
            let cell = iced::widget::mouse_area(
                container(face)
                    .center_x(wide)
                    .center_y(tall)
                    .clip(true)
                    .style(move |_| container::Style {
                        background: Some(Color::BLACK.into()),
                        border: iced::Border {
                            color: edge,
                            width: thick,
                            radius: FILM_RADIUS.into(),
                        },
                        ..container::Style::default()
                    }),
            )
            .on_press(Message::PreviewFrame(n))
            .interaction(iced::mouse::Interaction::Pointer);
            // Its name, a stanza's or a verse's, on hover.
            match name {
                Some(name) => hinted(p, cell, name, tooltip::Position::Bottom),
                None => cell.into(),
            }
        });
        let strip = row(cells)
            .spacing(FILM_GAP)
            .wrap()
            .vertical_spacing(FILM_GAP);
        // Past three rows it scrolls, and leaves the rest its room.
        Some(
            container(
                scrollable(strip)
                    .direction(scrollable::Direction::Vertical(look::slim(4.0)))
                    .style(look::scrollbar),
            )
            .max_height(3.0 * tall + 2.0 * FILM_GAP)
            .into(),
        )
    }
}

/// A slide or page of what the preview holds, in its filmstrip: the
/// page's picture, or a text slide, its kind and its name.
enum Frame<'a> {
    Page(&'a image::Handle),
    Slide {
        body: String,
        kind: crate::stage_view::Slide,
        name: String,
    },
}

/// The room between the filmstrip's pictures, and their corners.
const FILM_GAP: f32 = 4.0;
const FILM_RADIUS: f32 = 4.0;

/// The facts under the preview as a table, the one in the window: each
/// label in the quiet colour and what it says in the text colour, with a
/// hairline between rows and round them. A section's name is in its
/// colour, from `colors`.
fn facts_table<'a>(p: Palette, colors: &[(StepId, u8)], facts: Facts) -> Element<'a, Message> {
    let mut table = column![rule(p)];
    for (label, says) in facts {
        let says: Element<'a, Message> = match says {
            Says::Words(words) => text(words).size(META).color(p.on_surface).into(),
            Says::Section(id, name, rest) => row![
                text(name)
                    .size(META)
                    .font(BOLD)
                    .color(section_hue(p, colors, id)),
                text(format!(" · {rest}")).size(META).color(p.on_surface),
            ]
            .into(),
        };
        table = table
            .push(
                row![
                    text(label)
                        .size(META)
                        .color(p.on_surface_variant)
                        .width(FACT_LABEL),
                    says,
                ]
                .spacing(8)
                .padding([7, 0]),
            )
            .push(rule(p));
    }
    table.into()
}

/// How wide the column of the facts' labels is.
const FACT_LABEL: f32 = 60.0;

/// What something a slide plays or links to is called on its button, and
/// its icon: "Video", or "Video 2" as the second of several on the slide.
pub(crate) fn attachment_name(resource: &Resource, n: usize, of: usize) -> (Icon, String) {
    let (icon, what) = match resource.kind {
        _ if YoutubeVideo::of(resource).is_some() => (Icon::Play, "YouTube video"),
        lantern_engine::Kind::Video => (Icon::Play, "Video"),
        lantern_engine::Kind::Image => (Icon::Image, "Picture"),
        lantern_engine::Kind::Audio => (Icon::Music, "Sound"),
        _ => (Icon::Link, "Link"),
    };
    // Numbered only when the slide has several.
    let label = if of > 1 {
        format!("{what} {}", n + 1)
    } else {
        what.to_string()
    };
    (icon, label)
}

pub(crate) fn unit(resource: &Resource) -> &'static str {
    match resource.kind {
        lantern_engine::Kind::Text => "slide",
        lantern_engine::Kind::Presentation => "slide",
        lantern_engine::Kind::Document => "page",
        _ => "frame",
    }
}

/// How a text starts, on one line, for a row's second line: its first
/// words, up to about a row's width. `None` for an empty text.
pub(crate) fn opening(body: &str) -> Option<String> {
    const WORDS: usize = 90;
    let line = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return None;
    }
    Some(match line.char_indices().nth(WORDS) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line,
    })
}

/// A section heading: bold `primary`.
fn heading(p: Palette, label: &str) -> Element<'_, Message> {
    text(label).size(HEADING).font(BOLD).color(p.primary).into()
}

/// A source's name over its rows, with how many there are.
fn group_heading(p: Palette, name: &str, rows: usize) -> Element<'static, Message> {
    container(
        text(format!("{name} · {rows}"))
            .size(META)
            .color(p.on_surface_variant),
    )
    .padding(iced::Padding {
        top: 10.0,
        right: 12.0,
        bottom: 4.0,
        left: 12.0,
    })
    .into()
}

/// `Bible  RV1909, KJV  !b`: the source by name, what answers it, and
/// its bang, quiet, for typing it next time. Clicking it starts the bang
/// in the search box.
fn bang_row(p: Palette, bang: Bang) -> Element<'static, Message> {
    let own = OWN_SOURCES.iter().find(|own| own.bang == bang.bang);
    let answers = bang.sources.join(", ");
    let mut line = row![].spacing(8).align_y(Alignment::Center);
    if let Some(own) = own {
        line = line
            .push(look::icon(own.icon, 16.0, p.primary))
            .push(text(own.label).size(BODY).font(BOLD).color(p.primary));
    }
    // What answers it, where that says more than the name.
    let named: Element<'static, Message> = match own {
        Some(own) if answers == own.label => Space::new().into(),
        Some(_) => single_line(answers)
            .size(META)
            .color(p.on_surface_variant)
            .into(),
        None => single_line(answers)
            .size(BODY)
            .font(BOLD)
            .color(p.primary)
            .into(),
    };
    line = line.push(container(named).width(Fill));
    if bang.on_request {
        line = line.push(
            text(format!("{} to search", keys::label(Op::Enter)))
                .size(META)
                .color(p.on_surface_variant)
                .wrapping(text::Wrapping::None),
        );
    }
    line = line.push(
        text(format!("!{}", bang.bang))
            .size(META)
            .color(p.on_surface_variant)
            .wrapping(text::Wrapping::None),
    );
    button(line)
        .width(Fill)
        .padding([12, 12])
        .on_press(Message::Search(SearchMsg::Bang(bang.bang)))
        .style(look::row(p, Tone::Plain))
        .into()
}

/// A black 16:9-ish monitor with `content` centred, inside its `edge`.
fn framed<'a>(content: impl Into<Element<'a, Message>>, edge: Edge) -> Element<'a, Message> {
    framed_with(content, edge, 12)
}

/// How far inside a monitor's edge a picture with corners as round as the
/// monitor's sits (see [`thumb`]): the width of its ring.
const ROUND_INSET: u16 = 2;
/// The same for one with square corners (a slide, a video): at the ring
/// they would be drawn over the monitor's round ones, so it sits where a
/// square corner just clears the ring's inner curve.
const SQUARE_INSET: u16 = 5;

/// A monitor, its content `padding` inside its edge.
fn framed_with<'a>(
    content: impl Into<Element<'a, Message>>,
    edge: Edge,
    padding: u16,
) -> Element<'a, Message> {
    // As tall as its slot in the stage pane.
    container(content)
        .center_x(Fill)
        .center_y(Fill)
        .padding(padding)
        .clip(true)
        .style(look::monitor(edge))
        .into()
}

pub(crate) fn empty_monitor<'a>(p: Palette, note: &str, edge: Edge) -> Element<'a, Message> {
    framed(
        text(note.to_string())
            .size(META)
            .color(p.outline)
            .align_x(iced::alignment::Horizontal::Center),
        edge,
    )
}

/// A section of a side pane `width` wide: its picture is 16:9 of that.
fn beside(mut section: Vec<Element<'_, Message>>, width: f32) -> iced::widget::Column<'_, Message> {
    let monitor = std::mem::replace(&mut section[1], Space::new().into());
    section[1] = container(monitor)
        .width(Fill)
        .height((width * 9.0 / 16.0).round())
        .into();
    column(section).spacing(10).width(width)
}

fn thumb(handle: &image::Handle) -> Element<'static, Message> {
    image(handle.clone())
        .width(Fill)
        .height(Fill)
        .content_fit(iced::ContentFit::Contain)
        // Inside the monitor's edge, round as it is.
        .border_radius(look::ROW_RADIUS - f32::from(ROUND_INSET))
        .into()
}

#[cfg(test)]
mod tests {
    use super::opening;

    /// Each text in `element` with the box it is set in, laid out with no
    /// window.
    fn words(mut element: iced::Element<'_, crate::Message>) -> Vec<(String, iced::Rectangle)> {
        use iced::advanced::renderer::Headless;
        use iced::advanced::widget::{Id, Operation, Tree};
        use iced::advanced::{Layout, layout};
        struct Words(Vec<(String, iced::Rectangle)>);
        impl Operation for Words {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn text(&mut self, _: Option<&Id>, bounds: iced::Rectangle, text: &str) {
                self.0.push((text.to_string(), bounds));
            }
        }
        let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
            iced::Font::DEFAULT,
            iced::Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("a renderer that needs no window");
        let mut tree = Tree::new(element.as_widget());
        let limits = layout::Limits::new(iced::Size::ZERO, iced::Size::new(1280.0, 720.0));
        let node = element
            .as_widget_mut()
            .layout(&mut tree, &renderer, &limits);
        let mut words = Words(Vec::new());
        element
            .as_widget_mut()
            .operate(&mut tree, Layout::new(&node), &renderer, &mut words);
        words.0
    }

    #[test]
    fn a_step_selected_with_nothing_lined_up_is_pictured_while_planning() {
        use crate::handlers::PlanEditMsg;
        use lantern_source_clock::Clock;
        let home = tempfile::tempdir().unwrap();
        let mut app = crate::handlers::tests::app(home.path());
        const PANE: f32 = 320.0;
        // Whether the preview's monitor sets `slide`: in a box as large
        // as the monitor, where its name and facts are lines of text.
        let pictured = |app: &crate::App, slide: &str| {
            words(app.plan_preview(PANE))
                .iter()
                .any(|(text, at)| text == slide && at.width > PANE / 2.0 && at.height > 100.0)
        };
        let text = crate::library::text_source()
            .written("Cristo\nvive")
            .unwrap();
        let countdown = crate::library::clock_source()
            .resource(Clock::Down(std::time::Duration::from_secs(300)));
        for (resource, slide) in [(text, "Cristo\nvive"), (countdown, "5:00")] {
            // Selected and never lined up, as a step opened to rename is.
            let id = app.engine.0.add_resource(app.selected, &resource);
            app.selected = Some(id);
            app.stage = app.engine.0.stage();
            assert!(app.stage.preview.is_none());
            assert!(pictured(&app, slide), "{slide:?}, not lined up");
            // Clicked, it is lined up, and pictured the same.
            let _ = app.update(crate::Message::PlanEdit(PlanEditMsg::Select(id)));
            app.stage = app.engine.0.stage();
            assert!(app.stage.preview.is_some());
            assert!(pictured(&app, slide), "{slide:?}, lined up");
            app.engine.0.clear_preview();
        }
    }

    #[test]
    fn a_line_cut_to_fit_is_read_for_all_its_words() {
        let line = crate::ui::ellipsis::cut("Add to the plan").into();
        assert!(
            words(line)
                .iter()
                .any(|(text, _)| text == "Add to the plan")
        );
    }

    #[test]
    fn a_text_added_from_the_search_has_its_slides_under_the_preview_at_once() {
        use crate::keys::Op;
        let home = tempfile::tempdir().unwrap();
        let mut app = crate::handlers::tests::app(home.path());
        let _ = app.op(Op::Search);
        // Typed behind its bang, two slides; it is found once the search
        // has paused.
        let search = &mut app.searching.search;
        let edit = search.edit("!x Cristo || vive".into(), &app.engine.0);
        let stream = edit.and_then(|edit| search.start_live(edit, &app.engine.0));
        let stream = stream.expect("the text source answers live");
        let ticket = stream.ticket();
        for event in stream {
            search.live_event(ticket, &event, &app.engine.0);
        }
        search.live_done(ticket);
        assert!(search.first().is_some(), "the text is found");
        assert!(app.searching.search.picked().is_none() && app.stage.preview.is_none());
        // Ctrl+Enter adds the first result, none picked.
        let _ = app.update(crate::Message::Key {
            op: Op::AddToPlan,
            only_if_empty: false,
        });
        app.stage = app.engine.0.stage();
        let step = app.cued().expect("the step added is selected");
        let lined_up = app.stage.preview.as_ref().map(|scene| &scene.resource.id);
        let lantern_engine::Action::Show { resource } = &step.action else {
            panic!("it shows the text");
        };
        assert_eq!(
            lined_up,
            Some(&resource.id),
            "lined up as a click on its row would"
        );
        assert_eq!(app.frames().len(), 2, "both slides, with no click");
    }

    #[test]
    fn add_to_the_plan_is_there_to_press_whenever_its_key_would_add() {
        use crate::keys::Op;
        use crate::library::search::SearchMsg;
        let home = tempfile::tempdir().unwrap();
        let mut app = crate::handlers::tests::app(home.path());
        assert!(!app.addable(), "nothing found, nothing looked at");
        app.engine.0.reindex();
        let _ = app.op(Op::Search);
        let _ = app.update(crate::Message::Search(SearchMsg::Query("countdown".into())));
        // Found, and none picked: the key adds the first.
        assert!(app.searching.search.first().is_some());
        assert!(app.searching.search.picked().is_none() && app.stage.preview.is_none());
        assert!(app.addable());
        let _ = app.op(Op::AddToPlan);
        assert_eq!(app.engine.0.plan().len(), 1, "and what it says, it does");
    }

    #[test]
    fn only_the_text_sources_box_asks_for_words_to_write() {
        use crate::library::search::SearchMsg;
        let note = |bang: &str| {
            let home = tempfile::tempdir().unwrap();
            let mut app = crate::handlers::tests::app(home.path());
            let _ = app.update(crate::Message::Search(SearchMsg::Bang(bang.into())));
            app.results_note(0).unwrap()
        };
        assert_eq!(note("x"), "Type the words for the slide.");
        assert_eq!(note("t"), "Type what to look for in Time.");
    }

    #[test]
    fn a_square_picture_clears_the_round_corners_of_its_monitor() {
        use super::{ROUND_INSET, SQUARE_INSET};
        use crate::ui::look::ROW_RADIUS;
        // From the centre of the corner's curve to the picture's corner,
        // against the ring's inner curve.
        let reach = (ROW_RADIUS - f32::from(SQUARE_INSET)) * std::f32::consts::SQRT_2;
        assert!(reach <= ROW_RADIUS - f32::from(ROUND_INSET), "{reach}");
    }

    #[test]
    fn the_strip_leaves_out_whole_parts_least_wanted_first() {
        use super::fitting;
        assert_eq!(fitting(299.0, [120.0, 100.0, 40.0, 40.0]), 3);
        assert_eq!(fitting(219.0, [120.0, 100.0, 40.0]), 1, "not a cut part");
        assert_eq!(
            fitting(130.0, [120.0, 5.0, 40.0]),
            2,
            "a small one still fits after"
        );
        assert_eq!(
            fitting(100.0, [120.0, 40.0]),
            0,
            "nothing past the first left out"
        );
    }

    #[test]
    fn blackout_is_as_wide_off_as_on() {
        use super::{BLACKOUT_ON, BLACKOUT_WIDE};
        use crate::ui::look::BODY;
        let on = crate::ui::widgets::steady(BLACKOUT_ON, BODY) + 28.0;
        assert!(on <= BLACKOUT_WIDE, "{on} > {BLACKOUT_WIDE}");
    }

    #[test]
    fn a_passage_says_how_it_starts_on_one_line() {
        assert_eq!(opening("  \n "), None);
        assert_eq!(
            opening("EN el principio\nera el Verbo").as_deref(),
            Some("EN el principio era el Verbo")
        );
        let long = "amó ".repeat(40);
        let cut = opening(&long).unwrap();
        assert!(cut.ends_with('…') && cut.chars().count() <= 91, "{cut}");
    }

    #[test]
    fn the_side_panes_narrow_together_and_stop_at_their_least() {
        use super::Layout;
        use crate::mode::Mode;
        for planned in [true, false] {
            let panes = Layout::of(Mode::Show, planned);
            assert_eq!(panes.widths(1920.0), (340.0, 280.0));
            assert_eq!(
                panes.widths(1180.0),
                (340.0, 280.0),
                "the live picture has its room"
            );
            let (plan, side) = panes.widths(1100.0);
            assert!(plan < 340.0 && side < 280.0, "{plan} {side}");
            assert_eq!(
                panes.widths(300.0),
                (280.0, 220.0),
                "never below their least"
            );
        }
    }

    #[test]
    fn while_planning_the_plan_is_the_widest_pane_between_its_margins() {
        use super::{Layout, Pane};
        use crate::mode::Mode;
        let planning = Layout::of(Mode::Plan, false);
        assert_eq!(
            (planning.left.pane, planning.centre, planning.right.pane),
            (Pane::Library, Pane::Plan, Pane::Preview),
            "from the library, into the plan, out to the stage"
        );
        let (library, preview) = planning.widths(1280.0);
        for window in [1280.0, 1000.0] {
            let (left, right) = planning.widths(window);
            let plan = planning.centre_width(window, left, right);
            assert!(plan > left.max(right), "{left} {plan} {right}");
            if window < 1280.0 {
                assert!(left < library && right < preview, "they narrow together");
            }
        }
        assert_eq!(
            planning.widths(300.0),
            (244.0, 212.0),
            "never below their least"
        );
        // A margin dragged while planning keeps its width apart from a
        // run's panes.
        let run = Layout::of(Mode::Show, true);
        for kept in [planning.left.kept, planning.right.kept] {
            assert!(![run.left.kept, run.right.kept].contains(&kept), "{kept}");
        }
    }

    #[test]
    fn the_search_open_while_planning_never_squeezes_the_plan() {
        use super::{Layout, PLAN_LEAST, SEARCH_LEAST, SEARCH_PANEL};
        use crate::mode::Mode;
        let planning = Layout::of(Mode::Plan, false);
        // Down to a window narrower than half a 1920 screen.
        for window in [1920.0, 1280.0, 1100.0, 1008.0, 1000.0, 960.0, 800.0, 720.0] {
            let (left, _) = planning.widths(window);
            let (panel, room) = planning.search_widths(window, left);
            let plan = planning.centre_width(window, left, room);
            assert!(plan >= PLAN_LEAST, "{window}: the plan is {plan}");
            assert!(
                (SEARCH_LEAST..=SEARCH_PANEL).contains(&panel),
                "{window}: the panel is {panel}"
            );
            assert!(room <= panel, "{window}: {room} > {panel}");
            // With room for both, none of the panel is over the plan.
            if window >= 1008.0 {
                assert_eq!(room, panel, "{window}");
            }
        }
        let (left, _) = planning.widths(1280.0);
        assert_eq!(
            planning.search_widths(1280.0, left),
            (SEARCH_PANEL, SEARCH_PANEL),
            "its own width where the window has the room"
        );
        // Half a 1920 screen. The padding and handles between the panes
        // (52 beside the library's own) used not to be counted, which
        // left the plan 268 and cut "Black screen" to "Bla".
        let (left, _) = planning.widths(960.0);
        let (panel, room) = planning.search_widths(960.0, left);
        assert_eq!((panel, room), (SEARCH_LEAST, 252.0));
        assert_eq!(planning.centre_width(960.0, left, room), PLAN_LEAST);
    }

    #[test]
    fn beside_the_stage_the_search_is_never_over_it_and_leaves_it_its_least() {
        use super::{CENTRE_LEAST, Layout};
        use crate::mode::Mode;
        let live = Layout::of(Mode::Show, false);
        for window in [1920.0, 1280.0, 1100.0, 1000.0] {
            let (left, _) = live.widths(window);
            let (panel, room) = live.search_widths(window, left);
            assert_eq!(panel, room, "{window}");
            let stage = live.centre_width(window, left, room);
            assert!(stage >= CENTRE_LEAST, "{window}: the stage is {stage}");
        }
    }

    #[test]
    fn a_side_dragged_wide_leaves_the_centre_its_least_padding_and_all() {
        use super::{CENTRE_LEAST, Layout, PANE_MOST};
        use crate::mode::Mode;
        for (mode, planned) in [(Mode::Plan, false), (Mode::Show, true), (Mode::Show, false)] {
            let panes = Layout::of(mode, planned);
            for window in [1920.0, 1280.0, 1100.0] {
                let (_, right) = panes.widths(window);
                // The left one dragged as wide as it goes.
                let left = PANE_MOST.min(panes.most_beside(window, right));
                let centre = panes.centre_width(window, left, right);
                assert!(
                    centre >= CENTRE_LEAST,
                    "{mode:?} at {window}: the centre is {centre}"
                );
            }
        }
    }
}
