//! A file Lantern reads as it starts and later writes over: the one owner of
//! the rule that what it can't tell is its own stays as it is.

use std::io::{Error, ErrorKind};
use std::path::PathBuf;

use lantern_engine::{FileStamp, write_whole};

use crate::Saving;

/// The file, as Lantern last read or wrote it.
#[derive(Debug, Clone, PartialEq)]
pub struct GuardedFile {
    pub path: PathBuf,
    /// Why it couldn't be read, until it is written again.
    pub unreadable: Option<String>,
    stamp: FileStamp,
}

/// Why a file wasn't written, in words for the operator.
#[derive(Debug)]
pub enum WriteError {
    /// It couldn't be read, or changed outside Lantern: trying again won't help.
    Refused(String),
    /// The write failed, as on a full disk: another may not.
    Io(String),
}

impl From<WriteError> for String {
    fn from(err: WriteError) -> String {
        match err {
            WriteError::Refused(why) | WriteError::Io(why) => why,
        }
    }
}

impl GuardedFile {
    /// The file at `path` and what `parse` makes of its text: the default if
    /// it isn't there or can't be read.
    pub fn read<T: Default>(
        path: PathBuf,
        parse: impl FnOnce(&str) -> Result<T, String>,
    ) -> (GuardedFile, T) {
        let mut stamp = FileStamp::MISSING;
        let read = match std::fs::read_to_string(&path) {
            Ok(text) => {
                stamp = FileStamp::of(text.as_bytes());
                parse(&text)
            }
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(T::default()),
            Err(err) => Err(err.to_string()),
        };
        let (held, unreadable) = match read {
            Ok(held) => (held, None),
            Err(error) => (T::default(), Some(error)),
        };
        let file = GuardedFile {
            path,
            unreadable,
            stamp,
        };
        (file, held)
    }

    /// Writes `bytes` to the file. Refused over one that couldn't be read or
    /// that changed outside Lantern since: what it holds would be lost. One
    /// that is gone is written again.
    pub fn write(&mut self, _: &Saving, bytes: &[u8]) -> Result<(), WriteError> {
        let path = self.path.display();
        let failed = |err: Error| WriteError::Io(format!("{path}: {err}"));
        let now = FileStamp::read(&self.path);
        if !matches!(now, Ok(FileStamp::MISSING)) {
            if let Some(error) = &self.unreadable {
                return Err(WriteError::Refused(format!(
                    "not saved, because {path} couldn't be read: fix it, then restart Lantern: {error}"
                )));
            }
            if now.map_err(failed)? != self.stamp {
                return Err(WriteError::Refused(format!(
                    "not saved, because {path} was changed outside Lantern: restart Lantern to read it"
                )));
            }
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(failed)?;
        }
        self.stamp = write_whole(&self.path, bytes).map_err(failed)?;
        self.unreadable = None;
        Ok(())
    }
}
