use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{IdError, InvalidResourceId};

/// Identifies a [`Source`](crate::Source), e.g. `local`, `youtube`, `bible-rvr1960`.
///
/// Only lowercase ASCII letters, digits, `-` and `_` are allowed. In
/// particular it never contains `:`, so it can safely prefix a [`ResourceId`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SourceId(String);

impl SourceId {
    /// Validates and wraps a source id.
    pub fn new(id: impl Into<String>) -> Result<Self, IdError> {
        let id = id.into();
        let valid = !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
        if valid {
            Ok(Self(id))
        } else {
            Err(IdError(id))
        }
    }

    /// The id as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SourceId {
    type Error = IdError;
    fn try_from(value: String) -> Result<Self, IdError> {
        Self::new(value)
    }
}

impl From<SourceId> for String {
    fn from(id: SourceId) -> String {
        id.0
    }
}

impl fmt::Display for SourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Globally unique id of a [`Resource`](crate::Resource): `"<source>:<key>"`.
///
/// The key is whatever the source uses to tell its items apart (a file path,
/// a video id, a verse reference...). Ids are stable: the same item scanned
/// twice must get the same id, which is what lets the index replace it.
///
/// A key is never empty and has no control characters, so an id is on one
/// line: [`validate`](Self::validate) checks it. Reading a saved id refuses
/// an empty key but keeps one of several lines: a text's id was once its
/// words, and refusing it would refuse the whole plan it is in.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ResourceId(String);

impl ResourceId {
    /// Builds the id of `key` within `source`, unchecked: for a key the
    /// caller made itself. One from outside goes through
    /// [`try_new`](Self::try_new).
    pub fn new(source: &SourceId, key: &str) -> Self {
        Self(format!("{source}:{key}"))
    }

    /// Builds the id of `key` within `source`, if it makes a valid one.
    pub fn try_new(source: &SourceId, key: &str) -> Result<Self, InvalidResourceId> {
        let id = Self::new(source, key);
        id.validate()?;
        Ok(id)
    }

    /// Builds the id of the file at `path` within `source`. A file's name
    /// can hold a line break or another control character: each is written
    /// as an escape (`\u{a}`), so the file still gets a valid id.
    pub fn for_file(source: &SourceId, path: &Path) -> Self {
        let mut key = String::new();
        for c in path.to_string_lossy().chars() {
            if c.is_control() {
                key.extend(c.escape_unicode());
            } else {
                key.push(c);
            }
        }
        Self::new(source, &key)
    }

    /// Whether the id follows the rules for one: a key, and no control
    /// characters. Its source is always valid.
    pub fn validate(&self) -> Result<(), InvalidResourceId> {
        if self.key().is_empty() {
            Err(InvalidResourceId::EmptyKey(self.0.clone()))
        } else if self.0.contains(char::is_control) {
            Err(InvalidResourceId::ControlCharacter(self.0.clone()))
        } else {
            Ok(())
        }
    }

    /// The id of a part of this item, such as one page of it: this id
    /// with `#part` after it.
    pub fn part(&self, part: &str) -> Self {
        Self(format!("{}#{part}", self.0))
    }

    /// The source part of the id.
    pub fn source(&self) -> &str {
        self.split().0
    }

    /// The source-specific part of the id.
    pub fn key(&self) -> &str {
        self.split().1
    }

    /// Whether this resource was produced by `source`.
    pub fn belongs_to(&self, source: &SourceId) -> bool {
        self.source() == source.as_str()
    }

    /// The full id as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn split(&self) -> (&str, &str) {
        // Guaranteed by construction (`new` and `try_from`).
        self.0.split_once(':').unwrap_or((&self.0, ""))
    }
}

impl TryFrom<String> for ResourceId {
    type Error = IdError;
    fn try_from(value: String) -> Result<Self, IdError> {
        match value.split_once(':') {
            Some((source, key)) if SourceId::new(source).is_ok() && !key.is_empty() => {
                Ok(Self(value))
            }
            _ => Err(IdError(value)),
        }
    }
}

impl From<ResourceId> for String {
    fn from(id: ResourceId) -> String {
        id.0
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_ids_are_validated() {
        assert!(SourceId::new("local").is_ok());
        assert!(SourceId::new("bible-rvr_1960").is_ok());
        assert!(SourceId::new("").is_err());
        assert!(SourceId::new("Local").is_err());
        assert!(SourceId::new("a:b").is_err());
    }

    #[test]
    fn resource_id_splits_on_first_colon() {
        let source = SourceId::new("link").unwrap();
        let id = ResourceId::new(&source, "https://example.com/a:b");
        assert_eq!(id.source(), "link");
        assert_eq!(id.key(), "https://example.com/a:b");
        assert!(id.belongs_to(&source));
    }

    #[test]
    fn resource_ids_are_checked_when_made_and_when_read() {
        // The id, whether `validate` passes it, whether a saved one is read.
        for (id, valid, read) in [
            ("local:/Música/a b:c.mp3", true, true),
            ("no-colon", false, false),
            (":x", false, false),
            ("Bad Source:x", false, false),
            ("local:", false, false),
            // What a text's id was in plans saved before: still read.
            ("text:Hola\n\nAdiós", false, true),
            ("text:a\rb", false, true),
            ("text:a\tb", false, true),
            ("text:a\0b", false, true),
            ("text:a\u{7f}b", false, true),
        ] {
            let json = serde_json::to_string(id).unwrap();
            let saved = serde_json::from_str::<ResourceId>(&json);
            assert_eq!(saved.is_ok(), read, "{id:?} read");
            if let Ok(saved) = saved {
                assert_eq!(saved.validate().is_ok(), valid, "{id:?} validated");
            }
            if let Some((source, key)) = id.split_once(':')
                && let Ok(source) = SourceId::new(source)
            {
                let made = ResourceId::try_new(&source, key);
                assert_eq!(made.is_ok(), valid, "{id:?} made");
            }
        }
    }
}
