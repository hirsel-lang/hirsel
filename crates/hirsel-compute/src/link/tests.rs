/// Law: the compute link exports only the ABI it names. `--export-dynamic` or
/// `--export-all` would export every hidden guest symbol, and with it the means to
/// call guest code past the boundary's checks. The link runs `/bin/true`, so
/// without the check every spelling below is admitted.
#[test]
fn export_widening_link_flags_are_refused() {
    let link = |extra: &[&str]| {
        let program = std::path::Path::new("/bin/true");
        let mut command = std::process::Command::new(program);
        command
            .args(["-flavor", "wasm"])
            .args(super::LINK_PROFILE)
            .args(
                hirsel_core_layout::compute_rt::EXPORTS
                    .iter()
                    .map(|f| format!("--export={}", f.name)),
            )
            .arg("--initial-memory=65536")
            .args(extra);
        super::execute_link(program, &mut command, |_, _| unreachable!("true failed"))
    };
    link(&[]).expect("the profile and its named exports link");
    for flag in [
        "--export-dynamic",
        "-export-dynamic",
        "--export-all",
        "-E",
        "--export-table",
        "--export-if-defined=hc_run",
        "--export=",
        "@flags.rsp",
    ] {
        assert!(link(&[flag]).is_err(), "{flag} was admitted");
    }
    assert!(
        link(&["--export", "guest"]).is_err(),
        "a split --export was admitted"
    );
}

#[test]
fn compute_profile_admits_and_bounds_wire_bytes() {
    use super::ComputeProfile;
    let default = ComputeProfile {
        memory_pages: 128,
        stack_bytes: 1_048_576,
        cleanup_bytes: 16_384,
    };
    default.admit(None).expect("word boundary");
    default
        .admit(Some(crate::DEFAULT_WIRE_BYTES))
        .expect("default 1 MiB wire_bytes fits in 128 pages");
    default
        .admit(Some(4 * 1024 * 1024))
        .expect("4 MiB wire_bytes fits in 128 pages");

    let large = ComputeProfile {
        memory_pages: 32768,
        stack_bytes: 1_048_576,
        cleanup_bytes: 16_384,
    };
    large
        .admit(Some(crate::MAX_WIRE_BYTES))
        .expect("1 GiB wire_bytes fits in 32768 pages");

    for bad in [0, crate::MAX_WIRE_BYTES + 1, u32::MAX] {
        let error = large
            .admit(Some(bad))
            .expect_err(&format!("wire_bytes {bad} must be refused"))
            .to_string();
        assert!(
            error.starts_with("compute.wire_bytes:"),
            "expected compute.wire_bytes diagnostic for {bad}, got: {error}"
        );
    }

    let tight = ComputeProfile {
        memory_pages: 64,
        stack_bytes: 1_048_576,
        cleanup_bytes: 16_384,
    };
    let error = tight
        .admit(Some(4 * 1024 * 1024))
        .expect_err("4 MiB wire_bytes cannot fit in 64 pages")
        .to_string();
    assert!(
        error.starts_with("compute.memory_pages: 64 pages")
            && error.contains("compute.wire_bytes 4194304"),
        "unexpected memory overflow diagnostic: {error}"
    );
}

#[test]
fn compute_map_parses_functions_data_symbols_and_refusals() {
    let map = concat!(
        "    Addr      Off     Size Out     In      Symbol\n",
        "       -        8       10 TYPE\n",
        "       -       20       80 CODE\n",
        "       -       22       10         app.o:(hirsel_f_0)\n",
        "       -       22       10                 hirsel_f_0\n",
        "       -       32       14         app.o:(hirsel_f_0.step)\n",
        "       -       32       14                 hirsel_f_0.step\n",
        "       -       46       18         rt.a(rt.o):(abort_value)\n",
        "       -       46       18                 abort_value\n",
        "       -       a0       30 DATA\n",
        "    1000       a0       10 .rodata\n",
        "    1000       a0       10                 root_bytes\n",
        "    1010        0       20 .bss\n",
        "    1010        0       20                 result_bytes\n",
        "       -        -        4                 unplaced\n",
    );
    let links = vec![("hirsel_f_0".to_owned(), "local/app@1/main/entry".to_owned())];
    let parsed = super::parse_map_facts(map, 256, true, &links).unwrap();
    assert_eq!(
        parsed.code_functions,
        vec![
            super::CodeFunction {
                name: "hirsel_f_0".into(),
                function: Some(0),
                definition: Some("local/app@1/main/entry".into()),
            },
            super::CodeFunction {
                name: "hirsel_f_0.step".into(),
                function: Some(0),
                definition: Some("local/app@1/main/entry".into()),
            },
            super::CodeFunction {
                name: "abort_value".into(),
                function: None,
                definition: None,
            },
        ]
    );
    assert_eq!(
        parsed.data_addresses,
        vec![
            ("root_bytes".into(), 0x1000),
            ("result_bytes".into(), 0x1010),
        ]
    );
    assert_eq!(parsed.symbols.len(), 6);
    assert_eq!(
        serde_json::to_value(&parsed.symbols[0]).unwrap(),
        serde_json::json!({
            "section": "code",
            "name": "hirsel_f_0",
            "definition": "local/app@1/main/entry",
            "address": null,
            "file_offset": 0x22,
            "bytes": 0x10,
        })
    );
    assert_eq!(
        serde_json::to_value(&parsed.symbols[4]).unwrap(),
        serde_json::json!({
            "section": "data",
            "name": "result_bytes",
            "address": 0x1010,
            "file_offset": null,
            "bytes": 0x20,
        })
    );

    let without_symbols = super::parse_map_facts(map, 16, false, &links).unwrap();
    assert!(without_symbols.symbols.is_empty());
    assert_eq!(without_symbols.code_functions.len(), 3);

    let overflow = super::parse_map_facts(map, 0xaf, true, &links)
        .unwrap_err()
        .to_string();
    assert_eq!(overflow, "unexpected compute linker map format");

    for bad in [
        "",
        "wrong header\n",
        "    Addr      Off     Size Out     In      Symbol\nshort\n",
    ] {
        let err = super::parse_map_facts(bad, 256, true, &links)
            .unwrap_err()
            .to_string();
        assert_eq!(err, "unexpected compute linker map format");
    }
}
