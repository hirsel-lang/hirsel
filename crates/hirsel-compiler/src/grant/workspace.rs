//! Workspace requests share the private check row. Its library form starts
//! with a little-endian digest length, which cannot equal this prefix.
use super::Designation;
use crate::{CheckLibraryCaps, Limit, Refusal};
use std::sync::atomic::AtomicBool;

pub const WORKER_ARG: &str = "--hirsel-workspace";
pub(super) const MAGIC: &[u8] = b"HIRSELWS";

pub(super) fn admit(frame: &[u8], len: usize, caps: CheckLibraryCaps) -> Result<(), Refusal> {
    let ceiling = match frame {
        [2, ..] => caps.output_bytes.saturating_add(caps.max_raw_content_bytes),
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
    crate::workspace::query(input, grant.bounds, cancelled)
}

#[cfg(test)]
mod tests;
