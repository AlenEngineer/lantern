use std::cmp::Ordering;

use lantern_resource::{FolderPath, SourceId};

use crate::normalize::{fold, natural};

/// One folder of the index, as [`Index::folders`](crate::Index::folders)
/// lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderSummary {
    /// Which folder.
    pub folder: FolderPath,
    /// How many resources are right in it, not in a sub-folder.
    pub own: usize,
    /// How many resources are in it or any of its sub-folders.
    pub total: usize,
    /// The sources that have resources in it or below it, in order of id.
    /// More than one when sources share a folder label.
    pub sources: Vec<SourceId>,
}

/// The order a person reads a folder tree in: a folder right before its
/// sub-folders, and names compared without regard to case or accents,
/// numbers counted as numbers (`Himno 4` before `Himno 40`).
pub fn folder_order(a: &FolderPath, b: &FolderPath) -> Ordering {
    let mut a_names = a.segments();
    let mut b_names = b.segments();
    loop {
        match (a_names.next(), b_names.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let order = natural(&fold(x), &fold(y)).then_with(|| x.cmp(y));
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_reads_folder_before_sub_folders_and_numbers_as_numbers() {
        let mut folders = [
            FolderPath::new("Videos"),
            FolderPath::new("música").child("Himno 40"),
            FolderPath::new("Música").child("Himno 4"),
            FolderPath::new("Música"),
            FolderPath::new("Música").join(["Himno 4", "Kids"]),
            FolderPath::new("Anuncios"),
        ];
        folders.sort_by(folder_order);
        let shown: Vec<String> = folders.iter().map(ToString::to_string).collect();
        assert_eq!(
            shown,
            [
                "Anuncios",
                "Música",
                "Música / Himno 4",
                "Música / Himno 4 / Kids",
                "música / Himno 40",
                "Videos",
            ]
        );
    }
}
