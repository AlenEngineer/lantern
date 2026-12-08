use serde::{Deserialize, Serialize};

use crate::{FolderPath, Kind, Resource, SourceId};

/// How many results a query returns unless told otherwise.
pub const DEFAULT_LIMIT: usize = 50;

/// A search request, as typed by the operator plus optional filters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Query {
    /// Free text. May be empty, which means "browse everything that passes the filters".
    pub text: String,
    /// Only return these kinds. Empty means any kind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<Kind>,
    /// Only ask these sources. Empty means every source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceId>,
    /// Only return resources in these folders or their sub-folders. Empty
    /// means anywhere, including resources that aren't in a folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<FolderPath>,
    /// Maximum number of results per origin (the index, or each live source).
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    DEFAULT_LIMIT
}

impl Query {
    /// A query for `text` with no filters.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kinds: Vec::new(),
            sources: Vec::new(),
            folders: Vec::new(),
            limit: DEFAULT_LIMIT,
        }
    }

    /// Adds a kind to the kind filter.
    pub fn with_kind(mut self, kind: Kind) -> Self {
        self.kinds.push(kind);
        self
    }

    /// Adds a source to the source filter.
    pub fn with_source(mut self, source: SourceId) -> Self {
        self.sources.push(source);
        self
    }

    /// Adds a folder to the folder filter: the query then only finds
    /// resources in it, or in one of its sub-folders.
    pub fn with_folder(mut self, folder: FolderPath) -> Self {
        self.folders.push(folder);
        self
    }

    /// Sets the result limit.
    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    /// Whether `source` should be asked at all.
    pub fn wants_source(&self, source: &SourceId) -> bool {
        self.sources.is_empty() || self.sources.contains(source)
    }

    /// Whether `resource` passes the kind, source and folder filters (the
    /// text is not checked).
    pub fn accepts(&self, resource: &Resource) -> bool {
        let kind_ok = self.kinds.is_empty() || self.kinds.contains(&resource.kind);
        let source_ok =
            self.sources.is_empty() || self.sources.iter().any(|s| resource.id.belongs_to(s));
        let folder_ok = self.folders.is_empty() || self.folders.iter().any(|f| resource.is_in(f));
        kind_ok && source_ok && folder_ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Location, ResourceId};

    fn song(path: &str, folder: Option<FolderPath>) -> Resource {
        let source = SourceId::new("local").unwrap();
        let song = Resource::new(
            ResourceId::new(&source, path),
            path,
            Kind::Audio,
            Location::File(path.into()),
        );
        match folder {
            Some(folder) => song.with_folder(folder),
            None => song,
        }
    }

    #[test]
    fn a_folder_filter_takes_the_folder_and_what_is_below_it() {
        let music = FolderPath::new("Music");
        let hymns = music.clone().child("Hymns");
        let intro = song("/intro.mp3", Some(music.clone()));
        let hymn = song("/hymns/a.mp3", Some(hymns.clone()));
        let loose = song("/loose.mp3", None);
        let video = song("/v.mp3", Some(FolderPath::new("Videos")));

        let anywhere = Query::new("");
        assert!(
            [&intro, &hymn, &loose, &video]
                .iter()
                .all(|r| anywhere.accepts(r))
        );

        let in_music = Query::new("").with_folder(music.clone());
        assert!(in_music.accepts(&intro));
        assert!(in_music.accepts(&hymn));
        assert!(!in_music.accepts(&loose), "no folder is in no folder");
        assert!(!in_music.accepts(&video));

        let in_hymns = Query::new("").with_folder(hymns);
        assert!(!in_hymns.accepts(&intro));
        assert!(in_hymns.accepts(&hymn));

        let either = Query::new("")
            .with_folder(FolderPath::new("Videos"))
            .with_folder(FolderPath::new("Music").child("Hymns"));
        assert!(either.accepts(&video) && either.accepts(&hymn));
        assert!(!either.accepts(&intro));

        let and_kind = Query::new("").with_folder(music).with_kind(Kind::Video);
        assert!(!and_kind.accepts(&intro), "every filter must pass");
    }

    #[test]
    fn a_query_without_folders_reads_and_writes_as_before() {
        let query: Query = serde_json::from_str(r#"{"text":"x"}"#).unwrap();
        assert!(query.folders.is_empty());
        let json = serde_json::to_string(&Query::new("x")).unwrap();
        assert!(!json.contains("folders"), "{json}");

        let scoped = Query::new("x").with_folder(FolderPath::new("Music").child("Hymns"));
        let json = serde_json::to_string(&scoped).unwrap();
        assert_eq!(serde_json::from_str::<Query>(&json).unwrap(), scoped);
    }
}
