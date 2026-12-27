//! The small packets with which devices in the same network find each other.

use std::net::{Ipv4Addr, SocketAddrV4};

/// The UDP port for beacons, and the TCP port tried first for connections.
pub const PORT: u16 = 47_819;

const MAGIC: &[u8; 5] = b"KNFY1";
const REPLY: u8 = 1;
const PAIRING: u8 = 2;
const NAME: usize = 16;
const LEN: usize = 5 + 1 + 2 + 2 * NAME;

/// What a device tells the network about itself. Nothing secret: two short names that only mean something to
/// devices that know each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beacon {
    /// The device, see [`crate::channel::name_of`].
    pub device: String,
    /// The state of its notes, see [`crate::store::Store::digest`].
    pub digest: String,
    /// The TCP port for connections.
    pub port: u16,
    /// Answers another beacon, so it needs no answer.
    pub is_reply: bool,
    /// Shows a code and waits for a device that knows it.
    pub is_pairing: bool,
}

impl Beacon {
    /// The packet.
    pub fn to_bytes(&self) -> Vec<u8> {
        let flags = u8::from(self.is_reply) * REPLY + u8::from(self.is_pairing) * PAIRING;
        let mut bytes = MAGIC.to_vec();
        bytes.push(flags);
        bytes.extend(self.port.to_be_bytes());
        bytes.extend(self.device.bytes());
        bytes.extend(self.digest.bytes());
        bytes
    }

    /// Reads a packet; `None` if it is something else.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let rest = bytes.strip_prefix(MAGIC)?;
        if bytes.len() != LEN || !rest[3..].iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        let text = |part: &[u8]| String::from_utf8_lossy(part).into_owned();
        Some(Beacon {
            device: text(&rest[3..3 + NAME]),
            digest: text(&rest[3 + NAME..]),
            port: u16::from_be_bytes([rest[1], rest[2]]),
            is_reply: rest[0] & REPLY != 0,
            is_pairing: rest[0] & PAIRING != 0,
        })
    }
}

/// This device's address in every network, each with the address that reaches all devices there.
pub fn networks() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    let all = if_addrs::get_if_addrs().unwrap_or_default().into_iter();
    all.filter_map(|network| match network.addr {
        if_addrs::IfAddr::V4(v4) if !v4.is_loopback() => Some((v4.ip, v4.broadcast?)),
        _ => None,
    })
    .collect()
}

/// Reads an address typed by the user, with or without a port.
pub fn address(typed: &str) -> Option<SocketAddrV4> {
    let typed = typed.trim();
    let ip = |ip: Ipv4Addr| SocketAddrV4::new(ip, PORT);
    typed.parse().ok().or_else(|| typed.parse().ok().map(ip))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_are_read_and_others_ignored() {
        let beacon = Beacon {
            device: "0123456789abcdef".into(),
            digest: "fedcba9876543210".into(),
            port: 47_820,
            is_reply: false,
            is_pairing: true,
        };
        let bytes = beacon.to_bytes();
        assert_eq!(Beacon::from_bytes(&bytes), Some(beacon));
        for len in 0..bytes.len() {
            assert_eq!(Beacon::from_bytes(&bytes[..len]), None);
        }
        assert_eq!(Beacon::from_bytes(&[0xff; LEN]), None);
        let mut odd = bytes;
        odd[LEN - 1] = 0xc3;
        assert_eq!(Beacon::from_bytes(&odd), None);
    }

    #[test]
    fn typed_addresses_may_have_a_port() {
        assert_eq!(address(" 192.168.1.5 ").unwrap().port(), PORT);
        assert_eq!(address("192.168.1.5:80").unwrap().port(), 80);
        assert_eq!(address("zuhause"), None);
    }
}
