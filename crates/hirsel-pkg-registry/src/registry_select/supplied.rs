use super::*;
use crate::registry_verify::{Error, notes::Log};

pub(super) fn read(
    objects: &BTreeMap<String, Vec<u8>>,
    log: &str,
    path: &str,
) -> Result<Vec<u8>, Error> {
    objects
        .get(&format!("{log}/{path}"))
        .cloned()
        .ok_or(Error::MissingObject)
}

impl Registry {
    pub fn from_proofs(
        store: &PackageSources,
        now: u64,
        proofs: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
    ) -> Result<Self, Failure> {
        if store.content().is_none() {
            return Err("registry proofs require supplied content".into());
        }
        let mut registry = Self::at(store, now);
        for (name, objects) in proofs {
            let route = store.registry().routes()?.for_name(&name)?;
            let origin = route.origin().clone();
            if registry.logs.contains_key(&origin) {
                return Err(format!("duplicate registry proof for {origin}").into());
            }
            if route.preview() {
                return Err(
                    "--offline cannot verify checkpoint freshness for preview (quorum 0)".into(),
                );
            }
            let head = |log: Log| -> Result<Checkpoint, Error> {
                let previous = objects
                    .get(&format!("{}/previous", log.prefix()))
                    .map(|note| route.trust(log).authenticate(note))
                    .transpose()?;
                route.trust(log).accept(
                    &read(&objects, log.prefix(), "checkpoint")?,
                    previous.as_ref(),
                    now,
                    |path| read(&objects, log.prefix(), path),
                )
            };
            let release = head(Log::Release)?;
            let status = head(Log::Status)?;
            let mut statuses = StatusReplay::default();
            statuses.advance(
                &status,
                now,
                |path| read(&objects, "status", path),
                route.legal_key(),
                |root, digest| {
                    let bytes = read(&objects, "evidence", &hirsel_core_ids::hex::encode(&digest))
                        .map_err(|_| Error::MissingEvidence)?;
                    if bytes.len() > 1 << 20 {
                        return Err(Error::MissingEvidence);
                    }
                    Ok((
                        release.release_by_root(root, |path| read(&objects, "log", path))?,
                        bytes,
                    ))
                },
            )?;
            registry.logs.insert(
                origin.clone(),
                LogState {
                    release,
                    statuses: statuses.into(),
                },
            );
            registry.objects.insert(origin, objects);
        }
        Ok(registry)
    }
}
