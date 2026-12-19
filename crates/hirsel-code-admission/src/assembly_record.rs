//! The launcher's record of one admitted assembly.
use crate::code_store::CodeStore;
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::release_recipe::{ObjectRef, Recipe};
use serde::Serialize;

/// The launcher's record of one assembly (launch.md "Recording and replay"). It lists
/// the admitted recipe's encoded length and the admitting envelope's `decoded_bytes`, so a
/// later re-read or packed re-admission is bounded by what was admitted rather than by
/// the current envelope or the process allowance.
#[derive(Debug, Serialize)]
pub struct AssemblyRecord {
    pub identity: ContentHash,
    pub recipe: ContentHash,
    pub recipe_len: u64,
    pub decoded_bytes: u64,
    pub toolchain: ContentHash,
    pub link_closure: ContentHash,
    pub digest: ContentHash,
    pub recording: bool,
    pub packed: bool,
}

impl AssemblyRecord {
    pub const LEN: usize = 145;

    pub fn with_digest(
        recipe: ObjectRef,
        toolchain: ContentHash,
        link_closure: ContentHash,
        decoded_bytes: u64,
        digest: ContentHash,
        recording: bool,
    ) -> Self {
        let mut record = Self {
            identity: ContentHash([0; 32]),
            recipe: recipe.hash,
            recipe_len: recipe.len,
            decoded_bytes,
            toolchain,
            link_closure,
            digest,
            recording,
            packed: false,
        };
        record.identity = Self::key(&record.encode());
        record
    }

    pub fn new_packed(
        recipe: ObjectRef,
        toolchain: ContentHash,
        decoded_bytes: u64,
        module_bytes: &[u8],
    ) -> Self {
        let digest = hirsel_mod::digest(module_bytes);
        let mut record = Self {
            identity: ContentHash([0; 32]),
            recipe: recipe.hash,
            recipe_len: recipe.len,
            decoded_bytes,
            toolchain,
            link_closure: ContentHash::default(),
            digest,
            recording: false,
            packed: true,
        };
        record.identity = Self::key(&record.encode());
        record
    }

    pub fn encode(&self) -> [u8; Self::LEN] {
        let mut bytes = [0; Self::LEN];
        bytes[..32].copy_from_slice(&self.recipe.0);
        bytes[32..64].copy_from_slice(&self.toolchain.0);
        bytes[64..96].copy_from_slice(&self.digest.0);
        bytes[96..128].copy_from_slice(&self.link_closure.0);
        bytes[128..136].copy_from_slice(&self.recipe_len.to_le_bytes());
        bytes[136..144].copy_from_slice(&self.decoded_bytes.to_le_bytes());
        bytes[144] = match (self.packed, self.recording) {
            (false, false) => 0,
            (false, true) => 1,
            (true, false) => 2,
            (true, true) => unreachable!("a packed assembly cannot be a recording build"),
        };
        bytes
    }

    pub fn decode(identity: ContentHash, bytes: &[u8; Self::LEN]) -> Option<Self> {
        let (packed, recording) = match bytes[144] {
            0 => (false, false),
            1 => (false, true),
            2 => (true, false),
            _ => return None,
        };
        let decoded_bytes = u64::from_le_bytes(bytes[136..144].try_into().unwrap());
        if decoded_bytes == 0 {
            return None;
        }
        (Self::key(bytes) == identity).then(|| Self {
            identity,
            recipe: ContentHash(bytes[..32].try_into().unwrap()),
            recipe_len: u64::from_le_bytes(bytes[128..136].try_into().unwrap()),
            decoded_bytes,
            toolchain: ContentHash(bytes[32..64].try_into().unwrap()),
            digest: ContentHash(bytes[64..96].try_into().unwrap()),
            link_closure: ContentHash(bytes[96..128].try_into().unwrap()),
            recording,
            packed,
        })
    }

    /// Read the recipe this record names, bounded by its admitted length and decode size.
    pub fn read_recipe(&self, code: &CodeStore) -> std::io::Result<Recipe> {
        crate::read_listed_recipe(
            code,
            ObjectRef {
                hash: self.recipe,
                len: self.recipe_len,
            },
            self.decoded_bytes,
        )
    }

    pub fn key(bytes: &[u8; Self::LEN]) -> ContentHash {
        ContentHash::of_parts("hirsel.assembly-record.v6", [bytes.as_slice()])
    }
}
