//! Lantern's own sources: the bang each answers, its picture and name,
//! and what the phone does with it. One list, so the strip, the library,
//! the phone and the bangs a folder can't take can't disagree.

use lantern_remote::SourceKind;

use crate::ui::look::Icon;

/// One of Lantern's own sources.
pub(crate) struct OwnSource {
    /// The bang that answers it, without its `!`.
    pub bang: &'static str,
    pub icon: Icon,
    pub label: &'static str,
    /// The id the searcher registers it under, for a source that has to
    /// be set up (a key, a connection) to answer. `None` for one that is
    /// always there, or that something else decides.
    pub engine_id: Option<&'static str>,
    /// Whether this is the folders' group, which the library draws with
    /// its own rows and the phone with a tile for each folder.
    pub is_folder_group: bool,
    /// The phone's tile: the picker it opens, and the words under its
    /// name. `None` for a source with no tile of its own.
    pub phone: Option<(SourceKind, &'static str)>,
}

/// The bang of the source that shows what is typed after it: its box is
/// written in, where every other source's is a search.
pub(crate) const TEXT_BANG: &str = "x";

/// Lantern's own sources, in the order the strip and the library show
/// them. A folder's own bang comes after them, shown as it's typed.
pub(crate) const OWN_SOURCES: [OwnSource; 6] = [
    OwnSource {
        bang: "b",
        icon: Icon::Book,
        label: "Bible",
        engine_id: None,
        is_folder_group: false,
        phone: Some((SourceKind::Bible, "by book")),
    },
    OwnSource {
        bang: "yt",
        icon: Icon::Play,
        label: "YouTube",
        engine_id: Some("youtube"),
        is_folder_group: false,
        phone: Some((SourceKind::Youtube, "search videos")),
    },
    OwnSource {
        bang: "f",
        icon: Icon::Folder,
        label: "Folders",
        engine_id: None,
        is_folder_group: true,
        phone: None,
    },
    OwnSource {
        bang: "gi",
        // From the web, never this computer's pictures: those are in the
        // folders.
        icon: Icon::Web,
        label: "Web images",
        engine_id: Some("images"),
        is_folder_group: false,
        phone: Some((SourceKind::Images, "search the web")),
    },
    OwnSource {
        bang: TEXT_BANG,
        icon: Icon::Pencil,
        label: "Text",
        engine_id: Some("text"),
        is_folder_group: false,
        phone: Some((SourceKind::Text, "type a slide")),
    },
    OwnSource {
        bang: "t",
        icon: Icon::Clock,
        label: "Time",
        engine_id: Some("clock"),
        is_folder_group: false,
        phone: Some((SourceKind::Time, "clock, countdowns")),
    },
];

/// Whether Lantern's own search answers `bang`, so a folder can't have it.
pub(crate) fn is_taken(bang: &str) -> bool {
    OWN_SOURCES.iter().any(|own| own.bang == bang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bang_is_taken_by_exactly_the_own_sources() {
        for own in &OWN_SOURCES {
            assert!(is_taken(own.bang), "!{}", own.bang);
        }
        assert!(!is_taken("h") && !is_taken("") && !is_taken("B"));
    }

    #[test]
    fn the_folders_are_the_one_group_and_the_one_without_a_tile() {
        let groups: Vec<_> = OWN_SOURCES
            .iter()
            .filter(|own| own.is_folder_group)
            .collect();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].bang, "f");
        assert!(groups[0].phone.is_none());
        assert_eq!(
            OWN_SOURCES.iter().filter(|own| own.phone.is_some()).count(),
            5
        );
    }
}
