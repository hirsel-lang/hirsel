use super::*;
use crate::publication_closure::{Key, MAGIC, VERSION, write_bundle_prefix, write_member_prefix};
use std::io::{self, BufRead, BufReader, Read};
use zstd_safe::{DCtx, DParameter, InBuffer, OutBuffer};

const LIBRARY: u8 = 6;
const WINDOW_LOG: u32 = 23;
const WINDOW_LIMIT: u64 = 1 << WINDOW_LOG;
const FRAME_HEADER_MAX: usize = 18;
const NOT_ONE_FRAME: &str = "not one Zstandard frame";
const FRAME_LIMIT: usize = 65 << 20;

const FRAME_READ_BUFFER: usize = 8192;

struct BundleReader<R> {
    input: R,
    offset: usize,
    limit: usize,
}

impl<R: BufRead> BundleReader<R> {
    fn open(input: R, limit: usize) -> Result<Self, String> {
        let mut bundle = Self {
            input,
            offset: 0,
            limit,
        };
        if &bundle.bytes::<8>()? != MAGIC {
            return Err("Unsupported(closure bundle magic)".into());
        }
        if bundle.bytes::<1>()?[0] != VERSION {
            return Err("Unsupported(closure bundle version)".into());
        }
        Ok(bundle)
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let mut bytes = [0; N];
        self.advance(N)?;
        self.input
            .read_exact(&mut bytes)
            .map_err(|e| e.to_string())?;
        Ok(bytes)
    }

    fn advance(&mut self, bytes: usize) -> Result<(), String> {
        if bytes > self.limit - self.offset {
            return Err(format!("over the limit of {} bytes", self.limit));
        }
        self.offset += bytes;
        Ok(())
    }

    fn key(&mut self) -> Result<Key, String> {
        let [kind] = self.bytes()?;
        if kind != LIBRARY {
            return Err(format!("Unsupported(closure kind {kind})"));
        }
        Ok(Key {
            kind,
            digest: self.bytes()?,
        })
    }

    fn number(&mut self) -> Result<usize, String> {
        read_number(self.offset, usize::MAX as u64, || Ok(self.bytes::<1>()?[0]))
            .map(|n| n as usize)
    }

    fn end(mut self) -> Result<usize, String> {
        if !self.input.fill_buf().map_err(|e| e.to_string())?.is_empty() {
            if self.offset == self.limit {
                return Err(format!("over the limit of {} bytes", self.limit));
            }
            return Err(format!("trailing bytes at {}", self.offset));
        }
        Ok(self.offset)
    }
}

fn read_single_library(reader: impl Read) -> Result<(Root, usize), String> {
    let mut input = BundleReader::open(BufReader::new(reader), ARCHIVE_LIMIT)?;
    let head = input.key()?;
    assert_eq!(input.number()?, 1);
    let key = input.key()?;
    let len = input.number()?;
    input.advance(len)?;
    let frame = (&mut input.input).take(len as u64);
    assert_eq!(key, head);
    let (root, encoded) = inflate(frame, Some(len), |_, _, _| {})
        .map_err(|why| format!("bad compressed entry 0: {why}"))?;
    if root.0 != key.digest {
        return Err(format!(
            "closure key {} does not match computed {root}",
            Root(key.digest)
        ));
    }
    decode_verified(root, encoded)?;
    Ok((root, input.end()?))
}

fn decode_verified(root: Root, encoded: Bytes) -> Result<Library, String> {
    let running = crate::installed::running_version().map_err(|error| error.to_string())?;
    if let Some(required) = Content::unsatisfied_minimum(&encoded, running) {
        let subject = Content::minimum_subject(&encoded).map_or_else(
            || root.to_string(),
            |(id, version)| format!("{id} {version}"),
        );
        return Err(format!(
            "{subject} requires Hirsel {required} or later; this is Hirsel {running}\n  {}",
            hirsel_core_ids::hirsel_version::minimum_remedy()
        ));
    }
    let content = Content::decode_for(&encoded, false, running)?;
    Ok(Library { content, encoded })
}

fn inflate(
    mut frame: impl Read,
    len: Option<usize>,
    mut observe: impl FnMut(&Vec<u8>, usize, &DCtx<'_>),
) -> Result<(Root, Bytes), String> {
    let mut header = [0; FRAME_HEADER_MAX];
    let header = if let Some(len) = len {
        let header = &mut header[..len.min(FRAME_HEADER_MAX)];
        frame.read_exact(header).map_err(frame_read_error)?;
        header
    } else {
        let mut length = 0;
        while length < header.len() {
            let read = frame
                .read(&mut header[length..])
                .map_err(frame_read_error)?;
            if read == 0 {
                break;
            }
            length += read;
        }
        &mut header[..length]
    };
    let (size, normalized) = frame_header(header)?;
    let mut decoder = DCtx::try_create().ok_or("could not allocate a Zstandard decoder")?;
    decoder
        .set_parameter(DParameter::WindowLogMax(WINDOW_LOG))
        .map_err(zstd_safe::get_error_name)?;
    let mut encoded = frame_buffer(size);
    let frame_len = len.map(|len| len - header.len() + normalized.len());
    let normalized_len = normalized.len();
    let mut compressed =
        BufReader::with_capacity(FRAME_READ_BUFFER, io::Cursor::new(normalized).chain(frame));
    let mut consumed = 0;
    let mut chunk = vec![0; DCtx::out_size()];
    observe(&encoded, chunk.capacity(), &decoder);
    loop {
        let data = compressed.fill_buf().map_err(frame_read_error)?;
        if data.is_empty() {
            return Err(NOT_ONE_FRAME.into());
        }
        let mut input = InBuffer { src: data, pos: 0 };
        let available = chunk.len().min(size - encoded.len() + 1);
        let mut output = OutBuffer::around(&mut chunk[..available]);
        let status = decoder.decompress_stream(&mut output, &mut input);
        let produced = output.pos();
        let inflated = encoded.len() + produced;
        if inflated > size {
            return Err(format!("inflates to {inflated} bytes, not {size}"));
        }
        match status {
            Err(code) => {
                let reason = match zstd_safe::get_error_name(code) {
                    "Restored data doesn't match checksum" => "checksum mismatch".to_owned(),
                    _ => NOT_ONE_FRAME.to_owned(),
                };
                return Err(reason);
            }
            Ok(remaining) => {
                let read = input.pos;
                consumed += read;
                compressed.consume(read);
                let bytes = &chunk[..produced];
                if inflated > encoded.capacity() {
                    // Vec's automatic doubling can cross even the format limit.
                    let capacity = inflated.max(2 * encoded.capacity()).min(size);
                    encoded.reserve_exact(capacity - encoded.len());
                }
                encoded.extend_from_slice(bytes);
                observe(&encoded, chunk.capacity(), &decoder);
                if remaining == 0 {
                    if let Some(len) = frame_len {
                        if consumed != len {
                            return Err(NOT_ONE_FRAME.into());
                        }
                    } else {
                        if consumed + header.len() > FRAME_LIMIT + normalized_len {
                            return Err("compressed frame exceeds 65 MiB".into());
                        }
                        if !compressed.fill_buf().map_err(frame_read_error)?.is_empty() {
                            return Err(NOT_ONE_FRAME.into());
                        }
                    }
                    if inflated != size {
                        return Err(format!("inflates to {inflated} bytes, not {size}"));
                    }
                    break;
                }
            }
        }
    }
    Ok((Root::of(&encoded), encoded.into()))
}

fn read_frame(
    reader: impl Read,
    len: Option<u64>,
    observe: impl FnMut(&Vec<u8>, usize, &DCtx<'_>),
) -> Result<(Root, Library), String> {
    if len.is_some_and(|len| len > FRAME_LIMIT as u64) {
        return Err("compressed frame exceeds 65 MiB".into());
    }
    let (root, encoded) = inflate(
        reader.take(FRAME_LIMIT as u64 + 1),
        len.map(|len| len as usize),
        observe,
    )?;
    Ok((root, decode_verified(root, encoded)?))
}

fn frame_read_error(error: io::Error) -> String {
    if error.kind() == io::ErrorKind::UnexpectedEof {
        NOT_ONE_FRAME.into()
    } else {
        error.to_string()
    }
}

fn frame_header(header: &[u8]) -> Result<(usize, Vec<u8>), String> {
    if !header.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        return Err(NOT_ONE_FRAME.into());
    }
    let size = zstd_safe::get_frame_content_size(header)
        .map_err(|_| NOT_ONE_FRAME)?
        .ok_or("no content size")?;
    if size > CONTENT_LIMIT as u64 {
        return Err(format!("content size {size} over 64 MiB"));
    }
    let descriptor = header[4];
    let single_segment = descriptor & 0x20 != 0;
    let window = if single_segment {
        size
    } else {
        let descriptor = header[5];
        let base = 1u64 << (10 + (descriptor >> 3));
        base + (base / 8) * u64::from(descriptor & 7)
    };
    if window > WINDOW_LIMIT {
        return Err(format!("window {window} over 8 MiB"));
    }
    if zstd_safe::get_dict_id_from_frame(header).is_some() {
        return Err("needs a dictionary".into());
    }
    // The decoder reports size mismatches as generic corruption before yielding the
    // last block. Validate the declared size ourselves while reading the same blocks.
    // A single-segment frame has no window descriptor. Round its window up to an
    // encodable value: the output cap still limits all available history to size.
    let window_descriptor = if single_segment {
        ((window.max(1024).next_power_of_two().ilog2() - 10) << 3) as u8
    } else {
        header[5]
    };
    let dict_start = if single_segment { 5 } else { 6 };
    let dict_end = dict_start + [0, 1, 2, 4][usize::from(descriptor & 3)];
    let size_len = match descriptor >> 6 {
        0 => 1,
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let mut normalized = header[..4].to_vec();
    normalized.extend([descriptor & 0x1f, window_descriptor]);
    normalized.extend_from_slice(&header[dict_start..dict_end]);
    normalized.extend_from_slice(&header[dict_end + size_len..]);
    Ok((size as usize, normalized))
}

fn frame_buffer(size: usize) -> Vec<u8> {
    Vec::with_capacity(size.min(64 << 10))
}

#[test]
fn frame_buffer_reserves_at_most_64_kib_before_decoding() {
    assert!(frame_buffer(CONTENT_LIMIT).capacity() <= 64 << 10);
    assert_eq!(frame_buffer(19).capacity(), 19);
}

#[test]
fn reviewed_short_reads() {
    short_reads::matrix();
    for unsupported in [
        &b"\x19hirsel.package-archive.v2"[..],
        &b"HIRSCLOS\x02"[..],
        &b"HIRSCLOS\x01\x03"[..],
    ] {
        let error = read_single_library(unsupported).err().unwrap();
        assert!(error.starts_with("Unsupported("), "{error}");
    }
}

#[cfg(fuzzing)]
#[path = "../../../../tools/decoder-fuzz/host_target.rs"]
mod host_target;
#[cfg(fuzzing)]
use short_reads::discovered;

mod short_reads {
    use super::*;
    use serde::Deserialize;

    mod reviewed {
        include!("../../../../tools/reviewed-corpus/reviewed.rs");
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Limits {
        initial_output_bytes: usize,
        max_output_bytes: usize,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Setup {
        lengths: Vec<String>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Schedule {
        max_read: Option<usize>,
    }
    #[derive(Deserialize)]
    #[serde(tag = "status", rename_all = "lowercase", deny_unknown_fields)]
    enum Expected {
        Decoded {
            root: String,
            bytes: usize,
            package: String,
        },
        Refused {
            reason: String,
            output: String,
        },
    }

    struct Reads<'a> {
        bytes: &'a [u8],
        max: usize,
        calls: usize,
        forced_short: usize,
    }
    impl Read for Reads<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let available = buf.len().min(self.bytes.len());
            let len = available.min(self.max);
            self.forced_short += usize::from(len < available);
            self.calls += usize::from(len > 0);
            self.bytes.read(&mut buf[..len])
        }
    }

    impl<'a> Reads<'a> {
        fn new(bytes: &'a [u8], schedule: &Schedule) -> Self {
            let max = schedule.max_read.unwrap_or(usize::MAX);
            assert!(max > 0);
            Self {
                bytes,
                max,
                calls: 0,
                forced_short: 0,
            }
        }
    }

    struct Exercised {
        calls: usize,
        forced_short: bool,
        buffer: Option<(usize, usize)>,
    }

    fn check_frame(
        id: &str,
        limits: &Limits,
        expected: &Expected,
        frame: &[u8],
        schedule: &Schedule,
        known: bool,
    ) -> Exercised {
        let mut reader = Reads::new(frame, schedule);
        let mut observations = Vec::new();
        let decoded = read_frame(
            &mut reader,
            known.then_some(frame.len() as u64),
            |buf, chunk, decoder| {
                observations.push((buf.len(), buf.capacity(), chunk + decoder.sizeof()));
            },
        );
        let first = observations.first().copied();
        if let Some((first_len, first_cap, _)) = first {
            assert_eq!(first_len, 0, "{id}");
            assert!(
                first_cap <= limits.initial_output_bytes,
                "{id}: {first_cap}"
            );
        }
        for &(len, cap, workspace) in &observations {
            let first_cap = first.unwrap().1;
            assert!(
                len <= cap && cap <= first_cap.max(2 * len) && cap <= limits.max_output_bytes,
                "{id}: {len} output bytes, {cap} reserved, {workspace} codec workspace bytes"
            );
            assert!(workspace >= DCtx::out_size(), "{id}");
        }
        let (last_len, last_cap, workspace) = observations.last().copied().unwrap_or_default();
        hirsel_guard::eprintln!(
            "{id} known={known} max_read={:?} reads={} output={last_len} capacity={:?}..{last_cap} codec_workspace={workspace}",
            schedule.max_read,
            reader.calls,
            first.map(|first| first.1)
        );
        match expected {
            Expected::Decoded {
                root,
                bytes,
                package,
            } => {
                let (actual, library) = decoded.unwrap_or_else(|e| panic!("{id}: {e}"));
                assert!(reader.bytes.is_empty(), "{id}");
                assert_eq!(&actual.to_string(), root, "{id}");
                assert_eq!(&library.content.id.to_string(), package, "{id}");
                assert_eq!(last_len, *bytes, "{id}");
                assert!(
                    last_cap <= *bytes,
                    "{id}: {last_cap} reserved for {bytes} bytes"
                );
                let (canonical_root, canonical) =
                    library.content.inventory().unwrap().encode().unwrap();
                assert_eq!(canonical_root, actual, "{id}");
                assert_eq!(canonical.as_slice(), &library.encoded[..], "{id}");
            }
            Expected::Refused { reason, output } => {
                assert_eq!(&decoded.err().expect("frame accepted"), reason, "{id}");
                assert!(matches!(output.as_str(), "some" | "none" | "any"), "{id}");
                if output != "any" {
                    assert_eq!(last_len > 0, output == "some", "{id}");
                }
            }
        }
        Exercised {
            calls: reader.calls,
            forced_short: reader.forced_short > 0,
            buffer: first.map(|first| (first.1, last_cap)),
        }
    }

    fn check_archive(
        id: &str,
        expected: &Expected,
        frame: &[u8],
        schedule: &Schedule,
    ) -> (bool, Option<String>) {
        let root = match expected {
            Expected::Decoded { root, .. } => Root::parse(root).unwrap(),
            Expected::Refused { .. } => inflate(frame, Some(frame.len()), |_, _, _| {})
                .map_or(Root([0; 32]), |(root, _)| root),
        };
        let key = Key {
            kind: LIBRARY,
            digest: root.0,
        };
        let mut wrapped = Vec::new();
        write_bundle_prefix(&mut wrapped, key, 1).unwrap();
        write_member_prefix(&mut wrapped, key, frame.len()).unwrap();
        wrapped.extend_from_slice(frame);
        let mut reader = Reads::new(&wrapped, schedule);
        let archive = read_single_library(&mut reader);
        let forced_short = reader.forced_short > 0;
        match expected {
            Expected::Decoded { root, .. } => {
                let (head, consumed) = archive.unwrap_or_else(|e| panic!("{id}: {e}"));
                assert_eq!(&head.to_string(), root, "{id}");
                assert_eq!(consumed, wrapped.len(), "{id}");
                assert!(reader.bytes.is_empty(), "{id}");
                wrapped.push(0);
                assert_eq!(
                    read_single_library(&wrapped[..]).err().unwrap(),
                    format!("trailing bytes at {consumed}"),
                    "{id}"
                );
                (forced_short, None)
            }
            Expected::Refused { .. } => (
                forced_short,
                Some(
                    archive
                        .err()
                        .unwrap_or_else(|| panic!("{id}: archive accepted")),
                ),
            ),
        }
    }

    #[cfg(fuzzing)]
    const DISCOVERY_LIMITS: Limits = Limits {
        initial_output_bytes: 64 << 10,
        max_output_bytes: CONTENT_LIMIT,
    };

    #[cfg(fuzzing)]
    pub(super) fn discovered(frame: &[u8], max_read: usize, expect: Option<&str>) -> String {
        let id = "discovered";
        let mut inflated = 0;
        let answer = read_frame(frame, Some(frame.len() as u64), |buf, _, _| {
            inflated = buf.len()
        });
        let (expected, observation) = match answer {
            Ok((root, library)) => (
                Expected::Decoded {
                    root: root.to_string(),
                    bytes: inflated,
                    package: library.content.id.to_string(),
                },
                format!("decoded {root} {inflated}"),
            ),
            Err(reason) => (
                Expected::Refused {
                    output: "any".into(),
                    reason: reason.clone(),
                },
                format!("refused {reason}"),
            ),
        };
        if let Some(expect) = expect {
            let status = observation.split(' ').next().unwrap();
            assert_eq!(status, expect, "{id}: declared status");
        }
        let schedules = [
            Schedule { max_read: None },
            Schedule {
                max_read: Some(max_read),
            },
        ];
        for schedule in &schedules {
            for known in [true, false] {
                check_frame(id, &DISCOVERY_LIMITS, &expected, frame, schedule, known);
            }
            let (_, refusal) = check_archive(id, &expected, frame, schedule);
            if let (Expected::Refused { reason, .. }, Some(refusal)) = (&expected, refusal) {
                assert!(
                    refusal == format!("bad compressed entry 0: {reason}") || &refusal == reason,
                    "{id}: archive refused with {refusal:?}, the frame with {reason:?}"
                );
            }
        }
        observation
    }

    type FrameCase = reviewed::Case<Limits, Setup, Expected, Schedule>;

    pub(super) fn matrix() {
        let cases: Vec<(FrameCase, Vec<u8>)> = reviewed::read(
            include_bytes!("../../../../tools/reviewed-corpus/fixtures/archive.json"),
            "archive",
            "reviewed_short_reads",
            "zstd-frame",
            "package-content-v7",
        )
        .unwrap();
        let mut success_cells = 0;
        let mut encodings = BTreeSet::new();
        let mut roots = BTreeSet::new();
        let mut truncated = BTreeSet::new();
        let mut asset_refusals = BTreeSet::new();
        for (case, frame) in cases {
            let id = &case.id;
            assert_eq!(case.setup.lengths, ["known", "unknown"], "{id}");
            assert_eq!(case.limits.initial_output_bytes, 64 << 10, "{id}");
            assert_eq!(case.limits.max_output_bytes, CONTENT_LIMIT, "{id}");
            let [contiguous, short] = case.schedules.as_slice() else {
                panic!("{id}: expected two read schedules")
            };
            assert!(
                contiguous.max_read.is_none() && short.max_read.is_some(),
                "{id}"
            );
            let decoded = matches!(case.expected, Expected::Decoded { .. });
            for length in &case.setup.lengths {
                let known = length == "known";
                let read = |schedule: &Schedule| {
                    let read =
                        check_frame(id, &case.limits, &case.expected, &frame, schedule, known);
                    assert_eq!(read.forced_short, schedule.max_read.is_some(), "{id}");
                    let (first_cap, last_cap) = read.buffer.expect("reader reached frame buffer");
                    assert!(
                        !decoded || last_cap > first_cap,
                        "{id}: growth not exercised"
                    );
                    read.calls
                };
                let whole = read(contiguous);
                let split = read(short);
                assert!(split > whole, "{id}: both paths took {whole} reads");
                if decoded {
                    success_cells += 2;
                }
            }
            for schedule in &case.schedules {
                let (forced_short, refusal) = check_archive(id, &case.expected, &frame, schedule);
                match &case.expected {
                    Expected::Decoded { .. } => {
                        assert_eq!(forced_short, schedule.max_read.is_some(), "{id}")
                    }
                    Expected::Refused { reason, output } => {
                        assert!(matches!(output.as_str(), "some" | "none"), "{id}");
                        if id.starts_with("asset-") {
                            assert_eq!(&refusal.unwrap(), reason, "{id}");
                            asset_refusals.insert(id.clone());
                        } else {
                            let message = format!("bad compressed entry 0: {reason}");
                            assert_eq!(refusal.unwrap(), message, "{id}");
                            truncated.insert(output.clone());
                        }
                    }
                }
            }
            if let Expected::Decoded { root, .. } = case.expected {
                roots.insert(root);
                encodings.insert(frame);
            }
        }
        assert_eq!(success_cells, 8);
        assert_eq!(encodings.len(), 2);
        assert_eq!(roots.len(), 1);
        assert_eq!(truncated.len(), 2);
        assert_eq!(asset_refusals.len(), 5);
    }
}
