//! Workspace requests share the private check row. Its library form starts
//! with a little-endian digest length, which cannot equal this prefix.
use super::Designation;
use crate::{CheckLibraryCaps, Limit, Refusal};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

pub const WORKER_ARG: &str = "--hirsel-workspace";
pub(super) const MAGIC: &[u8] = b"HIRSELWS";

pub(super) fn admit(frame: &[u8], len: usize, caps: CheckLibraryCaps) -> Result<(), Refusal> {
    let ceiling = match frame {
        [0, 0 | 1, ..] => caps.max_total_content_bytes,
        [1, ..] => caps
            .output_bytes
            .saturating_add(caps.max_total_content_bytes),
        [2 | 3, ..] => caps.output_bytes.saturating_add(caps.max_raw_content_bytes),
        _ => return Err(crate::workspace::invalid()),
    };
    if len as u64 > ceiling {
        return Err(Refusal::Limit(Limit::Input));
    }
    Ok(())
}

pub(super) fn run(
    grant: &Designation,
    frame: &[u8],
    input: &[u8],
    cancelled: &AtomicBool,
) -> (u64, Vec<u8>) {
    if let Err(error) = admit(frame, input.len(), grant.bounds) {
        return super::refusal(error);
    }
    if cancelled.load(Ordering::Acquire) {
        return (15, Vec::new());
    }
    match frame[0] {
        2 => crate::workspace::query(input, grant.bounds, cancelled),
        3 => crate::workspace::complete(input, grant.bounds, cancelled, || {
            run_worker(grant, WORKER_ARG, input, cancelled)
        }),
        _ => run_worker(grant, WORKER_ARG, input, cancelled),
    }
}

pub(super) fn run_worker(
    grant: &Designation,
    arg: &str,
    input: &[u8],
    cancelled: &AtomicBool,
) -> (u64, Vec<u8>) {
    if cancelled.load(Ordering::Acquire) {
        return (15, Vec::new());
    }
    let reply = build(grant, arg, input, cancelled);
    if cancelled.load(Ordering::Acquire) {
        return (15, Vec::new());
    }
    reply.unwrap_or_else(super::refusal)
}

fn build(
    grant: &Designation,
    arg: &str,
    input: &[u8],
    cancelled: &AtomicBool,
) -> Result<(u64, Vec<u8>), Refusal> {
    let service = grant.service().map_err(crate::unavailable)?;
    let caps = grant.bounds;
    let reply = crate::worker::run(
        &service.service,
        arg,
        crate::Caps {
            // The status byte is framing, outside the payload limit.
            output_bytes: caps.output_bytes.saturating_add(1),
            ..service.service.caps
        },
        caps.diagnostics_bytes,
        cancelled,
        false,
        |out| {
            for word in [
                caps.max_raw_content_bytes,
                caps.max_total_content_bytes,
                caps.max_packages as u64,
                caps.output_bytes,
            ] {
                out.write_all(&word.to_le_bytes())?;
            }
            out.write_all(input)
        },
    )?;
    if !reply.status.success() {
        return Err(Refusal::Internal(format!("{arg} worker: {}", reply.status)));
    }
    decode(reply.bytes)
}

fn decode(mut bytes: Vec<u8>) -> Result<(u64, Vec<u8>), Refusal> {
    let tag = match bytes.as_slice() {
        [0, _, ..] => 0,
        [tag @ (1 | 2 | 9 | 10), message @ ..] if std::str::from_utf8(message).is_ok() => *tag,
        [tag @ (3..=8 | 15 | 16)] => *tag,
        _ => return Err(Refusal::Internal("invalid compiler worker reply".into())),
    };
    bytes.remove(0);
    Ok((u64::from(tag), bytes))
}

#[cfg(test)]
mod tests;
