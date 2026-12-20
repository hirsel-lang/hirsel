use crate::Refusal;

#[derive(Clone, Copy)]
pub struct Reader<'a>(pub &'a [u8]);

pub fn invalid() -> Refusal {
    Refusal::Rejected("invalid compiler request".into())
}

impl<'a> Reader<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Refusal> {
        let (part, rest) = self.0.split_at_checked(n).ok_or_else(invalid)?;
        self.0 = rest;
        Ok(part)
    }
    pub fn byte(&mut self) -> Result<u8, Refusal> {
        Ok(self.take(1)?[0])
    }
    pub fn count(&mut self) -> Result<usize, Refusal> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize)
    }
    pub fn word(&mut self) -> Result<u64, Refusal> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn bytes(&mut self) -> Result<&'a [u8], Refusal> {
        let n = self.count()?;
        self.take(n)
    }
    pub fn component(&mut self) -> Result<&'a [u8], Refusal> {
        let n = self.word()?;
        self.take(n.try_into().map_err(|_| invalid())?)
    }
    pub fn text(&mut self) -> Result<&'a str, Refusal> {
        std::str::from_utf8(self.bytes()?).map_err(|_| invalid())
    }
    pub fn finish(self) -> Result<(), Refusal> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(invalid())
        }
    }
}
