use crate::support::{native_options, source_request};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::{Driver, Meter, NativeStop, PackageProduct, native::Backend, package};
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::CorpusManifest;
use hirsel_driver_fixtures::run_clean;

fn product_entry(backend: Backend, optimize: bool) {
    let dir = tempfile::tempdir().unwrap();
    let mut options = native_options(backend, dir.path());
    options.codegen = hirsel_core_ids::CodegenProfile::native_default(optimize);
    let source = "pub fn main() -> Result[(), Exit] { Error(Exit(status: identity(answer()))) }\n";
    let mut request = source_request(source, dir.path());
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(dir.path().join("core.hirsel"))
        .unwrap()
        .write_all(b"pub fn answer() -> u8 { 7u8 }\npub fn identity[T](take x: T) -> T { x }\n")
        .unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let checked = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request.clone(), &mut Meter::new(false))
        .unwrap();
    let mut first = options.clone();
    first.cas = dir.path().join("first-cas");
    let native = checked.build(&entry, &first).unwrap();
    run_clean(&native.executable, 7);
    request.store = dir.path().join("image-request");
    let cache = dir.path().join("products");
    let core = request
        .inputs
        .packages
        .iter()
        .find(|p| p.package == package("core"))
        .unwrap()
        .clone();
    drop(
        PackageProduct::sources(
            hirsel_compiler_id::IDENTITY,
            CorpusManifest {
                core: package("core"),
                packages: vec![core],
            },
            &cache,
            &mut Meter::new(false),
        )
        .unwrap(),
    );
    let installed = Driver::new(hirsel_compiler_id::IDENTITY)
        .check_reachable_with_product(
            request,
            &dir.path().join("products"),
            &mut Meter::new(false),
        )
        .unwrap();
    let native = installed.build(&entry, &options).unwrap();
    run_clean(&native.executable, 7);
    assert_eq!(installed.rechecked.len(), 1);
    assert_eq!(installed.image.as_ref().unwrap().decoded_bodies(), 2);
    let mut other_options = native_options(backend, dir.path());
    other_options.codegen = hirsel_core_ids::CodegenProfile::native_default(optimize);
    if optimize {
        let built = installed.build(&entry, &other_options).unwrap();
        assert_eq!(built.identity, native.identity);
        assert_eq!(built.compiled, 0);
        run_clean(&built.executable, 7);
    } else {
        let objects = installed.emit_reachable(&entry, &other_options).unwrap();
        let core = objects
            .iter()
            .filter(|o| o.instance.definition.package_is("core", "1"))
            .collect::<Vec<_>>();
        assert_eq!(core.len(), 2);
        assert!(objects.iter().all(|o| !o.compiled));
    }
    let mut request = source_request("pub fn main()->Result[(),Exit] { Ok(()) }", dir.path());
    std::fs::OpenOptions::new().append(true).open(dir.path().join("core.hirsel")).unwrap().write_all(b"pub fn answer() -> u8 { 7u8 }\npub fn identity[T](take x: T) -> T { x }\npub fn unused_bad() -> u64 { true }\n").unwrap();
    request.store = dir.path().join("reached-negative");
    let refused = Driver::new(hirsel_compiler_id::IDENTITY)
        .check_reachable_with_product(request, &cache, &mut Meter::new(false))
        .unwrap();
    assert!(
        matches!(refused.build(&entry,&options),Err(NativeStop::Check(message)) if message.contains("LANG-11"))
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn published_core_entry_cranelift() {
    product_entry(Backend::Cranelift, false);
}
#[test]
#[ignore = "explicit native integration target"]
fn published_core_entry_llvm() {
    product_entry(Backend::Llvm, false);
}
#[test]
#[ignore = "explicit native integration target"]
fn release_builds_published_core_whole_program() {
    product_entry(Backend::Llvm, true);
}

fn exercise(backend: Backend) {
    let dir = tempfile::tempdir().unwrap();
    let options = native_options(backend, dir.path());
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let edited = "pub fn main() -> Result[(), Exit] { Error(Exit(status: answer())) }\nfn answer() -> u8 { add(3u8, 4u8) }\nfn add(a: u8, b: u8) -> u8 { a + b + 1u8 }\nfn unused[T](take x: T) -> T { x }\n";
    let product = driver
        .check(source_request(edited, dir.path()), &mut Meter::new(false))
        .unwrap();
    let changed = product.build(&entry, &options).unwrap();
    run_clean(&changed.executable, 8);
    let objects = product.emit_reachable(&entry, &options).unwrap();
    let callee = objects
        .iter()
        .find(|o| o.instance.definition.0.name == "add")
        .unwrap();
    callee.put_stored(b"bad object").unwrap();
    let (rebuilt, repaired_work) = match backend {
        Backend::Cranelift => (0, (2, 1)),
        Backend::Llvm => (1, (1, 0)),
    };
    let warm = product.build(&entry, &options).unwrap();
    assert_eq!((warm.compiled, warm.linked), (rebuilt, false));
    run_clean(&warm.executable, 8);
    let caller = edited.replace("add(3u8, 4u8)", "add(3u8, 5u8)");
    let product = driver
        .check(source_request(&caller, dir.path()), &mut Meter::new(false))
        .unwrap();
    let repaired = product.build(&entry, &options).unwrap();
    assert_eq!(
        (repaired.compiled, repaired.reach.objects_refused),
        repaired_work
    );
    run_clean(&repaired.executable, 9);
}
#[test]
#[ignore = "explicit native integration target"]
fn prog3_prog6_cranelift_source_entries_link_run_and_reuse() {
    exercise(Backend::Cranelift)
}
#[test]
#[ignore = "explicit native integration target"]
fn prog3_prog6_llvm_source_entries_link_run_and_reuse() {
    exercise(Backend::Llvm)
}
