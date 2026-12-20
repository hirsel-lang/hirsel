use crate::sealed_store::{PrivateBytes, is_refused, refused, refused_detail};
use hirsel_core_net::key_wrap;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
enum Mode {
    Host,
    HostTpm2,
}
impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::HostTpm2 => "host+tpm2",
        }
    }
}

fn uid_mismatch_refusal(
    current_uid: u32,
    owner_uid: u32,
    config_dir: Option<&Path>,
    path: &Path,
) -> io::Error {
    match crate::operator::service_user_hint(current_uid, owner_uid, config_dir) {
        Some(hint) => refused_detail(format!("sealing path {} is {hint}", path.display())),
        None => refused(),
    }
}

fn directory_for_uid(config: Option<&Path>, uid: u32) -> io::Result<PathBuf> {
    let base = match config {
        Some(config) if config.is_absolute() => config.to_owned(),
        Some(_) => return Err(refused()),
        None => hirsel_config_schema::dirs::config_home().ok_or_else(refused)?,
    };
    let dir = base.join("hirsel-sealing");
    let meta = match fs::symlink_metadata(&dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound && uid == 0 && config.is_none() => {
            let installed_cfg = Path::new(crate::launcher::up::KEY_CONFIG);
            let installed_dir = installed_cfg.join("hirsel-sealing");
            if let Ok(installed_meta) = fs::symlink_metadata(&installed_dir)
                && installed_meta.uid() != uid
            {
                return Err(uid_mismatch_refusal(
                    uid,
                    installed_meta.uid(),
                    Some(installed_cfg),
                    &installed_dir,
                ));
            }
            return Err(err);
        }
        Err(err) => return Err(err),
    };
    if meta.uid() != uid {
        return Err(uid_mismatch_refusal(uid, meta.uid(), Some(&base), &dir));
    }
    if !meta.is_dir() || meta.mode() & 0o077 != 0 {
        return Err(refused());
    }
    Ok(dir)
}

fn host_key(config: Option<&Path>) -> io::Result<PrivateBytes> {
    let uid = crate::operator::operator_uid();
    let dir = directory_for_uid(config, uid)
        .map_err(|err| if is_refused(&err) { err } else { refused() })?;
    let path = dir.join("host.key");
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
        .map_err(|_| refused())?;
    let meta = file.metadata()?;
    if meta.uid() != uid {
        return Err(uid_mismatch_refusal(uid, meta.uid(), dir.parent(), &path));
    }
    if !meta.is_file() || meta.mode() & 0o077 != 0 || meta.len() != 32 {
        return Err(refused());
    }
    let mut key = PrivateBytes::new(vec![0; 32]);
    file.read_exact(&mut key)?;
    Ok(key)
}

fn tpm(input: &[u8]) -> io::Result<Vec<u8>> {
    #[expect(
        clippy::disallowed_methods,
        reason = "a fixed system tool, run in the operator's own session"
    )]
    let mut cmd = Command::new("/usr/bin/systemd-creds");
    cmd.arg("--name=hirsel-host-sealing-root");
    cmd.arg("decrypt");
    let mut child = cmd
        .args(["-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| refused())?;
    let sent = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(refused());
    }
    sent?;
    Ok(output.stdout)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Credential {
    mode: Mode,
    blob: Vec<u8>,
}
impl Credential {
    pub(super) fn mode(&self) -> &'static str {
        self.mode.name()
    }
    pub(super) fn open(&self, config: Option<&Path>) -> io::Result<PrivateBytes> {
        let unsealed;
        let wrapped = match self.mode {
            Mode::Host => self.blob.as_slice(),
            Mode::HostTpm2 => {
                unsealed = tpm(&self.blob)?;
                &unsealed
            }
        };
        let mut root = PrivateBytes::default();
        let policy =
            key_wrap::unwrap_into(&host_key(config)?, wrapped, &mut root).map_err(|_| refused())?;
        if policy != format!("hirsel host sealing root v1 {}", self.mode()) || root.len() != 32 {
            return Err(refused());
        }
        Ok(root)
    }
}
