use super::case_runs::run_lines_native;
use crate::support::{native_options, source_request};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::{Driver, Meter, native::Backend, package};
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::PackageManifest;
use hirsel_driver_fixtures::run_clean;
use std::path::Path;

fn list_allocation(backend: Backend) {
    run_lines_native(
        backend,
        include_str!("../../../../core/front/cases/body/list-with-capacity.hirsel"),
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn list_allocation_cranelift() {
    list_allocation(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn list_allocation_llvm() {
    list_allocation(Backend::Llvm);
}

fn list_lookup(backend: Backend) {
    run_lines_native(
        backend,
        include_str!("../../../../core/front/cases/body/list-get.hirsel"),
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn list_lookup_cranelift() {
    list_lookup(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn list_lookup_llvm() {
    list_lookup(Backend::Llvm);
}

fn list_growth(backend: Backend) {
    run_lines_native(
        backend,
        include_str!("../../../../core/front/cases/body/list-reserve.hirsel"),
    );
    run_lines_native(
        backend,
        include_str!("../../../../core/front/cases/body/list-push.hirsel"),
    );
    run_lines_native(
        backend,
        include_str!("../../../../core/front/cases/body/list-append.hirsel"),
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn list_growth_cranelift() {
    list_growth(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn list_growth_llvm() {
    list_growth(Backend::Llvm);
}

fn list_shrink(backend: Backend) {
    run_lines_native(
        backend,
        include_str!("../../../../core/front/cases/body/list-pop.hirsel"),
    );
    run_lines_native(
        backend,
        include_str!("../../../../core/front/cases/body/list-clear.hirsel"),
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn list_shrink_cranelift() {
    list_shrink(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn list_shrink_llvm() {
    list_shrink(Backend::Llvm);
}

fn list_slicing(backend: Backend) {
    run_lines_native(
        backend,
        include_str!("../../../../core/front/cases/body/list-slice.hirsel"),
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let options = native_options(backend, dir.path());
    for (body, exit) in [
        ("list.slice(p.data, 1, 3)", 98),
        ("view p.data", 97),
        ("list.slice(p.data, 1, 3)", 98),
    ] {
        let source = format!(
            r#"
type Packet {{ data: Bytes }}
fn part(p: Packet) -> View[Bytes] in p {{ {body} }}
fn first(p: Packet) -> u8 {{ part(p)[0] }}
pub fn main() -> Result[(), Exit] {{ Error(Exit(status: first(Packet(data: b"abc")))) }}
"#
        );
        let mut request = source_request(&source, dir.path());
        request.inputs.packages[1] =
            PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
        let product = driver.check(request, &mut Meter::new(false)).unwrap();
        let built = product
            .build(&DefPath::from_full("app@1/main/main").unwrap(), &options)
            .unwrap_or_else(|e| panic!("{body}: {e:?}"));
        run_clean(&built.executable, exit);
    }
}
#[test]
#[ignore = "explicit native integration target"]
fn list_slicing_cranelift() {
    list_slicing(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn list_slicing_llvm() {
    list_slicing(Backend::Llvm);
}

fn list_replacement(backend: Backend) {
    run_lines_native(
        backend,
        include_str!("../../../../core/front/cases/body/list-set-static-gap.hirsel"),
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn list_replacement_cranelift() {
    list_replacement(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn list_replacement_llvm() {
    list_replacement(Backend::Llvm);
}

fn list_zero_sized(backend: Backend) {
    run_lines_native(
        backend,
        include_str!("../../../../core/front/cases/body/list-reserve-zero-gap.hirsel"),
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn list_zero_sized_cranelift() {
    list_zero_sized(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn list_zero_sized_llvm() {
    list_zero_sized(Backend::Llvm);
}
