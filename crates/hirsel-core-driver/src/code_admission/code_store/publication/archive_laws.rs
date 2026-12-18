use super::*;
use hirsel_code_admission::foreign::SealedArchive;
use hirsel_core_ir::decode::DecodeBudget;
use std::fmt::Write as _;

fn field<'a>(input: &mut &'a [u8]) -> &'a [u8] {
    let len = u64::from_le_bytes(input.split_off(..8).unwrap().try_into().unwrap());
    input.split_off(..usize::try_from(len).unwrap()).unwrap()
}

fn archive_ref(raw: &[u8]) -> ObjectRef {
    ObjectRef {
        hash: ObjectKind::ForeignArchive.hash(raw),
        len: raw.len() as u64,
    }
}

pub(super) fn cases(fixture: &Fixture) {
    // Only the platform object writer lives here. Hirsel assembles the
    // archives and emits the same pinned bytes it passed to its reader.
    let mut members = String::new();
    for (name, data) in [
        ("elf_unit", elf_member(false, true, false)),
        ("elf_weak", elf_member(true, true, false)),
        ("elf_no_stack", elf_member(false, false, false)),
        ("elf_extra", elf_member(false, true, true)),
        ("elf_versions", elf_symbols(false, true, false, true)),
        ("apple_unit", apple_member(1, 26 << 16, true)),
        ("apple_platform_mismatch", apple_member(2, 26 << 16, true)),
        (
            "apple_version_mismatch",
            apple_member(1, (26 << 16) + 1, true),
        ),
        ("apple_data", apple_member(1, 26 << 16, false)),
    ] {
        writeln!(
            members,
            "fn {name}() -> Bytes {{ {} }}",
            bytes_literal(&data)
        )
        .unwrap();
    }
    let law = "tests/foreign_rows";
    let source = fixture_code(fixture, law, &members);
    let output = law_output(&source, &[law, "tests/archive_examples"]);
    let mut input = output.as_slice();
    let leaf = &fixture.recipe.foreign_modules[0];
    for (headers, count, refused) in [(false, 13, 9), (true, 14, 12)] {
        let mut rejected = 0;
        for i in 0..count {
            let raw = field(&mut input);
            let object = archive_ref(raw);
            assert_eq!(field(&mut input), object.hash.0);
            let target = std::str::from_utf8(field(&mut input)).unwrap();
            let expected = std::str::from_utf8(field(&mut input)).unwrap();
            let opened = SealedArchive::open(
                raw.to_vec(),
                object,
                &leaf.module,
                target,
                None,
                &DecodeBudget::fixture().debit(),
            );
            let result = opened.and_then(|archive| {
                if headers {
                    archive.check_headers(object, leaf, target, None)?;
                }
                Ok(())
            });
            match result {
                Ok(()) => assert!(expected.is_empty(), "archive {i}: expected {expected}"),
                Err(hirsel_code_admission::AdmissionError::Refused(why)) => {
                    assert!(!expected.is_empty());
                    assert_eq!(why, expected, "archive {i}");
                    rejected += 1;
                }
                Err(other) => panic!("unexpected archive refusal {i}: {other:?}"),
            }
        }
        assert_eq!(rejected, refused);
    }
    link_cases(leaf, &mut input);
    versioned_link(field(&mut input).to_vec());
    assert!(input.is_empty());
}

fn elf_member(weak: bool, stack: bool, extra: bool) -> Vec<u8> {
    elf_symbols(weak, stack, extra, false)
}

fn elf_symbols(weak: bool, stack: bool, extra: bool, versions: bool) -> Vec<u8> {
    use object::write::{Object, StandardSection, Symbol, SymbolSection};
    use object::{
        Architecture, BinaryFormat, Endianness, SectionKind, SymbolFlags, SymbolKind, SymbolScope,
    };
    let mut elf = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let text = elf.section_id(StandardSection::Text);
    elf.append_section_data(text, &[0xc3], 1);
    let mut define = |name: &[u8]| {
        elf.add_symbol(Symbol {
            name: name.to_vec(),
            value: 0,
            size: 1,
            kind: SymbolKind::Text,
            scope: SymbolScope::Dynamic,
            weak,
            section: SymbolSection::Section(text),
            flags: SymbolFlags::None,
        });
    };
    define(b"hfl_f");
    if extra {
        define(b"alien");
    }
    if versions {
        define(b"hfl_g@@v");
        for name in [b"hfl_g".as_slice(), b"hfl_g@v", b"hfl_g@w"] {
            elf.add_symbol(Symbol {
                name: name.to_vec(),
                value: 0,
                size: 0,
                kind: SymbolKind::Text,
                scope: SymbolScope::Dynamic,
                weak: false,
                section: SymbolSection::Undefined,
                flags: SymbolFlags::None,
            });
        }
    }
    if stack {
        elf.add_section(vec![], b".note.GNU-stack".to_vec(), SectionKind::Note);
    }
    let abi = elf.add_section(vec![], b".hirsel_abi".to_vec(), SectionKind::ReadOnlyData);
    elf.append_section_data(abi, b"hfl_f stack () -> ()\n", 1);
    elf.write().unwrap()
}

fn apple_member(platform: u32, minos: u32, text: bool) -> Vec<u8> {
    use object::write::{
        MachOBuildVersion, Mangling, Object, StandardSection, Symbol, SymbolSection,
    };
    use object::{
        Architecture, BinaryFormat, Endianness, SectionKind, SymbolFlags, SymbolKind, SymbolScope,
    };
    let mut file = Object::new(
        BinaryFormat::MachO,
        Architecture::Aarch64,
        Endianness::Little,
    );
    file.set_mangling(Mangling::None);
    let mut version = MachOBuildVersion::default();
    version.platform = object::macho::Platform(platform);
    version.minos = object::macho::Version(minos);
    version.sdk = version.minos;
    file.set_macho_build_version(version);
    let section = file.section_id(if text {
        StandardSection::Text
    } else {
        StandardSection::Data
    });
    file.append_section_data(section, &[0xc0, 0x03, 0x5f, 0xd6], 4);
    file.add_symbol(Symbol {
        name: b"_hfl_f".to_vec(),
        value: 0,
        size: 4,
        kind: if text {
            SymbolKind::Text
        } else {
            SymbolKind::Data
        },
        scope: SymbolScope::Dynamic,
        weak: false,
        section: SymbolSection::Section(section),
        flags: SymbolFlags::None,
    });
    let abi = file.add_section(
        b"__TEXT".to_vec(),
        b"__hirsel_abi".to_vec(),
        SectionKind::ReadOnlyData,
    );
    file.append_section_data(abi, b"hfl_f stack () -> ()\n", 1);
    file.write().unwrap()
}

fn link_cases(leaf: &hirsel_core_ir::release_recipe::ForeignLeaf, input: &mut &[u8]) {
    use hirsel_code_admission::foreign::{ArchiveOrigin, check_distinct_definitions};
    let a = field(input).to_vec();
    let b = field(input).to_vec();
    let expected = std::str::from_utf8(field(input)).unwrap();
    let first = archive_ref(&a);
    let second = archive_ref(&b);
    shared_pin(leaf, &a, first);
    let left = DefPath::from_full("app@1/a").unwrap();
    let right = DefPath::from_full("app@1/b").unwrap();
    let origin = ArchiveOrigin {
        object: first,
        module: &left,
        path: None,
    };
    let other = ArchiveOrigin {
        object: second,
        module: &right,
        path: None,
    };
    let budget = DecodeBudget::fixture();
    let debit = budget.debit();
    let one = SealedArchive::open(a, first, &left, TARGET, None, &debit).unwrap();
    let two = SealedArchive::open(b, second, &right, TARGET, None, &debit).unwrap();
    let repeated =
        check_distinct_definitions(vec![(&one, origin, &[]), (&one, origin, &[])], &debit).unwrap();
    assert_eq!(repeated.defined.len(), 1);
    let Err(hirsel_code_admission::AdmissionError::Refused(why)) =
        check_distinct_definitions(vec![(&one, origin, &[]), (&two, other, &[])], &debit)
    else {
        panic!("expected duplicate archive definition");
    };
    assert_eq!(why, expected);
}

fn versioned_link(raw: Vec<u8>) {
    use hirsel_code_admission::foreign::{ArchiveOrigin, check_distinct_definitions};
    use hirsel_code_admission::{AdmissionError, Limit};
    use hirsel_core_ir::decode::DecodeLimits;
    let object = archive_ref(&raw);
    let module = DefPath::from_full("app@1/native").unwrap();
    let origin = ArchiveOrigin {
        object,
        module: &module,
        path: None,
    };
    let archive = SealedArchive::open(
        raw,
        object,
        &module,
        TARGET,
        None,
        &DecodeBudget::fixture().debit(),
    )
    .unwrap();
    // Two definitions, three provided names (default and qualified),
    // one unresolved import. Re-selecting this pin consumes no slots.
    let rows = || vec![(&archive, origin, &[] as &[String]); 2];
    let limits = |bytes, slots| {
        DecodeBudget::new(DecodeLimits {
            bytes,
            members: 8,
            slots,
            depth: 8,
            deadline: None,
        })
    };
    for (cap, used, held) in [
        (63, 64, 0),
        (143, 144, 0),
        (207, 208, 80),
        (271, 272, 80),
        (351, 352, 80),
        (383, 384, 160),
    ] {
        let budget = limits(cap, 3);
        let debit = budget.debit();
        let Err(AdmissionError::Limit(Limit::DecodeBytes, ctx)) =
            check_distinct_definitions(rows(), &debit)
        else {
            panic!("expected link byte limit {cap}");
        };
        assert_eq!((ctx.used, ctx.limit), (Some(used), Some(cap as u64)));
        assert_eq!(debit.held_bytes(), held);
    }
    let short = limits(384, 2);
    let Err(AdmissionError::Limit(Limit::Edges, ctx)) =
        check_distinct_definitions(rows(), &short.debit())
    else {
        panic!("expected unresolved import to exceed two slots");
    };
    assert_eq!((ctx.used, ctx.limit), (Some(3), Some(2)));
    let exact = limits(384, 3);
    let debit = exact.debit();
    let link = check_distinct_definitions(rows(), &debit).unwrap();
    assert_eq!(link.defined.len(), 2);
    assert_eq!(
        link.unresolved.into_iter().collect::<Vec<_>>(),
        [b"hfl_g@w".as_slice()]
    );
    assert_eq!(
        (exact.peak_bytes(), debit.held_bytes(), exact.used_slots()),
        (384, 192, 3)
    );
}

fn shared_pin(leaf: &hirsel_core_ir::release_recipe::ForeignLeaf, raw: &[u8], object: ObjectRef) {
    use hirsel_code_admission::{AdmissionError, foreign::ArchiveInputs};
    use hirsel_core_ir::release_recipe::ForeignCode;
    let budget = DecodeBudget::fixture();
    let debit = budget.debit();
    let mut inputs = ArchiveInputs::default();
    let mut first = leaf.clone();
    let ForeignCode::Native { targets, .. } = &mut first.code else {
        unreachable!()
    };
    targets[0].archive = object;
    inputs
        .admit(object, &first, TARGET, None, &debit, || Ok(raw.to_vec()))
        .unwrap();
    // 308 archive bytes plus 112 for the module row and 30 for "vulkan".
    assert_eq!(debit.held_bytes(), 450);
    let mut next = first.clone();
    next.module = DefPath::from_full("app@1/other").unwrap();
    inputs
        .admit(object, &next, TARGET, None, &debit, || {
            panic!("reopened pin")
        })
        .unwrap();
    assert_eq!(debit.held_bytes(), 592);
    assert_eq!(inputs.native_pins().count(), 1);
    let context = format!(
        "FFI-3: archive object {} of app@1/other for {TARGET}",
        object.hash
    );
    let mut missing = next.clone();
    missing.symbols = "other_".into();
    let Err(AdmissionError::Refused(why)) =
        inputs.admit(object, &missing, TARGET, None, &debit, || {
            panic!("reopened pin")
        })
    else {
        panic!("cached object must still supply the selected symbol");
    };
    assert_eq!(
        why,
        format!("{context} does not define other_f, declared at app@1/native/f")
    );
    for (mode, spelling) in [
        (hirsel_core_ids::ForeignThread::Own, "own"),
        (hirsel_core_ids::ForeignThread::Initial, "initial"),
    ] {
        let ForeignCode::Native { thread, .. } = &mut next.code else {
            unreachable!()
        };
        *thread = mode;
        let Err(AdmissionError::Refused(why)) =
            inputs.admit(object, &next, TARGET, None, &debit, || {
                panic!("reopened pin")
            })
        else {
            panic!("cached object must still match the selected thread");
        };
        assert_eq!(
            why,
            format!(
                "{context}: the ABI of hfl_f is hfl_f stack () -> (), but its header declares hfl_f {spelling} () -> (), declared at app@1/native/f"
            )
        );
    }
    assert_eq!(debit.held_bytes(), 592);
}
