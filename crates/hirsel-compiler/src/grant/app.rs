use super::{Designation, refusal, workspace};
use crate::{CheckLibraryCaps, Limit, Refusal, parse_digest, workspace::Reader};
use std::sync::atomic::AtomicBool;

pub const WORKER_ARG: &str = "--hirsel-check-app";
pub const MAGIC: &[u8] = b"HIRSELAP";
const ARCHIVE_LIMIT: u64 = 512 << 20;

pub(super) fn admit(archive: &[u8], caps: CheckLibraryCaps) -> Result<(), Refusal> {
    if archive.len() as u64 > caps.max_total_content_bytes.min(ARCHIVE_LIMIT) {
        return Err(Refusal::Limit(Limit::Input));
    }
    if archive.is_empty() {
        return Err(Refusal::Rejected("empty App archive".into()));
    }
    Ok(())
}

pub(super) fn run(grant: &Designation, archive: &[u8], cancelled: &AtomicBool) -> (u64, Vec<u8>) {
    if let Err(error) = admit(archive, grant.bounds) {
        return refusal(error);
    }
    let (tag, bytes) = workspace::run_worker(grant, WORKER_ARG, archive, cancelled);
    if tag == 0 && validate_reply(&bytes, grant.bounds.max_packages).is_none() {
        return refusal(Refusal::Internal("invalid check_app worker reply".into()));
    }
    (tag, bytes)
}

fn validate_reply(bytes: &[u8], packages: usize) -> Option<()> {
    let mut fields = Reader(bytes);
    parse_digest(fields.text().ok()?)?;
    parse_digest(fields.text().ok()?)?;
    if fields.bytes().ok()?.is_empty() {
        return None;
    }
    let count = fields.count().ok()?;
    if count > packages.min(4096) {
        return None;
    }
    let mut previous = None;
    for _ in 0..count {
        let root = parse_digest(fields.text().ok()?)?;
        if previous.replace(root).is_some_and(|p| p >= root) {
            return None;
        }
    }
    fields.finish().ok()
}

#[test]
fn check_app_bounds_borrowed_input_before_opening_scratch() {
    let mut settings = crate::GrantSettings::read(None, &[], 2 << 30).unwrap();
    settings.check.max_total_content_bytes = 16;
    settings.check.max_raw_content_bytes = 8;
    let service = Designation::new("/no-worker".into(), settings);
    let mut input = [MAGIC, &[0; 16]].concat();
    assert_eq!(service.admit(&input, None), Ok(()));
    assert_eq!(
        service.check_cancellable(&input, &AtomicBool::new(true)),
        (15, vec![])
    );
    input.push(0);
    assert_eq!(service.check(&input), (3, vec![]));
    assert_eq!(
        service.run_admitted(&input, &AtomicBool::new(false)),
        (3, vec![])
    );
    assert_eq!(service.check(MAGIC).0, 1);
    assert!(service.bound.lock().unwrap().is_none());
}

#[test]
fn check_app_never_forwards_a_partial_or_duplicate_inventory() {
    let mut out = super::Reply {
        bytes: Vec::new(),
        limit: 512,
    };
    out.text(&"a".repeat(64)).unwrap();
    out.text(&"b".repeat(64)).unwrap();
    out.count(1).unwrap();
    out.write(&[1]).unwrap();
    out.strings(["0".repeat(64), "1".repeat(64)].into_iter())
        .unwrap();
    assert!(validate_reply(&out.bytes, 2).is_some());
    for end in 0..out.bytes.len() {
        assert!(validate_reply(&out.bytes[..end], 2).is_none());
    }
    assert!(validate_reply(&out.bytes, 1).is_none());
    out.bytes.push(0);
    assert!(validate_reply(&out.bytes, 2).is_none());
    out.bytes.pop();
    let last = out.bytes.len() - 64;
    out.bytes[last..].fill(b'0');
    assert!(validate_reply(&out.bytes, 2).is_none());
}
