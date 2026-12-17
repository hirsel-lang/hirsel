use super::*;
use hirsel_core_driver::compute::NativeCompute;

fn options(words: &[&str]) -> Vec<Opt> {
    words
        .chunks(2)
        .map(|pair| match pair {
            ["--target", v] => Opt::Target((*v).into()),
            ["--emit", v] => Opt::Emit((*v).into()),
            ["--product", v] => Opt::Product((*v).into()),
            ["--entry", v] => Opt::Entry((*v).into()),
            other => panic!("unexpected {other:?}"),
        })
        .collect()
}

#[test]
fn compute_output_follows_target_and_emit() {
    let linux = "x86_64-unknown-linux-gnu";
    let ios = Target::Aarch64Ios.triple();
    // Hand-derived from the CLI contract: wasm32 or no target emits the
    // module; a native triple needs --emit staticlib and never falls back.
    let cases: [(Option<&str>, Option<&str>, Option<Emit>); 9] = [
        (None, None, Some(Emit::Wasm)),
        (Some("wasm"), Some("wasm32"), Some(Emit::Wasm)),
        (None, Some("wasm32-unknown-unknown"), Some(Emit::Wasm)),
        (
            Some("staticlib"),
            Some(linux),
            Some(Emit::StaticLibrary(Target::X86_64Linux)),
        ),
        (
            Some("staticlib"),
            Some(ios),
            Some(Emit::StaticLibrary(Target::Aarch64Ios)),
        ),
        (
            Some("staticlib"),
            None,
            Some(Emit::StaticLibrary(HOST_TARGET)),
        ),
        (None, Some(linux), None),
        (Some("staticlib"), Some("wasm32"), None),
        (Some("exe"), Some(linux), None),
    ];
    for (kind, target, expected) in cases {
        assert_eq!(emit(kind, target).ok(), expected, "{kind:?} {target:?}");
    }
    assert!(emit(Some("staticlib"), Some("riscv64-unknown-linux-gnu")).is_err());
}

#[test]
fn product_flag_selects_and_leaves_the_place_build_unchanged() {
    let mut place = options(&["--product", "place", "--entry", "a@1/m/f"]);
    assert_eq!(build_product(&mut place).unwrap(), Product::Place);
    assert_eq!(place, options(&["--entry", "a@1/m/f"]));

    let mut native = options(&["--product", "compute", "--emit", "staticlib"]);
    assert_eq!(build_product(&mut native).unwrap(), Product::Compute);
    assert_eq!(native, options(&["--emit", "staticlib"]));

    for implicit in [&["--target", "wasm32"][..], &["--emit", "wasm"]] {
        assert_eq!(
            build_product(&mut options(implicit)).unwrap(),
            Product::Compute
        );
    }
    assert_eq!(
        build_product(&mut options(&["--emit", "staticlib"])).unwrap(),
        Product::Place
    );
    assert!(build_product(&mut options(&["--product", "place", "--target", "wasm32"])).is_err());
    assert!(build_product(&mut options(&["--product", "service"])).is_err());
}

#[test]
fn swift_product_keeps_place_options_and_refuses_a_stray_state() {
    use hirsel_cli_args::SdkOption as S;
    let mut place = vec![S::Product("place".into()), S::Entry("a@1/m/f".into())];
    assert_eq!(swift_product(&mut place).unwrap(), Product::Place);
    assert_eq!(place, [S::Entry("a@1/m/f".into())]);
    let mut compute = vec![
        S::Product("compute".into()),
        S::ComputeState("a@1/m/T".into()),
    ];
    assert_eq!(swift_product(&mut compute).unwrap(), Product::Compute);
    assert!(swift_product(&mut vec![S::ComputeState("a@1/m/T".into())]).is_err());
}

fn product() -> NativeCompute {
    let symbol = "hirsel_compute_v2_0123abcd".to_owned();
    NativeCompute {
        archive: b"!<arch>\n".to_vec(),
        header: format!("#ifndef HIRSEL_COMPUTE_H\n#define HC_PRODUCT {symbol}\n#endif\n"),
        descriptor: b"{\"abi\":2}".to_vec(),
        symbol,
    }
}

#[test]
fn native_translation_must_publish_the_checked_contract() {
    let descriptor = b"{\"abi\":2}";
    assert_eq!(native::admit(&product(), descriptor), Ok(()));
    assert!(native::admit(&product(), b"{\"abi\":3}").is_err());
    let broken: [fn(&mut NativeCompute); 4] = [
        |p| p.symbol = "hirsel_compute_v2_".into(),
        |p| p.symbol = "hirsel_embed_v4_anchor_0123".into(),
        |p| p.header = "#define HC_PRODUCT hirsel_compute_v2_ffff\n".into(),
        |p| p.archive = b"\x7fELF".to_vec(),
    ];
    for (index, break_it) in broken.into_iter().enumerate() {
        let mut native = product();
        break_it(&mut native);
        assert!(native::admit(&native, descriptor).is_err(), "case {index}");
    }
}

#[test]
fn publication_replaces_its_own_output_and_refuses_a_foreign_directory() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("compute");
    let owned = |name: &std::ffi::OsStr| name == native::ARCHIVE || name == native::HEADER;
    let stage = |bytes: &[u8]| {
        let stage = stage_for(&out).unwrap();
        fs::write(stage.path().join(native::ARCHIVE), bytes).unwrap();
        stage
    };

    let first = stage(b"one");
    publish(first.path(), &out, owned).unwrap();
    let second = stage(b"two");
    publish(second.path(), &out, owned).unwrap();
    assert_eq!(fs::read(out.join(native::ARCHIVE)).unwrap(), b"two");

    fs::write(out.join("notes.txt"), b"mine").unwrap();
    let third = stage(b"three");
    assert!(publish(third.path(), &out, owned).is_err());
    assert_eq!(fs::read(out.join(native::ARCHIVE)).unwrap(), b"two");
    assert_eq!(fs::read(out.join("notes.txt")).unwrap(), b"mine");
}
