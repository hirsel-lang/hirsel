use super::image;
use crate::{BLOCK, Density, Dirty, Image, Module, WriteState};
use std::io::Cursor;

fn sized(text_blocks: usize) -> Image {
    let mut img = image();
    img.header.density = Density::Edit;
    img.text = vec![0x90; text_blocks * BLOCK];
    img.spans.clear();
    img.names.clear();
    for b in 0..text_blocks {
        img.spans.push(crate::Span {
            start: (b * BLOCK) as u32,
            length: 16,
        });
        img.names.push(format!("fn_{b}"));
    }
    img
}

#[test]
fn merkle_tree_incremental_update_matches_cold_root_and_scales_logarithmically() {
    for count in [0usize, 1, 2, 3, 4, 5, 7, 8, 9, 16, 17, 63, 64, 65] {
        let mut table = vec![0u8; 32 * count];
        for i in 0..count {
            table[32 * i..32 * i + 8].copy_from_slice(&(i as u64).to_le_bytes());
        }
        let mut tree = crate::merkle::MerkleTree::from_table(&table);
        assert_eq!(tree.root(), crate::merkle::merkle_root(&table), "{count}");
        if count == 0 {
            continue;
        }
        let depth = (count as u64).next_power_of_two().trailing_zeros() as usize;
        for target in [0, count / 2, count - 1] {
            table[32 * target] ^= 0xff;
            let (root, ops) = tree.update(&[target], &table);
            assert_eq!(root, crate::merkle::merkle_root(&table), "{count}:{target}");
            assert!(ops <= depth, "count={count} ops={ops} > depth={depth}");
        }
    }
}

#[test]
fn incremental_write_hashes_only_dirty_blocks_and_matches_cold_digest() {
    let base_img = sized(32);
    let mut file = Cursor::new(Vec::new());
    let mut state: Option<WriteState> = None;
    let first = base_img
        .clone()
        .write_and_digest_over(&mut file, &mut state, None)
        .unwrap();
    assert_eq!(first.hashed, first.blocks);
    assert_eq!(first.digest, crate::digest(file.get_ref()));

    let mut edited = base_img.clone();
    edited.text[5 * BLOCK + 17] = 0xcc;
    let dirty = Dirty {
        base_id: state.as_ref().unwrap().id(),
        text: vec![5 * BLOCK + 17..5 * BLOCK + 18],
        ..Default::default()
    };
    let second = edited
        .clone()
        .write_and_digest_over(&mut file, &mut state, Some(&dirty))
        .unwrap();
    let depth = (second.blocks as u64).next_power_of_two().trailing_zeros() as usize;
    assert_eq!(second.hashed, 1);
    assert_eq!(second.stored, 1);
    assert!(second.merkle_ops <= depth, "{}", second.merkle_ops);
    assert_eq!(file.get_ref().as_slice(), edited.encode().as_slice());
    assert_eq!(second.digest, crate::digest(file.get_ref()));
    assert_eq!(
        second.digest,
        crate::named(file.get_ref().as_slice()).unwrap().1
    );

    let revert = Dirty {
        base_id: state.as_ref().unwrap().id(),
        text: vec![5 * BLOCK + 17..5 * BLOCK + 18],
        ..Default::default()
    };
    let third = base_img
        .clone()
        .write_and_digest_over(&mut file, &mut state, Some(&revert))
        .unwrap();
    assert_eq!(third.hashed, 1);
    assert_eq!(third.stored, 1);
    assert_eq!(third.digest, first.digest);
    assert_eq!(
        file.get_ref().as_slice(),
        base_img.clone().encode().as_slice()
    );

    let mut fresh = Cursor::new(Vec::new());
    let mut edited2 = base_img.clone();
    edited2.text[11 * BLOCK + 3] = 0xc3;
    let dirty2 = Dirty {
        base_id: state.as_ref().unwrap().id(),
        text: vec![11 * BLOCK + 3..11 * BLOCK + 4],
        ..Default::default()
    };
    let fourth = edited2
        .clone()
        .write_and_digest_over(&mut fresh, &mut state, Some(&dirty2))
        .unwrap();
    assert_eq!(fourth.hashed, 1);
    assert_eq!(fourth.stored, fourth.blocks);
    assert!(fourth.merkle_ops <= depth);
    assert_eq!(fresh.get_ref().as_slice(), edited2.encode().as_slice());
    assert_eq!(fourth.digest, crate::digest(fresh.get_ref()));
}

#[test]
fn tampered_or_cut_short_file_falls_back_soundly() {
    let base_img = sized(16);
    let mut file = Cursor::new(Vec::new());
    let mut state: Option<WriteState> = None;
    base_img
        .clone()
        .write_and_digest_over(&mut file, &mut state, None)
        .unwrap();

    let front = Module::parse(file.get_ref())
        .unwrap()
        .geometry()
        .file()
        .front;
    file.get_mut()[front] ^= 0xff;

    let mut edited = base_img.clone();
    edited.text[3 * BLOCK] = 0xcc;
    let dirty = Dirty {
        base_id: state.as_ref().unwrap().id(),
        text: vec![3 * BLOCK..3 * BLOCK + 1],
        ..Default::default()
    };
    let written = edited
        .clone()
        .write_and_digest_over(&mut file, &mut state, Some(&dirty))
        .unwrap();
    let expected = edited.encode();
    assert_eq!(file.get_ref().as_slice(), expected.as_slice());
    assert_eq!(written.digest, crate::digest(&expected));

    let stale = Dirty {
        base_id: state.as_ref().unwrap().id() + 99,
        ..Default::default()
    };
    let cold = base_img
        .clone()
        .write_and_digest_over(&mut file, &mut state, Some(&stale))
        .unwrap();
    assert_eq!(cold.hashed, cold.blocks);
    assert_eq!(
        file.get_ref().as_slice(),
        base_img.clone().encode().as_slice()
    );
    assert_eq!(cold.digest, crate::digest(file.get_ref()));
}

#[test]
fn retained_partition_counts_skip_dense_rows_but_cannot_move_a_boundary() {
    use crate::geometry::{Part, partition_ranges};
    use std::cell::Cell;

    let part = |count| Part { count, cap: 8192 };
    let prior = [part(6000), part(0), part(2)];
    let mut sites: Vec<_> = (0..6000).map(|i| i * 8).collect();
    sites.extend([2 * BLOCK, 2 * BLOCK]);
    let probes = Cell::new(0);
    let ranges = partition_ranges(sites.len(), 3, &prior, |i| {
        probes.set(probes.get() + 1);
        sites[i]
    })
    .unwrap();
    assert_eq!(ranges, [0..6000, 6000..6000, 6000..6002]);
    assert_eq!(probes.get(), 4);

    // Both sides of the old boundary can move. A smaller band must still
    // reject the final record even if the old count covered it.
    for (first, second) in [(5999, 1), (6001, 0), (0, 1), (0, 0)] {
        let mut sites = vec![BLOCK - 1; first];
        sites.extend(std::iter::repeat_n(BLOCK, second));
        sites.push(2 * BLOCK);
        let split =
            |parts, hints: &[Part]| partition_ranges(sites.len(), parts, hints, |i| sites[i]);
        assert_eq!(split(4, &prior), split(4, &[]));
        assert_eq!(split(2, &prior), Err("a record lies outside its band"));
    }
}

#[test]
fn fresh_edit_streams_contiguous_text_and_permuted_fixups_across_blocks() {
    let mut img = sized(5);
    img.text[2 * BLOCK..3 * BLOCK].fill(0);
    let prototype = img.text_fixups[0];
    let mut expected = (0..6000)
        .map(|i| crate::Fixup {
            site: 8 * i + 1,
            ..prototype
        })
        .collect::<Vec<_>>();
    expected.push(crate::Fixup {
        site: 4 * BLOCK as u32 + 1,
        ..prototype
    });
    img.text_fixups = expected.iter().rev().copied().collect();
    let mut state = None;
    let mut file = Cursor::new(Vec::new());
    img.write_and_digest_over_ref(&mut file, &mut state, None)
        .unwrap();
    let original = file.get_ref().clone();
    for change in [4, 0] {
        let dirty = Dirty {
            base_id: state.as_ref().unwrap().id(),
            text_fixups_parts: vec![0],
            ..Default::default()
        };
        expected[4096].addend = prototype.addend + change;
        img.text_fixups = expected.iter().rev().copied().collect();
        let mut fresh = super::Cut {
            cut: u64::MAX,
            ..Default::default()
        };
        let written = img
            .write_and_digest_over_ref(&mut fresh, &mut state.clone(), Some(&dirty))
            .unwrap();
        assert_eq!(fresh.redundant_seeks, 0);
        let bytes = fresh.file.into_inner();
        let module = Module::parse(&bytes).unwrap();
        assert_eq!(module.text(), img.text);
        assert!(module.text_fixups().eq(expected.iter().copied()));
        assert_eq!(written.digest, crate::digest(&bytes));
        assert_eq!(original == bytes, change == 0);
        let updated = img
            .write_and_digest_over_ref(&mut file, &mut state, Some(&dirty))
            .unwrap();
        assert_eq!(updated.digest, written.digest);
        assert_eq!(file.get_ref(), &bytes);
    }
}

#[test]
fn fixup_order_tracks_moved_sites_and_current_values_across_writes() {
    let mut img = sized(3);
    let mut file = Cursor::new(Vec::new());
    let mut state = None;
    let fixup = img.text_fixups[0];
    let last = (2 * BLOCK + 8) as u32;
    for sites in [
        vec![last, 24, 8],
        vec![last, 24, 8],
        vec![24, last, 8],
        vec![8, 24],
        vec![last, 8],
    ] {
        img.text_fixups = sites
            .into_iter()
            .map(|site| crate::Fixup { site, ..fixup })
            .collect();
        img.text_fixups[0].addend += img.data_fixups[0].addend;
        img.data_fixups[0].addend ^= 4;
        img.write_and_digest_over_ref(&mut file, &mut state, None)
            .unwrap();
        let mut expected = img.clone();
        expected.text_fixups.sort_by_key(|f| f.site);
        assert_eq!(file.get_ref(), &expected.encode());
    }
}

#[test]
fn streamed_file_digest_matches_in_memory_digest_for_sealed_and_malformed_bytes() {
    use std::io::{Seek, SeekFrom, Write};
    let sealed = sized(32).encode();
    let mut cases = vec![sealed.clone()];
    for at in [0, 40, sealed.len() / 2, sealed.len() - 1] {
        let mut flipped = sealed.clone();
        flipped[at] ^= 0x5a;
        cases.push(flipped);
    }
    cases.push(sealed[..sealed.len() - 1].to_vec());
    cases.push([sealed.as_slice(), &[0]].concat());
    cases.push(sealed[..8].to_vec());
    for (case, bytes) in cases.iter().enumerate() {
        let mut file = tempfile();
        file.write_all(bytes).unwrap();
        let streamed = crate::digest_file(&mut file, bytes.len() as u64).unwrap();
        assert_eq!(streamed, crate::digest(bytes), "case {case}");
    }
    let mut longer = tempfile();
    longer.write_all(&sealed).unwrap();
    longer.seek(SeekFrom::Start(0)).unwrap();
    assert!(crate::digest_file(&mut longer, sealed.len() as u64 - 1).is_err());
}

fn tempfile() -> std::fs::File {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "hirsel-mod-digest-file-test-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    let _ = std::fs::remove_file(&path);
    file
}

#[test]
fn fresh_edit_finishes_at_the_table_and_clears_only_preexisting_padding() {
    let mut img = sized(8);
    let mut serving = Cursor::new(Vec::new());
    let mut state = None;
    img.write_and_digest_over_ref(&mut serving, &mut state, None)
        .unwrap();
    let layout = Module::parse(serving.get_ref()).unwrap().geometry().file();
    let table_end = layout.front + layout.blocks * crate::geometry::DIGEST;
    let payload = layout.sections[0].0;
    img.text[BLOCK] = 0xcc;
    let dirty = Dirty {
        base_id: state.as_ref().unwrap().id(),
        text: vec![BLOCK..BLOCK + 1],
        ..Default::default()
    };
    let expected = img.encode_ref();
    let mut fresh = super::Cut {
        cut: layout.front as u64,
        ..Default::default()
    };
    let written = img
        .write_and_digest_over_ref(&mut fresh, &mut state.clone(), Some(&dirty))
        .unwrap();
    assert_eq!(fresh.file.get_ref(), &expected);
    assert_eq!(written.digest, crate::digest(&expected));

    for len in [table_end - 1, table_end, table_end + 1, payload, layout.len] {
        let mut bytes = serving.get_ref().clone();
        bytes[table_end..payload].fill(0xa5);
        bytes.truncate(len);
        let mut reused = Cursor::new(bytes);
        let updated = img
            .write_and_digest_over_ref(&mut reused, &mut state.clone(), Some(&dirty))
            .unwrap();
        assert_eq!(reused.get_ref(), &expected, "prior length {len}");
        assert_eq!(updated.digest, written.digest);
    }
}

#[test]
fn fresh_output_ignores_stale_dirty_ranges_and_leaves_the_serving_file_untouched() {
    use std::os::unix::fs::FileExt;
    let mut img = sized(8);
    let mut serving = tempfile();
    let mut state = None;
    img.write_and_digest_over_ref(&mut serving, &mut state, None)
        .unwrap();
    let original = img.encode_ref();
    let stale = Dirty {
        base_id: state.as_ref().unwrap().id() + 1,
        ..Default::default()
    };
    img.text[2 * BLOCK..3 * BLOCK].fill(0);
    let mut next = tempfile();
    let written = img
        .write_and_digest_over_ref(&mut next, &mut state, Some(&stale))
        .unwrap();
    let mut bytes = vec![0; original.len()];
    next.read_exact_at(&mut bytes, 0).unwrap();
    assert_eq!(bytes, img.encode_ref());
    assert_eq!(written.digest, crate::digest(&bytes));
    serving.read_exact_at(&mut bytes, 0).unwrap();
    assert_eq!(bytes, original);
}

#[test]
fn damaged_predecessor_cannot_supply_a_clean_block_to_fresh_output() {
    use std::os::unix::fs::FileExt;
    let mut img = sized(8);
    let mut serving = tempfile();
    let mut state = None;
    let first = img
        .write_and_digest_over_ref(&mut serving, &mut state, None)
        .unwrap();
    let mut bytes = img.encode_ref();
    let text = Module::parse(&bytes).unwrap().geometry().file().sections[0].0;
    serving
        .write_all_at(&[0x01], (text + BLOCK) as u64)
        .unwrap();
    serving.read_exact_at(&mut bytes, 0).unwrap();
    assert!(matches!(
        crate::assemble(&bytes[..], first.digest, None),
        Err(crate::Refused::Digest)
    ));

    img.text[5 * BLOCK] = 0xcc;
    let dirty = Dirty {
        base_id: state.as_ref().unwrap().id(),
        text: vec![5 * BLOCK..5 * BLOCK + 1],
        ..Default::default()
    };
    let mut next = tempfile();
    let written = img
        .write_and_digest_over_ref(&mut next, &mut state, Some(&dirty))
        .unwrap();
    next.read_exact_at(&mut bytes, 0).unwrap();
    assert_eq!(bytes, img.encode_ref());
    assert_eq!(written.digest, crate::digest(&bytes));
}
