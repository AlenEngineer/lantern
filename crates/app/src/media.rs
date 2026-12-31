//! Turning what a resource points to into something a webview can load:
//! a loopback HTTP server for every local file (pictures, rendered pages,
//! video and sound) and for the page YouTube's own player is on (`/yt/`),
//! and PNG pages for PDFs and office files (`pdftoppm`, after LibreOffice
//! for anything that isn't a PDF), cached by the file's path, size and
//! time. Thumbnails are YouTube's own, or a local file's, made when a webview first asks the
//! loopback server for it (`/t/`): a small picture as it is, a big one or
//! a video's frame scaled by `ffmpeg`, a page of a PDF (`pdftoppm`), a deck's
//! own thumbnail, or a page of either once rendered. The page is the file's
//! first, or the one opened out of it as a step of its own.

use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::hash::{BuildHasher, DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, OnceLock, PoisonError};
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

/// The longest `ffmpeg` or `pdftoppm` may take to make one thumbnail.
const FRAME_PATIENCE: Duration = Duration::from_secs(20);

/// The longest `unzip` may take to pull a deck's own thumbnail.
const UNZIP_PATIENCE: Duration = Duration::from_secs(2);

/// How wide a thumbnail is made.
const THUMB_WIDTH: u32 = 320;

/// A picture this small is its own thumbnail.
const SMALL_PICTURE: u64 = 150_000;

/// The most thumbnails made at once.
const MOST_THUMBING: usize = 4;

/// Where LibreOffice is looked for, in order.
const OFFICE: [&str; 4] = [
    "soffice",
    "libreoffice",
    "/Applications/LibreOffice.app/Contents/MacOS/soffice",
    r"C:\Program Files\LibreOffice\program\soffice.exe",
];

/// Why the stage can't show `resource`, whatever it loads, if it can't. The
/// one place that says so: the engine doesn't know what a stage can show.
pub fn unshowable(resource: &Resource) -> Option<String> {
    (resource.kind == Kind::Web).then(|| "web pages can't be shown on the stage yet".to_string())
}

/// The URL the webviews load `resource` from, if they load it at all:
/// inline text and clocks are drawn, not loaded, and what is
/// [`unshowable`] is neither.
pub fn src(resource: &Resource) -> Option<String> {
    if unshowable(resource).is_some() {
        return None;
    }
    // Without the server its link is left, which the stage says it can't play.
    if let Some(page) = youtube_id(resource).and_then(player_url) {
        return Some(page);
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

/// The picture YouTube keeps of a YouTube video, which a monitor shows in
/// place of the player; `None` for anything else.
pub fn youtube_thumb(resource: &Resource) -> Option<String> {
    let id = youtube_id(resource)?;
    let given = resource.meta.get(Resource::THUMBNAIL).cloned();
    given.or_else(|| Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")))
}

/// A small picture of `resource` for the dashboard's lists; never waits.
/// A local file's is a loopback URL the server makes the picture for the
/// first time it is asked ([`thumbnail`]), the same URL for the same file
/// everywhere, so a webview loads it once.
pub fn thumb_url(cache: &Path, resource: &Resource) -> Option<String> {
    let given = || resource.meta.get(Resource::THUMBNAIL).cloned();
    match (&resource.kind, &resource.location) {
        (Kind::Video, _) if youtube_id(resource).is_some() => youtube_thumb(resource),
        (Kind::Image, Location::Url(url)) => given().or_else(|| Some(url.clone())),
        (_, Location::File(path)) => {
            let thumb = Thumb::of(resource)?;
            THUMB_CACHE.get_or_init(|| cache.to_path_buf());
            match served_url(path, Some(thumb), "t") {
                Some(url) => Some(url),
                // Without the server, only what is at hand.
                None => match thumb {
                    Thumb::Image => Some(asset_url(path)),
                    Thumb::Video => None,
                    Thumb::Pages(page) => shown_pages(cache, path, page)?
                        .first()
                        .map(|page| asset_url(page)),
                },
            }
        }
        _ => None,
    }
}

/// What a local file's thumbnail is made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Thumb {
    Image,
    Video,
    /// The first of its pages, or the one opened out of it
    /// ([`Resource::page_of`]).
    Pages(Option<usize>),
}

impl Thumb {
    fn of(resource: &Resource) -> Option<Thumb> {
        match resource.kind {
            Kind::Image => Some(Thumb::Image),
            Kind::Video => Some(Thumb::Video),
            Kind::Document | Kind::Presentation => Some(Thumb::Pages(resource.page_of())),
            _ => None,
        }
    }

    /// The page opened out of its file that it is of, if it is of one.
    fn page(self) -> Option<usize> {
        match self {
            Thumb::Pages(page) => page,
            Thumb::Image | Thumb::Video => None,
        }
    }
}

/// The cache folder thumbnails are kept under, from the first
/// [`thumb_url`].
static THUMB_CACHE: OnceLock<PathBuf> = OnceLock::new();

/// Where the thumbnail made of `path`, or of the page `page` of it, is
/// kept: a file that changes gets another.
fn frame_path(cache: &Path, path: &Path, page: Option<usize>) -> Option<PathBuf> {
    let page = page.map_or_else(String::new, |n| format!("-page{}", n + 1));
    let name = format!("{:016x}{page}.jpg", file_key(path).ok()?);
    Some(cache.join("thumbs").join(name))
}

/// The file to send as the thumbnail of `path`, making it the first time:
/// `None` if it can't be made. One thumbnail is made once however many
/// ask for it at once, at most [`MOST_THUMBING`] at a time, and one that
/// failed isn't tried again this run. Blocks while it is made.
fn thumbnail(cache: &Path, path: &Path, thumb: Thumb) -> Option<PathBuf> {
    if thumb == Thumb::Image && std::fs::metadata(path).ok()?.len() <= SMALL_PICTURE {
        return Some(path.to_path_buf());
    }
    if let Thumb::Pages(page) = thumb
        && let Some(pages) = shown_pages(cache, path, page)
    {
        return pages.into_iter().next();
    }
    let made = frame_path(cache, path, thumb.page())?;
    let original = (thumb == Thumb::Image).then(|| path.to_path_buf());
    if made.is_file() {
        return Some(made);
    }
    let one = {
        let mut making = lock(&MAKING);
        if making.failed.contains(&made) {
            return original;
        }
        making.busy.entry(made.clone()).or_default().clone()
    };
    let result = {
        let _same = lock(&one);
        if made.is_file() {
            Ok(())
        } else if lock(&MAKING).failed.contains(&made) {
            Err("it failed before".to_string())
        } else {
            let _slot = Slot::take();
            make_thumbnail(path, &made, thumb)
        }
    };
    let mut making = lock(&MAKING);
    making.busy.remove(&made);
    match result {
        Ok(()) => Some(made),
        Err(reason) => {
            if making.failed.insert(made) {
                crate::log(format!("thumbnail: {}: {reason}", path.display()));
            }
            original
        }
    }
}

/// The thumbnails being made, each with the lock those asking for it
/// wait on, and those that couldn't be.
#[derive(Default)]
struct Making {
    busy: HashMap<PathBuf, Arc<Mutex<()>>>,
    failed: HashSet<PathBuf>,
}

static MAKING: LazyLock<Mutex<Making>> = LazyLock::new(Mutex::default);

/// One of the [`MOST_THUMBING`] places to make a thumbnail in, held while
/// one is made.
struct Slot;

static SLOTS: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

impl Slot {
    fn take() -> Slot {
        let (taken, freed) = &SLOTS;
        let mut taken = lock(taken);
        while *taken >= MOST_THUMBING {
            taken = freed.wait(taken).unwrap_or_else(PoisonError::into_inner);
        }
        *taken += 1;
        Slot
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let (taken, freed) = &SLOTS;
        *lock(taken) -= 1;
        freed.notify_one();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes the thumbnail of `path` at `made`, [`THUMB_WIDTH`] wide, by way
/// of a part file renamed into place once whole.
fn make_thumbnail(path: &Path, made: &Path, thumb: Thumb) -> Result<(), String> {
    let dir = made.parent().ok_or("no folder for thumbnails")?;
    std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
    let part = made.with_extension("part.jpg");
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let wrote = match (thumb, ext.as_str()) {
        // A second in, past a fade from black; a shorter clip from its start.
        (Thumb::Video, _) => {
            let scale = format!("scale={THUMB_WIDTH}:-2");
            ffmpeg_frame(path, &part, Some("1"), &scale)
                .or_else(|_| ffmpeg_frame(path, &part, None, &scale))
        }
        (Thumb::Image, _) => ffmpeg_frame(
            path,
            &part,
            None,
            &format!("scale='min({THUMB_WIDTH},iw)':-2"),
        ),
        (Thumb::Pages(page), "pdf") => pdf_page(path, page.unwrap_or(0), &part),
        // It keeps a picture of its first slide only.
        (Thumb::Pages(None | Some(0)), "pptx") => deck_thumbnail(path, &part),
        (Thumb::Pages(_), _) => Err("its pages aren't rendered yet".into()),
    };
    #[allow(clippy::disallowed_methods, reason = "the cache's, not the user's")]
    let made = wrote.and_then(|()| std::fs::rename(&part, made).map_err(|err| err.to_string()));
    if made.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    made
}

/// One frame of `path` (`at` seconds in), scaled by `scale`, into `out`.
fn ffmpeg_frame(path: &Path, out: &Path, at: Option<&str>, scale: &str) -> Result<(), String> {
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-y", "-v", "error", "-threads", "1"]);
    if let Some(at) = at {
        ffmpeg.args(["-ss", at]);
    }
    let mut ffmpeg = ffmpeg
        .arg("-i")
        .arg(path)
        .args(["-frames:v", "1", "-vf", scale, "-q:v", "5"])
        .arg(out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("ffmpeg: {err}"))?;
    match finish(&mut ffmpeg, FRAME_PATIENCE) {
        Ok(status) if status.success() && out.is_file() => Ok(()),
        Ok(_) => Err("ffmpeg couldn't read it".into()),
        Err(err) => Err(format!("ffmpeg: {err}")),
    }
}

/// Page `n`, from 0, of the PDF `path` as a JPEG into `out`.
fn pdf_page(path: &Path, n: usize, out: &Path) -> Result<(), String> {
    let page = (n + 1).to_string();
    // It adds ".jpg" to the name it is given.
    let prefix = out.with_extension("");
    let mut pdftoppm = Command::new("pdftoppm")
        .args([
            "-jpeg",
            "-singlefile",
            "-f",
            &page,
            "-l",
            &page,
            "-scale-to",
        ])
        .arg(THUMB_WIDTH.to_string())
        .arg(path)
        .arg(&prefix)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("pdftoppm: {err}"))?;
    match finish(&mut pdftoppm, FRAME_PATIENCE) {
        Ok(status) if status.success() && out.is_file() => Ok(()),
        Ok(_) => Err("pdftoppm couldn't read it".into()),
        Err(err) => Err(format!("pdftoppm: {err}")),
    }
}

/// The thumbnail a PowerPoint file keeps of its first slide, into `out`.
fn deck_thumbnail(path: &Path, out: &Path) -> Result<(), String> {
    let file = File::create(out).map_err(|err| err.to_string())?;
    let mut unzip = Command::new("unzip")
        .arg("-p")
        .arg(path)
        .arg("docProps/thumbnail.jpeg")
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("unzip: {err}"))?;
    finish(&mut unzip, UNZIP_PATIENCE).map_err(|err| format!("unzip: {err}"))?;
    let mut magic = [0; 2];
    File::open(out)
        .and_then(|mut file| file.read_exact(&mut magic))
        .map_err(|_| "it keeps no thumbnail".to_string())?;
    match magic {
        [0xFF, 0xD8] => Ok(()),
        _ => Err("it keeps no thumbnail".into()),
    }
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

/// The loopback server local files and the YouTube player page are loaded
/// from (ADRs 14 and 15): WebKitGTK won't play video and sound from the
/// asset protocol, nor reliably show pictures.
struct Loopback {
    port: u16,
    /// Random per run, so only this app's webviews know the URLs.
    token: &'static str,
}

static LOOPBACK: OnceLock<Option<Loopback>> = OnceLock::new();

/// The files the loopback server may send, by the id in their URL, with
/// what their thumbnail is made from when one was asked for. Only files a
/// resource points to are ever put here, and a file keeps its id all run,
/// so its URLs are the same wherever it is shown. A page opened out of a
/// file has an id of its own, as its thumbnail does.
struct Served {
    files: BTreeMap<u64, (PathBuf, Option<Thumb>)>,
    ids: BTreeMap<(PathBuf, Option<usize>), u64>,
}

static SERVED: Mutex<Served> = Mutex::new(Served {
    files: BTreeMap::new(),
    ids: BTreeMap::new(),
});

/// Connections being answered, and the most there may be.
static ANSWERING: AtomicUsize = AtomicUsize::new(0);
/// Room for the media playing and the thumbnails being made at once.
const MOST_ANSWERING: usize = 32;

/// How long a connection may sit without reading or being read: a paused
/// player's connection closes, and it asks again for the bytes it needs.
const IDLE: Duration = Duration::from_secs(30);

/// The longest request head read.
const HEAD_MAX: u64 = 16 * 1024;

/// The loopback URL of `path`, starting the server the first time;
/// `None` if it couldn't start.
fn loopback_url(path: &Path) -> Option<String> {
    served_url(path, None, "m")
}

/// The page YouTube's player is on. YouTube plays only on a page with an
/// `http` address (error 153), which the stage's own hasn't on Linux (ADR 15).
const PLAYER: &str = include_str!("youtube.html");

/// The loopback URL of [`PLAYER`] for the video `id`. By name: YouTube
/// refuses many labels' music videos on `127.0.0.1` (error 150).
fn player_url(id: &str) -> Option<String> {
    let server = LOOPBACK.get_or_init(start).as_ref()?;
    Some(format!(
        "http://localhost:{}/yt/{}/{}",
        server.port,
        server.token,
        encode(id, false)
    ))
}

/// The loopback URL of `path` under `route`, its id given the first time
/// and kept, and what its thumbnail is made from once known.
fn served_url(path: &Path, thumb: Option<Thumb>, route: &str) -> Option<String> {
    let server = LOOPBACK.get_or_init(start).as_ref()?;
    let mut served = lock(&SERVED);
    let of = (path.to_path_buf(), thumb.and_then(Thumb::page));
    let id = match served.ids.get(&of) {
        Some(&id) => id,
        None => {
            // From its hash, stepping past any taken by another.
            let mut key = DefaultHasher::new();
            of.hash(&mut key);
            let mut id = key.finish();
            while served.files.contains_key(&id) {
                id = id.wrapping_add(1);
            }
            served.ids.insert(of, id);
            served.files.insert(id, (path.to_path_buf(), None));
            id
        }
    };
    if let Some(thumb) = thumb
        && let Some((_, known)) = served.files.get_mut(&id)
    {
        *known = Some(thumb);
    }
    Some(format!(
        "http://127.0.0.1:{}/{route}/{}/{id}",
        server.port, server.token
    ))
}

/// Starts the loopback server, on a thread that takes its connections for
/// as long as the app runs.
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
    let mut parts = route.splitn(4, '/').skip(1);
    let (Some(kind @ ("m" | "t" | "yt")), Some(given), Some(id)) =
        (parts.next(), parts.next(), parts.next())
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
    if kind == "yt" {
        // YouTube is told the page's origin, which it asks for, and no more.
        let page = if body { PLAYER } else { "" };
        return stream.write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nReferrer-Policy: strict-origin-when-cross-origin\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{page}",
                PLAYER.len()
            )
            .as_bytes(),
        );
    }
    let thumbs = kind == "t";
    let file = id
        .parse::<u64>()
        .ok()
        .and_then(|id| lock(&SERVED).files.get(&id).cloned());
    let path = match (file, thumbs) {
        (Some((path, _)), false) => Some(path),
        (Some((path, Some(thumb))), true) => THUMB_CACHE
            .get()
            .and_then(|cache| thumbnail(cache, &path, thumb)),
        _ => None,
    };
    let Some(path) = path else {
        return refuse(&mut stream, "404 Not Found", "");
    };
    // A thumbnail's URL names the file it is of: it doesn't change this run.
    let keep = match thumbs {
        true => "Cache-Control: public, max-age=31536000, immutable\r\n",
        false => "",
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
            "HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {count}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n{keep}{extra}\r\n",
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
pub fn file_key(path: &Path) -> std::io::Result<u64> {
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

/// The rendered pages `resource` shows: all its file's, or, for a page
/// opened out of its file, that page alone, and none if the file no longer
/// has it. `None` until the file's are all rendered.
pub fn pages_of(cache: &Path, resource: &Resource) -> Option<Vec<PathBuf>> {
    shown_pages(cache, resource.location.as_path()?, resource.page_of())
}

/// [`pages_of`] the file `path`, or of its page `page` alone.
fn shown_pages(cache: &Path, path: &Path, page: Option<usize>) -> Option<Vec<PathBuf>> {
    let pages = cached_pages(cache, path)?;
    Some(match page {
        Some(n) => pages.into_iter().skip(n).take(1).collect(),
        None => pages,
    })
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
    #[allow(clippy::disallowed_methods, reason = "the cache's, not the user's")]
    std::fs::rename(&made, &pdf).map_err(|err| err.to_string())?;
    Ok(pdf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lantern_engine::{ResourceId, SourceId};

    /// A new folder for the test `name`, holding `file` with `bytes` in it.
    fn folder_with(name: &str, file: &str, bytes: &[u8]) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("lantern-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(file);
        std::fs::write(&path, bytes).unwrap();
        (dir, path)
    }

    fn resource(kind: Kind, location: Location) -> Resource {
        let id = ResourceId::new(&SourceId::new("t").unwrap(), "r");
        Resource::new(id, "R", kind, location)
    }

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
        let (dir, clip) = folder_with("thumbs", "clip.mp4", b"not a video");
        let url = |text: &str| Location::Url(text.into());
        let cases = [
            (
                resource(Kind::Video, url("https://youtu.be/abc")).with_meta("youtube_id", "abc"),
                Some("https://i.ytimg.com/vi/abc/mqdefault.jpg"),
            ),
            (
                resource(Kind::Image, url("https://x/big.jpg"))
                    .with_meta(Resource::THUMBNAIL, "https://x/small.jpg"),
                Some("https://x/small.jpg"),
            ),
            (
                resource(Kind::Image, url("https://x/big.jpg")),
                Some("https://x/big.jpg"),
            ),
            (resource(Kind::Audio, Location::File(clip.clone())), None),
        ];
        for (resource, thumb) in cases {
            assert_eq!(
                thumb_url(&dir, &resource).as_deref(),
                thumb,
                "{:?}",
                resource.kind
            );
        }
        let video = thumb_url(&dir, &resource(Kind::Video, Location::File(clip.clone()))).unwrap();
        assert_eq!(
            video.replacen("/t/", "/m/", 1),
            file_url(&clip),
            "a file has one id wherever it is shown"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_page_out_of_its_file_shows_that_page_alone() {
        let (cache, path) = folder_with("pages", "a.pdf", b"");
        let file = resource(Kind::Document, Location::File(path.clone()));
        assert_eq!(pages_of(&cache, &file), None, "not rendered yet");

        let dir = folder(&cache, &path).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let [one, two] = ["page-1.png", "page-2.png"].map(|name| dir.join(name));
        for made in [&one, &two, &dir.join(DONE)] {
            std::fs::write(made, b"").unwrap();
        }
        for (shows, shown) in [
            (&file, vec![one, two.clone()]),
            (&file.page(1), vec![two]),
            (&file.page(2), vec![]),
        ] {
            let thumb = thumbnail(&cache, &path, Thumb::of(shows).unwrap());
            assert_eq!(thumb.as_ref(), shown.first(), "{}", shows.title);
            assert_eq!(pages_of(&cache, shows), Some(shown), "{}", shows.title);
        }
        let url = |shows: &Resource| thumb_url(&cache, shows).unwrap();
        assert_ne!(url(&file), url(&file.page(1)), "a URL is kept all run");
        assert_ne!(url(&file.page(0)), url(&file.page(1)));
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn loopback_serves_byte_ranges_only_to_holders_of_the_token() {
        let (dir, clip) = folder_with("media", "clip.mp4", b"0123456789");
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
        let picture = dir.join("small.png");
        std::fs::write(&picture, b"png").unwrap();
        let picture = resource(Kind::Image, Location::File(picture));
        let thumb = thumb_url(&dir, &picture).unwrap();
        let thumb = ask(
            thumb.split_once(port).unwrap().1.trim_start_matches('/'),
            "",
        );
        assert!(thumb.starts_with("HTTP/1.1 200"), "{thumb}");
        assert!(thumb.contains("immutable"), "{thumb}");
        assert!(
            thumb.ends_with("\r\n\r\npng"),
            "a small picture is its own thumbnail"
        );
        let link = Location::Url("https://www.youtube.com/watch?v=jNQXAC9IVRw".into());
        let video = resource(Kind::Video, link).with_meta("youtube_id", "jNQXAC9IVRw");
        let shown = crate::snapshot::resource_ref(&video);
        assert!(shown.thumb.is_some(), "a monitor's, in the player's place");
        let token = route.split('/').nth(1).unwrap();
        let player = format!("yt/{token}/jNQXAC9IVRw");
        let whole = format!("http://localhost:{port}/{player}");
        assert_eq!(shown.src, Some(whole));
        let page = ask(&player, "");
        for part in [
            "HTTP/1.1 200",
            "\r\nContent-Type: text/html; charset=utf-8\r\n",
            "\r\nReferrer-Policy: strict-origin-when-cross-origin\r\n",
            "https://www.youtube.com/iframe_api",
        ] {
            assert!(page.contains(part), "no {part:?} in {page}");
        }
        let forged = player.replacen(&player[3..7], "zzzz", 1);
        assert!(ask(&forged, "").starts_with("HTTP/1.1 403"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
