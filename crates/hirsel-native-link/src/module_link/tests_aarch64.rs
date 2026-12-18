use super::*;

#[derive(Clone, Copy)]
enum To {
    Text,
    Data,
    Import,
}

/// The linked section starts at the page-aligned text base.
const A: u64 = TEXT_BASE as u64;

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
    let linked = link(header, &[&obj.write().unwrap()], &root(), &[], vec![], None)?;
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
            data(36, Kind::Low12LoadData, DATA_START as i64 + 20),
            data(40, Kind::Low12AddData, DATA_START as i64 + 3),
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

#[test]
fn macho_text_aliases_do_not_shadow_exported_place_entries() {
    let mut obj = Object::new(
        BinaryFormat::MachO,
        Architecture::Aarch64,
        Endianness::Little,
    );
    let ret = 0xd65f_03c0u32.to_le_bytes();
    let code: Vec<u8> = std::iter::repeat_n(ret, 8).flatten().collect();
    let text = obj.add_section(b"__TEXT".to_vec(), b"__text".to_vec(), SectionKind::Text);
    obj.append_section_data(text, &code, 4);

    let add_text_sym = |obj: &mut Object<'_>, name: &str, value: u64, global: bool| {
        obj.add_symbol(Symbol {
            name: name.as_bytes().to_vec(),
            value,
            size: 0,
            kind: SymbolKind::Text,
            scope: if global {
                SymbolScope::Linkage
            } else {
                SymbolScope::Compilation
            },
            weak: false,
            section: Home::Section(text),
            flags: SymbolFlags::None,
        })
    };

    let act_name = "h1111111111111111111111111111111111111111111111111111111111111111";
    let fact_name = "h2222222222222222222222222222222222222222222222222222222222222222";
    let key_name = "h3333333333333333333333333333333333333333333333333333333333333333";
    let rel_name = "h4444444444444444444444444444444444444444444444444444444444444444";

    // Local FDE / assembler aliases and global debug aliases at the exact same
    // addresses as the exported Place entry points.
    add_text_sym(&mut obj, "ltmp0", 0, false);
    add_text_sym(&mut obj, "hirsel.fde.0", 0, false);
    add_text_sym(&mut obj, "__hirsel_debug_factory_0", 0, true);
    let factory_sym = add_text_sym(&mut obj, hirsel_mod::SERVING_FACTORY, 0, true);

    add_text_sym(&mut obj, "hirsel.fde.1", 4, false);
    add_text_sym(&mut obj, "__hirsel_debug_install_0", 4, true);
    add_text_sym(&mut obj, hirsel_mod::CLASS_INSTALL, 4, true);

    add_text_sym(&mut obj, "hirsel.fde.2", 8, false);
    add_text_sym(&mut obj, "__hirsel_debug_prepare_0", 8, true);
    add_text_sym(&mut obj, hirsel_mod::PREPARE, 8, true);

    add_text_sym(&mut obj, "hirsel.fde.3", 12, false);
    let act_sym = add_text_sym(&mut obj, act_name, 12, true);

    add_text_sym(&mut obj, "hirsel.fde.4", 16, false);
    let fact_sym = add_text_sym(&mut obj, fact_name, 16, true);

    add_text_sym(&mut obj, "hirsel.fde.5", 20, false);
    let key_sym = add_text_sym(&mut obj, key_name, 20, true);

    add_text_sym(&mut obj, "hirsel.fde.6", 24, false);
    let rel_sym = add_text_sym(&mut obj, rel_name, 24, true);

    // Standalone local helper with no global at its offset must retain its span.
    add_text_sym(&mut obj, "local_helper", 28, false);

    let desc_sec = obj.add_section(
        b"__DATA".to_vec(),
        b"__const".to_vec(),
        SectionKind::ReadOnlyData,
    );
    let add_descriptor = |obj: &mut Object<'_>, name: &str, target: SymbolId| {
        let offset = obj.append_section_data(desc_sec, &[0u8; hirsel_mod::DESCRIPTOR], 8);
        let desc = obj.add_symbol(Symbol {
            name: name.as_bytes().to_vec(),
            value: offset,
            size: 0,
            kind: SymbolKind::Data,
            scope: SymbolScope::Linkage,
            weak: false,
            section: Home::Section(desc_sec),
            flags: SymbolFlags::None,
        });
        obj.add_relocation(
            desc_sec,
            Relocation {
                offset,
                symbol: target,
                addend: 0,
                flags: RelocationFlags::MachO {
                    r_type: object::macho::ARM64_RELOC_UNSIGNED,
                    r_pcrel: false,
                    r_length: 3,
                },
            },
        )
        .unwrap();
        obj.add_relocation(
            desc_sec,
            Relocation {
                offset,
                symbol: desc,
                addend: 0,
                flags: RelocationFlags::MachO {
                    r_type: object::macho::ARM64_RELOC_SUBTRACTOR,
                    r_pcrel: false,
                    r_length: 3,
                },
            },
        )
        .unwrap();
    };

    let act_desc = format!("{act_name}_desc");
    let srv_desc = format!("{}_desc", hirsel_mod::SERVING_FACTORY);
    let fact_desc = "fact_explicit_desc";
    let key_desc = "key_explicit_desc";
    let rel_desc = "rel_explicit_desc";
    add_descriptor(&mut obj, &act_desc, act_sym);
    add_descriptor(&mut obj, &srv_desc, factory_sym);
    add_descriptor(&mut obj, fact_desc, fact_sym);
    add_descriptor(&mut obj, key_desc, key_sym);
    add_descriptor(&mut obj, rel_desc, rel_sym);

    let bytes = obj.write().unwrap();
    let roots = [
        Root {
            role: hirsel_mod::EntryRole::Activation,
            identity: ContentHash([0x11; 32]),
            symbol: act_name,
            descriptor: Some(&act_desc),
            signature: ContentHash([0x21; 32]),
            waits: false,
        },
        Root {
            role: hirsel_mod::EntryRole::ServingFactory,
            identity: ContentHash([0x12; 32]),
            symbol: hirsel_mod::SERVING_FACTORY,
            descriptor: Some(&srv_desc),
            signature: ContentHash([0x22; 32]),
            waits: false,
        },
        Root {
            role: hirsel_mod::EntryRole::ClassInstall,
            identity: ContentHash([0x13; 32]),
            symbol: hirsel_mod::CLASS_INSTALL,
            descriptor: None,
            signature: ContentHash([0x23; 32]),
            waits: false,
        },
        Root {
            role: hirsel_mod::EntryRole::Prepare,
            identity: ContentHash([0x14; 32]),
            symbol: hirsel_mod::PREPARE,
            descriptor: None,
            signature: ContentHash([0x24; 32]),
            waits: false,
        },
    ];
    let local_callables = [
        LocalCallable {
            identity: ContentHash([0x22; 32]),
            descriptor: fact_desc,
        },
        LocalCallable {
            identity: ContentHash([0x33; 32]),
            descriptor: key_desc,
        },
        LocalCallable {
            identity: ContentHash([0x44; 32]),
            descriptor: rel_desc,
        },
    ];
    let binding = Binding {
        accessors: [
            Some(ContentHash([0x22; 32])),
            Some(ContentHash([0x33; 32])),
            Some(ContentHash([0x44; 32])),
        ],
        class_install: Some(hirsel_mod::PinnedDescriptor {
            identity: vec![hirsel_core_ids::CODE_IDENTITY_VERSION, 1],
            revision: ContentHash([0x51; 32]),
        }),
        prepare: Some(hirsel_mod::PinnedDescriptor {
            identity: vec![hirsel_core_ids::CODE_IDENTITY_VERSION, 2],
            revision: ContentHash([0x52; 32]),
        }),
        table: (8, 8),
        ..Default::default()
    };

    let encoded = link(
        Header {
            target: Target::Aarch64Darwin,
            ..header()
        },
        &[&bytes],
        &roots,
        &local_callables,
        vec![],
        Some(binding),
    )
    .unwrap()
    .encode();

    let module = Module::parse(&encoded).expect("Mach-O Place module must pass Module::parse");
    let spans: Vec<(&str, u32)> = module
        .spans()
        .map(|(span, name)| (name, span.length))
        .collect();
    assert!(
        spans.contains(&(hirsel_mod::SERVING_FACTORY, 4)),
        "{spans:?}"
    );
    assert!(spans.contains(&(hirsel_mod::CLASS_INSTALL, 4)), "{spans:?}");
    assert!(spans.contains(&(hirsel_mod::PREPARE, 4)), "{spans:?}");
    assert!(spans.contains(&(hirsel_mod::ACTIVATOR, 4)), "{spans:?}");
    assert!(spans.contains(&("local_helper", 4)), "{spans:?}");
    assert!(
        spans
            .iter()
            .all(|(name, _)| !name.starts_with("hirsel.fde.")
                && !name.starts_with("__hirsel_debug_")
                && *name != "ltmp0"),
        "alias symbols must not appear as function spans: {spans:?}"
    );
}

#[test]
fn aarch64_branch26_patches_only_b_or_bl_within_its_signed_reach() {
    let branch = |word: u32, addend: i64| {
        let mut obj = Object::new(BinaryFormat::Elf, Architecture::Aarch64, Endianness::Little);
        let text = section(&mut obj, ".text", SectionKind::Text, &word.to_le_bytes(), 4);
        let target = symbol(&mut obj, ENTRY, Some((text, 4)), true);
        relocate(&mut obj, text, 0, target, elf::R_AARCH64_JUMP26, addend);
        let header = Header {
            target: Target::Aarch64Linux,
            ..header()
        };
        link(header, &[&obj.write().unwrap()], &root(), &[], vec![], None)
    };
    for (word, addend, patched) in [
        (0x1400_0000u32, (1 << 27) - 4, 0x15ff_ffffu32),
        (0x1400_0000, -(1 << 27), 0x1600_0000),
        (0x9400_0000, (1 << 27) - 4, 0x95ff_ffff),
        (0x9400_0000, -(1 << 27), 0x9600_0000),
        (0x9400_0000, -4, 0x97ff_ffff),
        (0x17ff_ffff, 8, 0x1400_0002),
    ] {
        let image = branch(word, addend).unwrap();
        let mut expected = patched.to_le_bytes().to_vec();
        expected.extend(0xd420_0000u32.to_le_bytes().repeat(3));
        assert_eq!(image.text[TEXT_BASE..], expected, "{word:#x} {addend}");
    }
    for addend in [1 << 27, -(1 << 27) - 4, i64::MAX - 3, i64::MIN] {
        assert_eq!(
            branch(0x9400_0000, addend).unwrap_err(),
            "a branch farther than 128 MiB"
        );
    }
    for addend in [(1 << 27) - 3, -(1 << 27) + 2, (1 << 27) + 1, -(1 << 27) - 1] {
        assert_eq!(
            branch(0x1400_0000, addend).unwrap_err(),
            "a misaligned branch"
        );
    }
    for word in [
        0x5400_0000u32,
        0xb400_0000,
        0x1000_0000,
        0x1800_0000,
        0xd65f_03c0,
    ] {
        assert_eq!(
            branch(word, 0).unwrap_err(),
            format!("a branch relocation on {word:#010x}")
        );
    }
}

#[test]
fn fixed_component_forms_the_local_address_without_a_pointer_slot() {
    let mut obj = Object::new(BinaryFormat::Elf, Architecture::Aarch64, Endianness::Little);
    let code = words(&[0x9000_0004, 0xf940_0083, 0xd65f_03c0]);
    let text = section(&mut obj, ".text", SectionKind::Text, &code, 4);
    symbol(&mut obj, ENTRY, Some((text, code.len() as u64)), true);
    let data = section(
        &mut obj,
        ".rodata",
        SectionKind::ReadOnlyData,
        &[0x51; 8],
        8,
    );
    let k = symbol(&mut obj, "literal", Some((data, 8)), false);
    relocate(&mut obj, text, 0, k, elf::R_AARCH64_ADR_GOT_PAGE, 0);
    relocate(&mut obj, text, 4, k, elf::R_AARCH64_LD64_GOT_LO12_NC, 0);
    let header = Header {
        target: Target::Aarch64Linux,
        ..header()
    };
    let mut unit = link_component(
        header,
        &obj.write().unwrap(),
        root().into_iter().next().unwrap(),
    )
    .unwrap();
    assert!(unit.data_fixups.is_empty());
    let mut data = vec![0; hirsel_mod::SLOTS];
    data.extend_from_slice(&unit.data);
    let start = unit.entries[0].text as u64;
    let data_at = unit.text.len().next_multiple_of(4096) as u64;
    hirsel_mod::fixup::apply(
        Arch::Aarch64,
        (&mut unit.text, 0),
        (&mut data, data_at),
        unit.text_fixups.into_iter(),
        std::iter::empty(),
    )
    .unwrap();
    let adrp = word(&unit.text, start);
    let low = word(&unit.text, start + 4);
    assert_eq!(low & 0xffc0_03ff, 0x9100_0083);
    for base in [0x1000, 0x4030_0000] {
        let addr = paired(base + start, adrp, low, 0);
        let offset = (addr - base - data_at) as usize;
        assert_eq!(&data[offset..offset + 8], &[0x51; 8]);
    }
}
