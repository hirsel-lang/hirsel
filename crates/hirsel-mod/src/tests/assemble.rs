use super::image;
use crate::{
    BLOCK, Density, Image, Refused, Source, Verified, VerifiedFile, assemble, assemble_file, named,
};
use std::cell::Cell;
use std::io;
use std::os::unix::fs::FileExt;

struct Counted<'a> {
    bytes: &'a [u8],
    read: Cell<u64>,
}

impl Source for Counted<'_> {
    fn len(&self) -> io::Result<u64> {
        Source::len(self.bytes)
    }
    fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<()> {
        self.read.set(self.read.get() + buf.len() as u64);
        self.bytes.read_at(buf, offset)
    }
}

fn sized(blocks: usize) -> Image {
    let mut image = image();
    image.header.density = Density::Edit;
    image.text = vec![0x90; blocks * BLOCK];
    image.spans[0].length = image.text.len() as u32;
    image
}

#[test]
fn encoding_orders_permuted_fixups_across_blocks() {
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
    let bytes = img.encode_ref();
    let module = crate::Module::parse(&bytes).unwrap();
    assert_eq!(module.text(), img.text);
    assert!(module.text_fixups().eq(expected));
    assert_eq!(named(&bytes[..]).unwrap().1, crate::digest(&bytes));
}

fn verified(bytes: &[u8]) -> Verified {
    let (_, digest) = named(bytes).unwrap();
    let cold = assemble(bytes, digest, None).unwrap();
    assert_eq!(cold.reused, 0);
    cold.module
}

fn edited(blocks: usize) -> Vec<u8> {
    let mut image = sized(blocks);
    image.text[2 * BLOCK + 5] = 0xcc;
    image.encode()
}

#[test]
fn an_edit_reads_the_blocks_it_changed_and_not_the_module() {
    let mut past_table = Vec::new();
    for blocks in [8, 16] {
        let before = sized(blocks).encode();
        let after = edited(blocks);
        let (_, digest) = named(&after[..]).unwrap();
        let source = Counted {
            bytes: &after,
            read: Cell::new(0),
        };
        let assembly = assemble(&source, digest, Some(verified(&before))).unwrap();
        assert_eq!(assembly.module.bytes(), &after[..]);
        assert_eq!(assembly.module.digest(), crate::digest(&after));
        assert_eq!(assembly.read, 1);
        let module = crate::Module::parse(&after).unwrap();
        let file = module.geometry().file();
        assert_eq!(assembly.reused, file.blocks - 1);
        let front_and_table = (file.front + 32 * file.blocks) as u64;
        assert_eq!(source.read.get(), front_and_table + BLOCK as u64);
        past_table.push(source.read.get() - 32 * file.blocks as u64 - file.front as u64);
    }
    assert_eq!(past_table[0], past_table[1]);
}

#[test]
fn a_tampered_changed_block_is_refused() {
    let before = sized(8).encode();
    let after = edited(8);
    let (_, digest) = named(&after[..]).unwrap();
    let text = crate::Module::parse(&after)
        .unwrap()
        .geometry()
        .file()
        .sections[0]
        .0;
    let mut tampered = after.clone();
    tampered[text + 2 * BLOCK + 6] ^= 1;
    for base in [Some(verified(&before)), None] {
        assert_eq!(
            assemble(&tampered[..], digest, base).err(),
            Some(Refused::Digest)
        );
    }
}

#[test]
fn a_tampered_unchanged_block_serves_the_verified_bytes_or_is_refused() {
    let before = sized(8).encode();
    let after = edited(8);
    let (_, digest) = named(&after[..]).unwrap();
    let text = crate::Module::parse(&after)
        .unwrap()
        .geometry()
        .file()
        .sections[0]
        .0;
    let mut tampered = after.clone();
    tampered[text + 3] = 0xcc;
    let assembly = assemble(&tampered[..], digest, Some(verified(&before))).unwrap();
    assert_eq!(assembly.module.bytes(), &after[..]);
    assert_eq!(
        assemble(&tampered[..], digest, None).err(),
        Some(Refused::Digest)
    );
}

#[test]
fn another_digest_reads_no_block() {
    let after = edited(8);
    let (_, mut digest) = named(&after[..]).unwrap();
    digest.0[0] ^= 1;
    let source = Counted {
        bytes: &after,
        read: Cell::new(0),
    };
    let base = verified(&sized(8).encode());
    assert_eq!(
        assemble(&source, digest, Some(base)).err(),
        Some(Refused::Digest)
    );
    let file = crate::Module::parse(&after).unwrap().geometry().file();
    assert_eq!(source.read.get(), (file.front + 32 * file.blocks) as u64);
}

fn temp_backing() -> io::Result<std::fs::File> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "hirsel-mod-assemble-test-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    let _ = std::fs::remove_file(&path);
    Ok(file)
}

fn read_all(verified: &VerifiedFile) -> Vec<u8> {
    let mut out = vec![0u8; verified.len()];
    verified.file().read_exact_at(&mut out, 0).unwrap();
    out
}

fn verified_file(bytes: &[u8]) -> VerifiedFile {
    let (_, digest) = named(bytes).unwrap();
    let cold = assemble_file(bytes, digest, None, temp_backing).unwrap();
    assert_eq!(cold.reused, 0);
    assert_eq!(read_all(&cold.module), bytes);
    cold.module
}

#[test]
fn assemble_file_edit_reads_only_changed_blocks_and_matches_bytes() {
    let before = sized(8).encode();
    let after = edited(8);
    let (_, digest) = named(&after[..]).unwrap();
    let source = Counted {
        bytes: &after,
        read: Cell::new(0),
    };
    let assembly =
        assemble_file(&source, digest, Some(verified_file(&before)), temp_backing).unwrap();
    assert_eq!(read_all(&assembly.module), after);
    assert_eq!(assembly.module.digest(), crate::digest(&after));
    assert_eq!(assembly.read, 1);
    let file = crate::Module::parse(&after).unwrap().geometry().file();
    assert_eq!(assembly.reused, file.blocks - 1);
    let front_and_table = (file.front + 32 * file.blocks) as u64;
    assert_eq!(source.read.get(), front_and_table + BLOCK as u64);
}

#[test]
fn assemble_file_refuses_tampered_changed_block_and_preserves_unchanged_base() {
    let before = sized(8).encode();
    let after = edited(8);
    let (_, digest) = named(&after[..]).unwrap();
    let text = crate::Module::parse(&after)
        .unwrap()
        .geometry()
        .file()
        .sections[0]
        .0;

    let mut tampered_changed = after.clone();
    tampered_changed[text + 2 * BLOCK + 6] ^= 1;
    assert_eq!(
        assemble_file(
            &tampered_changed[..],
            digest,
            Some(verified_file(&before)),
            temp_backing
        )
        .err(),
        Some(Refused::Digest)
    );

    let mut tampered_unchanged = after.clone();
    tampered_unchanged[text + 3] = 0xcc;
    let assembly = assemble_file(
        &tampered_unchanged[..],
        digest,
        Some(verified_file(&before)),
        temp_backing,
    )
    .unwrap();
    assert_eq!(read_all(&assembly.module), after);
}

#[test]
fn assemble_file_overwrites_nonzero_block_with_zeros_on_edit() {
    let before = sized(8).encode();
    let mut zeroed_img = sized(8);
    zeroed_img.text[2 * BLOCK..3 * BLOCK].fill(0);
    let after = zeroed_img.encode();
    let (_, digest) = named(&after[..]).unwrap();
    let assembly = assemble_file(
        &after[..],
        digest,
        Some(verified_file(&before)),
        temp_backing,
    )
    .unwrap();
    assert_eq!(assembly.read, 1);
    assert_eq!(read_all(&assembly.module), after);
}

#[test]
fn assemble_file_writes_zero_pages_sparsely() {
    use std::os::unix::fs::MetadataExt;
    let mut img = sized(64);
    img.text.fill(0);
    img.text[0] = 0xc3;
    let bytes = img.encode();
    let base = verified_file(&bytes);
    let allocated = base.file().metadata().unwrap().blocks() * 512;
    assert!(
        allocated < (bytes.len() as u64) / 2,
        "expected sparse backing file: allocated={allocated} bytes, logical={}",
        bytes.len()
    );
}

#[test]
fn successive_discarded_edits_reread_the_union_of_displaced_blocks() {
    let a = sized(8).encode();
    let mut image = sized(8);
    let mut base = verified_file(&a);
    for block in [1usize, 3, 5] {
        image.text[block * BLOCK + 4] = 0xcc;
        let bytes = image.encode_ref();
        let digest = crate::digest(&bytes);
        crate::Module::parse(&read_all(&base)).unwrap();
        base.mark_validated();
        let edit = assemble_file(&bytes, digest, Some(base), temp_backing).unwrap();
        assert_eq!(edit.read, block.div_ceil(2));
        assert_eq!(read_all(&edit.module), bytes);
        base = edit.module;
        base.exclude_changed(edit.delta.unwrap());
    }
    let restored = assemble_file(&a, crate::digest(&a), Some(base), temp_backing).unwrap();
    assert_eq!(restored.read, 3);
    assert_eq!(read_all(&restored.module), a);
}

#[test]
fn changing_architecture_rechecks_even_unchanged_fixup_records() {
    let mut image = sized(8);
    let bytes = image.encode_ref();
    crate::Module::parse(&bytes).unwrap();
    let mut base = verified_file(&bytes);
    base.mark_validated();
    image.header.target = hirsel_core_layout::Target::Aarch64Linux;
    let bytes = image.encode_ref();
    let edit = assemble_file(&bytes, crate::digest(&bytes), Some(base), temp_backing).unwrap();
    assert!(edit.delta.is_none());
    assert_eq!(
        crate::Module::parse(&read_all(&edit.module)).err(),
        Some(crate::Malformed::TextFixups)
    );
}
