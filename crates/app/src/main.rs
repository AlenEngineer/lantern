//! The `lantern` binary.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

const USAGE: &str = "\
Usage: lantern [OPTION]

With no option, opens the dashboard.

Options:
  -h, --help     Print this help
  -V, --version  Print the version

Environment:
  LANTERN_CONFIG  The config file to use instead of the default";

/// What the command line asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    Run,
    Help,
    Version,
}

/// What `args`, without the program's name, ask for: the first option when
/// there are several. An argument Lantern doesn't know is the error.
fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Ask, OsString> {
    let mut ask = Ask::Run;
    for arg in args {
        let asked = match arg.to_str() {
            Some("-h" | "--help") => Ask::Help,
            Some("-V" | "--version") => Ask::Version,
            _ => return Err(arg),
        };
        if ask == Ask::Run {
            ask = asked;
        }
    }
    Ok(ask)
}

/// Prints `text` and a newline. A reader that closed the pipe early, as in
/// `lantern --help | head -1`, has what it wanted: only another failure to
/// write is one.
fn print(text: &str) -> ExitCode {
    let mut out = io::stdout().lock();
    match writeln!(out, "{text}").and_then(|()| out.flush()) {
        Err(err) if err.kind() != io::ErrorKind::BrokenPipe => {
            eprintln!("lantern: can't write to the output: {err}");
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}

/// Reads the arguments before anything else: only a plain `lantern` may
/// reach the config, the data folder or the desktop.
fn main() -> ExitCode {
    match parse_args(std::env::args_os().skip(1)) {
        Ok(Ask::Run) => {
            lantern_app::run();
            ExitCode::SUCCESS
        }
        Ok(Ask::Help) => print(USAGE),
        Ok(Ask::Version) => print(concat!("lantern ", env!("CARGO_PKG_VERSION"))),
        Err(arg) => {
            eprintln!("lantern: unknown argument `{}`, try --help", arg.display());
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_command_line_runs_the_app() {
        let cases: [(&[&str], Result<Ask, &str>); 8] = [
            (&[], Ok(Ask::Run)),
            (&["--help"], Ok(Ask::Help)),
            (&["-h"], Ok(Ask::Help)),
            (&["--version"], Ok(Ask::Version)),
            (&["-V"], Ok(Ask::Version)),
            (&["--version", "--help"], Ok(Ask::Version)),
            (&["plan.json"], Err("plan.json")),
            (&["--version", "--nope"], Err("--nope")),
        ];
        for (args, asked) in cases {
            let parsed = parse_args(args.iter().map(OsString::from));
            assert_eq!(parsed, asked.map_err(OsString::from), "{args:?}");
        }
    }
}
