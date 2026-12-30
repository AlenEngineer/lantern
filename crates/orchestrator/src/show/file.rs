//! A show kept as a file: one JSON Lines file per show, the header first,
//! then one line per event.

use std::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Plan, PlanCommand, PlanError};

use super::{
    Answer, EventKind, Opening, PlanRef, Prepared, Refused, SHOW_FORMAT_VERSION, Show, ShowEvent,
    ShowId,
};

/// The extension of a show's file.
const EXTENSION: &str = "jsonl";

/// Why a show can't be read, written or recorded.
#[derive(Debug, thiserror::Error)]
pub enum ShowError {
    /// The folder couldn't be read, or a show couldn't be written.
    #[error("could not read or write the show: {0}")]
    Io(#[from] io::Error),
    /// The show's file, or its lock, couldn't be opened, read or made
    /// ready to go on with.
    #[error("show {id}: could not open it: {why}")]
    Unreadable {
        /// The show asked for.
        id: ShowId,
        /// What went wrong.
        why: io::Error,
    },
    /// The file is not a show's log: its first line is missing, cut off,
    /// or not a show's header.
    #[error("show {id}: not a show log: {why}")]
    NotAShow {
        /// The show asked for.
        id: ShowId,
        /// What is wrong with it.
        why: String,
    },
    /// The file was written by a newer version: the log, or a plan in it
    /// (the header's or an edit's), is in a format this one doesn't know.
    #[error("show {id}: {found}, newer than this version reads; open it with a newer version")]
    Newer {
        /// The show.
        id: ShowId,
        /// The format it says it is in.
        found: Format,
        /// What this version reads of it where only a plan in it is newer
        /// ([`Format::Plan`]), and what it passed over. It says whether
        /// the show ended and what was taken, but is no show to go on
        /// with: an edit whose plan is newer is missing, and where the
        /// header's is, so are the plan's path, every edit and every
        /// answer. `None` for a newer log ([`Format::Log`]).
        read: Option<Box<(Show, ReadReport)>>,
    },
    /// The plan in the header can't be read, though it is in no newer
    /// format: it is damaged.
    #[error("show {id}: the plan it ran can't be read: {why}")]
    DamagedPlan {
        /// The show.
        id: ShowId,
        /// What is wrong with the plan.
        why: PlanError,
        /// What is read without it, and what was passed over, as in
        /// [`Newer`](Self::Newer) where the header's plan is newer.
        read: Box<(Show, ReadReport)>,
    },
    /// Shows aren't kept in files here, so there is none to read.
    #[error("show {0}: no shows are kept")]
    NotKept(ShowId),
    /// A show with this id already has a file.
    #[error("show {0} already exists")]
    Exists(ShowId),
    /// Another [`Recording`], in this program or another, is writing the
    /// show.
    #[error("show {0} is being recorded elsewhere")]
    Busy(ShowId),
    /// The show can't take the event, or can't be written.
    #[error(transparent)]
    Refused(#[from] Refused),
}

impl ShowError {
    /// This error, met opening the show `id`: an I/O error says which.
    fn opening(self, id: &ShowId) -> ShowError {
        match self {
            ShowError::Io(why) => ShowError::Unreadable {
                id: id.clone(),
                why,
            },
            other => other,
        }
    }
}

/// A format a show's file is in, as [`ShowError::Newer`] names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// The log's own (`lantern_show`; [`SHOW_FORMAT_VERSION`] here).
    /// Nothing more of a log in a newer one is read, not even whether it
    /// ended.
    Log(u64),
    /// A plan's in the log, the header's or an edit's (`schema_version`;
    /// [`CURRENT_SCHEMA_VERSION`](crate::CURRENT_SCHEMA_VERSION) here).
    /// The log is in a format this version reads, so the rest of it is
    /// read.
    Plan(u64),
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Format::Log(found) => write!(f, "the show log is in format {found}"),
            Format::Plan(found) => write!(f, "a plan in the show log is in format {found}"),
        }
    }
}

/// A line of a show's file that was passed over when it was read.
#[derive(Debug)]
pub struct BadLine {
    /// Its number, from 1 for the header.
    pub line: usize,
    /// Why it was passed over.
    pub why: LineError,
}

/// Why a line of a show's file is no event the show can take.
#[derive(Debug, thiserror::Error)]
pub enum LineError {
    /// It is not an event this version knows.
    #[error("not an event: {0}")]
    NotAnEvent(#[from] serde_json::Error),
    /// The plan it holds, an edit's, can't be read.
    #[error(transparent)]
    Plan(#[from] PlanError),
    /// The show can't take the event.
    #[error(transparent)]
    Refused(#[from] Refused),
}

/// What reading a show's file passed over. Empty for a file written whole.
#[derive(Debug, Default)]
#[must_use = "it says what the show lost"]
pub struct ReadReport {
    /// Lines that are not an event this show can take: garbled (an edit
    /// whose plan is damaged or newer included), or refused (an event
    /// after the end other than an answer, an edit or an answer in a show
    /// that runs no plan, or whose plan can't be read).
    pub bad: Vec<BadLine>,
    /// Whether the file ended partway through a line, as a crash while
    /// writing leaves it. That part is passed over. A last line that lost
    /// only its newline is whole, and read as the others are.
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
    /// Not in a log from before it was written: read as an empty stage.
    #[serde(default)]
    stage: Opening,
}

/// The first line of a show's file, as written.
#[derive(Serialize)]
struct HeaderOut<'a> {
    lantern_show: u32,
    id: &'a ShowId,
    started: SystemTime,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<&'a PlanRef>,
    stage: &'a Opening,
}

impl Show {
    /// Reads the show `id` from the bytes of its file. Lines that are not
    /// events it can take, and a last line cut off partway, are passed
    /// over and reported; only a missing or unreadable header, its plan
    /// included ([`ShowError::DamagedPlan`]), or a log or a plan in it a
    /// newer version wrote ([`ShowError::Newer`]), fails it.
    pub fn from_jsonl(id: &ShowId, bytes: &[u8]) -> Result<(Show, ReadReport), ShowError> {
        read(id, bytes).map(|(show, report, _)| (show, report))
    }

    /// The show as its file holds it: the header, then a line per event.
    pub fn to_jsonl(&self) -> Result<Vec<u8>, ShowError> {
        let mut out = line(&HeaderOut {
            lantern_show: SHOW_FORMAT_VERSION,
            id: self.id(),
            started: self.started(),
            plan: self.plan_ref(),
            stage: &self.opening,
        })
        .map_err(Refused::unwritable)?;
        for event in self.events() {
            out.extend(line(event).map_err(Refused::unwritable)?);
        }
        Ok(out)
    }
}

/// The show `id` in `bytes`, its file's; what was passed over; and how many
/// bytes of whole lines there are: the rest is a line cut off partway. A
/// last line that is all there but its newline is whole. A plan that makes
/// it refused, the header's or one a newer version saved, is refused once
/// the rest of the log is read (ADR 11).
fn read(id: &ShowId, bytes: &[u8]) -> Result<(Show, ReadReport, usize), ShowError> {
    let ended = bytes
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |at| at + 1);
    let whole = match serde_json::from_slice::<IgnoredAny>(&bytes[ended..]) {
        Ok(_) => bytes.len(),
        Err(_) => ended,
    };
    let mut report = ReadReport {
        torn: whole < bytes.len(),
        ..ReadReport::default()
    };
    let mut lines = bytes[..whole].split(|b| *b == b'\n').enumerate();
    let Some((_, first)) = lines.next().filter(|_| whole > 0) else {
        return Err(ShowError::NotAShow {
            id: id.clone(),
            why: "it has no whole first line".to_owned(),
        });
    };
    let (header, unread) = parse_header(id, first)?;
    let mut newer_edit = None;
    let mut show = Show::with_id(header.id, header.started, header.plan, header.stage);
    for (index, line) in lines {
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match parse_event(line).and_then(|event| Ok(show.apply(event)?)) {
            Ok(()) => {}
            Err(why) => {
                if let LineError::Plan(PlanError::UnknownVersion { found, .. }) = why {
                    newer_edit.get_or_insert(found);
                }
                report.bad.push(BadLine {
                    line: index + 1,
                    why,
                });
            }
        }
    }
    let id = id.clone();
    let found = match (unread, newer_edit) {
        (None, None) => return Ok((show, report, whole)),
        (Some(PlanError::UnknownVersion { found, .. }), _) | (None, Some(found)) => found,
        (Some(why), _) => {
            let read = Box::new((show, report));
            return Err(ShowError::DamagedPlan { id, why, read });
        }
    };
    Err(ShowError::Newer {
        id,
        found: Format::Plan(found),
        read: Some(Box::new((show, report))),
    })
}

/// The header on `line`, and why its plan can't be read, where it can't:
/// the header is then read without it.
fn parse_header(id: &ShowId, line: &[u8]) -> Result<(Header, Option<PlanError>), ShowError> {
    let not = |why: String| ShowError::NotAShow {
        id: id.clone(),
        why,
    };
    let mut saved: Value = serde_json::from_slice(line).map_err(|e| not(e.to_string()))?;
    let Some(format) = saved.get("lantern_show") else {
        return Err(not("its first line is not a show's header".to_owned()));
    };
    let format = format
        .as_u64()
        .ok_or_else(|| not("its format is not a number".to_owned()))?;
    if format == 0 {
        return Err(not("its format is 0, which no show has".to_owned()));
    }
    if format > u64::from(SHOW_FORMAT_VERSION) {
        return Err(ShowError::Newer {
            id: id.clone(),
            found: Format::Log(format),
            read: None,
        });
    }
    let plan = saved.pointer("/plan/plan").map(Plan::from_saved);
    let plan = plan.transpose();
    if plan.is_err() {
        saved["plan"] = Value::Null;
    }
    let mut header: Header = serde_json::from_value(saved).map_err(|e| not(e.to_string()))?;
    if header.id != *id {
        return Err(not(format!("its header names show {}", header.id)));
    }
    let unread = match plan {
        Ok(plan) => {
            if let Some((of, plan)) = header.plan.as_mut().zip(plan) {
                of.plan = plan;
            }
            None
        }
        Err(why) => Some(why),
    };
    Ok((header, unread))
}

/// The event on `line`, an edit's plan read as a plan file is.
pub(super) fn parse_event(line: &[u8]) -> Result<ShowEvent, LineError> {
    /// Only an edit's plan: the other lines are many, and hold none.
    #[derive(Deserialize)]
    struct Saved {
        plan: Option<Value>,
    }
    let saved: Saved = serde_json::from_slice(line)?;
    let read = saved.plan.as_ref().map(Plan::from_saved).transpose()?;
    let mut event: ShowEvent = serde_json::from_slice(line)?;
    if let (EventKind::Edited { plan, .. }, Some(read)) = (&mut event.kind, read) {
        **plan = read;
    }
    Ok(event)
}

/// `value` as one line of JSON, with its newline.
pub(super) fn line(value: &impl Serialize) -> Result<Vec<u8>, serde_json::Error> {
    let mut out = serde_json::to_vec(value)?;
    out.push(b'\n');
    Ok(out)
}

/// A show being recorded to its file: the only way events reach the file.
/// Each event is written as a whole line and flushed to the disk before the
/// show takes it, so the show and its file never disagree. It holds a lock
/// on the show while it lives, so no other recording writes the same show.
///
/// A recording can also be kept in memory only ([`unkept`](Self::unkept)):
/// a run nobody needs to pick up again, such as one before a service
/// starts, or one whose file could no longer be written.
#[derive(Debug)]
pub struct Recording {
    show: Show,
    /// The file, while the show is kept in one.
    kept: Option<Kept>,
}

/// The file a recording writes, and its lock.
#[derive(Debug)]
struct Kept {
    file: File,
    /// The show's lock file, locked while the recording lives.
    _lock: File,
    path: PathBuf,
    /// How long the file is: where the next line goes.
    len: u64,
}

impl Recording {
    /// Records `show` in memory only, with no file: each event is checked
    /// and kept as its line would read back, as one kept in a file is.
    pub fn unkept(show: Show) -> Recording {
        Recording { show, kept: None }
    }

    /// The show, as recorded so far.
    pub fn show(&self) -> &Show {
        &self.show
    }

    /// The file it writes; `None` for one kept in memory only.
    pub fn path(&self) -> Option<&Path> {
        self.kept.as_ref().map(|kept| kept.path.as_path())
    }

    /// Whether it writes a file.
    pub fn is_kept(&self) -> bool {
        self.kept.is_some()
    }

    /// Stops writing the file, and lets go of its lock: what is recorded
    /// from here on is kept in memory only. The file keeps what was
    /// written, as a crash would leave it.
    pub fn into_unkept(self) -> Recording {
        Recording::unkept(self.show)
    }

    /// Records that `kind` happened at `at`: writes it to the end of the
    /// file, flushes it to the disk, and then folds it into the show, as
    /// its line reads back. Refused, with [`ShowError::Refused`], once the
    /// show has ended (but for an answer), for an edit (recorded with [`edit`](Self::edit)
    /// instead), and for what can't be written (a time before 1970). Where
    /// the write fails, the file is cut back to how it was and the show is
    /// unchanged.
    ///
    /// Events are kept in the order recorded, whatever their times say.
    pub fn record(&mut self, at: SystemTime, kind: EventKind) -> Result<&ShowEvent, ShowError> {
        let prepared = self.show.prepare(ShowEvent { at, kind })?;
        self.keep(prepared)
    }

    /// Records that `command` changed the service's copy of the plan at
    /// `at`: an [`EventKind::Edited`] holding the command and the copy it
    /// makes, kept as [`record`](Self::record) keeps an event. Refused
    /// once the show has ended, where it runs no plan, where the copy
    /// refuses the command, and for what can't be written.
    pub fn edit(&mut self, at: SystemTime, command: PlanCommand) -> Result<&ShowEvent, ShowError> {
        let prepared = self.show.prepare_edit(at, command)?;
        self.keep(prepared)
    }

    /// Records that the service's copy of the plan was put back to `plan`
    /// at `at`, by an undo or a redo: an [`EventKind::Edited`] with no
    /// command, kept as [`record`](Self::record) keeps an event. Refused
    /// once the show has ended, where it runs no plan, and for what can't
    /// be written.
    pub fn restore(&mut self, at: SystemTime, plan: Plan) -> Result<&ShowEvent, ShowError> {
        let prepared = self.show.prepare_change(at, None, plan)?;
        self.keep(prepared)
    }

    /// Writes `prepared`'s line to the end of the file, if one is kept,
    /// flushes it to the disk, then folds its event into the show. Where
    /// the write fails, the file is cut back to how it was and the show is
    /// unchanged.
    fn keep(&mut self, Prepared { line, event }: Prepared) -> Result<&ShowEvent, ShowError> {
        if let Some(kept) = &mut self.kept {
            let written = kept
                .file
                .write_all(&line)
                .and_then(|()| kept.file.sync_data());
            if let Err(error) = written {
                let _ = kept.file.set_len(kept.len);
                let _ = kept.file.seek(SeekFrom::Start(kept.len));
                return Err(error.into());
            }
            kept.len += line.len() as u64;
        }
        Ok(self.show.commit(event))
    }
}

/// Locks the show `id` in `dir` for one recording, or says it is busy.
///
/// The lock is on a file of its own beside the show's, `<id>.lock`, never
/// on the show's file: where locks are enforced (Windows), a locked file
/// can't be read, and a show being recorded can still be read.
/// The lock file stays when the recording ends; only its lock goes. It is
/// opened only to read, so one that can't be written still locks.
///
/// A lock just let go can still be held for a moment by a program another
/// thread is starting, until that program starts, so a held lock is tried
/// a few more times before the show is said to be busy.
fn lock(dir: &Path, id: &ShowId) -> Result<File, ShowError> {
    let path = dir.join(format!("{id}.lock"));
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            drop(OpenOptions::new().append(true).create(true).open(&path)?);
            File::open(&path)?
        }
        Err(error) => return Err(error.into()),
    };
    for _ in 0..LOCK_TRIES {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) => std::thread::sleep(LOCK_WAIT),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
    }
    Err(ShowError::Busy(id.clone()))
}

/// How many times a held lock is tried.
const LOCK_TRIES: u32 = 10;
/// How long apart.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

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
    /// and starts recording it. Refused where the show has a file already.
    pub fn create(&self, show: Show) -> Result<Recording, ShowError> {
        let bytes = show.to_jsonl()?;
        std::fs::create_dir_all(&self.dir)?;
        let lock = lock(&self.dir, show.id())?;
        let path = self.path_of(show.id());
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(ShowError::Exists(show.id().clone()));
            }
            Err(error) => return Err(error.into()),
        };
        let written = file
            .write_all(&bytes)
            .and_then(|()| file.sync_all())
            .and_then(|()| sync_dir(&self.dir));
        if let Err(error) = written {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(error.into());
        }
        Ok(Recording {
            show,
            kept: Some(Kept {
                file,
                _lock: lock,
                path,
                len: bytes.len() as u64,
            }),
        })
    }

    /// Reads the show `id`, with what reading it passed over.
    pub fn open(&self, id: &ShowId) -> Result<(Show, ReadReport), ShowError> {
        let bytes =
            std::fs::read(self.path_of(id)).map_err(|why| ShowError::from(why).opening(id))?;
        let (show, report, _) = read(id, &bytes)?;
        Ok((show, report))
    }

    /// Reads the show `id` to go on recording it, as after a crash. A line
    /// cut off partway at the end of its file is cut away, and the next
    /// event goes after the last whole line, on a line of its own: a last
    /// line that lost only its newline gets it back first. Refused while
    /// another recording has it.
    pub fn resume(&self, id: &ShowId) -> Result<(Recording, ReadReport), ShowError> {
        self.reopen(id).map_err(|error| error.opening(id))
    }

    /// [`resume`](Self::resume), its I/O errors not yet naming the show.
    fn reopen(&self, id: &ShowId) -> Result<(Recording, ReadReport), ShowError> {
        let path = self.path_of(id);
        let mut file = OpenOptions::new().read(true).write(true).open(&path)?;
        let lock = lock(&self.dir, id)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let (show, report, whole) = read(id, &bytes)?;
        if whole < bytes.len() {
            file.set_len(whole as u64)?;
            file.sync_data()?;
        }
        file.seek(SeekFrom::Start(whole as u64))?;
        let mut len = whole as u64;
        if !bytes[..whole].ends_with(b"\n") {
            file.write_all(b"\n")?;
            file.sync_data()?;
            len += 1;
        }
        let recording = Recording {
            show,
            kept: Some(Kept {
                file,
                _lock: lock,
                path,
                len,
            }),
        };
        Ok((recording, report))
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

    /// Records the operator's `answer` about the changes the show `id`
    /// made to its copy of the plan, at `at`, at the end of its file: for
    /// a show no recording holds, as one that has ended. The show, with
    /// it. Refused while another recording has it.
    pub fn answer(&self, id: &ShowId, at: SystemTime, answer: Answer) -> Result<Show, ShowError> {
        let (mut recording, _) = self.resume(id)?;
        recording.record(at, answer.into())?;
        Ok(recording.show)
    }

    /// The show to go on with after a crash: the newest that hasn't ended
    /// and holds something to go on with. The one place that decides it: a
    /// caller offers what this finds, or nothing. How old it is doesn't
    /// matter, and one another Lantern is still recording is found all the
    /// same ([`resume`](Self::resume) says so), so no older show is taken
    /// for it.
    ///
    /// A show nothing was done in is passed over: nothing was on stage as
    /// it started, and nothing was put on, gone to or edited since. A file
    /// that can't be read as a show is passed over too, and said in
    /// [`Unfinished::skipped`] unless a newer show ended.
    ///
    /// Refused with [`ShowError::Newer`] or [`ShowError::DamagedPlan`]
    /// where the newest that may be the one is a show a newer version
    /// wrote, or one whose own plan is damaged, so no older show is offered
    /// in its place. Either is passed over where what was read of it has
    /// ended or holds nothing; one in a newer log format may be the one, as
    /// far as this version can read. Where a newer show ended, it isn't the
    /// last one: the search still stops there, and finds none.
    pub fn latest_unfinished(&self) -> Unfinished {
        let (mut skipped, mut empty) = (Vec::new(), None);
        // Whether a newer show has ended: what is older isn't the last one.
        let mut ended = false;
        let show = self.ids().and_then(|ids| {
            for id in ids {
                match self.open(&id) {
                    Ok(read) if holds_nothing(&read) => {
                        if !ended {
                            empty.get_or_insert(read.0);
                        }
                    }
                    Ok((show, _)) if !show.is_ended() => return Ok(Some(show)),
                    Ok(_) => ended = true,
                    Err(
                        ShowError::Newer {
                            read: Some(read), ..
                        }
                        | ShowError::DamagedPlan { read, .. },
                    ) if read.0.is_ended() || holds_nothing(&read) => ended |= read.0.is_ended(),
                    Err(refused @ (ShowError::Newer { .. } | ShowError::DamagedPlan { .. })) => {
                        return if ended { Ok(None) } else { Err(refused) };
                    }
                    Err(unreadable) if !ended => skipped.push(unreadable),
                    Err(_) => {}
                }
            }
            Ok(None)
        });
        Unfinished {
            show,
            skipped,
            empty,
        }
    }
}

/// What [`ShowStore::latest_unfinished`] found.
#[derive(Debug)]
#[must_use = "it says which shows couldn't be read"]
pub struct Unfinished {
    /// The show to go on with, if there is one, or why it can't be.
    pub show: Result<Option<Show>, ShowError>,
    /// Why each file passed over on the way to it, newest first, couldn't
    /// be read as a show. Only those newer than every show that ended: any
    /// of them may be the one cut short.
    pub skipped: Vec<ShowError>,
    /// The newest show passed over because nothing was done in it, where
    /// no newer one ended. There is nothing in it to go on with, but it
    /// names the plan that was about to run.
    pub empty: Option<Show>,
}

/// Whether nothing was done in a show, which so never ended. A line of its
/// log that couldn't be read counts as something; the stage going black
/// with nothing on it doesn't.
fn holds_nothing((show, report): &(Show, ReadReport)) -> bool {
    let mut events = show.events().iter();
    show.opening.resource.is_none()
        && events.all(|event| matches!(event.kind, EventKind::Black { .. }))
        && report.is_clean()
}

/// Flushes a folder's list of files to the disk, so a file just made in it
/// is there after a power cut. Only where a folder can be opened as a file.
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}
