use crate::Sha256Digest;

#[derive(Clone, Debug)]
pub struct ForeignArchiveCapture {
    pub path: String,
    pub pin: Sha256Digest,
    pub system: Vec<String>,
    pub bytes: std::sync::Arc<[u8]>,
}

#[derive(Clone, Debug)]
pub enum ForeignCode {
    Native {
        thread: crate::ForeignThread,
        archives: std::collections::BTreeMap<String, ForeignArchiveCapture>,
    },
    Wasm {
        binding: crate::WasmBinding,
        module: ForeignArchiveCapture,
        imports: std::collections::BTreeMap<String, Vec<String>>,
    },
}

#[derive(Clone, Debug)]
pub struct ForeignModuleCapture {
    pub symbols: String,
    pub code: ForeignCode,
}

impl ForeignModuleCapture {
    pub fn archives(&self) -> Option<&std::collections::BTreeMap<String, ForeignArchiveCapture>> {
        match &self.code {
            ForeignCode::Native { archives, .. } => Some(archives),
            ForeignCode::Wasm { .. } => None,
        }
    }
}
