use lantern_resource::Resource;
use serde::{Deserialize, Serialize};

/// How what is shown is laid out with a second thing, a picture or a
/// text: a verse and a quote side by side, a verse over a video. What is
/// shown may be a video; the second never is. A plan's step says it, and
/// the [`Scene`](crate::Scene) the step puts on stage carries it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// What is shown fills the stage: as ever.
    #[default]
    One,
    /// What is shown on the left half, this on the right.
    Beside(Resource),
    /// What is shown fills the stage, this in a band across its foot.
    LowerThird(Resource),
}

impl Layout {
    /// What is shown alone, as ever.
    pub fn is_one(&self) -> bool {
        *self == Layout::One
    }

    /// The second thing, laid out with what is shown.
    pub fn second(&self) -> Option<&Resource> {
        match self {
            Layout::One => None,
            Layout::Beside(second) | Layout::LowerThird(second) => Some(second),
        }
    }
}

/// How a text's own words are set. The text carries it, under
/// [`META`](Self::META).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextLayout {
    /// Centred, every line the same size.
    #[default]
    Centered,
    /// The first line a title, the rest smaller under it.
    TitleSubtitle,
    /// A card in the lower left, its first line a title.
    LowerThird,
    /// Set left beside an accent bar, its first line a title.
    Split,
}

impl TextLayout {
    /// The meta key a text resource keeps its layout under.
    pub const META: &'static str = "layout";

    /// How `resource`'s text is laid out; centred unless it says.
    pub fn of(resource: &Resource) -> TextLayout {
        match resource.meta.get(Self::META).map(String::as_str) {
            Some("title_subtitle") => TextLayout::TitleSubtitle,
            Some("lower_third") => TextLayout::LowerThird,
            Some("split") => TextLayout::Split,
            _ => TextLayout::Centered,
        }
    }

    /// Its name, as [`META`](Self::META) keeps it.
    pub fn name(self) -> &'static str {
        match self {
            TextLayout::Centered => "centered",
            TextLayout::TitleSubtitle => "title_subtitle",
            TextLayout::LowerThird => "lower_third",
            TextLayout::Split => "split",
        }
    }
}
