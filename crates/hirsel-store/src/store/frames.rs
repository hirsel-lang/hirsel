//! Shared storage for immutable package IR and the signed development library.
//! Small rows stay directly readable. Larger rows select a range in a
//! content-addressed frame in the same store and origin.
use super::{Entry, Store, hpack::Put, kind};
use hirsel_core_ids::ContentHash;
use std::io;
use std::sync::{Arc, Mutex};

const DIRECT: usize = 4096;
// An escaped byte starts either a literal escape or a range descriptor.
const ESCAPE: &[u8; 2] = b"\xfe\0";

type Encode = fn(&[u8], i32) -> io::Result<Vec<u8>>;
pub(super) type Decode = fn(&[u8], usize) -> Option<Vec<u8>>;

const BLOCK: usize = 2 << 20;

/// Group like entries before the pack writer sorts its index by hash. A
/// standalone entry larger than a block stays directly addressable, so this
/// never imposes a new size limit on a body or object.
fn share_frames(entries: &mut Vec<Put<Entry>>, encode: Encode) -> io::Result<()> {
    fn order(entry: &Put<Entry>) -> (&[u8], [u8; 32]) {
        let bytes = entry.bytes.as_ref();
        // ELF64 file offsets vary even when the code is identical.
        let start = if bytes.starts_with(b"\x7fELF\x02") {
            64
        } else {
            0
        };
        (&bytes[start..start + 128], entry.name)
    }
    let mut groups = Vec::new();
    for entry in entries.iter_mut() {
        let bytes = entry.bytes.as_ref();
        if bytes.len() <= DIRECT || bytes.len() > BLOCK {
            if bytes.len() <= DIRECT && bytes.starts_with(ESCAPE) {
                entry.bytes = Entry::Pending([ESCAPE.as_slice(), bytes].concat().into());
            }
        } else {
            // The first identifier usually names the definition itself. A
            // common identifier groups bodies that reference the same types.
            let mut anchor = [0; 48];
            if entry.kind == kind::IR || entry.kind == kind::RECORD {
                let mut run = 0;
                for (i, &byte) in bytes.iter().enumerate() {
                    if byte.is_ascii_lowercase() || byte == b'_' {
                        run += 1;
                        if run == 10
                            && let Some(candidate) = bytes.get(i - 9..i - 9 + 48)
                            && (anchor[0] == 0 || candidate < anchor.as_slice())
                        {
                            anchor.copy_from_slice(candidate);
                        }
                    } else {
                        run = 0;
                    }
                }
            }
            groups.push((anchor, entry));
        }
    }
    groups.sort_unstable_by(|(x, a), (y, b)| {
        (a.kind, a.origin, &a.bytes[..4], x)
            .cmp(&(b.kind, b.origin, &b.bytes[..4], y))
            .then_with(|| order(a).cmp(&order(b)))
    });
    let mut frames = Vec::new();
    let mut block = Vec::new();
    let mut rest = groups.as_mut_slice();
    while let Some((_, first)) = rest.first() {
        let origin = first.origin;
        let kind = first.kind;
        let goal = match kind {
            kind::IR => 1536 << 10,
            kind::RECORD => 320 << 10,
            _ => 256 << 10,
        }
        .max(first.bytes.len());
        block.clear();
        let mut count = 0;
        for (_, entry) in rest.iter() {
            if entry.kind != kind
                || entry.origin != origin
                || entry.bytes.len() > goal - block.len()
            {
                break;
            }
            block.extend_from_slice(&entry.bytes);
            count += 1;
        }
        let level = if kind == kind::BLOB { 15 } else { 12 };
        let frame = encode(&block, level)?;
        let name = ContentHash::of_bytes(&frame).0;
        frames.push(Put {
            kind: kind::FRAME,
            name,
            origin,
            revision: None,
            bytes: Entry::Pending(frame.into()),
        });
        let (group, next) = rest.split_at_mut(count);
        let mut start = 0u32;
        for (_, entry) in group {
            let end = start + entry.bytes.len() as u32;
            let mut range = [0; 43];
            range[..2].copy_from_slice(ESCAPE);
            range[3..35].copy_from_slice(&name);
            range[35..39].copy_from_slice(&start.to_le_bytes());
            range[39..].copy_from_slice(&end.to_le_bytes());
            entry.bytes = Entry::Pending(range.as_slice().into());
            start = end;
        }
        rest = next;
    }
    entries.extend(frames);
    Ok(())
}

#[derive(Clone)]
pub(super) struct Reader {
    decode: Decode,
    recent: Arc<Mutex<Option<Decoded>>>,
}

struct Decoded {
    name: ContentHash,
    bytes: Vec<u8>,
}

impl Reader {
    pub(super) fn new(decode: Decode) -> Self {
        Self {
            decode,
            recent: Arc::default(),
        }
    }

    pub(super) fn expand(
        &self,
        row: Entry,
        read: impl FnOnce(ContentHash) -> io::Result<Option<Entry>>,
    ) -> io::Result<Option<Entry>> {
        if row.len() > BLOCK {
            return Ok(Some(row));
        }
        let Some(rest) = row.strip_prefix(ESCAPE) else {
            return Ok(Some(row));
        };
        if rest.starts_with(ESCAPE) {
            return Ok(Some(Entry::Pending(rest.into())));
        }
        let Some([0, range @ ..]) = <&[u8; 41]>::try_from(rest).ok() else {
            return Ok(None);
        };
        let name = ContentHash(range[..32].try_into().unwrap());
        let start = u32::from_le_bytes(range[32..36].try_into().unwrap()) as usize;
        let end = u32::from_le_bytes(range[36..].try_into().unwrap()) as usize;
        if end > BLOCK || end.saturating_sub(start) <= DIRECT {
            return Ok(None);
        }
        // Verify the live bytes even on a hit. Signed reads authenticate the
        // name and payload under the same index, image reads check the hash.
        let Some(frame) = read(name)? else {
            return Ok(None);
        };
        // Each reader retains at most one frame. A returned row must not
        // pin the rest of that frame after the next lookup.
        let mut recent = self.recent.lock().unwrap();
        let data = match recent.as_ref() {
            Some(data) if data.name == name => data,
            _ => {
                let Some(bytes) = (self.decode)(&frame, BLOCK) else {
                    return Ok(None);
                };
                recent.insert(Decoded { name, bytes })
            }
        };
        Ok(data
            .bytes
            .get(start..end)
            .map(|slice| Entry::Pending(slice.into())))
    }
}

impl Store {
    pub fn platform_entries(
        &self,
        origin: [u8; 32],
        encode: Encode,
    ) -> io::Result<Vec<Put<Entry>>> {
        let mut entries = Vec::new();
        for kind in [kind::RECORD, kind::BLOB] {
            for key in self.keys(kind)? {
                let bytes = self
                    .entry(kind, key)?
                    .ok_or_else(|| io::Error::other("missing compiled package entry"))?;
                entries.push(Put {
                    kind,
                    name: key.0,
                    origin,
                    revision: None,
                    bytes,
                });
            }
        }
        share_frames(&mut entries, encode)?;
        Ok(entries)
    }

    /// A persisted package layer, unlike a check's scratch store, shares IR
    /// frames across its definitions. Headers are still independently readable.
    pub fn package_image(path: &std::path::Path, decode: Decode) -> io::Result<Self> {
        let mut store = Self::image(path)?;
        store.image = Some(super::Image::Package(Reader::new(decode)));
        Ok(store)
    }

    pub fn adopt_package(
        &self,
        from: &Self,
        keys: impl Iterator<Item = ContentHash>,
        encode: Encode,
    ) -> io::Result<()> {
        let mut bodies = Vec::new();
        for key in keys {
            if let Some(entry) = from.entry(kind::RECORD, key)? {
                self.put_entry(kind::RECORD, key, entry.into_shared())?;
            }
            if let (Some(head), Some(ir)) =
                (from.entry(kind::HEAD, key)?, from.entry(kind::IR, key)?)
            {
                self.put_entry(kind::HEAD, key, head.into_shared())?;
                bodies.push(Put {
                    kind: kind::IR,
                    name: key.0,
                    origin: self.origin,
                    revision: None,
                    bytes: ir,
                });
            }
        }
        share_frames(&mut bodies, encode)?;
        for entry in bodies {
            self.put_entry(
                entry.kind,
                ContentHash(entry.name),
                entry.bytes.into_shared(),
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hpack;

    thread_local! {
        static DECODED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn decode(bytes: &[u8], max: usize) -> Option<Vec<u8>> {
        let decoded = hirsel_zstd::decode_bounded(bytes, max).ok()?;
        DECODED.set(DECODED.get() + decoded.len());
        Some(decoded)
    }

    #[test]
    fn signed_objects_check_the_shared_frame_on_every_read() -> io::Result<()> {
        use ring::signature::{Ed25519KeyPair, KeyPair};
        use std::os::unix::fs::FileExt;
        use std::sync::Arc;

        let source = Store::temporary_product()?;
        DECODED.set(0);
        let first = source.put_blob(&vec![1; DIRECT + 1])?;
        let small = source.put_blob(b"small object")?;
        let literal = ESCAPE.repeat(DIRECT / 2);
        let escaped = source.put_blob(&literal)?;
        let second = source.put_blob(&vec![2; DIRECT + 1])?;
        let large = source.put_blob(&ESCAPE.repeat(BLOCK / 2 + 1))?;
        source.commit()?;
        let scope = ContentHash::of_bytes(b"development");
        let entries = source.platform_entries(scope.0, hirsel_zstd::encode)?;
        let signer = Ed25519KeyPair::from_seed_unchecked(&[0x5a; 32]).unwrap();
        let public = signer.public_key().as_ref().try_into().unwrap();
        let key = hpack::Verifier::Ed25519(&public);
        let seal = hpack::Cosign {
            key,
            sign: &|message| Ok(signer.sign(message).as_ref().to_vec()),
        };
        let mut file = tempfile::NamedTempFile::new()?;
        hpack::write_sealed(file.as_file_mut(), hpack::Seal::Signed(&[seal]), entries)?;
        let (len, hash) = hpack::SignedFile::selection(file.as_file())?;
        let signed = Arc::new(hpack::SignedFile::open(file.reopen()?, &[key], len, &hash)?);
        let wrong =
            Store::temporary_product()?.over_signed(signed.clone(), ContentHash([7; 32]), decode);
        assert!(wrong.get_blob(first)?.is_none());
        let store = Store::temporary_product()?.over_signed(signed, scope, decode);
        assert_eq!(&*store.get_blob(small)?.unwrap(), b"small object");
        assert_eq!(&*store.get_blob(escaped)?.unwrap(), literal.as_slice());
        assert_eq!(DECODED.get(), 0);
        assert_eq!(&*store.get_blob(first)?.unwrap(), &vec![1; DIRECT + 1][..]);
        assert_eq!(&*store.get_blob(second)?.unwrap(), &vec![2; DIRECT + 1][..]);
        assert_eq!(DECODED.get(), 2 * (DIRECT + 1));
        let pack = hpack::Pack::signed(std::fs::read(file.path())?, &[key]).unwrap();
        let frame = (0..pack.rows())
            .map(|i| pack.row(i))
            .find(|row| row.kind == kind::FRAME)
            .unwrap();
        file.as_file().write_all_at(&[0], frame.offset)?;
        for object in [first, second] {
            assert_eq!(
                store.get_blob(object).err().unwrap().to_string(),
                "damaged signed package entry"
            );
        }
        assert_eq!(&*store.get_blob(small)?.unwrap(), b"small object");
        assert_eq!(
            &*store.get_blob(large)?.unwrap(),
            ESCAPE.repeat(BLOCK / 2 + 1).as_slice()
        );
        Ok(())
    }

    #[test]
    fn package_frames_share_ir_and_keep_body_heads_independently_readable() -> io::Result<()> {
        let scratch = Store::temporary_product()?;
        DECODED.set(0);
        let mut keys = Vec::new();
        let (small, _, framed) = Store::frame_body(b"tiny", &[0; DIRECT], &[]);
        scratch.write_framed(small, framed)?;
        // Keep the copies farther apart than gzip's 32 KiB dictionary.
        let common: Vec<_> = (0..3840u32)
            .flat_map(|i| ContentHash::of_bytes(&i.to_le_bytes()).0)
            .collect();
        for n in 0..24 {
            let (key, _, framed) = Store::frame_body(&[n], &common, &[n]);
            scratch.write_framed(key, framed)?;
            keys.push(key);
        }
        let dir = tempfile::tempdir()?;
        let output = Store::cas_artifact(dir.path())?;
        output.adopt_package(
            &scratch,
            keys.iter().copied().chain([small]),
            hirsel_zstd::encode,
        )?;
        output.commit_image([])?;
        drop(output);
        let image = Store::package_image(dir.path(), decode)?;
        let frames = image.keys(kind::FRAME)?;
        assert_eq!(frames.len(), 2);
        let mut size = 0;
        for frame in &frames {
            size += image.entry(kind::FRAME, *frame)?.unwrap().len();
        }
        assert!(size < 3 * common.len());
        assert!(matches!(
            image.entry(kind::IR, small)?,
            Some(Entry::Packed(_))
        ));
        assert_eq!(image.get_body(small)?.unwrap().ir(), &[0; DIRECT]);
        assert!(image.get_body_head(keys[0])?.is_some());
        assert_eq!(DECODED.get(), 0);
        for (n, &key) in keys.iter().enumerate() {
            assert_eq!(image.get_body_head(key)?.unwrap().head(), &[n as u8]);
            assert_eq!(
                image.get_body(key)?.unwrap().ir(),
                scratch.get_body(key)?.unwrap().ir()
            );
        }
        drop(image);
        for entry in std::fs::read_dir(dir.path().join("packs/g0"))? {
            use std::os::unix::fs::FileExt;
            let path = entry?.path();
            let file = std::fs::File::options()
                .read(true)
                .write(true)
                .open(&path)?;
            let pack = hpack::Pack::open(&file, &path, &hpack::Key::product())?.unwrap();
            let offsets: Vec<_> = (0..pack.rows())
                .map(|at| pack.row(at))
                .filter(|row| row.kind == kind::FRAME)
                .map(|row| row.offset)
                .collect();
            drop(pack);
            for offset in offsets {
                let mut byte = [0];
                file.read_exact_at(&mut byte, offset)?;
                file.write_all_at(&[byte[0] ^ 1], offset)?;
            }
        }
        let image = Store::package_image(dir.path(), decode)?;
        for frame in frames {
            assert!(image.entry(kind::FRAME, frame)?.is_none());
        }
        assert!(image.get_body_head(keys[0])?.is_some());
        assert!(image.get_body(keys[0])?.is_none());
        Ok(())
    }

    #[test]
    fn shared_ranges_reject_missing_oversized_and_out_of_bounds_frames() -> io::Result<()> {
        let reader = Reader::new(decode);
        let original = vec![7; DIRECT + 1];
        let mut rows = vec![Put {
            kind: kind::RECORD,
            name: [1; 32],
            origin: hpack::LOCAL,
            revision: None,
            bytes: Entry::Pending(original.as_slice().into()),
        }];
        share_frames(&mut rows, hirsel_zstd::encode)?;
        let range = rows[0].bytes.clone();
        let data = rows[1].bytes.clone();
        assert_eq!(
            reader
                .expand(range.clone(), |_| Ok(Some(data.clone())))?
                .unwrap()
                .as_ref(),
            original.as_slice()
        );
        assert!(reader.expand(range.clone(), |_| Ok(None))?.is_none());
        let reader = Reader::new(decode);
        let oversized = hirsel_zstd::forged_frame(BLOCK as u64 + 1);
        assert!(
            reader
                .expand(range.clone(), |_| Ok(Some(Entry::Pending(
                    oversized.into()
                ))))?
                .is_none()
        );
        let mut bad = range.to_vec();
        bad[39] += 1;
        assert!(
            reader
                .expand(Entry::Pending(bad.into()), |_| Ok(Some(data)))?
                .is_none()
        );
        Ok(())
    }
}
