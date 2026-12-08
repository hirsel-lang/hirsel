//! Canonical instance bodies. A dev reach walk needs every body's identity and
//! dependencies, but publication only reads the bytes of the packs it rebuilds.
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
        // Keep small bodies directly readable. For larger dev bodies, the
        // shape tables and instruction rows compress well even without pooling.
        if crate::working_sets::building_dev()
            && bytes.len() >= 4096
            && let Ok(frame) = hirsel_zstd::encode(&bytes, 1)
            && frame.len() < bytes.len() / 2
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

    pub(crate) fn shared(&self) -> Arc<[u8]> {
        match &*self.0 {
            Storage::Plain(bytes) => Arc::clone(bytes),
            Storage::Frame { .. } => Arc::from(self.bytes().into_owned()),
        }
    }
}

impl From<Arc<[u8]>> for BodyCode {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self(Arc::new(Storage::Plain(bytes)))
    }
}
