mod managers;

use crate::{Code, Digest, Failure, Result, Tag};
use rustix::fs::{Access, AtFlags, CWD, Mode, OFlags, accessat, open};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    env,
    ffi::OsStr,
    fs::{self, File, Metadata},
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub(crate) const RECEIPT: &str = "install-receipt.json";
pub(crate) const STATE: &str = ".install";
const RECORD_LIMIT: u64 = 1024 * 1024;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Owner {
    pub v: u8,
    pub install_id: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub v: u8,
    pub product: String,
    pub install_id: String,
    pub method: String,
    pub installed_by: String,
    pub version: String,
    pub target: String,
    pub archive_sha256: Digest,
    pub prefix: PathBuf,
    pub path: ReceiptPath,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReceiptPath {
    pub policy: PathPolicy,
    pub status: PathStatus,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PathPolicy {
    Manage,
    NoModify,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PathStatus {
    Skipped,
    Managed,
    Pending,
}

pub fn installed_archive(
    executable: &Path,
    metadata: &Metadata,
    root: &Path,
    version: &str,
    target: &str,
) -> Option<Digest> {
    if executable.parent() != Some(root) || managers::classify(executable, false).is_some() {
        return None;
    }
    standalone(executable, metadata, version, target).ok()
}

pub(crate) fn manager_refusal(executable: &Path) -> Option<Failure> {
    managers::classify(executable, true)
}

pub(crate) fn has_pre_launcher_layout(prefix: &Path) -> Result<bool> {
    let dir = match rustix::fs::open(prefix, crate::fsx::DIR, Mode::empty()) {
        Ok(dir) => dir,
        Err(rustix::io::Errno::NOENT | rustix::io::Errno::NOTDIR) => return Ok(false),
        Err(error) => {
            return Err(Failure::filesystem("inspect install prefix", error.into()));
        }
    };
    let public = rustix::fs::readlinkat(&dir, "bin/hirsel", Vec::new());
    Ok(
        public.is_ok_and(|target| target.as_bytes() == PRE_LAUNCHER_PUBLIC.as_bytes())
            || crate::fsx::exists(&dir, "current")?,
    )
}

const PRE_LAUNCHER_PUBLIC: &str = "../current/hirsel";

pub(crate) fn pre_launcher(prefix: &Path) -> Failure {
    crate::transaction::unusable(
        prefix,
        "holds a Hirsel installation from before the launcher, which cannot be upgraded in place; \
         install again into a new prefix",
    )
}

pub(crate) fn check_fresh_path(prefix: &Path, target: &str) -> Result<()> {
    let selected = env::var_os("PATH").and_then(|path| {
        env::split_paths(&path).find_map(|directory| {
            let candidate = directory.join("hirsel");
            accessat(CWD, &candidate, Access::EXEC_OK, AtFlags::EACCESS).ok()?;
            let executable = candidate.canonicalize().ok()?;
            let metadata = executable.metadata().ok()?;
            metadata.is_file().then_some((executable, metadata))
        })
    });
    let Some((executable, metadata)) = selected else {
        return Ok(());
    };
    if executable.starts_with(prefix) {
        return Ok(());
    }
    if let Some(manager) = managers::classify(&executable, false) {
        return Err(manager);
    }
    let directory = executable
        .parent()
        .expect("resolved executable has a parent");
    if let Some(old) = directory
        .parent()
        .filter(|p| p.file_name() == Some(OsStr::new("versions")))
        .and_then(Path::parent)
        && has_pre_launcher_layout(old)?
    {
        return Err(pre_launcher(old));
    }
    let label = directory
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or_default();
    standalone(&executable, &metadata, label, target)
        .map(|_| ())
        .map_err(|reason| unknown(&executable, reason))
}

#[derive(Deserialize)]
pub(crate) struct BuildRecord {
    pub(crate) commit: String,
    pub(crate) hirsel_sha256: Digest,
}

fn standalone(
    executable: &Path,
    executable_metadata: &Metadata,
    version: &str,
    target: &str,
) -> std::result::Result<Digest, String> {
    let directory = executable
        .parent()
        .ok_or("executable has no toolchain directory")?;
    let receipt = crate::startup::observed(executable, version, target)
        .map_err(|e| e.detail)?
        .ok_or("executable is outside a launcher generation")?;
    let record: BuildRecord = read_record(&directory.join("hirsel-build.json"), false)
        .map_err(|_| "missing or invalid local build record")?;
    let found = executable.symlink_metadata().map_err(|e| e.to_string())?;
    if !valid_hex(&record.commit, 40)
        || !found.is_file()
        || found.uid() != rustix::process::geteuid().as_raw()
        || found.mode() & 0o022 != 0
        || found.dev() != executable_metadata.dev()
        || found.ino() != executable_metadata.ino()
    {
        return Err("running compiler differs from its managed generation".into());
    }
    Ok(receipt.archive_sha256)
}

pub(crate) fn validate_receipt(
    receipt: &Receipt,
    id: &str,
    prefix: &Path,
    version: &str,
    target: &str,
) -> std::result::Result<(), String> {
    if receipt.v != 1
        || receipt.product != "hirsel"
        || receipt.install_id != id
        || receipt.method != "standalone"
        || receipt.version != version
        || receipt.target != target
        || receipt.prefix.as_os_str() != prefix.as_os_str()
        || !matches!(
            receipt.installed_by.as_str(),
            "install.sh" | "hirsel upgrade" | "hirsel toolchain"
        )
    {
        return Err(
            "installer receipt does not bind this installation, generation and host".into(),
        );
    }
    Ok(())
}

pub(crate) fn valid_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

pub(crate) fn read_record<T: DeserializeOwned>(path: &Path, require_owner: bool) -> io::Result<T> {
    let fd = open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    )?;
    let file = File::from(fd);
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.len() > RECORD_LIMIT
        || require_owner
            && (meta.uid() != rustix::process::geteuid().as_raw() || meta.mode() & 0o022 != 0)
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    file.take(RECORD_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > RECORD_LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

pub(crate) fn forbidden_prefix(prefix: &Path) -> bool {
    !prefix.is_absolute()
        || prefix.parent().is_none()
        || hirsel_config_schema::dirs::home()
            .and_then(|home| fs::canonicalize(home).ok())
            .as_deref()
            == Some(prefix)
        || [
            "/usr",
            "/System",
            "/nix",
            "/opt/homebrew",
            "/bin",
            "/lib",
            "/etc",
        ]
        .iter()
        .any(|root| prefix.starts_with(root))
        || prefix
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .any(|byte| byte.is_ascii_control() || *byte == b':')
}

pub(crate) fn unknown(path: &Path, detail: String) -> Failure {
    let path = display_path(path);
    Failure {
        next: vec!["hirsel version --json".into(),
            "curl -fsSL https://hirsel.ai/install.sh | env HIRSEL_INSTALL_DIR=\"$HOME/.hirsel-standalone\" sh".into()],
        ..Failure::new(Code::UnownedPrefix, format!("{path}: {detail}"))
    }
}

pub(crate) fn install_command(prefix: &Path) -> String {
    format!(
        "curl -fsSL https://hirsel.ai/install.sh | env HIRSEL_INSTALL_DIR={} sh",
        shell_quote(&display_path(prefix))
    )
}

pub(crate) fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

pub fn display_path(path: &Path) -> String {
    match path.to_str() {
        Some(text) if !text.chars().any(char::is_control) => text.into(),
        _ => path
            .as_os_str()
            .as_encoded_bytes()
            .escape_ascii()
            .to_string(),
    }
}
