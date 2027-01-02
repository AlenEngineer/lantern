//! The phones paired with the app, each with a name and a token of its own,
//! and the code that pairs the next one.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::Command;

/// The most letters a device's name may have. The page's name field says it too.
pub(crate) const LONGEST_NAME: usize = 40;

/// A phone that was paired.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// What [`Server::remove`](crate::Server::remove) takes.
    pub id: String,
    /// What whoever holds it called it.
    pub name: String,
    /// What its requests carry: whoever has it is this device.
    pub token: String,
    /// What it may do. One kept before there were roles is an owner.
    #[serde(default)]
    pub role: Role,
}

/// What a phone may do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Role {
    /// Everything the remote can.
    #[default]
    Owner,
    /// Only [`Command::Next`] and [`Command::Prev`].
    Clicker {
        /// The one section it is kept to, by the app's own name for it
        /// ([`Step::lock`](crate::Step::lock)): the app refuses what would
        /// leave it. `None` is anywhere.
        section: Option<String>,
    },
}

impl Role {
    pub(crate) fn allows(&self, command: &Command) -> bool {
        match self {
            Role::Owner => true,
            Role::Clicker { .. } => matches!(command, Command::Next | Command::Prev),
        }
    }
}

/// The paired devices and the pairing code. The app keeps one for as long as
/// it runs, so both outlast a [`Server`](crate::Server) that is restarted.
pub struct Devices(Mutex<Known>);

struct Known {
    code: String,
    paired: Vec<Device>,
}

/// What a phone sends to be paired.
#[derive(Deserialize)]
pub(crate) struct Join {
    pair: String,
    name: String,
}

/// Why a phone wasn't paired.
pub(crate) enum Refusal {
    /// Its code was used or replaced, or never was one.
    OldCode,
    /// Its name is empty, or longer than [`LONGEST_NAME`].
    BadName,
    /// Another device has its name.
    NameTaken,
}

impl Devices {
    /// The devices in `paired`, and a new pairing code.
    pub fn new(paired: Vec<Device>) -> Devices {
        let code = new_code();
        Devices(Mutex::new(Known { code, paired }))
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The paired devices, the last paired last.
    pub fn list(&self) -> Vec<Device> {
        self.known().paired.clone()
    }

    /// The code that pairs one phone. Once it has, or a device was removed,
    /// there is another.
    pub fn code(&self) -> String {
        self.known().code.clone()
    }

    /// Replaces the pairing code. The devices already paired stay so.
    pub fn renew_code(&self) {
        self.known().code = new_code();
    }

    /// Pairs a phone and uses up the code it gave.
    pub(crate) fn pair(&self, join: &Join) -> Result<Device, Refusal> {
        let name = join.name.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut known = self.known();
        if join.pair != known.code {
            return Err(Refusal::OldCode);
        }
        if name.is_empty() || name.chars().count() > LONGEST_NAME {
            return Err(Refusal::BadName);
        }
        if known.paired.iter().any(|device| device.name == name) {
            return Err(Refusal::NameTaken);
        }
        let device = Device {
            id: format!("{:016x}", random()),
            name,
            token: format!("{:016x}{:016x}", random(), random()),
            role: Role::Owner,
        };
        known.paired.push(device.clone());
        known.code = new_code();
        Ok(device)
    }

    /// The role of the paired device that has `token`: `None` if none has.
    pub(crate) fn role(&self, token: &str) -> Option<Role> {
        let known = self.known();
        let device = known.paired.iter().find(|d| d.token == token)?;
        Some(device.role.clone())
    }

    /// Gives the device `id` the role `role`, and says whether there is one.
    /// While a server runs, [`Server::set_role`](crate::Server::set_role)
    /// tells the phone too.
    pub fn set_role(&self, id: &str, role: Role) -> bool {
        let mut known = self.known();
        let device = known.paired.iter_mut().find(|device| device.id == id);
        device.map(|device| device.role = role).is_some()
    }

    /// Forgets the device `id`, and gives it back if there was one. The code
    /// is replaced with it: the device may have seen it, and would be back.
    pub(crate) fn remove(&self, id: &str) -> Option<Device> {
        let mut known = self.known();
        let at = known.paired.iter().position(|device| device.id == id)?;
        known.code = new_code();
        Some(known.paired.remove(at))
    }
}

/// Twelve hex digits: short enough to type, and too many to guess over a network.
fn new_code() -> String {
    format!("{:012x}", random() >> 16)
}

/// Each `RandomState` is keyed from the system's randomness.
fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}
