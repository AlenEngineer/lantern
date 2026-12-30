//! Text typed to be shown: `!x Bienvenidos` puts "Bienvenidos" on stage.
//!
//! What's typed after the bang is the text. ` | ` starts a new line and
//! ` || ` a new slide, since the search box has one line. It answers only
//! behind its bang: anywhere else, typing is a search.
//!
//! A text's id doesn't say its words, so fixing a typo leaves it the same
//! thing to whatever is kept by its id, and an id is short and
//! on one line. Text written in a box ([`TextSource::written`]) is given
//! a new id each time, made of when it was written; its words changed in
//! place keep it ([`TextSource::edited`]). Text typed after the bang,
//! or sent from a phone to show at once ([`TextSource::passing`]), is
//! named by a hash of its words: the same words typed again are the same
//! thing, so a search typed one letter at a time, or asked again, gives
//! the same result. Plans saved when a text's id was its words
//! still read: those ids are kept, only no longer made.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use lantern_resource::{
    Capabilities, Kind, Location, Query, Resource, ResourceId, Source, SourceError, SourceId,
};

/// The source of typed text. Its bang is `x`.
pub struct TextSource {
    id: SourceId,
}

impl TextSource {
    /// A text source with this id.
    pub fn new(id: SourceId) -> Self {
        Self { id }
    }

    /// The text written in a box of several lines, as something to show,
    /// shaped as [`written_body`] shapes it: a new text, with an id of its
    /// own. `None` when nothing is written.
    pub fn written(&self, text: &str) -> Option<Resource> {
        let body = written_body(text)?;
        Some(self.resource(ResourceId::new(&self.id, &written_key()), body))
    }

    /// [`written`](Self::written), for text shown now and not kept to be
    /// edited (what a phone sends): named by a hash of its words, as text
    /// typed after the bang is, so the same words sent again are the same
    /// thing.
    pub fn passing(&self, text: &str) -> Option<Resource> {
        let body = written_body(text)?;
        Some(self.resource(ResourceId::new(&self.id, &typed_key(&body)), body))
    }

    /// `was`, a text step's text, with its words changed to `text`. `None`
    /// when nothing is written.
    ///
    /// The operator's own text keeps its id (one that was a text's words,
    /// from a plan saved before, too). Text named by a hash of its words
    /// ([`passing`](Self::passing), or typed after the bang) keeps it only
    /// while they are the same: with other words it is a new text. A
    /// verse's or a song's words are the operator's text now, a new one
    /// even with the same words.
    pub fn edited(&self, was: &Resource, text: &str) -> Option<Resource> {
        let body = written_body(text)?;
        // Named by its words, it keeps the name while they are the same.
        let same = was.location.as_text() == Some(body.as_str());
        let own = was.id.belongs_to(&self.id) && (same || !is_typed_key(was.id.key()));
        let id = if own {
            was.id.clone()
        } else {
            ResourceId::new(&self.id, &written_key())
        };
        Some(self.resource(id, body))
    }

    /// `body`, not empty, as something to show, its slides set apart by a
    /// blank line.
    fn resource(&self, id: ResourceId, body: String) -> Resource {
        // Name the resource by its first slide on one line so multi-slide
        // titles stay distinct from subsequent slides.
        let first = body.split("\n\n").next().unwrap_or_default();
        let title = first.split_whitespace().collect::<Vec<_>>().join(" ");
        let slides = body.split("\n\n").count();
        let about = match slides {
            1 => "your text".to_string(),
            n => format!("your text · {n} slides"),
        };
        Resource::new(id, title, Kind::Text, Location::Inline(body)).with_subtitle(about)
    }
}

/// What text written in a box of several lines shows: each line trimmed,
/// a blank line before a new slide. A bar is only a bar here. `None` when
/// nothing is written.
pub fn written_body(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let slides: Vec<String> = lines
        .split(|line| line.is_empty())
        .filter(|slide| !slide.is_empty())
        .map(|slide| slide.join("\n"))
        .collect();
    let body = slides.join("\n\n");
    (!body.is_empty()).then_some(body)
}

/// The key of a text written now: when, and how many were written before
/// it since Lantern started, so no two are the same.
fn written_key() -> String {
    static WRITTEN: AtomicU64 = AtomicU64::new(0);
    let before = WRITTEN.fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_micros());
    format!("w{now:x}-{before:x}")
}

/// The key of a text typed after the bang: a hash of its words (64-bit
/// FNV-1a, the same on every machine and every build).
fn typed_key(body: &str) -> String {
    let hash = body.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("t{hash:016x}")
}

/// Whether `key` is one [`typed_key`] made.
fn is_typed_key(key: &str) -> bool {
    key.strip_prefix('t')
        .is_some_and(|hash| hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// What `typed` shows: its lines and slides, trimmed. Slides are set
/// apart by a blank line, as every text resource has them.
pub fn body(typed: &str) -> String {
    let slides: Vec<String> = typed
        .split("||")
        .map(|slide| {
            let lines: Vec<&str> = slide
                .split('|')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            lines.join("\n")
        })
        .filter(|slide| !slide.is_empty())
        .collect();
    slides.join("\n\n")
}

impl Source for TextSource {
    fn id(&self) -> &SourceId {
        &self.id
    }

    fn name(&self) -> &str {
        "Text"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::LIVE
    }

    fn bangs(&self) -> Vec<&str> {
        vec!["x"]
    }

    fn search(&self, query: &Query) -> Result<Vec<Resource>, SourceError> {
        if !query.sources.contains(&self.id) {
            return Ok(Vec::new());
        }
        let body = body(&query.text);
        if body.is_empty() {
            return Ok(Vec::new());
        }
        let id = ResourceId::new(&self.id, &typed_key(&body));
        Ok(vec![self.resource(id, body)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_after_the_bang_is_the_text() {
        let source = TextSource::new(SourceId::new("text").unwrap());
        let ask = |text: &str| {
            let query = Query::new(text).with_source(source.id().clone());
            source.search(&query).unwrap()
        };
        let found = ask("  Bienvenidos a la iglesia ");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Bienvenidos a la iglesia");
        assert_eq!(
            found[0].location.as_text(),
            Some("Bienvenidos a la iglesia")
        );
        assert_eq!(found[0].kind, Kind::Text);
        // A bar is a new line, two a new slide.
        let two = ask("Feliz sábado | a todos || Dios les bendiga");
        assert_eq!(
            two[0].location.as_text(),
            Some("Feliz sábado\na todos\n\nDios les bendiga")
        );
        // It is named by its first slide: the others don't run into it.
        assert_eq!(two[0].title, "Feliz sábado a todos");
        assert_eq!(two[0].subtitle.as_deref(), Some("your text · 2 slides"));
        // The same text is the same thing; nothing typed is nothing.
        assert_eq!(ask("Bienvenidos a la iglesia")[0].id, found[0].id);
        assert!(ask("  ").is_empty());
        assert!(ask(" | || ").is_empty());
        // Without the bang, typing is a search, not a text.
        assert!(
            source
                .search(&Query::new("Bienvenidos"))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn what_is_written_on_several_lines_is_the_same_text() {
        let source = TextSource::new(SourceId::new("text").unwrap());
        let typed = Query::new("Feliz sábado | a todos || Dios les bendiga")
            .with_source(source.id().clone());
        let written = source
            .written("  Feliz sábado \r\na todos\n \n\n\nDios les bendiga\n")
            .unwrap();
        let typed = &source.search(&typed).unwrap()[0];
        assert_eq!(written.location, typed.location);
        assert_eq!(written.title, typed.title);
        assert_eq!(written.subtitle, typed.subtitle);
        // A bar is what was written, not a new line.
        let bars = source.written("3 | 4 || 5").unwrap();
        assert_eq!(bars.location.as_text(), Some("3 | 4 || 5"));
        assert_eq!(bars.subtitle.as_deref(), Some("your text"));
        let slides = source
            .written("Welcome\nEveryone\n\nAnnouncements")
            .unwrap();
        assert_eq!(slides.title, "Welcome Everyone");
        assert_eq!(slides.subtitle.as_deref(), Some("your text · 2 slides"));
        assert!(source.written(" \n\n ").is_none());
    }

    #[test]
    fn a_text_keeps_its_id_when_its_words_change() {
        let source = TextSource::new(SourceId::new("text").unwrap());
        let words = "Amazing grace\nhow sweet the sound\n\nThat saved\ta wretch";
        let written = source.written(words).unwrap();
        // Short, on one line, and not its words.
        assert!(written.id.belongs_to(source.id()));
        assert!(written.id.as_str().len() < 40, "{}", written.id);
        assert_eq!(written.id.validate(), Ok(()));
        assert!(!written.id.as_str().contains("grace"));
        // Written again, the same words are another text.
        assert_ne!(source.written(words).unwrap().id, written.id);
        // A typo fixed is the same text, with the new words.
        let fixed = source
            .edited(&written, "Amazing grace\nhow sweet the sound")
            .unwrap();
        assert_eq!(fixed.id, written.id);
        assert_eq!(
            fixed.location.as_text(),
            Some("Amazing grace\nhow sweet the sound")
        );
        assert_eq!(fixed.title, "Amazing grace how sweet the sound");
        assert!(source.edited(&written, " \n ").is_none());
        // An id that was a text's words, from a plan saved before, is kept.
        let mut old = written.clone();
        old.id = ResourceId::new(source.id(), "Hola\n\nAdiós");
        assert_eq!(source.edited(&old, "Hola").unwrap().id, old.id);
    }

    #[test]
    fn words_named_by_their_hash_or_from_elsewhere_edited_are_a_new_text() {
        let source = TextSource::new(SourceId::new("text").unwrap());
        // Typed after the bang: named by "Hola", it can't keep that name
        // with other words.
        let query = Query::new("Hola").with_source(source.id().clone());
        let typed = source.search(&query).unwrap().remove(0);
        let edited = source.edited(&typed, "Hola a todos").unwrap();
        assert_ne!(edited.id, typed.id);
        // Saved with the same words, it is still that text.
        assert_eq!(source.edited(&typed, "Hola\n").unwrap().id, typed.id);
        assert!(edited.id.belongs_to(source.id()));
        assert_eq!(source.search(&query).unwrap()[0].id, typed.id);
        // A verse's words changed are not that verse any more.
        let verse = Resource::new(
            ResourceId::new(&SourceId::new("bible-rvr").unwrap(), "John.3.16"),
            "Juan 3:16",
            Kind::Text,
            Location::Inline("Porque de tal manera".into()),
        );
        let edited = source.edited(&verse, "Porque de tal manera amó").unwrap();
        assert!(edited.id.belongs_to(source.id()));
        assert_eq!(edited.location.as_text(), Some("Porque de tal manera amó"));
    }

    #[test]
    fn typed_text_is_named_by_a_hash_of_its_words() {
        let source = TextSource::new(SourceId::new("text").unwrap());
        let ask = |text: &str| {
            let query = Query::new(text).with_source(source.id().clone());
            source.search(&query).unwrap().remove(0)
        };
        let typed = ask("Feliz sábado | a todos || Dios les bendiga");
        assert_eq!(typed.id.key().len(), 17);
        assert_eq!(typed.id.validate(), Ok(()));
        assert_eq!(
            ask(" Feliz sábado|a todos  ||Dios les bendiga ").id,
            typed.id
        );
        assert_ne!(ask("Feliz sábado | a todos").id, typed.id);
        // Sent from a phone, the same words are the same thing too.
        let sent = source
            .passing("Feliz sábado\na todos\n\nDios les bendiga")
            .unwrap();
        assert_eq!(sent, typed);
        // The same on every machine: a hash kept in files must not move.
        assert_eq!(ask("Hola").id.as_str(), "text:t6ab6fcd87fdbf217");
    }
}
