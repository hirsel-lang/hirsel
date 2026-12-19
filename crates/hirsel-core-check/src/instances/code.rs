//! Canonical instance bodies and retained source sites. A reach walk needs
//! every body's identity and dependencies, while codegen only decodes the
//! bodies it actually emits.
use hirsel_core_ids::DefPath;
use hirsel_core_ir::Module;
use hirsel_core_ir::normal::{Annex, RetainedSites};
use hirsel_core_ir::source::SourcePositions;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::sync::Arc;

#[derive(Clone)]
pub struct BodyCode(pub(super) Arc<Storage>);

pub(super) enum Storage {
    Plain(Arc<[u8]>),
    Frame { bytes: Box<[u8]>, len: usize },
}

impl BodyCode {
    pub(super) fn new(bytes: Vec<u8>) -> Self {
        // Keep tiny bodies directly readable. For larger bodies, canonical
        // shape tables and instruction rows compress heavily at zstd level 1
        // across all modes (dev, check, link-batch, and one-shot tests).
        if bytes.len() >= 1024
            && let Ok(frame) = hirsel_zstd::encode(&bytes, 1)
            && frame.len() < (bytes.len() * 3) / 4
        {
            return Self(Arc::new(Storage::Frame {
                bytes: frame.into_boxed_slice(),
                len: bytes.len(),
            }));
        }
        Self::from(Arc::<[u8]>::from(bytes))
    }

    pub fn len(&self) -> usize {
        match &*self.0 {
            Storage::Plain(bytes) => bytes.len(),
            Storage::Frame { len, .. } => *len,
        }
    }

    pub fn bytes(&self) -> Cow<'_, [u8]> {
        match &*self.0 {
            Storage::Plain(bytes) => Cow::Borrowed(bytes),
            Storage::Frame { bytes, len } => {
                Cow::Owned(hirsel_zstd::decode_bounded(bytes, *len).expect("local instance frame"))
            }
        }
    }

    pub fn shared(&self) -> Arc<[u8]> {
        match &*self.0 {
            Storage::Plain(bytes) => Arc::clone(bytes),
            Storage::Frame { .. } => Arc::from(self.bytes().into_owned()),
        }
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn shares_storage(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl From<Arc<[u8]>> for BodyCode {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self(Arc::new(Storage::Plain(bytes)))
    }
}

/// Retained source anchors and debug bindings kept compact in memory while
/// remaining wire-compatible with [`RetainedSites`].
#[derive(Clone)]
pub struct CompactSites {
    items: Box<[DefPath]>,
    storage: SitesStorage,
}

#[derive(Clone)]
enum SitesStorage {
    Plain(RetainedSites),
    Reach(bytes::Bytes),
    Frame { bytes: Box<[u8]>, len: usize },
}

impl CompactSites {
    pub(crate) fn from_sites(sites: RetainedSites) -> Self {
        let items: Box<[DefPath]> = sites.items().to_vec().into_boxed_slice();
        let mut raw = Vec::new();
        let storage = if hirsel_core_ids::encoding::write_fixed_vec(&mut raw, &sites).is_ok()
            && raw.len() >= 512
            && let Ok(frame) = hirsel_zstd::encode(&raw, 1)
            && frame.len() < (raw.len() * 3) / 4
        {
            SitesStorage::Frame {
                bytes: frame.into_boxed_slice(),
                len: raw.len(),
            }
        } else {
            SitesStorage::Plain(sites)
        };
        Self { items, storage }
    }

    pub(crate) fn read_reach<'a>(
        record: &bytes::Bytes,
        input: &'a [u8],
    ) -> std::io::Result<(Self, &'a [u8])> {
        let (sites, rest) = hirsel_core_ids::encoding::read_compact_prefix::<RetainedSites>(input)?;
        let bytes = record.slice_ref(&input[..input.len() - rest.len()]);
        Ok((
            Self {
                items: sites.items().into(),
                storage: SitesStorage::Reach(bytes),
            },
            rest,
        ))
    }

    pub(crate) fn write_reach(&self, out: &mut Vec<u8>) -> std::io::Result<()> {
        if let SitesStorage::Reach(bytes) = &self.storage {
            crate::meter::trace::count("reach site records reused", 1);
            out.extend_from_slice(bytes);
            Ok(())
        } else {
            hirsel_core_ids::encoding::write_compact_vec(out, self)
        }
    }

    pub(crate) fn items(&self) -> &[DefPath] {
        &self.items
    }

    fn decode(&self) -> Cow<'_, RetainedSites> {
        match &self.storage {
            SitesStorage::Plain(sites) => Cow::Borrowed(sites),
            SitesStorage::Reach(bytes) => Cow::Owned(
                hirsel_core_ids::encoding::read_compact(bytes).expect("validated reach sites"),
            ),
            SitesStorage::Frame { bytes, len } => {
                let raw =
                    hirsel_zstd::decode_bounded(bytes, *len).expect("local retained sites frame");
                let sites = hirsel_core_ids::encoding::read_fixed::<RetainedSites>(&raw)
                    .expect("local retained sites encoding");
                Cow::Owned(sites)
            }
        }
    }

    pub fn anchored_items(&self) -> Vec<DefPath> {
        self.decode().anchored_items()
    }

    pub fn annex(&self, sources: &SourcePositions<'_>) -> Annex {
        self.decode().annex(sources)
    }

    pub(crate) fn restore(&self, bytes: &[u8]) -> Module {
        self.decode().restore(bytes)
    }
}

impl Serialize for CompactSites {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.decode().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for CompactSites {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        RetainedSites::deserialize(deserializer).map(Self::from_sites)
    }
}
