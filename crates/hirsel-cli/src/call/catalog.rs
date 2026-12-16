use super::{Error, Schema, Url};
pub(super) use hirsel_sdk::EntryKind as Kind;
use hirsel_sdk::{Disclosure, ExportKey, Recovery, Retention, SlotKind, check_export_keys};
use serde::Deserialize;
use std::time::Duration;

#[derive(Deserialize)]
pub(super) struct Catalog {
    version: u32,
    pub launch: Launch,
    pub entries: Vec<Entry>,
}

#[derive(Deserialize)]
pub(super) struct Launch {
    pub digest: Vec<u8>,
    pub target: String,
    pub n_place: String,
}

#[derive(Deserialize)]
pub(super) struct Entry {
    #[serde(flatten)]
    pub key: ExportKey,
    pub kind: Kind,
    pub identity: Vec<u8>,
    pub args: Schema,
    pub result: Schema,
    pub args_fp: String,
    pub result_fp: String,
    pub recovery: Option<Recovery>,
    pub slots: Vec<Slot>,
    pub retention: Option<Retention>,
    pub room: Option<Room>,
    pub event: Option<Event>,
}

impl Entry {
    pub fn path(&self) -> String {
        self.key.to_string()
    }
}

#[derive(Deserialize)]
pub(super) struct Slot {
    pub name: String,
    pub kind: SlotKind,
    pub disclosure: Disclosure,
    pub key: Schema,
    pub value: Schema,
}

#[derive(Deserialize)]
pub(super) struct Room {
    pub state: Schema,
    pub message: Schema,
}

#[derive(Deserialize)]
pub(super) struct Event {
    pub payload: Schema,
}

impl Catalog {
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        let catalog: Self = serde_json::from_slice(bytes)?;
        if catalog.version != 2 {
            return Err(format!("unsupported Place manifest version {}", catalog.version).into());
        }
        check_export_keys(
            catalog
                .entries
                .iter()
                .map(|entry| (&entry.key, entry.identity.as_slice())),
        )?;
        for entry in &catalog.entries {
            if entry.key != ExportKey::from_identity(&entry.identity)? {
                return Err(format!(
                    "Malformed: manifest key {} does not match its entry identity",
                    entry.key
                )
                .into());
            }
        }
        Ok(catalog)
    }

    pub fn select(&self, name: &str) -> Result<&Entry, Error> {
        let key: ExportKey = name.parse()?;
        self.entries
            .iter()
            .find(|entry| entry.key == key)
            .ok_or_else(|| format!("the Place has no entry `{name}`; use --list").into())
    }

    pub fn fetch(url: &Url, timeout: Duration) -> Result<Self, Error> {
        let agent = hirsel_http::place_catalog_agent(timeout, url.secure())?;
        let endpoint = url.manifest();
        let mut reply = agent
            .get(&endpoint)
            .call()
            .map_err(|err| format!("fetch Place manifest at {endpoint}: {err}"))?;
        let bytes = reply
            .body_mut()
            .with_config()
            .limit(super::MESSAGE_LIMIT as u64)
            .read_to_vec()?;
        Self::read(&bytes)
    }
}

pub(crate) mod url {
    use super::Error;
    use hirsel_client::live::Address;

    pub(crate) const MESSAGE_LIMIT_MIB: usize = 64;
    pub(crate) const MESSAGE_LIMIT: usize = MESSAGE_LIMIT_MIB << 20;

    #[derive(Debug)]
    pub(crate) struct Url {
        secure: bool,
        host: String,
        port: u16,
        path: String,
        manifest: String,
    }

    impl Url {
        pub(crate) fn manifest(&self) -> String {
            self.manifest.clone()
        }

        pub(crate) fn secure(&self) -> bool {
            self.secure
        }

        pub(crate) fn address(&self) -> Address {
            Address {
                host: self.host.clone(),
                port: self.port,
                path: self.path.clone(),
            }
        }

        pub(crate) fn parse(text: &str) -> Result<Self, Error> {
            let reply = hirsel_core_eval::validate::run_program(
                "hirsel.place-url.v1",
                include_bytes!(concat!("../../place-url.", "ir")),
                include_bytes!(concat!("../../place-url.", "digest")),
                text.as_bytes().to_vec(),
            )?;
            let bad = || Error::from("malformed place-url reply");
            let (&status, rest) = reply.split_first().ok_or_else(bad)?;
            if status == 1 {
                return Err(String::from_utf8_lossy(rest).into_owned().into());
            }
            if status != 0 || rest.len() < 3 || rest[0] > 1 {
                return Err(bad());
            }
            let (secure, port, mut at) = (rest[0] == 1, u16::from_le_bytes([rest[1], rest[2]]), 3);
            let mut take_str = || -> Result<String, Error> {
                let len = u64::from_le_bytes(rest.get(at..at + 8).ok_or_else(bad)?.try_into()?);
                at += 8;
                let end = at + usize::try_from(len).map_err(|_| bad())?;
                let s = std::str::from_utf8(rest.get(at..end).ok_or_else(bad)?)?.to_owned();
                at = end;
                Ok(s)
            };
            let (host, path, manifest) = (take_str()?, take_str()?, take_str()?);
            if at != rest.len() {
                return Err(bad());
            }
            Ok(Self {
                secure,
                host,
                port,
                path,
                manifest,
            })
        }
    }
}
