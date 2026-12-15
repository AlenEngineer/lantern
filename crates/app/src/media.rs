//! Turning what a resource points to into something a webview can load:
//! asset-protocol URLs for files, YouTube's own player for YouTube, and
//! PNG pages for PDFs and office files (`pdftoppm`, after LibreOffice for
//! anything that isn't a PDF), cached by the file's path, size and time.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use lantern_engine::{Kind, Location, Resource};

/// What tells a folder of pages is whole: written after the last page.
const DONE: &str = "done";

/// The longest LibreOffice may take: it has been seen to wait forever on
/// a file it can't read.
const PATIENCE: Duration = Duration::from_secs(180);

/// One LibreOffice at a time: two sharing a profile, the second leaves at
/// once having done nothing.
static CONVERTING: Mutex<()> = Mutex::new(());

/// Where LibreOffice is looked for, in order.
const OFFICE: [&str; 4] = [
    "soffice",
    "libreoffice",
    "/Applications/LibreOffice.app/Contents/MacOS/soffice",
    r"C:\Program Files\LibreOffice\program\soffice.exe",
];

/// The URL the webviews load `resource` from, if they load it at all:
/// inline text and clocks are drawn, not loaded.
pub fn src(resource: &Resource) -> Option<String> {
    if let Some(id) = youtube_id(resource) {
        return Some(format!(
            "https://www.youtube-nocookie.com/embed/{id}?enablejsapi=1&playsinline=1"
        ));
    }
    match &resource.location {
        Location::File(path) => Some(asset_url(path)),
        Location::Url(url) => Some(url.clone()),
        Location::Inline(_) => None,
    }
}

/// The YouTube video id of a resource a source made for one
/// ([`lantern_source_link::youtube_video`]).
pub fn youtube_id(resource: &Resource) -> Option<&str> {
    resource.meta.get("youtube_id").map(String::as_str)
}

/// Whether `resource` is shown as pages rendered here.
pub fn is_paged(resource: &Resource) -> bool {
    matches!(resource.kind, Kind::Document | Kind::Presentation)
        && resource.location.as_path().is_some()
}

/// What Tauri's `convertFileSrc` makes of `path`.
pub fn asset_url(path: &Path) -> String {
    let base = match cfg!(windows) {
        true => "http://asset.localhost/",
        false => "asset://localhost/",
    };
    format!("{base}{}", encode(&path.to_string_lossy(), false))
}

/// `text` percent-encoded as `encodeURIComponent` does, keeping `/` when
/// `keep_slash`.
fn encode(text: &str, keep_slash: bool) -> String {
    text.bytes().fold(String::new(), |mut out, b| {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' => {
                out.push(b as char)
            }
            b'*' | b'\'' | b'(' | b')' => out.push(b as char),
            b'/' if keep_slash => out.push('/'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
        out
    })
}

/// The folder under `cache` for the pages of `path`: a file that changes
/// gets another.
fn folder(cache: &Path, path: &Path) -> std::io::Result<PathBuf> {
    let meta = std::fs::metadata(path)?;
    let mut key = DefaultHasher::new();
    (path, meta.len(), meta.modified().ok()).hash(&mut key);
    Ok(cache.join("pages").join(format!("{:016x}", key.finish())))
}

/// The pages of `path` already rendered, in order; `None` until they all are.
pub fn cached_pages(cache: &Path, path: &Path) -> Option<Vec<PathBuf>> {
    let dir = folder(cache, path).ok()?;
    dir.join(DONE).is_file().then(|| pages_in(&dir))
}

fn pages_in(dir: &Path) -> Vec<PathBuf> {
    let mut pages: Vec<(u32, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_stem()?.to_str()?;
            let n = name.strip_prefix("page-")?.parse().ok()?;
            (path.extension()? == "png").then_some((n, path))
        })
        .collect();
    pages.sort();
    pages.into_iter().map(|(_, path)| path).collect()
}

/// Renders every page of `path` as a PNG 1920 wide, through LibreOffice
/// first for anything but a PDF. Blocks for seconds: call it off the UI.
pub fn render_pages(cache: &Path, path: &Path) -> Result<Vec<PathBuf>, String> {
    let fail = |err: &dyn std::fmt::Display| format!("{}: {err}", path.display());
    let dir = folder(cache, path).map_err(|err| fail(&err))?;
    if dir.join(DONE).is_file() {
        return Ok(pages_in(&dir));
    }
    std::fs::create_dir_all(&dir).map_err(|err| fail(&err))?;
    let is_pdf = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
    let pdf = match is_pdf {
        true => path.to_path_buf(),
        false => to_pdf(path, &dir, cache).map_err(|err| fail(&err))?,
    };
    let output = Command::new("pdftoppm")
        .args(["-png", "-scale-to-x", "1920", "-scale-to-y", "-1"])
        .arg(&pdf)
        .arg(dir.join("page"))
        .stdin(Stdio::null())
        .output()
        .map_err(|err| fail(&format!("pdftoppm: {err}")))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(fail(&format!("pdftoppm couldn't read it: {}", said.trim())));
    }
    std::fs::write(dir.join(DONE), b"").map_err(|err| fail(&err))?;
    let pages = pages_in(&dir);
    match pages.is_empty() {
        true => Err(fail(&"it has no pages")),
        false => Ok(pages),
    }
}

/// An office file as `deck.pdf` in `dir`, by LibreOffice with a profile
/// of its own, so it never meets one the operator has open.
fn to_pdf(path: &Path, dir: &Path, cache: &Path) -> Result<PathBuf, String> {
    let pdf = dir.join("deck.pdf");
    let _one = CONVERTING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if pdf.is_file() {
        return Ok(pdf);
    }
    let profile = format!(
        "file://{}",
        encode(&cache.join("profile").to_string_lossy(), true)
    );
    let mut office = OFFICE
        .iter()
        .find_map(|program| {
            Command::new(program)
                .arg(format!("-env:UserInstallation={profile}"))
                .args([
                    "--headless",
                    "--norestore",
                    "--convert-to",
                    "pdf",
                    "--outdir",
                ])
                .arg(dir)
                .arg(path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .ok()
        })
        .ok_or("showing this file needs LibreOffice, and it isn't installed")?;
    let started = Instant::now();
    loop {
        match office.try_wait().map_err(|err| err.to_string())? {
            Some(_) => break,
            None if started.elapsed() > PATIENCE => {
                let _ = office.kill();
                let _ = office.wait();
                return Err("LibreOffice took too long to read it".into());
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    // It names the PDF after the file, and leaves with success having
    // written nothing when it couldn't read it.
    let made = std::fs::read_dir(dir)
        .map_err(|err| err.to_string())?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .find(|file| file.extension().is_some_and(|ext| ext == "pdf"));
    let Some(made) = made else {
        let mut said = String::new();
        if let Some(mut stderr) = office.stderr.take() {
            let _ = stderr.read_to_string(&mut said);
        }
        return Err(format!("LibreOffice couldn't read it {}", said.trim()));
    };
    std::fs::rename(&made, &pdf).map_err(|err| err.to_string())?;
    Ok(pdf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_are_encoded_as_convert_file_src_does() {
        if cfg!(windows) {
            return;
        }
        assert_eq!(
            asset_url(Path::new("/home/ana/Mis vídeos/a&b.mp4")),
            "asset://localhost/%2Fhome%2Fana%2FMis%20v%C3%ADdeos%2Fa%26b.mp4"
        );
    }
}
