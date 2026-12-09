//! Non-consuming bounded tail reads over telemetry sink rings, including per-Execution
//! unit-slot isolation for packed hosts.
use super::{HEAD, HEADER, MAX_BODY, PROCESS_REGION, Region, Sink, TAIL};
use std::collections::HashMap;
use std::sync::atomic::{Ordering, fence};
use std::sync::{Mutex, OnceLock};

/// Maximum raw ring record bytes returned by one bounded tail poll.
pub const MAX_TAIL_BYTES: usize = 65_536;
/// Maximum opaque cursor bytes accepted or returned by one bounded tail poll.
pub const MAX_TAIL_CURSOR_BYTES: usize = 4_096;
/// Maximum per-sink cursor entries encoded in one opaque cursor.
const MAX_CURSOR_ENTRIES: usize = 256;
/// Longest single record in 8-byte ring words: header + span prefix + max body.
const LONGEST_WORDS: u64 = HEADER + (MAX_BODY as u64 + 16).div_ceil(8);

/// Result of one non-consuming bounded read from a single [`Sink`] ring.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Peek {
    /// Bytes copied into `out` (whole little-endian ring records, oldest first).
    pub bytes: usize,
    /// Monotonic word cursor for the next poll.
    pub next: u64,
    /// Whether records were skipped because the writer overwrote past the cursor
    /// (or wrote a malformed record length).
    pub gap: bool,
}

/// Result of one non-consuming bounded tail poll across a region or packed Execution.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TailSlice {
    pub cursor: Vec<u8>,
    pub gap: bool,
    pub records: Vec<u8>,
}

impl Sink<'_> {
    /// Current monotonic head word of this sink's ring.
    pub fn head(&self) -> u64 {
        self.control[HEAD].load(Ordering::Acquire)
    }

    /// Copy whole records into `out` without advancing `TAIL`, strictly within
    /// `[start_head, end_head)` (or `[start_head, live_head)` when `end_head` is `None`).
    ///
    /// Never writes to shared memory and therefore never competes with the Telemetry Unit's
    /// consuming drain. Uses a safety margin of [`LONGEST_WORDS`] against the live `HEAD`
    /// so a concurrent writer cannot overwrite a word while it is being copied.
    pub fn peek_into(
        &self,
        cursor: Option<u64>,
        start_head: u64,
        end_head: Option<u64>,
        out: &mut [u8],
    ) -> Peek {
        let cap = self.ring.len() as u64;
        let safe_window = cap.saturating_sub(LONGEST_WORDS);
        let live_head = self.control[HEAD].load(Ordering::Acquire);
        let effective_head = end_head.map_or(live_head, |end| end.min(live_head));
        if effective_head <= start_head {
            return Peek {
                bytes: 0,
                next: start_head,
                gap: false,
            };
        }

        let resync = |live: u64, eff: u64| -> u64 {
            let tail = self.control[TAIL].load(Ordering::Acquire);
            if tail >= start_head && tail <= eff && live.wrapping_sub(tail) <= safe_window {
                tail
            } else {
                eff
            }
        };

        let (mut at, mut gap) = match cursor.filter(|&c| c >= start_head) {
            Some(c) if c >= effective_head => {
                return Peek {
                    bytes: 0,
                    next: effective_head,
                    gap: false,
                };
            }
            Some(c) if live_head.wrapping_sub(c) <= safe_window => (c, false),
            Some(_) => (resync(live_head, effective_head), true),
            None if live_head.wrapping_sub(start_head) <= safe_window => (start_head, false),
            None => (resync(live_head, effective_head), true),
        };

        let mut wrote = 0;
        while at < effective_head {
            let header = self.word(at);
            let len = u64::from((header >> 16) as u16);
            let words = HEADER + len.div_ceil(8);
            if words > LONGEST_WORDS || words > effective_head - at {
                return Peek {
                    bytes: wrote,
                    next: effective_head,
                    gap: true,
                };
            }
            let byte_len = words as usize * 8;
            let Some(into) = out.get_mut(wrote..wrote + byte_len) else {
                break;
            };
            for (i, chunk) in into.chunks_exact_mut(8).enumerate() {
                chunk.copy_from_slice(&self.word(at + i as u64).to_le_bytes());
            }
            fence(Ordering::Acquire);
            let after_head = self.control[HEAD].load(Ordering::Acquire);
            if after_head.wrapping_sub(at) > safe_window {
                // Writer wrapped close enough to `at` that the copied bytes may be torn.
                return Peek {
                    bytes: wrote,
                    next: end_head.map_or(after_head, |end| end.min(after_head)),
                    gap: true,
                };
            }
            wrote += byte_len;
            at += words;
        }
        Peek {
            bytes: wrote,
            next: at,
            gap,
        }
    }
}

/// Encode an opaque tail cursor: `source (u64) || count (u32) || (id: u32, offset: u64)*`.
pub fn encode_cursor(source: u64, offsets: &[(u32, u64)]) -> Vec<u8> {
    let count = offsets.len().min(MAX_CURSOR_ENTRIES);
    let mut out = Vec::with_capacity(12 + count * 12);
    out.extend_from_slice(&source.to_le_bytes());
    out.extend_from_slice(&(count as u32).to_le_bytes());
    for &(id, offset) in &offsets[..count] {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
    }
    out
}

/// Decode an opaque tail cursor when well-formed and matching `expected_source`.
pub fn decode_cursor(raw: &[u8], expected_source: u64) -> HashMap<u32, u64> {
    let mut map = HashMap::new();
    if raw.len() < 12 || raw.len() > MAX_TAIL_CURSOR_BYTES {
        return map;
    }
    let source = u64::from_le_bytes(raw[0..8].try_into().unwrap_or([0; 8]));
    if source != expected_source {
        return map;
    }
    let count = u32::from_le_bytes(raw[8..12].try_into().unwrap_or([0; 4])) as usize;
    if count > MAX_CURSOR_ENTRIES || raw.len() != 12 + count * 12 {
        return map;
    }
    for i in 0..count {
        let base = 12 + i * 12;
        let id = u32::from_le_bytes(raw[base..base + 4].try_into().unwrap_or([0; 4]));
        let offset = u64::from_le_bytes(raw[base + 4..base + 12].try_into().unwrap_or([0; 8]));
        map.insert(id, offset);
    }
    map
}

impl Region<'_> {
    /// Non-consumingly read bounded records from all sinks of a dedicated-process region.
    pub fn peek_all(&self, source: u64, cursor: &[u8], max_bytes: usize) -> TailSlice {
        let limit = max_bytes.min(MAX_TAIL_BYTES);
        let saved = decode_cursor(cursor, source);
        let mut records = vec![0u8; limit];
        let mut wrote = 0;
        let mut gap = false;
        let mut next_offsets = Vec::new();
        for at in 0..self.sinks() {
            let Some(sink) = self.sink(at) else {
                continue;
            };
            let id = at as u32;
            let prior = saved.get(&id).copied();
            if prior.is_none() && sink.head() == 0 {
                continue;
            }
            let peek = sink.peek_into(prior, 0, None, &mut records[wrote..]);
            wrote += peek.bytes;
            gap |= peek.gap;
            if peek.next > 0 || prior.is_some() {
                next_offsets.push((id, peek.next));
            }
        }
        records.truncate(wrote);
        TailSlice {
            cursor: encode_cursor(source, &next_offsets),
            gap,
            records,
        }
    }
}

/// One unit-slot occupancy interval belonging to a single packed Execution.
#[derive(Clone, Copy)]
struct SlotSpan {
    id: u32,
    slot: u32,
    start_head: u64,
    end_head: Option<u64>,
}

struct ExecutionSinks {
    next_id: u32,
    spans: Vec<SlotSpan>,
}

static EXECUTIONS: OnceLock<Mutex<HashMap<usize, ExecutionSinks>>> = OnceLock::new();

fn executions() -> &'static Mutex<HashMap<usize, ExecutionSinks>> {
    EXECUTIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Record that `execution` claimed unit directory `slot` at the sink's current head word.
/// Zero-cost when no telemetry region is attached.
pub(crate) fn on_unit_join(execution: usize, slot: u32) {
    let Some(region) = super::region() else {
        return;
    };
    let start_head = region.unit(slot).map_or(0, |s| s.head());
    let mut table = executions()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let entry = table.entry(execution).or_insert_with(|| ExecutionSinks {
        next_id: 1,
        spans: Vec::new(),
    });
    let id = entry.next_id;
    entry.next_id = entry.next_id.wrapping_add(1).max(1);
    if entry.spans.len() >= MAX_CURSOR_ENTRIES {
        // Drop the oldest retired span if a long-lived execution cycles many sub-units.
        if let Some(pos) = entry.spans.iter().position(|s| s.end_head.is_some()) {
            entry.spans.remove(pos);
        }
    }
    entry.spans.push(SlotSpan {
        id,
        slot,
        start_head,
        end_head: None,
    });
}

/// Record that `execution` retired unit directory `slot` at the sink's current head word.
pub(crate) fn on_unit_leave(execution: usize, slot: u32) {
    let Some(region) = super::region() else {
        return;
    };
    let end_head = region.unit(slot).map_or(0, |s| s.head());
    let mut table = executions()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(entry) = table.get_mut(&execution)
        && let Some(span) = entry
            .spans
            .iter_mut()
            .rev()
            .find(|s| s.slot == slot && s.end_head.is_none())
    {
        span.end_head = Some(end_head);
    }
}

/// Forget all slot intervals tracked for `execution` once its last unit has retired.
pub(crate) fn forget_execution(execution: usize) {
    if PROCESS_REGION.get().is_none() {
        return;
    }
    let mut table = executions()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    table.remove(&execution);
}

/// Non-consumingly read bounded records emitted by `execution` alone from the process's
/// shared telemetry region. Returns `None` when the process has no telemetry region.
pub fn peek_execution(
    execution: usize,
    source: u64,
    cursor: &[u8],
    max_bytes: usize,
) -> Option<TailSlice> {
    let region = super::region()?;
    let spans: Vec<SlotSpan> = {
        let table = executions()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        table
            .get(&execution)
            .map(|entry| entry.spans.clone())
            .unwrap_or_default()
    };
    Some(peek_spans(region, &spans, source, cursor, max_bytes))
}

fn peek_spans(
    region: Region<'_>,
    spans: &[SlotSpan],
    source: u64,
    cursor: &[u8],
    max_bytes: usize,
) -> TailSlice {
    let limit = max_bytes.min(MAX_TAIL_BYTES);
    let saved = decode_cursor(cursor, source);
    let mut records = vec![0u8; limit];
    let mut wrote = 0;
    let mut gap = false;
    let mut next_offsets = Vec::with_capacity(spans.len());
    for span in spans {
        let Some(sink) = region.unit(span.slot) else {
            continue;
        };
        let prior = saved.get(&span.id).copied();
        let peek = sink.peek_into(prior, span.start_head, span.end_head, &mut records[wrote..]);
        wrote += peek.bytes;
        gap |= peek.gap;
        next_offsets.push((span.id, peek.next));
    }
    records.truncate(wrote);
    TailSlice {
        cursor: encode_cursor(source, &next_offsets),
        gap,
        records,
    }
}

#[cfg(test)]
pub(super) fn peek_spans_for_test(
    region: Region<'_>,
    spans: &[(u32, u32, u64, Option<u64>)],
    source: u64,
    cursor: &[u8],
    max_bytes: usize,
) -> TailSlice {
    let spans: Vec<SlotSpan> = spans
        .iter()
        .map(|&(id, slot, start_head, end_head)| SlotSpan {
            id,
            slot,
            start_head,
            end_head,
        })
        .collect();
    peek_spans(region, &spans, source, cursor, max_bytes)
}
