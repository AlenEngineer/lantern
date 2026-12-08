//! How the dashboard looks: fonts, icons, and one style function per kind
//! of control, all from [`Palette`] roles. `docs/DESIGN.md` explains the
//! rules these follow.

use iced::widget::{button, container, scrollable, slider, svg, text_input};
use iced::{Background, Border, Color, Font, font};

use crate::ui::palette::Palette;

pub const UI: Font = Font::with_name("Inter");

/// Inter, in the weights the dashboard uses, carried in the app: a
/// computer without it (Windows) would pick another, even a symbol font.
/// `fonts/Inter-LICENSE.txt` is its licence.
pub const FONTS: [&[u8]; 3] = [
    include_bytes!("../../fonts/Inter-Regular.ttf"),
    include_bytes!("../../fonts/Inter-Medium.ttf"),
    include_bytes!("../../fonts/Inter-Bold.ttf"),
];
pub const MEDIUM: Font = Font {
    weight: font::Weight::Medium,
    ..UI
};
pub const BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..UI
};

/// Text sizes, by purpose.
/// The plan's name over it while planning: the page's title.
pub const TITLE: f32 = 22.0;
pub const HEADING: f32 = 16.0;
pub const BODY: f32 = 13.0;
pub const META: f32 = 12.0;
/// A badge's words on a picture that has room: big enough to read
/// across a room, not so big they hide the picture.
pub const BADGE: f32 = 10.5;

/// Row and panel corners.
pub const ROW_RADIUS: f32 = 12.0;
/// A small picture's corners.
pub const THUMB_RADIUS: f32 = 6.0;
/// Buttons and chips are pills: iced caps a radius at half the height.
pub const PILL_RADIUS: f32 = 999.0;
/// Standard and compact pill heights.
pub const PILL: f32 = 36.0;
pub const PILL_SMALL: f32 = 30.0;
/// The height of the one call to action on a screen, such as Run mode's
/// next step: taller than any pill beside it.
pub const CTA: f32 = 44.0;

/// How wide the keyboard focus ring is. See [`focus_ring`].
pub const FOCUS: f32 = 2.0;

/// How wide a scrollbar's thumb is. See [`scrollbar`].
pub const SCROLLBAR: f32 = 5.0;

/// How long the pointer rests on something before its tip shows: passing
/// over shows nothing.
pub const TIP_DELAY: std::time::Duration = std::time::Duration::from_millis(350);

/// The hover veil: `on_surface` at 12% over whatever is under it.
const VEIL: f32 = 0.12;
/// A selected or current item: its role at 22%.
const SELECTED: f32 = 0.22;
/// A disabled control's text: its colour at 60%, faded but still read
/// (above 4:1 on the baseline dark ground).
const DISABLED: f32 = 0.6;

/// What a row or button stands for, which decides its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Routine: no fill until hovered (rows), `on_surface` at 8% inside
    /// an `outline` edge (buttons).
    Plain,
    /// Selected or the next thing to happen: the `primary` tint.
    Selected,
    /// On stage now: the `tertiary` tint.
    Live,
    /// Blackout and other actions that take something away: `error` at 14%.
    Danger,
    /// The one solid control, play/pause: `primary` with `on_primary`.
    Solid,
    /// Something is off that the audience notices, and this puts it
    /// back: solid `error`, to be seen across a dark booth.
    Alarm,
}

impl Tone {
    /// (fill, text) at rest.
    fn colors(self, p: Palette) -> (Color, Color) {
        match self {
            Tone::Plain => (Palette::tint(p.on_surface, 0.08), p.on_surface),
            Tone::Selected => (Palette::tint(p.primary, SELECTED), p.primary),
            Tone::Live => (Palette::tint(p.tertiary, SELECTED), p.tertiary),
            Tone::Danger => (Palette::tint(p.error, 0.14), p.error),
            Tone::Solid => (p.primary, p.on_primary),
            Tone::Alarm => (p.error, p.surface),
        }
    }

    /// The text colour, for labels inside a row of this tone.
    pub fn text(self, p: Palette) -> Color {
        self.colors(p).1
    }
}

/// A pill button of `tone`. A plain one has an `outline` edge, so it
/// shows as a button (3:1 against the ground) though its fill is faint.
pub fn pill(p: Palette, tone: Tone) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let (fill, text) = tone.colors(p);
        let mut style = styled(p, fill, text, PILL_RADIUS, status);
        if tone == Tone::Plain {
            style.border = Border {
                color: match status {
                    button::Status::Hovered | button::Status::Pressed => p.on_surface_variant,
                    button::Status::Disabled => Palette::tint(p.outline, DISABLED),
                    button::Status::Active => p.outline,
                },
                width: 1.0,
                ..style.border
            };
        }
        style
    }
}

/// A list row: flat until hovered, tinted when it is `tone`.
pub fn row(p: Palette, tone: Tone) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let fill = match tone {
            Tone::Plain => Color::TRANSPARENT,
            tone => tone.colors(p).0,
        };
        styled(p, fill, p.on_surface, ROW_RADIUS, status)
    }
}

/// The fill and the text of a pill of `tone`, as [`pill`] draws it.
pub fn pill_colours(p: Palette, tone: Tone) -> (Color, Color) {
    tone.colors(p)
}

/// A pill with nothing behind its label: what lights it is drawn under
/// it, and may be on its way from somewhere else.
pub fn pill_clear(text: Color) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, _| button::Style {
        background: None,
        text_color: text,
        ..button::Style::default()
    }
}

/// A list row filled with `fill`, whatever its tone: for a row whose
/// colour is on its way somewhere.
pub fn row_filled(
    p: Palette,
    fill: Color,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| styled(p, fill, p.on_surface, ROW_RADIUS, status)
}

/// The fill of a list row of `tone`, as [`row`] draws it.
pub fn row_fill(p: Palette, tone: Tone) -> Color {
    match tone {
        Tone::Plain => Color::TRANSPARENT,
        tone => tone.colors(p).0,
    }
}

fn styled(
    p: Palette,
    fill: Color,
    text: Color,
    radius: f32,
    status: button::Status,
) -> button::Style {
    let (background, text) = match status {
        button::Status::Hovered | button::Status::Pressed => (veil(fill, p), text),
        button::Status::Disabled => (
            Palette::tint(fill, fill.a * 0.5),
            Palette::tint(text, DISABLED),
        ),
        button::Status::Active => (fill, text),
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: text,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// `style` with the keyboard focus ring while `focused`: for a row or a
/// control picked with the keys, whatever its tone. The ring keeps the
/// corners `style` has.
pub fn ringed(
    p: Palette,
    focused: bool,
    style: impl Fn(&iced::Theme, button::Status) -> button::Style,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = style(theme, status);
        if focused {
            style.border = focus_ring(p, style.border.radius);
        }
        style
    }
}

/// The keyboard focus ring: [`FOCUS`] wide in `primary`, round by
/// `radius`. It is what says where the keys act, on a row, a field or a
/// button alike.
pub fn focus_ring(p: Palette, radius: impl Into<iced::border::Radius>) -> Border {
    Border {
        color: p.primary,
        width: FOCUS,
        radius: radius.into(),
    }
}

/// The track of a gauge or a slider: `outline`, 3:1 against the ground
/// and the containers on it, so the empty part of it still shows.
pub fn track(p: Palette) -> Color {
    p.outline
}

/// `on_surface` at 12% laid over `under`.
fn veil(under: Color, p: Palette) -> Color {
    let mix = |a: f32, b: f32| a * (1.0 - VEIL) + b * VEIL;
    let over = p.on_surface;
    if under.a == 0.0 {
        return Palette::tint(over, VEIL);
    }
    Color {
        r: mix(under.r, over.r),
        g: mix(under.g, over.g),
        b: mix(under.b, over.b),
        a: under.a + VEIL * (1.0 - under.a),
    }
}

/// A small pill label (a mode, a scope, a state) in `tone`.
/// A thumbnail's frame: slightly rounded, on the darkest container.
pub fn thumb(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.surface_container_highest)),
        border: Border {
            radius: THUMB_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

pub fn chip(p: Palette, tone: Tone) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| {
        let (fill, text) = tone.colors(p);
        container::Style {
            background: Some(Background::Color(fill)),
            text_color: Some(text),
            border: Border {
                radius: PILL_RADIUS.into(),
                ..Border::default()
            },
            ..container::Style::default()
        }
    }
}

/// A tooltip: solid, so it reads over whatever it covers.
pub fn tip(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.surface_container_highest)),
        text_color: Some(p.on_surface),
        border: Border {
            radius: PILL_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The window: the `surface` role.
/// How round a card's corners are.
pub const CARD_RADIUS: f32 = 22.0;

/// `colour` at `share` of the way to black.
fn darker(colour: Color, share: f32) -> Color {
    Color {
        r: colour.r * (1.0 - share),
        g: colour.g * (1.0 - share),
        b: colour.b * (1.0 - share),
        a: colour.a,
    }
}

/// A card on the window's ground: the strip, the plan, the stage.
/// `surface`, less see-through than the ground it sits on so what's
/// written on it reads, with a hairline of light round it.
pub fn card(
    p: Palette,
    see_through: f32,
    radius: f32,
) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(float_colour(p, see_through))),
        text_color: Some(p.on_surface),
        border: Border {
            color: Color::WHITE.scale_alpha(0.10),
            width: 1.0,
            radius: radius.into(),
        },
        ..container::Style::default()
    }
}

/// The colour of the strip and of what drops from it: a card's own. A
/// shadow, not a colour, sets a dropped panel off from the card under it.
pub fn float_colour(p: Palette, see_through: f32) -> Color {
    Color {
        // Never so clear that what's written on it is lost.
        a: (1.0 - 1.15 * see_through).clamp(0.35, 1.0),
        ..p.surface
    }
}

/// The brightest ground, for what is being worked on: `surface`, and
/// with Glass on it lets the least of the desktop through.
pub fn page_colour(p: Palette, see_through: f32) -> Color {
    Color {
        a: (1.0 - 0.75 * see_through).clamp(0.55, 1.0),
        ..p.surface
    }
}

/// The window's ground where the page is on it, and so the ground of
/// its margins: `surface` darkened, and with Glass on clearer than the
/// page, though not so clear that what's written on it is lost.
pub fn margin_colour(p: Palette, see_through: f32) -> Color {
    Color {
        a: (1.0 - 0.85 * see_through).clamp(0.3, 1.0),
        ..darker(p.surface, 0.2)
    }
}

/// A pane's own ground: `colour` with `radius` corners and no edge. On a
/// card a pane has none.
pub fn ground(
    colour: Option<Color>,
    radius: iced::border::Radius,
) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: colour.map(Background::Color),
        border: Border {
            radius,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The strip: the top of the card the panes are in, drawn over it with
/// no ground of its own, so a panel can drop from it without a seam.
pub fn strip(p: Palette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(p.on_surface),
        ..container::Style::default()
    }
}

/// The strip with no card under it: a pill of a card's colour on the
/// window's ground. Its shadow goes while a panel `hangs` from it, or it
/// would fall on the panel as a seam.
pub fn floating_strip(
    p: Palette,
    see_through: f32,
    radius: f32,
    hangs: bool,
) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(float_colour(p, see_through))),
        text_color: Some(p.on_surface),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        shadow: match hangs {
            true => iced::Shadow::default(),
            false => iced::Shadow {
                color: Color::BLACK.scale_alpha(0.45),
                offset: iced::Vector::new(0.0, 6.0),
                blur_radius: 20.0,
            },
        },
        ..container::Style::default()
    }
}

/// A panel that drops from the strip: the strip's own colour and no edge
/// where they meet, so the two read as one body. Square at the top, where
/// its [shoulders](shoulder) flare into the strip.
pub fn panel(p: Palette, see_through: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(float_colour(p, see_through))),
        text_color: Some(p.on_surface),
        border: Border {
            radius: iced::border::Radius::default()
                .bottom_left(CARD_RADIUS)
                .bottom_right(CARD_RADIUS),
            ..Border::default()
        },
        // Thrown well down, so little of it reaches up to the strip,
        // which is drawn over it anyway.
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.55),
            offset: iced::Vector::new(0.0, 16.0),
            blur_radius: 28.0,
        },
        ..container::Style::default()
    }
}

/// How far a dropped panel's shoulders reach to each side of it.
pub const SHOULDER: f32 = 18.0;

/// One shoulder of a dropped panel: the curve that carries the strip's
/// underside down into the panel's side, the way a drop hangs from the
/// water it's leaving. `left` is the one on the panel's left. Coloured as
/// the panel is.
pub fn shoulder<'a>(left: bool, color: Color) -> svg::Svg<'a> {
    // A square with a quarter disc taken out of the corner away from
    // the panel: what's left is the fillet between strip and panel.
    const LEFT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M0 0H24V24A24 24 0 0 0 0 0Z"/></svg>"#;
    const RIGHT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M24 0H0V24A24 24 0 0 1 24 0Z"/></svg>"#;
    svg(svg::Handle::from_memory(if left { LEFT } else { RIGHT }))
        .width(SHOULDER)
        .height(SHOULDER)
        .style(move |_, _| svg::Style { color: Some(color) })
}

/// An item of the strip: a pill with no fill until it's hovered or lit.
pub fn strip_item(
    p: Palette,
    tone: Tone,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |theme, status| match tone {
        Tone::Plain => {
            let mut style = row(p, Tone::Plain)(theme, status);
            style.border.radius = PILL_RADIUS.into();
            style
        }
        tone => pill(p, tone)(theme, status),
    }
}

/// The window's ground under its cards: darker than `surface`, and
/// `see_through` of the way to clear (0 is solid), so the desktop shows
/// through a transparent window.
pub fn window_colour(p: Palette, see_through: f32) -> Color {
    Color {
        a: (1.0 - 1.2 * see_through).clamp(0.06, 1.0),
        ..darker(p.surface, 0.35)
    }
}

/// The window, on `ground`.
pub fn window(p: Palette, ground: Color) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(ground)),
        text_color: Some(p.on_surface),
        ..container::Style::default()
    }
}

/// What the edge of a picture of the stage says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edge {
    /// Nothing: an empty monitor in a run or Live.
    None,
    /// Only that it is a screen: while planning nothing reaches the
    /// projector, so a picture is no state, and its edge is its own.
    Hairline,
    /// A state, in its role's colour: on stage, or what comes next.
    Ring(Color),
}

impl Edge {
    /// The edge of an empty monitor where a full one has this edge: a
    /// ring says what is shown, so with nothing shown there is none.
    pub fn empty(self) -> Edge {
        match self {
            Edge::Ring(_) => Edge::None,
            edge => edge,
        }
    }
}

/// A picture of the stage: black, with its `edge`.
pub fn monitor(edge: Edge) -> impl Fn(&iced::Theme) -> container::Style {
    let (color, width) = match edge {
        Edge::None => (Color::TRANSPARENT, 0.0),
        Edge::Hairline => (crate::ui::palette::EDGE, 1.0),
        Edge::Ring(colour) => (colour, 2.0),
    };
    move |_| container::Style {
        background: Some(Background::Color(Color::BLACK)),
        border: Border {
            color,
            width,
            radius: ROW_RADIUS.into(),
        },
        ..container::Style::default()
    }
}

/// The search field: `surface_container` with an `outline` edge, and the
/// [focus ring](focus_ring) while focused.
pub fn input(p: Palette) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(p.surface_container),
            border: match focused {
                true => focus_ring(p, ROW_RADIUS),
                false => Border {
                    color: p.outline,
                    width: 1.0,
                    radius: ROW_RADIUS.into(),
                },
            },
            icon: p.on_surface_variant,
            // Dimmer than anything typed, so an example isn't taken for a
            // value that's already there.
            placeholder: p.outline,
            value: p.on_surface,
            selection: Palette::tint(p.primary, 0.4),
        }
    }
}

/// The library's find box: the search field's look as a pill.
pub fn find(p: Palette) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |theme, status| {
        let style = input(p)(theme, status);
        text_input::Style {
            border: Border {
                radius: PILL_RADIUS.into(),
                ..style.border
            },
            ..style
        }
    }
}

/// The timeline: a [`track`] filled with `primary`.
pub fn timeline(p: Palette) -> impl Fn(&iced::Theme, slider::Status) -> slider::Style {
    move |_, _| slider::Style {
        rail: slider::Rail {
            backgrounds: (Background::Color(p.primary), Background::Color(track(p))),
            width: 4.0,
            border: Border {
                radius: 2.0.into(),
                ..Border::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 7.0 },
            background: Background::Color(p.primary),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

/// A scrollbar: a [`SCROLLBAR`]-wide thumb on no track, flush with the
/// pane's edge. The thumb is the theme's text at half strength (3:1 or
/// more on a dark or light ground) and `primary` while held or under the
/// pointer. It takes its colours from the theme [`theme`] makes, so any
/// scrollable can use it.
pub fn scrollbar(theme: &iced::Theme, status: scrollable::Status) -> scrollable::Style {
    let palette = theme.palette();
    let rail = |lit: bool| scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(match lit {
                true => palette.primary,
                false => Palette::tint(palette.text, 0.5),
            }),
            border: Border {
                radius: (SCROLLBAR / 2.0).into(),
                ..Border::default()
            },
        },
    };
    let (vertical, horizontal) = match status {
        scrollable::Status::Active { .. } => (false, false),
        scrollable::Status::Hovered {
            is_vertical_scrollbar_hovered,
            is_horizontal_scrollbar_hovered,
            ..
        } => (
            is_vertical_scrollbar_hovered,
            is_horizontal_scrollbar_hovered,
        ),
        scrollable::Status::Dragged {
            is_vertical_scrollbar_dragged,
            is_horizontal_scrollbar_dragged,
            ..
        } => (
            is_vertical_scrollbar_dragged,
            is_horizontal_scrollbar_dragged,
        ),
    };
    scrollable::Style {
        vertical_rail: rail(vertical),
        horizontal_rail: rail(horizontal),
        gap: None,
        ..scrollable::default(theme, status)
    }
}

/// The size of a [`scrollbar`]: [`SCROLLBAR`] wide with no margin, so it
/// sits on the pane's edge, `spacing` clear of what it scrolls.
pub fn slim(spacing: f32) -> scrollable::Scrollbar {
    scrollable::Scrollbar::new()
        .width(SCROLLBAR)
        .scroller_width(SCROLLBAR)
        .margin(0)
        .spacing(spacing)
}

/// An icon in `color`.
pub fn icon<'a>(icon: Icon, size: f32, color: Color) -> svg::Svg<'a> {
    svg(svg::Handle::from_memory(icon.svg()))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
}

/// A ring that fills as something comes in, such as a download: `done`
/// from 0 to 1, in twentieths.
pub fn ring<'a>(done: f32, size: f32, color: Color) -> svg::Svg<'a> {
    static RINGS: std::sync::OnceLock<Vec<svg::Handle>> = std::sync::OnceLock::new();
    const ROUND: f32 = 43.98;
    let rings = RINGS.get_or_init(|| {
        (0..=20)
            .map(|step| {
                let filled = ROUND * step as f32 / 20.0;
                svg::Handle::from_memory(
                    format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="black" stroke-width="2.5"><circle cx="9" cy="9" r="7" opacity="0.3"/><circle cx="9" cy="9" r="7" stroke-dasharray="{filled:.2} {ROUND}" stroke-linecap="round" transform="rotate(-90 9 9)"/></svg>"#
                    )
                    .into_bytes(),
                )
            })
            .collect()
    });
    let step = (done.clamp(0.0, 1.0) * 20.0).round() as usize;
    svg(rings[step.min(20)].clone())
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(color) })
}

/// A small ramp that says a step fades: rising at its start where it
/// fades in, falling at its end where it fades out, level elsewhere.
/// `tall` high, and as wide as its shape.
pub fn ramp<'a>(fades_in: bool, fades_out: bool, tall: f32, color: Color) -> svg::Svg<'a> {
    static RAMPS: std::sync::OnceLock<Vec<svg::Handle>> = std::sync::OnceLock::new();
    let ramps = RAMPS.get_or_init(|| {
        [(false, false), (true, false), (false, true), (true, true)]
            .into_iter()
            .map(|(rises, falls)| {
                let start = if rises { "2,11 8,3" } else { "2,3" };
                let end = if falls { "16,3 22,11" } else { "22,3" };
                svg::Handle::from_memory(
                    format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 14" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="{start} {end}"/></svg>"#
                    )
                    .into_bytes(),
                )
            })
            .collect()
    });
    let shape = usize::from(fades_in) + 2 * usize::from(fades_out);
    svg(ramps[shape].clone())
        .width(tall * 24.0 / 14.0)
        .height(tall)
        .style(move |_, _| svg::Style { color: Some(color) })
}

/// The icons the dashboard uses, from Material Design Icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Search,
    Play,
    Pause,
    Replay,
    Video,
    Image,
    Music,
    Document,
    Book,
    Link,
    Settings,
    Folder,
    Clock,
    Pencil,
    Phone,
    Screen,
    /// Comes again.
    Repeat,
    /// In a drawn order.
    Shuffle,
    /// Two steps joined: the one goes straight on to the other.
    Joined,
    Plus,
    /// Sliders: how something is set. The open plan's own settings.
    Tune,
    /// A painter's palette: how something looks on the projector.
    Palette,
    /// A globe: it comes from the web, not from this computer.
    Web,
    Check,
    /// A floppy disk: keep what has changed.
    Save,
    /// On to the next.
    SkipNext,
    Stop,
    /// A screen struck through: not on the projector.
    ScreenOff,
    /// A loudspeaker.
    Sound,
    /// A number of things.
    Count,
    /// Fill from the library.
    Fill,
    Keyboard,
    /// A prompt: a command to run.
    Command,
    /// Half light, half dark: how the dashboard looks.
    Contrast,
    /// A sticky note: something to remember.
    Note,
    /// A ring round a dot: what something aims at.
    Target,
    /// A cross: close, take away.
    Close,
    /// Two sheets: a copy of it.
    Copy,
    /// A triangle with a mark in it: this can't be.
    Warning,
    /// A chevron pointing down: a list drops from it.
    Down,
    /// Lines with a dot each: things in a list.
    ViewList,
    /// Four even squares: things in a grid.
    ViewGrid,
    /// Blocks of different shapes packed together: things at their own
    /// shapes.
    ViewShapes,
}

impl Icon {
    fn svg(self) -> &'static [u8] {
        macro_rules! mdi {
            ($path:literal) => {
                concat!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d=""#,
                    $path,
                    r#""/></svg>"#
                )
                .as_bytes()
            };
        }
        match self {
            Icon::Search => mdi!(
                "M9.5,3A6.5,6.5 0 0,1 16,9.5C16,11.11 15.41,12.59 14.44,13.73L14.71,14H15.5L20.5,19L19,20.5L14,15.5V14.71L13.73,14.44C12.59,15.41 11.11,16 9.5,16A6.5,6.5 0 0,1 3,9.5A6.5,6.5 0 0,1 9.5,3M9.5,5C7,5 5,7 5,9.5C5,12 7,14 9.5,14C12,14 14,12 14,9.5C14,7 12,5 9.5,5Z"
            ),
            Icon::Play => mdi!("M8,5.14V19.14L19,12.14L8,5.14Z"),
            Icon::Pause => mdi!("M14,19H18V5H14M6,19H10V5H6V19Z"),
            Icon::Replay => mdi!(
                "M12,5V1L7,6L12,11V7A6,6 0 0,1 18,13A6,6 0 0,1 12,19A6,6 0 0,1 6,13H4A8,8 0 0,0 12,21A8,8 0 0,0 20,13A8,8 0 0,0 12,5Z"
            ),
            Icon::Video => mdi!(
                "M17,10.5V7A1,1 0 0,0 16,6H4A1,1 0 0,0 3,7V17A1,1 0 0,0 4,18H16A1,1 0 0,0 17,17V13.5L21,17.5V6.5L17,10.5Z"
            ),
            Icon::Image => mdi!(
                "M8.5,13.5L11,16.5L14.5,12L19,18H5M21,19V5C21,3.89 20.1,3 19,3H5A2,2 0 0,0 3,5V19A2,2 0 0,0 5,21H19A2,2 0 0,0 21,19Z"
            ),
            Icon::Music => mdi!(
                "M21,3V15.5A3.5,3.5 0 0,1 17.5,19A3.5,3.5 0 0,1 14,15.5A3.5,3.5 0 0,1 17.5,12C18.04,12 18.55,12.12 19,12.34V6.47L9,8.6V17.5A3.5,3.5 0 0,1 5.5,21A3.5,3.5 0 0,1 2,17.5A3.5,3.5 0 0,1 5.5,14C6.04,14 6.55,14.12 7,14.34V6L21,3Z"
            ),
            Icon::Keyboard => mdi!(
                "M19,10H17V8H19M19,13H17V11H19M16,10H14V8H16M16,13H14V11H16M16,17H8V15H16M7,10H5V8H7M7,13H5V11H7M8,11H10V13H8M8,8H10V10H8M11,11H13V13H11M11,8H13V10H11M20,5H4C2.89,5 2,5.89 2,7V17A2,2 0 0,0 4,19H20A2,2 0 0,0 22,17V7C22,5.89 21.1,5 20,5Z"
            ),
            Icon::Command => mdi!(
                "M13,19V16H21V19H13M8.5,13L2.47,7H6.71L11.67,11.95C12.25,12.54 12.25,13.5 11.67,14.07L6.74,19H2.5L8.5,13Z"
            ),
            Icon::Target => mdi!(
                "M12,2A10,10 0 0,0 2,12A10,10 0 0,0 12,22A10,10 0 0,0 22,12A10,10 0 0,0 12,2M12,4A8,8 0 0,1 20,12A8,8 0 0,1 12,20A8,8 0 0,1 4,12A8,8 0 0,1 12,4M12,9A3,3 0 0,0 9,12A3,3 0 0,0 12,15A3,3 0 0,0 15,12A3,3 0 0,0 12,9Z"
            ),
            Icon::Note => mdi!(
                "M14,10V4.5L19.5,10M5,3C3.89,3 3,3.89 3,5V19A2,2 0 0,0 5,21H19A2,2 0 0,0 21,19V9L15,3H5Z"
            ),
            Icon::Close => mdi!(
                "M19,6.41L17.59,5L12,10.59L6.41,5L5,6.41L10.59,12L5,17.59L6.41,19L12,13.41L17.59,19L19,17.59L13.41,12L19,6.41Z"
            ),
            Icon::Copy => mdi!(
                "M19,21H8V7H19M19,5H8A2,2 0 0,0 6,7V21A2,2 0 0,0 8,23H19A2,2 0 0,0 21,21V7A2,2 0 0,0 19,5M16,1H4A2,2 0 0,0 2,3V17H4V3H16V1Z"
            ),
            Icon::Warning => mdi!("M12,2L1,21H23M12,6L19.53,19H4.47M11,10V14H13V10M11,16V18H13V16"),
            Icon::Down => mdi!("M7.41,8.58L12,13.17L16.59,8.58L18,10L12,16L6,10L7.41,8.58Z"),
            Icon::ViewList => mdi!(
                "M7,5H21V7H7V5M7,13V11H21V13H7M4,4.5A1.5,1.5 0 0,1 5.5,6A1.5,1.5 0 0,1 4,7.5A1.5,1.5 0 0,1 2.5,6A1.5,1.5 0 0,1 4,4.5M4,10.5A1.5,1.5 0 0,1 5.5,12A1.5,1.5 0 0,1 4,13.5A1.5,1.5 0 0,1 2.5,12A1.5,1.5 0 0,1 4,10.5M7,19V17H21V19H7M4,16.5A1.5,1.5 0 0,1 5.5,18A1.5,1.5 0 0,1 4,19.5A1.5,1.5 0 0,1 2.5,18A1.5,1.5 0 0,1 4,16.5Z"
            ),
            Icon::ViewGrid => mdi!("M3,11H11V3H3M3,21H11V13H3M13,21H21V13H13M13,3V11H21V3"),
            Icon::ViewShapes => mdi!("M13,3V9H21V3M13,21H21V11H13M3,21H11V15H3M3,13H11V3H3V13Z"),
            Icon::Contrast => mdi!(
                "M12,2A10,10 0 0,0 2,12A10,10 0 0,0 12,22A10,10 0 0,0 22,12A10,10 0 0,0 12,2M12,4A8,8 0 0,1 20,12A8,8 0 0,1 12,20V4Z"
            ),
            Icon::Document => mdi!(
                "M13,9H18.5L13,3.5V9M6,2H14L20,8V20A2,2 0 0,1 18,22H6C4.89,22 4,21.1 4,20V4C4,2.89 4.89,2 6,2M15,18V16H6V18H15M18,14V12H6V14H18Z"
            ),
            Icon::Book => mdi!(
                "M18,22A2,2 0 0,0 20,20V4C20,2.89 19.1,2 18,2H12V9L9.5,7.5L7,9V2H6A2,2 0 0,0 4,4V20A2,2 0 0,0 6,22H18Z"
            ),
            Icon::Settings => mdi!(
                "M12,15.5A3.5,3.5 0 0,1 8.5,12A3.5,3.5 0 0,1 12,8.5A3.5,3.5 0 0,1 15.5,12A3.5,3.5 0 0,1 12,15.5M19.43,12.97C19.47,12.65 19.5,12.33 19.5,12C19.5,11.67 19.47,11.34 19.43,11L21.54,9.37C21.73,9.22 21.78,8.95 21.66,8.73L19.66,5.27C19.54,5.05 19.27,4.96 19.05,5.05L16.56,6.05C16.04,5.66 15.5,5.32 14.87,5.07L14.5,2.42C14.46,2.18 14.25,2 14,2H10C9.75,2 9.54,2.18 9.5,2.42L9.13,5.07C8.5,5.32 7.96,5.66 7.44,6.05L4.95,5.05C4.73,4.96 4.46,5.05 4.34,5.27L2.34,8.73C2.21,8.95 2.27,9.22 2.46,9.37L4.57,11C4.53,11.34 4.5,11.67 4.5,12C4.5,12.33 4.53,12.65 4.57,12.97L2.46,14.63C2.27,14.78 2.21,15.05 2.34,15.27L4.34,18.73C4.46,18.95 4.73,19.03 4.95,18.95L7.44,17.94C7.96,18.34 8.5,18.68 9.13,18.93L9.5,21.58C9.54,21.82 9.75,22 10,22H14C14.25,22 14.46,21.82 14.5,21.58L14.87,18.93C15.5,18.67 16.04,18.34 16.56,17.94L19.05,18.95C19.27,19.03 19.54,18.95 19.66,18.73L21.66,15.27C21.78,15.05 21.73,14.78 21.54,14.63L19.43,12.97Z"
            ),
            Icon::Repeat => {
                mdi!("M17,17H7V14L3,18L7,22V19H19V13H17M7,7H17V10L21,6L17,2V5H5V11H7V7Z")
            }
            Icon::Shuffle => mdi!(
                "M14.83,13.41L13.42,14.82L16.55,17.95L14.5,20H20V14.5L17.96,16.54L14.83,13.41M14.5,4L16.54,6.04L4,18.59L5.41,20L17.96,7.46L20,9.5V4M10.59,9.17L5.41,4L4,5.41L9.17,10.58L10.59,9.17Z"
            ),
            Icon::Joined => mdi!(
                "M12,2A3,3 0 0,1 15,5A3,3 0 0,1 13,7.83V16.17A3,3 0 0,1 15,19A3,3 0 0,1 12,22A3,3 0 0,1 9,19A3,3 0 0,1 11,16.17V7.83A3,3 0 0,1 9,5A3,3 0 0,1 12,2Z"
            ),
            Icon::SkipNext => mdi!("M16,18H18V6H16M6,18L14.5,12L6,6V18Z"),
            Icon::Stop => mdi!("M18,18H6V6H18V18Z"),
            Icon::ScreenOff => mdi!(
                "M1,4.27L2.28,3L20,20.72L18.73,22L15.73,19H13V21H16V23H8V21H11V19H3A2,2 0 0,1 1,17V5C1,4.82 1.03,4.64 1.07,4.47L1,4.27M3,6.27V17H13.73L3,6.27M21,17C21,17.24 20.96,17.47 20.88,17.68L19,15.8V5H8.2L6.2,3H21A2,2 0 0,1 23,5V17Z"
            ),
            Icon::Sound => mdi!(
                "M14,3.23V5.29C16.89,6.15 19,8.83 19,12C19,15.17 16.89,17.84 14,18.7V20.77C18,19.86 21,16.28 21,12C21,7.72 18,4.14 14,3.23M16.5,12C16.5,10.23 15.5,8.71 14,7.97V16C15.5,15.29 16.5,13.76 16.5,12M3,9V15H7L12,20V4L7,9H3Z"
            ),
            Icon::Count => mdi!(
                "M5.41,21L6.12,17H2.12L2.47,15H6.47L7.53,9H3.53L3.88,7H7.88L8.59,3H10.59L9.88,7H15.88L16.59,3H18.59L17.88,7H21.88L21.53,9H17.53L16.47,15H20.47L20.12,17H16.12L15.41,21H13.41L14.12,17H8.12L7.41,21H5.41M9.53,9L8.47,15H14.47L15.53,9H9.53Z"
            ),
            Icon::Fill => {
                mdi!(
                    "M3,16H10V14H3M18,14V10H16V14H12V16H16V20H18V16H22V14M14,6H3V8H14M14,10H3V12H14V10Z"
                )
            }
            Icon::Plus => mdi!("M19,13H13V19H11V13H5V11H11V5H13V11H19V13Z"),
            Icon::Tune => mdi!(
                "M3,17V19H9V17H3M3,5V7H13V5H3M13,21V19H21V17H13V15H11V21H13M7,9V11H3V13H7V15H9V9H7M21,13V11H11V13H21M15,9H17V7H21V5H17V3H15V9Z"
            ),
            Icon::Palette => mdi!(
                "M17.5,12A1.5,1.5 0 0,1 16,10.5A1.5,1.5 0 0,1 17.5,9A1.5,1.5 0 0,1 19,10.5A1.5,1.5 0 0,1 17.5,12M14.5,8A1.5,1.5 0 0,1 13,6.5A1.5,1.5 0 0,1 14.5,5A1.5,1.5 0 0,1 16,6.5A1.5,1.5 0 0,1 14.5,8M9.5,8A1.5,1.5 0 0,1 8,6.5A1.5,1.5 0 0,1 9.5,5A1.5,1.5 0 0,1 11,6.5A1.5,1.5 0 0,1 9.5,8M6.5,12A1.5,1.5 0 0,1 5,10.5A1.5,1.5 0 0,1 6.5,9A1.5,1.5 0 0,1 8,10.5A1.5,1.5 0 0,1 6.5,12M12,3A9,9 0 0,0 3,12A9,9 0 0,0 12,21A1.5,1.5 0 0,0 13.5,19.5C13.5,19.11 13.35,18.76 13.11,18.5C12.88,18.23 12.73,17.88 12.73,17.5A1.5,1.5 0 0,1 14.23,16H16A5,5 0 0,0 21,11C21,6.58 16.97,3 12,3Z"
            ),
            Icon::Web => mdi!(
                "M16.36,14C16.44,13.34 16.5,12.68 16.5,12C16.5,11.32 16.44,10.66 16.36,10H19.74C19.9,10.64 20,11.31 20,12C20,12.69 19.9,13.36 19.74,14M14.59,19.56C15.19,18.45 15.65,17.25 15.97,16H18.92C17.96,17.65 16.43,18.93 14.59,19.56M14.34,14H9.66C9.56,13.34 9.5,12.68 9.5,12C9.5,11.32 9.56,10.65 9.66,10H14.34C14.43,10.65 14.5,11.32 14.5,12C14.5,12.68 14.43,13.34 14.34,14M12,19.96C11.17,18.76 10.5,17.43 10.09,16H13.91C13.5,17.43 12.83,18.76 12,19.96M8,8H5.08C6.03,6.34 7.57,5.06 9.4,4.44C8.8,5.55 8.35,6.75 8,8M5.08,16H8C8.35,17.25 8.8,18.45 9.4,19.56C7.57,18.93 6.03,17.65 5.08,16M4.26,14C4.1,13.36 4,12.69 4,12C4,11.31 4.1,10.64 4.26,10H7.64C7.56,10.66 7.5,11.32 7.5,12C7.5,12.68 7.56,13.34 7.64,14M12,4.03C12.83,5.23 13.5,6.57 13.91,8H10.09C10.5,6.57 11.17,5.23 12,4.03M18.92,8H15.97C15.65,6.75 15.19,5.55 14.59,4.44C16.43,5.07 17.96,6.34 18.92,8M12,2C6.47,2 2,6.5 2,12A10,10 0 0,0 12,22A10,10 0 0,0 22,12A10,10 0 0,0 12,2Z"
            ),
            Icon::Check => mdi!("M21,7L9,19L3.5,13.5L4.91,12.09L9,16.17L19.59,5.59L21,7Z"),
            Icon::Save => mdi!(
                "M15,9H5V5H15M12,19A3,3 0 0,1 9,16A3,3 0 0,1 12,13A3,3 0 0,1 15,16A3,3 0 0,1 12,19M17,3H5C3.89,3 3,3.9 3,5V19A2,2 0 0,0 5,21H19A2,2 0 0,0 21,19V7L17,3Z"
            ),
            Icon::Screen => mdi!(
                "M21,16H3V4H21M21,2H3C1.89,2 1,2.89 1,4V16A2,2 0 0,0 3,18H10V20H8V22H16V20H14V18H21A2,2 0 0,0 23,16V4C23,2.89 22.1,2 21,2Z"
            ),
            Icon::Phone => mdi!(
                "M17,19H7V5H17M17,1H7C5.89,1 5,1.89 5,3V21A2,2 0 0,0 7,23H17A2,2 0 0,0 19,21V3C19,1.89 18.1,1 17,1Z"
            ),
            Icon::Pencil => mdi!(
                "M20.71,7.04C21.1,6.65 21.1,6 20.71,5.63L18.37,3.29C18,2.9 17.35,2.9 16.96,3.29L15.12,5.12L18.87,8.87M3,17.25V21H6.75L17.81,9.93L14.06,6.18L3,17.25Z"
            ),
            Icon::Clock => mdi!(
                "M12,20A8,8 0 0,0 20,12A8,8 0 0,0 12,4A8,8 0 0,0 4,12A8,8 0 0,0 12,20M12,2A10,10 0 0,1 22,12A10,10 0 0,1 12,22C6.47,22 2,17.5 2,12A10,10 0 0,1 12,2M12.5,7V12.25L17,14.92L16.25,16.15L11,13V7H12.5Z"
            ),
            Icon::Folder => mdi!(
                "M10,4H4C2.89,4 2,4.89 2,6V18A2,2 0 0,0 4,20H20A2,2 0 0,0 22,18V8C22,6.89 21.1,6 20,6H12L10,4Z"
            ),
            Icon::Link => mdi!(
                "M3.9,12C3.9,10.29 5.29,8.9 7,8.9H11V7H7A5,5 0 0,0 2,12A5,5 0 0,0 7,17H11V15.1H7C5.29,15.1 3.9,13.71 3.9,12M8,13H16V11H8V13M17,7H13V8.9H17C18.71,8.9 20.1,10.29 20.1,12C20.1,13.71 18.71,15.1 17,15.1H13V17H17A5,5 0 0,0 22,12A5,5 0 0,0 17,7Z"
            ),
        }
    }

    /// The icon for a kind of resource.
    pub fn of(kind: &lantern_engine::Kind) -> Icon {
        use lantern_engine::Kind;
        match kind {
            Kind::Video => Icon::Video,
            Kind::Image => Icon::Image,
            Kind::Audio => Icon::Music,
            Kind::Text => Icon::Book,
            Kind::Web => Icon::Link,
            _ => Icon::Document,
        }
    }
}

/// The iced theme, so built-in widgets (scrollbars) match.
pub fn theme(p: Palette) -> iced::Theme {
    iced::Theme::custom(
        "lantern",
        iced::theme::Palette {
            background: p.surface,
            text: p.on_surface,
            primary: p.primary,
            success: p.tertiary,
            warning: p.tertiary,
            danger: p.error,
        },
    )
}
