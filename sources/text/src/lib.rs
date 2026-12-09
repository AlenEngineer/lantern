//! Text typed to be shown: `!x Bienvenidos` puts "Bienvenidos" on stage.
//!
//! What's typed after the bang is the text. ` | ` starts a new line and
//! ` || ` a new slide, since the search box has one line. It answers only
//! behind its bang: anywhere else, typing is a search.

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

    /// The text written in a box of several lines, as something to show:
    /// each line trimmed, a blank line before a new slide. A bar is only
    /// a bar here. `None` when nothing is written.
    pub fn written(&self, text: &str) -> Option<Resource> {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let slides: Vec<String> = lines
            .split(|line| line.is_empty())
            .filter(|slide| !slide.is_empty())
            .map(|slide| slide.join("\n"))
            .collect();
        self.resource(slides.join("\n\n"))
    }

    /// `body` as something to show, its slides set apart by a blank line.
    fn resource(&self, body: String) -> Option<Resource> {
        if body.is_empty() {
            return None;
        }
        // Name the resource by its first slide on one line so multi-slide
        // titles stay distinct from subsequent slides.
        let first = body.split("\n\n").next().unwrap_or_default();
        let title = first.split_whitespace().collect::<Vec<_>>().join(" ");
        let slides = body.split("\n\n").count();
        let about = match slides {
            1 => "your text".to_string(),
            n => format!("your text · {n} slides"),
        };
        Some(
            Resource::new(
                ResourceId::new(&self.id, &body),
                title,
                Kind::Text,
                Location::Inline(body),
            )
            .with_subtitle(about),
        )
    }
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
        Ok(self.resource(body(&query.text)).into_iter().collect())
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
        assert_eq!(written, source.search(&typed).unwrap()[0]);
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
}
