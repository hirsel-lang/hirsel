//! `Shared` node metadata and `BLOB_STREAM` payload emission for unit tapes.
use super::super::*;
use super::item_grants::{self, Granted};
use super::{CAPABILITY_ITEM, UNDECODED, noting_metadata, stream};
use hirsel_core_layout::cross::{CAPABILITY, SECRET, SHARED};
use hirsel_rt_kernel::recording::group::Group;
use hirsel_rt_kernel::unit::cross::Cross;
use std::collections::HashMap;

/// Replay-only per-unit metadata for a homed `Shared` node made by `shared.new`.
pub(in crate::tape) struct HomedReplayNode {
    pub(in crate::tape) stream: u32,
    pub(in crate::tape) ordinal: u64,
    pub(in crate::tape) bytes: u64,
    pub(in crate::tape) owners: Vec<[u64; 4]>,
    pub(in crate::tape) cached_digest: Option<[u8; 32]>,
}

/// Replay-only per-unit metadata for a stand-in `Shared` node unpacked from `BLOB_STREAM`.
pub(in crate::tape) struct StandInNode {
    pub(in crate::tape) home_stream: u32,
    pub(in crate::tape) home_ordinal: u64,
    pub(in crate::tape) blob_digest: [u8; 32],
    pub(in crate::tape) bytes: u64,
    pub(in crate::tape) owners: Vec<[u64; 4]>,
    pub(in crate::tape) dir_mounts: Vec<format::DirMount>,
}

/// Cached `BLOB_STREAM` digest for a live `Shared` node (immutable by CONC-15).
#[derive(Clone)]
struct CachedBlob {
    tape_id: [u8; 16],
    digest: [u8; 32],
    dir_mounts: Vec<format::DirMount>,
}

/// What every unit of the run knows of a `Shared` node made while recording:
/// its home stream and its ordinal there, and its payload's layout. Keyed by
/// the node's address; a newer node at the same address replaces the entry.
/// Only populated during recording — replay stores stand-ins and homed nodes
/// per-unit inside `Live.takes`.
pub(super) struct Node {
    pub(super) stream: u32,
    pub(super) ordinal: u64,
    bytes: u64,
    owners: Vec<[u64; 4]>,
    blob: Option<CachedBlob>,
}

static NODES: Mutex<Option<HashMap<usize, Node>>> = Mutex::new(None);

pub(super) fn nodes<R>(f: impl FnOnce(&mut HashMap<usize, Node>) -> R) -> R {
    f(NODES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new))
}

/// Look up a live `Shared[T]` node's payload `(flat_bytes, owners)` layout,
/// reading per-unit tables on replay and global `NODES` on recording.
pub(super) fn node_layout(live: &Live, node: usize) -> Option<(u64, Vec<[u64; 4]>)> {
    if live.replaying() {
        if let Some(h) = live.takes.homed_nodes.get(&node) {
            return Some((h.bytes, h.owners.clone()));
        }
        if let Some(s) = live.takes.stand_in_nodes.get(&node) {
            return Some((s.bytes, s.owners.clone()));
        }
        return None;
    }
    nodes(|n| n.get(&node).map(|e| (e.bytes, e.owners.clone())))
}

/// `shared.new`: the node's ordinal in its home stream, and its payload's
/// layout for the snapshots that carry it out.
#[unsafe(export_name = "hirsel_rt_recording_shared_new")]
pub(crate) fn shared_new(group: Option<Group>, node: usize, payload: &Cross) {
    noting_metadata(group, |live| {
        let ordinal = live.unit_object();
        live.takes.nodes.insert(node, ordinal);
        if live.replaying() {
            live.takes.homed_nodes.insert(
                node,
                HomedReplayNode {
                    stream: stream(live),
                    ordinal,
                    bytes: payload.bytes,
                    owners: payload.owners().to_vec(),
                    cached_digest: None,
                },
            );
            return;
        }
        let entry = Node {
            stream: stream(live),
            ordinal,
            bytes: payload.bytes,
            owners: payload.owners().to_vec(),
            blob: None,
        };
        nodes(|n| n.insert(node, entry));
    });
}

/// Destination for `BLOB_STREAM` writes while serializing a `Shared` snapshot.
pub(in crate::tape) enum SharedSink<'a> {
    /// Recording inside a locked `Live` cell (`send_item`, `take`, `helper::spawn`).
    Live {
        live: &'a mut Live,
        /// Helper spawn uses parent's `BlobHandle` while child `Live` is `Side::Entering`.
        handle: Option<&'a writer::BlobHandle>,
    },
    /// Recording inside `Helper::end` (outside any cell lock, or with live cell).
    Handle(Option<&'a writer::BlobHandle>),
    /// Replaying: computes digests from per-unit `live.takes`, writes nothing.
    Replay(&'a mut Live),
}

impl SharedSink<'_> {
    fn tape_id(&self) -> Option<[u8; 16]> {
        match self {
            Self::Live { live, .. } => Some(live.tape_id),
            Self::Handle(Some(h)) => Some(h.tape_id()),
            Self::Handle(None) | Self::Replay(_) => None,
        }
    }

    fn push_blob(&mut self, digest: [u8; 32], kind: format::BlobKind, body: &[u8]) -> bool {
        match self {
            Self::Live {
                handle: Some(h), ..
            } => h.push(digest, kind, body),
            Self::Live { live, handle: None } => match &mut live.side {
                Side::Record(rec) => rec.push_blob(digest, kind, body),
                Side::Opaque(op) => op
                    .writer_stream
                    .as_ref()
                    .is_some_and(|s| s.blob_handle(live.tape_id).push(digest, kind, body)),
                _ => false,
            },
            Self::Handle(Some(h)) => h.push(digest, kind, body),
            Self::Handle(None) => false,
            Self::Replay(_) => true,
        }
    }
}

/// Ensure the `SharedPayload` blob for `node` (and any nested `Shared` nodes in
/// post-order) is computed and pushed to `BLOB_STREAM`, returning
/// `(home_stream, home_ordinal, blob_digest)`.
pub(in crate::tape) fn ensure_shared_blob(
    node: u64,
    grants: &[Granted],
    sink: &mut SharedSink<'_>,
) -> Result<(u32, u64, [u8; 32]), &'static str> {
    if let SharedSink::Replay(live) = sink {
        if let Some(s) = live.takes.stand_in_nodes.get(&(node as usize)) {
            return Ok((s.home_stream, s.home_ordinal, s.blob_digest));
        }
        let (home_stream, home_ordinal, bytes, owners, cached) = live
            .takes
            .homed_nodes
            .get(&(node as usize))
            .map(|h| {
                (
                    h.stream,
                    h.ordinal,
                    h.bytes,
                    h.owners.clone(),
                    h.cached_digest,
                )
            })
            .ok_or(UNNAMED_NODE)?;
        if let Some(digest) = cached {
            return Ok((home_stream, home_ordinal, digest));
        }
        let canonical = encode_shared_canonical_value(node, bytes, &owners, grants, sink)?;
        let body = format::encode_shared_payload(bytes, &owners, &canonical);
        let digest = format::blob_digest(format::BlobKind::SharedPayload, &body);
        if let SharedSink::Replay(live) = sink
            && let Some(h) = live.takes.homed_nodes.get_mut(&(node as usize))
        {
            h.cached_digest = Some(digest);
        }
        return Ok((home_stream, home_ordinal, digest));
    }

    let tape_id = sink.tape_id();
    let (home_stream, home_ordinal, bytes, owners, cached) = nodes(|n| {
        n.get(&(node as usize)).map(|e| {
            let hit = e
                .blob
                .as_ref()
                .filter(|b| Some(b.tape_id) == tape_id)
                .map(|b| b.digest);
            (e.stream, e.ordinal, e.bytes, e.owners.clone(), hit)
        })
    })
    .ok_or(UNNAMED_NODE)?;
    if let Some(digest) = cached {
        return Ok((home_stream, home_ordinal, digest));
    }

    let canonical = encode_shared_canonical_value(node, bytes, &owners, grants, sink)?;
    let body = format::encode_shared_payload(bytes, &owners, &canonical);
    let digest = format::blob_digest(format::BlobKind::SharedPayload, &body);
    if !sink.push_blob(digest, format::BlobKind::SharedPayload, &body) {
        return Err(BLOB_TRUNCATED);
    }
    let dir_mounts = format::CanonicalValue::decode(&canonical)
        .map(|v| {
            let mut m = v.dir_mounts();
            m.extend(shared_dir_mounts(&v.shared_digests()));
            m
        })
        .unwrap_or_default();
    if let Some(tape_id) = tape_id {
        nodes(|n| {
            if let Some(e) = n.get_mut(&(node as usize)) {
                e.blob = Some(CachedBlob {
                    tape_id,
                    digest,
                    dir_mounts,
                });
            }
        });
    }
    Ok((home_stream, home_ordinal, digest))
}

fn encode_shared_canonical_value(
    node: u64,
    bytes: u64,
    owners: &[[u64; 4]],
    grants: &[Granted],
    sink: &mut SharedSink<'_>,
) -> Result<Vec<u8>, &'static str> {
    let payload = Cross {
        bytes,
        owners: owners.as_ptr(),
        count: owners.len() as u64,
        at: 0,
        len: bytes,
    };
    let mut handle = |kind, word: u64| match kind {
        SHARED => {
            let (hs, ho, digest) = ensure_shared_blob(word, grants, sink)?;
            Ok(encode_shared_snapshot(0, hs, ho, &digest, &[]))
        }
        CAPABILITY | SECRET => item_grants::sent(grants, kind, word),
        _ => Err(CAPABILITY_ITEM),
    };
    // SAFETY: a live holder pins its node, whose payload at `node + 8` is
    // laid out by `owners`.
    let raw = unsafe { helper::value((node + 8) as *const u8, &payload, None, &mut handle) }?;
    let val = format::Value::decode(&raw).map_err(|_| UNDECODED)?;
    Ok(val.canonical())
}

/// Encode a `Value`-form tag-1 `Shared` snapshot (without the leading part tag `1`).
pub(in crate::tape) fn encode_shared_snapshot(
    ordinal: u64,
    home_stream: u32,
    home_ordinal: u64,
    blob_digest: &[u8; 32],
    nested_ords: &[u64],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(48 + nested_ords.len() * 2);
    out.push(1);
    put_varint(&mut out, ordinal);
    out.extend_from_slice(&home_stream.to_le_bytes());
    put_varint(&mut out, home_ordinal);
    out.extend_from_slice(blob_digest);
    put_varint(&mut out, nested_ords.len() as u64);
    for &ord in nested_ords {
        put_varint(&mut out, ord);
    }
    out
}

/// Collect any `ServedDir` mounts transitively referenced by `Shared` blobs in
/// recording mode (from `NODES` cache).
pub(in crate::tape) fn shared_dir_mounts(digests: &[[u8; 32]]) -> Vec<format::DirMount> {
    if digests.is_empty() {
        return Vec::new();
    }
    nodes(|n| {
        let mut mounts = Vec::new();
        for digest in digests {
            if let Some(node) = n
                .values()
                .find(|e| e.blob.as_ref().is_some_and(|b| &b.digest == digest))
                && let Some(blob) = &node.blob
            {
                mounts.extend_from_slice(&blob.dir_mounts);
            }
        }
        mounts
    })
}

/// Sender-side `Shared` snapshot (for `send_item` and `replay_args`): ensures
/// blob emission when recording, writes placeholder `nested_count = 0` (stripped
/// in `CanonicalValue`).
pub(in crate::tape) fn shared_sender_snapshot(
    node: u64,
    ordinal: u64,
    grants: &[Granted],
    sink: &mut SharedSink<'_>,
) -> Result<Vec<u8>, &'static str> {
    let (hs, ho, digest) = ensure_shared_blob(node, grants, sink)?;
    Ok(encode_shared_snapshot(ordinal, hs, ho, &digest, &[]))
}

pub(in crate::tape) const UNNAMED_NODE: &str = "a Shared node the recording did not name";
const BLOB_TRUNCATED: &str = "blob table truncated";

/// A handle that arrives in a value, an item, a helper's entry or its result,
/// as the receiving unit's snapshot.
#[allow(clippy::too_many_arguments)]
pub(in crate::tape) fn arrive(
    live: &mut Live,
    at: usize,
    generation: u32,
    grants: &[Granted],
    designations: &mut Vec<item_grants::Designation>,
    sockets: Option<&hirsel_rt_kernel::unit::sockets::CrossingSockets>,
    blob_handle: Option<&writer::BlobHandle>,
    kind: u64,
    word: u64,
) -> Result<Vec<u8>, &'static str> {
    use hirsel_core_layout::cross::{CLIENT, MEDIA, POSTED_PUBLISHER, POSTED_READER, SOCKET};
    match kind {
        CLIENT => {
            let o = live.unit_object();
            live.takes.clients.insert(word as usize, o);
            super::client_snapshot(word, o)
        }
        SHARED => {
            let outer_ord = live.unit_object();
            live.takes.nodes.insert(word as usize, outer_ord);
            let (hs, ho, digest) = {
                let mut sink = SharedSink::Live {
                    live,
                    handle: blob_handle,
                };
                ensure_shared_blob(word, grants, &mut sink)?
            };
            let mut nested_ords = Vec::new();
            // SAFETY: `word` is a live `Shared` holder pinned by the arriving value.
            unsafe {
                helper::walk_shared_nested_handles(word, &mut |nested_kind, nested_word| {
                    match nested_kind {
                        SHARED => {
                            let o = live.unit_object();
                            live.takes.nodes.insert(nested_word as usize, o);
                            nested_ords.push(o);
                            Ok(())
                        }
                        CAPABILITY | SECRET => {
                            let snap = item_grants::arrived(
                                live,
                                generation,
                                grants,
                                nested_kind,
                                nested_word,
                                designations,
                            )?;
                            let o = format::Cursor::new(&snap[1..])
                                .varint()
                                .map_err(|_| UNDECODED)?;
                            nested_ords.push(o);
                            Ok(())
                        }
                        _ => Err(CAPABILITY_ITEM),
                    }
                })?;
            }
            Ok(encode_shared_snapshot(
                outer_ord,
                hs,
                ho,
                &digest,
                &nested_ords,
            ))
        }
        CAPABILITY | SECRET => {
            item_grants::arrived(live, generation, grants, kind, word, designations)
        }
        MEDIA => {
            let ordinal = live.unit_object();
            // SAFETY: the arriving value transfers exclusive ownership.
            unsafe { hirsel_rt_host::media::snapshot(word, Some(ordinal)) }
        }
        SOCKET => super::crossing::arrived(live, at, generation, sockets, word),
        POSTED_PUBLISHER => super::posted::arrive_record(live, word, true),
        POSTED_READER => super::posted::arrive_record(live, word, false),
        _ => Err(CAPABILITY_ITEM),
    }
}

/// Assign a receiver ordinal (and capability/socket side effects) for one
/// flattened handle entry from `Helper::end`'s `EndTake.handles`.
#[allow(clippy::too_many_arguments)]
pub(super) fn arrive_flattened_ordinal(
    live: &mut Live,
    at: usize,
    generation: u32,
    grants: &[Granted],
    designations: &mut Vec<item_grants::Designation>,
    sockets: Option<&hirsel_rt_kernel::unit::sockets::CrossingSockets>,
    kind: u64,
    word: u64,
) -> Result<u64, &'static str> {
    match kind {
        SHARED => {
            let o = live.unit_object();
            live.takes.nodes.insert(word as usize, o);
            Ok(o)
        }
        _ => {
            let snapshot = arrive(
                live,
                at,
                generation,
                grants,
                designations,
                sockets,
                None,
                kind,
                word,
            )?;
            format::Cursor::new(&snapshot[1..])
                .varint()
                .map_err(|_| UNDECODED)
        }
    }
}
