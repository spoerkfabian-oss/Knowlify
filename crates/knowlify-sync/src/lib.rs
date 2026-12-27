//! Keeps the notes of several devices alike: directly, in the same network, without account or cloud.
//!
//! - [`version`]: which of two states of a note is newer.
//! - [`store`]: what this device knows about its notes, and careful changes to them.
//! - [`plan`]: what has to happen so that two devices are alike.
//! - [`channel`]: the encrypted connection; [`pair`]: how two devices get to know each other.
//! - [`session`]: one round of making two devices alike.
//! - [`beacon`], [`known`], [`timing`]: who is in the network, who is known, when to connect.
//! - [`engine`]: all of it together, on threads of its own.

pub mod beacon;
pub mod channel;
pub mod engine;
pub mod known;
pub mod pair;
pub mod plan;
pub mod session;
pub mod store;
pub mod timing;
pub mod version;

/// Why devices could not be made alike. No note is lost or half-written in any case.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    /// The connection broke or the disk failed.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// The other side sent something this version does not understand.
    #[error("The other device sent something unexpected.")]
    Protocol,
    /// The two versions of Knowlify do not fit.
    #[error("Please update Knowlify on both devices.")]
    OtherVersion,
    /// The connection could not be made secure, for example because the code was wrong.
    #[error("The devices do not trust each other. Was the code right?")]
    Untrusted,
    /// The other device is busy with a third one.
    #[error("The other device is busy.")]
    Busy,
    /// Another engine uses the same memory.
    #[error("Another window of Knowlify is already exchanging the notes.")]
    InUse,
}

impl From<snow::Error> for SyncError {
    fn from(_: snow::Error) -> Self {
        SyncError::Untrusted
    }
}

/// `count` random bytes as hexadecimal text.
fn random_name(count: usize) -> std::io::Result<String> {
    let mut bytes = vec![0; count];
    getrandom::fill(&mut bytes).map_err(std::io::Error::from)?;
    Ok(hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
