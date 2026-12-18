#[test]
fn export_widening_link_flags_are_refused() {
    let link = |extra: &[&str]| {
        let program = std::path::Path::new("/bin/true");
        let mut command = std::process::Command::new(program);
        command
            .args(super::link_args(65536, true).unwrap())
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
    assert!(
        super::link_args(65536, true)
            .unwrap()
            .iter()
            .any(|a| a == "--export=hc_fixture_grants")
    );
    assert!(
        !super::link_args(65536, false)
            .unwrap()
            .iter()
            .any(|a| a == "--export=hc_fixture_grants")
    );
}

#[test]
fn compute_map_worker_wire_boundary_matches_sealed_ops() {
    use super::{ComputeProfile, ParsedMap, run_map, stack_refusal};
    use hirsel_core_contained::compile::{StackRefusal, StackStep};

    let exact = ComputeProfile {
        memory_pages: 2,
        stack_bytes: 32768,
        cleanup_bytes: 16384,
    };
    exact.admit(Some(16384)).unwrap();
    assert!(
        exact
            .admit(Some(16385))
            .unwrap_err()
            .to_string()
            .starts_with("compute.memory_pages: 2 pages hold 131072 bytes")
    );
    let map = concat!(
        "    Addr      Off     Size Out     In      Symbol\n",
        "       -       20       80 CODE\n",
        "       -       22       10         app.o:(hirsel_f_0)\n",
        "       -       32       14         rt.a(rt.o):(abort_value)\n",
        "       -       a0       30 DATA\n",
        "    1000       a0       10                 root_bytes\n",
        "    1010        0       20                 result_bytes\n",
    );
    let links = vec![("hirsel_f_0".to_owned(), "local/app@1/main/entry".to_owned())];
    let parsed: ParsedMap =
        run_map((0u8, map, 256u64, false, false, 2u64, "", "", &links)).unwrap();
    assert_eq!((parsed.root_bytes, parsed.result_bytes), (0x1000, 0x1010));
    assert_eq!(super::abort(&parsed.code_functions)(&[1]), Some(7));
    assert_eq!(
        run_map::<ParsedMap>((0u8, map, 256u64, false, true, 2u64, "", "", &links))
            .unwrap_err()
            .to_string(),
        "compute kit lacks the browser packet-open runtime"
    );
    assert!(
        stack_refusal(
            StackRefusal::Deep {
                bytes: 70_000,
                path: vec![StackStep {
                    functions: vec![0],
                    bytes: 70_000,
                }],
            },
            &parsed.code_functions,
        )
        .contains("local/app@1/main/entry (70000 bytes)")
    );
    assert_eq!(
        run_map::<String>((
            3u8,
            "ld: initial memory too small, 99 bytes\n",
            1u32,
            65536u64
        ))
        .unwrap(),
        "compute.memory_pages: 1 pages hold 65536 bytes, fewer than the machine stack, activation stack, wire buffer and static data need: 99 bytes"
    );
}
