//! What has been shown, and when: so that filling a section can prefer
//! what is usually used and leave out what was on lately.
//!
//! One line a day for each thing the operator picked and put on the
//! projector, in a service or in Live, kept in `usage` in the data
//! folder: its id and the day, as a JSON object (`{"id":…,"day":…}`), so
//! that no id can break a line, whatever is in it. Looking at something
//! while planning is not using it, and neither is showing a step that a
//! fill put in the plan: only what was chosen by hand says what is
//! usually used. It stays on this machine.
//!
//! Lantern used to keep a line as the id, a tab and the day. A text's id
//! was then its words, so one id could run over several lines. Such a
//! file is still read, its records of several lines put back together,
//! and it is written again the new way.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use lantern_engine::ResourceId;
use serde::{Deserialize, Serialize};

/// The days each thing was used on, oldest first.
pub struct Usage {
    file: PathBuf,
    days: HashMap<String, Vec<NaiveDate>>,
}

/// One line of the file: what was used, and on which day.
#[derive(Serialize, Deserialize)]
struct Line {
    id: String,
    day: String,
}

/// `id` used on `day`, as a line of the file.
fn line(id: &str, day: NaiveDate) -> String {
    let line = Line {
        id: id.to_string(),
        day: day.to_string(),
    };
    // A struct of two strings always serializes.
    serde_json::to_string(&line).unwrap_or_default() + "\n"
}

/// Each record in `text`: what was used, and on which day. And whether
/// any line is not a record written the new way (one written the old
/// way, or a line that doesn't read), so the file is worth writing again.
fn read(text: &str) -> (Vec<(String, NaiveDate)>, bool) {
    let known = sources(text);
    let mut records = Vec::new();
    let mut stale = false;
    // A run of lines that aren't records of the new way, read the old way
    // once it ends.
    let mut tabbed: Vec<&str> = Vec::new();
    for text in text.lines() {
        let Some(line) = new_record(text) else {
            stale = true;
            tabbed.push(text);
            continue;
        };
        records.extend(read_tabbed(&tabbed, &known));
        tabbed.clear();
        match line.day.parse() {
            Ok(day) => records.push((line.id, day)),
            Err(_) => stale = true,
        }
    }
    records.extend(read_tabbed(&tabbed, &known));
    (records, stale)
}

/// `text` as a record of the new way, if it is one.
fn new_record(text: &str) -> Option<Line> {
    serde_json::from_str(text).ok()
}

/// An old record's line: the last line of its id, and the day after it.
fn old_record_end(text: &str) -> Option<(&str, NaiveDate)> {
    let (id, day) = text.rsplit_once('\t')?;
    Some((id, day.parse().ok()?))
}

/// The sources that something in `text` is known to be of: those of the
/// records written the new way, and of the old records that stand on a
/// line of their own. (A line inside a text, like "7:00 pm" or a link,
/// can read as an id of a source that isn't one.)
fn sources(text: &str) -> HashSet<String> {
    let mut known = HashSet::new();
    let mut alone = true;
    for text in text.lines() {
        let id = match (new_record(text), old_record_end(text)) {
            (Some(line), _) => Some(line.id),
            (None, Some((id, _))) if alone => Some(id.to_string()),
            (None, end) => {
                alone = end.is_some();
                continue;
            }
        };
        alone = true;
        if let Some(id) = id.and_then(|id| ResourceId::try_from(id).ok()) {
            known.insert(id.source().to_string());
        }
    }
    known
}

/// The records in `lines`, written the old way: an id, a tab and the day.
/// A text's id was its words then, so one record could run over several
/// lines, only its last ending in a tab and the day. A line that is no
/// record is left out.
fn read_tabbed(lines: &[&str], known: &HashSet<String>) -> Vec<(String, NaiveDate)> {
    let mut records = Vec::new();
    // The lines so far of a record that runs over several.
    let mut before: Vec<&str> = Vec::new();
    for line in lines {
        let Some((last, day)) = old_record_end(line) else {
            before.push(line);
            continue;
        };
        let whole = before.iter().chain([&last]).copied().collect::<Vec<_>>();
        let whole = ResourceId::try_from(whole.join("\n")).ok();
        let alone = ResourceId::try_from(last.to_string()).ok();
        before.clear();
        // The lines before are this record's when, with it, they make an
        // id; unless this line alone names something of another source
        // known to the file: then they are the cut-off start of some other
        // record. A text's last line that only reads as an id ("7:00 pm",
        // a link) stays the text's.
        let id = match (whole, alone) {
            (Some(whole), Some(alone))
                if alone.source() != whole.source() && known.contains(alone.source()) =>
            {
                alone
            }
            (Some(whole), _) => whole,
            (None, Some(alone)) => alone,
            (None, None) => continue,
        };
        records.push((id.into(), day));
    }
    records
}

impl Usage {
    /// What is kept in the data folder `data`. A file written the old way,
    /// or with lines that don't read, is written again the new way
    /// ([`Usage::migrate`]).
    pub fn open(data: &Path) -> Usage {
        let file = data.join("usage");
        // Bytes that aren't text are lines that don't read, not a reason
        // to lose the rest.
        let bytes = std::fs::read(&file).unwrap_or_default();
        let (records, stale) = read(&String::from_utf8_lossy(&bytes));
        let mut days: HashMap<String, Vec<NaiveDate>> = HashMap::new();
        for (id, day) in records {
            let of = days.entry(id).or_default();
            if !of.contains(&day) {
                of.push(day);
            }
        }
        for of in days.values_mut() {
            of.sort_unstable();
        }
        let usage = Usage { file, days };
        if stale && let Err(error) = usage.migrate() {
            crate::log(format!("usage: not written again: {error}"));
        }
        usage
    }

    /// Writes the file again, whole and the new way: to a file beside it
    /// first, so a stop halfway loses nothing, then in its place. A link
    /// to it stays a link, and the file keeps its permissions.
    fn migrate(&self) -> std::io::Result<()> {
        let file = std::fs::canonicalize(&self.file)?;
        let mut ids: Vec<&String> = self.days.keys().collect();
        ids.sort_unstable();
        let text: String = ids
            .into_iter()
            .flat_map(|id| self.days[id].iter().map(move |day| line(id, *day)))
            .collect();
        // Beside it, by a name no other file has.
        let mut name = file.file_name().unwrap_or_default().to_os_string();
        name.push(".lantern-new");
        let new = file.with_file_name(name);
        std::fs::write(&new, text)?;
        std::fs::set_permissions(&new, std::fs::metadata(&file)?.permissions())?;
        std::fs::rename(&new, &file)
    }

    /// `id` was on the projector on `day`. Once a day is enough.
    pub fn note(&mut self, id: &ResourceId, day: NaiveDate) {
        let of = self.days.entry(id.to_string()).or_default();
        if of.contains(&day) {
            return;
        }
        of.push(day);
        of.sort_unstable();
        if let Some(dir) = self.file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let kept = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)
            .and_then(|mut file| {
                std::io::Write::write_all(&mut file, line(id.as_str(), day).as_bytes())
            });
        if let Err(error) = kept {
            crate::log(format!("usage: not kept: {error}"));
        }
    }

    /// On how many days `id` has been used.
    pub fn times(&self, id: &ResourceId) -> usize {
        self.days.get(&id.to_string()).map_or(0, Vec::len)
    }

    /// How many whole weeks before `today` it was last used.
    pub fn weeks_since(&self, id: &ResourceId, today: NaiveDate) -> Option<i64> {
        let last = *self.days.get(&id.to_string())?.last()?;
        Some((today - last).num_days().max(0) / 7)
    }
}

#[cfg(test)]
mod tests {
    use lantern_engine::SourceId;

    use super::*;

    #[test]
    fn a_thing_is_used_once_a_day_and_kept_between_runs() {
        let dir = tempfile::tempdir().unwrap();
        let source = SourceId::new("local").unwrap();
        let hymn = ResourceId::new(&source, "Himno 99");
        let other = ResourceId::new(&source, "Himno 12");
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let mut usage = Usage::open(dir.path());
        assert_eq!(usage.times(&hymn), 0);
        assert_eq!(usage.weeks_since(&hymn, day("2026-11-21")), None);
        usage.note(&hymn, day("2026-11-07"));
        usage.note(&hymn, day("2026-11-07"));
        usage.note(&hymn, day("2026-10-10"));
        usage.note(&other, day("2026-11-14"));
        assert_eq!(usage.times(&hymn), 2);
        assert_eq!(usage.weeks_since(&hymn, day("2026-11-21")), Some(2));
        assert_eq!(usage.weeks_since(&other, day("2026-11-21")), Some(1));
        // Read again: the same.
        let again = Usage::open(dir.path());
        assert_eq!(again.times(&hymn), 2);
        assert_eq!(again.weeks_since(&hymn, day("2026-11-21")), Some(2));
        assert_eq!(again.times(&other), 1);
    }
}

#[cfg(test)]
mod odd_ids {
    use lantern_engine::SourceId;

    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn an_id_of_several_lines_or_with_a_tab_reads_back_as_itself() {
        let dir = tempfile::tempdir().unwrap();
        let text = SourceId::new("text").unwrap();
        let hymn = ResourceId::new(&text, "Amazing grace\nhow sweet\n\nthe sound");
        let tabbed = ResourceId::new(&text, "one\ttwo\t2026-01-01");
        let plain = ResourceId::new(&text, "Bienvenidos");
        let mut usage = Usage::open(dir.path());
        usage.note(&hymn, day("2026-11-07"));
        usage.note(&tabbed, day("2026-11-14"));
        usage.note(&plain, day("2026-11-21"));
        let again = Usage::open(dir.path());
        assert_eq!(again.times(&hymn), 1);
        assert_eq!(again.times(&tabbed), 1);
        assert_eq!(again.times(&plain), 1);
        assert_eq!(again.weeks_since(&tabbed, day("2026-11-28")), Some(2));
        // Nothing else was made up from the pieces.
        assert_eq!(again.days.len(), 3);
    }

    #[test]
    fn an_old_file_reads_with_its_ids_of_several_lines_and_is_written_again() {
        let dir = tempfile::tempdir().unwrap();
        // As Lantern wrote it before: the id, a tab, the day. A text's id
        // was its words, a blank line between slides.
        let old = "local:/media/Welcome Loop.mp4\t2026-12-02\n\
                   text:Amazing grace, how sweet the sound\n\
                   That saved a wretch like me\n\
                   \n\
                   I once was lost\t2026-12-09\n\
                   bible-rvg:Ps.23.1\t2026-12-09\n\
                   bible-rvg:Ps.23.1\t2026-12-02\n\
                   text:Go in peace\n\
                   \n\
                   See you next Sunday\t2026-12-09\n";
        std::fs::write(dir.path().join("usage"), old).unwrap();
        let text = SourceId::new("text").unwrap();
        let grace = ResourceId::new(
            &text,
            "Amazing grace, how sweet the sound\nThat saved a wretch like me\n\nI once was lost",
        );
        let peace = ResourceId::new(&text, "Go in peace\n\nSee you next Sunday");
        let psalm = ResourceId::try_from("bible-rvg:Ps.23.1".to_string()).unwrap();
        let welcome = ResourceId::try_from("local:/media/Welcome Loop.mp4".to_string()).unwrap();
        for usage in [Usage::open(dir.path()), Usage::open(dir.path())] {
            assert_eq!(usage.times(&grace), 1);
            assert_eq!(usage.times(&peace), 1);
            assert_eq!(usage.times(&psalm), 2);
            assert_eq!(usage.times(&welcome), 1);
            assert_eq!(usage.days.len(), 4, "{:?}", usage.days.keys());
        }
        // Written again the new way: a line each, every line an object.
        let now = std::fs::read_to_string(dir.path().join("usage")).unwrap();
        assert_eq!(now.lines().count(), 5);
        assert!(now.lines().all(|line| line.starts_with("{\"id\":")));
        // And kept to, adding to it.
        let mut usage = Usage::open(dir.path());
        usage.note(&grace, day("2026-12-16"));
        assert_eq!(Usage::open(dir.path()).times(&grace), 2);
    }

    #[test]
    fn a_line_that_doesnt_read_is_left_out_and_the_rest_kept() {
        let dir = tempfile::tempdir().unwrap();
        let text = "{\"id\":\"local:a\",\"day\":\"2026-12-02\"}\n\
                    {\"id\":\"local:b\",\"da\n\
                    not a record\n\
                    {\"id\":\"local:c\",\"day\":\"someday\"}\n\
                    local:d\tsomeday\n\
                    \n\
                    {\"id\":\"local:e\",\"day\":\"2026-12-09\"}\n\
                    {\"id\":\"local:f\",\"day\":";
        std::fs::write(dir.path().join("usage"), text).unwrap();
        let usage = Usage::open(dir.path());
        let id = |key: &str| ResourceId::try_from(format!("local:{key}")).unwrap();
        assert_eq!(usage.times(&id("a")), 1);
        assert_eq!(usage.times(&id("e")), 1);
        assert_eq!(usage.days.len(), 2, "{:?}", usage.days.keys());
        let again = Usage::open(dir.path());
        assert_eq!(again.days, usage.days);
    }

    #[test]
    fn bytes_that_arent_text_are_left_out_and_the_rest_kept() {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = vec![0xff, 0xfe, b'\n'];
        bytes.extend_from_slice(b"{\"id\":\"local:a\",\"day\":\"2026-12-02\"}\n");
        std::fs::write(dir.path().join("usage"), bytes).unwrap();
        let a = ResourceId::try_from("local:a".to_string()).unwrap();
        let mut usage = Usage::open(dir.path());
        assert_eq!(usage.times(&a), 1);
        usage.note(&a, day("2026-12-09"));
        assert_eq!(Usage::open(dir.path()).times(&a), 2);
    }

    #[test]
    fn a_cut_off_text_record_does_not_take_the_next_files_use() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("usage"),
            "{\"id\":\"local:/m/a.mp4\",\"day\":\"2026-12-02\"}\n\
             text:Partial hymn\nfirst line\nlocal:/m/b.mp4\t2026-12-09\n\
             text:Whole\nhymn: verse 2\t2026-12-09\n",
        )
        .unwrap();
        let usage = Usage::open(dir.path());
        let b = ResourceId::try_from("local:/m/b.mp4".to_string()).unwrap();
        assert_eq!(usage.times(&b), 1);
        // A text whose own line looks like an id of its own source is kept
        // whole.
        let whole = ResourceId::try_from("text:Whole\nhymn: verse 2".to_string()).unwrap();
        assert_eq!(usage.times(&whole), 1);
        assert_eq!(usage.days.len(), 3, "{:?}", usage.days.keys());
    }

    #[test]
    fn a_text_whose_last_line_looks_like_a_time_or_a_link_is_kept_whole() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("usage"),
            "local:/m/a.mp4\t2026-12-02\n\
             text:Culto de oración\nMiércoles\n7:00 pm\t2026-12-09\n\
             text:Horario\n9:00 Escuela sabática\n11:00 Culto divino\t2026-12-09\n\
             text:Visítanos\nhttps://iglesia.org\t2026-12-09\n\
             text:Santo santo\ncoro:\t2026-12-09\n",
        )
        .unwrap();
        let usage = Usage::open(dir.path());
        let id = |s: &str| ResourceId::try_from(s.to_string()).unwrap();
        for text in [
            "text:Culto de oración\nMiércoles\n7:00 pm",
            "text:Horario\n9:00 Escuela sabática\n11:00 Culto divino",
            "text:Visítanos\nhttps://iglesia.org",
            "text:Santo santo\ncoro:",
            "local:/m/a.mp4",
        ] {
            assert_eq!(usage.times(&id(text)), 1, "{text:?}");
        }
        assert_eq!(usage.days.len(), 5, "{:?}", usage.days.keys());
    }

    #[cfg(unix)]
    #[test]
    fn written_again_through_a_link_and_with_its_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("kept");
        std::fs::create_dir(&kept).unwrap();
        let real = kept.join("usage");
        std::fs::write(&real, "local:a\t2026-12-02\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir(&data).unwrap();
        std::os::unix::fs::symlink(&real, data.join("usage")).unwrap();
        // Another file beside it, named as a file written beside it might be.
        std::fs::write(kept.join("usage.new"), "precious").unwrap();
        let a = ResourceId::try_from("local:a".to_string()).unwrap();
        assert_eq!(Usage::open(&data).times(&a), 1);
        assert!(data.join("usage").symlink_metadata().unwrap().is_symlink());
        let now = std::fs::read_to_string(&real).unwrap();
        assert!(now.starts_with("{\"id\":\"local:a\""), "{now}");
        let mode = std::fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let beside = std::fs::read_to_string(kept.join("usage.new")).unwrap();
        assert_eq!(beside, "precious");
    }
}
