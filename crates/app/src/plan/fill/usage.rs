//! What has been shown, and when: so that filling a section can prefer
//! what is usually used and leave out what was on lately.
//!
//! Read from the services kept in the data folder's `shows`: each thing
//! taken onto the projector in a service or in Live, once a day. Looking
//! at something while planning is not using it, and neither is showing a
//! step that a fill put in the plan: only what was chosen by hand says
//! what is usually used. It stays on this machine.
//!
//! Lantern used to keep a file of its own, `usage`: a line a day for each
//! thing used, as a JSON object (`{"id":…,"day":…}`), and before that as
//! the id, a tab and the day. A text's id was then its words, so one id
//! could run over several lines. That file is still read, its records of
//! several lines put back together, and never written: the shows say
//! what has been used since.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

use chrono::NaiveDate;
use lantern_engine::{Action, ResourceId, Show, ShowError, ShowStore};
use serde::Deserialize;

/// The days each thing was used on, oldest first.
pub struct Usage {
    days: HashMap<String, Vec<NaiveDate>>,
}

/// One line of the old file: what was used, and on which day.
#[derive(Deserialize)]
struct Line {
    id: String,
    day: String,
}

/// Each record in `text`: what was used, and on which day. A line that
/// doesn't read is left out.
fn read(text: &str) -> Vec<(String, NaiveDate)> {
    let known = sources(text);
    let mut records = Vec::new();
    // A run of lines that aren't records of the new way, read the old way
    // once it ends.
    let mut tabbed: Vec<&str> = Vec::new();
    for text in text.lines() {
        let Some(line) = new_record(text) else {
            tabbed.push(text);
            continue;
        };
        records.extend(read_tabbed(&tabbed, &known));
        tabbed.clear();
        if let Ok(day) = line.day.parse() {
            records.push((line.id, day));
        }
    }
    records.extend(read_tabbed(&tabbed, &known));
    records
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
    /// What the data folder `data` says was used: the old `usage` file,
    /// and every service in `shows`.
    pub fn open(data: &Path, shows: &ShowStore) -> Usage {
        // Bytes that aren't text are lines that don't read, not a reason
        // to lose the rest.
        let bytes = std::fs::read(data.join("usage")).unwrap_or_default();
        let records = read(&String::from_utf8_lossy(&bytes));
        let mut usage = Usage {
            days: HashMap::new(),
        };
        for (id, day) in records {
            usage.add(id, day);
        }
        match shows.ids() {
            Ok(ids) => {
                for id in ids {
                    match shows.open(&id) {
                        Ok((show, _)) => usage.read_show(&show),
                        Err(ShowError::Newer {
                            read: Some(show), ..
                        }) => usage.read_show(&show),
                        Err(error) => crate::log(format!("usage: show {id} not read: {error}")),
                    }
                }
            }
            Err(error) => crate::log(format!("usage: the shows weren't read: {error}")),
        }
        usage
    }

    /// Everything `show` took onto the projector by hand: not a step a
    /// fill put in its plan.
    fn read_show(&mut self, show: &Show) {
        let plan = show.plan();
        for take in show.takes() {
            let filled = take
                .step
                .and_then(|step| plan?.get(step))
                .is_some_and(|step| {
                    step.filled
                        && matches!(&step.action, Action::Show { resource }
                            if resource.shows_same(take.resource))
                });
            if !filled {
                self.add(take.resource.id.to_string(), day_of(take.at));
            }
        }
    }

    fn add(&mut self, id: String, day: NaiveDate) {
        let of = self.days.entry(id).or_default();
        if let Err(at) = of.binary_search(&day) {
            of.insert(at, day);
        }
    }

    /// `id` was on the projector on `day`, as the show running says too:
    /// counted from now on, without reading it again. Once a day is
    /// enough.
    pub fn note(&mut self, id: &ResourceId, day: NaiveDate) {
        self.add(id.to_string(), day);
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

/// The day, here, of `at`.
fn day_of(at: SystemTime) -> NaiveDate {
    chrono::DateTime::<chrono::Local>::from(at).date_naive()
}

#[cfg(test)]
mod tests {
    use lantern_engine::{
        EventKind, Kind, Location, Plan, PlanCommand, PlanRef, Resource, Show, StepId, TakenFrom,
    };

    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    /// Noon, here, on `day`.
    fn noon(day: &str) -> SystemTime {
        let at = self::day(day).and_hms_opt(12, 0, 0).unwrap();
        at.and_local_timezone(chrono::Local).unwrap().into()
    }

    fn thing(id: &str) -> Resource {
        let id = ResourceId::try_from(id.to_string()).unwrap();
        let title = id.key().to_string();
        Resource::new(id, title, Kind::Text, Location::Inline("words".into()))
    }

    /// A service of `plan`, kept in `shows`, that took each thing on its
    /// day, for the step given.
    fn service(shows: &ShowStore, plan: Plan, taken: &[(&Resource, Option<StepId>, &str)]) {
        let started = noon(taken[0].2) - std::time::Duration::from_secs(60);
        let show = Show::new(started, Some(PlanRef::new(None, plan))).unwrap();
        let mut recording = shows.create(show).unwrap();
        for (resource, step, day) in taken {
            let took = EventKind::Took {
                resource: (*resource).clone(),
                step: *step,
                from: TakenFrom::Search,
                frame: 0,
            };
            recording.record(noon(day), took).unwrap();
        }
        recording
            .record(noon(taken[taken.len() - 1].2), EventKind::Ended)
            .unwrap();
    }

    #[test]
    fn what_the_services_took_is_used_once_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let shows = ShowStore::new(dir.path().join("shows"));
        let (hymn, other) = (thing("local:Himno 99"), thing("local:Himno 12"));
        let usage = Usage::open(dir.path(), &shows);
        assert_eq!(usage.times(&hymn.id), 0);
        assert_eq!(usage.weeks_since(&hymn.id, day("2026-11-21")), None);
        service(&shows, Plan::new(""), &[(&hymn, None, "2026-10-10")]);
        service(
            &shows,
            Plan::new(""),
            &[
                (&hymn, None, "2026-11-07"),
                (&other, None, "2026-11-07"),
                (&hymn, None, "2026-11-07"),
            ],
        );
        let usage = Usage::open(dir.path(), &shows);
        assert_eq!(usage.times(&hymn.id), 2);
        assert_eq!(usage.weeks_since(&hymn.id, day("2026-11-21")), Some(2));
        assert_eq!(usage.times(&other.id), 1);
        assert!(!dir.path().join("usage").exists(), "no file of its own");
    }

    #[test]
    fn a_step_a_fill_put_in_is_not_used_but_one_chosen_is() {
        let dir = tempfile::tempdir().unwrap();
        let shows = ShowStore::new(dir.path().join("shows"));
        let (filled, chosen) = (thing("local:Filled"), thing("local:Chosen"));
        let mut plan = Plan::new("Sunday");
        let by_fill = plan.show(filled.clone());
        plan.get_mut(by_fill).unwrap().filled = true;
        let by_hand = plan.show(chosen.clone());
        service(
            &shows,
            plan,
            &[
                (&filled, Some(by_fill), "2026-11-07"),
                (&chosen, Some(by_hand), "2026-11-07"),
            ],
        );
        let usage = Usage::open(dir.path(), &shows);
        assert_eq!(usage.times(&filled.id), 0);
        assert_eq!(usage.times(&chosen.id), 1);
    }

    #[test]
    fn what_a_service_a_newer_lantern_ran_or_changed_took_is_used() {
        let (hymn, psalm) = (thing("local:Himno 99"), thing("local:Salmo 23"));
        let took = |resource: &Resource| EventKind::Took {
            resource: resource.clone(),
            step: None,
            from: TakenFrom::Search,
            frame: 0,
        };
        // The lines whose plans a newer Lantern saved: only the edit's, in a
        // service of this version's that it picked up and changed between
        // the two takes; every one, in a service it ran.
        for newer in [&[2][..], &[0, 2]] {
            let dir = tempfile::tempdir().unwrap();
            let shows = ShowStore::new(dir.path().join("shows"));
            let at = noon("2026-11-07");
            let show = Show::new(at, Some(PlanRef::new(None, Plan::new("Sunday")))).unwrap();
            let mut recording = shows.create(show).unwrap();
            recording.record(at, took(&hymn)).unwrap();
            let title = PlanCommand::SetTitle {
                title: "Evening".into(),
            };
            recording.edit(at, title).unwrap();
            recording.record(at, took(&psalm)).unwrap();
            recording.record(at, EventKind::Ended).unwrap();
            let file = recording.path().unwrap().to_owned();
            drop(recording);
            let log: String = std::fs::read_to_string(&file)
                .unwrap()
                .split_inclusive('\n')
                .enumerate()
                .map(|(line, text)| {
                    if newer.contains(&line) {
                        text.replacen("\"schema_version\":", "\"schema_version\":9999,\"was\":", 1)
                    } else {
                        text.to_owned()
                    }
                })
                .collect();
            std::fs::write(&file, log).unwrap();

            let usage = Usage::open(dir.path(), &shows);
            assert_eq!(usage.times(&hymn.id), 1, "newer plans on lines {newer:?}");
            assert_eq!(usage.times(&psalm.id), 1, "newer plans on lines {newer:?}");
        }
    }

    #[test]
    fn a_noted_use_counts_at_once_and_the_old_file_adds_to_the_shows() {
        let dir = tempfile::tempdir().unwrap();
        let shows = ShowStore::new(dir.path().join("shows"));
        let hymn = thing("local:Himno 99");
        let old = "{\"id\":\"local:Himno 99\",\"day\":\"2026-10-03\"}\n";
        std::fs::write(dir.path().join("usage"), old).unwrap();
        service(&shows, Plan::new(""), &[(&hymn, None, "2026-10-10")]);
        let mut usage = Usage::open(dir.path(), &shows);
        assert_eq!(usage.times(&hymn.id), 2);
        usage.note(&hymn.id, day("2026-11-07"));
        usage.note(&hymn.id, day("2026-11-07"));
        assert_eq!(usage.times(&hymn.id), 3);
        assert_eq!(usage.weeks_since(&hymn.id, day("2026-11-07")), Some(0));
        let now = std::fs::read_to_string(dir.path().join("usage")).unwrap();
        assert_eq!(now, old, "the old file is never written");
    }
}

#[cfg(test)]
mod odd_ids {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    /// What the old file `text` says, with no shows.
    fn open(text: impl AsRef<[u8]>) -> Usage {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("usage"), text).unwrap();
        Usage::open(dir.path(), &ShowStore::new(dir.path().join("shows")))
    }

    #[test]
    fn an_old_file_reads_with_its_ids_of_several_lines() {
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
        let text = lantern_engine::SourceId::new("text").unwrap();
        let grace = ResourceId::new(
            &text,
            "Amazing grace, how sweet the sound\nThat saved a wretch like me\n\nI once was lost",
        );
        let peace = ResourceId::new(&text, "Go in peace\n\nSee you next Sunday");
        let psalm = ResourceId::try_from("bible-rvg:Ps.23.1".to_string()).unwrap();
        let welcome = ResourceId::try_from("local:/media/Welcome Loop.mp4".to_string()).unwrap();
        let usage = open(old);
        assert_eq!(usage.times(&grace), 1);
        assert_eq!(usage.times(&peace), 1);
        assert_eq!(usage.times(&psalm), 2);
        assert_eq!(usage.times(&welcome), 1);
        assert_eq!(usage.days.len(), 4, "{:?}", usage.days.keys());
        assert_eq!(usage.weeks_since(&psalm, day("2026-12-16")), Some(1));
    }

    #[test]
    fn a_line_that_doesnt_read_is_left_out_and_the_rest_kept() {
        let text = "{\"id\":\"local:a\",\"day\":\"2026-12-02\"}\n\
                    {\"id\":\"local:b\",\"da\n\
                    not a record\n\
                    {\"id\":\"local:c\",\"day\":\"someday\"}\n\
                    local:d\tsomeday\n\
                    \n\
                    {\"id\":\"local:e\",\"day\":\"2026-12-09\"}\n\
                    {\"id\":\"local:f\",\"day\":";
        let usage = open(text);
        let id = |key: &str| ResourceId::try_from(format!("local:{key}")).unwrap();
        assert_eq!(usage.times(&id("a")), 1);
        assert_eq!(usage.times(&id("e")), 1);
        assert_eq!(usage.days.len(), 2, "{:?}", usage.days.keys());
    }

    #[test]
    fn bytes_that_arent_text_are_left_out_and_the_rest_kept() {
        let mut bytes = vec![0xff, 0xfe, b'\n'];
        bytes.extend_from_slice(b"{\"id\":\"local:a\",\"day\":\"2026-12-02\"}\n");
        let a = ResourceId::try_from("local:a".to_string()).unwrap();
        assert_eq!(open(bytes).times(&a), 1);
    }

    #[test]
    fn a_cut_off_text_record_does_not_take_the_next_files_use() {
        let usage = open(
            "{\"id\":\"local:/m/a.mp4\",\"day\":\"2026-12-02\"}\n\
             text:Partial hymn\nfirst line\nlocal:/m/b.mp4\t2026-12-09\n\
             text:Whole\nhymn: verse 2\t2026-12-09\n",
        );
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
        let usage = open(
            "local:/m/a.mp4\t2026-12-02\n\
             text:Culto de oración\nMiércoles\n7:00 pm\t2026-12-09\n\
             text:Horario\n9:00 Escuela sabática\n11:00 Culto divino\t2026-12-09\n\
             text:Visítanos\nhttps://iglesia.org\t2026-12-09\n\
             text:Santo santo\ncoro:\t2026-12-09\n",
        );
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
}
