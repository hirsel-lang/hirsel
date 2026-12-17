//! Installed evidence for the receiver. The grant chooses the installation.
//! No request field can name a directory, a file, or replacement content.
use super::{Designation, Input, refusal};
use crate::{Limit, Refusal};
use hirsel_config_schema::install_layout::{
    prepared_directory,
    registration::{RegistrationFile, read_prepared},
    registration_roots,
};
use hirsel_core_ids::{
    ContentHash,
    prepared::{HeaderError, header},
};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) const MAGIC: &[u8] = b"HIRSELPI";

pub(super) struct Request<'a> {
    compiler: ContentHash,
    target: &'a str,
    expected: ContentHash,
    used: u64,
    limit: u64,
}

pub(super) fn parse(frame: &[u8]) -> Result<Request<'_>, Refusal> {
    let invalid = || Refusal::Rejected("invalid prepared index request".into());
    let mut input = Input(frame);
    let compiler = input.digest().ok_or_else(invalid)?;
    let target = input
        .text()
        .filter(|s| s.len() <= u16::MAX as usize)
        .ok_or_else(invalid)?;
    let expected = input.digest().ok_or_else(invalid)?;
    let used = input.word().ok_or_else(invalid)?;
    let limit = input.word().ok_or_else(invalid)?;
    if !input.0.is_empty() {
        return Err(invalid());
    }
    Ok(Request {
        compiler,
        target,
        expected,
        used,
        limit,
    })
}

enum Error {
    Digest,
    Layout,
    Version,
    DecodeBytes(u64, u64),
    Io(io::Error),
    Provider(Refusal),
    Cancelled,
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn resolve(
    grant: &Designation,
    request: Request<'_>,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, Error> {
    if !grant.worker.is_absolute() {
        return Err(io::Error::other("compiler worker requires an absolute path").into());
    }
    let executable = crate::host::canonicalize(&grant.worker)?;
    let directory = executable
        .parent()
        .ok_or_else(|| io::Error::other("compiler has no installation directory"))?;
    let Request {
        compiler,
        target,
        expected,
        used,
        limit,
    } = request;
    for root in registration_roots(directory) {
        let Some(file) = RegistrationFile::read(root)? else {
            continue;
        };
        let selection = file
            .prepared
            .get(target)
            .into_iter()
            .flatten()
            .find(|row| row.record == expected)
            .ok_or(Error::Digest)?;
        let path = prepared_directory(root).join(expected.to_string());
        let bytes = read_prepared(&path, compiler, target, expected, |len| {
            if cancelled.load(Ordering::Acquire) {
                return Err(Error::Cancelled);
            }
            if used.checked_add(len).is_none_or(|total| total > limit) {
                return Err(Error::DecodeBytes(used.saturating_add(len), limit));
            }
            // The grant separately funds one reply per queued call.
            if len > grant.bounds.output_bytes {
                return Err(Error::Provider(Refusal::Limit(Limit::Output)));
            }
            let memory = || Error::Provider(Refusal::Limit(Limit::Memory));
            let len = usize::try_from(len).map_err(|_| memory())?;
            let mut bytes = Vec::new();
            bytes.try_reserve_exact(len).map_err(|_| memory())?;
            bytes.resize(len, 0);
            Ok(bytes)
        })?
        .ok_or(Error::Digest)?;
        let identity = header(&bytes).map_err(|e| match e {
            HeaderError::Version => Error::Version,
            HeaderError::Layout => Error::Layout,
        })?;
        if identity.image != selection.image
            || identity.compiler != compiler
            || identity.target != target
        {
            return Err(Error::Layout);
        }
        return Ok(bytes);
    }
    Err(Error::Digest)
}

pub(super) fn run(grant: &Designation, frame: &[u8], cancelled: &AtomicBool) -> (u64, Vec<u8>) {
    if cancelled.load(Ordering::Acquire) {
        return (15, Vec::new());
    }
    let result = parse(frame)
        .map_err(Error::Provider)
        .and_then(|request| resolve(grant, request, cancelled));
    if cancelled.load(Ordering::Acquire) {
        return (15, Vec::new());
    }
    match result {
        Ok(bytes) => (0, bytes),
        Err(Error::Digest) => (16, Vec::new()),
        Err(Error::Layout) => (17, Vec::new()),
        Err(Error::Version) => (18, Vec::new()),
        Err(Error::DecodeBytes(used, limit)) => (
            19,
            [used, limit]
                .into_iter()
                .flat_map(u64::to_le_bytes)
                .collect(),
        ),
        Err(Error::Io(error)) => (20, error.to_string().into_bytes()),
        Err(Error::Provider(error)) => refusal(error),
        Err(Error::Cancelled) => (15, Vec::new()),
    }
}
