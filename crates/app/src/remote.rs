//! The phone remote: the server's lifecycle, the address that pairs a phone
//! and its QR code, and the file the paired devices are kept in. What a
//! command does is the state's to say.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;

use lantern_remote::{Command, Device, Devices, Reach, Role, Server};

use crate::guarded::{GuardedFile, WriteError};
use crate::{Saving, log};

/// The remote, listening.
pub struct Remote {
    /// Dropping it stops the server.
    pub server: Server,
    reach: Reach,
    /// Where a phone finds this machine, as last known.
    host: String,
    /// The last [`address`](Self::address).
    address: (String, Option<String>),
}

impl Remote {
    /// Listens on `port` to `devices`, calling `paired` when a phone joined
    /// them, and handing each command a phone may send to `act`. Under
    /// `scripts/isolated.sh`, which sets `ISOLATED_RUN`, a run stays off the
    /// network too: only this machine reaches it, on any free port, so it
    /// never takes the one of a Lantern in use.
    pub fn start(
        port: u16,
        devices: Arc<Devices>,
        paired: impl Fn() + Send + Sync + 'static,
        act: impl Fn(&Role, Command) -> Result<(), String> + Send + Sync + 'static,
    ) -> Result<Remote, String> {
        let (port, reach) = match std::env::var_os("ISOLATED_RUN") {
            Some(_) => (0, Reach::ThisMachine),
            None => (port, Reach::Network),
        };
        let server = Server::start(port, reach, devices, paired, act)
            .map_err(|err| format!("the remote can't listen on port {port}: {err}"))?;
        log(format!("remote: on port {}", server.port()));
        Ok(Remote {
            server,
            reach,
            host: "localhost".to_string(),
            address: Default::default(),
        })
    }

    /// The address that pairs a phone by `code`, and its QR code as an SVG,
    /// drawn once for each. This machine's address may have changed since the
    /// last one, as on another network; while it has none, the last stands.
    pub fn address(&mut self, code: &str) -> (String, Option<String>) {
        if self.reach == Reach::Network
            && let Some(ip) = lan_address()
        {
            self.host = host(ip);
        }
        let url = format!("http://{}:{}/?pair={code}", self.host, self.server.port());
        if self.address.0 != url {
            let qr_svg = qr_svg(&url)
                .inspect_err(|err| log(format!("remote: no QR code: {err}")))
                .ok();
            self.address = (url, qr_svg);
        }
        self.address.clone()
    }
}

/// The file the paired devices are kept in, for the next time Lantern runs.
pub struct DevicesFile {
    file: GuardedFile,
    /// The last write failed: it lacks a phone that was paired, or still has
    /// one that was removed.
    behind: bool,
    /// A worker is trying that write again.
    pub retrying: bool,
}

impl DevicesFile {
    /// The file at `path` and the devices in it: none if it can't be read.
    pub fn read(path: PathBuf) -> (DevicesFile, Vec<Device>) {
        let (file, devices) = GuardedFile::read(path, |json| {
            serde_json::from_str(json).map_err(|err| err.to_string())
        });
        if let Some(error) = &file.unreadable {
            log(format!("remote: {}: {error}", file.path.display()));
        }
        let file = DevicesFile {
            file,
            behind: false,
            retrying: false,
        };
        (file, devices)
    }

    /// Writes `devices` to the file ([`GuardedFile::write`]).
    pub fn save(&mut self, saving: &Saving, devices: &[Device]) -> Result<(), WriteError> {
        let saved = serde_json::to_vec_pretty(devices)
            .map_err(|err| WriteError::Refused(err.to_string()))
            .and_then(|json| self.file.write(saving, &json));
        self.behind = saved.is_err();
        saved
    }

    /// The same, if the last write failed.
    pub fn catch_up(&mut self, saving: &Saving, devices: &[Device]) -> Result<(), WriteError> {
        match self.behind {
            true => self.save(saving, devices),
            false => Ok(()),
        }
    }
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
        let path = dir.join("data/remote-devices.json");
        let (mut file, none) = DevicesFile::read(path.clone());
        assert!(none.is_empty());
        let [id, name, token] = ["1", "Ana's phone", "secret"].map(String::from);
        let role = Role::Clicker { section: None };
        let devices = [Device {
            id,
            name,
            token,
            role,
        }];
        let saving = Saving::default();
        file.save(&saving, &devices).unwrap();
        assert_eq!(DevicesFile::read(path.clone()).1, devices);

        // One changed outside Lantern is left as it is, and so is one that
        // can't be read, until it is gone.
        std::fs::write(&path, "[]").unwrap();
        let refused = file.save(&saving, &devices);
        assert!(matches!(refused, Err(WriteError::Refused(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[]");
        std::fs::write(&path, "[{},]").unwrap();
        let (mut file, none) = DevicesFile::read(path.clone());
        assert!(none.is_empty());
        assert!(file.save(&saving, &devices).is_err() && file.behind);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[{},]");
        std::fs::remove_file(&path).unwrap();
        for _ in 0..2 {
            file.save(&saving, &devices).unwrap();
        }
        assert!(!file.behind);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
