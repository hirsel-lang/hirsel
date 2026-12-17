use crate::ContentHash;

pub const VERSION: u32 = 9;

pub fn digest(compiler: ContentHash, target: &str, bytes: &[u8]) -> ContentHash {
    ContentHash::of_parts(
        "hirsel.prepared-library.v9",
        [compiler.0.as_slice(), target.as_bytes(), bytes],
    )
}

/// Identity prefix of a prepared record. Its rows still need decoding and
/// checking against the recipe after the installation has supplied it.
pub struct Header<'a> {
    pub image: ContentHash,
    pub compiler: ContentHash,
    pub target: &'a str,
    pub rows: &'a [u8],
}

pub enum HeaderError {
    Version,
    Layout,
}

pub fn header(bytes: &[u8]) -> Result<Header<'_>, HeaderError> {
    use HeaderError::Layout;
    let (version, bytes) = bytes.split_first_chunk().ok_or(Layout)?;
    if u32::from_le_bytes(*version) != VERSION {
        return Err(HeaderError::Version);
    }
    let (image, bytes) = bytes.split_first_chunk().ok_or(Layout)?;
    let (compiler, bytes) = bytes.split_first_chunk().ok_or(Layout)?;
    let (len, bytes) = bytes.split_first_chunk().ok_or(Layout)?;
    let (target, rows) = bytes
        .split_at_checked(usize::from(u16::from_le_bytes(*len)))
        .ok_or(Layout)?;
    Ok(Header {
        image: ContentHash(*image),
        compiler: ContentHash(*compiler),
        target: std::str::from_utf8(target).map_err(|_| Layout)?,
        rows,
    })
}
