use bytes::Bytes;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

pub(super) use super::file_uri::file_uri;

pub(super) fn format(input: Vec<u8>) -> Option<Vec<u8>> {
    type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
    static PROGRAM: LazyLock<Result<Box<Program>, String>> = LazyLock::new(|| {
        hirsel_core_eval::validate::prepare_program(
            "hirsel.lsp-format.v1",
            include_bytes!(concat!("../../lsp-format.", "ir")),
            include_bytes!(concat!("../../lsp-format.", "digest")),
        )
        .map(|program| Box::new(program) as Box<Program>)
    });
    let reply = PROGRAM.as_ref().ok()?(input).ok()?;
    (reply.first() == Some(&0)).then(|| reply[1..].to_vec())
}

fn push_bytes(out: &mut Vec<u8>, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u64).to_le_bytes());
    out.extend_from_slice(data);
}

fn pop_usize(rest: &mut &[u8]) -> Option<usize> {
    let (head, tail) = rest.split_at_checked(8)?;
    *rest = tail;
    usize::try_from(u64::from_le_bytes(head.try_into().ok()?)).ok()
}

fn pop_lines(rest: &mut &[u8]) -> Option<Arc<[(usize, usize)]>> {
    let count = pop_usize(rest)?;
    (0..count)
        .map(|_| Some((pop_usize(rest)?, pop_usize(rest)?)))
        .collect()
}

#[derive(Clone, Copy, Default)]
#[repr(u8)]
pub(super) enum Encoding {
    Utf8 = 0,
    #[default]
    Utf16 = 1,
}

impl Encoding {
    pub(super) fn negotiate(params: &Value) -> Self {
        let items: Vec<&str> = params
            .pointer("/capabilities/general/positionEncodings")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let mut req = vec![14];
        req.extend_from_slice(&(items.len() as u64).to_le_bytes());
        items
            .into_iter()
            .for_each(|s| push_bytes(&mut req, s.as_bytes()));
        if format(req).as_deref() == Some(&[0]) {
            Self::Utf8
        } else {
            Self::Utf16
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16 => "utf-16",
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
pub(super) struct Position {
    line: usize,
    character: usize,
}

#[derive(Clone, Copy, Deserialize)]
struct Range {
    start: Position,
    end: Position,
}

#[derive(Deserialize)]
pub(super) struct Change {
    range: Option<Range>,
    text: String,
}

#[derive(Clone)]
pub(super) struct Text {
    pub(super) bytes: Bytes,
    lines: Arc<[(usize, usize)]>,
}

impl Text {
    pub(super) fn new(bytes: Bytes) -> Self {
        let mut req = vec![9];
        push_bytes(&mut req, &bytes);
        let reply = format(req).expect("lsp-format lines");
        let lines = pop_lines(&mut reply.as_slice()).expect("lsp-format lines decode");
        Self { bytes, lines }
    }

    pub(super) fn offset(&self, position: Position, encoding: Encoding) -> Option<usize> {
        let (start, end) = *self.lines.get(position.line)?;
        let mut req = vec![10, encoding as u8];
        push_bytes(&mut req, &self.bytes[start..end]);
        req.extend_from_slice(&(position.character as u64).to_le_bytes());
        Some(start + pop_usize(&mut format(req)?.as_slice())?)
    }

    pub(super) fn position(&self, offset: u32, encoding: Encoding) -> Option<Value> {
        self.positions(encoding)(offset)
    }

    pub(super) fn positions(&self, encoding: Encoding) -> impl FnMut(u32) -> Option<Value> + '_ {
        let mut coordinates = self.coordinates(encoding);
        move |offset| {
            let (line, character) = coordinates(offset)?;
            Some(json!({"line": line, "character": character}))
        }
    }

    pub(super) fn coordinates(
        &self,
        encoding: Encoding,
    ) -> impl FnMut(u32) -> Option<(usize, usize)> + '_ {
        let mut previous = (0, 0, 0);
        move |offset| {
            let offset = offset as usize;
            if offset > self.bytes.len() {
                return None;
            }
            let line = self.lines.partition_point(|&(start, _)| start <= offset) - 1;
            let (start, end) = self.lines[line];
            let offset = offset.min(end);
            let (from, base) = if previous.0 == line && previous.1 <= offset {
                (previous.1, previous.2)
            } else {
                (start, 0)
            };
            let mut req = vec![11, encoding as u8];
            push_bytes(&mut req, &self.bytes[from..offset]);
            let character = base + pop_usize(&mut format(req)?.as_slice())?;
            previous = (line, offset, character);
            Some((line, character))
        }
    }
}

#[derive(Clone)]
pub(super) struct Document {
    pub(super) uri: String,
    pub(super) version: i64,
    pub(super) text: Text,
}

impl Document {
    pub(super) fn open(uri: String, version: i64, text: String) -> Self {
        Self {
            uri,
            version,
            text: Text::new(text.into()),
        }
    }

    pub(super) fn change(
        &mut self,
        version: i64,
        changes: Vec<Change>,
        encoding: Encoding,
    ) -> Option<()> {
        let mut req = vec![12];
        req.extend_from_slice(&self.version.to_le_bytes());
        req.extend_from_slice(&version.to_le_bytes());
        req.push(encoding as u8);
        push_bytes(&mut req, &self.text.bytes);
        req.extend_from_slice(&(changes.len() as u64).to_le_bytes());
        for change in changes {
            match change.range {
                None => req.push(0),
                Some(r) => {
                    req.push(1);
                    for v in [r.start.line, r.start.character, r.end.line, r.end.character] {
                        req.extend_from_slice(&(v as u64).to_le_bytes());
                    }
                }
            }
            push_bytes(&mut req, change.text.as_bytes());
        }
        let reply = format(req)?;
        let mut rest = reply.as_slice();
        let len = pop_usize(&mut rest)?;
        let (bytes, mut tail) = rest.split_at_checked(len)?;
        self.text = Text {
            bytes: Bytes::copy_from_slice(bytes),
            lines: pop_lines(&mut tail)?,
        };
        self.version = version;
        Some(())
    }
}

pub(super) type SourceOverlay = BTreeMap<PathBuf, Document>;

pub(super) fn file_path(uri: &str) -> Option<PathBuf> {
    let mut req = vec![13];
    push_bytes(&mut req, uri.as_bytes());
    let reply = format(req)?;
    let mut rest = reply.as_slice();
    let len = pop_usize(&mut rest)?;
    Some(PathBuf::from(OsString::from_vec(rest.get(..len)?.to_vec())))
}
