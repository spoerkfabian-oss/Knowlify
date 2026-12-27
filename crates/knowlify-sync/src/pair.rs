//! How two devices get to know each other: one shows six digits, the user types them on the other.
//!
//! The digits are checked with SPAKE2: whoever listens or stands in between learns nothing to try codes
//! with, and has one guess for each connection.

use sha2::{Digest as _, Sha256};
use spake2::{Ed25519Group, Identity, Password, Spake2};

use crate::channel::{receive_part, send_part, Channel, Keys, Stream};
use crate::SyncError;

/// Digits of a code.
pub const DIGITS: usize = 6;

/// A new random code.
pub fn new_code() -> Result<String, SyncError> {
    let number = getrandom::u64().map_err(std::io::Error::from)?;
    // The remainder is as good as evenly spread: 2^64 is so much larger.
    let number = number % 10_u64.pow(DIGITS as u32);
    Ok(format!("{number:0DIGITS$}"))
}

/// Connects to a device that both sides know the `code` for. If it was wrong, that shows at the latest
/// with the first message.
pub fn pair<S: Stream>(
    mut stream: S,
    keys: &Keys,
    code: &str,
    calls: bool,
) -> Result<Channel<S>, SyncError> {
    let digits: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let password = Password::new(digits.as_bytes());
    let (a, b) = (Identity::new(b"calls"), Identity::new(b"answers"));
    let (secret, message) = if calls {
        Spake2::<Ed25519Group>::start_a(&password, &a, &b)
    } else {
        Spake2::<Ed25519Group>::start_b(&password, &a, &b)
    };
    send_part(&mut stream, &message)?;
    stream.flush()?;
    let secret = secret.finish(&receive_part(&mut stream)?);
    let secret = secret.map_err(|_| SyncError::Untrusted)?;
    let secret: [u8; 32] = Sha256::digest(&secret).into();
    Channel::open(stream, keys, Some(&secret), calls)
}
