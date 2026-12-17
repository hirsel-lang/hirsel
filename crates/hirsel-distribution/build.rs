use object::{Architecture, BinaryFormat, Object, ObjectSymbol, read::archive::ArchiveFile};
use std::{env, fs, path::PathBuf};

fn main() {
    const NAME: &str = "libhirsel_release_zstd.a";
    println!("cargo:rerun-if-env-changed=HIRSEL_RELEASE_ZSTD_COMPONENT");
    let source = env::var_os("HIRSEL_RELEASE_ZSTD_COMPONENT")
        .map_or_else(|| PathBuf::from(NAME), PathBuf::from);
    println!("cargo:rerun-if-changed={}", source.display());
    let bytes = fs::read(&source).expect("read the same-build release codec archive");
    let archive = ArchiveFile::parse(&*bytes).expect("release codec archive");
    let mut members = archive.members();
    let member = members
        .next()
        .expect("missing release codec object")
        .expect("release codec member");
    assert_eq!(member.name(), b"hirsel_release_zstd_v1.o");
    assert!(members.next().is_none(), "multiple release codec objects");
    let object = object::File::parse(member.data(bytes.as_slice()).expect("release codec object"))
        .expect("release codec format");
    let expected = match env::var("TARGET").unwrap().as_str() {
        "x86_64-unknown-linux-gnu" => (
            Architecture::X86_64,
            BinaryFormat::Elf,
            "hirsel_release_zstd_v1",
        ),
        "aarch64-unknown-linux-gnu" => (
            Architecture::Aarch64,
            BinaryFormat::Elf,
            "hirsel_release_zstd_v1",
        ),
        "aarch64-apple-darwin" => (
            Architecture::Aarch64,
            BinaryFormat::MachO,
            "_hirsel_release_zstd_v1",
        ),
        other => panic!("unsupported release codec target {other}"),
    };
    assert_eq!(
        (object.architecture(), object.format()),
        (expected.0, expected.1)
    );
    let entry = object
        .symbol_by_name(expected.2)
        .expect("missing release codec entry");
    assert!(entry.is_definition() && entry.is_global() && entry.kind() == object::SymbolKind::Text);
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join(NAME), &bytes).expect("stage checked release codec");
    println!("cargo:rustc-link-search=native={}", out.display());
}
