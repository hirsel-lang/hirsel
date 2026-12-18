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
fn compute_profile_map_and_stack_boundary_decisions_match_sealed_worker() {
    use super::{ComputeProfile, ParsedMap, run_map, stack_refusal};
    use hirsel_core_contained::compile::{StackRefusal, StackStep};

    let exact = ComputeProfile {
        memory_pages: 2,
        stack_bytes: 32768,
        cleanup_bytes: 16384,
    };
    exact.admit(Some(16384)).unwrap();
    let over = exact.admit(Some(16385)).unwrap_err().to_string();
    assert!(over.starts_with("compute.memory_pages: 2 pages hold 131072 bytes"));
    assert!(
        ComputeProfile {
            memory_pages: 0,
            ..exact
        }
        .admit(None)
        .unwrap_err()
        .to_string()
        .starts_with("compute.memory_pages:")
    );
    assert!(
        exact
            .admit(Some(crate::MAX_WIRE_BYTES + 1))
            .unwrap_err()
            .to_string()
            .starts_with("compute.wire_bytes:")
    );

    let map = concat!(
        "    Addr      Off     Size Out     In      Symbol\n",
        "       -       20       80 CODE\n",
        "       -       22       10         app.o:(hirsel_f_0)\n",
        "       -       22       10                 hirsel_f_0\n",
        "       -       32       14         rt.a(rt.o):(hirsel_drop_dispatch)\n",
        "       -       46       18         rt.a(rt.o):(abort_value)\n",
        "       -       a0       30 DATA\n",
        "    1000       a0       10                 root_bytes\n",
        "    1010        0       20                 result_bytes\n",
        "    1020        0       10                 trace_buf\n",
        "    1030        0        4                 trace_len\n",
    );
    let links = vec![("hirsel_f_0".to_owned(), "local/app@1/main/entry".to_owned())];
    let parsed: ParsedMap = run_map((
        0u8,
        map,
        256u64,
        true,
        false,
        3u64,
        "trace_buf",
        "trace_len",
        &links,
    ))
    .unwrap();
    assert_eq!(
        (parsed.root_bytes, parsed.result_bytes, parsed.trace),
        (0x1000, 0x1010, Some((0x1020, 0x1030)))
    );
    assert_eq!(parsed.symbols.len(), 5);
    assert_eq!(super::abort(&parsed.code_functions)(&[2]), Some(7));
    assert_eq!(super::abort(&parsed.code_functions)(&[0]), None);
    let err = run_map::<ParsedMap>((
        0u8,
        map,
        256u64,
        false,
        true,
        3u64,
        "trace_buf",
        "trace_len",
        &links,
    ))
    .unwrap_err()
    .to_string();
    assert_eq!(err, "compute kit lacks the browser packet-open runtime");

    assert_eq!(
        stack_refusal(
            StackRefusal::Deep {
                bytes: 70_000,
                path: vec![StackStep {
                    functions: vec![0, 1],
                    bytes: 70_000,
                }],
            },
            &parsed.code_functions,
        ),
        "compute needs 70000 bytes of Wasm32 machine stack, more than its fixed 65536: local/app@1/main/entry and the drop glue (70000 bytes)"
    );
    assert_eq!(
        stack_refusal(StackRefusal::Cycle(vec![0, 2]), &parsed.code_functions),
        "compute recursion has no stack bound: local/app@1/main/entry and runtime abort_value call each other"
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
