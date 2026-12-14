//! Partition responses: what a remote build's compiler produced for one
//! partition key, published by the builder and read back by the caller.
//!
//! A response is opaque bytes. It travels as blobs of at most
//! `host.remote.blob_bytes`, each named by its SHA-256, and one record under
//! the key's record name ([`name`]) holding the response's length and its
//! blobs' names in order. Both are ordinary entries of the builder's signed
//! packs, in its own origin. Only a `trusted` builder's record is read, and a
//! tester's or checker's key cannot publish one. A batch is published at
//! once: every pack is written before one catalog update lists them all, so
//! a batch that fails is not discoverable in part.
use super::depot::{CatalogBase, Depot};
use super::upload::Offer;
use super::{Kind, Remote, Signer, build};
use crate::store::hpack;
use crate::store::{Store, kind};
use hirsel_core_ids::ContentHash;
use std::collections::BTreeSet;
use std::io;
use std::sync::Arc;

/// The record name of the response for the partition `key`, apart from
/// every object, instance and verdict key.
pub(super) fn name(key: ContentHash) -> ContentHash {
    ContentHash::of_parts("hirsel.remote-partition.v1", [&key.0[..]])
}

pub(super) struct Record {
    len: u64,
    pub(super) parts: Vec<ContentHash>,
}

impl Record {
    pub(super) fn parse(payload: &[u8]) -> Option<Self> {
        let (len, names) = payload.split_first_chunk::<8>()?;
        let len = u64::from_le_bytes(*len);
        if !names.len().is_multiple_of(32) {
            return None;
        }
        let parts: Vec<ContentHash> = names
            .chunks_exact(32)
            .map(|name| ContentHash(name.try_into().expect("32 bytes")))
            .collect();
        (parts.is_empty() == (len == 0) && len >= parts.len() as u64).then_some(Self { len, parts })
    }

    fn encode(&self) -> Vec<u8> {
        let mut payload = Vec::with_capacity(8 + 32 * self.parts.len());
        payload.extend_from_slice(&self.len.to_le_bytes());
        for part in &self.parts {
            payload.extend_from_slice(&part.0);
        }
        payload
    }
}

fn stage(staging: &Store, name: ContentHash, response: &[u8], bound: u64) -> io::Result<()> {
    let size = usize::try_from(bound).unwrap_or(usize::MAX);
    let parts = response
        .chunks(size)
        .map(|part| staging.put_blob(part).map(|bare| bare.address))
        .collect::<io::Result<Vec<_>>>()?;
    let record = Record {
        len: response.len() as u64,
        parts,
    };
    staging.put_keyed(name, &record.encode())?;
    staging.commit()
}

impl Remote {
    /// Send this session's partition misses to `executor`. A remote build
    /// reads one builder, the only key in `trusted`, in the main namespace.
    pub fn set_executor(&self, executor: Arc<dyn build::Executor>) -> io::Result<()> {
        let invalid = |message: &str| io::Error::new(io::ErrorKind::InvalidInput, message);
        if self.trusted.len() != 1 {
            return Err(invalid(
                "a remote build needs exactly one key in trusted: its builder's",
            ));
        }
        if self.roots.len() != 1 {
            return Err(invalid(
                "a remote build reads the main namespace alone; remove namespace",
            ));
        }
        self.executor.set(executor).map_err(|_| {
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "this session already has a remote builder",
            )
        })
    }

    pub fn executor(&self) -> Option<&dyn build::Executor> {
        self.executor.get().map(|executor| &**executor)
    }

    /// Read the depot again, so a lookup finds what a builder published
    /// after this session's earlier misses. Fails when a trusted builder's
    /// catalog, or the index of a pack it lists, could not be read.
    pub(crate) fn refresh_partitions(&self) -> io::Result<()> {
        let mut depot = self.depot.lock().unwrap();
        let opened = Arc::new(Depot::open(self, &self.listed())?);
        let reached = self.trusted.iter().all(|builder| opened.reached(builder));
        *depot = Some(opened);
        match reached {
            true => Ok(()),
            false => Err(io::Error::other(
                "the depot could not be read again: a trusted builder's catalog or pack index is unreachable",
            )),
        }
    }

    /// The response a `trusted` builder published for the partition `key`,
    /// kept in `store` (the record under the builder's origin, its blobs in
    /// `store`'s own) or received into it. A result built from it rests on
    /// that builder, whether it was kept or received.
    pub(crate) fn partition(&self, store: &Store, key: ContentHash) -> io::Result<Option<Vec<u8>>> {
        let Some((_, payload)) = self.record(store, Kind::Partition, name(key))? else {
            return Ok(None);
        };
        let invalid = |message| io::Error::new(io::ErrorKind::InvalidData, message);
        let record =
            Record::parse(&payload).ok_or_else(|| invalid("unreadable partition record"))?;
        if record.len > self.policy.work_bytes.min(build::RESULT as u64)
            || payload.len() as u64 > self.policy.record_bytes
        {
            return Err(invalid("partition exceeds the receive limit"));
        }
        let mut response = Vec::with_capacity(record.len as usize);
        for part in record.parts {
            let bytes = store
                .entry(kind::BLOB, part)?
                .ok_or_else(|| invalid("a partition record names a blob the store lacks"))?;
            if bytes.len() as u64 > self.policy.blob_bytes
                || bytes.len() > record.len as usize - response.len()
            {
                return Err(invalid("partition blob exceeds its limit"));
            }
            response.extend_from_slice(&bytes);
        }
        if response.len() as u64 != record.len {
            return Err(invalid(
                "a partition record's length differs from its blobs'",
            ));
        }
        Ok(Some(response))
    }

    /// Publish `records`, each a partition key and the response this host's
    /// compiler produced for it, signed by this session's key as a builder
    /// in the main namespace. Returns once the depot's catalog lists every
    /// response. A response already listed is not written again. A key
    /// listed twice, a response over `host.remote.record_bytes` or
    /// `work_bytes`, or a refused or interrupted write fails the batch
    /// before the catalog lists any of it.
    pub(super) fn publish_partitions(
        &self,
        records: Vec<(ContentHash, Vec<u8>)>,
    ) -> io::Result<()> {
        let signer = self.builder_signer()?;
        let mut keys = BTreeSet::new();
        if let Some((key, _)) = records.iter().find(|(key, _)| !keys.insert(*key)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("partition {key} is listed twice"),
            ));
        }
        if records.is_empty() {
            return Ok(());
        }
        let staged = tempfile::tempdir()?;
        let staging = Store::cas(staged.path())?;
        let mut names = Vec::with_capacity(records.len());
        for (key, response) in records {
            if response.len() as u64 > self.policy.work_bytes.min(build::RESULT as u64) {
                return Err(io::Error::other(
                    "partition exceeds host.remote.work_bytes or the result limit",
                ));
            }
            stage(&staging, name(key), &response, self.policy.blob_bytes)?;
            names.push(key);
        }
        let builder = &signer.builder;
        let depot = Depot::open_write_root(self, std::slice::from_ref(builder))?;
        let catalog = depot.catalog(builder);
        if matches!(catalog.base, CatalogBase::Unavailable) {
            return Err(io::Error::other("the depot's catalog is unavailable"));
        }
        let mut units = Vec::new();
        for key in names {
            if depot.holds(builder, kind::RECORD, name(key), |o| *o == hpack::LOCAL) {
                continue;
            }
            let offer = Offer::Record(Kind::Partition, staging.clone(), name(key));
            units.push(self.unit(offer, &depot).ok_or_else(|| {
                io::Error::other(format!(
                    "partition {key}'s response exceeds host.remote.record_bytes or work_bytes"
                ))
            })?);
        }
        if units.is_empty() {
            return Ok(());
        }
        let packs = self.write_packs(signer, units)?;
        self.list(signer, catalog, &packs)?;
        *self.depot.lock().unwrap() = None;
        Ok(())
    }

    fn builder_signer(&self) -> io::Result<&Signer> {
        let denied = |message: &str| io::Error::new(io::ErrorKind::PermissionDenied, message);
        let signer = (self.signer.as_ref())
            .ok_or_else(|| denied("publishing partitions needs a signing_key"))?;
        let id = signer.builder.id;
        if self.tester(&signer.builder) || self.checkers.iter().any(|c| c.id == id) {
            return Err(denied(
                "a tester's or checker's key cannot publish partitions",
            ));
        }
        if self.roots.len() != 1 {
            return Err(denied(
                "partitions are published to the main namespace alone; remove namespace",
            ));
        }
        if !self.endpoint.writable() {
            return Err(denied("the depot refused this session's writes"));
        }
        Ok(signer)
    }
}

#[cfg(test)]
#[path = "remote_partitions_tests.rs"]
mod tests;
