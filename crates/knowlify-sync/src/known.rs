//! The keys of this device and the devices it knows.

use std::fs;
use std::io;
use std::net::SocketAddrV4;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::channel::{name_of, Keys};
use crate::store::write_file;
use crate::SyncError;

/// Another device of the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// By this it is recognized.
    pub public: Vec<u8>,
    /// What it calls itself.
    pub name: String,
    /// Where it was the last time.
    pub address: Option<SocketAddrV4>,
    /// When both were alike the last time, in milliseconds since 1970.
    pub last: Option<i64>,
}

impl Device {
    /// Its short name.
    pub fn id(&self) -> String {
        name_of(&self.public)
    }
}

#[derive(Serialize, Deserialize)]
struct Content {
    keys: Keys,
    devices: Vec<Device>,
}

/// The file with the keys and the known devices. Only the user can read it.
pub struct Known {
    file: PathBuf,
    content: Content,
}

impl Known {
    /// Opens or makes the file in `folder`. A damaged file is not replaced: with new keys no other device
    /// would recognize this one.
    pub fn open(folder: &Path) -> Result<Self, SyncError> {
        let file = folder.join("devices.json");
        let content = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::from)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Content {
                keys: Keys::new()?,
                devices: Vec::new(),
            },
            Err(e) => return Err(e.into()),
        };
        let known = Known { file, content };
        known.keep()?;
        Ok(known)
    }

    fn keep(&self) -> io::Result<()> {
        write_file(&self.file, &serde_json::to_vec(&self.content)?)
    }

    /// The keys of this device.
    pub fn keys(&self) -> &Keys {
        &self.content.keys
    }

    /// All known devices.
    pub fn devices(&self) -> &[Device] {
        &self.content.devices
    }

    /// Whether the device with this public key is known.
    pub fn knows(&self, public: &[u8]) -> bool {
        self.content.devices.iter().any(|d| d.public == public)
    }

    /// Adds a device, or gives a known one its new name.
    pub fn add(&mut self, public: Vec<u8>, name: String) -> io::Result<()> {
        let old = self.content.devices.iter_mut();
        match old.into_iter().find(|d| d.public == public) {
            Some(device) => device.name = name,
            None => self.content.devices.push(Device {
                public,
                name,
                address: None,
                last: None,
            }),
        }
        self.keep()
    }

    /// Changes what is known about the device `id`.
    pub fn update(&mut self, id: &str, change: impl FnOnce(&mut Device)) -> io::Result<()> {
        let Some(device) = self.content.devices.iter_mut().find(|d| d.id() == id) else {
            return Ok(());
        };
        let before = device.clone();
        change(device);
        if *device == before {
            return Ok(());
        }
        self.keep()
    }

    /// Forgets the device `id`: it can no longer connect.
    pub fn forget(&mut self, id: &str) -> io::Result<()> {
        self.content.devices.retain(|d| d.id() != id);
        self.keep()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_are_remembered_and_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let mut known = Known::open(dir.path()).unwrap();
        let other = Keys::new().unwrap();
        known.add(other.public().to_vec(), "Tablet".into()).unwrap();
        known.add(other.public().to_vec(), "Tab".into()).unwrap();
        let id = known.devices()[0].id();
        known.update(&id, |d| d.last = Some(5)).unwrap();
        let mut again = Known::open(dir.path()).unwrap();
        assert!(again.keys() == known.keys() && again.knows(other.public()));
        assert_eq!(again.devices(), known.devices());
        assert_eq!(
            (again.devices().len(), &*again.devices()[0].name),
            (1, "Tab")
        );
        again.forget(&id).unwrap();
        assert!(!Known::open(dir.path()).unwrap().knows(other.public()));
        fs::write(dir.path().join("devices.json"), "{").unwrap();
        assert!(Known::open(dir.path()).is_err());
        assert_eq!(fs::read(dir.path().join("devices.json")).unwrap(), b"{");
    }
}
