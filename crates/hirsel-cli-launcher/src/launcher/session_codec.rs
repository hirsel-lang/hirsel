use super::malformed;
use std::io;

pub struct Reader<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) at: usize,
}

impl<'a> Reader<'a> {
    pub(in crate::launcher) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    pub(in crate::launcher) fn finished(&self) -> bool {
        self.at == self.bytes.len()
    }

    pub(in crate::launcher) fn slice(&mut self) -> io::Result<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }

    pub(super) fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&end| end <= self.bytes.len())
            .ok_or_else(|| malformed("truncated session value"))?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }
    pub fn fixed<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("exact width"))
    }
    pub fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn i32(&mut self) -> io::Result<i32> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn bool(&mut self) -> io::Result<bool> {
        match self.take(1)?[0] {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(malformed("session bool")),
        }
    }
    pub fn bytes(&mut self) -> io::Result<Vec<u8>> {
        Ok(self.slice()?.to_vec())
    }
    pub fn string(&mut self) -> io::Result<String> {
        String::from_utf8(self.bytes()?).map_err(|_| malformed("session string"))
    }
    pub fn strings(&mut self) -> io::Result<Vec<String>> {
        (0..self.count(4)?).map(|_| self.string()).collect()
    }
    pub fn count(&mut self, least: usize) -> io::Result<usize> {
        let n = self.u32()? as usize;
        if n.saturating_mul(least) > self.bytes.len() - self.at {
            return Err(malformed("session count"));
        }
        Ok(n)
    }
    pub fn option<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> io::Result<Option<T>> {
        match self.u32()? {
            0 => Ok(None),
            1 => f(self).map(Some),
            _ => Err(malformed("session option tag")),
        }
    }
}

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn u32(&mut self, x: u32) {
        self.0.extend_from_slice(&x.to_le_bytes());
    }
    pub fn i32(&mut self, x: i32) {
        self.0.extend_from_slice(&x.to_le_bytes());
    }
    pub fn u64(&mut self, x: u64) {
        self.0.extend_from_slice(&x.to_le_bytes());
    }
    pub fn bool(&mut self, x: bool) {
        self.0.push(u8::from(x));
    }
    pub fn len(&mut self, n: usize) {
        self.u32(u32::try_from(n).expect("session count fits u32"));
    }
    pub fn bytes(&mut self, x: &[u8]) {
        self.len(x.len());
        self.0.extend_from_slice(x);
    }
    pub fn strings(&mut self, strings: &[String]) {
        self.len(strings.len());
        for text in strings {
            self.bytes(text.as_bytes());
        }
    }
    pub fn option<T>(&mut self, x: &Option<T>, f: impl FnOnce(&mut Self, &T)) {
        match x {
            None => self.u32(0),
            Some(value) => {
                self.u32(1);
                f(self, value);
            }
        }
    }
}

pub trait Wire: Sized {
    fn put(&self, w: &mut Writer);
    fn get(r: &mut Reader<'_>) -> io::Result<Self>;

    fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        self.put(&mut w);
        w.0
    }
    fn decode(bytes: &[u8]) -> io::Result<Self> {
        let mut r = Reader { bytes, at: 0 };
        let value = Self::get(&mut r)?;
        if r.at != bytes.len() {
            return Err(malformed("trailing session bytes"));
        }
        Ok(value)
    }
}
