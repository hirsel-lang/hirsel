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
