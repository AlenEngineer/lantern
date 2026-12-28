//! The plans' files: the one door they are opened and written through, so
//! that no save goes over what something else wrote there.

use std::path::{Path, PathBuf};

use lantern_engine::{FileStamp, Plan};

use crate::Saving;

type Reply<T = ()> = Result<T, String>;

/// Where a plan was saved, and what to tell the operator where that isn't
/// the file it was open in.
pub type Saved = (PlanFile, Option<String>);

/// The file of a plan that is open, as Lantern last read or wrote it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanFile {
    path: PathBuf,
    stamp: FileStamp,
}

impl PlanFile {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the plan at `path`.
    pub fn open(path: &Path) -> Reply<(PlanFile, Plan)> {
        let json = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
        let plan = Plan::from_json(&json).map_err(|err| err.to_string())?;
        let file = PlanFile {
            path: path.to_path_buf(),
            stamp: FileStamp::of(json.as_bytes()),
        };
        Ok((file, plan))
    }

    /// Saves `plan` in a new file in `dir`, named after its title.
    pub fn create(saving: &Saving, dir: &Path, plan: &Plan) -> Reply<PlanFile> {
        PlanFile::write(saving, new_plan_file(dir, &slug(&plan.title), 1)?, plan)
    }

    /// Saves `plan` in this file. Where it was changed or removed outside
    /// Lantern since, it is left as it is, and the plan goes in a new file
    /// beside it: neither side's edits are lost.
    pub fn save(&self, saving: &Saving, plan: &Plan) -> Reply<Saved> {
        // One that can't be read can't be told unchanged.
        if FileStamp::read(&self.path).is_ok_and(|now| now == self.stamp) {
            return Ok((PlanFile::write(saving, self.path.clone(), plan)?, None));
        }
        let name = |path: &Path| path.file_name().unwrap_or_default().display().to_string();
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let dir = self.path.parent().unwrap_or(Path::new(""));
        let copy = PlanFile::write(saving, new_plan_file(dir, &stem, 2)?, plan)?;
        let notice = format!(
            "{} was changed or removed outside Lantern: your plan is now saved in {}",
            name(&self.path),
            name(&copy.path)
        );
        Ok((copy, Some(notice)))
    }

    /// Saves `plan` in `file`, as [`save`](Self::save) does, or else in a
    /// new one in `dir`.
    pub fn keep(saving: &Saving, dir: &Path, file: Option<PlanFile>, plan: &Plan) -> Reply<Saved> {
        match file {
            Some(file) => file.save(saving, plan),
            None => Ok((PlanFile::create(saving, dir, plan)?, None)),
        }
    }

    #[allow(clippy::disallowed_methods, reason = "the one door to a plan's file")]
    fn write(_: &Saving, path: PathBuf, plan: &Plan) -> Reply<PlanFile> {
        let stamp = plan.save(&path).map_err(|err| err.to_string())?;
        Ok(PlanFile { path, stamp })
    }
}

/// A file no plan has yet in `dir`: `stem.json`, or numbered `from` on
/// (`stem-2.json`), where 1 is the plain name.
fn new_plan_file(dir: &Path, stem: &str, from: u32) -> Reply<PathBuf> {
    std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    (from..)
        .map(|n| match n {
            1 => dir.join(format!("{stem}.json")),
            n => dir.join(format!("{stem}-{n}.json")),
        })
        .find(|path| !path.exists())
        .ok_or_else(|| format!("no name left for {stem}.json"))
}

fn slug(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        "untitled".into()
    } else {
        slug
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, reason = "something else writes there")]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// A plan's file that isn't on the disk.
    impl From<&str> for PlanFile {
        fn from(path: &str) -> PlanFile {
            PlanFile {
                path: path.into(),
                stamp: FileStamp::MISSING,
            }
        }
    }

    #[test]
    fn a_plan_changed_or_removed_outside_lantern_is_saved_in_a_copy() {
        let dir = std::env::temp_dir().join(format!("lantern-plans-{}", std::process::id()));
        type Outside = fn(&Path);
        // What happens outside, and the files there are after the save: the
        // plan's, then the others'.
        let cases: [(&str, Outside, &[&str]); 5] = [
            ("nothing", |_| {}, &["sunday.json"]),
            (
                "written again the same",
                |file| std::fs::write(file, std::fs::read(file).unwrap()).unwrap(),
                &["sunday.json"],
            ),
            (
                "changed",
                |file| assert!(Plan::new("Theirs").save(file).is_ok()),
                &["sunday-2.json", "sunday.json"],
            ),
            (
                "changed, with a copy there",
                |file| {
                    Plan::new("Theirs").save(file).unwrap();
                    std::fs::copy(file, file.with_file_name("sunday-2.json")).unwrap();
                },
                &["sunday-3.json", "sunday-2.json", "sunday.json"],
            ),
            (
                "removed",
                |file| std::fs::remove_file(file).unwrap(),
                &["sunday-2.json"],
            ),
        ];
        let saving = &Saving::default();
        for (outside, act, files) in cases {
            PlanFile::create(saving, &dir, &Plan::new("Sunday")).unwrap();
            let path = dir.join("sunday.json");
            let (file, mut plan) = PlanFile::open(&path).unwrap();
            act(&path);
            plan.title = "Ours".into();
            let (saved, notice) = file.save(saving, &plan).unwrap();
            assert_eq!(saved.path(), dir.join(files[0]), "{outside}");
            assert_eq!(notice.is_some(), files[0] != "sunday.json", "{outside}");
            // The next save finds the file it left.
            let (again, notice) = saved.save(saving, &plan).unwrap();
            assert_eq!((&again, notice), (&saved, None), "{outside}");

            let there: BTreeSet<_> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            let expected = files.iter().map(|file| file.to_string()).collect();
            assert_eq!(there, expected, "{outside}");
            let title = |file: &str| Plan::load(dir.join(file)).unwrap().title;
            assert_eq!(title(files[0]), "Ours", "{outside}");
            for theirs in &files[1..] {
                assert_eq!(title(theirs), "Theirs", "{outside}");
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
