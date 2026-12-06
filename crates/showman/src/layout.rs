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
