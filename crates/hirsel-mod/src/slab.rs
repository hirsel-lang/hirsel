const MAGIC: [u8; 8] = *b"HIRSLAB\x02";
pub const HEADER: usize = 8 + 4 * 12;

const LAUNCHER: &[u8] = b"#!/bin/sh\n# hirsel slab ";
const OFFSET_LEN: usize = 8;
pub const SCRIPT_HEADER: usize = LAUNCHER.len() + OFFSET_LEN + 1;

#[cfg(unix)]
fn script_host(script: &[u8]) -> Option<Vec<u8>> {
    let command = script.get(SCRIPT_HEADER..script_offset(script)?)?;
    let quoted = command
        .strip_prefix(b"exec '")?
        .strip_suffix(b"' \"$0\" \"$@\"\n")?;
    let mut host = Vec::with_capacity(quoted.len());
    let mut rest = quoted;
    loop {
        let next = rest.windows(4).position(|w| w == b"'\\''");
        let piece = &rest[..next.unwrap_or(rest.len())];
        if piece.contains(&b'\'') {
            return None;
        }
        host.extend_from_slice(piece);
        let Some(at) = next else { break };
        host.push(b'\'');
        rest = &rest[at + 4..];
    }
    Some(host)
}

#[cfg(unix)]
pub fn script_host_of(path: &std::path::Path) -> std::io::Result<Option<std::path::PathBuf>> {
    use std::io;
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::FileExt as _;

    let Ok(file) = std::fs::File::open(path) else {
        return Ok(None);
    };
    let mut head = [0; SCRIPT_HEADER];
    let got = file.read_at(&mut head, 0)?;
    let Some(offset) = script_offset(&head[..got]) else {
        return Ok(None);
    };
    let mut prefix = vec![0; offset];
    file.read_exact_at(&mut prefix, 0)?;
    let host = script_host(&prefix).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is a slab script with no host", path.display()),
        )
    })?;
    Ok(Some(std::ffi::OsStr::from_bytes(&host).into()))
}

pub fn script_offset(prefix: &[u8]) -> Option<usize> {
    let field = prefix.strip_prefix(LAUNCHER)?.get(..OFFSET_LEN + 1)?;
    let digits = std::str::from_utf8(field.strip_suffix(b"\n")?).ok()?;
    let offset = usize::from_str_radix(digits, 16).ok()?;
    (offset >= SCRIPT_HEADER).then_some(offset)
}

pub fn launch_range(header: &[u8; HEADER], start: u64) -> Option<std::ops::Range<u64>> {
    if !header.starts_with(&MAGIC) {
        return None;
    }
    let word = |i: usize| {
        let at = 8 + 4 * i;
        u64::from(u32::from_le_bytes(header[at..at + 4].try_into().unwrap()))
    };
    let at = start + HEADER as u64 + (4..10).map(word).sum::<u64>();
    Some(at..at + word(10))
}
