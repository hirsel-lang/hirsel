use crate::package_content::Root;

use crate::publication_closure::read_number;
use hirsel_core_ids::ContentHash;

use std::fmt;

pub const DOCS_LIMIT: usize = 64 << 10;
pub const DOCS: u8 = 12;
const DOMAIN: &str = "hirsel.package-docs.v1";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Document {
    Readme,
    Usage,
}

impl Document {
    pub fn name(self) -> &'static str {
        match self {
            Self::Readme => "README.md",
            Self::Usage => "USAGE.md",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct DocsDigest(pub [u8; 32]);

impl DocsDigest {
    pub fn of(payload: &[u8]) -> Self {
        Self(ContentHash::of_parts(DOMAIN, [payload]).0)
    }
}

impl fmt::Display for DocsDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sha256:{}", ContentHash(self.0))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DocsRefusal {
    TooLarge,
    NotUtf8 {
        document: Document,
        offset: usize,
    },
    DigestMismatch {
        expected: DocsDigest,
        computed: DocsDigest,
    },
    WrongRoot {
        expected: Root,
        found: Root,
    },
    Empty,
    Malformed(String),
}

impl fmt::Display for DocsRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(
                f,
                "docs entry exceeds {DOCS_LIMIT} bytes (README.md and USAGE.md together)"
            ),
            Self::NotUtf8 { document, offset } => write!(
                f,
                "{} is not UTF-8 (invalid byte at offset {offset})",
                document.name()
            ),
            Self::DigestMismatch { expected, computed } => write!(
                f,
                "docs entry hashes to {computed}, but its digest is {expected}"
            ),
            Self::WrongRoot { expected, found } => {
                write!(f, "docs entry documents {found}, not {expected}")
            }
            Self::Empty => f.write_str("docs entry holds neither README.md nor USAGE.md"),
            Self::Malformed(reason) => write!(f, "malformed docs entry: {reason}"),
        }
    }
}

impl std::error::Error for DocsRefusal {}

fn decode(payload: &[u8]) -> Result<Root, DocsRefusal> {
    if payload.len() > DOCS_LIMIT {
        return Err(DocsRefusal::TooLarge);
    }
    let malformed = |reason: &str| DocsRefusal::Malformed(reason.into());
    let root = Root(
        payload
            .get(..32)
            .ok_or_else(|| malformed("shorter than its root"))?
            .try_into()
            .unwrap(),
    );
    let mut at = 32;
    let mut documents = [None, None];
    for slot in &mut documents {
        let tag = *payload
            .get(at)
            .ok_or_else(|| malformed("missing document tag"))?;
        at += 1;
        match tag {
            0 => {}
            1 => {
                let len = read_number(at, DOCS_LIMIT as u64, || {
                    let byte = payload.get(at).copied().ok_or("truncated length")?;
                    at += 1;
                    Ok(byte)
                })
                .map_err(DocsRefusal::Malformed)? as usize;
                let bytes = payload
                    .get(at..at + len)
                    .ok_or_else(|| malformed("truncated document"))?;
                at += len;
                *slot = Some(bytes);
            }
            _ => return Err(malformed("bad document tag")),
        }
    }
    if at != payload.len() {
        return Err(DocsRefusal::Malformed(format!("trailing bytes at {at}")));
    }
    if documents.iter().all(Option::is_none) {
        return Err(DocsRefusal::Empty);
    }
    for (document, bytes) in [Document::Readme, Document::Usage]
        .into_iter()
        .zip(documents)
    {
        if let Some(bytes) = bytes {
            std::str::from_utf8(bytes).map_err(|error| DocsRefusal::NotUtf8 {
                document,
                offset: error.valid_up_to(),
            })?;
        }
    }
    Ok(root)
}

pub fn verify(expected: DocsDigest, root: Root, payload: &[u8]) -> Result<(), DocsRefusal> {
    if payload.len() > DOCS_LIMIT {
        return Err(DocsRefusal::TooLarge);
    }
    let computed = DocsDigest::of(payload);
    if computed != expected {
        return Err(DocsRefusal::DigestMismatch { expected, computed });
    }
    let found = decode(payload)?;
    if found != root {
        return Err(DocsRefusal::WrongRoot {
            expected: root,
            found,
        });
    }
    Ok(())
}
