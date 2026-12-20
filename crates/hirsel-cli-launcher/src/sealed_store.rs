use base64::{Engine as _, engine::general_purpose::STANDARD};
use hirsel_core_net::host_envelope::{self as envelope, Key, PrivateBytes};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
#[path = "host/sealing.rs"]
mod host_key;
use host_key::Credential;

pub(crate) const FLEET_WORKER: &str = "fleet_bucket";
pub(crate) const FLEET_CONTROL: &str = "fleet_control_write";
pub(crate) const STORE_BACKUP_PREFIX: &str = "store_backup_";
pub(crate) const STORE_BACKUP_CHECKPOINT: &str = "store_backup_checkpoint";
pub(crate) const STORE_BACKUP_OPENER_PREFIX: &str = "store_backup_opener_";
pub(crate) const STORE_BACKUP_CHECKPOINT_LEN: usize = 48;
pub(crate) const STORE_BACKUP_OPENER_LEN: usize = 64;

pub(crate) fn store_backup_opener_name(epoch: u64) -> String {
    format!("{STORE_BACKUP_OPENER_PREFIX}{epoch}")
}

pub(crate) fn is_store_backup_reserved(name: &str) -> bool {
    name.starts_with(STORE_BACKUP_PREFIX)
}

pub(crate) fn is_host_reserved(name: &str) -> bool {
    matches!(name, FLEET_WORKER | FLEET_CONTROL) || is_store_backup_reserved(name)
}

#[derive(Debug)]
pub(crate) struct HostSealRefused(Option<String>);

impl std::fmt::Display for HostSealRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Some(detail) => write!(f, "HostSealRefused: {detail}"),
            None => f.write_str("HostSealRefused"),
        }
    }
}
impl std::error::Error for HostSealRefused {}
pub fn refused() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, HostSealRefused(None))
}
pub(crate) fn refused_detail(detail: String) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        HostSealRefused(Some(detail)),
    )
}
pub(crate) fn is_refused(err: &io::Error) -> bool {
    err.get_ref()
        .is_some_and(|inner| inner.is::<HostSealRefused>())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Host {
    recipient: Key,
    recovery: Key,
    escrow: Vec<u8>,
    credential: Credential,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Value {
    generation: u64,
    blob: String,
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<T> {
    serde_json::from_reader(File::open(path)?).map_err(|_| refused())
}

impl Host {
    fn open(&self, config: Option<&Path>) -> io::Result<PrivateBytes> {
        let root = self.credential.open(config)?;
        if public(&root)? != self.recipient {
            return Err(refused());
        }
        Ok(root)
    }
}

pub fn public(root: &[u8]) -> io::Result<Key> {
    envelope::public(&envelope::derive(root, b"secret recipient")).map_err(|_| refused())
}

pub struct Vault {
    dir: PathBuf,
    config: Option<PathBuf>,
}

impl Vault {
    pub fn at(state: &Path) -> Self {
        Self {
            dir: state.join("sealed"),
            config: state
                .canonicalize()
                .ok()
                .filter(|path| path == Path::new(crate::launcher::up::STATE))
                .map(|_| PathBuf::from(crate::launcher::up::KEY_CONFIG)),
        }
    }
    fn host(&self) -> io::Result<Host> {
        read(&self.dir.join("host"))
    }
    pub(crate) fn check_host(&self) -> io::Result<()> {
        self.host()?.open(self.config.as_deref()).map(drop)
    }

    fn path(&self, name: &str) -> io::Result<PathBuf> {
        validate(name)?;
        Ok(self.dir.join("values").join(name))
    }
    fn open_value(root: &[u8], name: &str, value: &Value) -> io::Result<PrivateBytes> {
        let blob = STANDARD.decode(&value.blob).map_err(|_| refused())?;
        envelope::decrypt(
            &envelope::derive(root, b"secret recipient"),
            &purpose(name, value.generation),
            &blob,
        )
        .map_err(|_| refused())
    }
    pub fn resolve(&self, name: &str) -> io::Result<PrivateBytes> {
        let path = self.path(name)?;
        Self::open_value(
            &self.host()?.open(self.config.as_deref())?,
            name,
            &read(&path)?,
        )
    }
}

pub(crate) fn edge_number(name: &str) -> Option<u32> {
    let n: u32 = name.strip_prefix("edge.")?.parse().ok()?;
    (name == format!("edge.{n}")).then_some(n)
}

fn validate(name: &str) -> io::Result<()> {
    if !hirsel_core_net::SecretSource::valid_sealed_name(name) && edge_number(name).is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid sealed name",
        ));
    }
    Ok(())
}
fn purpose(name: &str, generation: u64) -> String {
    format!("secret {name} generation {generation}")
}
