use super::*;
use hirsel_core_ids::hirsel_version::HirselVersion;
use std::io::BufReader;

#[test]
fn hcl2_sources_frame_exact_package_lengths_and_history() {
    let head_root = ContentHash([7; 32]);
    let child_root = ContentHash([9; 32]);
    let make = |root, len, source| PackageInput {
        root,
        len,
        source: BufReader::with_capacity(1, source),
    };
    let history = [HistoryRow {
        origin: "https://pkg.example".into(),
        identity: "acme.dev/child@1".into(),
        version: "1.2.3".into(),
        root: child_root,
    }];
    let caps = CheckLibraryCaps {
        max_raw_content_bytes: 5,
        max_total_content_bytes: 8,
        max_packages: 2,
        max_history_metadata_bytes: 4 + 44 + 19 + 16 + 5,
        ..CheckLibraryCaps::REGISTRY
    };
    // Independent wire oracle. The real worker consumes canonical packages
    // in the strict-reader and boundary cases, including verified history.
    let mut expected = b"HCL2".to_vec();
    for n in [5, 8, 2, 88, caps.output_bytes] {
        expected.extend(n.to_le_bytes());
    }
    expected.extend([7; 32]);
    expected.extend(5u64.to_le_bytes());
    expected.extend(b"abcde");
    expected.extend(1u32.to_le_bytes());
    expected.extend([9; 32]);
    expected.extend(3u64.to_le_bytes());
    expected.extend(b"XYZ");
    expected.extend(1u32.to_le_bytes());
    expected.extend(b"\x13\0\0\0https://pkg.example\x10\0\0\0acme.dev/child@1\x05\0\0\x001.2.3");
    expected.extend([9; 32]);
    for (head, child, error) in [
        (
            b"abcdef".as_slice(),
            b"XYZ".as_slice(),
            Some(io::ErrorKind::InvalidData),
        ),
        (
            b"abcde".as_slice(),
            b"XYZ!".as_slice(),
            Some(io::ErrorKind::InvalidData),
        ),
        (
            b"abcde".as_slice(),
            b"XY".as_slice(),
            Some(io::ErrorKind::UnexpectedEof),
        ),
        (
            b"abcd".as_slice(),
            b"XYZ".as_slice(),
            Some(io::ErrorKind::UnexpectedEof),
        ),
        (b"abcde".as_slice(), b"XYZ".as_slice(), None),
    ] {
        let mut wire = Vec::new();
        let result = write_wire_packages(
            &mut wire,
            make(head_root, 5, head),
            [make(child_root, 3, child)].into_iter(),
            caps,
            |writer, package| package.write(writer, false),
        )
        .and_then(|()| write_wire_history(&mut wire, &history));
        if let Some(kind) = error {
            assert_eq!(result.unwrap_err().kind(), kind);
            assert!(wire.len() < expected.len() && expected.starts_with(&wire));
            continue;
        }
        result.unwrap();
        assert_eq!(wire, expected);
    }
}

pub(crate) fn refused_history(
    (service, running): (&crate::Service, &HirselVersion),
    root: ContentHash,
    content: &[u8],
) {
    use crate::Refusal;
    use std::sync::atomic::AtomicBool;

    let caps = CheckLibraryCaps::REGISTRY;
    let mut input = Vec::new();
    write_wire_request(
        &mut input,
        &CheckLibraryRequest {
            root,
            content,
            closure: &[],
            history: &[],
        },
        caps,
    )
    .unwrap();
    for (tail, reason) in [
        (&[][..], "truncated request while reading history count"),
        (&[0, 0, 0, 0, 1], "trailing bytes in check_library request"),
        (
            &[1, 0, 0, 0, 1, 0, 0, 0, 255],
            "invalid UTF-8 in history origin",
        ),
    ] {
        let mut bytes = input[..input.len() - 4].to_vec();
        bytes.extend_from_slice(tail);
        let result = super::super::run_wire(
            service,
            running,
            root,
            caps,
            &AtomicBool::new(false),
            move |out| out.write_all(&bytes),
        );
        assert!(matches!(result, Err(Refusal::Rejected(why)) if why.starts_with(reason)));
    }
}
