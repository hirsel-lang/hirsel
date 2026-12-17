//! Shared storage for immutable package IR and the signed development library.
//! Keep the original lookup keys. Each selects a range in a content-addressed
//! frame in the same store and origin. Both reads go through the pack verifier.
use super::{Entry, Store, hpack::Put, kind};
use hirsel_core_ids::ContentHash;
use std::io;

const BLOCK: usize = 2 << 20;

/// Group like entries before the pack writer sorts its index by hash. A
/// standalone entry larger than a block stays directly addressable, so this
/// never imposes a new size limit on a body or object.
fn share_frames(entries: &mut Vec<Put<Entry>>) -> io::Result<()> {
    fn order(entry: &Put<Entry>) -> (u8, [u8; 32], &[u8], &[u8], [u8; 32]) {
        let bytes = entry.bytes.as_ref();
        // ELF64 file offsets vary even when the code is identical.
        let start = if bytes.starts_with(b"\x7fELF\x02") && bytes.len() >= 64 {
            64
        } else {
            0
        };
        (
            entry.kind,
            entry.origin,
            &bytes[..bytes.len().min(4)],
            &bytes[start..bytes.len().min(start + 128)],
            entry.name,
        )
    }
    entries.sort_unstable_by(|a, b| order(a).cmp(&order(b)));
    let mut frames = Vec::new();
    let mut block = Vec::new();
    let mut rest = entries.as_mut_slice();
    while let Some(first) = rest.first() {
        let origin = first.origin;
        let kind = first.kind;
        if first.bytes.len() > BLOCK {
            rest = &mut rest[1..];
            continue;
        }
        // Keep individual native object reads small.
        let goal = if kind == kind::IR {
            BLOCK
        } else {
            (256 << 10).max(first.bytes.len())
        };
        block.clear();
        let mut count = 0;
        for entry in rest.iter() {
            if entry.kind != kind
                || entry.origin != origin
                || entry.bytes.len() > goal - block.len()
            {
                break;
            }
            block.extend_from_slice(&entry.bytes);
            count += 1;
        }
        let frame = hirsel_zstd::encode(&block, 9)?;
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
        for entry in group {
            let end = start + entry.bytes.len() as u32;
            let mut range = [0; 40];
            range[..32].copy_from_slice(&name);
            range[32..36].copy_from_slice(&start.to_le_bytes());
            range[36..].copy_from_slice(&end.to_le_bytes());
            entry.bytes = Entry::Pending(range.as_slice().into());
            start = end;
        }
        rest = next;
    }
    entries.extend(frames);
    Ok(())
}

pub(super) fn expand(
    range: Entry,
    read: impl FnOnce(ContentHash) -> io::Result<Option<Entry>>,
) -> io::Result<Option<Entry>> {
    if range.len() > BLOCK {
        return Ok(Some(range));
    }
    let Ok(range) = <&[u8; 40]>::try_from(range.as_ref()) else {
        return Ok(None);
    };
    let name = ContentHash(range[..32].try_into().unwrap());
    let start = u32::from_le_bytes(range[32..36].try_into().unwrap()) as usize;
    let end = u32::from_le_bytes(range[36..].try_into().unwrap()) as usize;
    let Some(frame) = read(name)? else {
        return Ok(None);
    };
    let Ok(bytes) = hirsel_zstd::decode_bounded(&frame, BLOCK) else {
        return Ok(None);
    };
    Ok(bytes
        .get(start..end)
        .map(|slice| Entry::Pending(slice.into())))
}

impl Store {
    pub fn platform_entries(&self, origin: [u8; 32]) -> io::Result<Vec<Put<Entry>>> {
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
        share_frames(&mut entries)?;
        Ok(entries)
    }

    /// A persisted package layer, unlike a check's scratch store, shares IR
    /// frames across its definitions. Headers are still independently readable.
    pub fn package_image(path: &std::path::Path) -> io::Result<Self> {
        let mut store = Self::image(path)?;
        store.image = Some(super::Image::Package);
        Ok(store)
    }

    pub fn adopt_package(
        &self,
        from: &Self,
        keys: impl Iterator<Item = ContentHash>,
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
        share_frames(&mut bodies)?;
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

    #[test]
    fn signed_objects_check_the_shared_frame_on_every_read() -> io::Result<()> {
        use ring::signature::{Ed25519KeyPair, KeyPair};
        use std::os::unix::fs::FileExt;
        use std::sync::Arc;

        let source = Store::temporary_product()?;
        let first = source.put_blob(b"first object")?;
        let second = source.put_blob(b"second object")?;
        let large = source.put_blob(&vec![9; BLOCK + 1])?;
        source.commit()?;
        let scope = ContentHash::of_bytes(b"development");
        let entries = source.platform_entries(scope.0)?;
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
        let wrong = Store::temporary_product()?.over_signed(signed.clone(), ContentHash([7; 32]));
        assert!(wrong.get_blob(first)?.is_none());
        let store = Store::temporary_product()?.over_signed(signed, scope);
        assert_eq!(&*store.get_blob(first)?.unwrap(), b"first object");
        assert_eq!(&*store.get_blob(second)?.unwrap(), b"second object");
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
        assert_eq!(&*store.get_blob(large)?.unwrap(), &vec![9; BLOCK + 1][..]);
        Ok(())
    }

    #[test]
    fn package_frames_share_ir_and_keep_body_heads_independently_readable() -> io::Result<()> {
        let scratch = Store::temporary_product()?;
        let mut keys = Vec::new();
        // Keep the copies farther apart than gzip's 32 KiB dictionary.
        let common: Vec<_> = (0..4096u32)
            .flat_map(|i| ContentHash::of_bytes(&i.to_le_bytes()).0)
            .collect();
        for n in 0..24 {
            let (key, _, framed) = Store::frame_body(&[n], &common, &[n]);
            scratch.write_framed(key, framed)?;
            keys.push(key);
        }
        let dir = tempfile::tempdir()?;
        let output = Store::new(dir.path())?;
        output.adopt_package(&scratch, keys.iter().copied())?;
        output.commit_image([])?;
        drop(output);
        let image = Store::package_image(dir.path())?;
        let frames = image.keys(kind::FRAME)?;
        assert_eq!(frames.len(), 2);
        let mut size = 0;
        for frame in &frames {
            size += image.entry(kind::FRAME, *frame)?.unwrap().len();
        }
        assert!(size < 3 * common.len());
        for (n, &key) in keys.iter().enumerate() {
            assert_eq!(image.get_body_head(key)?.unwrap().head(), &[n as u8]);
            assert_eq!(
                image.get_body(key)?.unwrap().ir(),
                scratch.get_body(key)?.unwrap().ir()
            );
        }
        for frame in frames {
            assert!(image.damage(kind::FRAME, frame, |b| b[0] ^= 1));
        }
        assert!(image.get_body_head(keys[0])?.is_some());
        assert!(image.get_body(keys[0])?.is_none());
        Ok(())
    }

    #[test]
    fn shared_ranges_reject_missing_oversized_and_out_of_bounds_frames() -> io::Result<()> {
        let mut rows = vec![Put {
            kind: kind::RECORD,
            name: [1; 32],
            origin: hpack::LOCAL,
            revision: None,
            bytes: Entry::Pending(b"hello".as_slice().into()),
        }];
        share_frames(&mut rows)?;
        let range = rows[0].bytes.clone();
        let data = rows[1].bytes.clone();
        assert_eq!(
            expand(range.clone(), |_| Ok(Some(data.clone())))?
                .unwrap()
                .as_ref(),
            b"hello"
        );
        assert!(expand(range.clone(), |_| Ok(None))?.is_none());
        let oversized = hirsel_zstd::forged_frame(BLOCK as u64 + 1);
        assert!(
            expand(range.clone(), |_| Ok(Some(Entry::Pending(
                oversized.into()
            ))))?
            .is_none()
        );
        let mut bad = range.to_vec();
        bad[36] += 1;
        assert!(expand(Entry::Pending(bad.into()), |_| Ok(Some(data)))?.is_none());
        Ok(())
    }
}
