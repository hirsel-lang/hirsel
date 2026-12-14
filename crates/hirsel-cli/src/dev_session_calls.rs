use super::super::calls::{CallRecord, SharedCallRing};
use super::super::history::{CallJoin, DevHistory, EntryIdentity};
use crate::call::decode;
use hirsel_core_ids::hex;
use hirsel_sdk::{Describe, EntryKind, Schema, entry_path};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

struct SlotMeta<H: Capture> {
    identity: H::Entry,
    entry_path: String,
    entry_kind: String,
    args_schema: Option<Schema>,
    result_schema: Option<Schema>,
}

struct PendingCall<H: Capture> {
    slot: u32,
    args_hex: String,
    trace_hex: Option<String>,
    started: Instant,
    join: H::Join,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ReplyKey {
    Stream(u64, u64, u64),
    Local(u64),
    Queue(u64),
}

impl ReplyKey {
    fn stream(item: &Value) -> Option<Self> {
        Some(Self::Stream(
            item["stream"]["t"].as_u64()?,
            item["stream"]["n"].as_u64()?,
            item["p"].as_u64()?,
        ))
    }
}

#[derive(Default)]
pub(super) struct CallTracker<H: Capture> {
    ring: Option<SharedCallRing>,
    caller: (u8, String),
    slots: BTreeMap<u32, SlotMeta<H>>,
    capture: H,
    last_version: Option<u64>,
    next_send: u64,
    pending: BTreeMap<ReplyKey, (u64, PendingCall<H>)>,
    pieces: BTreeMap<u64, (ReplyKey, u64)>,
    pending_subs: BTreeMap<u32, PendingCall<H>>,
}

const ORDERED: u8 = 0;
const LOCAL: u8 = 1;
const SUBSCRIPTION: u8 = 3;

fn entry_kind_label(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Query => "Query",
        EntryKind::Transact => "Transact",
        EntryKind::Granted => "Granted",
        EntryKind::Compute => "Compute",
        EntryKind::Room => "Room",
        EntryKind::Event => "Event",
    }
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn decode_hex_with_schema(schema: Option<&Schema>, raw_hex: &str) -> Option<Value> {
    let schema = schema?;
    let bytes = hex::decode(raw_hex)?;
    decode(schema, &bytes).ok()
}

fn trace_hex_from_option(val: &Value) -> Option<String> {
    if val["tag"].as_str() != Some("Some") {
        return None;
    }
    let obj = val["value"].as_object()?;
    let mut bytes = Vec::with_capacity(25);
    for i in 0..25 {
        let key = format!("item{i}");
        let b = obj.get(&key)?.as_u64()? as u8;
        bytes.push(b);
    }
    Some(hex::encode(&bytes))
}

pub(super) trait Capture: Default {
    type Join: Default;
    type Entry: Clone;
    const ENABLED: bool;
    fn link(&mut self, join: Option<(u64, u64)>);
    fn identity(&self, bytes: Vec<u8>) -> Self::Entry;
    fn advance(
        &mut self,
        entry: impl FnOnce() -> Option<Self::Entry>,
        kind: Option<u8>,
        position: Option<u64>,
    ) -> Self::Join;
    fn correlate(&self, seq: u64, join: Self::Join);
}

impl Capture for () {
    type Join = ();
    type Entry = ();
    const ENABLED: bool = false;
    fn link(&mut self, _: Option<(u64, u64)>) {}
    fn identity(&self, _: Vec<u8>) {}
    fn advance(&mut self, _: impl FnOnce() -> Option<()>, _: Option<u8>, _: Option<u64>) {}
    fn correlate(&self, _: u64, _: ()) {}
}

#[derive(Default)]
pub(super) struct Tracking {
    pub(super) history: Option<Arc<DevHistory>>,
    link: Option<(u64, u64, u64)>,
    ordinal: u64,
}

impl Tracking {
    pub(super) fn new(history: Arc<DevHistory>) -> Self {
        Self {
            history: Some(history),
            ..Self::default()
        }
    }
}

impl Capture for Tracking {
    type Join = Option<CallJoin>;
    type Entry = Option<Arc<EntryIdentity>>;
    const ENABLED: bool = true;

    fn link(&mut self, join: Option<(u64, u64)>) {
        self.ordinal = 0;
        self.link = join.and_then(|(open, connection)| {
            let history = self.history.as_ref()?;
            history
                .claim(open, connection)
                .then_some((history.session(), open, connection))
        });
    }

    fn identity(&self, bytes: Vec<u8>) -> Self::Entry {
        self.history.as_ref()?.identity(bytes)
    }

    fn advance(
        &mut self,
        entry: impl FnOnce() -> Option<Self::Entry>,
        kind: Option<u8>,
        position: Option<u64>,
    ) -> Self::Join {
        let Some(ordinal) = self.ordinal.checked_add(1) else {
            self.link = None;
            return None;
        };
        self.ordinal = ordinal;
        let (session, open, connection) = self.link?;
        Some(CallJoin {
            session,
            open,
            connection,
            ordinal,
            kind,
            position,
            entry: entry()??,
        })
    }

    fn correlate(&self, seq: u64, join: Self::Join) {
        if let (Some(history), Some(join)) = (&self.history, join) {
            history.correlate(seq, join);
        }
    }
}

impl<H: Capture> CallTracker<H> {
    pub(super) fn new(ring: Option<SharedCallRing>, capture: H) -> Self {
        Self {
            capture,
            ring,
            ..Self::default()
        }
    }

    pub(super) fn link(&mut self, join: Option<(u64, u64)>) {
        self.capture.link(join);
    }

    fn advance(&mut self, slot: Option<u32>, kind: Option<u8>, position: Option<u64>) -> H::Join {
        self.capture.advance(
            || Some(self.slots.get(&slot?)?.identity.clone()),
            kind,
            position,
        )
    }

    pub(super) fn resubscribed(&mut self, sub: u32) {
        let slot = self.pending_subs.get(&sub).map(|call| call.slot);
        let join = self.advance(slot, Some(SUBSCRIPTION), Some(sub.into()));
        if let Some(call) = self.pending_subs.get_mut(&sub) {
            call.join = join;
        }
    }

    pub(super) fn on_hello(&mut self, frame: &Value, describe: Option<&Describe>) {
        if self.ring.is_none() {
            return;
        }
        self.slots.clear();
        let Some(wants) = frame["values"][0].as_array() else {
            return;
        };
        for (idx, want) in wants.iter().enumerate() {
            let Some(identity_hex) = want["identity"].as_str() else {
                continue;
            };
            let Some(id_bytes) = hex::decode(identity_hex) else {
                continue;
            };
            let matched = describe.and_then(|desc| {
                desc.exported
                    .iter()
                    .find(|entry| entry.identity == id_bytes)
            });
            let meta = if let Some(entry) = matched {
                let path = entry_path(&entry.identity)
                    .map(|p| p.to_owned())
                    .unwrap_or_else(|_| format!("slot:{idx}"));
                SlotMeta {
                    identity: self.capture.identity(id_bytes),
                    entry_path: path,
                    entry_kind: entry_kind_label(entry.kind()).to_owned(),
                    args_schema: Some(entry.args().clone()),
                    result_schema: Some(entry.binding().result().clone()),
                }
            } else {
                let path = entry_path(&id_bytes)
                    .map(|p| p.to_owned())
                    .unwrap_or_else(|_| format!("slot:{idx}"));
                SlotMeta {
                    identity: self.capture.identity(id_bytes),
                    entry_path: path,
                    entry_kind: "Unknown".into(),
                    args_schema: None,
                    result_schema: None,
                }
            };
            self.slots.insert(idx as u32, meta);
        }
    }

    pub(super) fn on_welcome(&mut self, frame: &Value) {
        if self.ring.is_none() {
            return;
        }
        let caller = &frame["values"][0];
        let issuer = caller["issuer"].as_u64().unwrap_or(0) as u8;
        let subject = caller["subject"].as_str().unwrap_or("").to_owned();
        self.caller = (issuer, subject);
    }

    pub(super) fn on_client_call_frame(&mut self, frame: &Value) {
        if self.ring.is_none() {
            return;
        }
        let values = &frame["values"];
        if frame["tag"] == "CallPiece" {
            if let (Some(send), Some(offset), Some(piece)) =
                (values[0].as_u64(), values[1].as_u64(), values[2].as_str())
                && let Some(&(key, length)) = self.pieces.get(&send)
                && let Some((_, call)) = self.pending.get_mut(&key)
                && offset == (call.args_hex.len() / 2) as u64
                && let Some(end) = offset.checked_add((piece.len() / 2) as u64)
                && end <= length
            {
                call.args_hex.push_str(piece);
                if end == length {
                    self.pieces.remove(&send);
                }
            }
            return;
        }
        if frame["tag"] != "Call" {
            return;
        }
        for start in values[0].as_array().into_iter().flatten() {
            let send = self.next_send;
            self.next_send = self.next_send.saturating_add(1);
            let item = &start["values"][1];
            let slot = item["slot"].as_u64().and_then(|v| u32::try_from(v).ok());
            let key = match start["tag"].as_str() {
                Some("StreamStart") => ReplyKey::stream(item),
                Some("LocalStart") => item["id"].as_u64().map(ReplyKey::Local),
                Some("NumberedStart" | "OnceStart") => Some(ReplyKey::Queue(send)),
                _ => None,
            };
            let join = if H::ENABLED {
                match key {
                    Some(ReplyKey::Stream(_, _, p)) => self.advance(slot, Some(ORDERED), Some(p)),
                    Some(ReplyKey::Local(id)) => self.advance(slot, Some(LOCAL), Some(id)),
                    _ => self.advance(slot, None, None),
                }
            } else {
                H::Join::default()
            };
            let (Some(key), Some(slot), Some(arg), Some(length)) =
                (key, slot, item["arg"].as_str(), start["values"][0].as_u64())
            else {
                continue;
            };
            if let Some((old, _)) = self.pending.insert(
                key,
                (
                    send,
                    PendingCall {
                        slot,
                        args_hex: arg.to_owned(),
                        trace_hex: trace_hex_from_option(&item["trace"]),
                        started: Instant::now(),
                        join,
                    },
                ),
            ) {
                self.pieces.remove(&old);
            }
            if ((arg.len() / 2) as u64) < length {
                self.pieces.insert(send, (key, length));
            }
        }
    }

    pub(super) fn on_revoked(&mut self, value: &Value) {
        if let Some(send) = value.as_u64() {
            self.pending.remove(&ReplyKey::Queue(send));
            self.pieces.remove(&send);
        }
    }

    pub(super) fn on_subscribe(&mut self, sub: u32, frame: &Value, sent: bool) {
        if self.ring.is_none() {
            return;
        }
        let values = &frame["values"];
        let slot = values[1].as_u64().and_then(|v| u32::try_from(v).ok());
        let join = if H::ENABLED && sent {
            self.advance(slot, Some(SUBSCRIPTION), Some(sub.into()))
        } else {
            H::Join::default()
        };
        let Some(slot) = slot else {
            return;
        };
        let args_hex = values[2].as_str().unwrap_or("").to_owned();
        let trace_hex = trace_hex_from_option(&values[5]);
        self.pending_subs.insert(
            sub,
            PendingCall {
                slot,
                args_hex,
                trace_hex,
                started: Instant::now(),
                join,
            },
        );
    }

    pub(super) fn on_batch_or_reset(&mut self, frame: &Value) {
        let Some(ring) = self.ring.as_ref().cloned() else {
            return;
        };
        let values = &frame["values"];
        let version = values[0].as_u64();
        let is_batch = frame["tag"] == "Batch";
        if is_batch {
            for group in values[3].as_array().into_iter().flatten() {
                if group["tag"] == "Complete"
                    && let Some(sub) = group["values"][0]
                        .as_u64()
                        .and_then(|v| u32::try_from(v).ok())
                    && let Some(pending) = self.pending_subs.remove(&sub)
                {
                    let val_hex = group["values"][1].as_str().map(str::to_owned);
                    self.emit_record(&ring, pending, version, "Returned".into(), val_hex, None);
                }
            }
        }
        let done_idx = if is_batch { 4 } else { 3 };
        for (i, rows) in values
            .as_array()
            .into_iter()
            .flatten()
            .skip(done_idx)
            .enumerate()
        {
            for row in rows.as_array().into_iter().flatten() {
                let key = match i {
                    0 => ReplyKey::stream(row),
                    1 => row["id"].as_u64().map(ReplyKey::Local),
                    _ => row["send_id"].as_u64().map(ReplyKey::Queue),
                };
                if let Some((send, pending)) = key.and_then(|k| self.pending.remove(&k)) {
                    self.pieces.remove(&send);
                    let outcome = if i == 2 {
                        if !matches!(
                            row["result"]["tag"].as_str(),
                            Some("Decided" | "OnceDecided")
                        ) {
                            continue;
                        }
                        &row["result"]["value"]
                    } else {
                        &row["outcome"]
                    };
                    let (tag, hex_val, json_fallback) = outcome_parts(outcome);
                    self.emit_record(&ring, pending, version, tag, hex_val, json_fallback);
                }
            }
        }
        if let Some(v) = version {
            self.last_version = Some(v);
        }
    }

    pub(super) fn on_ended(&mut self, sub: u32, outcome: &Value) {
        let Some(ring) = self.ring.as_ref().cloned() else {
            return;
        };
        if let Some(pending) = self.pending_subs.remove(&sub) {
            let (tag, hex_val, json_fallback) = outcome_parts(outcome);
            self.emit_record(
                &ring,
                pending,
                self.last_version,
                tag,
                hex_val,
                json_fallback,
            );
        }
    }

    fn emit_record(
        &self,
        ring: &SharedCallRing,
        pending: PendingCall<H>,
        post_version: Option<u64>,
        outcome_tag: String,
        outcome_hex: Option<String>,
        outcome_fallback: Option<Value>,
    ) {
        let (entry_path, entry_kind, args_json, outcome_json) = match self.slots.get(&pending.slot)
        {
            Some(meta) => {
                let args_json =
                    decode_hex_with_schema(meta.args_schema.as_ref(), &pending.args_hex);
                let out_json = outcome_hex
                    .as_deref()
                    .and_then(|h| decode_hex_with_schema(meta.result_schema.as_ref(), h))
                    .or(outcome_fallback);
                (
                    meta.entry_path.clone(),
                    meta.entry_kind.clone(),
                    args_json,
                    out_json,
                )
            }
            None => (
                format!("slot:{}", pending.slot),
                "Unknown".into(),
                None,
                outcome_fallback,
            ),
        };

        let record = CallRecord {
            seq: 0,
            entry_path,
            entry_kind,
            args_hex: pending.args_hex,
            args_json,
            pre_call_version: None,
            post_call_version: post_version,
            caller_issuer: self.caller.0,
            caller_subject_hex: self.caller.1.clone(),
            outcome_tag,
            outcome_hex,
            outcome_json,
            duration_ns: pending.started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
            recorded_at_ms: now_unix_ms(),
            trace_hex: pending.trace_hex,
        };
        let mut ring = ring.lock().unwrap();
        let seq = ring.record(record);
        self.capture.correlate(seq, pending.join);
    }
}

fn outcome_parts(outcome: &Value) -> (String, Option<String>, Option<Value>) {
    let tag = outcome["tag"].as_str().unwrap_or("Unknown").to_owned();
    if tag == "Returned" {
        let raw_hex = outcome["value"].as_str().map(str::to_owned);
        (tag, raw_hex, None)
    } else if !outcome["value"].is_null() {
        (tag, None, Some(outcome["value"].clone()))
    } else {
        (tag, None, None)
    }
}
