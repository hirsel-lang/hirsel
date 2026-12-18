use super::*;
use hirsel_code_admission::foreign::SealedArchive;
use hirsel_core_ir::decode::DecodeBudget;
use std::fmt::Write as _;

fn member(raw: &mut Vec<u8>, name: &str, data: &[u8]) {
    let header = format!(
        "{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
        0,
        0,
        0,
        0,
        data.len()
    );
    assert_eq!(header.len(), 60);
    raw.extend_from_slice(header.as_bytes());
    raw.extend_from_slice(data);
    if data.len() % 2 == 1 {
        raw.push(b'\n');
    }
}

fn indexed(name: &str, table: &[u8]) -> Vec<u8> {
    let mut raw = b"!<arch>\n".to_vec();
    member(&mut raw, name, table);
    raw
}

pub(super) fn cases(recipe: &Recipe) -> String {
    let bad = " is not an indexed ar archive";
    let mut rows = vec![
        (b"abc".to_vec(), bad),
        (
            b"!<thin>\n".to_vec(),
            " is a thin archive; its members are not inside the pinned bytes",
        ),
        (b"!<arch>\n".to_vec(), bad),
        (indexed("a.o/", b"data"), bad),
        (indexed("/", &[0; 4]), ""),
        (indexed("/SYM64/", &[0; 8]), ""),
        (indexed("__.SYMDEF", &[0; 8]), ""),
        (indexed("__.SYMDEF_64", &[0; 16]), ""),
        (indexed("/", &[0, 0, 0, 1]), bad),
        (indexed("__.SYMDEF", &[0, 0, 0, 0, 7, 0, 0, 0]), bad),
    ];
    // The index occupies 14 bytes. Byte 82 is the next member header.
    let mut inside = indexed("/", b"\0\0\0\x01\0\0\0\x53hfl_f\0");
    member(&mut inside, "a.o/", b"data");
    rows.push((inside, bad));
    let mut long = indexed("/", &[0; 4]);
    member(&mut long, "//", b"dir/a.o/\n");
    member(&mut long, "/0", b"data");
    rows.push((long, bad));
    let mut parent = indexed("/", &[0; 4]);
    member(&mut parent, "#1/2", b"..data");
    rows.push((parent, bad));

    let mut law = String::from("fn index_laws() -> u64 {\n");
    for (i, (data, suffix)) in rows.into_iter().enumerate() {
        let object = ObjectRef {
            hash: ObjectKind::ForeignArchive.hash(&data),
            len: data.len() as u64,
        };
        let expected = if suffix.is_empty() {
            String::new()
        } else {
            format!(
                "FFI-3: archive object {} of app@1/native for {TARGET}{suffix}",
                object.hash
            )
        };
        let observed = match SealedArchive::open(
            data.clone(),
            object,
            &DefPath::from_full("app@1/native").unwrap(),
            TARGET,
            None,
            &DecodeBudget::fixture().debit(),
        ) {
            Ok(_) => String::new(),
            Err(hirsel_code_admission::AdmissionError::Refused(why)) => why,
            Err(error) => panic!("unexpected case {i}: {error:?}"),
        };
        assert_eq!(observed, expected, "index case {i}");
        writeln!(
            law,
            "    if !index_case({}, {:?}, {expected:?}) {{ return {} }}",
            bytes_literal(&data),
            object.hash.0,
            i + 1
        )
        .unwrap();
    }
    law.push_str("    0\n}\n");
    object_cases(&recipe.foreign_modules[0], &mut law);
    link_cases(&recipe.foreign_modules[0], &mut law);
    versioned_link(&mut law);
    law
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

fn object_cases(leaf: &hirsel_core_ir::release_recipe::ForeignLeaf, law: &mut String) {
    let valid = elf_member(false, true, false);
    let mut wrong_machine = valid.clone();
    wrong_machine[18..20].copy_from_slice(&183u16.to_le_bytes());
    let missing = " does not define hfl_f, declared at app@1/native/f";
    let malformed = ": member a.o is not a relocatable object for x86_64-unknown-linux-gnu";
    writeln!(law, "fn object_laws(leaf: ForeignLeaf) -> u64 {{").unwrap();
    let change = |from: &[u8], to: &[u8]| {
        assert_eq!(from.len(), to.len());
        let mut bytes = valid.clone();
        let pos = bytes.windows(from.len()).position(|s| s == from).unwrap();
        bytes[pos..pos + to.len()].copy_from_slice(to);
        bytes
    };
    let no_line = ": the ABI of hfl_f is missing, but its header declares hfl_f stack () -> (), declared at app@1/native/f";
    let stale = ": the ABI of hfl_f is hfl_f waits () -> (), but its header declares hfl_f stack () -> (), declared at app@1/native/f";
    let linux = [
        (
            change(b".hirsel_abi\0", b".hirsel_bad\0"),
            " has no ABI text",
        ),
        (change(b"hfl_f stack", b"hfl_f waits"), stale),
        (change(b"() -> ()\n", b"() -> () "), no_line),
        (change(b"hfl_f stack", b"hfl_f\xffstack"), no_line),
        (valid.clone(), ""),
        (wrong_machine, malformed),
        (valid[..63].to_vec(), malformed),
        (elf_member(true, true, false), missing),
        (
            elf_member(false, false, false),
            ": member a.o has no .note.GNU-stack, which is not an admitted object feature",
        ),
        (
            elf_member(false, true, true),
            ": member a.o defines alien, which does not start with the prefix hfl_",
        ),
    ];
    let mac = "aarch64-apple-darwin";
    let wrong = ": member a.o is not a relocatable object for aarch64-apple-darwin";
    let apple = [
        (apple_member(1, 26 << 16, true), ""),
        (apple_member(2, 26 << 16, true), wrong),
        (apple_member(1, (26 << 16) + 1, true), wrong),
        (apple_member(1, 26 << 16, false), missing),
    ];
    let cases = linux
        .into_iter()
        .map(|(data, suffix)| (TARGET, data, suffix))
        .chain(apple.into_iter().map(|(data, suffix)| (mac, data, suffix)));
    for (i, (target, data, suffix)) in cases.enumerate() {
        let mut raw = if target == mac {
            indexed("/", b"\0\0\0\x01\0\0\0\x54_hfl_f\0")
        } else {
            indexed("/", b"\0\0\0\x01\0\0\0\x52hfl_f\0")
        };
        member(&mut raw, "a.o/", &data);
        let object = ObjectRef {
            hash: ObjectKind::ForeignArchive.hash(&raw),
            len: raw.len() as u64,
        };
        let expected = if suffix.is_empty() {
            String::new()
        } else {
            format!(
                "FFI-3: archive object {} of app@1/native for {target}{suffix}",
                object.hash
            )
        };
        let opened = SealedArchive::open(
            raw.clone(),
            object,
            &leaf.module,
            target,
            None,
            &DecodeBudget::fixture().debit(),
        );
        let observed =
            match opened.and_then(|archive| archive.check_headers(object, leaf, target, None)) {
                Ok(()) => String::new(),
                Err(hirsel_code_admission::AdmissionError::Refused(why)) => why,
                Err(error) => panic!("unexpected case {i}: {error:?}"),
            };
        assert_eq!(observed, expected, "member case {i}");
        writeln!(
            law,
            "    if !object_case(leaf, {target:?}, {}, {:?}, {expected:?}) {{ return {} }}",
            bytes_literal(&raw),
            object.hash.0,
            i + 1
        )
        .unwrap();
    }
    law.push_str("    0\n}\n");
}

fn link_cases(leaf: &hirsel_core_ir::release_recipe::ForeignLeaf, law: &mut String) {
    use hirsel_code_admission::foreign::{ArchiveOrigin, check_distinct_definitions};
    let unit = elf_member(false, true, false);
    let build = |name| {
        let mut raw = indexed("/", b"\0\0\0\x01\0\0\0\x52hfl_f\0");
        member(&mut raw, name, &unit);
        let object = ObjectRef {
            hash: ObjectKind::ForeignArchive.hash(&raw),
            len: raw.len() as u64,
        };
        (raw, object)
    };
    let (a, first) = build("one.o/");
    let (b, second) = build("two.o/");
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
    let one = SealedArchive::open(a.clone(), first, &left, TARGET, None, &debit).unwrap();
    let two = SealedArchive::open(b.clone(), second, &right, TARGET, None, &debit).unwrap();
    let repeated =
        check_distinct_definitions(vec![(&one, origin, &[]), (&one, origin, &[])], &debit).unwrap();
    assert_eq!(repeated.defined.len(), 1);
    let Err(hirsel_code_admission::AdmissionError::Refused(why)) =
        check_distinct_definitions(vec![(&one, origin, &[]), (&two, other, &[])], &debit)
    else {
        panic!("expected duplicate archive definition");
    };
    let expected = format!(
        "FFI-3: symbol hfl_f is defined by archive object {} of app@1/a and by archive object {} of app@1/b",
        first.hash, second.hash
    );
    assert_eq!(why, expected);
    writeln!(
        law,
        "fn link_laws(leaf: ForeignLeaf) -> bool {{ link_case(leaf, {}, {}, {expected:?}) }}",
        bytes_literal(&a),
        bytes_literal(&b)
    )
    .unwrap();
}

fn versioned_link(law: &mut String) {
    use hirsel_code_admission::foreign::{ArchiveOrigin, check_distinct_definitions};
    use hirsel_code_admission::{AdmissionError, Limit};
    use hirsel_core_ir::decode::DecodeLimits;
    let mut raw = indexed("/", b"\0\0\0\x01\0\0\0\x52hfl_f\0");
    member(
        &mut raw,
        "version.o/",
        &elf_symbols(false, true, false, true),
    );
    let object = ObjectRef {
        hash: ObjectKind::ForeignArchive.hash(&raw),
        len: raw.len() as u64,
    };
    let module = DefPath::from_full("app@1/native").unwrap();
    let origin = ArchiveOrigin {
        object,
        module: &module,
        path: None,
    };
    let archive = SealedArchive::open(
        raw.clone(),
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
    writeln!(
        law,
        "fn versioned_object() -> Bytes {{ {} }}",
        bytes_literal(&raw)
    )
    .unwrap();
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
