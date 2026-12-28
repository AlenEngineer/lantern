//! The phone remote: the server's lifecycle, the address a phone opens,
//! and its QR code. What a command does is the state's to say.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::Path;

use lantern_remote::{Command, Reach, Server};

use crate::log;

/// The remote, listening.
pub struct Remote {
    /// Dropping it stops the server.
    pub server: Server,
    pub url: String,
    pub qr_svg: Option<String>,
}

impl Remote {
    /// Listens on `port` with the token kept in `data`, handing each
    /// command a phone sends to `act`. Under `scripts/isolated.sh`, which
    /// sets `ISOLATED_RUN`, a run stays off the network too: only this
    /// machine reaches it, on any free port, so it never takes the one of a
    /// Lantern in use.
    pub fn start(
        port: u16,
        data: &Path,
        act: impl Fn(Command) + Send + Sync + 'static,
    ) -> Result<Remote, String> {
        let token = token(&data.join("remote-token"));
        let (port, reach, address) = match std::env::var_os("ISOLATED_RUN") {
            Some(_) => (0, Reach::ThisMachine, None),
            None => (port, Reach::Network, lan_address()),
        };
        let server = Server::start(port, reach, token.clone(), act)
            .map_err(|err| format!("the remote can't listen on port {port}: {err}"))?;
        let host = address.map_or_else(|| "localhost".to_string(), host);
        let url = format!("http://{host}:{}/?t={token}", server.port());
        log(format!("remote: on port {}", server.port()));
        let qr_svg = qr_svg(&url)
            .inspect_err(|err| log(format!("remote: no QR code: {err}")))
            .ok();
        Ok(Remote {
            server,
            url,
            qr_svg,
        })
    }
}

/// The token in `file`, or a new one written there. One that can't be
/// written still serves; it just won't outlast the app.
fn token(file: &Path) -> String {
    if let Ok(kept) = std::fs::read_to_string(file)
        && kept.trim().len() >= 16
        && kept.trim().chars().all(|c| c.is_ascii_alphanumeric())
    {
        return kept.trim().to_string();
    }
    use std::hash::{BuildHasher, Hasher, RandomState};
    // Each `RandomState` is keyed from the system's randomness.
    let random = || RandomState::new().build_hasher().finish();
    let token = format!("{:016x}{:016x}", random(), random());
    let saved = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(file, &token));
    if let Err(err) = saved {
        log(format!("remote: {}: {err}", file.display()));
    }
    token
}

/// This machine's address on the local network: the one it would reach
/// others from. Nothing is sent; a UDP socket is only pointed somewhere
/// to see which address the system picks.
fn lan_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // An address reserved for documentation: never a real machine.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// `ip` as an address's host: an IPv6 one in brackets.
fn host(ip: IpAddr) -> String {
    let at = SocketAddr::new(ip, 0).to_string();
    at.strip_suffix(":0").unwrap_or(&at).to_string()
}

/// `text` as a QR code: black squares on white, with the quiet border a
/// camera needs, as an SVG.
fn qr_svg(text: &str) -> Result<String, String> {
    const BORDER: usize = 4;
    let code = qrcode::QrCode::new(text.as_bytes()).map_err(|err| err.to_string())?;
    let width = code.width();
    let side = width + 2 * BORDER;
    let squares: String = code
        .to_colors()
        .into_iter()
        .enumerate()
        .filter(|(_, colour)| *colour == qrcode::Color::Dark)
        .map(|(at, _)| format!("M{} {}h1v1h-1z", at % width + BORDER, at / width + BORDER))
        .collect();
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {side} {side}\" shape-rendering=\"crispEdges\">\
         <rect width=\"{side}\" height=\"{side}\" fill=\"#ffffff\"/><path d=\"{squares}\" fill=\"#000000\"/></svg>"
    ))
}
