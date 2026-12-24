//! Reading numbers and texts from a slice without ever going past its end.

use super::Broken;

/// A place in a slice.
#[derive(Clone)]
pub(super) struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

/// The head of a block, after which its fixed part follows.
pub(super) struct Block<'a> {
    /// The block, from its first byte; reads on after the head.
    pub bytes: Bytes<'a>,
    /// Yes/no properties.
    pub properties: u32,
    /// Which optional fields there are.
    pub fields: u32,
    /// Where the optional fields begin.
    extra: usize,
}

impl<'a> Block<'a> {
    /// Goes to the optional fields. Returns which ones there are.
    pub fn optional(&mut self) -> Result<u32, Broken> {
        if self.extra == 0 {
            return Ok(0);
        }
        self.bytes.seek(self.extra)?;
        Ok(self.fields)
    }

    /// The optional fields: which ones there are, and their content.
    pub fn optional_bytes(mut self) -> Result<(u32, Bytes<'a>), Broken> {
        Ok((self.optional()?, self.bytes))
    }
}

impl<'a> Bytes<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Bytes { data, at: 0 }
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8], Broken> {
        let rest = self.data.get(self.at..).ok_or(Broken::End)?;
        let taken = rest.get(..count).ok_or(Broken::End)?;
        self.at += count;
        Ok(taken)
    }

    pub fn skip(&mut self, count: usize) -> Result<(), Broken> {
        self.take(count).map(|_| ())
    }

    /// Goes to the byte `at`, counted from the start of the slice.
    pub fn seek(&mut self, at: usize) -> Result<(), Broken> {
        if at > self.data.len() {
            return Err(Broken::End);
        }
        self.at = at;
        Ok(())
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Broken> {
        self.take(N)?.try_into().map_err(|_| Broken::End)
    }

    pub fn u8(&mut self) -> Result<u8, Broken> {
        self.array::<1>().map(|b| b[0])
    }

    pub fn u16(&mut self) -> Result<u16, Broken> {
        self.array().map(u16::from_le_bytes)
    }

    pub fn u32(&mut self) -> Result<u32, Broken> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn i64(&mut self) -> Result<i64, Broken> {
        self.array().map(i64::from_le_bytes)
    }

    pub fn f32(&mut self) -> Result<f32, Broken> {
        self.array().map(f32::from_le_bytes)
    }

    pub fn f64(&mut self) -> Result<f64, Broken> {
        self.array().map(f64::from_le_bytes)
    }

    /// Left, top, right, bottom.
    pub fn rect(&mut self) -> Result<[f64; 4], Broken> {
        Ok([self.f64()?, self.f64()?, self.f64()?, self.f64()?])
    }

    /// A colour, stored as blue, green, red, opacity; returned as red, green, blue, opacity.
    pub fn color(&mut self) -> Result<[u8; 4], Broken> {
        self.array().map(|[b, g, r, a]| [r, g, b, a])
    }

    /// A row of bits, stored after the number of its bytes.
    pub fn flags(&mut self) -> Result<u32, Broken> {
        let size = usize::from(self.u8()?);
        if size > 4 {
            return Err(Broken::Unexpected("flags"));
        }
        let mut all = [0; 4];
        all[..size].copy_from_slice(self.take(size)?);
        Ok(u32::from_le_bytes(all))
    }

    /// `count` UTF-16 units.
    pub fn utf16(&mut self, count: usize) -> Result<Vec<u16>, Broken> {
        let bytes = self.take(count.checked_mul(2).ok_or(Broken::End)?)?;
        let (pairs, _) = bytes.as_chunks::<2>();
        Ok(pairs.iter().map(|p| u16::from_le_bytes(*p)).collect())
    }

    /// Bytes after their number.
    pub fn take_short(&mut self) -> Result<&'a [u8], Broken> {
        let count = self.u16()?.into();
        self.take(count)
    }

    /// A short text after its length.
    pub fn text16(&mut self) -> Result<String, Broken> {
        let count = self.u16()?.into();
        String::from_utf16(&self.utf16(count)?).map_err(|_| Broken::Text)
    }

    /// The part that follows, whose size (which counts itself) comes first.
    pub fn sized(&mut self) -> Result<Bytes<'a>, Broken> {
        let start = self.at;
        let size = self.u32()? as usize;
        if size < 4 {
            return Err(Broken::Unexpected("size"));
        }
        self.seek(start)?;
        let mut part = Bytes::new(self.take(size)?);
        part.at = 4;
        Ok(part)
    }

    /// The block that follows, which must be of this kind.
    pub fn block(&mut self, kind: u16) -> Result<Block<'a>, Broken> {
        let mut bytes = self.sized()?;
        if bytes.u16()? != kind {
            return Err(Broken::Unexpected("kind of block"));
        }
        bytes.head()
    }

    /// The part that follows after its size (which does not count itself), a block without a kind.
    pub fn part(&mut self) -> Result<Block<'a>, Broken> {
        let size = self.u32()? as usize;
        Bytes::new(self.take(size)?).head()
    }

    fn head(self) -> Result<Block<'a>, Broken> {
        let mut bytes = self;
        let extra = bytes.u32()? as usize;
        let properties = bytes.flags()?;
        let fields = bytes.flags()?;
        Ok(Block {
            bytes,
            properties,
            fields,
            extra,
        })
    }
}
