//! Which text fits on one slide. The slide count that Next, the phone and
//! Show's monitors go by, and the words of each slide, come from
//! [`text_slides`]. Plan mode's monitor alone counts for itself.
//!
//! The stage is a web page, so nothing here can measure with its fonts.
//! Widths are estimated from a table instead: over the real ones for ordinary
//! lines, so a slide may be split a line or so early, but no table holds for
//! every font and text. The page has the last word: a slide that still
//! doesn't fit at the smallest size it sets smaller, down to half. The boxes
//! are those `ui/src/stage/TextStage.svelte` sets text in; the two change
//! together.

use lantern_resource::Resource;

use crate::layout::{Layout, TextLayout};
use crate::look::Look;
use crate::scene::fit_stanzas;

/// The width, in lines, of the 1080-line stage sizes are given for. A stage
/// of another shape sets a full slide smaller.
const STAGE_WIDTH: f32 = 1920.0;
/// A line's height in ems: the stage's 1.18, and a little to spare.
const LINE: f32 = 1.2;
/// A space's width in ems.
const SPACE: f32 = 0.29;
/// The stage's own typeface: `--ui` in `ui/src/lib/theme.css`.
const OWN_FONT: &str = "Inter";
/// How much wider than it another font may be. The widest are monospaced:
/// 1.24 times Inter's width for prose, measured in the page.
const OTHER_FONT: f32 = 1.25;

/// The slides of `resource`'s inline text laid out as `layout` says, each
/// fitting the stage at `look`'s smallest size: one list for each stanza.
/// `None` for anything but inline text.
pub fn text_slides(resource: &Resource, layout: &Layout, look: &Look) -> Option<Vec<Vec<String>>> {
    let body = resource.location.as_text()?;
    let text_box = TextBox::new(TextLayout::of(resource), layout, look);
    Some(fit_stanzas(body, |slide, first| {
        text_box.fits(slide, first)
    }))
}

/// What text is set in, measured in ems of its title.
struct TextBox {
    width: f32,
    height: f32,
    /// The size of the lines that aren't the title, and the gap under it.
    rest: f32,
    gap: f32,
}

impl TextBox {
    fn new(text: TextLayout, layout: &Layout, look: &Look) -> Self {
        let (min, max) = look.sizes();
        let (min, max) = (f32::from(min), f32::from(max));
        // The share of the stage, the padding in ems, then `rest` and `gap`.
        let (size, share, padding, rest, gap) = match text {
            TextLayout::Centered => (min, (0.88, 0.86), (0.0, 0.0), 1.0, 0.0),
            TextLayout::TitleSubtitle => (min, (0.88, 0.86), (0.0, 0.0), 0.62, 0.32),
            TextLayout::LowerThird => (min.min(max * 0.6), (0.72, 0.34), (1.6, 1.06), 0.7, 0.22),
            TextLayout::Split => (min, (0.72, 0.86), (0.61, 0.0), 0.62, 0.32),
        };
        let stage = match layout {
            Layout::Beside(_) => STAGE_WIDTH / 2.0,
            Layout::One | Layout::LowerThird(_) => STAGE_WIDTH,
        };
        // Of a list, the first is the one drawn.
        let font = look.font.as_deref().and_then(|list| list.split(',').next());
        let font = font.map_or("", |name| name.trim().trim_matches(['"', '\'']));
        let own = font.is_empty() || font.eq_ignore_ascii_case(OWN_FONT);
        let wider = if own { 1.0 } else { OTHER_FONT };
        TextBox {
            width: ((stage * share.0 / size - padding.0) / wider).max(1.0),
            height: Look::STAGE_HEIGHT * share.1 / size - padding.1,
            rest,
            gap,
        }
    }

    /// Whether `text` fits, its first line the title if it is the `first`
    /// slide of its stanza. The page draws one that starts with no more than a
    /// part of a line untitled ([`Scene::titled`](crate::Scene::titled)),
    /// which only takes less room. A single line always fits: cutting it
    /// shorter makes it no lower.
    fn fits(&self, text: &str, first: bool) -> bool {
        let (title, rest) = if first {
            text.split_once('\n').unwrap_or((text, ""))
        } else {
            ("", text)
        };
        let (title, rest) = (
            lines(title, self.width),
            lines(rest, self.width / self.rest),
        );
        let gap = if title > 0 && rest > 0 { self.gap } else { 0.0 };
        title + rest == 1 || (title as f32 + rest as f32 * self.rest) * LINE + gap <= self.height
    }
}

/// How many lines `text` wraps to in a box `width` ems wide. A word wider
/// than the box counts for the lines it would fill.
fn lines(text: &str, width: f32) -> usize {
    let wrapped = |line: &str| -> usize {
        let (mut count, mut at) = (1, 0.0_f32);
        for word in line.split_whitespace() {
            let word: f32 = word.chars().map(advance).sum();
            let after = if at > 0.0 { at + SPACE + word } else { word };
            at = after;
            if after > width && word <= width {
                count += 1;
                at = word;
            }
            while at > width {
                count += 1;
                at -= width;
            }
        }
        count
    };
    text.lines().map(wrapped).sum()
}

/// About how wide `c` is, in ems: over Inter's own widths by some 5% on a
/// line of Spanish or English.
fn advance(c: char) -> f32 {
    match c {
        'i' | 'l' | 'j' | 'I' | 'í' | 'ì' | 'î' | 'ï' | '.' | ',' | ':' | ';' | '\'' | '’'
        | '‘' | '!' | '¡' | '|' => 0.32,
        'f' | 'r' | 't' | '(' | ')' | '[' | ']' | '-' | '/' | '"' | '“' | '”' => 0.43,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '—' | '…' => 0.95,
        '\u{1100}'.. => 1.05,
        _ if c.is_uppercase() => 0.77,
        _ => 0.63,
    }
}
