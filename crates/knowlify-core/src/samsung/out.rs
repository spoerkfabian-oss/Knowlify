//! Writing numbers and texts the way Samsung Notes does.

use sha2::{Digest as _, Sha256};

/// The checksum of `data`.
pub(super) fn checksum(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

/// Bytes to which more are added at the end.
#[derive(Debug, Default, Clone)]
pub(super) struct Out(pub Vec<u8>);

impl Out {
    pub fn raw(mut self, bytes: &[u8]) -> Self {
        self.0.extend(bytes);
        self
    }

    pub fn u8(self, n: u8) -> Self {
        self.raw(&[n])
    }

    pub fn u16(self, n: u16) -> Self {
        self.raw(&n.to_le_bytes())
    }

    pub fn u32(self, n: u32) -> Self {
        self.raw(&n.to_le_bytes())
    }

    pub fn i64(self, n: i64) -> Self {
        self.raw(&n.to_le_bytes())
    }

    pub fn f32(self, n: f32) -> Self {
        self.raw(&n.to_le_bytes())
    }

    pub fn f64(self, n: f64) -> Self {
        self.raw(&n.to_le_bytes())
    }

    /// Left, top, right, bottom.
    pub fn rect(self, rect: [f64; 4]) -> Self {
        rect.into_iter().fold(self, Out::f64)
    }

    /// Red, green, blue, opacity, which are stored in another order.
    pub fn color(self, [r, g, b, a]: [u8; 4]) -> Self {
        self.raw(&[b, g, r, a])
    }

    pub fn zeros(mut self, count: usize) -> Self {
        self.0.resize(self.0.len() + count, 0);
        self
    }

    /// A row of bits after the number of its bytes, here `size`.
    pub fn bits(self, size: u8, bits: u32) -> Self {
        self.u8(size)
            .raw(&bits.to_le_bytes()[..usize::from(size.min(4))])
    }

    /// Text without its length.
    pub fn utf16(self, text: &str) -> Self {
        text.encode_utf16().fold(self, Out::u16)
    }

    /// A short text after its length.
    pub fn text16(self, text: &str) -> Self {
        self.u16(text.encode_utf16().count() as u16).utf16(text)
    }

    /// The size of `content` (which does not count itself), then the content.
    pub fn after_size(self, content: &Out) -> Self {
        self.u32(content.0.len() as u32).raw(&content.0)
    }

    /// A block, see [`super::bytes::Block`]. The bits come with the number of their bytes.
    pub fn block(
        self,
        kind: u16,
        properties: (u8, u32),
        fields: (u8, u32),
        fixed: &Out,
        optional: &Out,
    ) -> Self {
        let head = 4 + 2 + 4 + 1 + usize::from(properties.0) + 1 + usize::from(fields.0);
        let start = head + fixed.0.len();
        let has_optional = !optional.0.is_empty();
        self.u32((start + optional.0.len()) as u32)
            .u16(kind)
            .u32(if has_optional { start as u32 } else { 0 })
            .bits(properties.0, properties.1)
            .bits(fields.0, fields.1)
            .raw(&fixed.0)
            .raw(&optional.0)
    }
}
