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
    law
}

fn elf_member(weak: bool, stack: bool, extra: bool) -> Vec<u8> {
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
    if stack {
        elf.add_section(vec![], b".note.GNU-stack".to_vec(), SectionKind::Note);
    }
    let abi = elf.add_section(vec![], b".hirsel_abi".to_vec(), SectionKind::ReadOnlyData);
    elf.append_section_data(abi, b"hfl_f stack () -> ()\n", 1);
    elf.write().unwrap()
}

fn object_cases(leaf: &hirsel_core_ir::release_recipe::ForeignLeaf, law: &mut String) {
    let valid = elf_member(false, true, false);
    let mut wrong_machine = valid.clone();
    wrong_machine[18..20].copy_from_slice(&183u16.to_le_bytes());
    let missing = " does not define hfl_f, declared at app@1/native/f";
    let malformed = ": member a.o is not a relocatable object for x86_64-unknown-linux-gnu";
    writeln!(law, "fn object_laws(leaf: ForeignLeaf) -> u64 {{").unwrap();
    let cases = [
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
    for (i, (data, suffix)) in cases.into_iter().enumerate() {
        let mut raw = indexed("/", b"\0\0\0\x01\0\0\0\x52hfl_f\0");
        member(&mut raw, "a.o/", &data);
        let object = ObjectRef {
            hash: ObjectKind::ForeignArchive.hash(&raw),
            len: raw.len() as u64,
        };
        let expected = if suffix.is_empty() {
            String::new()
        } else {
            format!(
                "FFI-3: archive object {} of app@1/native for {TARGET}{suffix}",
                object.hash
            )
        };
        let opened = SealedArchive::open(
            raw.clone(),
            object,
            &leaf.module,
            TARGET,
            None,
            &DecodeBudget::fixture().debit(),
        );
        let observed =
            match opened.and_then(|archive| archive.check_headers(object, leaf, TARGET, None)) {
                Ok(()) => String::new(),
                Err(hirsel_code_admission::AdmissionError::Refused(why)) => why,
                Err(error) => panic!("unexpected case {i}: {error:?}"),
            };
        assert_eq!(observed, expected, "member case {i}");
        writeln!(
            law,
            "    if !object_case(leaf, {}, {:?}, {expected:?}) {{ return {} }}",
            bytes_literal(&raw),
            object.hash.0,
            i + 1
        )
        .unwrap();
    }
    law.push_str("    0\n}\n");
}
