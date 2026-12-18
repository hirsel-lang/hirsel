use crate::{
    Code, Digest, Failure, Owner, Receipt, Result, Tag, fsx,
    host::HOST,
    install::{RECEIPT, STATE, valid_hex, validate_receipt},
    statements::Trust,
};
use rustix::{
    fd::OwnedFd,
    fs::{FlockOperation, Mode, OFlags, flock, openat},
    io::Errno,
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

pub(crate) const ROOT: &[u8; 32] =
    include_bytes!("../../../tools/toolchain-dist/release-trust/root.pub");
pub(crate) const KEYS: &[u8] =
    include_bytes!("../../../tools/toolchain-dist/release-trust/keys.json");

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Authorization {
    pub sequence: u64,
    pub digest: Digest,
    pub envelope: String,
}

pub fn embedded_release_trust() -> Result<Trust> {
    let embedded = Trust::update(ROOT, KEYS, 0)?;
    let Some(home) = std::env::var_os("HIRSEL_HOME")
        .map(PathBuf::from)
        .or_else(|| hirsel_dirs::home().map(|home| home.join(".hirsel")))
    else {
        return Ok(embedded);
    };
    let path = home.join(STATE).join("release-keys.json");
    let Ok(bytes) = std::fs::read(&path) else {
        return Ok(embedded);
    };
    let Ok(cached) = serde_json::from_slice::<Authorization>(&bytes) else {
        return Ok(embedded);
    };
    if cached.sequence <= embedded.sequence {
        return Ok(embedded);
    }
    Ok(Trust::cached(
        ROOT,
        cached.envelope.as_bytes(),
        cached.sequence,
        cached.digest,
    )
    .unwrap_or(embedded))
}

pub(crate) fn state(home: &Path) -> Result<Option<OwnedFd>> {
    let dir = match rustix::fs::open(home, fsx::DIR, Mode::empty()) {
        Ok(dir) => dir,
        Err(Errno::NOENT) => return Ok(None),
        Err(error) => return Err(Failure::filesystem("open manager home", error.into())),
    };
    fsx::check_owned(&dir, "manager home")?;
    fsx::owned_dir(&dir, STATE, None)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Generation {
    pub tag: Tag,
    pub archive: Digest,
    pub record: Digest,
    pub inventory: Digest,
    pub compiler_leases: bool,
}

impl Generation {
    pub(crate) fn path(&self, home: &Path) -> PathBuf {
        home.join("toolchains")
            .join(self.tag.canonical())
            .join(HOST)
            .join(self.archive.to_string())
    }
}

pub(crate) fn generation_key(tag: &Tag) -> String {
    format!("generation-{}.json", Digest::of(tag.canonical().as_bytes()))
}

pub(crate) fn owned_id(state: &OwnedFd) -> Result<String> {
    match fsx::read_record::<Owner>(state, "owner.json")? {
        Some(owner) if owner.v == 2 && valid_hex(&owner.install_id, 32) => Ok(owner.install_id),
        _ => Err(Failure::integrity("invalid manager owner record")),
    }
}

/// A read-only empty file carries the lease through exec without granting a
/// directory handle to children. Its name and inode survive generation GC.
pub(crate) fn acquire_lease(
    state: &OwnedFd,
    archive: Digest,
    exclusive: bool,
    create: bool,
) -> Result<Option<OwnedFd>> {
    let name = format!("lease-{archive}");
    let mut flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    if create {
        flags |= OFlags::CREATE;
    }
    let fd = openat(state, name.as_str(), flags, Mode::from_raw_mode(0o400))
        .map_err(fsx::fs("open generation lease"))?;
    fsx::check_owned(&fd, "generation lease")?;
    let stat = rustix::fs::fstat(&fd).map_err(fsx::fs("inspect generation lease"))?;
    if rustix::fs::FileType::from_raw_mode(stat.st_mode) != rustix::fs::FileType::RegularFile
        || stat.st_nlink != 1
        || stat.st_size != 0
    {
        return Err(Failure::integrity("invalid generation lease file"));
    }
    let how = if exclusive {
        FlockOperation::NonBlockingLockExclusive
    } else {
        FlockOperation::NonBlockingLockShared
    };
    match flock(&fd, how) {
        Ok(()) => Ok(Some(fd)),
        Err(Errno::WOULDBLOCK) => Ok(None),
        Err(error) => Err(Failure::filesystem("lock generation", error.into())),
    }
}

pub(crate) fn read_receipt(
    dir: &OwnedFd,
    owner: &str,
    home: &Path,
    tag: &Tag,
    archive: Digest,
) -> Result<Receipt> {
    let receipt = fsx::read_record::<Receipt>(dir, RECEIPT)?
        .ok_or_else(|| Failure::integrity("generation has no receipt"))?;
    validate_receipt(&receipt, owner, home, &tag.version().to_string(), HOST)
        .map_err(Failure::integrity)?;
    if receipt.archive_sha256 != archive {
        return Err(Failure::integrity(
            "generation receipt differs from signed archive",
        ));
    }
    Ok(receipt)
}

fn managed(executable: &Path) -> Result<Option<(&Path, &Path, Generation, OwnedFd)>> {
    let Some(root) = executable.parent() else {
        return Ok(None);
    };
    let Some(host) = root.parent() else {
        return Ok(None);
    };
    let Some(tag_dir) = host.parent() else {
        return Ok(None);
    };
    let Some(generations) = tag_dir.parent() else {
        return Ok(None);
    };
    if executable.file_name() != Some(OsStr::new("hirsel"))
        || generations.file_name() != Some(OsStr::new("toolchains"))
        || host.file_name() != Some(OsStr::new(HOST))
    {
        return Ok(None);
    }
    let Some(home) = generations.parent() else {
        return Ok(None);
    };
    let Some(state) = state(home)? else {
        return Ok(None);
    };
    let tag: Tag = tag_dir
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| Failure::integrity("invalid generation tag"))?
        .parse()?;
    let generation = fsx::read_record::<Generation>(&state, &generation_key(&tag))?
        .ok_or_else(|| Failure::integrity("missing generation history"))?;
    if generation.path(home) != root {
        return Err(Failure::integrity(
            "physical compiler differs from generation history",
        ));
    }
    Ok(Some((home, root, generation, state)))
}

pub(crate) fn observed(executable: &Path, version: &str, target: &str) -> Result<Option<Receipt>> {
    let Some((home, root, generation, state)) = managed(executable)? else {
        return Ok(None);
    };
    let dir = rustix::fs::open(root, fsx::DIR, Mode::empty())
        .map_err(fsx::fs("open managed compiler"))?;
    let r = read_receipt(
        &dir,
        &owned_id(&state)?,
        home,
        &generation.tag,
        generation.archive,
    )?;
    if r.version != version || r.target != target {
        return Err(Failure::integrity(
            "running build differs from generation receipt",
        ));
    }
    Ok(Some(r))
}

pub fn compiler_lease(executable: &Path) -> Result<Option<OwnedFd>> {
    let Some((home, root, generation, state)) = managed(executable)? else {
        return Ok(None);
    };
    let lease = acquire_lease(&state, generation.archive, false, false)?
        .ok_or_else(|| Failure::new(Code::Busy, "generation is being collected"))?;
    let dir = rustix::fs::open(root, fsx::DIR, Mode::empty())
        .map_err(fsx::fs("reopen leased generation"))?;
    read_receipt(
        &dir,
        &owned_id(&state)?,
        home,
        &generation.tag,
        generation.archive,
    )?;
    rustix::io::fcntl_setfd(&lease, rustix::io::FdFlags::empty())
        .map_err(fsx::fs("inherit compiler generation lease"))?;
    Ok(Some(lease))
}

pub fn startup_json_failure<T: AsRef<OsStr>>(args: &[T], failure: &Failure) -> Option<i32> {
    let (command, stream) = hirsel_cli_args::render::detect_json_invocation(args)?;
    let mut contract = hirsel_cli_args::default_contract(&command);
    if contract == hirsel_envelope::ContractMode::Submit
        && args
            .iter()
            .map(AsRef::as_ref)
            .take_while(|arg| *arg != "--")
            .any(|arg| arg == "--dry-run" || arg == "--plan")
    {
        contract = hirsel_envelope::ContractMode::Plan;
    }
    let mut env: hirsel_envelope::Envelope<serde_json::Value> =
        hirsel_envelope::Envelope::ok(command.clone(), contract, None);
    env.outcome = hirsel_envelope::Outcome::new("Observed", failure.effect.envelope_effect());
    if failure.code != Code::InvalidInput {
        env.target = Some(serde_json::json!(HOST));
    }
    let (mut refusal, mut diagnostics, next) = failure.to_envelope_parts();
    if hirsel_cli_args::exits::is_registry(&command) {
        let (code, exit_class, retry) = match failure.code {
            Code::InvalidInput | Code::UnsupportedInlineToolchain | Code::StaleInstall => (
                refusal.code,
                hirsel_envelope::ExitClass::Invalid,
                hirsel_envelope::RetryPolicy::None,
            ),
            Code::IntegrityFailure => (
                hirsel_envelope::RefusalCode::RegistryTrust,
                hirsel_envelope::ExitClass::Trust,
                hirsel_envelope::RetryPolicy::None,
            ),
            Code::Busy | Code::Unavailable => (
                hirsel_envelope::RefusalCode::RegistryBusy,
                hirsel_envelope::ExitClass::Transient,
                hirsel_envelope::RetryPolicy::After { after_seconds: 1 },
            ),
            _ => (
                refusal.code,
                hirsel_envelope::ExitClass::Negative,
                hirsel_envelope::RetryPolicy::None,
            ),
        };
        refusal.code = code;
        refusal.exit_class = exit_class;
        refusal.retry = retry;
        if let Some(first) = diagnostics.first_mut() {
            first.code = code;
        }
    }
    env.fail(refusal, diagnostics);
    env.next = next;
    let exit = if stream {
        hirsel_cli_args::render::emit_stream_end(serde_json::json!({"command": command}), &mut env)
    } else {
        hirsel_cli_args::render::emit_json(&mut env)
    };
    Some(exit)
}
