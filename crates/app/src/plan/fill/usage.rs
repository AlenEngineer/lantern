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

use std::collections::HashMap;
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

/// What `text` says was used when, and whether it was written the old
/// way (or has lines that don't read), so it is worth writing again.
fn read(text: &str) -> (HashMap<String, Vec<NaiveDate>>, bool) {
    let mut days: HashMap<String, Vec<NaiveDate>> = HashMap::new();
    let mut add = |id: String, day: NaiveDate| {
        let of = days.entry(id).or_default();
        if !of.contains(&day) {
            of.push(day);
        }
    };
    let mut old = false;
    // The lines before this one of an old record whose id ran over
    // several lines: only its last line ends in a tab and the day.
    let mut before: Vec<&str> = Vec::new();
    for text in text.lines() {
        if let Ok(line) = serde_json::from_str::<Line>(text) {
            // What was waiting for its end never got one.
            old |= !before.is_empty();
            before.clear();
            if let Ok(day) = line.day.parse() {
                add(line.id, day);
            } else {
                old = true;
            }
            continue;
        }
        old = true;
        let Some((last, day)) = text
            .rsplit_once('\t')
            .and_then(|(id, day)| Some((id, day.parse::<NaiveDate>().ok()?)))
        else {
            before.push(text);
            continue;
        };
        before.push(last);
        let whole = before.join("\n");
        before.clear();
        // The lines before are this id's own when, together, they make
        // one; else they are left out, and this line is a record alone.
        let id = [whole, last.to_string()]
            .into_iter()
            .find(|id| ResourceId::try_from(id.clone()).is_ok());
        if let Some(id) = id {
            add(id, day);
        }
    }
    old |= !before.is_empty();
    for of in days.values_mut() {
        of.sort_unstable();
    }
    (days, old)
}

/// Writes `days` to `file` whole, the new way: to a file beside it
/// first, so a stop halfway loses nothing.
fn rewrite(file: &Path, days: &HashMap<String, Vec<NaiveDate>>) -> std::io::Result<()> {
    let mut ids: Vec<&String> = days.keys().collect();
    ids.sort_unstable();
    let text: String = ids
        .into_iter()
        .flat_map(|id| days[id].iter().map(move |day| line(id, *day)))
        .collect();
    let new = file.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, file)
}

impl Usage {
    pub fn read(data: &Path) -> Usage {
        let file = data.join("usage");
        // Bytes that aren't text are lines that don't read, not a reason
        // to lose the rest.
        let bytes = std::fs::read(&file).unwrap_or_default();
        let (days, old) = read(&String::from_utf8_lossy(&bytes));
        if old && let Err(error) = rewrite(&file, &days) {
            crate::log(format!("usage: not written again: {error}"));
        }
        Usage { file, days }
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
        let mut usage = Usage::read(dir.path());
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
        let again = Usage::read(dir.path());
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
        let mut usage = Usage::read(dir.path());
        usage.note(&hymn, day("2026-11-07"));
        usage.note(&tabbed, day("2026-11-14"));
        usage.note(&plain, day("2026-11-21"));
        let again = Usage::read(dir.path());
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
        for usage in [Usage::read(dir.path()), Usage::read(dir.path())] {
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
        let mut usage = Usage::read(dir.path());
        usage.note(&grace, day("2026-12-16"));
        assert_eq!(Usage::read(dir.path()).times(&grace), 2);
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
        let usage = Usage::read(dir.path());
        let id = |key: &str| ResourceId::try_from(format!("local:{key}")).unwrap();
        assert_eq!(usage.times(&id("a")), 1);
        assert_eq!(usage.times(&id("e")), 1);
        assert_eq!(usage.days.len(), 2, "{:?}", usage.days.keys());
        let again = Usage::read(dir.path());
        assert_eq!(again.days, usage.days);
    }

    #[test]
    fn bytes_that_arent_text_are_left_out_and_the_rest_kept() {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = vec![0xff, 0xfe, b'\n'];
        bytes.extend_from_slice(b"{\"id\":\"local:a\",\"day\":\"2026-12-02\"}\n");
        std::fs::write(dir.path().join("usage"), bytes).unwrap();
        let a = ResourceId::try_from("local:a".to_string()).unwrap();
        let mut usage = Usage::read(dir.path());
        assert_eq!(usage.times(&a), 1);
        usage.note(&a, day("2026-12-09"));
        assert_eq!(Usage::read(dir.path()).times(&a), 2);
    }
}
