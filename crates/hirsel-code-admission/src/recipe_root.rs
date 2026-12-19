use hirsel_core_ids::ContentHash;
use std::io;

pub fn parse_root(text: &str) -> Result<ContentHash, &'static str> {
    hirsel_core_ids::hex::decode_lower_32(text)
        .map(ContentHash)
        .ok_or("recipe hash must contain 64 lowercase hexadecimal digits")
}

/// The canonical identity of a packed Place module build of recipe `root`
/// under the module `toolchain` its options and installed library select.
pub fn packed_build_key(root: ContentHash, toolchain: ContentHash) -> io::Result<ContentHash> {
    hirsel_core_ids::encoding::key("hirsel.packed-build-identity.v1", &(root, toolchain))
}
