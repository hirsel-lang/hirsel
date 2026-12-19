//! The grant-free OS compiler worker (`libexec/hirsel/hirsel-os-worker`):
//! serves framed `HIRSELDP` (`--hirsel-plan-dependencies`) and `HIRSELAP` /
//! `HIRSELAS` (`--hirsel-check-app`) requests under the supervisor's rlimits,
//! memory run stop, wall deadline, and pin verification.
use crate::{PinnedWorker, Refusal, grant::Designation};
use hirsel_config_schema::install_layout::{LIBEXEC, installed_toolchain_root};
use hirsel_core_ids::ContentHash;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The OS worker executable's file name in the toolchain's `libexec/hirsel`.
pub const WORKER_NAME: &str = "hirsel-os-worker";
/// The file beside it that pins its bytes under [`crate::WORKER_DIGEST_DOMAIN`].
pub const PIN_NAME: &str = "hirsel-os-worker.pin";

pub(crate) const UNBOUND: &str = "this hirsel pins no hirsel-os-worker";

/// The OS worker installed with the `hirsel` at `compiler`: in `libexec/hirsel`
/// of its toolchain root, or of its own directory when it is not installed.
pub(crate) fn binding(compiler: &Path) -> io::Result<PinnedWorker> {
    let root = installed_toolchain_root(compiler)?
        .or_else(|| compiler.parent())
        .ok_or_else(|| io::Error::other("hirsel has no directory"))?
        .join(LIBEXEC);
    Ok(PinnedWorker {
        digest: read_pin(&root.join(PIN_NAME))?,
        path: root.join(WORKER_NAME),
    })
}

fn read_pin(path: &Path) -> io::Result<ContentHash> {
    let mut file = std::fs::File::open(path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    let mut digest = [0; 32];
    file.read_exact(&mut digest)?;
    if digest == [0; 32] || file.read(&mut [0])? != 0 {
        return Err(io::Error::other(format!("invalid pin {}", path.display())));
    }
    Ok(ContentHash(digest))
}

const STD_CAPTURE_REL: &str = "toolchain/std@1.capture";

fn read_std_capture(libexec: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(libexec.join(STD_CAPTURE_REL)).ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

pub(crate) fn encode_std_dir(dir: &Path) -> Option<Vec<u8>> {
    let pkg = hirsel_config_schema::std_package(dir).ok()?;
    let manifest = std::fs::read(dir.join("hirsel.hcfg")).ok()?;
    let mut entries: Vec<(String, Vec<u8>)> = Vec::with_capacity(pkg.sources.len() + 1);
    entries.push(("hirsel.hcfg".into(), manifest));
    for (file, _) in pkg.sources {
        let data = std::fs::read(dir.join(&file)).ok()?;
        entries.push((file, data));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    for (path, data) in entries {
        out.extend_from_slice(&u32::try_from(path.len()).ok()?.to_le_bytes());
        out.extend_from_slice(path.as_bytes());
        out.extend_from_slice(&u32::try_from(data.len()).ok()?.to_le_bytes());
        out.extend_from_slice(&data);
    }
    Some(out)
}

fn capture_std_if_present(service: &crate::Service) -> Option<Vec<u8>> {
    if let Ok(pinned) = &service.os_worker {
        if let Some(libexec) = pinned.path().parent()
            && let Some(bytes) = read_std_capture(libexec)
        {
            return Some(bytes);
        }
        if let Ok(canonical) = std::fs::canonicalize(pinned.path())
            && let Some(libexec) = canonical.parent()
            && let Some(bytes) = read_std_capture(libexec)
        {
            return Some(bytes);
        }
    }
    if let Some(root) = installed_toolchain_root(&service.worker)
        .ok()
        .flatten()
        .or_else(|| service.worker.parent())
        && let Some(bytes) = read_std_capture(&root.join(LIBEXEC))
    {
        return Some(bytes);
    }
    let dir = std::env::var_os("HIRSEL_STD_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("core/std"));
    encode_std_dir(&dir)
}

pub(crate) fn run_framed(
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
    reply.unwrap_or_else(crate::grant::refusal)
}

fn build(
    grant: &Designation,
    arg: &str,
    input: &[u8],
    cancelled: &AtomicBool,
) -> Result<(u64, Vec<u8>), Refusal> {
    let service = grant.service().map_err(crate::unavailable)?;
    let caps = grant.bounds;
    let std_capture = (arg != crate::grant::app::WORKER_ARG)
        .then(|| capture_std_if_present(&service.service))
        .flatten();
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
        |out| {
            for word in [
                caps.max_raw_content_bytes,
                caps.max_total_content_bytes,
                caps.max_packages as u64,
                caps.output_bytes,
                input.len() as u64,
            ] {
                out.write_all(&word.to_le_bytes())?;
            }
            out.write_all(input)?;
            if let Some(std_bytes) = &std_capture {
                out.write_all(&(std_bytes.len() as u64).to_le_bytes())?;
                out.write_all(std_bytes)?;
            }
            Ok(())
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
