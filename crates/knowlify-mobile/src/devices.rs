//! Keeping the notes alike with the user's other devices.

use std::path::Path;
use std::sync::Arc;

use knowlify_sync::engine::{self, Engine};

use crate::{failed, NotesFolder, Problem};

/// How it stands with another device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Contact {
    /// Not in the network, or Knowlify is closed there.
    Away,
    /// Found.
    Present,
    /// Notes are being exchanged.
    Busy,
}

/// Another device of the user.
#[derive(Debug, PartialEq, Eq, uniffi::Record)]
pub struct DeviceInfo {
    /// Its short name for [`Devices::forget`].
    pub id: String,
    /// What it calls itself.
    pub name: String,
    /// Whether it is there.
    pub contact: Contact,
    /// When both were alike the last time, in milliseconds since 1970.
    pub last: Option<i64>,
}

/// How far getting to know another device is.
#[derive(Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Pairing {
    /// Nothing is going on.
    Idle,
    /// This code must be typed on the other device.
    Showing {
        /// Six digits.
        code: String,
    },
    /// Looking for the device that shows the typed code.
    Searching,
    /// The device is known now.
    Done {
        /// Its name.
        name: String,
    },
    /// It did not work.
    Failed {
        /// Why, and what the user can do.
        reason: String,
    },
}

/// Everything the user may want to know.
#[derive(Debug, PartialEq, Eq, uniffi::Record)]
pub struct DevicesState {
    /// The known devices.
    pub devices: Vec<DeviceInfo>,
    /// How far getting to know another one is.
    pub pairing: Pairing,
    /// Grows when notes here were changed for another device.
    pub changes: u64,
    /// What did not work the last time.
    pub problems: Vec<String>,
    /// Where this device can be reached.
    pub addresses: Vec<String>,
}

impl From<engine::Status> for DevicesState {
    fn from(status: engine::Status) -> Self {
        let devices = status.devices.into_iter().map(|device| DeviceInfo {
            id: device.id,
            name: device.name,
            contact: match device.contact {
                engine::Contact::Away => Contact::Away,
                engine::Contact::Present => Contact::Present,
                engine::Contact::Busy => Contact::Busy,
            },
            last: device.last,
        });
        DevicesState {
            devices: devices.collect(),
            pairing: match status.pairing {
                engine::Pairing::Idle => Pairing::Idle,
                engine::Pairing::Showing(code) => Pairing::Showing { code },
                engine::Pairing::Searching => Pairing::Searching,
                engine::Pairing::Done(name) => Pairing::Done { name },
                engine::Pairing::Failed(reason) => Pairing::Failed { reason },
            },
            changes: status.changes,
            problems: status.problems,
            addresses: status.addresses,
        }
    }
}

/// Gets the news.
#[uniffi::export(with_foreign)]
pub trait DevicesWatcher: Send + Sync {
    /// It stands like this now. Called from other threads; must return at once.
    fn changed(&self, state: DevicesState);
}

/// Exchanges the notes with the known devices in the same network until it is closed.
#[derive(uniffi::Object)]
pub struct Devices {
    engine: Engine,
}

#[uniffi::export]
impl Devices {
    /// Begins. What must be remembered is kept in the folder `memory`; `name` is what other devices show.
    #[uniffi::constructor]
    pub fn start(
        notes: Arc<NotesFolder>,
        memory: String,
        name: String,
        watcher: Arc<dyn DevicesWatcher>,
    ) -> Result<Arc<Self>, Problem> {
        let tell = move |status: engine::Status| watcher.changed(status.into());
        let engine = Engine::start(notes.vault.clone(), Path::new(&memory), name, tell);
        let engine = engine.map_err(failed)?;
        Ok(Arc::new(Devices { engine }))
    }

    /// A note was changed on this device.
    pub fn note_changed(&self) {
        self.engine.note_changed();
    }

    /// Shows a new code for five minutes.
    pub fn show_code(&self) -> Result<(), Problem> {
        self.engine.show_code().map_err(failed)
    }

    /// The code that another device shows, and where that is; empty = look for it.
    pub fn enter_code(&self, code: String, address: String) {
        self.engine.enter_code(&code, Some(&address));
    }

    /// The user is done with getting to know a device.
    pub fn end_pairing(&self) {
        self.engine.end_pairing();
    }

    /// Never exchanges notes with this device again.
    pub fn forget(&self, id: String) -> Result<(), Problem> {
        self.engine.forget(&id).map_err(failed)
    }
}
