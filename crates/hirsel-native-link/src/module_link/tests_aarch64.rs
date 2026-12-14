use super::*;

#[derive(Clone, Copy)]
enum To {
    Text,
    Data,
    Import,
}

/// The linked section starts on page 2: its first byte is text address 8192.
const A: u64 = 8192;

pub(super) fn words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// Link one two-page AArch64 text section whose relocations name its own start,
/// the start of a 64-byte data section or an import, plus an addend.
fn arm(
    mut code: Vec<u8>,
    relocations: &[(u64, elf::RelocationType, To, i64)],
) -> Result<(Vec<u8>, Vec<Fixup>), String> {
    code.resize(8192, 0);
    let mut obj = Object::new(BinaryFormat::Elf, Architecture::Aarch64, Endianness::Little);
    let text = section(&mut obj, ".text", SectionKind::Text, &code, 4);
    let entry = symbol(&mut obj, ENTRY, Some((text, code.len() as u64)), true);
    let data = section(&mut obj, ".rodata", SectionKind::ReadOnlyData, &[0; 64], 16);
    let there = symbol(&mut obj, "there", Some((data, 64)), false);
    let alloc = symbol(&mut obj, "hirsel_core_alloc", None, true);
    for &(at, kind, to, addend) in relocations {
        let target = match to {
            To::Text => entry,
            To::Data => there,
            To::Import => alloc,
        };
        relocate(&mut obj, text, at, target, kind, addend);
    }
    let header = Header {
        target: Target::Aarch64Linux,
        ..header()
    };
    let linked = link(header, &[&obj.write().unwrap()], &root(), vec![], None)?;
    let fixups = Module::parse(&linked.encode_ref())
        .unwrap()
        .text_fixups()
        .collect();
    Ok((linked.text[A as usize..A as usize + 8192].to_vec(), fixups))
}

pub(super) fn word(text: &[u8], at: u64) -> u32 {
    u32::from_le_bytes(text[at as usize..at as usize + 4].try_into().unwrap())
}

/// The address an ADRP at `pc` paired with a low-12 field of `scale` forms,
/// decoded per the Arm ARM rather than by the linker's encoder.
pub(super) fn paired(pc: u64, adrp: u32, low: u32, scale: u32) -> u64 {
    let imm = i64::from((adrp >> 5 & 0x7_ffff) << 2 | adrp >> 29 & 3);
    let pages = imm << 43 >> 43;
    (pc & !0xfff).wrapping_add_signed(pages << 12) + (u64::from(low >> 10 & 0xfff) << scale)
}

#[test]
fn page_and_low12_references_encode_both_sides_of_a_page_edge() {
    use elf::*;
    let code = {
        let mut code = words(&[
            0x9000_0000, // 0: adrp x0
            0x9000_0001, // 4: adrp x1
            0x9100_0000, // 8: add x0, x0
            0x9100_0021, // 12: add x1, x1
            0xf940_0022, // 16: ldr x2, [x1]
            0x3dc0_0023, // 20: ldr q3, [x1]
            0x3940_0004, // 24: ldrb w4, [x0]
            0xf980_0020, // 28: prfm pldl1keep, [x1]
            0x9000_0006, // 32: adrp x6
            0xb940_0000, // 36: ldr w0, [x0]
            0x9100_0000, // 40: add x0, x0
        ]);
        code.resize(4096, 0);
        code.extend(words(&[0x9000_0005])); // 4096: adrp x5
        code
    };
    let (text, fixups) = arm(
        code,
        &[
            (0, R_AARCH64_ADR_PREL_PG_HI21, To::Text, 4095),
            (4, R_AARCH64_ADR_PREL_PG_HI21, To::Text, 4096),
            (8, R_AARCH64_ADD_ABS_LO12_NC, To::Text, 4095),
            (12, R_AARCH64_ADD_ABS_LO12_NC, To::Text, 4096),
            (16, R_AARCH64_LDST64_ABS_LO12_NC, To::Text, 4096 + 8),
            (20, R_AARCH64_LDST128_ABS_LO12_NC, To::Text, 4096 + 0xff0),
            (24, R_AARCH64_LDST8_ABS_LO12_NC, To::Text, 4095),
            (28, R_AARCH64_LDST64_ABS_LO12_NC, To::Text, 4096 + 0xff8),
            (32, R_AARCH64_ADR_PREL_PG_HI21, To::Text, 8192),
            (36, R_AARCH64_LDST32_ABS_LO12_NC, To::Data, 20),
            (40, R_AARCH64_ADD_ABS_LO12_NC, To::Data, 3),
            (4096, R_AARCH64_ADR_PREL_PG_HI21, To::Text, 4095),
        ],
    )
    .unwrap();
    // Sites on page 2 name page 2 (+0), page 3 (+1) and page 4 (+2); the
    // site at 4096 is on page 3 and names page 2 (-1, all 21 bits set).
    for (at, patched) in [
        (0, 0x9000_0000u32),
        (4, 0xb000_0001),
        (8, 0x913f_fc00),
        (12, 0x9100_0021),
        (16, 0xf940_0422),
        (20, 0x3dc3_fc23),
        (24, 0x397f_fc04),
        (28, 0xf987_fc20),
        (32, 0xd000_0006),
        (4096, 0xf0ff_ffe5),
    ] {
        assert_eq!(word(&text, at), patched, "{at}");
    }
    for (adrp, low, scale, addend) in [
        (0, 8, 0, 4095),
        (4, 12, 0, 4096),
        (4, 16, 3, 4096 + 8),
        (4, 20, 4, 4096 + 0xff0),
        (0, 24, 0, 4095),
        (4, 28, 3, 4096 + 0xff8),
    ] {
        let pc = A + adrp;
        let formed = paired(pc, word(&text, adrp), word(&text, low), scale);
        assert_eq!(formed, A + addend, "{adrp} with {low}");
    }
    // Data sits behind the loader's D, so its references stay fixups.
    let data = |site, kind, addend| Fixup {
        site: A as u32 + site,
        kind,
        bias: 0,
        addend,
    };
    assert_eq!(
        fixups,
        [
            data(36, Kind::Low12LoadData, 4096 + 20),
            data(40, Kind::Low12AddData, 4096 + 3),
        ]
    );
}

#[test]
fn a_low12_endpoint_the_access_size_would_truncate_is_refused() {
    use elf::*;
    for (op, to, addend, low, size) in [
        (0x7940_0000u32, To::Text, 4095, 0xfff, 2), // ldrh
        (0xb940_0000, To::Text, 4098, 0x2, 4),      // ldr w
        (0xf940_0000, To::Text, 4100, 0x4, 8),      // ldr x
        (0x3dc0_0000, To::Text, 4104, 0x8, 16),     // ldr q
        (0xf940_0000, To::Data, 20, 0x14, 8),
        (0x3dc0_0000, To::Data, 8, 0x8, 16),
    ] {
        let kind = match size {
            2 => R_AARCH64_LDST16_ABS_LO12_NC,
            4 => R_AARCH64_LDST32_ABS_LO12_NC,
            8 => R_AARCH64_LDST64_ABS_LO12_NC,
            _ => R_AARCH64_LDST128_ABS_LO12_NC,
        };
        assert_eq!(
            arm(words(&[op]), &[(0, kind, to, addend)]).unwrap_err(),
            format!("a low-12 offset {low:#x} misaligned for a {size}-byte access"),
            "{op:#x} {addend}"
        );
    }
}

#[test]
fn a_page_or_low12_relocation_on_another_instruction_is_refused() {
    use elf::*;
    let adrp = (R_AARCH64_ADR_PREL_PG_HI21, "an ADRP");
    let add = (R_AARCH64_ADD_ABS_LO12_NC, "an ADD");
    let load = (R_AARCH64_LDST64_ABS_LO12_NC, "a load or store");
    let got_page = (R_AARCH64_ADR_GOT_PAGE, "an ADRP");
    let got_load = (R_AARCH64_LD64_GOT_LO12_NC, "a slot load");
    for (op, (kind, name), to) in [
        (0x1000_0000u32, adrp, To::Text), // adr
        (0x9100_0000, adrp, To::Data),    // add
        (0xb100_0000, add, To::Text),     // adds
        (0x9140_0000, add, To::Text),     // add, lsl 12
        (0xd100_0000, add, To::Data),     // sub
        (0xf840_0000, load, To::Text),    // ldur
        (0xa940_0000, load, To::Text),    // ldp
        (0xb9c0_0000, load, To::Data),    // unallocated: size 2, opc 3
        (0xf9c0_0000, load, To::Text),    // unallocated: size 3, opc 3
        (0x7dc0_0000, load, To::Text),    // unallocated: vector size 1, opc 3
        (0x9100_0000, got_page, To::Import),
        (0xb940_0000, got_load, To::Import), // ldr w
        (0xf900_0000, got_load, To::Import), // str x
    ] {
        assert_eq!(
            arm(words(&[op]), &[(0, kind, to, 0)]).unwrap_err(),
            format!("{name} relocation on {op:#010x}")
        );
    }
}

#[test]
fn a_misaligned_site_is_refused_even_when_its_endpoint_shares_the_residue() {
    use elf::*;
    // Each site is two bytes into a word and each target two bytes into one,
    // so every distance and low-12 field alone would look aligned.
    for (op, kind, to, addend) in [
        (0x1400_0000u32, R_AARCH64_JUMP26, To::Text, 6),
        (0x9000_0000, R_AARCH64_ADR_PREL_PG_HI21, To::Text, 4098),
        (0x9100_0000, R_AARCH64_ADD_ABS_LO12_NC, To::Text, 4098),
        (0xf940_0000, R_AARCH64_LDST64_ABS_LO12_NC, To::Data, 2),
        (0x9000_0000, R_AARCH64_ADR_GOT_PAGE, To::Import, 0),
        (0xf940_0000, R_AARCH64_LD64_GOT_LO12_NC, To::Import, 0),
    ] {
        let mut code = vec![0; 2];
        code.extend(op.to_le_bytes());
        assert_eq!(
            arm(code, &[(2, kind, to, addend)]).unwrap_err(),
            "a misaligned AArch64 instruction",
            "{op:#x}"
        );
    }
}
