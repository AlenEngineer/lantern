//! A remote for lantern on a phone.
//!
//! [`Server`] serves one web page on the local network. The page shows the
//! [`Snapshot`] the app last [published](Server::publish) and sends back
//! [`Command`]s, which the app carries out as if a key had been pressed.
//! Nothing here knows the engine: the app says what there is to show and
//! decides what a command does.
//!
//! The page is open to anyone who can reach the port, but it is only a
//! page. What it shows and what it can do need a token, and each phone has
//! its own: it opens the address it was given (a QR code in the app), says
//! its name, and is paired as one of the [`Devices`], until it is
//! [removed](Server::remove). What it may do is its [`Role`]: a command that
//! isn't for it is refused here, and one that would leave the section it is
//! kept to by the app, which knows the sections.
//! At most [`MAX_CONNECTIONS`] are served at once, so a flood from the
//! network costs a bounded number of threads.
//!
//! ```text
//! GET  /            the page, with /page.css and /page.js
//! POST /pair        a pairing code and a name, as JSON, for a token
//! GET  /events?t=…  the phone's role and the snapshot, again every time either
//!                   changes (server-sent events)
//! POST /do?t=…      a command, as JSON
//! ```

mod devices;
mod http;
mod protocol;

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub use devices::{Device, Devices, Role};
use devices::{LONGEST_NAME, Refusal};
pub use protocol::{
    Bang, Colors, Command, Found, Group, Hit, Live, Mode, Place, Plan, Snapshot, Step, StepKind,
    Upcoming,
};

/// The page's markup; its style and script are the two files beside it.
const PAGE: &str = include_str!("page/index.html");

/// The page's style, served at `/page.css`.
const CSS: &str = include_str!("page/page.css");

/// The page's script, served at `/page.js`.
const JS: &str = include_str!("page/page.js");

/// The most connections served at once. A phone holds one for its events
/// and opens a few more as it goes; one past this is turned away.
pub const MAX_CONNECTIONS: usize = 32;

/// How long a phone that hears nothing waits for a sign of life. A phone
/// that left without saying so is found out by the write that fails.
const HEARTBEAT: Duration = Duration::from_secs(15);

/// How long a connection may wait before it asks for anything. A phone's
/// browser opens connections ahead of time and uses them later; closed
/// under it, it gives up on the page after a few ("too many retries").
const IDLE: Duration = Duration::from_secs(120);

/// How long a request may take to arrive once it has started, and how long
/// a phone that has stopped reading is written to.
const REQUEST: Duration = Duration::from_secs(10);

/// Who can reach a [`Server`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Whoever can reach any address of this machine: a phone on its
    /// network.
    Network,
    /// This machine alone.
    ThisMachine,
}

/// The remote, listening. Dropping it stops it.
pub struct Server {
    shared: Arc<Shared>,
}

struct Shared {
    at: SocketAddr,
    devices: Arc<Devices>,
    /// What to do once a phone was paired, before it is told.
    paired: Box<dyn Fn() + Send + Sync>,
    /// What to do with a command from a phone of this role, or why not.
    /// Called on the thread of the request.
    act: Box<Act>,
    state: Mutex<State>,
    changed: Condvar,
    /// How many connections are being served.
    open: Arc<AtomicUsize>,
    stopped: AtomicBool,
}

type Act = dyn Fn(&Role, Command) -> Result<(), String> + Send + Sync;

#[derive(Default)]
struct State {
    /// The last snapshot.
    snapshot: Option<Snapshot>,
    /// Goes up with every snapshot that differs from the one before.
    version: u64,
}

/// What a phone is sent: its role goes with the snapshot, so the page never
/// draws one without the other.
#[derive(serde::Serialize)]
struct Told<'a> {
    role: &'a Role,
    #[serde(flatten)]
    snapshot: &'a Snapshot,
}

/// One of the [`MAX_CONNECTIONS`], given back when dropped.
struct Slot(Arc<AtomicUsize>);

impl Slot {
    /// `None` when they are all taken.
    fn take(open: &Arc<AtomicUsize>) -> Option<Slot> {
        open.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
            (n < MAX_CONNECTIONS).then_some(n + 1)
        })
        .ok()?;
        Some(Slot(Arc::clone(open)))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Server {
    /// Starts listening over IPv4 and IPv6 to whom `reach` says, at `port`
    /// (0 for any free one), to the phones in `devices` and those that pair.
    /// `paired` is called after each that does, and `act` with each command
    /// a phone sends that its role allows, on a thread of the server's. What
    /// `act` refuses, the phone is told in its words.
    pub fn start(
        port: u16,
        reach: Reach,
        devices: Arc<Devices>,
        paired: impl Fn() + Send + Sync + 'static,
        act: impl Fn(&Role, Command) -> Result<(), String> + Send + Sync + 'static,
    ) -> io::Result<Server> {
        let (v4, v6) = match reach {
            Reach::Network => (Ipv4Addr::UNSPECIFIED, Ipv6Addr::UNSPECIFIED),
            Reach::ThisMachine => (Ipv4Addr::LOCALHOST, Ipv6Addr::LOCALHOST),
        };
        let listener = TcpListener::bind((v4, port))?;
        // A phone given an IPv6 address, as over Tailscale, needs one of
        // these too. A machine without IPv6 still serves IPv4.
        let listener_v6 = ipv6_listener(v6, listener.local_addr()?.port()).ok();
        let shared = Arc::new(Shared {
            at: listener.local_addr()?,
            devices,
            paired: Box::new(paired),
            act: Box::new(act),
            state: Mutex::default(),
            changed: Condvar::new(),
            open: Arc::default(),
            stopped: AtomicBool::new(false),
        });
        for listener in std::iter::once(listener).chain(listener_v6) {
            let serving = Arc::clone(&shared);
            std::thread::Builder::new().spawn(move || serving.accept(listener))?;
        }
        Ok(Server { shared })
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.shared.at.port()
    }

    /// Shows every phone `snapshot`, if it differs from the last. A phone
    /// that arrives later is shown the last one too.
    pub fn publish(&self, snapshot: &Snapshot) {
        let mut state = self.shared.state();
        if state.snapshot.as_ref() != Some(snapshot) {
            state.snapshot = Some(snapshot.clone());
            state.version += 1;
            self.shared.changed.notify_all();
        }
    }

    /// Removes the device `id`, and gives it back if there was one. Its token
    /// is refused from now on, and what it was being sent ends.
    pub fn remove(&self, id: &str) -> Option<Device> {
        let removed = self.shared.devices.remove(id);
        self.wake();
        removed
    }

    /// Gives the device `id` the role `role`, and says whether there is one.
    /// Its next command is held to it, and its page is told at once.
    pub fn set_role(&self, id: &str, role: Role) -> bool {
        let found = self.shared.devices.set_role(id, role);
        self.wake();
        found
    }

    /// Has every stream look at the devices again.
    fn wake(&self) {
        // Held, so that no stream is between its look at the devices and
        // its wait, where it would miss this.
        let _state = self.shared.state();
        self.shared.changed.notify_all();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        self.shared.changed.notify_all();
        // The listener is waiting for a phone: this one lets it see it
        // was stopped.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.shared.at.port()));
        let _ = TcpStream::connect((Ipv6Addr::LOCALHOST, self.shared.at.port()));
    }
}

/// A listener on the IPv6 address `at`, at `port`. IPv6 only, so it
/// doesn't take the port from the IPv4 listener beside it.
fn ipv6_listener(at: Ipv6Addr, port: u16) -> io::Result<TcpListener> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
    socket.set_only_v6(true)?;
    // As std's own listener does on Unix: a restart can take the port
    // back while the last run's connections close.
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.bind(&SocketAddr::from((at, port)).into())?;
    socket.listen(128)?;
    Ok(socket.into())
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Answers each connection on its own thread until the server stops.
    fn accept(self: Arc<Self>, listener: TcpListener) {
        for phone in listener.incoming().flatten() {
            if self.stopped.load(Ordering::SeqCst) {
                break;
            }
            let Some(slot) = Slot::take(&self.open) else {
                turn_away(phone);
                continue;
            };
            let shared = Arc::clone(&self);
            // With no thread to be had, the connection is dropped, and its
            // slot with it.
            let _ = std::thread::Builder::new().spawn(move || {
                let _slot = slot;
                shared.answer(phone);
            });
        }
    }

    fn answer(&self, mut phone: TcpStream) {
        // Its first byte may be long in coming; the rest follows at once.
        let _ = phone.set_read_timeout(Some(IDLE));
        if !matches!(phone.peek(&mut [0]), Ok(1)) {
            return;
        }
        let _ = phone.set_read_timeout(Some(REQUEST));
        let _ = phone.set_write_timeout(Some(REQUEST));
        let Some(request) = http::Request::read(&phone) else {
            // Not a request this speaks, such as a browser trying HTTPS
            // first: said plainly, so it goes on to plain HTTP.
            let _ = http::respond(
                &mut phone,
                "400 Bad Request",
                "text/plain",
                "plain HTTP only",
            );
            hang_up(phone);
            return;
        };
        let token = request.query("t").unwrap_or_default();
        let role = self.devices.role(&token);
        let _ = match (request.method.as_str(), request.path.as_str(), &role) {
            ("GET", "/", _) => {
                http::respond(&mut phone, "200 OK", "text/html; charset=utf-8", PAGE)
            }
            ("GET", "/page.css", _) => {
                http::respond(&mut phone, "200 OK", "text/css; charset=utf-8", CSS)
            }
            ("GET", "/page.js", _) => {
                http::respond(&mut phone, "200 OK", "text/javascript; charset=utf-8", JS)
            }
            ("POST", "/pair", _) => self.pair(&mut phone, &request.body),
            // Any method: the page asks `GET /do` to tell that it was removed
            // (this 403) from a server that is busy or gone, and from a
            // command that its role doesn't have (the 403 below).
            (_, "/events" | "/do", None) => {
                http::respond(&mut phone, "403 Forbidden", "text/plain", "not paired")
            }
            ("GET", "/events", _) => self.events(&mut phone, &token),
            ("POST", "/do", Some(role)) => match serde_json::from_slice(&request.body) {
                Ok(command) => match self.obey(role, command) {
                    Ok(()) => http::respond(&mut phone, "204 No Content", "text/plain", ""),
                    Err(why) => http::respond(
                        &mut phone,
                        "403 Forbidden",
                        "text/plain; charset=utf-8",
                        &why,
                    ),
                },
                Err(err) => http::respond(
                    &mut phone,
                    "400 Bad Request",
                    "text/plain",
                    &format!("not a command: {err}"),
                ),
            },
            _ => http::respond(&mut phone, "404 Not Found", "text/plain", "nothing here"),
        };
        hang_up(phone);
    }

    /// Carries out `command` for a phone of this role, or says why not.
    fn obey(&self, role: &Role, command: Command) -> Result<(), String> {
        if !role.allows(&command) {
            return Err("This phone only has Next and Previous.".to_string());
        }
        (self.act)(role, command)
    }

    /// Pairs a phone, and answers with the [`Device`] it now is.
    fn pair(&self, phone: &mut TcpStream, body: &[u8]) -> io::Result<()> {
        let plain = "text/plain; charset=utf-8";
        let join = match serde_json::from_slice(body) {
            Ok(join) => join,
            Err(err) => {
                let why = format!("not a pairing: {err}");
                return http::respond(phone, "400 Bad Request", plain, &why);
            }
        };
        match self.devices.pair(&join) {
            Ok(device) => {
                (self.paired)();
                let device = serde_json::to_string(&device)?;
                http::respond(phone, "200 OK", "application/json", &device)
            }
            Err(refusal) => {
                let (status, why) = match refusal {
                    Refusal::OldCode => (
                        "403 Forbidden",
                        "This code was used or replaced. Scan the one on the computer now.".into(),
                    ),
                    Refusal::BadName => (
                        "400 Bad Request",
                        format!("Give a name of 1 to {LONGEST_NAME} letters."),
                    ),
                    Refusal::NameTaken => (
                        "409 Conflict",
                        "Another device has this name. Remove it on the computer first, or pick another name.".into(),
                    ),
                };
                http::respond(phone, status, plain, &why)
            }
        }
    }

    /// Sends the phone's role and the snapshot now and again each time either
    /// changes, for as long as the phone stays and is paired.
    fn events(&self, phone: &mut TcpStream, token: &str) -> io::Result<()> {
        phone.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        )?;
        let role = || match self.stopped.load(Ordering::SeqCst) {
            true => None,
            false => self.devices.role(token),
        };
        let mut seen = (0, None);
        loop {
            let mut state = self.state();
            let mut now = (state.version, role());
            if now == seen && now.1.is_some() {
                state = self
                    .changed
                    .wait_timeout(state, HEARTBEAT)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
                now = (state.version, role());
            }
            let Some(role) = &now.1 else {
                return Ok(());
            };
            let event = match &state.snapshot {
                Some(snapshot) if now != seen => {
                    let told = serde_json::to_string(&Told { role, snapshot })?;
                    format!("data: {told}\n\n")
                }
                _ => ": still here\n\n".to_string(),
            };
            seen = now;
            drop(state);
            phone.write_all(event.as_bytes())?;
        }
    }
}

/// Answers a connection there is no room for. Nothing here may block: the
/// next connection is waiting on this thread.
fn turn_away(mut phone: TcpStream) {
    if phone.set_nonblocking(true).is_err() {
        return;
    }
    let _ = http::respond(
        &mut phone,
        "503 Service Unavailable",
        "text/plain",
        "too many connections",
    );
    let _ = phone.shutdown(Shutdown::Write);
    // What has already arrived is read, so closing doesn't reset the
    // answer away.
    let _ = phone.read(&mut [0; 1024]);
}

/// Ends a connection so that the answer arrives: says it is done sending,
/// then waits a moment for the other end to finish. Closed outright with
/// something of the phone's still unread, the answer can be thrown away
/// with it.
fn hang_up(mut phone: TcpStream) {
    let _ = phone.shutdown(Shutdown::Write);
    let _ = phone.set_read_timeout(Some(Duration::from_millis(500)));
    let mut rest = [0; 1024];
    while matches!(phone.read(&mut rest), Ok(read) if read > 0) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::sync::mpsc;

    fn server() -> (Server, mpsc::Receiver<Command>) {
        let (sent, received) = mpsc::channel();
        let server = Server::start(
            0,
            Reach::Network,
            devices(),
            || {},
            move |role, command| {
                // As the app does at the start of a clicker's section.
                if *role != Role::Owner && command == Command::Prev {
                    return Err("the start of your section".to_string());
                }
                drop(sent.send(command));
                Ok(())
            },
        );
        (server.unwrap(), received)
    }

    /// One phone, paired before there were roles.
    fn devices() -> Arc<Devices> {
        let kept = r#"[{"id": "1", "name": "Ana", "token": "secret"}]"#;
        Arc::new(Devices::new(serde_json::from_str(kept).unwrap()))
    }

    fn connect(server: &Server) -> TcpStream {
        TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).unwrap()
    }

    /// Sends `request` and returns the whole answer.
    fn ask(server: &Server, request: &str) -> String {
        let mut stream = connect(server);
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    /// Sends the command `body` as Ana's phone.
    fn post(server: &Server, body: &str) -> String {
        let length = body.len();
        // The token is read decoded: %65 is an e.
        ask(
            server,
            &format!("POST /do?t=s%65cret HTTP/1.1\r\nContent-Length: {length}\r\n\r\n{body}"),
        )
    }

    /// The lines of the events sent to the phone with `token`, waited for well
    /// under a heartbeat: each change has to wake the stream itself.
    fn events(server: &Server, token: &str) -> impl Iterator<Item = String> + use<> {
        let mut stream = connect(server);
        let soon = Some(Duration::from_secs(5));
        stream.set_read_timeout(soon).unwrap();
        let request = format!("GET /events?t={token} HTTP/1.1\r\n\r\n");
        stream.write_all(request.as_bytes()).unwrap();
        BufReader::new(stream).lines().map(Result::unwrap)
    }

    /// The next snapshot among `lines`.
    fn told(lines: &mut impl Iterator<Item = String>) -> serde_json::Value {
        let json = lines.find_map(|line| line.strip_prefix("data: ").map(str::to_string));
        serde_json::from_str(&json.unwrap()).unwrap()
    }

    #[test]
    fn the_page_is_open_and_the_rest_needs_a_token() {
        let (server, commands) = server();
        for (request, status) in [
            ("GET / HTTP/1.1", "200"),
            ("GET /page.css HTTP/1.1", "200"),
            ("GET /page.js HTTP/1.1", "200"),
            ("GET /elsewhere HTTP/1.1", "404"),
            ("GET /events HTTP/1.1", "403"),
            ("GET /events?t=wrong HTTP/1.1", "403"),
            ("POST /do?t=secre HTTP/1.1", "403"),
            ("GET /do HTTP/1.1", "403"),
            // The start of a TLS greeting, as a browser trying HTTPS sends.
            ("\u{16}\u{3}\u{1}", "400"),
        ] {
            let answer = ask(&server, &format!("{request}\r\n\r\n"));
            assert!(
                answer.starts_with(&format!("HTTP/1.1 {status}")),
                "{request:?}: {answer}"
            );
        }
        assert!(commands.try_recv().is_err(), "nothing was carried out");
    }

    #[test]
    fn each_command_reaches_the_app() {
        let (server, commands) = server();
        let id = || "a".to_string();
        for (body, command) in [
            (r#"{"do":"next"}"#, Command::Next),
            (r#"{"do":"prev"}"#, Command::Prev),
            (r#"{"do":"play_pause"}"#, Command::PlayPause),
            (r#"{"do":"blackout"}"#, Command::Blackout),
            (r#"{"do":"clear"}"#, Command::Clear),
            (r#"{"do":"resume"}"#, Command::Resume),
            (r#"{"do":"go","step":7}"#, Command::Go { step: 7 }),
            (
                r#"{"do":"search","text":"juan 3 16"}"#,
                Command::Search {
                    text: "juan 3 16".into(),
                    enter: false,
                },
            ),
            (r#"{"do":"show","id":"a"}"#, Command::Show { id: id() }),
            (r#"{"do":"line_up","id":"a"}"#, Command::LineUp { id: id() }),
            (r#"{"do":"add","id":"a"}"#, Command::Add { id: id() }),
        ] {
            let answer = post(&server, body);
            assert!(answer.starts_with("HTTP/1.1 204"), "{body}: {answer}");
            assert_eq!(commands.recv().unwrap(), command);
        }
        let answer = post(&server, r#"{"do":"explode"}"#);
        assert!(answer.starts_with("HTTP/1.1 400"), "{answer}");
        assert!(commands.try_recv().is_err());
    }

    #[test]
    fn a_clicker_is_told_so_at_once_and_only_steps_and_a_refusal_leaves_it_paired() {
        let (server, commands) = server();
        server.publish(&Snapshot::default());
        let mut lines = events(&server, "secret");
        assert_eq!(told(&mut lines)["role"]["kind"], "owner");
        let section = Some("sunday#3".to_string());
        assert!(server.set_role("1", Role::Clicker { section }));
        let role = serde_json::json!({ "kind": "clicker", "section": "sunday#3" });
        assert_eq!(told(&mut lines)["role"], role);

        for (body, answered) in [
            (r#"{"do":"next"}"#, "204"),
            (r#"{"do":"prev"}"#, "403"),
            (r#"{"do":"blackout"}"#, "403"),
        ] {
            let answer = post(&server, body);
            assert_eq!(&answer[9..12], answered, "{body}: {answer}");
        }
        assert_eq!(commands.try_iter().collect::<Vec<_>>(), [Command::Next]);
        let paired = ask(&server, "GET /do?t=secret HTTP/1.1\r\n\r\n");
        assert!(paired.starts_with("HTTP/1.1 404"), "not a 403: {paired}");
    }

    #[test]
    fn a_phone_pairs_with_the_code_of_now_and_is_let_in_until_removed() {
        let (server, commands) = server();
        let devices = &server.shared.devices;
        let pair = |code: &str, name: &str| {
            let body = serde_json::json!({ "pair": code, "name": name }).to_string();
            let length = body.len();
            ask(
                &server,
                &format!("POST /pair HTTP/1.1\r\nContent-Length: {length}\r\n\r\n{body}"),
            )
        };
        let status = |answer: String| answer[9..12].to_string();
        let go_next = |token: &str| {
            let request = format!("POST /do?t={token} HTTP/1.1\r\nContent-Length: 13");
            status(ask(
                &server,
                &format!("{request}\r\n\r\n{{\"do\":\"next\"}}"),
            ))
        };

        let replaced = devices.code();
        devices.renew_code();
        let code = devices.code();
        assert_eq!(go_next("secret"), "204", "a new code unpairs nobody");
        let long = "a".repeat(41);
        for (code, name, refused) in [
            (replaced.as_str(), "Luis", "403"),
            ("", "Luis", "403"),
            (code.as_str(), " ", "400"),
            (code.as_str(), long.as_str(), "400"),
            (code.as_str(), "Ana", "409"),
        ] {
            assert_eq!(status(pair(code, name)), refused, "{code:?} {name:?}");
        }

        let answer = pair(&code, " Luis's  phone ");
        let (_, json) = answer.split_once("\r\n\r\n").unwrap();
        let luis: Device = serde_json::from_str(json).unwrap();
        assert_eq!(luis.name, "Luis's phone");
        assert_eq!(&devices.list()[1..], std::slice::from_ref(&luis));
        assert_eq!(status(pair(&code, "Eva")), "403", "a code pairs one phone");
        assert_eq!(go_next(&luis.token), "204");

        server.publish(&Snapshot::default());
        let mut lines = events(&server, &luis.token);
        assert!(lines.any(|line| line.starts_with("data: ")));
        let seen = devices.code();
        assert_eq!(server.remove(&luis.id), Some(luis.clone()));
        assert!(lines.all(|line| line.is_empty()));
        assert_eq!(go_next(&luis.token), "403");
        assert_eq!(go_next("secret"), "204", "the others stay");
        assert_eq!(status(pair(&seen, "Luis")), "403", "a code it saw is gone");
        assert_eq!(status(pair(&devices.code(), "Luis")), "200");
        assert_eq!(commands.try_iter().count(), 3);
    }

    #[test]
    fn a_phone_is_sent_the_snapshot_and_each_change() {
        let snapshot = |title: &str| Snapshot {
            live: Some(Live {
                title: title.into(),
                ..Live::default()
            }),
            ..Snapshot::default()
        };
        let (server, _commands) = server();
        server.publish(&snapshot("Juan 3:16"));
        let mut lines = events(&server, "secret");
        let mut next_title = || told(&mut lines)["live"]["title"].clone();
        assert_eq!(next_title(), "Juan 3:16");

        // The same again is not sent; a change is.
        server.publish(&snapshot("Juan 3:16"));
        server.publish(&snapshot("Salmos 23"));
        assert_eq!(next_title(), "Salmos 23");

        drop(server);
        // Stopping lets the phone go: nothing more than the blank line
        // that ended the last event, then the end.
        assert!(lines.all(|line| line.is_empty()));
    }

    #[test]
    fn a_phone_reaches_it_over_ipv6_too() {
        if TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_err() {
            eprintln!("skipped: this machine has no IPv6 loopback");
            return;
        }
        let (server, _commands) = server();
        let mut stream = TcpStream::connect((Ipv6Addr::LOCALHOST, server.port())).unwrap();
        stream.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut page = String::new();
        stream.read_to_string(&mut page).unwrap();
        assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
    }

    /// 127.0.0.2 is this machine too, but not the loopback address: only a
    /// server on every address answers there.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_server_for_this_machine_alone_is_on_no_other_address() {
        for (reach, elsewhere) in [(Reach::Network, true), (Reach::ThisMachine, false)] {
            let server = Server::start(0, reach, devices(), || {}, |_, _| Ok(())).unwrap();
            let answers = |at| TcpStream::connect((at, server.port())).is_ok();
            assert!(answers(Ipv4Addr::LOCALHOST), "{reach:?}");
            assert_eq!(answers(Ipv4Addr::new(127, 0, 0, 2)), elsewhere, "{reach:?}");
        }
    }

    #[test]
    fn connections_past_the_most_are_turned_away() {
        let (server, _commands) = server();
        let mut idle: Vec<_> = (0..MAX_CONNECTIONS).map(|_| connect(&server)).collect();
        let mut answer = String::new();
        connect(&server).read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");

        // One leaving makes room, once the server notices.
        idle.pop();
        let served = (0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(5));
            let mut stream = connect(&server);
            // A refusal may reset the connection under the request.
            let _ = stream.write_all(b"GET / HTTP/1.1\r\n\r\n");
            let mut answer = String::new();
            let _ = stream.read_to_string(&mut answer);
            answer.starts_with("HTTP/1.1 200")
        });
        assert!(served, "the slot was not given back");
    }
}
