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
fn compute_selection_wire_boundary_and_option_extraction() {
    use hirsel_cli_args::SdkOption as S;
    assert_eq!(
        emit(None, None, false, false).unwrap(),
        (Emit::Wasm, PathBuf::from("program.wasm"))
    );
    assert_eq!(
        emit(Some("staticlib"), None, false, true).unwrap(),
        (Emit::StaticLibrary(HOST_TARGET), PathBuf::from("compute"))
    );
    assert_eq!(
        emit(
            Some("staticlib"),
            Some(Target::Aarch64Ios.triple()),
            false,
            false
        )
        .unwrap()
        .0,
        Emit::StaticLibrary(Target::Aarch64Ios)
    );
    assert!(
        emit(
            Some("staticlib"),
            Some("riscv64-unknown-linux-gnu"),
            false,
            false
        )
        .is_err()
    );
    assert!(emit(None, Some("wasm32"), false, true).is_err());

    let mut place = options(&["--product", "place", "--entry", "a@1/m/f"]);
    assert_eq!(build_product(&mut place).unwrap(), Product::Place);
    assert_eq!(place, options(&["--entry", "a@1/m/f"]));
    assert_eq!(
        build_product(&mut options(&["--target", "wasm32"])).unwrap(),
        Product::Compute
    );
    assert!(build_product(&mut options(&["--product", "place", "--target", "wasm32"])).is_err());

    let mut swift = vec![S::Product("place".into()), S::Entry("a@1/m/f".into())];
    assert_eq!(swift_product(&mut swift).unwrap(), Product::Place);
    assert_eq!(swift, [S::Entry("a@1/m/f".into())]);
    assert_eq!(
        swift_product(&mut vec![
            S::Product("compute".into()),
            S::ComputeState("a@1/m/T".into()),
        ])
        .unwrap(),
        Product::Compute
    );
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
