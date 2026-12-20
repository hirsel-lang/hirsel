use crate::launcher::session::{Reader, malformed};
use crate::sealed_store::{
    STORE_BACKUP_CHECKPOINT, STORE_BACKUP_CHECKPOINT_LEN, Vault, refused_detail,
};
use hirsel_core_ids::launch::FIRST_INHERITED_FD;
use hirsel_core_net::secret_rights::{self, ENTRY_SECRET, SecretRight};
use std::{
    fs::{File, OpenOptions},
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{fs::OpenOptionsExt, process::CommandExt},
    },
    path::Path,
    process::{Command, Stdio},
};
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

pub fn is_recording_or_replaying() -> bool {
    std::env::var_os("HIRSEL_RECORD").is_some()
        || std::env::var_os("HIRSEL_RECORD_ID").is_some()
        || std::env::var_os("HIRSEL_REPLAY").is_some()
}

pub(crate) fn resolve_backup_right(vault: &Vault) -> io::Result<SecretRight> {
    let (name, policy, expected_len) = (
        STORE_BACKUP_CHECKPOINT,
        "sign(ed25519)",
        STORE_BACKUP_CHECKPOINT_LEN,
    );
    let material = vault.resolve(name)?;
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
    hirsel_host_tools::launch::services(helper)?.direct(&mut command)?;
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

fn open_dir(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY)
        .open(path)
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

/// store_tool's typed answer: `read` decodes the whole of `bytes`, a std.codec encoding.
fn answer<T>(bytes: &[u8], read: impl FnOnce(&mut Reader) -> io::Result<T>) -> io::Result<T> {
    let mut r = Reader::new(bytes);
    let value = read(&mut r)?;
    if !r.finished() {
        return Err(malformed("trailing store_tool answer"));
    }
    Ok(value)
}

/// The backup custody record's scope, as store_tool answers it.
pub(crate) struct CustodyScope {
    pub deployment: String,
    pub tenant: String,
    pub signer: Vec<u8>,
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
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        let cause = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::new(io::ErrorKind::InvalidData, cause.trim()));
    }
    let scope = answer(&output.stdout, |r| {
        r.option(|r| {
            Ok(CustodyScope {
                deployment: r.string()?,
                tenant: r.string()?,
                signer: r.bytes()?,
            })
        })
    })?;
    Ok(scope.filter(|scope| tenant.is_none_or(|tenant| scope.tenant == tenant)))
}
