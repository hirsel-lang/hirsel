use crate::Fixup;
use hirsel_core_layout::Target;

const MAGIC: [u8; 8] = *b"HIRSLAB\x02";
pub const HEADER: usize = 8 + 4 * 12;
const WORD: usize = 4 + 4 + 8;

const LAUNCHER: &[u8] = b"#!/bin/sh\n# hirsel slab ";
const OFFSET_LEN: usize = 8;
pub const SCRIPT_HEADER: usize = LAUNCHER.len() + OFFSET_LEN + 1;

/// A shell launcher for an absolute host path. The path is one literal word
/// even when it contains spaces, quotes or newlines. Only the fixed interpreter
/// path goes on the kernel's shebang line.
///
/// Every slab Hirsel starts runs as `HOST SCRIPT ARGS...` itself
/// (`hirsel_launch::command`), with the environment and working directory untouched.
/// A Place release launch execs its verified image by descriptor and is never a slab.
/// A person who runs the script directly gets `/bin/sh` semantics instead: sh may
/// replace an inherited `PWD` that names a directory other than the working one, and
/// may drop inherited variables whose names are not shell names (`A.B`, `X-Y`), as
/// dash does. The prefix stays a shell line because this image is development-only.
pub fn script_prefix(host: &[u8]) -> Vec<u8> {
    let mut command = b"exec '".to_vec();
    for &byte in host {
        if byte == b'\'' {
            command.extend_from_slice(b"'\\''");
        } else {
            command.push(byte);
        }
    }
    command.extend_from_slice(b"' \"$0\" \"$@\"\n");
    let offset = SCRIPT_HEADER + command.len();
    let mut prefix = LAUNCHER.to_vec();
    prefix.extend_from_slice(format!("{offset:08x}\n").as_bytes());
    prefix.extend_from_slice(&command);
    prefix
}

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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Word {
    pub site: u32,
    pub import: u32,
    pub addend: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Image {
    pub target: Target,
    pub text_align: u32,
    pub data_align: u32,
    pub entry: u32,
    pub text: Vec<u8>,
    pub data: Vec<u8>,
    pub imports: Vec<String>,
    pub words: Vec<Word>,
    pub text_fixups: Vec<Fixup>,
    pub data_fixups: Vec<Fixup>,
    pub launch: Vec<u8>,
    /// The text's functions by start, which a profiler names samples by: the
    /// host maps the text anonymously, so no file symbol table covers it.
    pub symbols: Vec<Symbol>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Symbol {
    pub start: u32,
    pub len: u32,
    pub name: String,
    pub definition: String,
}

fn symbol_table(symbols: &[Symbol]) -> Vec<u8> {
    let mut out = Vec::new();
    for symbol in symbols {
        out.extend_from_slice(&symbol.start.to_le_bytes());
        out.extend_from_slice(&symbol.len.to_le_bytes());
        for text in [&symbol.name, &symbol.definition] {
            out.extend_from_slice(text.as_bytes());
            out.push(0);
        }
    }
    out
}

impl Image {
    pub fn encode_with_prefix(self, prefix: &[u8]) -> Vec<u8> {
        let names: Vec<u8> = self
            .imports
            .into_iter()
            .flat_map(|name| name.into_bytes().into_iter().chain([0]))
            .collect();
        let mut words = Vec::with_capacity(WORD * self.words.len());
        for word in self.words {
            words.extend_from_slice(&word.site.to_le_bytes());
            words.extend_from_slice(&word.import.to_le_bytes());
            words.extend_from_slice(&word.addend.to_le_bytes());
        }
        let text_fixups = crate::write::fixups(&self.text_fixups);
        drop(self.text_fixups);
        let data_fixups = crate::write::fixups(&self.data_fixups);
        drop(self.data_fixups);
        let symbols = symbol_table(&self.symbols);
        drop(self.symbols);
        let lens = [
            self.text.len(),
            self.data.len(),
            names.len(),
            words.len(),
            text_fixups.len(),
            data_fixups.len(),
            self.launch.len(),
            symbols.len(),
        ];
        let mut out =
            Vec::with_capacity(prefix.len() + HEADER + lens.iter().copied().sum::<usize>());
        out.extend_from_slice(prefix);
        out.extend_from_slice(&MAGIC);
        for word in [
            self.target.index() as u32,
            self.text_align,
            self.data_align,
            self.entry,
        ] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        for len in lens {
            out.extend_from_slice(&(len as u32).to_le_bytes());
        }
        out.extend_from_slice(&self.text);
        drop(self.text);
        out.extend_from_slice(&self.data);
        drop(self.data);
        out.extend_from_slice(&names);
        drop(names);
        out.extend_from_slice(&words);
        drop(words);
        out.extend_from_slice(&text_fixups);
        drop(text_fixups);
        out.extend_from_slice(&data_fixups);
        drop(data_fixups);
        out.extend_from_slice(&self.launch);
        out.extend_from_slice(&symbols);
        out
    }
}
