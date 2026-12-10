//! Shared UI tokens, animation primitives, and reusable iced widgets for
//! Lantern.
//!
//! This crate has zero dependency on `lantern-app` or `lantern-engine`: every
//! control is generic over `Message` and derives its colours from [`Palette`]
//! and [`Tone`].

pub mod animate;
pub mod claim;
pub mod palette;
pub mod tokens;
pub mod widgets;

pub use animate::{
    Glide, HOVER_DURATION, HoverPress, MotionConfig, PRESS_DURATION, between, blend, bubble, ease,
    shake,
};
pub use palette::{
    APART, EDGE, NOTE_INK, NOTE_ON_INK, NOTE_SURFACE, Palette, SECTION_SLOTS, SOUND_LINE,
    Source as PaletteSource, contrast, contrast_of, delta_e, luminance, opposite,
};
pub use tokens::{
    BADGE, BODY, BOLD, CARD_RADIUS, COMPACT, CTA, ControlSize, DISABLED, FOCUS, HEADING, MEDIUM,
    META, PILL, PILL_RADIUS, PILL_SMALL, PRESS_VEIL, ROW_RADIUS, SCROLLBAR, SCROLLBAR_GAP,
    SCROLLBAR_GUTTER, SELECTED, THUMB_RADIUS, TIP_DELAY, TIP_GAP, TIP_MAX_WIDTH, TITLE, Tone, UI,
    VEIL, animated_fill, card_glass, floating_glass, focus_ring, ghost, mark_glass, pill, ringed,
    row, scrollbar, styled, theme, tip, tip_glass, tip_on_glass, veil, veil_at,
};
pub use widgets::{
    Backdrop, Button, ConfirmState, DEFAULT_CONFIRM_WINDOW, Dropdown, Glass, IconButton, StepDir,
    behind, caption, chip, close_button, confirm_button, glass, hinted, hinted_if, indicator,
    list_row, place, place_ink, places, rule, scrim, scroll_area, segmented, stepper_button,
    swatch, switch, toggle,
};
