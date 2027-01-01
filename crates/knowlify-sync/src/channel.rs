//! The encrypted connection between two devices: the Noise protocol, as in WireGuard.

use std::io::{Read, Write};

use serde::de::DeserializeOwned;
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use snow::{Builder, HandshakeState, TransportState};

use crate::{hex, SyncError};

const KNOWN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const WITH_CODE: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";

/// Both sides must mean the same protocol.
const PROLOGUE: &[u8] = b"knowlify-sync 1";

/// Largest encrypted part, set by the Noise protocol, and what it adds to a part.
const MAX_PART: usize = 65_535;
const TAG: usize = 16;

/// Largest list of notes (enough for 100 000) and largest note in bytes; what claims to be larger is refused.
pub(crate) const MAX_HEAD: usize = 32 * 1024 * 1024;
const MAX_BODY: usize = knowlify_core::ink::MAX_FILE_MEGABYTES as usize * 1024 * 1024;

/// A connection to another device.
pub trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

/// The secret and the public key of a device. Whoever knows the public key recognizes the device.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Keys {
    secret: Vec<u8>,
    public: Vec<u8>,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Keys({})", name_of(&self.public))
    }
}

impl Keys {
    /// New random ones.
    pub fn new() -> Result<Self, SyncError> {
        let pair = builder(KNOWN)?.generate_keypair()?;
        Ok(Keys {
            secret: pair.private,
            public: pair.public,
        })
    }

    /// The public one.
    pub fn public(&self) -> &[u8] {
        &self.public
    }
}

/// The short name of the device with this public key.
pub fn name_of(public: &[u8]) -> String {
    hex(&Sha256::digest(public)[..8])
}

fn builder(pattern: &str) -> Result<Builder<'_>, SyncError> {
    Ok(Builder::new(pattern.parse()?).prologue(PROLOGUE)?)
}

pub(crate) fn send_part(stream: &mut impl Stream, part: &[u8]) -> Result<(), SyncError> {
    let len = u16::try_from(part.len()).map_err(|_| SyncError::Protocol)?;
    stream.write_all(&len.to_be_bytes())?;
    stream.write_all(part)?;
    Ok(())
}

pub(crate) fn receive_part(stream: &mut impl Stream) -> Result<Vec<u8>, SyncError> {
    let mut len = [0; 2];
    stream.read_exact(&mut len)?;
    let mut part = vec![0; usize::from(u16::from_be_bytes(len))];
    stream.read_exact(&mut part)?;
    Ok(part)
}

/// A connection nobody else can read or change.
pub struct Channel<S> {
    stream: S,
    noise: TransportState,
    /// The public key of the other device.
    pub peer: Vec<u8>,
}

impl<S: Stream> Channel<S> {
    /// Makes the connection secure. `calls` = this side began it. `code` is a secret both sides have; without
    /// one the caller must check [`Self::peer`].
    pub fn open(
        mut stream: S,
        keys: &Keys,
        code: Option<&[u8; 32]>,
        calls: bool,
    ) -> Result<Self, SyncError> {
        let mut builder = builder(if code.is_some() { WITH_CODE } else { KNOWN })?;
        builder = builder.local_private_key(&keys.secret)?;
        if let Some(code) = code {
            builder = builder.psk(3, code)?;
        }
        let mut noise: HandshakeState = if calls {
            builder.build_initiator()?
        } else {
            builder.build_responder()?
        };
        let mut buffer = vec![0; MAX_PART];
        while !noise.is_handshake_finished() {
            if noise.is_my_turn() {
                let len = noise.write_message(&[], &mut buffer)?;
                send_part(&mut stream, &buffer[..len])?;
                stream.flush()?;
            } else {
                noise.read_message(&receive_part(&mut stream)?, &mut buffer)?;
            }
        }
        let peer = noise.get_remote_static().ok_or(SyncError::Untrusted)?;
        let peer = peer.to_vec();
        let noise = noise.into_transport_mode()?;
        Ok(Channel {
            stream,
            noise,
            peer,
        })
    }

    /// What the parts travel over.
    pub fn stream(&mut self) -> &mut S {
        &mut self.stream
    }

    pub(crate) fn send_bytes(&mut self, bytes: &[u8]) -> Result<(), SyncError> {
        let mut buffer = vec![0; MAX_PART];
        for part in bytes.chunks(MAX_PART - TAG) {
            let len = self.noise.write_message(part, &mut buffer)?;
            send_part(&mut self.stream, &buffer[..len])?;
        }
        Ok(())
    }

    fn receive_bytes(&mut self, len: usize) -> Result<Vec<u8>, SyncError> {
        let mut bytes = Vec::new();
        let mut buffer = vec![0; MAX_PART];
        while bytes.len() < len {
            let part = receive_part(&mut self.stream)?;
            let count = self.noise.read_message(&part, &mut buffer)?;
            if count == 0 || bytes.len() + count > len {
                return Err(SyncError::Protocol);
            }
            bytes.extend_from_slice(&buffer[..count]);
        }
        Ok(bytes)
    }

    /// Sends a message and the content of a note (or nothing).
    pub fn send(&mut self, head: &impl Serialize, body: &[u8]) -> Result<(), SyncError> {
        let head = serde_json::to_vec(head).map_err(|_| SyncError::Protocol)?;
        if head.len() > MAX_HEAD || body.len() > MAX_BODY {
            return Err(SyncError::Protocol);
        }
        let mut sizes = [0; 16];
        sizes[..8].copy_from_slice(&(head.len() as u64).to_be_bytes());
        sizes[8..].copy_from_slice(&(body.len() as u64).to_be_bytes());
        self.send_bytes(&sizes)?;
        self.send_bytes(&head)?;
        self.send_bytes(body)?;
        self.stream.flush()?;
        Ok(())
    }

    /// Waits for a message and the content of a note.
    pub fn receive<T: DeserializeOwned>(&mut self) -> Result<(T, Vec<u8>), SyncError> {
        let sizes = self.receive_bytes(16)?;
        let size = |bytes: &[u8]| {
            let bytes = bytes.try_into().map_err(|_| SyncError::Protocol)?;
            usize::try_from(u64::from_be_bytes(bytes)).map_err(|_| SyncError::Protocol)
        };
        let (head, body) = (size(&sizes[..8])?, size(&sizes[8..])?);
        if head > MAX_HEAD || body > MAX_BODY {
            return Err(SyncError::Protocol);
        }
        let head = self.receive_bytes(head)?;
        let head = serde_json::from_slice(&head).map_err(|_| SyncError::Protocol)?;
        Ok((head, self.receive_bytes(body)?))
    }
}
