use hirsel_core_driver::prelude::*;
mod build_identity {
    use super::*;
    use crate::native::recipe_build::Publication;
    use hirsel_code_admission::code_store::CodeStore;

    fn checked(source: &str, dir: &Path) -> Arc<CheckProduct> {
        let mut request = source_request(source, dir);
        let libraries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
        request.inputs.packages[1] =
            PackageManifest::directory(&libraries.join("core"), package("core"), true).unwrap();
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(request, &mut Meter::new(false))
            .unwrap();
        assert!(
            product.accepted(),
            "{:?} {:?}",
            product.diagnostics,
            product.incomplete
        );
        product
    }

    fn publish(source: &str, dir: &Path, options: &NativeOptions, code: &CodeStore) -> Publication {
        let product = checked(source, dir);
        let entry = DefPath::from_full("app@1/main/main").unwrap();
        let reached = product.reachable(&entry, options.instances()).unwrap();
        product
            .publish_release(&entry, &reached, options, code, 16 * 1024 * 1024)
            .unwrap()
    }

    #[test]
    fn grant_binding_order() {
        let dir = tempfile::tempdir().unwrap();
        let code = CodeStore::new(dir.path().join("code"));
        let mut options = native_options(Backend::Cranelift, dir.path());
        let source = "pub fn main(first: Dir, argv: Args, second: Dir) -> Result[(), Exit] waits {\n\
            let one = result.unwrap(host.open(first, \"first\", CreateNew));\n\
            result.unwrap(host.close(take one));\n\
            let two = result.unwrap(host.open(second, \"second\", CreateNew));\n\
            result.unwrap(host.close(take two));\n\
            if args.len(argv) == 0u64 { Error(Exit(status: 20u8)) }\n\
            else if args.len(argv) == 2u64 { Error(Exit(status: 22u8)) }\n\
            else { Error(Exit(status: 1u8)) }\n}\n";
        for path in ["x", "y"] {
            std::fs::create_dir(dir.path().join(path)).unwrap();
        }
        let mut recipes = Vec::new();
        for paths in [["x", "y"], ["y", "x"]] {
            options.directories = paths.map(str::to_owned).to_vec();
            let release = publish(source, dir.path(), &options, &code);
            recipes.push(release.root());
            let built = release.assemble(&options, Default::default()).unwrap();
            for (argv, status) in [(&[][..], 20), (&["a", "b"][..], 22)] {
                let run = Command::new(&built.executable)
                    .args(argv)
                    .current_dir(dir.path())
                    .output()
                    .unwrap();
                assert_eq!(run.status.code(), Some(status), "{argv:?}: {run:?}");
                assert!(
                    dir.path().join(paths[0]).join("first").is_file(),
                    "first parameter received {}",
                    paths[0]
                );
                assert!(
                    dir.path().join(paths[1]).join("second").is_file(),
                    "second parameter received {}",
                    paths[1]
                );
                std::fs::remove_file(dir.path().join(paths[0]).join("first")).unwrap();
                std::fs::remove_file(dir.path().join(paths[1]).join("second")).unwrap();
            }
        }
        assert_ne!(
            recipes[0], recipes[1],
            "swapping the grant bindings must change R"
        );
    }

    #[test]
    fn test_binaries_take_no_place() {
        use hirsel_pkg::package_content::archive_digest;
        let search = std::env::var_os("PATH").unwrap_or_default();
        let image = hirsel_host_tools::find_program(Path::new("true"), &search).unwrap();
        let profile = format!(
            "exec_v1.Policy(profiles: [(\"true\", Profile(image: {:?}, sha256: \"{}\", argv0: \"true\", args: [[]], env: [], dirs: [(\"work\", \"/\")]))])",
            image.to_str().unwrap(),
            hirsel_core_ids::hex::encode(&archive_digest(&std::fs::read(&image).unwrap())),
        );
        let source = "@test\nfn writes_its_directory(d: Dir) -> Result[(), ()] waits {\n\
            let file = result.unwrap(host.open(d, \"probe\", CreateNew))\n\
            result.unwrap(host.close(take file))\n\
            Ok(())\n}\n\
            @test\nfn reads_its_policy(e: Exec) -> Result[(), ()] { Ok(()) }\n";
        let tests = ["writes_its_directory", "reads_its_policy"];
        let places = [PackageLaw::new(), PackageLaw::new()];
        let mut runs = Vec::new();
        for law in &places {
            law.app("app", "");
            law.write("app/main.hirsel", source);
            law.write("profiles.hcfg", &profile);
            std::fs::create_dir(law.path("data")).unwrap();
            let out = law.path("out");
            let (status, stdout, stderr) = law.run(&[
                "test",
                "app",
                "--json",
                "--set",
                "tests.root_limit=67108864",
                "--grant",
                "Exec=profiles.hcfg true",
                "--dir",
                "data",
                "-o",
                out.to_str().unwrap(),
            ]);
            assert_eq!(status, Some(0), "{stdout}\n{stderr}");
            assert!(
                law.path("data/probe").is_file(),
                "the Dir slot is this place's"
            );
            let slots = crate::testing::detached::slot_root(&law.path("cache/hirsel/cas"));
            assert!(
                !slots.exists(),
                "test executables are not retained in link slots"
            );
            let run = tests.map(|test| {
                let test = DefPath::from_full(&format!("local/app@1/main/{test}")).unwrap();
                let name = ContentHash::of_bytes(test.to_string().as_bytes()).to_string();
                let bytes = std::fs::read(out.join(name)).unwrap();
                object::File::parse(bytes.as_slice()).expect("exported test executable");
                bytes
            });
            runs.push(run);
        }
        for (test, (a, b)) in tests.iter().zip(runs[0].iter().zip(&runs[1])) {
            assert!(a == b, "{test}: the binaries differ between places");
        }
    }
}

#[test]
fn build_workers_is_absent_from_identity_and_refuses_invalid_or_embedded() {
    let dir = tempfile::tempdir().unwrap();
    let source = r#"
fn echo(take n: u64) -> u64 { n + 1 }
pub fn main(tasks: Tasks) -> Result[(), Exit] waits {
    let h = result.unwrap(task.spawn_unit(tasks, bytes 4096, 6u64, echo))
    if result.unwrap(task.join(take h)) == 7 { Ok(()) } else { Error(Exit(status: 3)) }
}
"#;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut request = source_request(source, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let mut base = native_options(Backend::Cranelift, dir.path());
    base.grant_mask = 1 << grant_kind("Tasks").unwrap();

    let mut opts_none = base.clone();
    opts_none.output = dir.path().join("prog-none");
    let built_none = product.build(&entry, &opts_none).unwrap();

    let mut opts1 = base.clone();
    opts1.workers = Some(1);
    opts1.output = dir.path().join("prog-1");
    let built1 = product.build(&entry, &opts1).unwrap();

    let mut opts8 = base.clone();
    opts8.workers = Some(8);
    opts8.output = dir.path().join("prog-8");
    let built8 = product.build(&entry, &opts8).unwrap();

    assert_eq!(built_none.identity, built1.identity);
    assert_eq!(built1.identity, built8.identity);
    assert_eq!(built1.compiled, 0);
    assert_eq!(built8.compiled, 0);

    for (prog, expected) in [(&built1.executable, 1usize), (&built8.executable, 8usize)] {
        let out = Command::new(prog)
            .env("HIRSEL_XSTATS", "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        assert!(
            stderr
                .lines()
                .any(|line| line.starts_with(&format!("untied-stats workers={expected} "))),
            "expected workers={expected} in:\n{stderr}"
        );
    }

    for invalid in [0u32, 1025u32] {
        let mut opts = base.clone();
        opts.workers = Some(invalid);
        opts.output = dir.path().join(format!("prog-bad-{invalid}"));
        assert!(product.build(&entry, &opts).is_err(), "accepted {invalid}");
    }

    let mut embedded = base.clone();
    embedded.output_kind = OutputKind::StaticLibrary;
    embedded.workers = Some(2);
    embedded.output = dir.path().join("libprog.a");
    assert!(product.build(&entry, &embedded).is_err());
}
