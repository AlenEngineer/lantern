//! The phone remote: the server's lifecycle, the address that pairs a phone
//! and its QR code, and the file the paired devices are kept in. What a
//! command does is the state's to say.

use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::Path;
use std::sync::Arc;

use lantern_engine::write_whole;
use lantern_remote::{Command, Device, Devices, Reach, Server};

use crate::{Saving, log};

/// The remote, listening.
pub struct Remote {
    /// Dropping it stops the server.
    pub server: Server,
    /// `http://` and where it is.
    origin: String,
    /// The last [`address`](Self::address).
    address: (String, Option<String>),
}

impl Remote {
    /// Listens on `port` to `devices`, calling `paired` when a phone joined
    /// them, and handing each command a phone sends to `act`. Under
    /// `scripts/isolated.sh`, which sets `ISOLATED_RUN`, a run stays off the
    /// network too: only this machine reaches it, on any free port, so it
    /// never takes the one of a Lantern in use.
    pub fn start(
        port: u16,
        devices: Arc<Devices>,
        paired: impl Fn() + Send + Sync + 'static,
        act: impl Fn(Command) + Send + Sync + 'static,
    ) -> Result<Remote, String> {
        let (port, reach, address) = match std::env::var_os("ISOLATED_RUN") {
            Some(_) => (0, Reach::ThisMachine, None),
            None => (port, Reach::Network, lan_address()),
        };
        let server = Server::start(port, reach, devices, paired, act)
            .map_err(|err| format!("the remote can't listen on port {port}: {err}"))?;
        let host = address.map_or_else(|| "localhost".to_string(), host);
        log(format!("remote: on port {}", server.port()));
        Ok(Remote {
            origin: format!("http://{host}:{}", server.port()),
            server,
            address: Default::default(),
        })
    }

    /// The address that pairs a phone by `code`, and its QR code as an SVG,
    /// drawn once for each code.
    pub fn address(&mut self, code: &str) -> (String, Option<String>) {
        let url = format!("{}/?pair={code}", self.origin);
        if self.address.0 != url {
            let qr_svg = qr_svg(&url)
                .inspect_err(|err| log(format!("remote: no QR code: {err}")))
                .ok();
            self.address = (url, qr_svg);
        }
        self.address.clone()
    }
}

/// The devices kept in `file`. None of them if it can't be read: each phone
/// is then paired again.
pub fn kept_devices(file: &Path) -> Vec<Device> {
    let read = std::fs::read(file).and_then(|json| Ok(serde_json::from_slice(&json)?));
    read.unwrap_or_else(|err| {
        if err.kind() != ErrorKind::NotFound {
            log(format!("remote: {}: {err}", file.display()));
        }
        Vec::new()
    })
}

/// Keeps `devices` in `file`, for the next time Lantern runs.
pub fn keep_devices(_: &Saving, file: &Path, devices: &[Device]) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(devices).map_err(|err| err.to_string())?;
    file.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| write_whole(file, &json))
        .map(drop)
        .map_err(|err| format!("{}: {err}", file.display()))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_devices_outlast_lantern() {
        let dir = std::env::temp_dir().join(format!("lantern-devices-{}", std::process::id()));
        // In a folder that isn't there yet, as on the first run.
        let file = dir.join("data/remote-devices.json");
        assert!(kept_devices(&file).is_empty());
        let [id, name, token] = ["1", "Ana's phone", "secret"].map(String::from);
        let devices = [Device { id, name, token }];
        keep_devices(&Saving::default(), &file, &devices).unwrap();
        assert_eq!(kept_devices(&file), devices);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
