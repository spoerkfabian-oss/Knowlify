//! Keeping the vault alike with the user's other devices: the part on the background thread.

use std::path::PathBuf;
use std::sync::Arc;

use knowlify_core::settings;
use knowlify_core::vault::Vault;
use knowlify_sync::engine::{Engine, Status};
use knowlify_sync::SyncError;

/// What the user can ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Exchange the notes of this vault from now on, also after the next start; or stop doing so.
    TurnOn(bool),
    /// Show a code for another device.
    ShowCode,
    /// The code that another device shows, and where that is; empty = look for it.
    EnterCode(String, String),
    /// Done with getting to know a device.
    EndPairing,
    /// Never connect with this device again.
    Forget(String),
}

/// How it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Nothing is exchanged.
    Off,
    /// The user has chosen this other vault for it. Two vaults would be mixed on the other devices.
    OtherVault(PathBuf),
    /// Notes are exchanged.
    On(Status),
    /// It does not work; the reason.
    Failed(String),
}

/// Owns the engine.
pub struct Devices {
    /// Settings folder.
    settings: PathBuf,
    vault: Vault,
    engine: Option<Engine>,
    /// Another window has the engine. It may be closed some day.
    is_waiting: bool,
    report: Arc<dyn Fn(State) + Send + Sync>,
}

impl Devices {
    /// Begins if the user wants this vault to be exchanged. `report` gets every new state, on any thread.
    pub fn start(
        settings: PathBuf,
        vault: Vault,
        report: impl Fn(State) + Send + Sync + 'static,
    ) -> Self {
        let mut devices = Devices {
            settings,
            vault,
            engine: None,
            is_waiting: false,
            report: Arc::new(report),
        };
        match settings::synced_vault(&devices.settings) {
            None => (devices.report)(State::Off),
            Some(synced) if synced == devices.vault.root() => devices.begin(),
            Some(other) => (devices.report)(State::OtherVault(other)),
        }
        devices
    }

    fn begin(&mut self) {
        let report = self.report.clone();
        let folder = self.settings.join("devices");
        let begun = Engine::start(
            self.vault.clone(),
            &folder,
            computer_name(),
            move |status| {
                report(State::On(status));
            },
        );
        let was_waiting = std::mem::replace(&mut self.is_waiting, false);
        match begun {
            Ok(engine) => self.engine = Some(engine),
            Err(e) => {
                self.is_waiting = matches!(e, SyncError::InUse);
                if !was_waiting || !self.is_waiting {
                    (self.report)(State::Failed(e.to_string()));
                }
            }
        }
    }

    /// Whether [`Self::try_again`] should be called now and then.
    pub fn is_waiting(&self) -> bool {
        self.is_waiting
    }

    /// Begins if the other window is closed now.
    pub fn try_again(&mut self) {
        if self.is_waiting {
            self.begin();
        }
    }

    /// A note was written.
    pub fn note_changed(&self) {
        if let Some(engine) = &self.engine {
            engine.note_changed();
        }
    }

    /// Does what the user asked for.
    pub fn handle(&mut self, ask: Ask) {
        if let Ask::TurnOn(on) = ask {
            self.turn(on);
            return;
        }
        let Some(engine) = &self.engine else {
            return;
        };
        let result = match ask {
            Ask::TurnOn(_) => Ok(()),
            Ask::ShowCode => engine.show_code(),
            Ask::EnterCode(code, place) => {
                engine.enter_code(&code, Some(&place));
                Ok(())
            }
            Ask::EndPairing => {
                engine.end_pairing();
                Ok(())
            }
            Ask::Forget(id) => engine.forget(&id),
        };
        if let Err(e) = result {
            (self.report)(State::Failed(e.to_string()));
        }
    }

    fn turn(&mut self, on: bool) {
        let vault = on.then(|| self.vault.root());
        if let Err(e) = settings::remember_synced(&self.settings, vault) {
            let text = format!("Knowlify cannot remember this setting: {e}");
            (self.report)(State::Failed(text));
            return;
        }
        self.engine = None;
        self.is_waiting = false;
        if on {
            self.begin();
        } else {
            (self.report)(State::Off);
        }
    }
}

/// What the other devices call this one.
fn computer_name() -> String {
    let name = if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else {
        std::fs::read_to_string("/etc/hostname").ok()
    };
    let name = name.unwrap_or_default().trim().to_owned();
    if name.is_empty() {
        "Computer".to_owned()
    } else {
        name
    }
}
