//! Offline cross-unit history consistency checker (`hirsel tape verify`, C1–C7).
//!
//! Operates purely on tape bytes via [`Index`], [`Decoder`], and [`BlobEntry`]
//! with zero runtime or compiler dependencies. Checks:
//! - **C1**: Block & index integrity (no damaged/corrupt/truncated streams).
//! - **C2**: `BLOB_STREAM` SHA-256 integrity, `SharedPayload` decoding, digest
//!   presence for every reference, and blob DAG acyclicity.
//! - **C3**: `UNIT_SPAWN` ↔ child `Entry` ↔ `HelperEnd` agreement.
//! - **C4**: Per-sender FIFO `CONN_SEND`/`CONN_TRY_SEND` ↔ `Arrival::Item`
//!   matching (modulo `Opaque` and `Pruned` peers).
//! - **C5**: Release uniqueness & survivor adoption for `LastRelease`,
//!   `SharedRelease`, and `PostedRelease`.
//! - **C6**: Cross-unit causal DAG acyclicity (Kahn's topological sort with
//!   shortest-cycle witness).
//! - **C7**: Modular [`RegisterVerifier`] (`PostedRegisterVerifier`) verifying
//!   `POST_PUBLISH` ↔ `Arrival::PostedRead` matching, per-`(reader, reg)`
//!   monotonicity (`repeat_count >= 1`), and happens-before linearizability.
mod helpers;
mod register;
#[cfg(test)]
mod tests;
mod types;

pub use register::{PostedRegisterVerifier, RegisterVerifier};
pub use types::{RegisterWitness, Violation};

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use self::helpers::{
    canonical_helper_ending_outcome_bytes, canonical_helper_outcome_bytes, check_release,
    extract_shortest_cycle, find_blob_cycle, literal_spawn_descriptor, read_blob_raw,
    unit_spawn_args,
};
use crate::blobs::{BlobEntry, BlobKind, SharedPayload, blob_digest};
use crate::{
    Args, Arrival, BLOB_STREAM, END, Entry, Frame, HelperEnding, HelperOutcome, Index, ReadError,
    Settlement, Stop, StreamState, SurvivorKind, SurvivorName, op,
};

/// One frame position in a recorded unit stream (`frame == 0` is stream entry).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FramePos {
    pub stream: u32,
    pub frame: u64,
}

/// One directed happens-before edge in the cross-unit causal graph.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CausalEdge {
    pub from: FramePos,
    pub to: FramePos,
    pub kind: &'static str,
}

/// Summary of an offline consistency verification run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifyReport {
    pub sealed: usize,
    pub opaque: usize,
    pub pruned: usize,
    pub blobs: usize,
    pub violations: Vec<Violation>,
}

impl VerifyReport {
    pub fn is_consistent(&self) -> bool {
        self.violations.is_empty()
    }
}

/// Refusal error before consistency verification can run (I/O or unsupported format).
#[derive(Debug)]
pub enum VerifyError<E> {
    Source(E),
    UnsupportedFormat(u16),
}

/// Verify a tape using the default [`PostedRegisterVerifier`] (C1–C7).
pub fn verify<E>(
    read: impl FnMut(u64, &mut [u8]) -> Result<usize, E>,
) -> Result<VerifyReport, VerifyError<E>> {
    let mut reg = PostedRegisterVerifier::default();
    verify_with(read, &mut reg)
}

/// Verify a tape with a custom [`RegisterVerifier`] (C1–C7).
pub fn verify_with<E>(
    mut read: impl FnMut(u64, &mut [u8]) -> Result<usize, E>,
    register_verifier: &mut dyn RegisterVerifier,
) -> Result<VerifyReport, VerifyError<E>> {
    let (mut index, _header) = match Index::open(&mut read) {
        Ok(opened) => opened,
        Err(ReadError::Source(e)) => return Err(VerifyError::Source(e)),
        Err(ReadError::Format(Stop::UnsupportedFormat(v))) => {
            return Err(VerifyError::UnsupportedFormat(v));
        }
        Err(ReadError::Format(Stop::Damaged(block))) => {
            return Ok(VerifyReport {
                sealed: 0,
                opaque: 0,
                pruned: 0,
                blobs: 0,
                violations: vec![Violation::DamagedBlock { block }],
            });
        }
        Err(ReadError::Format(Stop::Truncated | Stop::Missing)) => {
            return Ok(VerifyReport {
                sealed: 0,
                opaque: 0,
                pruned: 0,
                blobs: 0,
                violations: vec![Violation::TruncatedStream {
                    unit: String::from("root"),
                    stream: 0,
                    frame: 0,
                }],
            });
        }
        Err(ReadError::Format(Stop::Corrupt)) => {
            return Ok(VerifyReport {
                sealed: 0,
                opaque: 0,
                pruned: 0,
                blobs: 0,
                violations: vec![Violation::CorruptStream {
                    unit: String::from("root"),
                    stream: 0,
                    frame: 0,
                }],
            });
        }
    };

    let mut violations = Vec::new();
    let paths: Vec<(u32, String)> = index.paths().collect();
    let stream_names: BTreeMap<u32, String> = paths.iter().cloned().collect();
    let mut stream_states: BTreeMap<u32, StreamState> = BTreeMap::new();
    let mut stream_parents: BTreeMap<u32, (u32, u64)> = BTreeMap::new();
    let mut sealed = 0usize;
    let mut opaque = 0usize;
    let mut pruned = 0usize;

    for &(id, _) in &paths {
        if let Some(st) = index.stream_state(id) {
            match &st {
                StreamState::Recorded { ended: true, .. } => sealed += 1,
                StreamState::Recorded { .. } => {}
                StreamState::Opaque { .. } => opaque += 1,
                StreamState::Pruned { .. } => pruned += 1,
            }
            stream_states.insert(id, st);
        }
        if let Some(p) = index.stream_parent(id) {
            stream_parents.insert(id, p);
        }
    }

    let tape_id = index.tape_id();
    if index.is_blob_truncated() {
        violations.push(Violation::TruncatedStream {
            unit: String::from("BLOB_STREAM"),
            stream: BLOB_STREAM,
            frame: 0,
        });
    }
    let blob_entries: BTreeMap<[u8; 32], BlobEntry> = index.blobs().clone();
    let blobs_count = blob_entries.len();

    // C2: Verify every blob's SHA-256 digest and build nested digest DAG.
    let mut blob_deps: BTreeMap<[u8; 32], Vec<[u8; 32]>> = BTreeMap::new();
    let mut referenced_blobs: Vec<(String, u32, u64, [u8; 32])> = Vec::new();

    for (&digest, entry) in &blob_entries {
        match read_blob_raw(tape_id, entry, &mut read) {
            Ok(body) => {
                let actual = blob_digest(entry.kind, &body);
                if actual != digest {
                    violations.push(Violation::BlobDigestMismatch {
                        digest,
                        actual,
                        block: entry.chunks.first().map_or(0, |c| c.block_number),
                    });
                } else if entry.kind == BlobKind::SharedPayload {
                    match SharedPayload::decode(&body) {
                        Ok(payload) => {
                            let nested = payload.value.shared_digests();
                            for &d in &nested {
                                if !blob_entries.contains_key(&d) {
                                    violations.push(Violation::MissingBlob {
                                        unit: String::from("BLOB_STREAM"),
                                        stream: BLOB_STREAM,
                                        frame: entry.chunks.first().map_or(0, |c| c.block_number),
                                        digest: d,
                                    });
                                }
                            }
                            blob_deps.insert(digest, nested);
                        }
                        Err(_) => {
                            violations.push(Violation::CorruptStream {
                                unit: String::from("BLOB_STREAM"),
                                stream: BLOB_STREAM,
                                frame: entry.chunks.first().map_or(0, |c| c.block_number),
                            });
                        }
                    }
                }
            }
            Err(ReadError::Source(e)) => return Err(VerifyError::Source(e)),
            Err(ReadError::Format(Stop::Damaged(block))) => {
                violations.push(Violation::DamagedBlock { block });
            }
            Err(ReadError::Format(_)) => {
                violations.push(Violation::CorruptStream {
                    unit: String::from("BLOB_STREAM"),
                    stream: BLOB_STREAM,
                    frame: entry.chunks.first().map_or(0, |c| c.block_number),
                });
            }
        }
    }

    if let Some(cycle) = find_blob_cycle(&blob_deps) {
        violations.push(Violation::BlobCycle { cycle });
    }

    // Per-stream collected records for C3, C4, C5, C6.
    struct SpawnRec {
        spawn_index: u64,
        child_stream: u32,
        frame: u64,
        args: Args,
    }
    struct HelperEndTakeRec {
        helper_ord: u64,
        frame: u64,
        kind: crate::EndKind,
        canonical_body: Vec<u8>,
        residual: u64,
    }
    struct ItemTakeRec {
        receiver: u32,
        frame: u64,
        conn_ord: u64,
        sender_stream: u32,
        send_seq: u64,
        canonical_args: Args,
    }

    let mut spawns_by_parent: BTreeMap<u32, Vec<SpawnRec>> = BTreeMap::new();
    let mut entries_by_stream: BTreeMap<u32, Entry> = BTreeMap::new();
    let mut child_ends: BTreeMap<u32, (u64, HelperEnding)> = BTreeMap::new();
    let mut helper_end_takes: BTreeMap<u32, Vec<HelperEndTakeRec>> = BTreeMap::new();
    // Accepted sends: `(sender, inbox_stream, conn_ord, send_seq) -> (send_frame, args)`
    let mut accepted_sends: BTreeMap<(u32, u32, u64, u64), (u64, Args)> = BTreeMap::new();
    let mut item_takes: Vec<ItemTakeRec> = Vec::new();
    // C5: adopted survivors per unit, and seen releases across the whole tape.
    let mut adopted_survivors: BTreeMap<u32, BTreeSet<SurvivorName>> = BTreeMap::new();
    let mut seen_releases: BTreeMap<(&'static str, u32, u64), (String, u64)> = BTreeMap::new();
    // Track decoded frame count per recorded stream for C6 intra-stream order.
    let mut stream_max_frame: BTreeMap<u32, u64> = BTreeMap::new();

    for (id, unit_name) in &paths {
        let Some(mut blocks) = index.take(*id) else {
            continue;
        };
        let mut decoder = match blocks.decoder(&mut read) {
            Ok(d) => d,
            Err(ReadError::Source(e)) => return Err(VerifyError::Source(e)),
            Err(ReadError::Format(Stop::Damaged(block))) => {
                violations.push(Violation::DamagedBlock { block });
                continue;
            }
            Err(ReadError::Format(_)) => {
                violations.push(Violation::CorruptStream {
                    unit: unit_name.clone(),
                    stream: *id,
                    frame: 0,
                });
                continue;
            }
        };
        if let Some(entry) = decoder.take_entry() {
            for d in entry.body().value.shared_digests() {
                referenced_blobs.push((unit_name.clone(), *id, 0, d));
            }
            entries_by_stream.insert(*id, entry);
        }

        let mut at = 0u64;
        let mut saw_end = false;
        let mut spawn_counter = 0u64;
        // Waiting CONN_SEND issues in this stream: `issue_pos -> (inbox_stream, conn_ord, args)`
        let mut waiting_sends: BTreeMap<u64, (u32, u64, Args)> = BTreeMap::new();

        loop {
            let (flags, payload) = match blocks.next(&mut read) {
                Ok(Some(block)) => block,
                Ok(None) => break,
                Err(ReadError::Source(e)) => return Err(VerifyError::Source(e)),
                Err(ReadError::Format(Stop::Damaged(block))) => {
                    violations.push(Violation::DamagedBlock { block });
                    saw_end = true; // already reported
                    break;
                }
                Err(ReadError::Format(Stop::Truncated | Stop::Missing)) => {
                    violations.push(Violation::TruncatedStream {
                        unit: unit_name.clone(),
                        stream: *id,
                        frame: at,
                    });
                    saw_end = true; // already reported
                    break;
                }
                Err(ReadError::Format(_)) => {
                    violations.push(Violation::CorruptStream {
                        unit: unit_name.clone(),
                        stream: *id,
                        frame: at,
                    });
                    saw_end = true;
                    break;
                }
            };
            let is_end = flags & END != 0;
            let frames = match decoder.block(payload, is_end) {
                Ok(f) => f,
                Err(_) => {
                    violations.push(Violation::CorruptStream {
                        unit: unit_name.clone(),
                        stream: *id,
                        frame: at + 1,
                    });
                    saw_end = true;
                    break;
                }
            };
            if let Some(entry) = decoder.take_entry() {
                for d in entry.body().value.shared_digests() {
                    referenced_blobs.push((unit_name.clone(), *id, 0, d));
                }
                entries_by_stream.insert(*id, entry);
            }
            for frame in frames {
                at += 1;
                register_verifier.observe_frame(*id, at, &frame);
                match &frame {
                    Frame::Op {
                        op: op::UNIT_SPAWN,
                        args,
                        out,
                        ..
                    } => {
                        let idx = spawn_counter;
                        spawn_counter += 1;
                        spawns_by_parent.entry(*id).or_default().push(SpawnRec {
                            spawn_index: idx,
                            child_stream: out.value as u32,
                            frame: at,
                            args: args.clone(),
                        });
                    }
                    Frame::Op {
                        op: op::CONN_SEND | op::CONN_TRY_SEND,
                        args,
                        out,
                        ..
                    } => {
                        if out.value == 0
                            && let Some(meta) = out.send
                        {
                            accepted_sends.insert(
                                (*id, meta.inbox_stream, meta.conn_ordinal, meta.send_seq),
                                (at, args.clone()),
                            );
                        }
                    }
                    Frame::Issue {
                        op: op::CONN_SEND,
                        args,
                        send_target: Some(target),
                        ..
                    } => {
                        waiting_sends
                            .insert(at, (target.inbox_stream, target.conn_ordinal, args.clone()));
                    }
                    Frame::Op {
                        op: op::POST_PUBLISH,
                        out,
                        ..
                    } => {
                        if let Some(meta) = out.post_publish {
                            referenced_blobs.push((unit_name.clone(), *id, at, meta.blob_digest));
                        }
                    }
                    Frame::Take { body, .. } => match body.arrival() {
                        Arrival::Item(conn_ord, sender_stream, send_seq, val) => {
                            for d in val.shared_digests() {
                                referenced_blobs.push((unit_name.clone(), *id, at, d));
                            }
                            item_takes.push(ItemTakeRec {
                                receiver: *id,
                                frame: at,
                                conn_ord,
                                sender_stream,
                                send_seq,
                                canonical_args: Args::of(&val.canonical()),
                            });
                        }
                        Arrival::Settlement(issue_pos, settlement) => match settlement {
                            Settlement::Accepted(send_seq) => {
                                if let Some((inbox_stream, conn_ord, args)) =
                                    waiting_sends.remove(&issue_pos)
                                {
                                    accepted_sends.insert(
                                        (*id, inbox_stream, conn_ord, send_seq),
                                        (issue_pos, args),
                                    );
                                }
                            }
                            Settlement::Closed(val) => {
                                waiting_sends.remove(&issue_pos);
                                for d in val.shared_digests() {
                                    referenced_blobs.push((unit_name.clone(), *id, at, d));
                                }
                            }
                            Settlement::Withdrawn => {
                                waiting_sends.remove(&issue_pos);
                            }
                        },
                        Arrival::HelperEnd(
                            helper_ord,
                            outcome,
                            residual,
                            _run_grants,
                            survivors,
                        ) => {
                            if let HelperOutcome::Returned(ref val) = outcome {
                                for d in val.shared_digests() {
                                    referenced_blobs.push((unit_name.clone(), *id, at, d));
                                }
                            }
                            for s in &survivors {
                                adopted_survivors.entry(*id).or_default().insert(s.name);
                            }
                            let canonical_body = canonical_helper_outcome_bytes(&outcome);
                            helper_end_takes
                                .entry(*id)
                                .or_default()
                                .push(HelperEndTakeRec {
                                    helper_ord,
                                    frame: at,
                                    kind: outcome.kind(),
                                    canonical_body,
                                    residual,
                                });
                        }
                        Arrival::LastRelease(home_stream, home_ordinal, _, _) => {
                            check_release(
                                "Connection",
                                SurvivorKind::Connection,
                                *id,
                                unit_name,
                                at,
                                home_stream,
                                home_ordinal,
                                &adopted_survivors,
                                &mut seen_releases,
                                &mut violations,
                            );
                        }
                        Arrival::SharedRelease(home_stream, home_ordinal) => {
                            check_release(
                                "Shared",
                                SurvivorKind::Shared,
                                *id,
                                unit_name,
                                at,
                                home_stream,
                                home_ordinal,
                                &adopted_survivors,
                                &mut seen_releases,
                                &mut violations,
                            );
                        }
                        Arrival::PostedRelease(home_stream, home_ordinal) => {
                            check_release(
                                "Posted",
                                SurvivorKind::Posted,
                                *id,
                                unit_name,
                                at,
                                home_stream,
                                home_ordinal,
                                &adopted_survivors,
                                &mut seen_releases,
                                &mut violations,
                            );
                        }
                        Arrival::PostedRead(pr) => {
                            if let Some(d) = pr.blob_digest {
                                referenced_blobs.push((unit_name.clone(), *id, at, d));
                            }
                        }
                        _ => {}
                    },
                    Frame::HelperEnd { ending, .. } => {
                        if let HelperOutcome::Returned(cv) = ending.outcome() {
                            for d in cv.shared_digests() {
                                referenced_blobs.push((unit_name.clone(), *id, at, d));
                            }
                        }
                        child_ends.insert(*id, (at, ending.clone()));
                        saw_end = true;
                    }
                    Frame::End { .. } => {
                        saw_end = true;
                    }
                    _ => {}
                }
            }
            if is_end {
                saw_end = true;
            }
        }
        if !saw_end {
            violations.push(Violation::TruncatedStream {
                unit: unit_name.clone(),
                stream: *id,
                frame: at,
            });
        }
        stream_max_frame.insert(*id, at);
    }

    // C2: Verify all referenced digests exist in BLOB_STREAM.
    for (unit, stream_id, frame, digest) in referenced_blobs {
        if !blob_entries.contains_key(&digest) {
            violations.push(Violation::MissingBlob {
                unit,
                stream: stream_id,
                frame,
                digest,
            });
        }
    }

    let name_of = |s: u32| {
        stream_names
            .get(&s)
            .cloned()
            .unwrap_or_else(|| format!("stream.{s}"))
    };

    // C1: Reject orphan helper streams whose parent stream is missing from the index.
    for (&child_id, &(parent_id, _)) in &stream_parents {
        if !stream_states.contains_key(&parent_id) {
            violations.push(Violation::CorruptStream {
                unit: name_of(child_id),
                stream: child_id,
                frame: 0,
            });
        }
    }

    // C6 causal edges collected across C3, C4, C7.
    let mut causal_edges: Vec<CausalEdge> = Vec::new();

    // C3: Spawn <-> Entry <-> HelperEnd parity.
    for (&parent_id, spawns) in &spawns_by_parent {
        let parent_name = name_of(parent_id);
        for sp in spawns {
            let Some(state) = stream_states.get(&sp.child_stream) else {
                violations.push(Violation::MissingChildStream {
                    parent: parent_name.clone(),
                    spawn_index: sp.spawn_index,
                    child_stream: sp.child_stream,
                    spawn_frame: sp.frame,
                });
                continue;
            };
            if stream_parents.get(&sp.child_stream) != Some(&(parent_id, sp.spawn_index)) {
                violations.push(Violation::SpawnEntryMismatch {
                    parent: parent_name.clone(),
                    spawn_frame: sp.frame,
                    child: name_of(sp.child_stream),
                    child_stream: sp.child_stream,
                });
                continue;
            }
            match state {
                StreamState::Recorded { .. } => {
                    if let Some(entry) = entries_by_stream.get(&sp.child_stream) {
                        let expected = Args::of(&unit_spawn_args(entry));
                        if expected != sp.args {
                            violations.push(Violation::SpawnEntryMismatch {
                                parent: parent_name.clone(),
                                spawn_frame: sp.frame,
                                child: name_of(sp.child_stream),
                                child_stream: sp.child_stream,
                            });
                        }
                    }
                    causal_edges.push(CausalEdge {
                        from: FramePos {
                            stream: parent_id,
                            frame: sp.frame,
                        },
                        to: FramePos {
                            stream: sp.child_stream,
                            frame: 0,
                        },
                        kind: "spawn",
                    });
                }
                StreamState::Opaque { descriptor, .. } => {
                    if let Some(expected_desc) = literal_spawn_descriptor(&sp.args)
                        && expected_desc != descriptor.as_slice()
                    {
                        violations.push(Violation::SpawnEntryMismatch {
                            parent: parent_name.clone(),
                            spawn_frame: sp.frame,
                            child: name_of(sp.child_stream),
                            child_stream: sp.child_stream,
                        });
                    }
                }
                StreamState::Pruned { .. } => {}
            }
        }
    }

    // C3 (reverse): Every child of a Recorded parent must correspond to a recorded UNIT_SPAWN.
    for (&child_id, &(parent_id, spawn_idx)) in &stream_parents {
        if !matches!(
            stream_states.get(&parent_id),
            Some(StreamState::Recorded { .. })
        ) {
            continue;
        }
        let matched = spawns_by_parent.get(&parent_id).is_some_and(|spawns| {
            spawns
                .iter()
                .any(|sp| sp.spawn_index == spawn_idx && sp.child_stream == child_id)
        });
        if !matched {
            violations.push(Violation::SpawnEntryMismatch {
                parent: name_of(parent_id),
                spawn_frame: 0,
                child: name_of(child_id),
                child_stream: child_id,
            });
        }
    }

    // C3 (HelperEnd): Match HelperEnd takes to spawned children by strictly increasing helper_ord.
    let helper_end_parents: BTreeSet<u32> = spawns_by_parent
        .keys()
        .chain(helper_end_takes.keys())
        .copied()
        .collect();
    for parent_id in helper_end_parents {
        let Some(takes) = helper_end_takes.get(&parent_id) else {
            continue;
        };
        let parent_name = name_of(parent_id);
        let spawns = spawns_by_parent
            .get(&parent_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let mut seen_ords = BTreeSet::new();
        let mut has_dup = false;
        for take in takes {
            if !seen_ords.insert(take.helper_ord) {
                has_dup = true;
                violations.push(Violation::HelperEndMismatch {
                    parent: parent_name.clone(),
                    take_frame: take.frame,
                    child: format!("helper#{}", take.helper_ord),
                    child_end_frame: 0,
                    field: "duplicate_take",
                });
            }
        }
        if takes.len() > spawns.len() {
            let extra = takes.last().expect("non-empty takes");
            violations.push(Violation::HelperEndMismatch {
                parent: parent_name.clone(),
                take_frame: extra.frame,
                child: format!("helper#{}", extra.helper_ord),
                child_end_frame: 0,
                field: "extra_take",
            });
            continue;
        }
        if !has_dup && takes.len() == spawns.len() && !spawns.is_empty() {
            let mut sorted: Vec<&HelperEndTakeRec> = takes.iter().collect();
            sorted.sort_by_key(|t| t.helper_ord);
            for (sp, take) in spawns.iter().zip(sorted.into_iter()) {
                let Some(StreamState::Recorded { ended, .. }) = stream_states.get(&sp.child_stream)
                else {
                    continue;
                };
                let Some((end_frame, ending)) = child_ends.get(&sp.child_stream) else {
                    if *ended {
                        violations.push(Violation::HelperEndMismatch {
                            parent: parent_name.clone(),
                            take_frame: take.frame,
                            child: name_of(sp.child_stream),
                            child_end_frame: 0,
                            field: "missing_child_end",
                        });
                    }
                    continue;
                };
                if take.kind != ending.kind() {
                    violations.push(Violation::HelperEndMismatch {
                        parent: parent_name.clone(),
                        take_frame: take.frame,
                        child: name_of(sp.child_stream),
                        child_end_frame: *end_frame,
                        field: "kind",
                    });
                } else if take.residual != ending.residual() {
                    violations.push(Violation::HelperEndMismatch {
                        parent: parent_name.clone(),
                        take_frame: take.frame,
                        child: name_of(sp.child_stream),
                        child_end_frame: *end_frame,
                        field: "residual",
                    });
                } else if take.canonical_body != canonical_helper_ending_outcome_bytes(ending) {
                    violations.push(Violation::HelperEndMismatch {
                        parent: parent_name.clone(),
                        take_frame: take.frame,
                        child: name_of(sp.child_stream),
                        child_end_frame: *end_frame,
                        field: "outcome",
                    });
                }
                causal_edges.push(CausalEdge {
                    from: FramePos {
                        stream: sp.child_stream,
                        frame: *end_frame,
                    },
                    to: FramePos {
                        stream: parent_id,
                        frame: take.frame,
                    },
                    kind: "helper_end",
                });
            }
        }
    }

    // C4: Send-Matches-Take & Per-Sender FIFO.
    let mut next_expected_seq: BTreeMap<(u32, u32, u64), u64> = BTreeMap::new();
    for item in &item_takes {
        match stream_states.get(&item.sender_stream) {
            Some(StreamState::Opaque { .. } | StreamState::Pruned { .. }) => continue,
            None => {
                violations.push(Violation::UnmatchedTake {
                    receiver: name_of(item.receiver),
                    take_frame: item.frame,
                    conn: item.conn_ord,
                    sender: name_of(item.sender_stream),
                    send_seq: item.send_seq,
                });
                continue;
            }
            Some(StreamState::Recorded { .. }) => {}
        }
        let fifo_key = (item.sender_stream, item.receiver, item.conn_ord);
        let expected = next_expected_seq.entry(fifo_key).or_insert(0);
        if item.send_seq != *expected {
            violations.push(Violation::FifoOrderViolation {
                receiver: name_of(item.receiver),
                take_frame: item.frame,
                conn: item.conn_ord,
                sender: name_of(item.sender_stream),
                expected_seq: *expected,
                observed_seq: item.send_seq,
            });
        }
        *expected = item.send_seq.saturating_add(1);

        let send_key = (
            item.sender_stream,
            item.receiver,
            item.conn_ord,
            item.send_seq,
        );
        match accepted_sends.get(&send_key) {
            None => violations.push(Violation::UnmatchedTake {
                receiver: name_of(item.receiver),
                take_frame: item.frame,
                conn: item.conn_ord,
                sender: name_of(item.sender_stream),
                send_seq: item.send_seq,
            }),
            Some((send_frame, send_args)) => {
                if *send_args != item.canonical_args {
                    violations.push(Violation::SendTakePayloadMismatch {
                        sender: name_of(item.sender_stream),
                        send_frame: *send_frame,
                        receiver: name_of(item.receiver),
                        take_frame: item.frame,
                        conn: item.conn_ord,
                        send_seq: item.send_seq,
                    });
                }
                causal_edges.push(CausalEdge {
                    from: FramePos {
                        stream: item.sender_stream,
                        frame: *send_frame,
                    },
                    to: FramePos {
                        stream: item.receiver,
                        frame: item.frame,
                    },
                    kind: "conn_send",
                });
            }
        }
    }

    // C7 (a) & (b): Collect register violations and POST_PUBLISH -> PostedRead causal edges.
    let (reg_edges, reg_witnesses) = register_verifier.collect_edges(&stream_names, &stream_states);
    causal_edges.extend(reg_edges);
    for w in reg_witnesses {
        violations.push(Violation::RegisterViolation(w));
    }

    // C6 + C7(c): Build compressed causal graph over interesting stream checkpoints,
    // verify acyclicity via Kahn's topological sort, and compute exact per-stream
    // vector clocks to check happens-before linearizability.
    let mut stream_points: BTreeMap<u32, BTreeSet<u64>> = BTreeMap::new();
    for &stream_id in stream_max_frame.keys() {
        stream_points.entry(stream_id).or_default().insert(0);
    }
    for edge in &causal_edges {
        stream_points
            .entry(edge.from.stream)
            .or_default()
            .insert(edge.from.frame);
        stream_points
            .entry(edge.to.stream)
            .or_default()
            .insert(edge.to.frame);
    }

    let mut nodes: Vec<FramePos> = Vec::new();
    let mut node_idx: BTreeMap<FramePos, usize> = BTreeMap::new();
    let mut stream_to_slot: BTreeMap<u32, usize> = BTreeMap::new();
    for (&s, frames) in &stream_points {
        let slot = stream_to_slot.len();
        stream_to_slot.insert(s, slot);
        for &f in frames {
            let pos = FramePos {
                stream: s,
                frame: f,
            };
            node_idx.insert(pos, nodes.len());
            nodes.push(pos);
        }
    }
    let num_nodes = nodes.len();
    let num_streams = stream_to_slot.len();
    let mut adj: Vec<Vec<(usize, &'static str)>> = vec![Vec::new(); num_nodes];
    let mut indegree: Vec<usize> = vec![0; num_nodes];

    // Intra-stream program order edges.
    for (&s, frames) in &stream_points {
        let mut prev: Option<usize> = None;
        for &f in frames {
            let cur = node_idx[&FramePos {
                stream: s,
                frame: f,
            }];
            if let Some(p) = prev {
                adj[p].push((cur, "program_order"));
                indegree[cur] += 1;
            }
            prev = Some(cur);
        }
    }
    // Cross-stream causal edges.
    for edge in &causal_edges {
        let u = node_idx[&edge.from];
        let v = node_idx[&edge.to];
        adj[u].push((v, edge.kind));
        indegree[v] += 1;
    }

    // Kahn's topological sort.
    let mut queue: VecDeque<usize> = VecDeque::new();
    for (i, &deg) in indegree.iter().enumerate() {
        if deg == 0 {
            queue.push_back(i);
        }
    }
    let mut topo: Vec<usize> = Vec::with_capacity(num_nodes);
    while let Some(u) = queue.pop_front() {
        topo.push(u);
        for &(v, _) in &adj[u] {
            indegree[v] -= 1;
            if indegree[v] == 0 {
                queue.push_back(v);
            }
        }
    }

    if topo.len() < num_nodes {
        let cycle_edges = extract_shortest_cycle(&nodes, &adj, &indegree);
        violations.push(Violation::CausalCycle { edges: cycle_edges });
    } else if num_streams > 0 {
        // Compute exact vector clocks: `vc[u][slot(s)] = max frame in stream s that happens-before u`.
        // Store frame + 1 so 0 means "no frame in stream s happens-before u".
        let mut vc: Vec<Vec<u64>> = vec![vec![0u64; num_streams]; num_nodes];
        for &u in &topo {
            let pos = nodes[u];
            let slot = stream_to_slot[&pos.stream];
            let self_val = pos.frame.saturating_add(1);
            if vc[u][slot] < self_val {
                vc[u][slot] = self_val;
            }
            let u_vc = vc[u].clone();
            for &(v, _) in &adj[u] {
                let dst = &mut vc[v];
                for (d, &src) in dst.iter_mut().zip(u_vc.iter()) {
                    if *d < src {
                        *d = src;
                    }
                }
            }
        }
        // Lookup helper: `a` happens-before `b` iff the greatest checkpoint <= b in b.stream
        // has `vc[slot(a.stream)] >= a.frame + 1` (using strict intra-stream order too).
        let happens_before = |a: FramePos, b: FramePos| -> bool {
            if a == b {
                return false;
            }
            if a.stream == b.stream {
                return a.frame < b.frame;
            }
            let Some(&a_slot) = stream_to_slot.get(&a.stream) else {
                return false;
            };
            let Some(b_frames) = stream_points.get(&b.stream) else {
                return false;
            };
            // Find greatest checkpoint <= b.frame in b.stream.
            let Some(&chk) = b_frames.range(..=b.frame).next_back() else {
                return false;
            };
            let Some(&b_idx) = node_idx.get(&FramePos {
                stream: b.stream,
                frame: chk,
            }) else {
                return false;
            };
            vc[b_idx][a_slot] >= a.frame.saturating_add(1)
        };
        for w in register_verifier.check_linearizability(&stream_names, &happens_before) {
            violations.push(Violation::RegisterViolation(w));
        }
    }

    Ok(VerifyReport {
        sealed,
        opaque,
        pruned,
        blobs: blobs_count,
        violations,
    })
}
