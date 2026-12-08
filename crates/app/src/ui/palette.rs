//! Colour palette roles, re-exported from [`lantern_ui::palette`].

pub use lantern_ui::palette::{EDGE, Palette, Source};

const _: () = assert!(lantern_ui::SECTION_SLOTS == lantern_engine::COLORS as usize);
