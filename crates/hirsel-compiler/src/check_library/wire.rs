//! HCL2 worker request framing and canonical library facts.
use super::{CheckLibraryCaps, CheckLibraryRequest, HistoryRow};
use hirsel_core_ids::{ContentHash, jcs};
use serde_json::Value;
use std::fmt;
use std::io::{self, BufRead, Read, Write};

#[cfg(test)]
#[path = "../tests/library_wire.rs"]
pub(crate) mod tests;

pub const WIRE_MAGIC: &[u8; 4] = b"HCL2";
pub const UNSUPPORTED_PREFIX: &str = "check_library: unsupported: ";
pub const LIMIT_INPUT_PREFIX: &str = "check_library: limit: input: ";
pub const LIMIT_OUTPUT_PREFIX: &str = "check_library: limit: output: ";
/// A package's minimum Hirsel above the worker's toolchain: `<required> <running>`.
pub const MINIMUM_PREFIX: &str = "check_library: min-hirsel: ";

pub const ID_PREFIX: &str = "check_library: compiler_id: ";
/// An accepted worker's last diagnostic line: the source files it checked.
pub const CHECKED_PREFIX: &str = "check_library: checked source files: ";
/// The directory of package images the supervisor accepted, by image key.
pub const IMAGES_ENV: &str = "HIRSEL_CHECK_IMAGES";
/// The directory this worker produces its missing package images in.
pub const STAGING_ENV: &str = "HIRSEL_CHECK_STAGING";
/// The worker's private store directory.
pub const STORE_ENV: &str = "HIRSEL_CHECK_STORE";
/// The installed toolchain prefix the worker runs from, set only for an
/// installed worker.
pub const TOOLCHAIN_ENV: &str = "HIRSEL_CHECK_TOOLCHAIN";

pub enum Failure {
    Rejected(String),
    Unsupported(String),
    Minimum { required: String, running: String },
    InputLimit(String),
    OutputLimit(String),
    Unavailable(String),
}

// The sealed registry program selects the next reads and checks every
// budget before requesting storage. Its continuation stays off the wire.
#[derive(serde::Deserialize)]
enum ReadPlan {
    Fields(u64, Vec<(String, usize)>),
    Package(u64, String, usize, [u8; 32]),
    Text(u64, String, usize),
    History(u64),
    End(usize),
}

pub fn read_wire_request<R: From<[u8; 32]> + Copy>(
    mut reader: impl Read,
    plan: impl Fn(Vec<u8>) -> Result<Vec<u8>, Failure>,
    mut consume: impl FnMut(R, Vec<u8>) -> Result<(), Failure>,
) -> Result<(R, Vec<HistoryRow>, usize), Failure> {
    let invalid = || Failure::Unavailable("invalid registry read plan".into());
    let mut read = |what: &str, len: usize| -> Result<Vec<u8>, Failure> {
        let mut buf = Vec::new();
        buf.try_reserve_exact(len).map_err(|_| {
            Failure::Unavailable("out of memory while reserving input buffer".into())
        })?;
        buf.resize(len, 0);
        reader.read_exact(&mut buf).map_err(|e| {
            Failure::Rejected(format!("truncated request while reading {what}: {e}"))
        })?;
        Ok(buf)
    };
    let mut head = None;
    let mut history = Vec::new();
    let mut text = Vec::new();
    let mut input = 2u64.to_le_bytes().to_vec();
    input.extend(read("request magic", 4)?);
    let reply_limit = loop {
        let output = plan(input)?;
        let (step, state) =
            hirsel_core_ids::encoding::read_fixed_prefix(&output).map_err(|_| invalid())?;
        let resume = |phase: u64| {
            let mut input = phase.to_le_bytes().to_vec();
            input.extend_from_slice(state);
            input
        };
        input =
            match step {
                ReadPlan::Fields(next, fields) => {
                    let mut input = resume(next);
                    for (name, n) in fields {
                        input.extend(read(&name, n)?);
                    }
                    input
                }
                ReadPlan::Package(next, name, n, root) => {
                    let root = R::from(root);
                    consume(root, read(&name, n)?)?;
                    head.get_or_insert(root);
                    resume(next)
                }
                ReadPlan::Text(next, name, n) => {
                    text.push(String::from_utf8(read(&name, n)?).map_err(|_| {
                        Failure::Rejected(format!("invalid UTF-8 in history {name}"))
                    })?);
                    resume(next)
                }
                ReadPlan::History(next) => {
                    let [origin, identity, version]: [String; 3] = std::mem::take(&mut text)
                        .try_into()
                        .map_err(|_| invalid())?;
                    let root = ContentHash(
                        read("history root", 32)?
                            .try_into()
                            .map_err(|_| invalid())?,
                    );
                    history.push(HistoryRow {
                        origin,
                        identity,
                        version,
                        root,
                    });
                    resume(next)
                }
                ReadPlan::End(limit) => break limit,
            };
    };
    match reader.read(&mut [0]) {
        Ok(0) => Ok((head.ok_or_else(invalid)?, history, reply_limit)),
        Ok(_) => Err(Failure::Rejected(
            "trailing bytes in check_library request".into(),
        )),
        Err(error) => Err(Failure::Rejected(format!(
            "failed reading end of request: {error}"
        ))),
    }
}

pub fn write_wire_request(
    writer: &mut impl Write,
    request: &CheckLibraryRequest<'_>,
    caps: CheckLibraryCaps,
) -> io::Result<()> {
    write_wire_packages(
        writer,
        PackageInput::bytes(request.root, request.content),
        request
            .closure
            .iter()
            .map(|entry| PackageInput::bytes(entry.root, entry.content)),
        caps,
        |writer, package| package.write(writer, false),
    )?;
    write_wire_history(writer, request.history)
}

pub(super) struct PackageInput<R> {
    pub(super) root: ContentHash,
    pub(super) len: u64,
    pub(super) source: R,
}

impl<'a> PackageInput<&'a [u8]> {
    fn bytes(root: ContentHash, source: &'a [u8]) -> Self {
        Self {
            root,
            len: source.len() as u64,
            source,
        }
    }
}

impl<R: BufRead> PackageInput<R> {
    pub(super) fn write(mut self, writer: &mut impl Write, flush_chunks: bool) -> io::Result<()> {
        writer.write_all(&self.root.0)?;
        writer.write_all(&self.len.to_le_bytes())?;
        let mut left = self.len;
        loop {
            let bytes = match self.source.fill_buf() {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                result => result?,
            };
            let count = bytes.len();
            if count as u64 > left {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "trailing package source bytes",
                ));
            }
            if count == 0 {
                return if left == 0 {
                    Ok(())
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "truncated package source",
                    ))
                };
            }
            writer.write_all(bytes)?;
            if flush_chunks {
                writer.flush()?;
            }
            self.source.consume(count);
            left -= count as u64;
        }
    }
}

pub(super) fn write_wire_packages<W: Write, P>(
    writer: &mut W,
    head: P,
    closure: impl ExactSizeIterator<Item = P>,
    caps: CheckLibraryCaps,
    mut write: impl FnMut(&mut W, P) -> io::Result<()>,
) -> io::Result<()> {
    writer.write_all(WIRE_MAGIC)?;
    for value in [
        caps.max_raw_content_bytes,
        caps.max_total_content_bytes,
        caps.max_packages as u64,
        caps.max_history_metadata_bytes,
        caps.output_bytes,
    ] {
        writer.write_all(&value.to_le_bytes())?;
    }
    write(writer, head)?;
    writer.write_all(&(closure.len() as u32).to_le_bytes())?;
    for package in closure {
        write(writer, package)?;
    }
    Ok(())
}

pub(super) fn write_wire_history(
    writer: &mut impl Write,
    history: &[HistoryRow],
) -> io::Result<()> {
    writer.write_all(&(history.len() as u32).to_le_bytes())?;
    for row in history {
        writer.write_all(&(row.origin.len() as u32).to_le_bytes())?;
        writer.write_all(row.origin.as_bytes())?;
        writer.write_all(&(row.identity.len() as u32).to_le_bytes())?;
        writer.write_all(row.identity.as_bytes())?;
        writer.write_all(&(row.version.len() as u32).to_le_bytes())?;
        writer.write_all(row.version.as_bytes())?;
        writer.write_all(&row.root.0)?;
    }
    writer.flush()
}

/// Why a [`serde_json::Value`] has no RFC 8785 spelling in a sink.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanonicalError {
    /// An integer that is not exactly an IEEE 754 double. ECMAScript would
    /// round it, so it has no canonical spelling of its own value.
    Number(String),
    Sink,
}

impl fmt::Display for CanonicalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(text) => write!(
                f,
                "{text} is not exactly an IEEE 754 double, so RFC 8785 cannot spell it"
            ),
            Self::Sink => f.write_str("the canonical JSON sink refused a write"),
        }
    }
}

impl std::error::Error for CanonicalError {}

impl From<fmt::Error> for CanonicalError {
    fn from(_: fmt::Error) -> Self {
        Self::Sink
    }
}

/// Format a [`serde_json::Value`] as RFC 8785 canonical UTF-8 JSON with no
/// trailing newline.
pub fn canonical_json(value: &Value) -> Result<String, CanonicalError> {
    let mut out = String::new();
    write_canonical_json(value, &mut out)?;
    Ok(out)
}

/// Encode one compiler projection for the closed registry program.
pub fn canonical_fragment(value: &impl serde::Serialize, limit: usize) -> Result<Vec<u8>, Failure> {
    let value = serde_json::to_value(value).map_err(|e| Failure::Unavailable(e.to_string()))?;
    bounded_canonical_json(&value, limit)
}

/// Size the canonical result before reserving the worker reply.
pub fn bounded_canonical_json(value: &Value, limit: usize) -> Result<Vec<u8>, Failure> {
    struct Size {
        bytes: usize,
        limit: usize,
    }
    impl fmt::Write for Size {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            self.bytes = self
                .bytes
                .checked_add(s.len())
                .filter(|n| *n <= self.limit)
                .ok_or(fmt::Error)?;
            Ok(())
        }
    }
    let refuse = |error: CanonicalError| match error {
        CanonicalError::Sink => {
            Failure::OutputLimit(format!("canonical reply exceeds {limit} bytes"))
        }
        number => Failure::Unsupported(number.to_string()),
    };
    let mut size = Size { bytes: 0, limit };
    write_canonical_json(value, &mut size).map_err(refuse)?;
    let mut out = String::with_capacity(size.bytes);
    write_canonical_json(value, &mut out).map_err(refuse)?;
    Ok(out.into_bytes())
}

/// Write `value` as RFC 8785 canonical JSON: the one canonical-JSON writer
/// over [`serde_json::Value`].
pub fn write_canonical_json(
    value: &Value,
    out: &mut impl fmt::Write,
) -> Result<(), CanonicalError> {
    match value {
        Value::Null => out.write_str("null")?,
        Value::Bool(true) => out.write_str("true")?,
        Value::Bool(false) => out.write_str("false")?,
        Value::Number(number) => {
            // An integer takes ECMAScript's spelling of the double it equals;
            // one that no double equals is refused rather than rounded.
            let exact = number
                .as_u64()
                .map(i128::from)
                .or_else(|| number.as_i64().map(i128::from));
            let double = match exact {
                Some(exact) if exact as f64 as i128 == exact => exact as f64,
                Some(exact) => return Err(CanonicalError::Number(exact.to_string())),
                None => number
                    .as_f64()
                    .ok_or_else(|| CanonicalError::Number(number.to_string()))?,
            };
            let text =
                jcs::number(double).ok_or_else(|| CanonicalError::Number(number.to_string()))?;
            out.write_str(&text)?;
        }
        Value::String(text) => jcs::write_string(text, out)?,
        Value::Array(items) => {
            out.write_char('[')?;
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.write_char(',')?;
                }
                write_canonical_json(item, out)?;
            }
            out.write_char(']')?;
        }
        Value::Object(map) => {
            out.write_char('{')?;
            let mut entries: Vec<(&str, &Value)> =
                map.iter().map(|(k, v)| (k.as_str(), v)).collect();
            entries.sort_by(|(a, _), (b, _)| jcs::key_order(a, b));
            for (index, (key, val)) in entries.into_iter().enumerate() {
                if index > 0 {
                    out.write_char(',')?;
                }
                jcs::write_string(key, out)?;
                out.write_char(':')?;
                write_canonical_json(val, out)?;
            }
            out.write_char('}')?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod jcs_laws {
    use super::*;

    /// Floats take ECMAScript's spelling and keys UTF-16 order (RFC 8785).
    /// The expected bytes are an ECMAScript engine's `JSON.stringify` of
    /// the same object with its keys sorted. `serde_json`'s own spelling
    /// writes `1e21`, `-0.0` and `1e23` instead, and UTF-8 key order puts
    /// U+FB33 before U+1F600.
    #[test]
    fn canonical_json_spells_floats_and_orders_keys_as_rfc_8785() {
        let value = serde_json::json!({
            "\u{fb33}": 1e21,
            "\u{1f600}": -0.0,
            "1": 1e-7,
            "a": 333333333.33333325,
            "b": [5e-324, 1e23, 4.5],
        });
        let expected = "{\"1\":1e-7,\"a\":333333333.33333325,\"b\":[5e-324,1e+23,4.5],\
                        \"\u{1f600}\":0,\"\u{fb33}\":1e+21}";
        assert_eq!(canonical_json(&value).as_deref(), Ok(expected));
        assert_eq!(
            bounded_canonical_json(&value, expected.len())
                .ok()
                .as_deref(),
            Some(expected.as_bytes())
        );
    }

    /// RFC 8785 §3.2.2.3 spells every number as the IEEE 754 double it is.
    /// An integer no double equals is refused; one a double equals prints
    /// as an ECMAScript engine's `String(x)` does: 2^53 as itself, -2^63 as
    /// `-9223372036854776000`.
    #[test]
    fn integers_print_as_their_double_or_are_refused() {
        for (text, expected) in [
            ("9007199254740992", Ok("9007199254740992")),
            ("-9223372036854775808", Ok("-9223372036854776000")),
            (
                "9007199254740993",
                Err(CanonicalError::Number("9007199254740993".into())),
            ),
            (
                "18446744073709551615",
                Err(CanonicalError::Number("18446744073709551615".into())),
            ),
        ] {
            let value: Value = serde_json::from_str(text).unwrap();
            assert_eq!(
                canonical_json(&value).as_deref(),
                expected.as_ref().copied(),
                "{text}"
            );
        }
        let value: Value = serde_json::from_str("[18446744073709551615]").unwrap();
        assert!(matches!(
            bounded_canonical_json(&value, 1 << 10),
            Err(Failure::Unsupported(_))
        ));
    }
}
