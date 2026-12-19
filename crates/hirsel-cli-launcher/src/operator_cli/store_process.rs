use super::finite::{Failure, RefusalCode};
use crate::sealed_store::{
    STORE_BACKUP_CHECKPOINT, STORE_BACKUP_CHECKPOINT_LEN, STORE_BACKUP_OPENER_LEN, Vault,
    refused_detail, store_backup_opener_name,
};
use hirsel_core_ids::{hex, launch::FIRST_INHERITED_FD};
use hirsel_core_net::secret_rights::{self, BUCKET_TOOL_CRED, ENTRY_SECRET, SecretRight};
use hirsel_envelope::{
    ContractMode, DiagnosticKind, Effect, Envelope, ExitClass, Outcome, RetryPolicy,
};
use std::{
    fs::{DirBuilder, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{
            fs::{DirBuilderExt, OpenOptionsExt},
            process::CommandExt,
        },
    },
    path::Path,
    process::{Child, Command, ExitStatus, Output, Stdio},
};
use zeroize::Zeroizing;

type Error = Box<dyn std::error::Error>;

pub fn command(
    helper: &str,
    source: &File,
    destination: &File,
) -> Result<Command, Box<dyn std::error::Error>> {
    Ok(command_for(
        &super::installed(helper)?,
        source,
        destination,
    )?)
}

pub(crate) fn command_for(helper: &Path, source: &File, destination: &File) -> io::Result<Command> {
    with_descriptors(helper, [source, destination])
}

pub(crate) fn desk_command(source: &File) -> Result<Command, Box<dyn std::error::Error>> {
    Ok(desk_command_for(&super::installed("store_desk")?, source)?)
}

pub fn desk_command_for(helper: &Path, source: &File) -> io::Result<Command> {
    with_descriptors(helper, [source])
}

pub(crate) fn retain_command(helper: &Path, store: &File) -> io::Result<Command> {
    with_descriptors(helper, [store])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackupRight {
    Seal,
    Open { epoch: u64 },
}

pub(crate) struct SecretPipe {
    write: io::PipeWriter,
    rights: Vec<SecretRight>,
}

impl SecretPipe {
    pub(crate) fn add(&mut self, right: SecretRight) {
        self.rights.push(right);
    }

    fn encode(self) -> io::Result<(io::PipeWriter, secret_rights::Encoded)> {
        Ok((self.write, secret_rights::encode(&self.rights)?))
    }
}

pub(crate) fn spawn_with_rights(
    mut command: Command,
    pipe: Option<SecretPipe>,
) -> io::Result<Child> {
    let delivery = pipe.map(SecretPipe::encode).transpose()?;
    let mut child = command.spawn()?;
    // Drop the extra read end before delivery so a startup refusal closes the pipe.
    drop(command);
    if let Some((mut writer, bytes)) = delivery {
        match writer.write_all(&bytes) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {}
            Err(error) => {
                drop(writer);
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        }
    }
    Ok(child)
}

pub(crate) const BUCKET_TOOL_RIGHTS: i32 = FIRST_INHERITED_FD + 2;

pub(crate) fn bucket_right(number: u32, document: Zeroizing<Vec<u8>>) -> SecretRight {
    SecretRight {
        label: secret_rights::label(BUCKET_TOOL_CRED, number),
        policy: "kdf".into(),
        material: document,
    }
}

pub(crate) fn attach_rights(
    command: &mut Command,
    slot: i32,
    rights: Vec<SecretRight>,
) -> io::Result<SecretPipe> {
    if rights
        .iter()
        .any(|right| right.label >> 32 == u64::from(BUCKET_TOOL_CRED))
        && is_recording_or_replaying()
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "bucket credentials require a live run",
        ));
    }
    let (reader, write) = secret_rights::blocking_pipe()?;
    let read = crate::launcher::duplicate_from(reader.as_raw_fd(), (slot + 1).max(16))?;
    drop(reader);
    command.env(
        secret_rights::SECRET_RIGHTS_ENV,
        secret_rights::designation(std::process::id() as i32, slot),
    );
    // SAFETY: Only async-signal-safe dup2 runs between fork and exec; the closure
    // owns `read` (opened with FD_CLOEXEC above the launch slots) until the command drops.
    unsafe {
        command.pre_exec(move || {
            if libc::dup2(read.as_raw_fd(), slot) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(SecretPipe {
        write: write.into(),
        rights,
    })
}

pub fn is_recording_or_replaying() -> bool {
    std::env::var_os("HIRSEL_RECORD").is_some()
        || std::env::var_os("HIRSEL_RECORD_ID").is_some()
        || std::env::var_os("HIRSEL_REPLAY").is_some()
}

pub(crate) fn resolve_backup_right(vault: &Vault, right: BackupRight) -> io::Result<SecretRight> {
    let (name, policy, expected_len) = match right {
        BackupRight::Seal => (
            STORE_BACKUP_CHECKPOINT.to_owned(),
            "sign(ed25519)",
            STORE_BACKUP_CHECKPOINT_LEN,
        ),
        BackupRight::Open { epoch } => (
            store_backup_opener_name(epoch),
            "store_restore",
            STORE_BACKUP_OPENER_LEN,
        ),
    };
    let material = vault.resolve(&name)?;
    if material.len() != expected_len {
        return Err(refused_detail(format!(
            "{name}: expected {expected_len} bytes, found {}",
            material.len()
        )));
    }
    Ok(SecretRight {
        label: secret_rights::label(ENTRY_SECRET, 0),
        policy: policy.into(),
        material,
    })
}

pub(crate) fn attach_backup_right(
    command: &mut Command,
    slot: i32,
    vault: &Vault,
    right: BackupRight,
    recorded_or_replayed: bool,
) -> io::Result<Option<SecretPipe>> {
    command.env_remove(secret_rights::SECRET_RIGHTS_ENV);
    if recorded_or_replayed || is_recording_or_replaying() {
        return Ok(None);
    }
    let resolved = resolve_backup_right(vault, right)?;
    attach_rights(command, slot, vec![resolved]).map(Some)
}

pub(crate) fn keyed_command_for<const N: usize>(
    helper: &Path,
    directories: [&File; N],
    vault: &Vault,
    right: BackupRight,
    recorded_or_replayed: bool,
) -> io::Result<(Command, Option<SecretPipe>)> {
    let mut command = with_descriptors(helper, directories)?;
    let slot = FIRST_INHERITED_FD + N as i32;
    let pipe = attach_backup_right(&mut command, slot, vault, right, recorded_or_replayed)?;
    Ok((command, pipe))
}

pub(crate) fn store_seal_command(
    capture: &File,
    target: &File,
    root: &File,
    custody: &Path,
    recorded_or_replayed: bool,
) -> Result<(Command, Option<SecretPipe>), Box<dyn std::error::Error>> {
    Ok(keyed_command_for(
        &super::installed("store_seal")?,
        [capture, target, root],
        &Vault::at(custody),
        BackupRight::Seal,
        recorded_or_replayed,
    )?)
}

pub(crate) fn store_open_command(
    source: &File,
    destination: &File,
    root: &File,
    staging: &File,
    custody: &Path,
    epoch: u64,
    recorded_or_replayed: bool,
) -> Result<(Command, Option<SecretPipe>), Box<dyn std::error::Error>> {
    Ok(keyed_command_for(
        &super::installed("store_open")?,
        [source, destination, root, staging],
        &Vault::at(custody),
        BackupRight::Open { epoch },
        recorded_or_replayed,
    )?)
}

pub(crate) fn bucket_open_command(
    source: &File,
    work: &File,
    root: &File,
    staging: &File,
    custody: &Path,
    epoch: u64,
    recorded_or_replayed: bool,
) -> Result<(Command, Option<SecretPipe>), Box<dyn std::error::Error>> {
    Ok(keyed_command_for(
        &super::installed("bucket_open")?,
        [source, work, root, staging],
        &Vault::at(custody),
        BackupRight::Open { epoch },
        recorded_or_replayed,
    )?)
}

fn with_descriptors<const N: usize>(helper: &Path, directories: [&File; N]) -> io::Result<Command> {
    let mut command = crate::child_env::command(helper, crate::child_env::Kind::Helper);
    command.stdin(Stdio::null());
    // Above every slot, so neither the launcher's descriptors nor another
    // directory's slot overwrites a source before it is placed.
    let sources = directories
        .into_iter()
        .map(|directory| {
            // SAFETY: fcntl reads a descriptor `directory` keeps open.
            let fd = unsafe { libc::fcntl(directory.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 16) };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: fcntl returned a new descriptor that nothing else owns.
            Ok(unsafe { OwnedFd::from_raw_fd(fd) })
        })
        .collect::<io::Result<Vec<_>>>()?;
    hirsel_launch::services(helper)?.direct(&mut command)?;
    // SAFETY: Only async-signal-safe descriptor operations run between fork and
    // exec. The closure owns the sources until Command has spawned its child.
    unsafe {
        command.pre_exec(move || {
            for (slot, fd) in (FIRST_INHERITED_FD..).zip(&sources) {
                if libc::dup2(fd.as_raw_fd(), slot) < 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    Ok(command)
}

// Backup custody lives in the store_tool and store_seal helpers
// (core/programs/platform/store-tool-custody.hirsel). The launcher opens the custody root,
// hands over the vault's seal and opener keys and renders custody results.

/// A helper's refusal: its exit status and what it wrote to stderr.
#[derive(Debug)]
pub struct ToolFailure {
    pub exit_code: i32,
    pub stderr: String,
}

impl ToolFailure {
    fn io(e: impl std::fmt::Display) -> Self {
        Self {
            exit_code: 1,
            stderr: format!("hirsel store: refused: Io: {e}"),
        }
    }

    fn of(output: Output) -> Self {
        Self {
            exit_code: status_code(output.status),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    pub(crate) fn into_pitr_failure(self, object_store: bool) -> Failure {
        let detail = self.stderr.trim();
        match self.exit_code {
            2 => Failure::input(
                if object_store {
                    "object store"
                } else {
                    "target"
                },
                detail,
            ),
            75 | 103 if object_store => {
                Failure::blocked(RefusalCode::ObjectStoreUnavailable, detail)
            }
            75 => Failure::blocked(RefusalCode::Held, detail),
            _ => Failure::authority(crate::operator::Class::Store, detail.to_owned()),
        }
    }
}

fn status_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

fn open_dir(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY)
        .open(path)
}

/// The custody root, created private when missing.
fn custody_root(custody: &Path) -> io::Result<File> {
    if !custody.try_exists()? {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(custody)?;
    }
    open_dir(custody)
}

/// The custody root for a helper that only reads it. A missing root is not created: the
/// helper reads an empty stand-in and reports the custody record absent.
fn custody_reader(custody: &Path) -> io::Result<(File, Option<tempfile::TempDir>)> {
    match open_dir(custody) {
        Ok(root) => Ok((root, None)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let empty = tempfile::tempdir()?;
            Ok((open_dir(empty.path())?, Some(empty)))
        }
        Err(e) => Err(e),
    }
}

fn shown(custody: &Path) -> String {
    custody.display().to_string()
}

fn spawn_keyed(
    mut cmd: Command,
    pipe: Option<SecretPipe>,
    stdin_payload: &[u8],
) -> io::Result<Output> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = spawn_with_rights(cmd, pipe)?;
    if let Some(mut stdin) = child.stdin.take() {
        match stdin.write_all(stdin_payload) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => {}
            Err(e) => return Err(e),
        }
    }
    child.wait_with_output()
}

/// The backup custody record's scope, as store_tool reads it: the signer is the record's
/// hex text.
pub(crate) struct CustodyScope {
    pub deployment: String,
    pub tenant: String,
    pub signer: String,
}

/// The scope of the custody record under `state`, or None when there is none or it belongs
/// to another `tenant`. An unreadable or invalid record is InvalidData with store_tool's cause.
pub(crate) fn custody_scope(
    state: &Path,
    tenant: Option<&str>,
) -> io::Result<Option<CustodyScope>> {
    // Absence needs no helper; store_tool reads and checks any record that exists.
    if let Err(e) = state.join("backup/custody.json").symlink_metadata() {
        return match e.kind() {
            io::ErrorKind::NotFound => Ok(None),
            _ => Err(e),
        };
    }
    let (root, _stand_in) = custody_reader(state)?;
    let output = command("store_tool", &root, &root)
        .map_err(|e| io::Error::other(e.to_string()))?
        .arg("custody-scope")
        .args(tenant.map(|tenant| hex::encode(tenant.as_bytes())))
        .stdin(Stdio::null())
        .output()?;
    let invalid = |cause: &str| io::Error::new(io::ErrorKind::InvalidData, cause.trim().to_owned());
    if !output.status.success() {
        return Err(invalid(&String::from_utf8_lossy(&output.stderr)));
    }
    let bad = || invalid("store_tool: bad custody scope");
    let text = String::from_utf8(output.stdout).map_err(|_| bad())?;
    let scoped = |line: &str| hex::decode(line).and_then(|raw| String::from_utf8(raw).ok());
    match text.lines().collect::<Vec<_>>()[..] {
        [] => Ok(None),
        [deployment, tenant, signer] => Ok(Some(CustodyScope {
            deployment: scoped(deployment).ok_or_else(bad)?,
            tenant: scoped(tenant).ok_or_else(bad)?,
            signer: signer.to_owned(),
        })),
        _ => Err(bad()),
    }
}

/// `hirsel store backup` into an existing target: store_tool reports a sealed backup the
/// target already holds, or answers None for an empty target, which takes a fresh capture.
pub fn repeat_backup(target: &File, custody: &Path) -> Result<Option<i32>, Error> {
    let (root, _stand_in) = custody_reader(custody)?;
    let output = command("store_tool", target, &root)?
        .arg("repeat-backup")
        .arg(shown(custody))
        .output()?;
    if output.status.success() && output.stdout == b"empty\n" {
        return Ok(None);
    }
    io::stdout().write_all(&output.stdout)?;
    io::stderr().write_all(&output.stderr)?;
    Ok(Some(status_code(output.status)))
}

/// Seals the export of `store_id` at `capture` into the empty `target`.
pub fn seal(capture: &File, target: &File, store_id: &str, custody: &Path) -> Result<i32, Error> {
    let root = custody_root(custody)?;
    let (mut cmd, pipe) = match store_seal_command(capture, target, &root, custody, false) {
        Ok(pair) => pair,
        Err(e) => {
            // Without the key, what sealing refuses before using it is still the answer.
            let checked = command("store_tool", &root, &root)?
                .args(["custody-check", store_id])
                .arg(shown(custody))
                .status()?;
            if !checked.success() {
                return Ok(status_code(checked));
            }
            eprintln!("hirsel store: custody {}: {e}", custody.display());
            return Ok(1);
        }
    };
    cmd.arg(store_id).arg(shown(custody));
    let mut child = spawn_with_rights(cmd, pipe)?;
    Ok(status_code(child.wait()?))
}

struct Opening {
    epoch: u64,
    /// The opening helper's stdin: deployment, tenant, signer and pointer lines.
    config: Vec<u8>,
}

fn resolve_open(
    source: &File,
    custody: &Path,
    explicit_pointer: Option<&str>,
) -> Result<Opening, ToolFailure> {
    let (root, _stand_in) = custody_reader(custody).map_err(ToolFailure::io)?;
    let mut cmd = command("store_tool", source, &root).map_err(|e| ToolFailure {
        exit_code: 75,
        stderr: e.to_string(),
    })?;
    cmd.arg("resolve-open").arg(shown(custody));
    cmd.args(explicit_pointer);
    let output = cmd.output().map_err(ToolFailure::io)?;
    if !output.status.success() {
        return Err(ToolFailure::of(output));
    }
    let resolved = String::from_utf8_lossy(&output.stdout);
    let damaged = || ToolFailure {
        exit_code: 1,
        stderr: "hirsel store: refused: Backup(Damaged)\n".into(),
    };
    let (epoch, config) = resolved.split_once('\n').ok_or_else(damaged)?;
    Ok(Opening {
        epoch: epoch.parse().map_err(|_| damaged())?,
        config: config.as_bytes().to_vec(),
    })
}

pub fn run_store_open(
    source: &File,
    destination: &File,
    custody: &Path,
    explicit_pointer: Option<&str>,
    verb: &str,
    args: &[String],
) -> Result<Vec<u8>, ToolFailure> {
    let opening = resolve_open(source, custody, explicit_pointer)?;
    let root = open_dir(custody).map_err(ToolFailure::io)?;
    let staging_tmp = tempfile::tempdir().map_err(ToolFailure::io)?;
    let staging = open_dir(staging_tmp.path()).map_err(ToolFailure::io)?;
    let (mut cmd, pipe) = store_open_command(
        source,
        destination,
        &root,
        &staging,
        custody,
        opening.epoch,
        false,
    )
    .map_err(|e| ToolFailure {
        exit_code: 1,
        stderr: format!("hirsel store: custody {}: {e}", custody.display()),
    })?;
    cmd.arg(verb).args(args);
    let output = spawn_keyed(cmd, pipe, &opening.config).map_err(ToolFailure::io)?;
    drop((root, staging, staging_tmp));
    if !output.status.success() {
        return Err(ToolFailure::of(output));
    }
    Ok(output.stdout)
}

pub(crate) fn run_bucket_open(
    source: &File,
    work: &File,
    custody: &Path,
    explicit_pointer: Option<&str>,
    configure: impl FnOnce(&mut Command) -> Result<SecretRight, Failure>,
    verb: &str,
    args: &[String],
) -> Result<Vec<u8>, Failure> {
    let opening =
        resolve_open(source, custody, explicit_pointer).map_err(|e| e.into_pitr_failure(true))?;
    let root = open_dir(custody).map_err(Failure::io)?;
    let staging_tmp = tempfile::tempdir().map_err(Failure::io)?;
    let staging = open_dir(staging_tmp.path()).map_err(Failure::io)?;
    let (mut cmd, mut pipe) =
        bucket_open_command(source, work, &root, &staging, custody, opening.epoch, false)
            .map_err(|e| Failure::authority(crate::operator::Class::Store, e.to_string()))?;
    let writer = configure(&mut cmd)?;
    if let Some(pipe) = pipe.as_mut() {
        pipe.add(writer);
    }
    cmd.arg(verb).args(args);
    let output = spawn_keyed(cmd, pipe, &opening.config).map_err(Failure::io)?;
    drop((root, staging, staging_tmp));
    if !output.status.success() {
        return Err(ToolFailure::of(output).into_pitr_failure(true));
    }
    Ok(output.stdout)
}

/// Runs custody-init or custody-recipient in store_tool, generating the keys it asks for
/// in the vault, and shows the text line or envelope result it answers.
fn custody_write(
    command_name: &'static str,
    custody: &Path,
    args: &[String],
    json_out: bool,
) -> Result<i32, Error> {
    let root = custody_root(custody)?;
    let mut cmd = command("store_tool", &root, &root)?;
    let mode = if json_out { "json" } else { "text" };
    cmd.arg(&args[0])
        .arg(shown(custody))
        .arg(mode)
        .args(&args[1..]);
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = cmd.spawn()?;
    drop(cmd);
    let mut keys = child.stdin.take();
    let mut answer = BufReader::new(child.stdout.take().ok_or("store_tool: no stdout")?);
    let mut line = String::new();
    loop {
        line.clear();
        answer.read_line(&mut line)?;
        let Some(("keys", request)) = line.trim_end().split_once(' ') else {
            break;
        };
        let request = request.to_owned();
        let Some(mut writer) = keys.take() else {
            break;
        };
        let publics = match vault_keys(custody, &request) {
            Ok(publics) => publics,
            Err(e) => {
                drop(writer);
                let _ = child.wait();
                return Err(e);
            }
        };
        writer.write_all(publics.as_bytes())?;
    }
    drop(keys);
    answer.read_to_string(&mut line)?;
    let status = child.wait()?;
    let line = line.trim_end();
    if let Some(written) = line.strip_prefix("written ") {
        if !json_out {
            println!("{written}");
            return Ok(0);
        }
        let result: serde_json::Value = serde_json::from_str(written)?;
        let mut envelope = Envelope::ok(command_name, ContractMode::Execute, Some(result));
        envelope.outcome = Outcome::new("Written", Effect::Committed);
        return Ok(hirsel_cli_args::render::emit_json(&mut envelope));
    }
    if let Some(refusal) = line.strip_prefix("refuse ") {
        let (field, message) = refusal.split_once(' ').unwrap_or((refusal, ""));
        let field = (field != "-").then_some(field);
        return Ok(custody_refusal(command_name, json_out, field, message));
    }
    Ok(status_code(status))
}

/// The public halves of the keys store_tool asked for, one hex line each: `checkpoint
/// EPOCH` is the signer and the opener for EPOCH, `opener EPOCH` the opener alone.
fn vault_keys(custody: &Path, request: &str) -> Result<String, Error> {
    let (kind, epoch) = request
        .split_once(' ')
        .ok_or("store_tool: bad key request")?;
    let epoch: u64 = epoch.parse()?;
    let vault = Vault::at(custody);
    let mut publics = String::new();
    if kind == "checkpoint" {
        publics.push_str(&hex::encode(&vault.make_store_backup_checkpoint()?));
        publics.push('\n');
    } else if kind != "opener" {
        return Err("store_tool: bad key request".into());
    }
    publics.push_str(&hex::encode(&vault.make_store_backup_opener(epoch)?));
    publics.push('\n');
    Ok(publics)
}

fn custody_refusal(
    command_name: &'static str,
    json_out: bool,
    field: Option<&str>,
    message: &str,
) -> i32 {
    let (code, class, kind) = if field.is_some() {
        (
            RefusalCode::InvalidInput,
            ExitClass::Invalid,
            DiagnosticKind::Input,
        )
    } else {
        (
            RefusalCode::Conflict,
            ExitClass::Negative,
            DiagnosticKind::Refusal,
        )
    };
    if !json_out {
        eprintln!("hirsel store: {message}");
        return class.code();
    }
    let mut envelope: Envelope = Envelope::ok(command_name, ContractMode::Execute, None);
    envelope.fail_simple(
        code,
        class,
        kind,
        message.to_owned(),
        RetryPolicy::None,
        field.map(str::to_owned),
    );
    hirsel_cli_args::render::emit_json(&mut envelope)
}

pub fn custody_init(
    custody: &Path,
    deployment: &str,
    tenant: &str,
    extra_recipients: &[String],
    json_out: bool,
) -> Result<i32, Error> {
    let mut args = vec!["custody-init".into(), deployment.into(), tenant.into()];
    args.extend_from_slice(extra_recipients);
    custody_write("store custody-init", custody, &args, json_out)
}

pub fn custody_recipient(
    custody: &Path,
    requested_epoch: Option<u64>,
    extra_recipients: &[String],
    json_out: bool,
) -> Result<i32, Error> {
    let epoch = requested_epoch.map_or_else(|| "-".into(), |epoch| epoch.to_string());
    let mut args = vec!["custody-recipient".into(), epoch];
    args.extend_from_slice(extra_recipients);
    custody_write("store custody-recipient", custody, &args, json_out)
}
