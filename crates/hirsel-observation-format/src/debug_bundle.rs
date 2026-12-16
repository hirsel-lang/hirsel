use std::io::Read;
use std::ops::Range;

pub const MAGIC: &[u8; 8] = b"HIRSELDB";
pub const FORMAT: u32 = 1;
pub const NATIVE_DWARF: &str = "native-dwarf";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ContainerError {
    Malformed(&'static str),
    Format(u32),
}

impl std::fmt::Display for ContainerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed(what) => write!(f, "not a debug bundle: {what}"),
            Self::Format(format) => write!(
                f,
                "debug bundle format {format}; this compiler reads format {FORMAT}"
            ),
        }
    }
}

impl std::error::Error for ContainerError {}

pub fn sections(bytes: &[u8]) -> Result<Vec<(String, &[u8])>, ContainerError> {
    Ok(section_table(&mut &*bytes, bytes.len() as u64)?
        .into_iter()
        .map(|(name, range)| (name, &bytes[range.start as usize..range.end as usize]))
        .collect())
}

pub fn section_table(
    input: &mut impl Read,
    length: u64,
) -> Result<Vec<(String, Range<u64>)>, ContainerError> {
    let cut = ContainerError::Malformed("the file ends inside its header");
    let mut header = [0u8; 16];
    input.read_exact(&mut header).map_err(|_| cut.clone())?;
    if &header[..8] != MAGIC {
        return Err(ContainerError::Malformed(
            "the file does not start with HIRSELDB",
        ));
    }
    let format = u32::from_le_bytes(header[8..12].try_into().unwrap());
    if format != FORMAT {
        return Err(ContainerError::Format(format));
    }
    let count = u32::from_le_bytes(header[12..].try_into().unwrap());
    let mut at = 16u64;
    let mut table = Vec::new();
    for _ in 0..count {
        let mut size = [0; 1];
        input.read_exact(&mut size).map_err(|_| cut.clone())?;
        let mut name = vec![0; usize::from(size[0])];
        input.read_exact(&mut name).map_err(|_| cut.clone())?;
        let name = String::from_utf8(name)
            .map_err(|_| ContainerError::Malformed("a section name is not UTF-8"))?;
        let mut len = [0; 8];
        input.read_exact(&mut len).map_err(|_| cut.clone())?;
        let len = u64::from_le_bytes(len);
        at += 9 + u64::from(size[0]);
        if table.iter().any(|(other, _)| other == &name) {
            return Err(ContainerError::Malformed("a section name is repeated"));
        }
        table.push((name, len));
    }
    let mut out = Vec::with_capacity(table.len());
    for (name, len) in table {
        let end = at
            .checked_add(len)
            .filter(|&end| end <= length)
            .ok_or(ContainerError::Malformed("the file ends inside a section"))?;
        out.push((name, at..end));
        at = end;
    }
    if at != length {
        return Err(ContainerError::Malformed("bytes follow the last section"));
    }
    Ok(out)
}
