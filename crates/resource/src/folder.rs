use std::fmt;

use serde::{Deserialize, Serialize};

/// Where a resource sits in a folder tree: the library folder it was found
/// in, and the sub-folders between that folder and the resource.
///
/// The root is the folder's *label* (what the operator calls it, `Music`),
/// not its path on disk, so a plan saved on one computer still names the
/// same folder on another. Two folders with the same label are the same
/// folder to anything that groups by [`FolderPath`].
///
/// `Music / Hymns / Kids` is `root: "Music"`, `path: ["Hymns", "Kids"]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FolderPath {
    /// The label of the library folder the resource was found in.
    pub root: String,
    /// The sub-folders between the root and the resource, outermost first.
    /// Empty for a resource right in the root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<String>,
}

impl FolderPath {
    /// The library folder labeled `root` itself.
    pub fn new(root: impl Into<String>) -> Self {
        Self {
            root: root.into(),
            path: Vec::new(),
        }
    }

    /// The sub-folder `name` of this folder.
    pub fn child(mut self, name: impl Into<String>) -> Self {
        self.path.push(name.into());
        self
    }

    /// The folder `names` below this one, outermost first.
    pub fn join<S: Into<String>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
        self.path.extend(names.into_iter().map(Into::into));
        self
    }

    /// Whether this is a library folder itself rather than one of its
    /// sub-folders.
    pub fn is_root(&self) -> bool {
        self.path.is_empty()
    }

    /// How deep below the library folder this is: 0 for the root.
    pub fn depth(&self) -> usize {
        self.path.len()
    }

    /// The last name of the path: the sub-folder's own name, or the root's
    /// label for a library folder.
    pub fn name(&self) -> &str {
        self.path.last().unwrap_or(&self.root)
    }

    /// The folder this one is in, or `None` for a library folder.
    pub fn parent(&self) -> Option<FolderPath> {
        let (_, outer) = self.path.split_last()?;
        Some(FolderPath {
            root: self.root.clone(),
            path: outer.to_vec(),
        })
    }

    /// This folder and every folder it is in, the library folder first and
    /// this one last.
    pub fn ancestors(&self) -> impl Iterator<Item = FolderPath> + '_ {
        (0..=self.path.len()).map(|n| FolderPath {
            root: self.root.clone(),
            path: self.path[..n].to_vec(),
        })
    }

    /// Every name on the path, the root's label first.
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.root.as_str()).chain(self.path.iter().map(String::as_str))
    }

    /// Whether `other` is this folder or somewhere below it.
    pub fn contains(&self, other: &FolderPath) -> bool {
        self.root == other.root && other.path.starts_with(&self.path)
    }

    /// The sub-folders only, joined by `/`: `Hymns/Kids`. Empty for a
    /// library folder.
    pub fn within(&self) -> String {
        self.path.join("/")
    }
}

/// The names joined by ` / `, the way the dashboard shows a folder:
/// `Music / Hymns / Kids`.
impl fmt::Display for FolderPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, segment) in self.segments().enumerate() {
            if i > 0 {
                f.write_str(" / ")?;
            }
            f.write_str(segment)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kids() -> FolderPath {
        FolderPath::new("Music").join(["Hymns", "Kids"])
    }

    #[test]
    fn a_path_knows_its_parts() {
        let kids = kids();
        assert_eq!(kids.root, "Music");
        assert_eq!(kids.path, ["Hymns", "Kids"]);
        assert_eq!(kids.depth(), 2);
        assert!(!kids.is_root());
        assert_eq!(kids.name(), "Kids");
        assert_eq!(kids.within(), "Hymns/Kids");
        assert_eq!(kids.to_string(), "Music / Hymns / Kids");
        assert_eq!(
            kids.segments().collect::<Vec<_>>(),
            ["Music", "Hymns", "Kids"]
        );

        let music = FolderPath::new("Music");
        assert!(music.is_root());
        assert_eq!(music.name(), "Music");
        assert_eq!(music.within(), "");
        assert_eq!(music.parent(), None);
    }

    #[test]
    fn parents_and_ancestors_walk_up_to_the_root() {
        let kids = kids();
        assert_eq!(kids.parent(), Some(FolderPath::new("Music").child("Hymns")));
        assert_eq!(
            kids.ancestors().map(|a| a.to_string()).collect::<Vec<_>>(),
            ["Music", "Music / Hymns", "Music / Hymns / Kids"]
        );
    }

    #[test]
    fn a_folder_contains_itself_and_what_is_below_it() {
        let music = FolderPath::new("Music");
        let hymns = FolderPath::new("Music").child("Hymns");
        let kids = kids();
        assert!(music.contains(&music));
        assert!(music.contains(&kids));
        assert!(hymns.contains(&kids));
        assert!(!kids.contains(&hymns), "a sub-folder holds no parent");
        assert!(!FolderPath::new("Videos").contains(&kids));
        assert!(
            !FolderPath::new("Music").child("Hymn").contains(&kids),
            "names match whole, not as a prefix"
        );
    }

    #[test]
    fn a_root_serializes_without_an_empty_path() {
        let json = serde_json::to_string(&FolderPath::new("Music")).unwrap();
        assert_eq!(json, r#"{"root":"Music"}"#);
        let back: FolderPath = serde_json::from_str(&json).unwrap();
        assert_eq!(back, FolderPath::new("Music"));

        let json = serde_json::to_string(&kids()).unwrap();
        assert_eq!(json, r#"{"root":"Music","path":["Hymns","Kids"]}"#);
        assert_eq!(serde_json::from_str::<FolderPath>(&json).unwrap(), kids());
    }
}
