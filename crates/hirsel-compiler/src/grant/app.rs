use super::{Designation, refusal};
use crate::{CheckLibraryCaps, Limit, Refusal, parse_digest, workspace::Reader};
use hirsel_core_ids::ContentHash;
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

pub const WORKER_ARG: &str = "--hirsel-check-app";
pub const MAGIC: &[u8] = b"HIRSELAP";
pub const SOURCES: &[u8] = b"HIRSELAS";
const ARCHIVE_LIMIT: u64 = 512 << 20;
const FILE_LIMIT: usize = 65536;

/// Supplied App files, canonical library content and an optional reviewed root.
pub struct Sources<'a> {
    pub files: Vec<(&'a str, &'a [u8])>,
    pub libraries: Vec<(ContentHash, &'a [u8])>,
    pub review: Option<ContentHash>,
}

impl<'a> Sources<'a> {
    pub fn parse(frame: &'a [u8], raw: u64, packages: u64) -> Result<Self, Refusal> {
        let rejected = |why: &str| Refusal::Rejected(why.into());
        let mut input = Reader(frame);
        let count = input.word()?;
        if count > FILE_LIMIT as u64 {
            return Err(Refusal::Limit(Limit::Input));
        }
        let mut files = Vec::new();
        let mut seen = BTreeSet::new();
        for _ in 0..count {
            let path = std::str::from_utf8(input.component()?)
                .ok()
                .filter(|p| relative(p))
                .ok_or_else(|| rejected("invalid App file path"))?;
            if !seen.insert(path) {
                return Err(rejected("duplicate App file"));
            }
            files.push((path, input.component()?));
        }
        let count = input.word()?;
        if count >= packages {
            return Err(Refusal::Limit(Limit::Input));
        }
        let mut libraries = Vec::new();
        let mut roots = BTreeSet::new();
        for _ in 0..count {
            let root = std::str::from_utf8(input.component()?)
                .ok()
                .and_then(parse_digest)
                .ok_or_else(|| rejected("invalid library digest"))?;
            let content = input.component()?;
            if content.len() as u64 > raw {
                return Err(Refusal::Limit(Limit::Input));
            }
            if !roots.insert(root) {
                return Err(rejected("duplicate library"));
            }
            libraries.push((root, content));
        }
        let review = match input.byte()? {
            0 => None,
            1 => Some(
                std::str::from_utf8(input.component()?)
                    .ok()
                    .and_then(parse_digest)
                    .ok_or_else(|| rejected("invalid reviewed App root"))?,
            ),
            _ => return Err(crate::workspace::invalid()),
        };
        input.finish()?;
        Ok(Self {
            files,
            libraries,
            review,
        })
    }
}

fn relative(path: &str) -> bool {
    path.len() <= 1024
        && !path.contains(['\\', '\0'])
        && path
            .split('/')
            .all(|p| !matches!(p, "" | "." | "..") && p.len() <= 255)
}

pub(super) fn admit_sources(input: &[u8], caps: CheckLibraryCaps) -> Result<(), Refusal> {
    if input.len() as u64 > caps.max_total_content_bytes.min(ARCHIVE_LIMIT) {
        return Err(Refusal::Limit(Limit::Input));
    }
    Sources::parse(
        &input[SOURCES.len()..],
        caps.max_raw_content_bytes,
        caps.max_packages as u64,
    )
    .map(|_| ())
}

pub(super) fn run_sources(
    grant: &Designation,
    input: &[u8],
    cancelled: &AtomicBool,
) -> (u64, Vec<u8>) {
    if let Err(error) = admit_sources(input, grant.bounds) {
        return refusal(error);
    }
    let (tag, bytes) = crate::os_worker::run_framed(grant, WORKER_ARG, input, cancelled);
    if tag == 0 && validate_prepared(&bytes, grant.bounds.max_packages).is_none() {
        return refusal(Refusal::Internal("invalid prepare_app worker reply".into()));
    }
    (tag, bytes)
}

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
    let (tag, bytes) = crate::os_worker::run_framed(grant, WORKER_ARG, archive, cancelled);
    if tag == 0 && validate_reply(&bytes, grant.bounds.max_packages).is_none() {
        return refusal(Refusal::Internal("invalid check_app worker reply".into()));
    }
    (tag, bytes)
}

fn validate_reply(bytes: &[u8], packages: usize) -> Option<()> {
    let mut fields = Reader(bytes);
    checked(&mut fields, packages)?;
    fields.finish().ok()
}

fn validate_prepared(bytes: &[u8], packages: usize) -> Option<()> {
    let mut fields = Reader(bytes);
    checked(&mut fields, packages)?;
    if fields.bytes().ok()?.is_empty() {
        return None;
    }
    fields.finish().ok()
}

fn checked(fields: &mut Reader<'_>, packages: usize) -> Option<()> {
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
    Some(())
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
