//! The phone remote: the server's lifecycle, the address that pairs a phone
//! and its QR code, and the file the paired devices are kept in. What a
//! command does is the state's to say.

use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use lantern_engine::{FileStamp, write_whole};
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

/// The file the paired devices are kept in, for the next time Lantern runs.
pub struct DevicesFile {
    path: PathBuf,
    /// It was there but couldn't be read, and hasn't been written since.
    unreadable: AtomicBool,
    /// The last write failed: it lacks a phone that was paired, or still has
    /// one that was removed.
    behind: AtomicBool,
}

impl DevicesFile {
    /// The file at `path` and the devices in it: none if it can't be read.
    pub fn read(path: PathBuf) -> (DevicesFile, Vec<Device>) {
        let read = std::fs::read(&path).and_then(|json| Ok(serde_json::from_slice(&json)?));
        let (devices, unreadable) = match read {
            Ok(devices) => (devices, false),
            Err(err) if err.kind() == ErrorKind::NotFound => (Vec::new(), false),
            Err(err) => {
                log(format!("remote: {}: {err}", path.display()));
                (Vec::new(), true)
            }
        };
        let file = DevicesFile {
            path,
            unreadable: unreadable.into(),
            behind: false.into(),
        };
        (file, devices)
    }

    /// Writes `devices` to the file. Refused over one that couldn't be read,
    /// as [`Loaded::save`](crate::config::Loaded::save) is: the phones in it
    /// would be lost. One that is gone is written again.
    pub fn save(&self, _: &Saving, devices: &[Device]) -> Result<(), String> {
        let saved = self.write(devices);
        self.behind.store(saved.is_err(), Ordering::SeqCst);
        saved
    }

    fn write(&self, devices: &[Device]) -> Result<(), String> {
        let path = self.path.display();
        let gone = || matches!(FileStamp::read(&self.path), Ok(FileStamp::MISSING));
        if self.unreadable.load(Ordering::SeqCst) && !gone() {
            return Err(format!(
                "not saved, because {path} couldn't be read: fix it, then restart Lantern"
            ));
        }
        let json = serde_json::to_vec_pretty(devices).map_err(|err| err.to_string())?;
        self.path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| write_whole(&self.path, &json))
            .map_err(|err| format!("{path}: {err}"))?;
        self.unreadable.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// Whether the last write failed, and is to be tried again.
    pub fn is_behind(&self) -> bool {
        self.behind.load(Ordering::SeqCst)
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
        let (file, none) = DevicesFile::read(path.clone());
        assert!(none.is_empty());
        let [id, name, token] = ["1", "Ana's phone", "secret"].map(String::from);
        let devices = [Device { id, name, token }];
        let saving = Saving::default();
        file.save(&saving, &devices).unwrap();
        assert_eq!(DevicesFile::read(path.clone()).1, devices);

        // One that can't be read is left as it is, until it is gone.
        std::fs::write(&path, "[{},]").unwrap();
        let (file, none) = DevicesFile::read(path.clone());
        assert!(none.is_empty());
        assert!(file.save(&saving, &devices).is_err() && file.is_behind());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[{},]");
        std::fs::remove_file(&path).unwrap();
        for _ in 0..2 {
            file.save(&saving, &devices).unwrap();
        }
        assert!(!file.is_behind());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
