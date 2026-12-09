//! A reusable dropdown control with Escape dismissal, outside-click swallowing,
//! downward-first placement, and shared [`Palette`] styling.
//!
//! Replaces raw `iced::widget::pick_list` so menus:
//! - open downward whenever they fit below the trigger (flipping upward only
//!   when genuinely clipped by the viewport),
//! - own the keyboard while open: `Escape` closes, the arrows and Enter pick,
//!   other plain keys are swallowed, and each is [claimed](crate::claim) so
//!   the app's own Escape doesn't also fire,
//! - swallow outside clicks instead of mutating covered rows, and
//! - block hover events on lower layers while open.

use std::fmt;

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::{Clipboard, Shell, Widget};
use iced::keyboard::key::Named;
use iced::{
    Alignment, Background, Border, Color, Element, Event, Length, Padding, Pixels, Point,
    Rectangle, Shadow, Size, Vector, alignment, keyboard, mouse,
};

use crate::palette::Palette;
use crate::tokens::{BODY, UI, veil};

const MENU_GAP: f32 = 4.0;
const MENU_EDGE: f32 = 8.0;
const MENU_RADIUS: f32 = 8.0;
const MENU_MAX_HEIGHT: f32 = 260.0;

// The full-size triangles, drawn small: Inter has no U+25BE/U+25B4, and
// basic shaping never falls back to a font that does, so those drew a box.
const CHEVRON_CLOSED: &str = "▼";
const CHEVRON_OPEN: &str = "▲";
const CHEVRON_SCALE: f32 = 0.6;

/// A reusable dropdown selector generic over option type `T` and `Message`.
pub struct Dropdown<'a, T, Message> {
    palette: Palette,
    options: Vec<T>,
    selected: Option<T>,
    placeholder: String,
    on_select: Box<dyn Fn(T) -> Message + 'a>,
    width: Length,
    text_size: f32,
    padding: Padding,
}

impl<'a, T, Message> Dropdown<'a, T, Message>
where
    T: fmt::Display + Clone + PartialEq + 'a,
{
    /// Creates a new dropdown with `options`, current `selected` value, and
    /// `on_select` callback.
    pub fn new(
        palette: Palette,
        options: impl Into<Vec<T>>,
        selected: Option<T>,
        on_select: impl Fn(T) -> Message + 'a,
    ) -> Self {
        Self {
            palette,
            options: options.into(),
            selected,
            placeholder: String::new(),
            on_select: Box::new(on_select),
            width: Length::Shrink,
            text_size: BODY,
            padding: Padding::from([4, 8]),
        }
    }

    /// Text shown when `selected` is `None`.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Sets the trigger width.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Sets the label text size for both trigger and menu rows.
    pub fn text_size(mut self, size: f32) -> Self {
        self.text_size = size;
        self
    }

    /// Sets the trigger padding.
    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }
}

#[derive(Debug, Default)]
struct State {
    is_open: bool,
    hovered_option: Option<usize>,
    trigger_hovered: bool,
}

impl<'a, T, Message> Widget<Message, iced::Theme, iced::Renderer> for Dropdown<'a, T, Message>
where
    T: fmt::Display + Clone + PartialEq + 'a,
    Message: 'a,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: self.width,
            height: Length::Shrink,
        }
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let line_height = self.text_size * 1.3;
        let height = line_height + self.padding.y();
        let size = limits.resolve(self.width, Length::Fixed(height), Size::new(120.0, height));
        layout::Node::new(size)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();

        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let over = cursor.is_over(bounds);
                if over != state.trigger_hovered {
                    state.trigger_hovered = over;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(bounds) =>
            {
                state.is_open = !state.is_open;
                state.hovered_option = self
                    .selected
                    .as_ref()
                    .and_then(|sel| self.options.iter().position(|opt| opt == sel));
                shell.capture_event();
                shell.request_redraw();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let p = self.palette;

        let bg = if state.trigger_hovered || state.is_open {
            veil(p.surface_container_highest, p)
        } else {
            p.surface_container_highest
        };
        let border = Border {
            radius: MENU_RADIUS.into(),
            color: if state.is_open {
                p.primary
            } else {
                Color::TRANSPARENT
            },
            width: if state.is_open { 1.0 } else { 0.0 },
        };

        renderer.fill_quad(
            Quad {
                bounds,
                border,
                shadow: Shadow::default(),
                snap: true,
            },
            Background::Color(bg),
        );

        let (label, color) = match &self.selected {
            Some(val) => (val.to_string(), p.on_surface),
            None => (self.placeholder.clone(), p.on_surface_variant),
        };

        let chevron_space = self.text_size + 6.0;
        let text_width = (bounds.width - self.padding.x() - chevron_space).max(0.0);

        renderer.fill_text(
            text::Text {
                content: label,
                bounds: Size::new(text_width, bounds.height),
                size: Pixels(self.text_size),
                line_height: text::LineHeight::default(),
                font: UI,
                align_x: text::Alignment::Left,
                align_y: alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            },
            Point::new(bounds.x + self.padding.left, bounds.center_y()),
            color,
            *viewport,
        );

        let chevron = if state.is_open {
            CHEVRON_OPEN
        } else {
            CHEVRON_CLOSED
        };
        renderer.fill_text(
            text::Text {
                content: chevron.to_string(),
                bounds: Size::new(chevron_space, bounds.height),
                size: Pixels(self.text_size * CHEVRON_SCALE),
                line_height: text::LineHeight::default(),
                font: UI,
                align_x: text::Alignment::Right,
                align_y: alignment::Vertical::Center,
                shaping: text::Shaping::Basic,
                wrapping: text::Wrapping::None,
            },
            Point::new(
                bounds.x + bounds.width - self.padding.right,
                bounds.center_y(),
            ),
            p.on_surface_variant,
            *viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &iced::Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let state = tree.state.downcast_mut::<State>();
        if !state.is_open {
            return None;
        }
        let trigger = layout.bounds() + translation;
        Some(overlay::Element::new(Box::new(MenuOverlay {
            palette: self.palette,
            options: &self.options,
            selected: self.selected.as_ref(),
            on_select: self.on_select.as_ref(),
            state,
            trigger,
            text_size: self.text_size,
        })))
    }
}

impl<'a, T, Message> From<Dropdown<'a, T, Message>> for Element<'a, Message>
where
    T: fmt::Display + Clone + PartialEq + 'a,
    Message: 'a,
{
    fn from(dropdown: Dropdown<'a, T, Message>) -> Self {
        Element::new(dropdown)
    }
}

struct MenuOverlay<'a, 'b, T, Message> {
    palette: Palette,
    options: &'b [T],
    selected: Option<&'b T>,
    on_select: &'b (dyn Fn(T) -> Message + 'a),
    state: &'b mut State,
    trigger: Rectangle,
    text_size: f32,
}

impl<T, Message> MenuOverlay<'_, '_, T, Message>
where
    T: Clone,
{
    /// A key pressed while the menu is open, and whether the menu took it.
    ///
    /// The open menu is the topmost thing on screen, so it owns the
    /// keyboard: Escape closes it, the arrows and Enter pick, and any other
    /// key without Ctrl or Alt is swallowed, so Delete or a typed letter
    /// can't reach the rows the menu covers. Every key it takes it also
    /// [claims](crate::claim), so the app's own listener (which hears
    /// captured keys too) leaves it be: Escape that closed a menu doesn't
    /// also close the settings it was in. Ctrl and Alt keys go on to the
    /// app, which decides by what is open under the menu.
    fn on_key(
        &mut self,
        key: &keyboard::Key,
        modifiers: keyboard::Modifiers,
        shell: &mut Shell<'_, Message>,
    ) -> bool {
        match key {
            keyboard::Key::Named(Named::Escape) => self.state.is_open = false,
            keyboard::Key::Named(Named::ArrowDown) if !self.options.is_empty() => {
                self.state.hovered_option = Some(match self.state.hovered_option {
                    Some(i) => (i + 1) % self.options.len(),
                    None => 0,
                });
            }
            keyboard::Key::Named(Named::ArrowUp) if !self.options.is_empty() => {
                self.state.hovered_option = Some(match self.state.hovered_option {
                    Some(0) | None => self.options.len() - 1,
                    Some(i) => i - 1,
                });
            }
            keyboard::Key::Named(Named::Enter) => {
                if let Some(option) = self
                    .state
                    .hovered_option
                    .and_then(|idx| self.options.get(idx))
                {
                    shell.publish((self.on_select)(option.clone()));
                }
                self.state.is_open = false;
            }
            _ if modifiers.control() || modifiers.command() || modifiers.alt() => return false,
            // A modifier on its own is no key press of the menu's.
            keyboard::Key::Named(
                Named::Shift | Named::Control | Named::Alt | Named::Super | Named::Meta,
            ) => return false,
            _ => {}
        }
        crate::claim::claim(key);
        true
    }
}

impl<T, Message> MenuOverlay<'_, '_, T, Message> {
    fn row_height(&self) -> f32 {
        (self.text_size * 1.3 + 10.0).max(26.0)
    }

    fn menu_rect(&self, viewport_size: Size) -> Rectangle {
        let row_h = self.row_height();
        let content_h = (self.options.len() as f32 * row_h + 8.0).min(MENU_MAX_HEIGHT);
        let width = self.trigger.width.max(120.0);
        let x = self.trigger.x.clamp(
            MENU_EDGE,
            (viewport_size.width - width - MENU_EDGE).max(MENU_EDGE),
        );

        let below_y = self.trigger.y + self.trigger.height + MENU_GAP;
        let fits_below = below_y + content_h <= viewport_size.height - MENU_EDGE;
        let y = if fits_below {
            below_y
        } else {
            let above_y = self.trigger.y - MENU_GAP - content_h;
            if above_y >= MENU_EDGE {
                above_y
            } else {
                // Clamp to whichever side has more room.
                below_y.min((viewport_size.height - content_h - MENU_EDGE).max(MENU_EDGE))
            }
        };

        Rectangle {
            x,
            y,
            width,
            height: content_h,
        }
    }

    fn option_at(&self, menu: Rectangle, point: Point) -> Option<usize> {
        if !menu.contains(point) {
            return None;
        }
        let rel_y = point.y - (menu.y + 4.0);
        if rel_y < 0.0 {
            return None;
        }
        let idx = (rel_y / self.row_height()) as usize;
        (idx < self.options.len()).then_some(idx)
    }
}

impl<T, Message> overlay::Overlay<Message, iced::Theme, iced::Renderer>
    for MenuOverlay<'_, '_, T, Message>
where
    T: fmt::Display + Clone + PartialEq,
{
    fn layout(&mut self, _renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        let rect = self.menu_rect(bounds);
        layout::Node::new(rect.size()).move_to(rect.position())
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let menu = layout.bounds();

        match event {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                if self.on_key(key, *modifiers, shell) {
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let hovered = cursor.position().and_then(|pt| self.option_at(menu, pt));
                if hovered != self.state.hovered_option {
                    self.state.hovered_option = hovered;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left | mouse::Button::Right,
            )) => {
                if let Some(pt) = cursor.position()
                    && let Some(idx) = self.option_at(menu, pt)
                    && let Some(option) = self.options.get(idx)
                {
                    shell.publish((self.on_select)(option.clone()));
                }
                // Always close AND capture so outside clicks never mutate
                // covered rows underneath the menu.
                self.state.is_open = false;
                shell.capture_event();
                shell.request_redraw();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let menu = layout.bounds();
        if cursor
            .position()
            .and_then(|pt| self.option_at(menu, pt))
            .is_some()
        {
            mouse::Interaction::Pointer
        } else {
            // Returning Idle (rather than None) blocks hover leaks to layers
            // underneath while the menu is open.
            mouse::Interaction::Idle
        }
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let menu = layout.bounds();
        let p = self.palette;
        let row_h = self.row_height();

        renderer.fill_quad(
            Quad {
                bounds: menu,
                border: Border {
                    radius: MENU_RADIUS.into(),
                    color: p.outline_variant,
                    width: 1.0,
                },
                shadow: Shadow {
                    color: Color::BLACK.scale_alpha(0.45),
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 12.0,
                },
                snap: true,
            },
            Background::Color(p.surface_container_highest),
        );

        for (i, option) in self.options.iter().enumerate() {
            let row_bounds = Rectangle {
                x: menu.x + 4.0,
                y: menu.y + 4.0 + i as f32 * row_h,
                width: (menu.width - 8.0).max(0.0),
                height: row_h,
            };
            if row_bounds.y + row_bounds.height > menu.y + menu.height {
                break;
            }
            let is_selected = self.selected.is_some_and(|sel| sel == option);
            let is_hovered = self.state.hovered_option == Some(i);

            let (bg, fg) = if is_selected {
                (Some(p.primary), p.on_primary)
            } else if is_hovered {
                (Some(veil(p.surface_container_highest, p)), p.on_surface)
            } else {
                (None, p.on_surface)
            };

            if let Some(bg) = bg {
                renderer.fill_quad(
                    Quad {
                        bounds: row_bounds,
                        border: Border {
                            radius: 6.0.into(),
                            ..Border::default()
                        },
                        shadow: Shadow::default(),
                        snap: true,
                    },
                    Background::Color(bg),
                );
            }

            renderer.fill_text(
                text::Text {
                    content: option.to_string(),
                    bounds: Size::new((row_bounds.width - 16.0).max(0.0), row_bounds.height),
                    size: Pixels(self.text_size),
                    line_height: text::LineHeight::default(),
                    font: UI,
                    align_x: text::Alignment::Left,
                    align_y: Alignment::Center.into(),
                    shaping: text::Shaping::Advanced,
                    wrapping: text::Wrapping::None,
                },
                Point::new(row_bounds.x + 8.0, row_bounds.center_y()),
                fg,
                menu,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_menu<'a, 'b>(
        state: &'b mut State,
        options: &'b [&'static str],
        on_select: &'b (dyn Fn(&'static str) -> &'static str + 'a),
    ) -> MenuOverlay<'a, 'b, &'static str, &'static str> {
        state.is_open = true;
        MenuOverlay {
            palette: Palette::default(),
            options,
            selected: None,
            on_select,
            state,
            trigger: Rectangle::new(Point::ORIGIN, Size::new(160.0, 28.0)),
            text_size: BODY,
        }
    }

    #[test]
    fn the_chevrons_are_glyphs_the_bundled_font_has() {
        use iced::advanced::graphics::text::cosmic_text::{
            Attrs, Buffer, Family, FontSystem, Metrics, Shaping, fontdb,
        };

        // Inter alone, so a glyph it lacks has nowhere to fall back to.
        let mut inter = fontdb::Database::new();
        inter.load_font_data(include_bytes!("../../../app/fonts/Inter-Regular.ttf").to_vec());
        let mut fonts = FontSystem::new_with_locale_and_db("en-US".to_string(), inter);
        for chevron in [CHEVRON_CLOSED, CHEVRON_OPEN] {
            let mut line = Buffer::new(&mut fonts, Metrics::new(BODY, BODY));
            line.set_text(
                &mut fonts,
                chevron,
                &Attrs::new().family(Family::Name("Inter")),
                Shaping::Basic,
                None,
            );
            line.shape_until_scroll(&mut fonts, false);
            let glyphs: Vec<u16> = line
                .layout_runs()
                .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.glyph_id))
                .collect();
            assert!(
                !glyphs.is_empty() && glyphs.iter().all(|&id| id != 0),
                "{chevron} is not in Inter: {glyphs:?}"
            );
        }
    }

    #[test]
    fn escape_closes_the_menu_and_is_claimed_from_the_app() {
        let mut state = State::default();
        let options = ["A", "B"];
        let pick = |option| option;
        let mut menu = open_menu(&mut state, &options, &pick);
        let mut published = Vec::new();
        let mut shell = Shell::new(&mut published);
        let escape = keyboard::Key::Named(Named::Escape);
        assert!(menu.on_key(&escape, keyboard::Modifiers::empty(), &mut shell));
        assert!(!menu.state.is_open, "Escape closes it");
        assert!(
            crate::claim::take(&escape),
            "and the app's listener is told the key was the menu's"
        );
        assert!(published.is_empty());
    }

    #[test]
    fn an_open_menu_swallows_plain_keys_and_lets_ctrl_through() {
        let mut state = State::default();
        let options = ["A", "B"];
        let pick = |option| option;
        let mut menu = open_menu(&mut state, &options, &pick);
        let mut published = Vec::new();
        let mut shell = Shell::new(&mut published);
        let delete = keyboard::Key::Named(Named::Delete);
        assert!(
            menu.on_key(&delete, keyboard::Modifiers::empty(), &mut shell),
            "Delete can't reach the rows under the menu"
        );
        assert!(menu.state.is_open, "and doesn't close it");
        assert!(crate::claim::take(&delete));
        let z = keyboard::Key::Character("z".into());
        assert!(
            !menu.on_key(&z, keyboard::Modifiers::CTRL, &mut shell),
            "Ctrl keys are the app's to judge"
        );
        assert!(!crate::claim::take(&z));
        // Down picks the first, Enter takes it and closes.
        let down = keyboard::Key::Named(Named::ArrowDown);
        let enter = keyboard::Key::Named(Named::Enter);
        assert!(menu.on_key(&down, keyboard::Modifiers::empty(), &mut shell));
        assert!(menu.on_key(&enter, keyboard::Modifiers::empty(), &mut shell));
        assert!(crate::claim::take(&down) && crate::claim::take(&enter));
        assert!(!menu.state.is_open);
        drop(shell);
        assert_eq!(published, vec!["A"]);
    }

    #[test]
    fn menu_opens_downward_when_it_fits_even_in_lower_half() {
        let mut state = State {
            is_open: true,
            ..State::default()
        };
        let options = vec!["A", "B", "C"];
        let cb = |_: &str| {};
        // Trigger in the lower half of a 900px tall window (y=600), but 3 items
        // (~90px) still comfortably fit below (600 + 28 + 4 + 90 = 722 < 892).
        let overlay = MenuOverlay {
            palette: Palette::default(),
            options: &options,
            selected: Some(&"A"),
            on_select: &cb,
            state: &mut state,
            trigger: Rectangle::new(Point::new(100.0, 600.0), Size::new(160.0, 28.0)),
            text_size: BODY,
        };
        let rect = overlay.menu_rect(Size::new(1280.0, 900.0));
        assert!(
            rect.y > overlay.trigger.y,
            "should open downward when it fits: menu={rect:?}"
        );
    }

    #[test]
    fn menu_flips_upward_only_when_clipped_below() {
        let mut state = State {
            is_open: true,
            ..State::default()
        };
        let options = vec!["A", "B", "C", "D"];
        let cb = |_: &str| {};
        // Trigger near bottom edge (y=850 of 900px): doesn't fit below.
        let overlay = MenuOverlay {
            palette: Palette::default(),
            options: &options,
            selected: Some(&"A"),
            on_select: &cb,
            state: &mut state,
            trigger: Rectangle::new(Point::new(100.0, 850.0), Size::new(160.0, 28.0)),
            text_size: BODY,
        };
        let rect = overlay.menu_rect(Size::new(1280.0, 900.0));
        assert!(
            rect.y < overlay.trigger.y,
            "should flip upward when clipped below: menu={rect:?}"
        );
    }
}
