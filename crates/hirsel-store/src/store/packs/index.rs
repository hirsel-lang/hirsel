use super::{Listed, Name, Packs, revision};

const WIDTH: usize = u64::BITS as usize;

#[derive(Default)]
pub(super) struct Index {
    scanned: usize,
    groups: Vec<Box<[u64]>>,
}

// Each bit position represents one pack in listing order. Intersecting
// three rows tests 64 Bloom filters at once. Only negatives are decisive.
fn slots(name: &[u8; 32], words: usize) -> [usize; 3] {
    let slot = |a, b| usize::from(u16::from_le_bytes([a, b])) & (words - 1);
    [
        slot(name[0], name[1]),
        slot(name[2], name[3]),
        slot(name[4], name[5]),
    ]
}

impl Index {
    fn build(&mut self, packs: &[Listed]) {
        let mut budget = (32 << 20) / size_of::<u64>();
        for group in packs.chunks(WIDTH) {
            let rows = group.iter().map(|listed| listed.pack.rows()).sum::<usize>();
            let words = rows.div_ceil(8).clamp(64, 1 << 16).next_power_of_two();
            if words > budget {
                break;
            }
            budget -= words;
            let mut masks = vec![0u64; words];
            for (bit, listed) in group.iter().enumerate() {
                let pack = &listed.pack;
                // A disproportionately large pack would saturate its filter.
                // Keep it eligible without faulting in its entire index.
                if pack.rows() > words {
                    for mask in &mut masks {
                        *mask |= 1 << bit;
                    }
                    continue;
                }
                for at in 0..pack.rows() {
                    for slot in slots(&pack.row(at).name, words) {
                        masks[slot] |= 1 << bit;
                    }
                }
            }
            self.groups.push(masks.into_boxed_slice());
        }
    }

    pub(super) fn candidates(&self, name: Name, count: usize) -> impl Iterator<Item = usize> + '_ {
        let indexed = self
            .groups
            .iter()
            .take(count.div_ceil(WIDTH))
            .enumerate()
            .flat_map(move |(group, masks)| {
                let [a, b, c] = slots(&name.1, masks.len());
                let mut bits = masks[a] & masks[b] & masks[c];
                std::iter::from_fn(move || {
                    if bits == 0 {
                        return None;
                    }
                    let bit = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    Some(group * WIDTH + bit)
                })
            });
        indexed
            .take_while(move |&i| i < count)
            .chain(self.groups.len() * WIDTH..count)
    }
}

impl Packs {
    pub(super) fn find_in_packs(
        &mut self,
        name: Name,
        origin: [u8; 32],
        count: usize,
    ) -> Option<revision::Found> {
        let candidates = self
            .index
            .candidates(name, count)
            .map(|i| (i, &self.packs[i]));
        let found = revision::find_in_packs(candidates, name, origin, self.active);
        if self.index.groups.is_empty() && self.packs.len() >= WIDTH {
            self.index.scanned += match &found {
                Some(hit) if hit.revision.is_none() => hit.pack_index + 1,
                _ => count,
            };
            if self.index.scanned >= 32 * self.packs.len() {
                self.index.build(&self.packs);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CAPACITY, Entry, Key, Packs, hpack::LOCAL, put};
    use crate::kind::{BLOB, RECORD, SELECTION};
    use hirsel_core_ids::ContentHash;
    use std::sync::Arc;

    #[test]
    fn immutable_writes_share_a_listing_and_preserve_peer_publications() {
        let dir = tempfile::tempdir().unwrap();
        let process = || Packs::new(dir.path().join("packs"), Key::of(&[13; 32]), CAPACITY);
        let mut writer = process();
        let mut peer = process();
        let name = |n: u8| (crate::kind::CODE, [n; 32]);
        let origin = LOCAL;
        for n in 0..128 {
            writer
                .put_immutable(name(n), origin, 1, || Arc::from([n]))
                .unwrap();
            writer
                .put_immutable(name(n), origin, 1, || panic!("pending"))
                .unwrap();
        }
        assert_eq!(writer.listings, 1);
        peer.put(name(128), origin, Arc::from([128])).unwrap();
        peer.put(name(129), origin, Arc::from([129])).unwrap();
        peer.commit().unwrap();
        writer
            .put_immutable(name(128), origin, 1, || Arc::from([128]))
            .unwrap();
        assert_eq!(writer.listings, 1);
        assert_eq!(
            writer.get(name(129), origin).unwrap().as_deref(),
            Some(&[129][..])
        );
        writer.commit().unwrap();
        let mut reader = process();
        for n in 0..130 {
            reader
                .put_immutable(name(n), origin, 1, || panic!("committed"))
                .unwrap();
            assert_eq!(
                reader.get(name(n), origin).unwrap().as_deref(),
                Some(&[n][..])
            );
        }
    }

    #[test]
    fn indexed_search_preserves_visibility_and_revision_order_across_pack_groups() {
        let dir = tempfile::tempdir().unwrap();
        let process = || Packs::new(dir.path().to_owned(), Key::of(&[20; 32]), CAPACITY);
        let mut writer = process();
        let key = |n: u32| ContentHash::of_bytes(&n.to_le_bytes()).0;
        let name = (SELECTION, key(0));
        let item = |name, value: u8, revision| {
            put((name, LOCAL), Entry::Pending(Arc::from([value])), revision)
        };
        writer.publish_pack(vec![item(name, 9, Some(9))]).unwrap();
        writer.flip(0).unwrap();
        for n in 1..=128 {
            writer
                .publish_pack(vec![item((BLOB, key(n)), n as u8, None)])
                .unwrap();
        }
        let mut collision = name;
        collision.1[31] ^= 1;
        writer
            .publish_pack(vec![
                item(name, 4, Some(4)),
                item(collision, 10, Some(10)),
                item((RECORD, name.1), 11, Some(11)),
            ])
            .unwrap();

        let mut reader = process();
        for _ in 0..32 {
            assert_eq!(
                reader
                    .get_forwarding(name, LOCAL, false)
                    .unwrap()
                    .as_deref(),
                Some(&[9][..])
            );
        }
        assert_eq!(reader.index.groups.len(), 3);
        assert_eq!(reader.get(name, LOCAL).unwrap().as_deref(), Some(&[9][..]));
        assert!(reader.forward[&(name, LOCAL)].checked.is_none());
        reader.forward.clear();
        for n in 1..=128 {
            let blob = (BLOB, key(n));
            assert!(reader.has_entry(blob, LOCAL).unwrap());
            assert_eq!(
                reader.get(blob, LOCAL).unwrap().as_deref(),
                Some(&[n as u8][..])
            );
        }
        writer.flip(1).unwrap();
        assert_eq!(
            reader.get_current(name, LOCAL, false).unwrap().as_deref(),
            Some(&[4][..])
        );
        assert_eq!(reader.index.groups.len(), 3);
        assert_eq!(
            reader
                .get_forwarding(name, LOCAL, false)
                .unwrap()
                .as_deref(),
            Some(&[9][..])
        );
        // A budget-limited index leaves the remaining packs in listing order.
        reader.index.groups.truncate(1);
        assert_eq!(
            reader
                .get_forwarding(name, LOCAL, false)
                .unwrap()
                .as_deref(),
            Some(&[9][..])
        );
        reader.settle();
        assert_eq!(reader.get(name, LOCAL).unwrap().as_deref(), Some(&[4][..]));
    }
}
