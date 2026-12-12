//! Cold streaming inputs and read-only validation map for Place module assembly.
use super::*;

pub(super) enum ColdBytes {
    Raw(Arc<dyn AsRef<[u8]> + Send + Sync>),
    Entry(crate::store::Entry),
    Read(Vec<u8>),
}

impl AsRef<[u8]> for ColdBytes {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Raw(bytes) => bytes.as_ref().as_ref(),
            Self::Entry(entry) => entry.as_ref(),
            Self::Read(bytes) => bytes,
        }
    }
}

pub(super) enum ColdInput {
    Raw(Arc<dyn AsRef<[u8]> + Send + Sync>, bool),
    Blob(crate::store::Bare),
    Prepared(crate::native::object_product::LinkRange),
}

impl ColdInput {
    pub(super) fn from_place_member(member: place_objects::PlaceMember) -> Self {
        match member {
            place_objects::PlaceMember::Loaded(loaded) => Self::Raw(loaded.raw_bytes(), true),
            place_objects::PlaceMember::Blob(bare) => Self::Blob(bare),
        }
    }
}

pub(super) enum PlaceInputs {
    Cold(Vec<ColdInput>),
    Members(Vec<place_objects::PlaceMember>),
}
