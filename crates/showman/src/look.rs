//! How the stage looks: what's behind the content, and how text is set.
//! A renderer draws a [`Look`]; this crate only describes it, so a plan can
//! carry one and look the same on any machine.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// How the stage looks. Sizes are in points on a stage 1080 lines tall, so
/// a smaller monitor of the same stage is a true miniature.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Look {
    /// The colour behind everything.
    pub background: Rgb,
    /// An image over the background colour, covering the stage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<PathBuf>,
    /// The colour of slide text.
    pub text: Rgb,
    /// A font family installed on the system; `None` is the renderer's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Text is set as large as fits, up to this.
    pub max_size: u16,
    /// ...and down to this: what doesn't fit is split into more slides
    /// ([`text_slides`](crate::text_slides)). A slide that still doesn't fit
    /// is set smaller, down to half of this (`docs/DESIGN.md`, "Text").
    pub min_size: u16,
    /// How far the image is dimmed toward the background colour where text
    /// is set over it, in percent, so the text reads. 0 leaves it as it is.
    #[serde(skip_serializing_if = "Look::is_default_dim")]
    pub dim: u8,
    /// Leave out the small line in the lower corner that says which verse
    /// a passage is at.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_reference: bool,
    /// The colour a lower third's band is tinted. `None` takes the
    /// desktop theme's primary container colour, so the band follows the
    /// dashboard's colours.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub band: Option<Rgb>,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            background: Rgb::BLACK,
            image: None,
            text: Rgb::WHITE,
            font: None,
            max_size: 96,
            min_size: 40,
            dim: Look::DIM,
            no_reference: false,
            band: None,
        }
    }
}

impl Look {
    /// The height, in lines, that sizes are given for.
    pub const STAGE_HEIGHT: f32 = 1080.0;

    /// How far an image is dimmed under text unless the look says: enough
    /// for white text to read over a bright picture.
    pub const DIM: u8 = 60;

    fn is_default_dim(dim: &u8) -> bool {
        *dim == Look::DIM
    }

    /// How opaque the background colour is drawn over the image under
    /// text, from 0.0 to 1.0.
    pub fn dimming(&self) -> f32 {
        f32::from(self.dim.min(100)) / 100.0
    }

    /// Whether nothing was changed from the default (black, white text).
    pub fn is_default(&self) -> bool {
        *self == Look::default()
    }

    /// The size range, smallest first, whichever way round it was set, and
    /// never below 1.
    pub fn sizes(&self) -> (u16, u16) {
        let (a, b) = (self.min_size.max(1), self.max_size.max(1));
        (a.min(b), a.max(b))
    }
}

/// What one level changes of the look it is given: a plan's section or a
/// single step. Whatever it leaves unset comes from the level above, so a
/// section can change only the background and keep the plan's font.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct LookChange {
    /// The colour behind everything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Rgb>,
    /// An image over the background colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<PathBuf>,
    /// Take away the image the levels above give. `image` here wins.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_image: bool,
    /// The colour of slide text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Rgb>,
    /// A font family installed on the system.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// The largest text is set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_size: Option<u16>,
    /// The size long text is split into slides for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_size: Option<u16>,
    /// How far the image is dimmed under text, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dim: Option<u8>,
    /// Whether a passage says which verse it is at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<bool>,
    /// The colour a lower third's band is tinted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub band: Option<Rgb>,
    /// Give the band the theme's colour again, whatever the levels above
    /// give. `band` here wins.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub theme_band: bool,
}

impl LookChange {
    /// Whether it changes nothing: then it need not be kept.
    pub fn is_empty(&self) -> bool {
        *self == LookChange::default()
    }

    /// Changes `look` where this level says something.
    pub fn apply(&self, look: &mut Look) {
        if let Some(background) = self.background {
            look.background = background;
        }
        if self.no_image {
            look.image = None;
        }
        if let Some(image) = &self.image {
            look.image = Some(image.clone());
        }
        if let Some(text) = self.text {
            look.text = text;
        }
        if let Some(font) = &self.font {
            look.font = Some(font.clone());
        }
        if let Some(max) = self.max_size {
            look.max_size = max;
        }
        if let Some(min) = self.min_size {
            look.min_size = min;
        }
        if let Some(dim) = self.dim {
            look.dim = dim;
        }
        if let Some(reference) = self.reference {
            look.no_reference = !reference;
        }
        if self.theme_band {
            look.band = None;
        }
        if let Some(band) = self.band {
            look.band = Some(band);
        }
    }
}

/// A colour, written `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    /// `#000000`.
    pub const BLACK: Rgb = Rgb([0, 0, 0]);
    /// `#ffffff`.
    pub const WHITE: Rgb = Rgb([255, 255, 255]);
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

impl FromStr for Rgb {
    type Err = String;

    /// `#rrggbb` or `#rgb`, the `#` optional.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let hex = text.trim().trim_start_matches('#');
        let digits: Vec<u8> = hex
            .chars()
            .map(|c| c.to_digit(16).map(|d| d as u8))
            .collect::<Option<_>>()
            .ok_or_else(|| format!("“{text}” isn't a colour like #1a2b3c"))?;
        match digits[..] {
            [r, g, b] => Ok(Rgb([r * 17, g * 17, b * 17])),
            [r1, r2, g1, g2, b1, b2] => Ok(Rgb([r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2])),
            _ => Err(format!("“{text}” isn't a colour like #1a2b3c")),
        }
    }
}

impl Serialize for Rgb {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_read_long_and_short_and_write_long() {
        assert_eq!("#1a2B3c".parse(), Ok(Rgb([0x1a, 0x2b, 0x3c])));
        assert_eq!("fff".parse(), Ok(Rgb::WHITE));
        assert!("#12345".parse::<Rgb>().is_err());
        assert!("blue".parse::<Rgb>().is_err());
        assert_eq!(Rgb([0x1a, 0x2b, 0x3c]).to_string(), "#1a2b3c");
    }

    #[test]
    fn a_partial_look_fills_in_the_rest_and_sizes_come_out_in_order() {
        let look: Look =
            serde_json::from_str(r##"{"background": "#102030", "max_size": 30}"##).unwrap();
        assert_eq!(look.background, Rgb([0x10, 0x20, 0x30]));
        assert_eq!(look.text, Rgb::WHITE);
        assert_eq!(look.sizes(), (30, 40), "a max below the min swaps");
        assert!(Look::default().is_default());
        assert_eq!(look.dim, Look::DIM, "an image is dimmed under text");
        let bright: Look = serde_json::from_str(r#"{"dim": 0}"#).unwrap();
        assert_eq!(bright.dimming(), 0.0);
        assert!(
            serde_json::to_string(&bright)
                .unwrap()
                .contains(r#""dim":0"#)
        );
        let json = serde_json::to_string(&Look::default()).unwrap();
        assert_eq!(
            json,
            r##"{"background":"#000000","text":"#ffffff","max_size":96,"min_size":40}"##
        );
    }

    #[test]
    fn a_change_touches_only_what_it_sets() {
        let mut look = Look {
            image: Some("sky.jpg".into()),
            font: Some("Georgia".into()),
            ..Look::default()
        };
        let change: LookChange =
            serde_json::from_str(r##"{"background": "#102030", "reference": false}"##).unwrap();
        change.apply(&mut look);
        assert_eq!(look.background, Rgb([0x10, 0x20, 0x30]));
        assert!(look.no_reference);
        assert_eq!(
            look.font.as_deref(),
            Some("Georgia"),
            "left as it was given"
        );
        assert_eq!(look.image, Some("sky.jpg".into()));
        let plain = LookChange {
            no_image: true,
            ..LookChange::default()
        };
        plain.apply(&mut look);
        assert_eq!(look.image, None);
        assert!(LookChange::default().is_empty());
        assert_eq!(serde_json::to_string(&LookChange::default()).unwrap(), "{}");
    }

    #[test]
    fn a_band_colour_is_set_and_given_back_to_the_theme() {
        let mut look = Look::default();
        let navy: LookChange = serde_json::from_str(r##"{"band": "#16306b"}"##).unwrap();
        navy.apply(&mut look);
        assert_eq!(look.band, Some(Rgb([0x16, 0x30, 0x6b])));
        assert!(
            serde_json::to_string(&look)
                .unwrap()
                .contains(r##""band":"#16306b""##)
        );
        let theme: LookChange = serde_json::from_str(r#"{"theme_band": true}"#).unwrap();
        theme.apply(&mut look);
        assert_eq!(look.band, None, "the theme's colour again");
    }
}
