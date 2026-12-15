//! The canonical byte codec of the driver records: minimal unsigned LEB128
//! numbers, length-framed bytes and texts. A reader refuses a non-minimal number,
//! a frame past the end and trailing bytes, so each value has one encoding.

use super::DriverAbiError;

/// The largest frame or count a reader accepts. Real inventories are far smaller.
const FRAME_MAX: u64 = 1 << 24;

#[derive(Default)]
pub(crate) struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    pub(crate) fn number(&mut self, mut number: u64) {
        loop {
            let low = (number & 0x7f) as u8;
            number >>= 7;
            if number == 0 {
                self.bytes.push(low);
                return;
            }
            self.bytes.push(low | 0x80);
        }
    }

    pub(crate) fn flag(&mut self, flag: bool) {
        self.number(u64::from(flag));
    }

    pub(crate) fn raw(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    pub(crate) fn frame(&mut self, bytes: &[u8]) {
        self.number(bytes.len() as u64);
        self.raw(bytes);
    }

    pub(crate) fn text(&mut self, text: &str) {
        self.frame(text.as_bytes());
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    fn malformed(what: &str) -> DriverAbiError {
        DriverAbiError::Malformed(what.to_owned())
    }

    pub(crate) fn number(&mut self) -> Result<u64, DriverAbiError> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = self
                .bytes
                .split_first()
                .ok_or_else(|| Self::malformed("number past the end"))?;
            self.bytes = rest;
            let low = u64::from(byte & 0x7f);
            if shift == 63 && low > 1 {
                return Err(Self::malformed("number over 64 bits"));
            }
            value |= low << shift;
            if byte & 0x80 == 0 {
                if byte == 0 && shift != 0 {
                    return Err(Self::malformed("non-minimal number"));
                }
                return Ok(value);
            }
        }
        Err(Self::malformed("number over 64 bits"))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, DriverAbiError> {
        u32::try_from(self.number()?).map_err(|_| Self::malformed("number over 32 bits"))
    }

    pub(crate) fn flag(&mut self) -> Result<bool, DriverAbiError> {
        match self.number()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Self::malformed("flag other than 0 or 1")),
        }
    }

    pub(crate) fn count(&mut self) -> Result<usize, DriverAbiError> {
        let count = self.number()?;
        if count > FRAME_MAX || count > self.bytes.len() as u64 {
            return Err(Self::malformed("count past the end"));
        }
        Ok(count as usize)
    }

    pub(crate) fn raw<const N: usize>(&mut self) -> Result<[u8; N], DriverAbiError> {
        if self.bytes.len() < N {
            return Err(Self::malformed("fixed bytes past the end"));
        }
        let (head, rest) = self.bytes.split_at(N);
        self.bytes = rest;
        Ok(head.try_into().expect("split at N"))
    }

    pub(crate) fn frame(&mut self) -> Result<&'a [u8], DriverAbiError> {
        let length = self.count()?;
        let (head, rest) = self.bytes.split_at(length);
        self.bytes = rest;
        Ok(head)
    }

    pub(crate) fn text(&mut self) -> Result<String, DriverAbiError> {
        let bytes = self.frame()?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| Self::malformed("text is not UTF-8"))
    }

    pub(crate) fn end(self) -> Result<(), DriverAbiError> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(Self::malformed("trailing bytes"))
        }
    }
}
