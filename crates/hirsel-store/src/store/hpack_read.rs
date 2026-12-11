use super::auth::{MAC, authenticators};
use super::{
    END, FLAG_REVISED, FORMAT, File, HEAD, Held, Key, LOCAL, MAGIC, Map, Pack, Path, ROW, SECTIONS,
    SIGNED_SECTIONS, TAIL, TAIL_CHECK, TAIL_FIELDS, Verifier, fano_bits, head, io, root,
    valid_index_range, verified,
};
use std::fmt;
use std::hash::Hasher;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use twox_hash::XxHash3_64;

/// Why a pack was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// A complete header with pack magic claimed an older format.
    UntrustedOlderFormat { found: u32 },
    /// A complete header with pack magic claimed a newer format.
    UntrustedNewerFormat { found: u32 },
    /// A complete header with pack magic contained an invalid format word.
    UntrustedInvalidFormat { found: u32 },
    /// The pack's structure, checksum, root, or authenticator failed validation.
    Integrity,
    /// The index could not establish a valid signed layout for the expected
    /// header. An index-only reader has no observed format word.
    UnrecognizedSignedIndex,
}

impl fmt::Display for Refusal {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::UntrustedOlderFormat { found } => write!(
                out,
                "untrusted older .hpack format word {found} (expected {FORMAT})"
            ),
            Self::UntrustedNewerFormat { found } => write!(
                out,
                "untrusted newer .hpack format word {found} (expected {FORMAT})"
            ),
            Self::UntrustedInvalidFormat { found } => write!(
                out,
                "untrusted invalid .hpack format word {found} (expected {FORMAT})"
            ),
            Self::Integrity => {
                out.write_str("invalid .hpack structure, checksum, root, or authenticator")
            }
            Self::UnrecognizedSignedIndex => {
                out.write_str("unrecognized or invalid signed .hpack index layout")
            }
        }
    }
}

impl std::error::Error for Refusal {}

impl From<Refusal> for io::Error {
    fn from(refusal: Refusal) -> Self {
        Self::new(io::ErrorKind::InvalidData, refusal)
    }
}

/// Validate the observed header before using any format-specific index fields.
pub(super) fn check_head(
    head: &[u8; HEAD],
    sections: u32,
    allowed_flags: u32,
) -> Result<u32, Refusal> {
    if &head[..8] != MAGIC {
        return Err(Refusal::Integrity);
    }
    let found = u32::from_le_bytes(head[8..12].try_into().unwrap());
    match found {
        0 => return Err(Refusal::UntrustedInvalidFormat { found }),
        1..FORMAT => return Err(Refusal::UntrustedOlderFormat { found }),
        FORMAT => {}
        _ => return Err(Refusal::UntrustedNewerFormat { found }),
    }
    let flags = u32::from_le_bytes(head[12..16].try_into().unwrap());
    if flags & !allowed_flags != 0 || head.as_slice() != super::head(sections, flags) {
        return Err(Refusal::Integrity);
    }
    Ok(flags)
}

/// What vouches for a pack: this store's key, or every key a signed pack's
/// reader requires to have signed it.
#[derive(Clone, Copy)]
enum Vouch<'a> {
    Mac(&'a Key),
    Signed(&'a [Verifier<'a>]),
}

impl Pack {
    /// Open a local pack. An I/O error prevents the read; a refusal
    /// says why the bytes failed validation. The verification cache
    /// preserves either verdict for this version of the file and key.
    pub fn open(file: &File, path: &Path, key: &Key) -> io::Result<Result<Self, Refusal>> {
        let metadata = file.metadata()?;
        let id = verified::FileId::of(&metadata);
        let index = match verified::reuse(path, id, key) {
            Some(Err(refusal)) => return Ok(Err(refusal)),
            Some(Ok(index)) => Some(index),
            None => None,
        };
        let Ok(len) = usize::try_from(metadata.len()) else {
            return Ok(Err(Refusal::Integrity));
        };
        if len < HEAD {
            return Ok(Err(Refusal::Integrity));
        }
        let map = Arc::new(Held::Mapped(Map::of(file, len)?));
        if let Some(index) = index {
            return Ok(Ok(Self::verified(map, index)));
        }
        #[cfg(any(test, feature = "test-internals"))]
        verified::tests::count_check(id);
        let pack = Self::check(map, 0, Vouch::Mac(key));
        let index = pack
            .as_ref()
            .map(|pack| verified::Index {
                rows_at: pack.rows_at,
                rows: pack.rows,
                bits: pack.bits,
                origins: pack.origins.clone(),
                has_revised: pack.has_revised,
                checked: pack.checked.clone(),
            })
            .map_err(|refusal| *refusal);
        verified::remember(path, id, key, index);
        Ok(pack)
    }

    fn verified(map: Arc<Held>, index: verified::Index) -> Self {
        Self {
            map,
            base: 0,
            rows_at: index.rows_at,
            rows: index.rows,
            bits: index.bits,
            origins: index.origins,
            hashes_at: None,
            has_revised: index.has_revised,
            checked: index.checked,
        }
    }

    /// The signed pack `bytes`, held whole, when exactly the keys `signers`
    /// signed it.
    pub fn signed(bytes: Vec<u8>, signers: &[Verifier<'_>]) -> Result<Self, Refusal> {
        Self::check(Arc::new(Held::Owned(bytes)), 0, Vouch::Signed(signers))
    }

    /// The signed pack of `len` bytes whose index, the bytes from its
    /// `ROWS` to its end, is `index`, when exactly the keys `signers` signed
    /// it: its rows are read here and its payloads fetched by their offsets.
    /// This read checks the expected header through the signed root.
    pub fn signed_index(
        index: Vec<u8>,
        len: u64,
        signers: &[Verifier<'_>],
    ) -> Result<Self, Refusal> {
        let base = usize::try_from(len)
            .ok()
            .and_then(|len| len.checked_sub(index.len()))
            .filter(|&base| valid_index_range(base as u64, len))
            .ok_or(Refusal::Integrity)?;
        Self::check(Arc::new(Held::Owned(index)), base, Vouch::Signed(signers))
    }

    fn check(map: Arc<Held>, base: usize, vouch: Vouch<'_>) -> Result<Self, Refusal> {
        let bytes = map.bytes();
        // The check and root cover the header. An index-only reader cannot
        // distinguish damage to these fields from a different omitted header.
        let layout = if base == 0 {
            Refusal::Integrity
        } else {
            Refusal::UnrecognizedSignedIndex
        };
        let (sections, allowed_flags) = match vouch {
            Vouch::Mac(_) => (SECTIONS, FLAG_REVISED),
            Vouch::Signed(_) => (SIGNED_SECTIONS, 0),
        };
        let inferred;
        let (head, flags) = if base == 0 {
            let head = bytes.first_chunk().ok_or(Refusal::Integrity)?;
            (head.as_slice(), check_head(head, sections, allowed_flags)?)
        } else {
            inferred = head(sections, 0);
            (inferred.as_slice(), 0)
        };
        let len = base + bytes.len();
        if len < HEAD + TAIL {
            return Err(Refusal::Integrity);
        }
        let tail_at = len - TAIL;
        let tail = &bytes[tail_at - base..];
        if &tail[TAIL - 8..] != END {
            return Err(Refusal::Integrity);
        }
        let half = |at: usize| u32::from_le_bytes(tail[at..at + 4].try_into().unwrap()) as usize;
        let mut check = XxHash3_64::default();
        check.write(head);
        let rows_at = usize::try_from(u64::from_le_bytes(tail[..8].try_into().unwrap()))
            .map_err(|_| Refusal::Integrity)?;
        if rows_at < HEAD.max(base) || rows_at > tail_at || (base > 0 && rows_at != base) {
            return Err(Refusal::Integrity);
        }
        check.write(&bytes[rows_at - base..tail_at - base + TAIL_CHECK]);
        if check.finish().to_le_bytes() != tail[TAIL_CHECK..TAIL_CHECK + 8] {
            return Err(layout);
        }
        let (rows, origins, bits) = (half(8), half(12), half(16) as u32);
        if bits != fano_bits(rows) || origins == 0 || tail[20..24] != [0; 4] {
            return Err(Refusal::Integrity);
        }
        let scaled = |count: usize, size| count.checked_mul(size).ok_or(Refusal::Integrity);
        let add = |at: usize, size| at.checked_add(size).ok_or(Refusal::Integrity);
        let fano_at = add(rows_at, scaled(rows, ROW)?)?;
        let orig_at = add(fano_at, 4 << bits)?;
        let hashes_at = add(orig_at, scaled(origins, 32)?)?;
        let index_end = match vouch {
            Vouch::Mac(_) => hashes_at,
            Vouch::Signed(_) => add(hashes_at, scaled(rows, 32)?)?,
        };
        if index_end > tail_at {
            return Err(Refusal::Integrity);
        }
        let index = &bytes[rows_at - base..index_end - base];
        let root = root(head, index, &tail[..TAIL_FIELDS]);
        if root[..] != tail[TAIL_FIELDS..TAIL_CHECK] {
            return Err(layout);
        }
        let entries =
            authenticators(&bytes[index_end - base..tail_at - base]).ok_or(Refusal::Integrity)?;
        // Every authenticator must vouch, and they must be exactly the keys
        // the reader requires: one it cannot check refuses the pack.
        let vouched = match vouch {
            Vouch::Mac(key) => {
                matches!(&entries[..], [entry] if entry.algorithm == MAC
                    && entry.key_id == LOCAL
                    && key.verifies(&root, entry.bytes))
            }
            Vouch::Signed(signers) => {
                let mut required = signers.to_vec();
                required.sort_by_key(|signer| (signer.algorithm(), signer.key_id()));
                entries.len() == required.len()
                    && entries.iter().zip(required).all(|(entry, signer)| {
                        entry.algorithm == signer.algorithm()
                            && entry.key_id == signer.key_id()
                            && signer.verifies(&root, entry.bytes)
                    })
            }
        };
        if !vouched {
            return Err(Refusal::Integrity);
        }
        let origin_ids = bytes[orig_at - base..hashes_at - base]
            .as_chunks::<32>()
            .0
            .to_vec();
        let pack = Self {
            rows_at,
            rows,
            bits,
            checked: (0..rows).map(|_| AtomicBool::new(false)).collect(),
            base,
            map: map.clone(),
            origins: origin_ids,
            hashes_at: matches!(vouch, Vouch::Signed(_)).then_some(hashes_at),
            has_revised: (flags & FLAG_REVISED) != 0,
        };
        // A Mac vouches that this store wrote the index, so its order,
        // fan-out and bounds are the writer's; another host's are checked.
        match vouch {
            Vouch::Mac(_) => Ok(pack),
            Vouch::Signed(_) => pack.well_formed().then_some(pack).ok_or(layout),
        }
    }
}
