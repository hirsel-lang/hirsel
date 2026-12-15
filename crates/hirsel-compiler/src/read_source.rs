//! Supervisor protocol for reading one member of a canonical C archive.
use crate::{Caps, CheckLibraryCaps, Limit, PinnedWorker, Refusal, Service, unavailable, worker};
use hirsel_config_schema::install_layout::LIBEXEC;
use hirsel_core_ids::ContentHash;
use hirsel_core_ids::hirsel_version::Core;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

pub const WORKER_ARG: &str = "__read-source";
/// The source worker's file name in the toolchain's `libexec/hirsel`.
pub const WORKER_NAME: &str = "hirsel-read-source";
// A program granted a Compiler supervises the source worker through the
// runtime it links. tools/toolchain-dist/source_pin.py stamps the digest of
// the worker a toolchain stages into this record of each runtime archive the
// toolchain installs. A record of zeros pins no worker: every read is refused.
#[repr(C)]
struct SourcePin {
    marker: [u8; 16],
    digest: [u8; 32],
}

#[used]
static SOURCE_PIN: SourcePin = SourcePin {
    marker: *b"HIRSEL-SRC-PIN\0\x01",
    digest: [0; 32],
};

/// The digest of the source worker this binary serves reads with.
pub(crate) fn pin() -> Option<ContentHash> {
    // SAFETY: the record is initialized, aligned, and never written in the
    // running process. A volatile load observes the stamped bytes even with
    // link-time optimization.
    let pin = unsafe { std::ptr::read_volatile(&raw const SOURCE_PIN) };
    (pin.digest != [0; 32]).then_some(ContentHash(pin.digest))
}

/// The largest operation descriptor is two window coordinates plus a PACK path.
pub const MAX_REQUEST: usize = 1 + 16 + 1024;
const INDEX_FILES: i32 = 78;
const INDEX_BYTES: i32 = 79;
const INDEX_FILE_BYTES: i32 = 80;
const INDEX_LINE_BYTES: i32 = 81;
const INDEX_LINES: i32 = 82;
const INDEX_EXPORTS: i32 = 83;
const INVALID_PATH: i32 = 74;
const MISSING_PATH: i32 = 75;
const MALFORMED_ARCHIVE: i32 = 76;
const OUTPUT_LIMIT: i32 = 77;

pub(crate) fn run(
    service: &Service,
    bounds: CheckLibraryCaps,
    content: &[u8],
    path: &[u8],
    limit: u64,
    cancelled: &AtomicBool,
) -> Result<worker::Reply, Refusal> {
    let operation_limit = match path.first() {
        Some(0) => content.len() as u64,
        Some(1) => 16 << 20,
        Some(2 | 3) => 256 << 10,
        _ => return Err(Refusal::Internal("unknown archive operation".into())),
    };
    let limit = limit.min(operation_limit).min(bounds.output_bytes);
    let (_, running) = service.read_source.as_ref().map_err(unavailable)?;
    worker::run(
        service,
        WORKER_ARG,
        Caps {
            input_bytes: bounds.max_raw_content_bytes,
            output_bytes: limit,
            cpu_seconds: bounds.cpu_seconds,
            memory_bytes: bounds.memory_bytes,
            wall_ms: bounds.wall_ms,
            diagnostics_bytes: bounds.diagnostics_bytes,
        },
        bounds.diagnostics_bytes,
        cancelled,
        false,
        |writer| {
            writer.write_all(&bounds.max_raw_content_bytes.to_le_bytes())?;
            writer.write_all(&limit.to_le_bytes())?;
            writer.write_all(&(path.len() as u64).to_le_bytes())?;
            writer.write_all(&(content.len() as u64).to_le_bytes())?;
            for part in [running.major, running.minor, running.patch] {
                writer.write_all(&u64::from(part).to_le_bytes())?;
            }
            writer.write_all(path)?;
            writer.write_all(content)
        },
    )
}

pub(crate) const UNBOUND: &str = "this hirsel pins no __read-source worker";

/// The source worker of the `hirsel` at `compiler`, this executable, and the
/// release its archives are read under: `libexec/hirsel/hirsel-read-source` of
/// its toolchain root, or of its own directory when it is not installed.
pub(crate) fn binding(compiler: &Path, digest: ContentHash) -> io::Result<(PinnedWorker, Core)> {
    let root = match crate::host::installed_toolchain_root(compiler)? {
        Some(root) => root,
        None => compiler
            .parent()
            .ok_or_else(|| io::Error::other("hirsel has no directory"))?
            .to_path_buf(),
    };
    let running = crate::compiler_version(compiler)?.core();
    let path = root.join(LIBEXEC).join(WORKER_NAME);
    Ok((PinnedWorker { path, digest }, running))
}

pub(crate) fn answer(reply: worker::Reply) -> Result<(u64, Vec<u8>), Refusal> {
    let tag = match reply.status.code() {
        Some(0) => 0,
        Some(INVALID_PATH) => 1,
        Some(MISSING_PATH) => 2,
        Some(MALFORMED_ARCHIVE) => 11,
        Some(code @ INDEX_FILES..=INDEX_EXPORTS) => 12 + (code - INDEX_FILES) as u64,
        Some(OUTPUT_LIMIT) => return Err(Refusal::Limit(Limit::Output)),
        _ => {
            return Err(Refusal::Internal(format!(
                "the source worker ended with {}: {}",
                reply.status,
                String::from_utf8_lossy(&reply.diagnostics)
            )));
        }
    };
    Ok((tag, reply.bytes))
}
