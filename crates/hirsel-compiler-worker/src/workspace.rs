use crate::worker_dir;
use hirsel_compiler::check_library::{seal_worker, wire::STORE_ENV};
use hirsel_compiler::workspace::Reader;
use hirsel_compiler::{Limit, Refusal};
use std::io::{self, Read, Write};
use std::path::Path;

pub struct Bounds {
    pub raw: u64,
    pub total: u64,
    pub packages: u64,
    pub output: usize,
}

pub fn serve_bounded(
    limit: impl FnOnce(&Bounds) -> u64,
    check: impl FnOnce(&Path, &Bounds, &[u8]) -> Result<Vec<u8>, Refusal>,
) -> i32 {
    let run = || {
        seal_worker().map_err(internal)?;
        let mut stdin = io::stdin().lock();
        let mut header = [0; 32];
        stdin.read_exact(&mut header).map_err(internal)?;
        let mut header = Reader(&header);
        let caps = Bounds {
            raw: header.word()?,
            total: header.word()?,
            packages: header.word()?,
            output: header.word()? as usize,
        };
        let mut bytes = Vec::new();
        let limit = limit(&caps);
        stdin
            .take(limit.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(internal)?;
        if bytes.len() as u64 > limit {
            return Err(Refusal::Limit(Limit::Input));
        }
        let store = worker_dir(STORE_ENV).map_err(internal)?;
        check(&store, &caps, &bytes)
    };
    let (tag, bytes) = match run() {
        Ok(bytes) => (0, bytes),
        Err(Refusal::Limit(Limit::Input)) => (3, vec![]),
        Err(Refusal::Limit(Limit::Memory)) => (6, vec![]),
        Err(Refusal::Limit(Limit::Output)) => (7, vec![]),
        Err(Refusal::Rejected(reason)) => (1, reason.into_bytes()),
        Err(Refusal::Unavailable(_)) => (16, vec![]),
        Err(Refusal::Unsupported(reason)) => (2, reason.into_bytes()),
        Err(error) => (10, format!("{error:?}").into_bytes()),
    };
    let mut stdout = hirsel_guard::output::stdout().lock();
    match stdout
        .write_all(&[tag])
        .and_then(|()| stdout.write_all(&bytes))
        .and_then(|()| stdout.flush())
    {
        Ok(()) => 0,
        Err(_) => 2,
    }
}

fn internal(error: io::Error) -> Refusal {
    Refusal::Internal(error.to_string())
}
