//! Material colour roles (`primary`, `surface`, `on_surface_variant`…), so the
//! app can follow a desktop theme while keeping pinned semantic roles distinct.
//!
//! `colors = "<file>"` in the config names a JSON file of roles in the format
//! Matugen templates write (`{"primary": "#ffb2bf", "on_surface": "#f0dee0", …}`).
//! Two roles are pinned: `error` is always a red and `tertiary` (on stage) is
//! always an amber (or teal if `primary` is amber). Section colours that look
//! like any pinned role are skipped automatically.

use std::path::PathBuf;
use std::time::SystemTime;

use iced::Color;
use serde::{Deserialize, Deserializer};

/// Number of distinct section colour slots.
pub const SECTION_SLOTS: usize = 6;

/// The colour roles the dashboard uses.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default)]
pub struct Palette {
    /// Primary brand/selection accent.
    #[serde(deserialize_with = "hex")]
    pub primary: Color,
    /// Foreground drawn on solid `primary`.
    #[serde(deserialize_with = "hex")]
    pub on_primary: Color,
    /// A ground for text in the brand's colour, such as a lower third's
    /// band on the stage.
    #[serde(deserialize_with = "hex")]
    pub primary_container: Color,
    /// Foreground drawn on a `primary` container tint.
    #[serde(deserialize_with = "hex")]
    pub on_primary_container: Color,
    /// What is on stage now: pinned amber (or teal when `primary` is amber).
    #[serde(skip)]
    pub tertiary: Color,
    /// Foreground drawn on a `tertiary` container tint.
    #[serde(deserialize_with = "hex")]
    pub on_tertiary_container: Color,
    /// Blackout and failures: pinned red.
    #[serde(skip)]
    pub error: Color,
    /// Base window background.
    #[serde(deserialize_with = "hex")]
    pub surface: Color,
    /// Primary text and icons on `surface`.
    #[serde(deserialize_with = "hex")]
    pub on_surface: Color,
    /// Secondary/muted text and icons on `surface`.
    #[serde(deserialize_with = "hex")]
    pub on_surface_variant: Color,
    /// Elevated container ground (cards, side panes).
    #[serde(deserialize_with = "hex")]
    pub surface_container: Color,
    /// Highest container ground (inputs, tracks, pills).
    #[serde(deserialize_with = "hex")]
    pub surface_container_highest: Color,
    /// Strong border / outline role.
    #[serde(deserialize_with = "hex")]
    pub outline: Color,
    /// Subtle divider / border role.
    #[serde(deserialize_with = "hex")]
    pub outline_variant: Color,
    /// How far [`Palette::dimmed`] this palette is (`0.0`..=`1.0`).
    #[serde(skip)]
    pub dim: f32,
    /// Distinct colours assigned to section slots.
    #[serde(skip)]
    pub sections: [Color; SECTION_SLOTS],
}

type Grounds = (u32, u32);

const ERROR: Grounds = (0xFF5449, 0xBA1A1A);
const ON_STAGE: [Grounds; 2] = [(0xFFB300, 0x8A5A00), (0x4DD0E1, 0x00696E)];

/// Minimum perceptual distance (CIEDE2000) between distinct semantic roles.
pub const APART: f32 = 15.0;

const SECTIONS: [u32; 10] = [
    0xD7BCF7, 0xFFB1C8, 0x7FD8C9, 0xF4C27A, 0x8EC5FF, 0xA6DC8F, 0xFFB59A, 0xD9E58A, 0x8FE3F0,
    0xEBB2FF,
];
const SECTIONS_LIGHT: [u32; 10] = [
    0x6F4FA8, 0xA83D64, 0x1F7A6D, 0x8F5E0E, 0x2D67A8, 0x447A2F, 0x5E6B12, 0x0E6F86, 0x96336F,
    0x9C4A2E,
];

/// An edge drawn without a palette (such as a picture frame): keeps 3:1
/// contrast against dark, light, and black grounds.
pub const EDGE: Color = rgb(0x767676);

/// Warm sticky-note accent ink used for operator notes and their rail markers.
pub const NOTE_INK: Color = Color::from_rgb(0.953, 0.835, 0.541);
/// Dark ink drawn on top of [`NOTE_INK`] badges.
pub const NOTE_ON_INK: Color = Color::from_rgb(0.09, 0.09, 0.11);
/// Subtle warm surface for open operator note cards.
pub const NOTE_SURFACE: Color = Color::from_rgb(0.17, 0.165, 0.13);
/// Accent colour for the paired-sound rail line.
pub const SOUND_LINE: Color = Color::from_rgb(0.557, 0.773, 1.0);

impl Default for Palette {
    /// Material's baseline dark scheme, with pinned roles resolved.
    fn default() -> Self {
        Palette {
            primary: rgb(0xD0BCFF),
            on_primary: rgb(0x381E72),
            primary_container: rgb(0x4F378B),
            on_primary_container: rgb(0xEADDFF),
            tertiary: rgb(ON_STAGE[0].0),
            on_tertiary_container: rgb(0xFFD8E4),
            error: rgb(ERROR.0),
            surface: rgb(0x141218),
            on_surface: rgb(0xE6E0E9),
            on_surface_variant: rgb(0xCAC4D0),
            surface_container: rgb(0x211F26),
            surface_container_highest: rgb(0x36343B),
            outline: rgb(0x938F99),
            outline_variant: rgb(0x49454F),
            dim: 0.0,
            sections: [Color::BLACK; SECTION_SLOTS],
        }
        .pinned()
    }
}

impl Palette {
    /// Parses a Matugen-style JSON roles file, ignoring unknown keys.
    pub fn parse(json: &str) -> Result<Palette, String> {
        serde_json::from_str(json)
            .map(Palette::pinned)
            .map_err(|err| err.to_string())
    }

    /// Returns `color` with alpha set to `alpha`.
    pub fn tint(color: Color, alpha: f32) -> Color {
        Color { a: alpha, ..color }
    }

    /// Whether the surface ground is light.
    pub fn light(self) -> bool {
        let ground = self.surface;
        0.2126 * ground.r + 0.7152 * ground.g + 0.0722 * ground.b > 0.5
    }

    fn pinned(self) -> Palette {
        let light = self.light();
        let pick = |(dark, bright): Grounds| rgb(if light { bright } else { dark });
        let error = pick(ERROR);
        let tertiary = ON_STAGE
            .into_iter()
            .map(pick)
            .find(|stage| delta_e(*stage, self.primary) >= APART)
            .unwrap_or(pick(ON_STAGE[0]));
        let pool = match light {
            true => SECTIONS_LIGHT,
            false => SECTIONS,
        }
        .map(rgb);
        let clear: Vec<Color> = pool
            .into_iter()
            .filter(|colour| {
                [self.primary, tertiary, error]
                    .into_iter()
                    .all(|role| delta_e(*colour, role) >= APART)
            })
            .collect();
        let taken = if clear.is_empty() { &pool[..] } else { &clear };
        Palette {
            error,
            tertiary,
            sections: std::array::from_fn(|slot| taken[slot % taken.len()]),
            ..self
        }
    }

    /// Returns a dimmed copy of the palette (`far` in `0.0..=1.0`).
    pub fn dimmed(self, far: f32) -> Palette {
        let dim = |colour: Color| crate::animate::blend(colour, self.surface, 0.68 * far);
        Palette {
            primary: dim(self.primary),
            on_primary_container: dim(self.on_primary_container),
            tertiary: dim(self.tertiary),
            on_tertiary_container: dim(self.on_tertiary_container),
            error: dim(self.error),
            on_surface: dim(self.on_surface),
            on_surface_variant: dim(self.on_surface_variant),
            outline: dim(self.outline),
            outline_variant: dim(self.outline_variant),
            dim: far,
            ..self
        }
    }

    /// Returns the colour for section `slot`, respecting [`Palette::dim`].
    pub fn section(self, slot: u8) -> Color {
        let colour = self.sections[usize::from(slot) % SECTION_SLOTS];
        crate::animate::blend(colour, self.surface, 0.68 * self.dim)
    }
}

/// How bright `colour` looks, from 0 (black) to 1 (white): WCAG's
/// relative luminance. Alpha is ignored.
pub fn luminance(colour: Color) -> f32 {
    let [r, g, b, _] = colour.into_linear();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// How far apart two colours are in brightness, WCAG's contrast ratio:
/// 1 for the same, 21 for black and white. Text wants 4.5 or more.
pub fn contrast(a: Color, b: Color) -> f32 {
    contrast_of(luminance(a), luminance(b))
}

/// [`contrast`] of two luminances.
pub fn contrast_of(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Black or white, whichever stands out more from `colour`: a halo or a
/// ground for text of that colour.
pub fn opposite(colour: Color) -> Color {
    if contrast(colour, Color::BLACK) >= contrast(colour, Color::WHITE) {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

/// Perceptual colour difference (CIEDE2000), ignoring alpha.
pub fn delta_e(a: Color, b: Color) -> f32 {
    ciede2000(lab(a), lab(b)) as f32
}

fn lab(colour: Color) -> [f64; 3] {
    let linear = |c: f32| {
        let c = f64::from(c);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (linear(colour.r), linear(colour.g), linear(colour.b));
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f64| {
        if t > 216.0 / 24389.0 {
            t.cbrt()
        } else {
            (24389.0 / 27.0 * t + 16.0) / 116.0
        }
    };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn ciede2000([l1, a1, b1]: [f64; 3], [l2, a2, b2]: [f64; 3]) -> f64 {
    use std::f64::consts::PI;
    let pow7 = |c: f64| c.powi(7);
    let c_mean = (a1.hypot(b1) + a2.hypot(b2)) / 2.0;
    let g = 0.5 * (1.0 - (pow7(c_mean) / (pow7(c_mean) + pow7(25.0))).sqrt());
    let (a1, a2) = ((1.0 + g) * a1, (1.0 + g) * a2);
    let (c1, c2) = (a1.hypot(b1), a2.hypot(b2));
    let hue = |a: f64, b: f64| {
        if a == 0.0 && b == 0.0 {
            0.0
        } else {
            b.atan2(a).rem_euclid(2.0 * PI)
        }
    };
    let (h1, h2) = (hue(a1, b1), hue(a2, b2));
    let chromatic = c1 * c2 != 0.0;
    let dh = match h2 - h1 {
        _ if !chromatic => 0.0,
        d if d > PI => d - 2.0 * PI,
        d if d < -PI => d + 2.0 * PI,
        d => d,
    };
    let (dl, dc) = (l2 - l1, c2 - c1);
    let dh_big = 2.0 * (c1 * c2).sqrt() * (dh / 2.0).sin();
    let l_mean = (l1 + l2) / 2.0;
    let c_mean = (c1 + c2) / 2.0;
    let h_mean = match (h1 - h2).abs() {
        _ if !chromatic => h1 + h2,
        d if d <= PI => (h1 + h2) / 2.0,
        _ if h1 + h2 < 2.0 * PI => (h1 + h2 + 2.0 * PI) / 2.0,
        _ => (h1 + h2 - 2.0 * PI) / 2.0,
    };
    let deg = |d: f64| d.to_radians();
    let t = 1.0 - 0.17 * (h_mean - deg(30.0)).cos()
        + 0.24 * (2.0 * h_mean).cos()
        + 0.32 * (3.0 * h_mean + deg(6.0)).cos()
        - 0.20 * (4.0 * h_mean - deg(63.0)).cos();
    let d_theta = deg(30.0) * (-((h_mean.to_degrees() - 275.0) / 25.0).powi(2)).exp();
    let r_c = 2.0 * (pow7(c_mean) / (pow7(c_mean) + pow7(25.0))).sqrt();
    let s_l = 1.0 + 0.015 * (l_mean - 50.0).powi(2) / (20.0 + (l_mean - 50.0).powi(2)).sqrt();
    let s_c = 1.0 + 0.045 * c_mean;
    let s_h = 1.0 + 0.015 * c_mean * t;
    let r_t = -(2.0 * d_theta).sin() * r_c;
    let (l, c, h) = (dl / s_l, dc / s_c, dh_big / s_h);
    (l * l + c * c + h * h + r_t * c * h).sqrt()
}

const fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn hex<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
    let text = String::deserialize(deserializer)?;
    text.strip_prefix('#')
        .filter(|digits| digits.len() == 6)
        .and_then(|digits| u32::from_str_radix(digits, 16).ok())
        .map(rgb)
        .ok_or_else(|| serde::de::Error::custom(format!("not a #rrggbb colour: {text:?}")))
}

/// Watches a roles file by mtime so live wallpaper/theme updates recolour the UI.
#[derive(Debug)]
pub struct Source {
    path: PathBuf,
    read: Option<SystemTime>,
}

impl Source {
    /// Creates a new file-backed palette source.
    pub fn new(path: PathBuf) -> Source {
        Source { path, read: None }
    }

    /// Returns a freshly parsed [`Palette`] if the file changed since the last
    /// call (or on the first call).
    pub fn changed(&mut self) -> Option<Result<Palette, String>> {
        let modified = std::fs::metadata(&self.path)
            .and_then(|meta| meta.modified())
            .ok();
        if self.read.is_some() && modified == self.read {
            return None;
        }
        self.read = modified;
        let fail = |err: &dyn std::fmt::Display| format!("{}: {err}", self.path.display());
        Some(
            std::fs::read_to_string(&self.path)
                .map_err(|err| fail(&err))
                .and_then(|json| Palette::parse(&json).map_err(|err| fail(&err))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_runs_from_one_for_the_same_to_21_for_black_and_white() {
        assert!((contrast(Color::BLACK, Color::WHITE) - 21.0).abs() < 1e-3);
        assert!((contrast(Color::WHITE, Color::BLACK) - 21.0).abs() < 1e-3);
        assert!((contrast(rgb(0x777777), rgb(0x777777)) - 1.0).abs() < 1e-6);
        // WCAG's own example: #777 on white is just under 4.5.
        assert!((contrast(rgb(0x777777), Color::WHITE) - 4.48).abs() < 0.01);
        assert_eq!(opposite(Color::WHITE), Color::BLACK);
        assert_eq!(opposite(rgb(0x16306b)), Color::WHITE);
    }

    #[test]
    fn roles_come_from_the_file_and_missing_ones_from_the_default() {
        let palette =
            Palette::parse(r##"{"primary": "#ffb2bf", "scrim": "#000000", "surface": "#191112", "primary_container": "#713341"}"##)
                .unwrap();
        assert_eq!(palette.primary, Color::from_rgb8(0xff, 0xb2, 0xbf));
        assert_eq!(
            palette.primary_container,
            Color::from_rgb8(0x71, 0x33, 0x41)
        );
        assert_eq!(palette.surface, Color::from_rgb8(0x19, 0x11, 0x12));
        assert_eq!(palette.outline, Palette::default().outline);
    }

    #[test]
    fn there_is_a_colour_for_every_slot_a_section_can_have() {
        let dark = Palette::default();
        let light = Palette::parse(r##"{"surface": "#fdf7ff", "primary": "#6750a4"}"##).unwrap();
        for palette in [dark, light] {
            let colours: Vec<Color> = (0..SECTION_SLOTS as u8)
                .map(|slot| palette.section(slot))
                .collect();
            for (i, colour) in colours.iter().enumerate() {
                assert!(!colours[..i].contains(colour), "slot {i} repeats");
            }
        }
        assert_eq!(dark.section(0), rgb(0xFFB1C8));
        assert_eq!(light.section(0), rgb(0xA83D64));
        assert_ne!(dark.dimmed(1.0).section(0), dark.section(0));
    }

    #[test]
    fn a_theme_cannot_make_blackout_and_on_stage_the_same_pink() {
        let pink = Palette::parse(
            r##"{"primary": "#ffb2bf", "tertiary": "#efbd94", "error": "#ffb4ab", "surface": "#191112"}"##,
        )
        .unwrap();
        assert_eq!(pink.error, rgb(ERROR.0));
        assert_eq!(pink.tertiary, rgb(ON_STAGE[0].0));
        let light = Palette::parse(r##"{"surface": "#fff8f7", "error": "#ffb4ab"}"##).unwrap();
        assert_eq!(light.error, rgb(ERROR.1));
        assert_eq!(light.tertiary, rgb(ON_STAGE[0].1));
        let amber = Palette::parse(r##"{"primary": "#ffb95c"}"##).unwrap();
        assert_eq!(amber.tertiary, rgb(ON_STAGE[1].0));

        for palette in [Palette::default(), pink, light, amber] {
            let roles = [palette.primary, palette.tertiary, palette.error];
            for (i, a) in roles.iter().enumerate() {
                for b in &roles[i + 1..] {
                    assert!(delta_e(*a, *b) >= APART, "{a:?} and {b:?} collide");
                }
            }
            for slot in 0..SECTION_SLOTS as u8 {
                let section = palette.section(slot);
                for role in roles {
                    assert!(
                        delta_e(section, role) >= APART,
                        "section {slot} looks like {role:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn colour_difference_matches_the_published_ciede2000_pairs() {
        let pairs = [
            ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
            ([50.0, 0.0, 0.0], [50.0, -1.0, 2.0], 2.3669),
            ([50.0, 2.5, 0.0], [73.0, 25.0, -18.0], 27.1492),
            ([50.0, 2.5, 0.0], [50.0, 3.2592, 0.3350], 1.0000),
        ];
        for (a, b, want) in pairs {
            let got = ciede2000(a, b);
            assert!((got - want).abs() < 1e-4, "{a:?} {b:?}: {got} not {want}");
            assert!((ciede2000(b, a) - want).abs() < 1e-4, "symmetric");
        }
        let red = lab(rgb(0xFF0000));
        for (got, want) in red.iter().zip([53.24, 80.09, 67.20]) {
            assert!((got - want).abs() < 0.05, "{red:?}");
        }
        assert_eq!(delta_e(Color::WHITE, Color::WHITE), 0.0);
        assert!(delta_e(Color::BLACK, Color::WHITE) > 99.0);
    }

    #[test]
    fn a_bad_colour_is_an_error() {
        let err = Palette::parse(r#"{"primary": "pink"}"#).unwrap_err();
        assert!(err.contains("not a #rrggbb colour"), "{err}");
    }

    #[test]
    fn the_file_is_read_again_only_when_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("colors.json");
        std::fs::write(&path, r##"{"primary": "#112233"}"##).unwrap();
        let mut source = Source::new(path.clone());
        let first = source.changed().unwrap().unwrap();
        assert_eq!(first.primary, Color::from_rgb8(0x11, 0x22, 0x33));
        assert!(source.changed().is_none(), "unchanged");

        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::write(&path, r##"{"primary": "#445566"}"##).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let second = source.changed().unwrap().unwrap();
        assert_eq!(second.primary, Color::from_rgb8(0x44, 0x55, 0x66));

        std::fs::remove_file(&path).unwrap();
        assert!(source.changed().unwrap().is_err(), "gone");
    }
}
