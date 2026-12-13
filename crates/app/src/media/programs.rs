//! The programs Lantern starts: `pdftoppm`, LibreOffice, `yt-dlp`, a
//! shell for the operator's own commands.
//!
//! The Windows download carries poppler in a `poppler` folder beside
//! `lantern.exe`, and a program can be dropped next to it (`yt-dlp.exe`):
//! those are used before any on the `PATH`. And there, a program started
//! from a window app gets no console window of its own.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// The folders beside Lantern a program is looked for in, in order.
const BESIDE: [&str; 2] = ["", "poppler"];

/// Windows' `CREATE_NO_WINDOW`: the program runs without a console.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A command that starts `name`: the copy beside Lantern when there is
/// one, else whatever the `PATH` finds.
pub fn command(name: &str) -> Command {
    let here = std::env::current_exe().ok();
    quiet(Command::new(find(
        name,
        here.as_deref().and_then(Path::parent),
    )))
}

/// Opens `url` in the operator's browser, and doesn't wait for it.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut command = {
        // `start`'s first quoted word is a window title, hence the "".
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]).arg(url);
        quiet(command)
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = Command::new("open");
        command.arg(url);
        command
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = {
        let mut command = Command::new("xdg-open");
        command.arg(url);
        command
    };
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("can't open the browser: {err}"))
}

/// Runs `command` to its end and keeps what it printed, as
/// [`Command::output`] does, but kills it once `stuck` says it has gone
/// too long without getting anywhere: `None` then. A program reading a
/// file that has stopped answering (a share gone to sleep) can wait on
/// it for good. What it prints is read as it comes, so a long run of
/// warnings can't fill its pipe and stop it.
pub fn run(
    mut command: Command,
    mut stuck: impl FnMut() -> bool,
) -> std::io::Result<Option<Output>> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let mut nap = Duration::from_millis(1);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if stuck() {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        std::thread::sleep(nap);
        nap = (nap * 2).min(Duration::from_millis(50));
    };
    Ok(Some(Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    }))
}

/// Reads `pipe` to its end on a thread of its own.
fn drain(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    })
}

/// `command`, with no console window of its own on Windows.
pub fn quiet(command: Command) -> Command {
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt;
        let mut command = command;
        command.creation_flags(CREATE_NO_WINDOW);
        command
    };
    command
}

/// `name` in one of the [`BESIDE`] folders of `dir`, or just `name`.
fn find(name: &str, dir: Option<&Path>) -> PathBuf {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    dir.into_iter()
        .flat_map(|dir| BESIDE.map(|folder| dir.join(folder).join(&file)))
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(name: &str) -> String {
        format!("{name}{}", std::env::consts::EXE_SUFFIX)
    }

    #[test]
    fn a_program_beside_lantern_or_in_its_poppler_folder_comes_before_the_path() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            find("pdftoppm", Some(dir.path())),
            PathBuf::from("pdftoppm")
        );
        assert_eq!(find("pdftoppm", None), PathBuf::from("pdftoppm"));

        std::fs::create_dir(dir.path().join("poppler")).unwrap();
        let poppler = dir.path().join("poppler").join(exe("pdftoppm"));
        std::fs::write(&poppler, "").unwrap();
        assert_eq!(find("pdftoppm", Some(dir.path())), poppler);

        let beside = dir.path().join(exe("pdftoppm"));
        std::fs::write(&beside, "").unwrap();
        assert_eq!(find("pdftoppm", Some(dir.path())), beside);
        assert_eq!(find("yt-dlp", Some(dir.path())), PathBuf::from("yt-dlp"));
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_stops_getting_anywhere_is_stopped() {
        let started = std::time::Instant::now();
        let mut hangs = Command::new("sleep");
        hangs.arg("30");
        let ran = run(hangs, || started.elapsed() > Duration::from_millis(200)).unwrap();
        assert!(ran.is_none(), "given up on");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "not waited for: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_full_path_is_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let soffice = r"C:\Program Files\LibreOffice\program\soffice.exe";
        assert_eq!(find(soffice, Some(dir.path())), PathBuf::from(soffice));
    }
}
