use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::blobs::{BlobIndex, BlobKind, SharedPayload, encode_blob_payloads};
use crate::blocks::{header_payload, read_checked_at, sequence, stream};
pub use crate::index::index_blob_blocks;
use crate::{
    Arrival, BLOB_STREAM, Decoder, END, Frame, HelperOutcome, Index, PRUNED, ReadError, Settlement,
    Stop, StreamState, TRUNCATED, op, stream_block,
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PruneOptions {
    pub drop_units: Vec<String>,
    pub keep_last_epochs: Option<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PruneReport {
    pub kept_recorded: usize,
    pub opaque: usize,
    pub pruned_now: usize,
    pub pruned_total: usize,
    pub blobs_before: usize,
    pub blobs_kept: usize,
    pub blobs_dropped: usize,
    pub dropped_units: Vec<String>,
}

#[derive(Debug)]
pub enum PruneError<E, W> {
    Read(ReadError<E>),
    Write(W),
    CannotDropRoot,
    UnknownUnit(String),
    CannotDropOpaque { unit: String },
    UnfinishedStream { unit: String, stream: u32 },
    CorruptStream { unit: String, stream: u32 },
    MissingBlob { digest: [u8; 32] },
}

impl<E: std::fmt::Display, W: std::fmt::Display> std::fmt::Display for PruneError<E, W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(ReadError::Source(e)) => write!(f, "{e}"),
            Self::Read(ReadError::Format(Stop::UnsupportedFormat(v))) => {
                write!(
                    f,
                    "unsupported tape format {v} (expected {})",
                    crate::FORMAT
                )
            }
            Self::Read(ReadError::Format(stop)) => write!(f, "unreadable tape ({stop:?})"),
            Self::Write(e) => write!(f, "{e}"),
            Self::CannotDropRoot => write!(f, "cannot prune root stream 0"),
            Self::UnknownUnit(unit) => write!(f, "unknown unit `{unit}`"),
            Self::CannotDropOpaque { unit } => {
                write!(f, "cannot prune opaque unit `{unit}`")
            }
            Self::UnfinishedStream { unit, stream } => {
                write!(
                    f,
                    "cannot prune unfinished or truncated unit `{unit}` (stream {stream})"
                )
            }
            Self::CorruptStream { unit, stream } => {
                write!(f, "corrupt recorded stream `{unit}` (stream {stream})")
            }
            Self::MissingBlob { digest } => {
                write!(
                    f,
                    "missing referenced blob sha256:{}",
                    hirsel_core_ids::hex::encode(digest)
                )
            }
        }
    }
}

pub fn pruned_tombstone_block(
    tape_id: &[u8; 16],
    stream_id: u32,
    parent_stream: u32,
    spawn_index: u64,
) -> Vec<u8> {
    let mut payload = Vec::with_capacity(12);
    payload.extend_from_slice(&parent_stream.to_le_bytes());
    payload.extend_from_slice(&spawn_index.to_le_bytes());
    stream_block(tape_id, PRUNED, stream_id, 0, &payload)
}

fn collect_frame_blob_digests(frame: &Frame, out: &mut BTreeSet<[u8; 32]>) {
    match frame {
        Frame::Op {
            op: op::POST_PUBLISH,
            out: frame_out,
            ..
        } => {
            if let Some(meta) = frame_out.post_publish {
                out.insert(meta.blob_digest);
            }
        }
        Frame::Take { body, .. } => match body.arrival() {
            Arrival::Item(_, _, _, val)
            | Arrival::Settlement(_, Settlement::Closed(val))
            | Arrival::HelperEnd(_, HelperOutcome::Returned(val), ..) => {
                out.extend(val.shared_digests());
            }
            Arrival::PostedRead(pr) => {
                if let Some(d) = pr.blob_digest {
                    out.insert(d);
                }
            }
            _ => {}
        },
        Frame::HelperEnd { ending, .. } => {
            if let HelperOutcome::Returned(cv) = ending.outcome() {
                out.extend(cv.shared_digests());
            }
        }
        _ => {}
    }
}

pub fn collect_spool_blob_digests<E>(
    tape_id: &[u8; 16],
    stream_id: u32,
    mut read: impl FnMut(u64, &mut [u8]) -> Result<usize, E>,
) -> Result<BTreeSet<[u8; 32]>, ReadError<E>> {
    let mut offset = 0u64;
    let mut bytes = Vec::new();
    let mut digests = BTreeSet::new();
    let mut decoder = Decoder::default();
    for seq in 0u64.. {
        match read_checked_at(&mut bytes, tape_id, seq, offset, &mut read) {
            Ok(()) => offset += bytes.len() as u64,
            Err(ReadError::Format(Stop::Missing | Stop::Truncated)) => break,
            Err(other) => return Err(other),
        }
        if stream(&bytes) != stream_id || sequence(&bytes) != seq {
            return Err(Stop::Damaged(seq).into());
        }
        let flags = bytes[0];
        let payload = header_payload(&bytes);
        if seq == 0 {
            if stream_id != 0 {
                decoder = Decoder::helper(payload).map_err(Stop::from)?;
            }
            if let Some(entry) = decoder.take_entry() {
                digests.extend(entry.body().value.shared_digests());
            }
            continue;
        }
        if flags == TRUNCATED {
            break;
        }
        let frames = decoder
            .block(payload, flags & END != 0)
            .map_err(Stop::from)?;
        if let Some(entry) = decoder.take_entry() {
            digests.extend(entry.body().value.shared_digests());
        }
        for frame in &frames {
            collect_frame_blob_digests(frame, &mut digests);
        }
    }
    Ok(digests)
}

pub fn collect_reachable_blobs<E>(
    blobs: &BlobIndex,
    roots: &BTreeSet<[u8; 32]>,
    allow_missing: bool,
    read: impl FnMut(u64, &mut [u8]) -> Result<usize, E>,
) -> Result<BTreeMap<[u8; 32], (BlobKind, Vec<u8>)>, PruneError<E, std::convert::Infallible>> {
    reachable_blobs(blobs, roots, allow_missing, read)
}

fn reachable_blobs<E, W>(
    blobs: &BlobIndex,
    roots: &BTreeSet<[u8; 32]>,
    allow_missing: bool,
    mut read: impl FnMut(u64, &mut [u8]) -> Result<usize, E>,
) -> Result<BTreeMap<[u8; 32], (BlobKind, Vec<u8>)>, PruneError<E, W>> {
    let mut visited: BTreeSet<[u8; 32]> = roots.clone();
    let mut queue: VecDeque<[u8; 32]> = roots.iter().copied().collect();
    let mut reachable: BTreeMap<[u8; 32], (BlobKind, Vec<u8>)> = BTreeMap::new();
    while let Some(digest) = queue.pop_front() {
        let (kind, body) = match blobs.read_blob(&digest, &mut read) {
            Ok(blob) => blob,
            Err(ReadError::Format(Stop::Corrupt | Stop::Truncated))
                if blobs.get(&digest).is_none() =>
            {
                if allow_missing {
                    continue;
                }
                return Err(PruneError::MissingBlob { digest });
            }
            Err(err) => return Err(PruneError::Read(err)),
        };
        if kind == BlobKind::SharedPayload {
            let payload =
                SharedPayload::decode(&body).map_err(|e| PruneError::Read(Stop::from(e).into()))?;
            for nested in payload.value.shared_digests() {
                if visited.insert(nested) {
                    queue.push_back(nested);
                }
            }
        }
        reachable.insert(digest, (kind, body));
    }
    Ok(reachable)
}

pub fn write_reachable_blobs<W>(
    tape_id: &[u8; 16],
    reachable: &BTreeMap<[u8; 32], (BlobKind, Vec<u8>)>,
    mut write: impl FnMut(&[u8]) -> Result<(), W>,
) -> Result<u64, W> {
    let mut seq = 0u64;
    for (&digest, (kind, body)) in reachable {
        for payload in encode_blob_payloads(digest, *kind, body) {
            let block = stream_block(tape_id, 0, BLOB_STREAM, seq, &payload);
            write(&block)?;
            seq += 1;
        }
    }
    Ok(seq)
}

pub fn prune_tape<E, W>(
    mut read: impl FnMut(u64, &mut [u8]) -> Result<usize, E>,
    mut write: impl FnMut(&[u8]) -> Result<(), W>,
    options: &PruneOptions,
) -> Result<PruneReport, PruneError<E, W>> {
    let (mut index, header) = Index::open(&mut read).map_err(PruneError::Read)?;
    let tape_id = header.tape_id;
    let paths: Vec<(u32, String)> = index.paths().collect();
    let name_to_id: BTreeMap<_, _> = paths
        .iter()
        .map(|(id, name)| (name.as_str(), *id))
        .collect();
    let mut drop_set: BTreeSet<u32> = BTreeSet::new();
    for unit in &options.drop_units {
        let Some(&id) = name_to_id.get(unit.as_str()) else {
            return Err(PruneError::UnknownUnit(unit.clone()));
        };
        if id == 0 {
            return Err(PruneError::CannotDropRoot);
        }
        match index.stream_state(id) {
            Some(StreamState::Recorded { ended: true }) => {
                drop_set.insert(id);
            }
            Some(StreamState::Recorded { ended: false }) => {
                return Err(PruneError::UnfinishedStream {
                    unit: unit.clone(),
                    stream: id,
                });
            }
            Some(StreamState::Opaque { .. }) => {
                return Err(PruneError::CannotDropOpaque { unit: unit.clone() });
            }
            Some(StreamState::Pruned { .. }) => {}
            None => return Err(PruneError::UnknownUnit(unit.clone())),
        }
    }

    if let Some(keep_n) = options.keep_last_epochs {
        let mut root_epochs = Vec::new();
        for (id, name) in &paths {
            if let Some((0, spawn)) = index.stream_parent(*id)
                && let Some(StreamState::Recorded { ended }) = index.stream_state(*id)
            {
                root_epochs.push((spawn, *id, name, ended));
            }
        }
        root_epochs.sort_by_key(|&(spawn, ..)| spawn);
        for &(_, id, unit, ended) in &root_epochs[..root_epochs.len().saturating_sub(keep_n)] {
            if !ended {
                return Err(PruneError::UnfinishedStream {
                    unit: unit.clone(),
                    stream: id,
                });
            }
            drop_set.insert(id);
        }
    }

    let mut root_digests: BTreeSet<[u8; 32]> = BTreeSet::new();
    let blob_index = index.blob_index();
    let blobs_before = index.blobs().len();

    let mut tombstones = Vec::new();
    let mut dropped_units = Vec::new();
    let mut opaque = Vec::new();
    let mut recorded = Vec::new();
    for (id, name) in &paths {
        if drop_set.contains(id) {
            let parent = index
                .stream_parent(*id)
                .ok_or(PruneError::Read(Stop::Corrupt.into()))?;
            dropped_units.push(name.clone());
            tombstones.push((*id, parent));
            continue;
        }
        if let Some(StreamState::Pruned { parent }) = index.stream_state(*id) {
            tombstones.push((*id, parent));
            continue;
        }
        let locations = index
            .stream_locations(*id)
            .ok_or(PruneError::Read(Stop::Corrupt.into()))?;
        let Some(mut blocks) = index.take(*id) else {
            opaque.push(locations[0]);
            continue;
        };
        recorded.push(locations);
        let mut decoder = blocks.decoder(&mut read).map_err(PruneError::Read)?;
        if let Some(entry) = decoder.take_entry() {
            root_digests.extend(entry.body().value.shared_digests());
        }
        loop {
            let (flags, payload) = match blocks.next(&mut read) {
                Ok(Some(block)) => block,
                Ok(None) => break,
                Err(ReadError::Format(Stop::Truncated | Stop::Missing)) => break,
                Err(err) => return Err(PruneError::Read(err)),
            };
            let frames = decoder.block(payload, flags & END != 0).map_err(|_| {
                PruneError::CorruptStream {
                    unit: name.clone(),
                    stream: *id,
                }
            })?;
            if let Some(entry) = decoder.take_entry() {
                root_digests.extend(entry.body().value.shared_digests());
            }
            for frame in &frames {
                collect_frame_blob_digests(frame, &mut root_digests);
            }
        }
    }

    let reachable_blobs = reachable_blobs(&blob_index, &root_digests, false, &mut read)?;
    let mut bytes = Vec::new();
    let mut raw_block = |(number, offset), write: &mut dyn FnMut(&[u8]) -> Result<(), W>| {
        read_checked_at(&mut bytes, &tape_id, number, offset, &mut read)
            .map_err(PruneError::Read)?;
        write(&bytes).map_err(PruneError::Write)
    };
    raw_block((0, 0), &mut write)?;
    write_reachable_blobs(&tape_id, &reachable_blobs, &mut write).map_err(PruneError::Write)?;

    for &(id, (parent, spawn)) in &tombstones {
        write(&pruned_tombstone_block(&tape_id, id, parent, spawn)).map_err(PruneError::Write)?;
    }
    for &location in &opaque {
        raw_block(location, &mut write)?;
    }
    // The root header was written first. Its remaining blocks seal the tape last.
    let (root, helpers) = recorded
        .split_first()
        .ok_or(PruneError::Read(Stop::Corrupt.into()))?;
    for &location in helpers.iter().flatten().chain(&root[1..]) {
        raw_block(location, &mut write)?;
    }

    let blobs_kept = reachable_blobs.len();
    Ok(PruneReport {
        kept_recorded: recorded.len(),
        opaque: opaque.len(),
        pruned_now: dropped_units.len(),
        pruned_total: tombstones.len(),
        blobs_before,
        blobs_kept,
        blobs_dropped: blobs_before.saturating_sub(blobs_kept),
        dropped_units,
    })
}

#[cfg(test)]
mod tests;
