//! Turning what a resource points to into something a webview can load:
//! a loopback HTTP server for every local file (pictures, rendered pages,
//! video and sound), YouTube's own player for YouTube, and PNG pages for
//! PDFs and office files (`pdftoppm`, after LibreOffice for anything that
//! isn't a PDF), cached by the file's path, size and time. Thumbnails are
//! the picture itself, YouTube's own, a video's frame (`ffmpeg`) or a
//! document's first page once rendered.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::fs::File;
use std::hash::{BuildHasher, DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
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

/// The longest `ffmpeg` may take to pull one frame.
const FRAME_PATIENCE: Duration = Duration::from_secs(20);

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
        Location::File(path) => Some(file_url(path)),
        Location::Url(url) => Some(url.clone()),
        Location::Inline(_) => None,
    }
}

/// The YouTube video id of a resource a source made for one
/// ([`lantern_source_link::youtube_video`]).
pub fn youtube_id(resource: &Resource) -> Option<&str> {
    resource.meta.get("youtube_id").map(String::as_str)
}

/// A small picture of `resource` for the dashboard's lists, if one is at
/// hand now; never waits. A local video's comes once [`grab_frame`] has
/// made it at [`frame_path`].
pub fn thumb_url(cache: &Path, resource: &Resource) -> Option<String> {
    let given = || resource.meta.get(Resource::THUMBNAIL).cloned();
    match (&resource.kind, &resource.location) {
        (Kind::Video, _) if youtube_id(resource).is_some() => given().or_else(|| {
            youtube_id(resource).map(|id| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"))
        }),
        (Kind::Image, Location::File(path)) => Some(file_url(path)),
        (Kind::Image, Location::Url(url)) => given().or_else(|| Some(url.clone())),
        (Kind::Video, Location::File(path)) => {
            let frame = frame_path(cache, path)?;
            frame.is_file().then(|| file_url(&frame))
        }
        (Kind::Document | Kind::Presentation, Location::File(path)) => cached_pages(cache, path)?
            .first()
            .map(|page| file_url(page)),
        _ => None,
    }
}

/// Where the thumbnail of the local video `path` is kept: a file that
/// changes gets another.
pub fn frame_path(cache: &Path, path: &Path) -> Option<PathBuf> {
    Some(
        cache
            .join("thumbs")
            .join(format!("{:016x}.jpg", file_key(path).ok()?)),
    )
}

/// Pulls one frame of the video `path` a second in, 240 wide, into
/// `frame`. Blocks for up to [`FRAME_PATIENCE`]: call it off the UI.
pub fn grab_frame(path: &Path, frame: &Path) -> Result<(), String> {
    if frame.is_file() {
        return Ok(());
    }
    let dir = frame.parent().ok_or("no folder for thumbnails")?;
    std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
    let part = frame.with_extension("part.jpg");
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-ss", "1", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", "scale=240:-2"])
        .arg(&part)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("ffmpeg: {err}"))?;
    let made = match finish(&mut ffmpeg, FRAME_PATIENCE) {
        Ok(status) if status.success() && part.is_file() => {
            std::fs::rename(&part, frame).map_err(|err| err.to_string())
        }
        Ok(_) => Err("ffmpeg couldn't read it".into()),
        Err(err) => Err(format!("ffmpeg: {err}")),
    };
    if made.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    made
}

/// Waits for `child` to end, killing it past `patience`.
fn finish(child: &mut Child, patience: Duration) -> Result<ExitStatus, String> {
    let started = Instant::now();
    loop {
        match child.try_wait().map_err(|err| err.to_string())? {
            Some(status) => return Ok(status),
            None if started.elapsed() > patience => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("it took too long".into());
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Whether `resource` is shown as pages rendered here.
pub fn is_paged(resource: &Resource) -> bool {
    matches!(resource.kind, Kind::Document | Kind::Presentation)
        && resource.location.as_path().is_some()
}

/// The URL a webview loads the local file `path` from: the loopback
/// server, or the asset protocol if the server couldn't start.
pub fn file_url(path: &Path) -> String {
    loopback_url(path).unwrap_or_else(|| asset_url(path))
}

/// What Tauri's `convertFileSrc` makes of `path`.
fn asset_url(path: &Path) -> String {
    let base = match cfg!(windows) {
        true => "http://asset.localhost/",
        false => "asset://localhost/",
    };
    format!("{base}{}", encode(&path.to_string_lossy(), false))
}

/// The loopback server local files are loaded from: WebKitGTK won't play
/// video and sound from the asset protocol, nor reliably show pictures.
struct Loopback {
    port: u16,
    /// Random per run, so only this app's webviews know the URLs.
    token: &'static str,
}

static LOOPBACK: OnceLock<Option<Loopback>> = OnceLock::new();

/// The files the loopback server may send, by the id in their URL. Only
/// files a resource points to are ever put here.
static SERVED: Mutex<BTreeMap<u64, PathBuf>> = Mutex::new(BTreeMap::new());

/// Connections being answered, and the most there may be.
static ANSWERING: AtomicUsize = AtomicUsize::new(0);
const MOST_ANSWERING: usize = 16;

/// How long a connection may sit without reading or being read: a paused
/// player's connection closes, and it asks again for the bytes it needs.
const IDLE: Duration = Duration::from_secs(30);

/// The longest request head read.
const HEAD_MAX: u64 = 16 * 1024;

/// The loopback URL of `path`, starting the server the first time;
/// `None` if it couldn't start.
fn loopback_url(path: &Path) -> Option<String> {
    let server = LOOPBACK.get_or_init(start).as_ref()?;
    let mut key = DefaultHasher::new();
    path.hash(&mut key);
    let id = key.finish();
    SERVED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(id)
        .or_insert_with(|| path.to_path_buf());
    Some(format!(
        "http://127.0.0.1:{}/m/{}/{id}",
        server.port, server.token
    ))
}

fn start() -> Option<Loopback> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let random = RandomState::new();
    let token: &'static str = format!(
        "{:016x}{:016x}",
        random.hash_one(std::process::id()),
        random.hash_one(std::time::SystemTime::now())
    )
    .leak();
    std::thread::Builder::new()
        .name("media-loopback".into())
        .spawn(move || accept(listener, token))
        .ok()?;
    Some(Loopback { port, token })
}

fn accept(listener: TcpListener, token: &'static str) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        if ANSWERING.fetch_add(1, Ordering::AcqRel) >= MOST_ANSWERING {
            ANSWERING.fetch_sub(1, Ordering::AcqRel);
            continue;
        }
        let spawned = std::thread::Builder::new().spawn(move || {
            let _ = answer(stream, token);
            ANSWERING.fetch_sub(1, Ordering::AcqRel);
        });
        if spawned.is_err() {
            ANSWERING.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// Which bytes of a file `len` long a `Range` header asks for, inclusive.
enum Span {
    Whole,
    Part(u64, u64),
    Unsatisfiable,
}

fn span(range: Option<&str>, len: u64) -> Span {
    let Some(spec) = range.and_then(|r| r.strip_prefix("bytes=")) else {
        return Span::Whole;
    };
    let Some((from, to)) = spec.split_once('-').filter(|_| !spec.contains(',')) else {
        return Span::Whole;
    };
    let last = len.saturating_sub(1);
    let (start, end) = match (from.trim().parse::<u64>(), to.trim()) {
        (Ok(start), "") => (start, last),
        (Ok(start), to) => match to.parse::<u64>() {
            Ok(end) => (start, end.min(last)),
            Err(_) => return Span::Whole,
        },
        (Err(_), to) if from.trim().is_empty() => match to.parse::<u64>() {
            Ok(suffix) => (len.saturating_sub(suffix), last),
            Err(_) => return Span::Whole,
        },
        _ => return Span::Whole,
    };
    match start < len && start <= end {
        true => Span::Part(start, end),
        false => Span::Unsatisfiable,
    }
}

/// Answers one request on `stream`, then closes it.
fn answer(mut stream: TcpStream, token: &str) -> std::io::Result<()> {
    stream.set_read_timeout(Some(IDLE))?;
    stream.set_write_timeout(Some(IDLE))?;
    let mut head = String::new();
    let mut reader = BufReader::new(stream.try_clone()?).take(HEAD_MAX);
    loop {
        let from = head.len();
        if reader.read_line(&mut head)? == 0 || head[from..].trim().is_empty() {
            break;
        }
    }
    let mut lines = head.lines();
    let mut words = lines.next().unwrap_or_default().split_whitespace();
    let (method, target) = (
        words.next().unwrap_or_default(),
        words.next().unwrap_or_default(),
    );
    let range = lines.find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("range")
            .then_some(value.trim())
    });
    let refuse = |stream: &mut TcpStream, status: &str, extra: &str| {
        stream.write_all(
            format!(
                "HTTP/1.1 {status}\r\nContent-Length: 0\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n{extra}\r\n"
            )
            .as_bytes(),
        )
    };
    let body = match method {
        "GET" => true,
        "HEAD" => false,
        _ => {
            return refuse(
                &mut stream,
                "405 Method Not Allowed",
                "Allow: GET, HEAD\r\n",
            );
        }
    };
    let route = target.split('?').next().unwrap_or_default();
    let Some((given, id)) = route
        .strip_prefix("/m/")
        .and_then(|rest| rest.split_once('/'))
    else {
        return refuse(&mut stream, "404 Not Found", "");
    };
    let same = given.len() == token.len()
        && given
            .bytes()
            .zip(token.bytes())
            .fold(0, |diff, (a, b)| diff | (a ^ b))
            == 0;
    if !same {
        return refuse(&mut stream, "403 Forbidden", "");
    }
    let path = id.parse::<u64>().ok().and_then(|id| {
        let served = SERVED.lock().unwrap_or_else(PoisonError::into_inner);
        served.get(&id).cloned()
    });
    let Some(path) = path else {
        return refuse(&mut stream, "404 Not Found", "");
    };
    let Ok(mut file) = File::open(&path) else {
        return refuse(&mut stream, "404 Not Found", "");
    };
    let len = file.metadata()?.len();
    let (status, start, count, extra) = match span(range, len) {
        Span::Whole => ("200 OK", 0, len, String::new()),
        Span::Part(start, end) => (
            "206 Partial Content",
            start,
            end - start + 1,
            format!("Content-Range: bytes {start}-{end}/{len}\r\n"),
        ),
        Span::Unsatisfiable => {
            let extra = format!("Content-Range: bytes */{len}\r\n");
            return refuse(&mut stream, "416 Range Not Satisfiable", &extra);
        }
    };
    stream.write_all(
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {count}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n{extra}\r\n",
            mime(&path)
        )
        .as_bytes(),
    )?;
    if body {
        file.seek(SeekFrom::Start(start))?;
        std::io::copy(&mut file.take(count), &mut stream)?;
    }
    Ok(())
}

/// The media type of `path`, by its extension.
fn mime(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "ogg" | "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "oga" | "opus" => "audio/ogg",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    }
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
    Ok(cache
        .join("pages")
        .join(format!("{:016x}", file_key(path)?)))
}

/// `path` with its size and time, hashed: what a cached rendering of it
/// is kept under.
fn file_key(path: &Path) -> std::io::Result<u64> {
    let meta = std::fs::metadata(path)?;
    let mut key = DefaultHasher::new();
    (path, meta.len(), meta.modified().ok()).hash(&mut key);
    Ok(key.finish())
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
    finish(&mut office, PATIENCE).map_err(|err| format!("LibreOffice: {err}"))?;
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

    #[test]
    fn thumbnails_come_from_what_is_at_hand_and_never_wait() {
        use lantern_engine::{ResourceId, SourceId};
        let dir = std::env::temp_dir().join(format!("lantern-thumbs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        std::fs::write(&clip, b"not a video").unwrap();
        let source = SourceId::new("t").unwrap();
        let at = |kind, location| Resource::new(ResourceId::new(&source, "r"), "R", kind, location);
        let url = |text: &str| Location::Url(text.into());
        let video = at(Kind::Video, Location::File(clip.clone()));
        let cases = [
            (
                at(Kind::Video, url("https://youtu.be/abc")).with_meta("youtube_id", "abc"),
                Some("https://i.ytimg.com/vi/abc/mqdefault.jpg"),
            ),
            (
                at(Kind::Image, url("https://x/big.jpg"))
                    .with_meta(Resource::THUMBNAIL, "https://x/small.jpg"),
                Some("https://x/small.jpg"),
            ),
            (
                at(Kind::Image, url("https://x/big.jpg")),
                Some("https://x/big.jpg"),
            ),
            (at(Kind::Audio, Location::File(clip.clone())), None),
            (video.clone(), None),
        ];
        for (resource, thumb) in cases {
            assert_eq!(
                thumb_url(&dir, &resource).as_deref(),
                thumb,
                "{:?}",
                resource.kind
            );
        }
        let frame = frame_path(&dir, &clip).unwrap();
        std::fs::create_dir_all(frame.parent().unwrap()).unwrap();
        std::fs::write(&frame, b"jpg").unwrap();
        assert!(thumb_url(&dir, &video).is_some(), "a pulled frame shows");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loopback_serves_byte_ranges_only_to_holders_of_the_token() {
        let dir = std::env::temp_dir().join(format!("lantern-media-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        std::fs::write(&clip, b"0123456789").unwrap();
        let url = loopback_url(&clip).unwrap();
        let (port, route) = url["http://127.0.0.1:".len()..].split_once('/').unwrap();
        let ask = |route: &str, range: &str| {
            let mut stream =
                TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
            write!(stream, "GET /{route} HTTP/1.1\r\nHost: x\r\n{range}\r\n").unwrap();
            let mut reply = String::new();
            stream.read_to_string(&mut reply).unwrap();
            reply
        };
        let part = ask(route, "Range: bytes=2-5\r\n");
        assert!(part.starts_with("HTTP/1.1 206"), "{part}");
        assert!(part.contains("Content-Range: bytes 2-5/10\r\n"), "{part}");
        assert!(part.contains("Content-Type: video/mp4\r\n"), "{part}");
        assert!(part.ends_with("\r\n\r\n2345"), "{part}");
        let forged = route.replacen(&route[2..6], "zzzz", 1);
        assert!(ask(&forged, "").starts_with("HTTP/1.1 403"));
        let unknown = format!("{}/1", route.rsplit_once('/').unwrap().0);
        assert!(ask(&unknown, "").starts_with("HTTP/1.1 404"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
