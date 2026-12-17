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

pub(super) fn cases() -> String {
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
    law
}
