use super::Result;

#[derive(Default)]
pub(super) struct Output(pub Vec<u8>);

impl Output {
    pub fn fixed(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v)
    }
    pub fn number(&mut self, mut n: u64) {
        while n >= 128 {
            self.0.push((n as u8) | 128);
            n >>= 7;
        }
        self.0.push(n as u8)
    }
    pub fn bytes(&mut self, v: &[u8]) {
        self.number(v.len() as u64);
        self.fixed(v)
    }
    pub fn text(&mut self, s: &str) {
        self.bytes(s.as_bytes())
    }
    pub fn string(s: &str) -> Vec<u8> {
        let mut out = Self::default();
        out.text(s);
        out.0
    }
    pub fn sorted(&mut self, items: impl Iterator<Item = Vec<u8>>) {
        let mut rows: Vec<_> = items.collect();
        rows.sort_unstable();
        self.number(rows.len() as u64);
        for row in rows {
            self.fixed(&row);
        }
    }
}

pub(super) struct Input<'a>(pub &'a [u8]);

impl<'a> Input<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n).ok_or("truncated App record")?;
        self.0 = rest;
        Ok(head)
    }
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().unwrap())
    }
    pub fn number(&mut self) -> Result<u64> {
        let mut n = 0;
        for shift in (0..64).step_by(7) {
            let [b] = self.array()?;
            if shift == 63 && b > 1 || shift != 0 && b == 0 {
                return Err("noncanonical App integer".into());
            }
            n |= u64::from(b & 127) << shift;
            if b < 128 {
                return Ok(n);
            }
        }
        Err("overflowing App integer".into())
    }
    pub fn version(&mut self) -> Result<()> {
        if self.number()? != 1 {
            return Err("unsupported App version".into());
        }
        Ok(())
    }
    pub fn count(&mut self, max: usize) -> Result<usize> {
        let n = self.number()?;
        if n > max as u64 {
            return Err(format!("App limit {max} exceeded"));
        }
        Ok(n as usize)
    }
    pub fn bytes(&mut self, max: usize) -> Result<&'a [u8]> {
        let n = self.count(max)?;
        self.take(n)
    }
    pub fn text(&mut self) -> Result<&'a str> {
        std::str::from_utf8(self.bytes(65536)?).map_err(|_| "invalid App text".into())
    }
}
