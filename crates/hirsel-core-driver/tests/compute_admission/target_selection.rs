use super::*;

#[test]
fn target_unsupported_arms_invert_across_wasm32_and_native_linux() {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let mut meter = Meter::new(false);
    let libraries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let library = CheckRequest::libraries(&libraries, &dir.path().join("image")).unwrap();
    let (checked, image) = driver.produce_image(library, &mut meter).unwrap();
    let image = image.unwrap_or_else(|| panic!("{:?}", checked.diagnostics));
    let root_package = package("local/app");
    let make_request = |label: &str, source: &str| {
        let app = dir.path().join(label);
        std::fs::create_dir(&app).unwrap();
        std::fs::write(app.join("main.hirsel"), source).unwrap();
        let mut request =
            CheckRequest::program(&app, &libraries, &dir.path().join(format!("{label}-store")))
                .unwrap();
        request
            .inputs
            .packages
            .retain(|p| p.package == root_package);
        request.entry = None;
        request.library = LibraryInput::Image(image.clone());
        request
    };
    let kit_dir = dir.path().join("kit");
    std::fs::create_dir(&kit_dir).unwrap();
    std::fs::write(
        kit_dir.join("compute-rt.json"),
        hirsel_core_layout::compute_rt::json(),
    )
    .unwrap();
    let kit = ComputeKit::open(&kit_dir).unwrap();
    let profile = ComputeProfile {
        memory_pages: 4,
        stack_bytes: 16 * 1024,
        cleanup_bytes: 4096,
    };

    let needs_host = make_request(
        "needs-host",
        r#"
pub fn unsupported_op() -> u64 {
    if target.os == (Freestanding : target.Os) {
        target.unsupported("needs host")
    } else {
        0
    }
}
"#,
    );
    let host_root = DefPath::from_full("local/app@1/main/unsupported_op").unwrap();
    let wasm_refusal = driver
        .compute_module(
            needs_host.clone(),
            &root_package,
            std::slice::from_ref(&host_root),
            profile,
            &mut meter,
        )
        .unwrap_err()
        .to_string();
    assert!(
        wasm_refusal.contains(&host_root.to_string())
            && wasm_refusal.contains("target.unsupported: needs host"),
        "{wasm_refusal}"
    );
    for target in [Target::X86_64Linux, Target::Aarch64Linux] {
        let err = driver
            .compile_native_compute_abi(
                needs_host.clone(),
                &root_package,
                std::slice::from_ref(&host_root),
                None,
                &kit,
                profile,
                hirsel_core_ids::CodegenProfile::Speed,
                4096,
                target,
                &mut meter,
            )
            .unwrap_err()
            .to_string();
        assert!(
            !err.contains("target.unsupported") && err.contains("compute-rt.a"),
            "{target:?}: expected admission past target.unsupported before kit archive: {err}"
        );
    }

    let needs_freestanding = make_request(
        "needs-freestanding",
        r#"
pub fn freestanding_only() -> u64 {
    if target.os == (Linux : target.Os) {
        target.unsupported("needs freestanding")
    } else {
        0
    }
}
"#,
    );
    let free_root = DefPath::from_full("local/app@1/main/freestanding_only").unwrap();
    let (descriptor, module) = driver
        .compute_module(
            needs_freestanding.clone(),
            &root_package,
            std::slice::from_ref(&free_root),
            profile,
            &mut meter,
        )
        .unwrap();
    assert_eq!(descriptor.target, "wasm32-unknown-unknown");
    assert_eq!(descriptor.layout, "form-wasm32-v1");
    hirsel_core_ir::wf::module(&module).unwrap();
    let func = module
        .functions
        .iter()
        .enumerate()
        .find_map(|(i, f)| {
            (module.identity(f.instance) == Identity::plain(free_root.clone()))
                .then_some(hirsel_core_ir::FuncId(i as u32))
        })
        .unwrap();
    let report = hirsel_core_eval::run_entry(
        &module,
        func,
        &[],
        u64::MAX,
        hirsel_core_eval::Nans::Canonical,
        None,
        1_000_000,
        &Default::default(),
        false,
        &[],
        None,
        None,
    )
    .0;
    assert_eq!(
        report.outcome,
        hirsel_core_eval::Outcome::Returned(vec![0]),
        "{:?}",
        report.outcome
    );
    for target in [Target::X86_64Linux, Target::Aarch64Linux] {
        let native_refusal = driver
            .compile_native_compute_abi(
                needs_freestanding.clone(),
                &root_package,
                std::slice::from_ref(&free_root),
                None,
                &kit,
                profile,
                hirsel_core_ids::CodegenProfile::Speed,
                4096,
                target,
                &mut meter,
            )
            .unwrap_err()
            .to_string();
        assert!(
            native_refusal.contains(&free_root.to_string())
                && native_refusal.contains("target.unsupported: needs freestanding"),
            "{target:?}: {native_refusal}"
        );
    }
}
