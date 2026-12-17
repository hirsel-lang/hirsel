//! Preserve the exact pinned issuer request before issue and its receipt before dispatch.
use super::{AppConsentEdit, AppGrant, AppSelection, Ask, Error, Wire, hex};
use hirsel_cli_launcher::operator_cli::receipt::{operations_dir, persist};
use hirsel_sdk::app::{Id, Intent, Journal, Record};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

type Call = Intent<AppGrant, AppSelection>;

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    let f = match std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let m = f.metadata()?;
    if !m.is_file()
        || m.uid() != hirsel_cli_launcher::operator::operator_uid()
        || m.mode() & 0o077 != 0
    {
        return Err(io::Error::other(
            "expected a private application call record",
        ));
    }
    Ok(Some(serde_json::from_reader(f)?))
}

fn keep<T: serde::Serialize + serde::de::DeserializeOwned + Eq>(
    path: &Path,
    value: &T,
) -> io::Result<()> {
    match persist(path, value) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            if read::<T>(path)?.as_ref() != Some(value) {
                return Err(io::Error::other("conflicting App operation"));
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}

pub(super) struct Calls {
    dir: PathBuf,
    authority: u128,
}

impl Calls {
    pub(super) fn open(authority: u128) -> Result<Self, Error> {
        Ok(Self::at(operations_dir()?, authority))
    }
    pub(super) fn at(dir: PathBuf, authority: u128) -> Self {
        Self { dir, authority }
    }
    fn path(&self, id: Id) -> PathBuf {
        self.dir.join(format!(
            "call-{:032x}-{}.json",
            self.authority,
            hex::encode(&id)
        ))
    }
    pub(super) fn consent(&self, id: Id) -> Result<Option<(AppGrant, AppConsentEdit)>, Error> {
        let Some((saved, record)) = read::<(Id, String)>(&self.path(id).with_extension("consent"))?
        else {
            return Ok(None);
        };
        let bytes = hex::decode(&record).ok_or("damaged App consent")?;
        match Ask::decode(&bytes)? {
            Ask::AppConsentEdit(grant, edit)
                if saved == id
                    && edit.expected == 0
                    && edit.edit.len() == 16
                    && edit.set.len() == 16 =>
            {
                Ok(Some((grant, edit)))
            }
            _ => Err("damaged App consent".into()),
        }
    }
    pub(super) fn save_consent(
        &self,
        id: Id,
        grant: &AppGrant,
        edit: &AppConsentEdit,
    ) -> Result<(), Error> {
        let ask = Ask::AppConsentEdit(grant.clone(), edit.clone());
        persist(
            &self.path(id).with_extension("consent"),
            &(id, hex::encode(&ask.encode())),
        )?;
        Ok(())
    }
    fn saved(&self, id: Id) -> Result<Option<Call>, Error> {
        let Some(record) = read::<String>(&self.path(id))? else {
            return Ok(None);
        };
        let bytes = hex::decode(&record).ok_or("damaged App operation")?;
        match Ask::decode(&bytes)? {
            Ask::AppIssue(grant, op, selection, args) if op == id => Ok(Some(Intent {
                grant,
                selection,
                args,
            })),
            _ => Err("damaged App operation".into()),
        }
    }
    pub(super) fn resume(
        &self,
        id: Id,
        selection: &AppSelection,
    ) -> Result<Option<AppGrant>, Error> {
        match self.saved(id)? {
            None => Ok(None),
            Some(call) if &call.selection == selection => Ok(Some(call.grant)),
            Some(_) => {
                Err("ConflictClass: application operation belongs to a different selection".into())
            }
        }
    }
}

impl Journal<AppGrant, AppSelection> for Calls {
    type Error = Error;
    fn begin(
        &mut self,
        operation: Id,
        intent: &Call,
    ) -> Result<Record<AppGrant, AppSelection>, Error> {
        let path = self.path(operation);
        let ask = Ask::AppIssue(
            intent.grant.clone(),
            operation.to_vec(),
            intent.selection.clone(),
            intent.args.clone(),
        );
        let intent = match persist(&path, &hex::encode(&ask.encode())) {
            Ok(()) => intent.clone(),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => self
                .saved(operation)?
                .ok_or("missing persisted App operation")?,
            Err(e) => return Err(e.into()),
        };
        Ok(Record {
            intent,
            request: read(&path.with_extension("issued"))?,
        })
    }
    fn issued(&mut self, operation: Id, request: Id) -> Result<(), Error> {
        keep(&self.path(operation).with_extension("issued"), &request)?;
        Ok(())
    }
}
