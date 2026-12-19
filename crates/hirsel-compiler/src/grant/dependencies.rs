use super::{Designation, refusal};
use crate::{CheckLibraryCaps, Limit, Refusal, os_worker, workspace::Reader};
use std::sync::atomic::AtomicBool;

pub const WORKER_ARG: &str = "--hirsel-plan-dependencies";
pub const MAGIC: &[u8] = b"HIRSELDP";

pub(super) fn admit(frame: &[u8], caps: CheckLibraryCaps) -> Result<(), Refusal> {
    if frame.len() as u64 > caps.max_total_content_bytes {
        return Err(Refusal::Limit(Limit::Input));
    }
    if !matches!(frame, [0..=2, _, ..]) {
        return Err(Refusal::Rejected("invalid dependency request".into()));
    }
    Ok(())
}

pub(super) fn run(grant: &Designation, frame: &[u8], cancelled: &AtomicBool) -> (u64, Vec<u8>) {
    if let Err(error) = admit(frame, grant.bounds) {
        return refusal(error);
    }
    let (tag, bytes) = os_worker::run_framed(grant, WORKER_ARG, frame, cancelled);
    if tag == 0 && validate(Reader(&bytes), frame[0]).is_err() {
        return refusal(Refusal::Internal("invalid dependency plan reply".into()));
    }
    (tag, bytes)
}

fn validate(mut fields: Reader<'_>, mode: u8) -> Result<(), Refusal> {
    let strings = |fields: &mut Reader<'_>| {
        for _ in 0..fields.count()? {
            fields.text()?;
        }
        Ok::<_, Refusal>(())
    };
    if mode != 0 {
        fields.text()?;
        fields.bytes()?;
        for _ in 0..fields.count()? {
            crate::parse_digest(fields.text()?).ok_or_else(crate::workspace::invalid)?;
        }
        return fields.finish();
    }
    match fields.byte()? {
        0 => {
            for _ in 0..fields.count()? {
                fields.text()?;
                fields.bytes()?;
            }
            for _ in 0..fields.count()? {
                fields.text()?;
                fields.bytes()?;
                for _ in 0..fields.count()? {
                    for _ in 0..5 {
                        fields.text()?;
                    }
                }
                for _ in 0..fields.count()? {
                    fields.text()?;
                    fields.text()?;
                    strings(&mut fields)?;
                    strings(&mut fields)?;
                }
                if fields.byte()? > 1 {
                    return Err(crate::workspace::invalid());
                }
                fields.text()?;
            }
        }
        1 => {
            fields.text()?;
            fields.text()?;
            strings(&mut fields)?;
            fields.text()?;
        }
        _ => return Err(crate::workspace::invalid()),
    }
    fields.finish()
}
