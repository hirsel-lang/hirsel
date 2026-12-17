use super::*;

impl Store {
    pub fn overlay(&self) -> Self {
        Self {
            records: Some(Arc::new(check_records::Records::new())),
            overlay: true,
            ..self.clone()
        }
    }

    pub fn overlay_damaged(&self) -> bool {
        self.overlay
            && self
                .records
                .as_ref()
                .is_some_and(|records| records.damaged())
    }

    #[cfg(any(test, feature = "test-internals"))]
    pub fn pack_listings(&self) -> usize {
        self.own
            .as_ref()
            .unwrap()
            .with(|packs| Ok(packs.listings()))
            .unwrap()
    }

    /// Start a batch of reproducible, immutable record probes. Refresh once
    /// on the next lookup even when another handle already holds the packs.
    /// Local commits invalidate the listing and pending writes remain visible.
    pub fn begin_derived_reads(&self) -> io::Result<()> {
        if let Some(own) = &self.own {
            own.with(|packs| {
                packs.relist();
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Probe an optional derivation in the batch's listing. A concurrent
    /// publisher after the listing can only cause redundant computation.
    /// Selections, mutable records, and dependencies of hits (e.g. blobs)
    /// must still use the ordinary read paths.
    pub fn get_derived(&self, key: ContentHash) -> io::Result<Option<Entry>> {
        crate::meter::law_report::store_read(|| self.read_entry(kind::RECORD, key, true))
    }

    pub fn entry(&self, kind: u8, key: ContentHash) -> io::Result<Option<Entry>> {
        self.read_entry(kind, key, false)
    }

    fn read_entry(&self, kind: u8, key: ContentHash, derived: bool) -> io::Result<Option<Entry>> {
        if let Some(records) = &self.records {
            let entry = records.read((kind, key.0))?.map(Entry::Pending);
            if entry.is_some() || !self.overlay {
                return Ok(entry);
            }
        }
        // A shipped image writes its entries at the product's local origin.
        // Only the user's side is namespaced by the image identity.
        let mut entry = self.shipped_entry(kind, key)?;
        if entry.is_none()
            && let Some(own) = &self.own
        {
            entry = own.with(|packs| {
                if derived {
                    packs.get_derived(key.0, self.origin, !self.overlay)
                } else {
                    packs.get_forwarding((kind, key.0), self.origin, !self.overlay)
                }
            })?;
        }
        if let Some(Image::Package(reader)) = &self.image
            && kind == kind::IR
            && let Some(range) = entry.take()
        {
            entry = reader.expand(range, |hash| {
                Ok(self
                    .entry(kind::FRAME, hash)?
                    .filter(|frame| ContentHash::of_bytes(frame) == hash))
            })?;
        }
        if let Some(found) = &entry {
            crate::meter::count(crate::meter::Count::FilesOpened, 1);
            crate::meter::cache::record(crate::meter::cache::CacheCount::StoreLocalHit, 1);
            crate::meter::cache::record(
                crate::meter::cache::CacheCount::LocalBytesRead,
                found.len() as u64,
            );
        } else {
            crate::meter::cache::record(crate::meter::cache::CacheCount::StoreLocalMiss, 1);
        }
        Ok(entry)
    }
    pub fn has_entry(&self, kind: u8, key: ContentHash) -> io::Result<bool> {
        if let Some(records) = &self.records {
            let present = records.contains((kind, key.0));
            if present || !self.overlay {
                return Ok(present);
            }
        }
        if let Some(shipped) = &self.shipped
            && shipped.contains(kind, key)?
        {
            return Ok(true);
        }
        if let Some(own) = &self.own {
            return own.with(|packs| packs.has_entry((kind, key.0), self.origin));
        }
        Ok(false)
    }
    pub fn get_current_bounded(
        &self,
        key: ContentHash,
        payload_limit: u64,
    ) -> io::Result<Option<Vec<u8>>> {
        let local = if self.overlay {
            self.overlay_record(key)?
        } else {
            None
        };
        let entry = match (local, &self.own) {
            (Some(entry), _) => Some(entry),
            (None, Some(own)) => own.with(|packs| {
                packs.get_current((kind::RECORD, key.0), self.origin, !self.overlay)
            })?,
            (None, None) => return self.get_bounded(key, payload_limit),
        };
        if let Some(found) = &entry {
            crate::meter::cache::record(crate::meter::cache::CacheCount::StoreLocalHit, 1);
            crate::meter::cache::record(
                crate::meter::cache::CacheCount::LocalBytesRead,
                found.len() as u64,
            );
        } else {
            crate::meter::cache::record(crate::meter::cache::CacheCount::StoreLocalMiss, 1);
        }
        Ok(entry
            .filter(|bytes| bytes.as_ref().len() as u64 <= payload_limit)
            .map(|bytes| bytes.as_ref().to_vec()))
    }
    fn overlay_record(&self, key: ContentHash) -> io::Result<Option<Entry>> {
        if let Some(records) = &self.records
            && let Some(bytes) = records.read((kind::RECORD, key.0))?
        {
            return Ok(Some(Entry::Pending(bytes)));
        }
        self.shipped_entry(kind::RECORD, key)
    }
}
