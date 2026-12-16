use super::*;

#[test]
fn build_root_budget_refusal_has_a_checked_manifest_edit() {
    use hirsel_envelope::{Applicability, BudgetAmount, RepairFact};
    hirsel_core_eval::validate::install();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(hirsel_pkg::package_dir::MANIFEST);
    let source = r#"pkg_v1.Package(
    name: "local/test",
    version: "1.0.0",
    min_hirsel: "0.4.4",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [],
    build: Some(Build(root_limit: Some(33554432))),
    place: Some(Place(n_place: Some(67108864))),
)
"#;
    std::fs::write(&path, source).unwrap();
    let failure = place_root(
        "build",
        true,
        Some(33554432),
        Some(67108864),
        Some(directory.path()),
    )
    .unwrap_err();
    let diagnostic = &failure.diagnostics[0];
    assert_eq!(
        diagnostic.repair,
        Some(RepairFact::BudgetExceeded {
            knob: Some("build.root_limit".into()),
            amount: Some(BudgetAmount::Number(67108864)),
            limit: 33554432,
            unit: "bytes".into(),
        })
    );
    let [fix] = diagnostic.fixes.as_slice() else {
        panic!("{diagnostic:?}")
    };
    assert_eq!(fix.applicability, Applicability::Maybe);
    let [edit] = fix.edits.as_slice() else {
        panic!("{fix:?}")
    };
    assert_eq!(edit.module, path.display().to_string());
    assert_eq!(edit.old, "33554432");
    assert_eq!(edit.text, "67108864");
    assert_eq!((edit.line, edit.column), (Some(8), Some(40)));
    let resolved =
        hirsel_core_driver::diagnostics::apply::resolve(fix, |_| Ok(((), source.as_bytes())))
            .unwrap();
    let repaired =
        hirsel_core_driver::diagnostics::apply::splice(source.as_bytes(), &resolved[&()]);
    use hirsel_config_schema::{Config, Limits, pkg_v1};
    let package = pkg_v1::Package::read(&repaired, Limits::default()).unwrap();
    assert!(
        place_root(
            "build",
            true,
            package.build.unwrap().root_limit,
            package.place.unwrap().n_place,
            Some(directory.path())
        )
        .is_ok()
    );
}

#[test]
fn test_timeout_is_accepted_with_eval_and_mixed_backends() {
    for backend in ["eval", "eval,cranelift", "cranelift,eval"] {
        let flags = CompilerFlags::read(
            vec![
                Opt::TestBackend(backend.into()),
                Opt::TestTimeout("300".into()),
            ],
            "test",
        )
        .unwrap_or_else(|e| panic!("backend {backend} rejected --test-timeout: {e}"));
        assert_eq!(flags.test_timeout, Some(Duration::from_secs(300)));
    }
    let err = CompilerFlags::read(vec![Opt::TestBackend("eval".into()), Opt::Sim], "test")
        .err()
        .expect("eval must still refuse --sim");
    assert!(err.to_string().contains("--sim"), "{err}");
}

#[test]
fn consumer_cross_install_flags_require_valid_product_modes() {
    let flags = CompilerFlags::read(
        vec![
            Opt::Install("/tmp/prefix".into()),
            Opt::ConsumerCompiler("/tmp/hirsel-arm64".into()),
            Opt::ConsumerLlvm("/tmp/libLLVM.so.23.1".into()),
        ],
        "std-product",
    )
    .expect("cross-install flags must be accepted with --install");
    assert_eq!(
        flags.consumer_compiler,
        Some(PathBuf::from("/tmp/hirsel-arm64"))
    );
    assert_eq!(
        flags.consumer_llvm,
        Some(PathBuf::from("/tmp/libLLVM.so.23.1"))
    );

    let prebuild = CompilerFlags::read(
        vec![
            Opt::Store("/tmp/store".into()),
            Opt::Target("aarch64-unknown-linux-gnu".into()),
            Opt::ConsumerLlvm("/tmp/libLLVM.so.23.1".into()),
        ],
        "std-product",
    )
    .expect("--consumer-llvm must remain accepted for --store --target prebuild");
    assert_eq!(
        prebuild.consumer_llvm,
        Some(PathBuf::from("/tmp/libLLVM.so.23.1"))
    );

    let err = CompilerFlags::read(
        vec![Opt::ConsumerCompiler("/tmp/hirsel-arm64".into())],
        "core-product",
    )
    .err()
    .expect("--consumer-compiler without --install must be refused");
    assert!(err.to_string().contains("--consumer-compiler"), "{err}");

    let err = CompilerFlags::read(
        vec![
            Opt::Install("/tmp/prefix".into()),
            Opt::Store("/tmp/store".into()),
            Opt::ConsumerLlvm("/tmp/libLLVM.so.23.1".into()),
        ],
        "std-product",
    )
    .err()
    .expect("--consumer-llvm with both --install and --store must be refused");
    assert!(err.to_string().contains("--consumer-llvm"), "{err}");
}

#[test]
fn compiler_grant_requires_operator_settings_and_obeys_the_host() {
    hirsel_core_eval::validate::install();
    let file = tempfile::NamedTempFile::new().unwrap();
    let path = Opt::SettingsFile(file.path().to_str().unwrap().into());
    let key = "host.registry.check.wall_ms";
    let override_wall = Opt::Setting(format!("{key}=100"));
    for (cpu, wall, memory) in [(4, 4000, 256 << 20), (40, 60000, 640 << 20)] {
        std::fs::write(file.path(), format!("registry.Settings(host: Host(registry: Some(Registry(check: Some(Check(cpu_seconds: Some({cpu}), wall_ms: Some({wall}), memory_bytes: Some({memory})))))))")).unwrap();
        let flags = CompilerFlags::read(vec![path.clone()], "run").unwrap();
        assert_eq!(
            flags.compiler_args,
            [format!(
                "--hirsel-compiler-settings={}",
                file.path().canonicalize().unwrap().display()
            )]
        );
        let error = CompilerFlags::read(vec![path.clone(), override_wall.clone()], "run")
            .err()
            .unwrap();
        assert!(error.to_string().contains(key), "{error}");
        let mut args = Vec::new();
        assert!(
            run_grants("run", &Default::default(), flags.compiler_args, &mut args)
                .unwrap_err()
                .contains("Compiler grant")
        );
        assert!(args.is_empty());
    }
    for injected in [
        "--hirsel-compiler-set=host.registry.check.memory_bytes=4294967296",
        "--hirsel-compiler-settings=/tmp/other",
    ] {
        let mut args = vec![injected.to_owned()];
        assert!(run_grants("run", &Default::default(), Vec::new(), &mut args).is_err());
        let mut literal = vec!["--label".to_owned(), injected.to_owned()];
        run_grants("run", &Default::default(), Vec::new(), &mut literal).unwrap();
        assert_eq!(literal, ["--label", injected]);
    }
    let too_large = Opt::Setting("host.registry.check.memory_bytes=18446744073709551615".into());
    assert!(
        CompilerFlags::read(vec![too_large], "run")
            .err()
            .unwrap()
            .to_string()
            .contains("memory_bytes")
    );
}
