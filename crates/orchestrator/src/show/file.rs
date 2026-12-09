//! A show kept as a file: one JSON Lines file per show, the header first,
//! then one line per event.

use std::fs::{File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::{PlanRef, SHOW_FORMAT_VERSION, Show, ShowEvent, ShowId};

/// The extension of a show's file.
const EXTENSION: &str = "jsonl";

/// Why a show can't be read or written.
#[derive(Debug, thiserror::Error)]
pub enum ShowError {
    /// The file or its folder couldn't be read or written.
    #[error("could not read or write the show: {0}")]
    Io(#[from] io::Error),
    /// The file is not a show's log: its first line is missing, cut off,
    /// or not a show's header.
    #[error("not a show log: {0}")]
    NotAShow(String),
    /// The file was written by a newer version, in a format this one
    /// doesn't know.
    #[error("the show log is in a newer format ({found}); open it with a newer version")]
    Newer {
        /// The format the file says it is in.
        found: u64,
    },
    /// A show with this id already has a file.
    #[error("show {0} already exists")]
    Exists(ShowId),
}

/// A line of a show's file that was passed over when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadLine {
    /// Its number, from 1 for the header.
    pub line: usize,
    /// Why it was passed over.
    pub why: String,
}

/// What reading a show's file passed over. Empty for a file written whole.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadReport {
    /// Lines that are not an event this show can take: garbled, or
    /// refused (an event after the end, an edit the plan refuses).
    pub bad: Vec<BadLine>,
    /// Whether the file ended partway through a line, as a crash while
    /// writing leaves it. That part is passed over.
    pub torn: bool,
}

impl ReadReport {
    /// Whether nothing was passed over.
    pub fn is_clean(&self) -> bool {
        self.bad.is_empty() && !self.torn
    }
}

/// The first line of a show's file, as read.
#[derive(Deserialize)]
struct Header {
    id: ShowId,
    started: SystemTime,
    #[serde(default)]
    plan: Option<PlanRef>,
}

/// The first line of a show's file, as written.
#[derive(Serialize)]
struct HeaderOut<'a> {
    lantern_show: u32,
    id: &'a ShowId,
    started: SystemTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<&'a PlanRef>,
}

impl Show {
    /// Reads a show from the bytes of its file. Lines that are not events
    /// it can take, and a last line cut off partway, are passed over and
    /// reported; only a missing or unreadable header fails it.
    pub fn from_jsonl(bytes: &[u8]) -> Result<(Show, ReadReport), ShowError> {
        read(bytes).map(|(show, report, _)| (show, report))
    }

    /// The show as its file holds it: the header, then a line per event.
    pub fn to_jsonl(&self) -> Result<Vec<u8>, ShowError> {
        let mut out = header_line(self)?;
        for event in &self.events {
            out.extend(event_line(event)?);
        }
        Ok(out)
    }
}

/// The show in `bytes`, what was passed over, and how many bytes of whole
/// lines there are: the rest is a line cut off partway.
fn read(bytes: &[u8]) -> Result<(Show, ReadReport, usize), ShowError> {
    let whole = bytes
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |at| at + 1);
    let mut report = ReadReport {
        torn: whole < bytes.len(),
        ..ReadReport::default()
    };
    let mut lines = bytes[..whole].split(|b| *b == b'\n').enumerate();
    let Some((_, first)) = lines.next().filter(|_| whole > 0) else {
        return Err(ShowError::NotAShow("it has no whole first line".to_owned()));
    };
    let header = parse_header(first)?;
    let mut show = Show::with_id(header.id, header.started, header.plan);
    for (index, line) in lines {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let event = serde_json::from_slice::<ShowEvent>(line).map_err(|e| e.to_string());
        if let Err(why) = event.and_then(|event| show.apply(event).map_err(|e| e.to_string())) {
            report.bad.push(BadLine {
                line: index + 1,
                why,
            });
        }
    }
    Ok((show, report, whole))
}

fn parse_header(line: &[u8]) -> Result<Header, ShowError> {
    let not = |why: String| ShowError::NotAShow(why);
    let value: serde_json::Value = serde_json::from_slice(line).map_err(|e| not(e.to_string()))?;
    let Some(format) = value.get("lantern_show") else {
        return Err(not("its first line is not a show's header".to_owned()));
    };
    let format = format
        .as_u64()
        .ok_or_else(|| not("its format is not a number".to_owned()))?;
    if format > u64::from(SHOW_FORMAT_VERSION) {
        return Err(ShowError::Newer { found: format });
    }
    serde_json::from_value(value).map_err(|e| not(e.to_string()))
}

fn header_line(show: &Show) -> Result<Vec<u8>, ShowError> {
    line(&HeaderOut {
        lantern_show: SHOW_FORMAT_VERSION,
        id: &show.id,
        started: show.started,
        plan: show.plan_ref.as_ref(),
    })
}

fn event_line(event: &ShowEvent) -> Result<Vec<u8>, ShowError> {
    line(event)
}

/// `value` as one line of JSON, with its newline.
fn line(value: &impl Serialize) -> Result<Vec<u8>, ShowError> {
    let mut out = serde_json::to_vec(value).map_err(io::Error::other)?;
    out.push(b'\n');
    Ok(out)
}

/// Writes a show's events to its file as they happen: each is a whole
/// line, flushed to the disk before [`append`](Self::append) returns.
#[derive(Debug)]
pub struct ShowWriter {
    file: File,
    path: PathBuf,
    /// How long the file is: where the next line goes.
    len: u64,
}

impl ShowWriter {
    /// The file it writes.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Adds `event` to the end of the file and flushes it to the disk.
    /// Where that fails, the file is cut back to how it was, so a later
    /// event never lands after half of this one.
    pub fn append(&mut self, event: &ShowEvent) -> Result<(), ShowError> {
        let line = event_line(event)?;
        let written = self
            .file
            .write_all(&line)
            .and_then(|()| self.file.sync_data());
        if let Err(error) = written {
            let _ = self.file.set_len(self.len);
            let _ = self.file.seek(SeekFrom::Start(self.len));
            return Err(error.into());
        }
        self.len += line.len() as u64;
        Ok(())
    }

    /// A writer that goes on at byte `len` of `path`, the end of its last
    /// whole line: anything after it is cut away first.
    fn open(path: PathBuf, len: u64) -> Result<ShowWriter, ShowError> {
        let mut file = OpenOptions::new().write(true).open(&path)?;
        if file.metadata()?.len() != len {
            file.set_len(len)?;
            file.sync_data()?;
        }
        file.seek(SeekFrom::Start(len))?;
        Ok(ShowWriter { file, path, len })
    }
}

/// A show read back to go on with: after a crash, say.
#[derive(Debug)]
pub struct Resumed {
    /// The show as its file holds it.
    pub show: Show,
    /// What reading it passed over.
    pub report: ReadReport,
    /// Writes its next events. A line cut off partway at the end of the
    /// file has been cut away.
    pub writer: ShowWriter,
}

/// A show's file, as [`ShowStore::list`] finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowEntry {
    /// The show.
    pub id: ShowId,
    /// Its file.
    pub path: PathBuf,
    /// When it started.
    pub started: SystemTime,
    /// The title of the plan it ran, if it ran one.
    pub title: Option<String>,
    /// When it ended; `None` for one still running, or cut off by a crash.
    pub ended: Option<SystemTime>,
}

/// The folder shows are kept in, one file each, named by id:
/// `<folder>/<id>.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowStore {
    dir: PathBuf,
}

impl ShowStore {
    /// Shows kept in `dir`. The folder is made when the first show is.
    pub fn new(dir: impl Into<PathBuf>) -> ShowStore {
        ShowStore { dir: dir.into() }
    }

    /// The folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The file of the show `id`.
    pub fn path_of(&self, id: &ShowId) -> PathBuf {
        self.dir.join(format!("{id}.{EXTENSION}"))
    }

    /// Makes the file of `show`, with its header and any events it has,
    /// and returns the writer for the rest. Refused where the show has a
    /// file already.
    pub fn create(&self, show: &Show) -> Result<ShowWriter, ShowError> {
        let bytes = show.to_jsonl()?;
        std::fs::create_dir_all(&self.dir)?;
        let path = self.path_of(&show.id);
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(ShowError::Exists(show.id.clone()));
            }
            Err(error) => return Err(error.into()),
        };
        if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(error.into());
        }
        Ok(ShowWriter {
            file,
            path,
            len: bytes.len() as u64,
        })
    }

    /// Reads the show `id`, with what reading it passed over.
    pub fn open(&self, id: &ShowId) -> Result<(Show, ReadReport), ShowError> {
        self.read(id).map(|(show, report, _)| (show, report))
    }

    /// Reads the show `id` to go on with it: a line cut off partway at
    /// the end of its file is cut away, and the writer adds after the
    /// last whole line.
    pub fn resume(&self, id: &ShowId) -> Result<Resumed, ShowError> {
        let (show, report, whole) = self.read(id)?;
        let writer = ShowWriter::open(self.path_of(id), whole as u64)?;
        Ok(Resumed {
            show,
            report,
            writer,
        })
    }

    fn read(&self, id: &ShowId) -> Result<(Show, ReadReport, usize), ShowError> {
        let read = read(&std::fs::read(self.path_of(id))?)?;
        if read.0.id != *id {
            return Err(ShowError::NotAShow(format!(
                "its header names show {}",
                read.0.id
            )));
        }
        Ok(read)
    }

    /// The ids of the shows in the folder, newest first, by their file
    /// names. Empty where there is no folder yet.
    pub fn ids(&self) -> Result<Vec<ShowId>, ShowError> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let mut ids: Vec<ShowId> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension()? != EXTENSION {
                    return None;
                }
                ShowId::parse(path.file_stem()?.to_str()?)
            })
            .collect();
        ids.sort_unstable_by(|a, b| b.cmp(a));
        Ok(ids)
    }

    /// The shows in the folder, newest first. A file that can't be read
    /// as a show is left out.
    pub fn list(&self) -> Result<Vec<ShowEntry>, ShowError> {
        Ok(self
            .ids()?
            .into_iter()
            .filter_map(|id| {
                let (show, _) = self.open(&id).ok()?;
                Some(ShowEntry {
                    path: self.path_of(&id),
                    id,
                    started: show.started,
                    title: show.plan_ref.as_ref().map(|plan| plan.title.clone()),
                    ended: show.ended,
                })
            })
            .collect())
    }

    /// The newest show that hasn't ended, as after a crash, with what
    /// reading it passed over. A file that can't be read as a show is
    /// passed over. It may be old: whoever offers to go on with it
    /// decides by when it started.
    pub fn latest_unfinished(&self) -> Result<Option<(Show, ReadReport)>, ShowError> {
        Ok(self
            .ids()?
            .iter()
            .filter_map(|id| self.open(id).ok())
            .find(|(show, _)| !show.is_ended()))
    }
}
