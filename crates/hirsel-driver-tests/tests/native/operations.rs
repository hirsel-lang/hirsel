use super::case_runs::{case_request, ordered_case};
use crate::support::native_options;
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::{CheckRequest, Driver, Meter, native::Backend};
use hirsel_core_ids::DefPath;
use hirsel_driver_fixtures::run_clean;
use hirsel_pkg::grant::kind as grant_kind;
use std::path::Path;
use std::process::{Command, Output};

fn runtime_source(name: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(format!("core/front/runtime/{name}.hirsel"))).unwrap()
}

fn run(backend: Backend, source: &str, root_limit: u64, grants: u64, args: &[&str]) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(case_request(source, dir.path()), &mut Meter::new(false))
        .unwrap();
    let mut options = native_options(backend, dir.path());
    options.root_limit = root_limit;
    options.grant_mask = grants;
    let built = product
        .build(&DefPath::from_full("app@1/main/main").unwrap(), &options)
        .unwrap_or_else(|e| panic!("{source}: {e:?}"));
    Command::new(built.executable).args(args).output().unwrap()
}

fn clean_runtime(backend: Backend, name: &str, root_limit: u64, grants: u64) {
    let output = run(backend, &runtime_source(name), root_limit, grants, &[]);
    assert_eq!(output.status.code(), Some(0), "{name}: {output:?}");
    assert!(
        output.stdout.is_empty() && output.stderr.is_empty(),
        "{name}: {output:?}"
    );
}

fn generic_runtime_operations(backend: Backend) {
    for (name, room, grants) in [
        ("generic-channel-unit", 64, 0),
        ("generic-channel-record-refusal", 81 + 32, 0),
        ("generic-channel-resource-refusal", 71 + 32, 0),
        ("generic-channel-count-refusal", 1000 + 32, 0),
        ("generic-channel-transfer-record", 1000, 0),
        ("generic-channel-transfer-resource", 1000, 0),
        ("generic-task-spawn-refusal", 360, 1 << 9),
        ("generic-task-spawn-join", 1000, 1 << 9),
    ] {
        clean_runtime(backend, name, 288 + room, grants);
    }
}
#[test]
#[ignore = "explicit native integration target"]
fn generic_runtime_operations_cranelift() {
    generic_runtime_operations(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn generic_runtime_operations_llvm() {
    generic_runtime_operations(Backend::Llvm);
}

fn generic_counted_operations(backend: Backend) {
    for (name, room) in [
        ("generic-box-unit", 0),
        ("generic-box-string", 24),
        ("generic-box-record-refusal", 7 + 32),
        ("generic-box-resource-refusal", 55 + 32),
        ("generic-rc-unwrap", 16),
        ("generic-rc-boxed-refusal", 31 + 32),
        ("generic-arc-unwrap", 16),
        ("generic-arc-boxed-refusal", 31 + 32),
    ] {
        clean_runtime(backend, name, 288 + room, 0);
    }
}
#[test]
#[ignore = "explicit native integration target"]
fn generic_counted_operations_cranelift() {
    generic_counted_operations(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn generic_counted_operations_llvm() {
    generic_counted_operations(Backend::Llvm);
}

fn returned_argument_views(backend: Backend) {
    let source = runtime_source("args-returned-views");
    let output = run(backend, &source, 288, 1 << 4, &["alpha", "beta", ""]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(output.stdout, b"alphabeta");
    assert!(output.stderr.is_empty());
}
#[test]
#[ignore = "explicit native integration target"]
fn returned_argument_views_cranelift() {
    returned_argument_views(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn returned_argument_views_llvm() {
    returned_argument_views(Backend::Llvm);
}

fn string_growth_operations(backend: Backend) {
    clean_runtime(backend, "string-growth", 288 + 16 + 32 + 8, 0);
    clean_runtime(backend, "string-growth-refusal", 288 + 32, 0);
}
#[test]
#[ignore = "explicit native integration target"]
fn string_growth_operations_cranelift() {
    string_growth_operations(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn string_growth_operations_llvm() {
    string_growth_operations(Backend::Llvm);
}

fn string_shorten_operations(backend: Backend) {
    clean_runtime(backend, "string-shorten", 296, 0);
}
#[test]
#[ignore = "explicit native integration target"]
fn string_shorten_operations_cranelift() {
    string_shorten_operations(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn string_shorten_operations_llvm() {
    string_shorten_operations(Backend::Llvm);
}

fn resource_grant(backend: Backend) {
    ordered_case(
        backend,
        include_str!("../../../../core/front/cases/body/resource-grant.hirsel"),
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn resource_grant_cranelift() {
    resource_grant(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn resource_grant_llvm() {
    resource_grant(Backend::Llvm);
}
fn ordered_generic(backend: Backend) {
    ordered_case(
        backend,
        include_str!("../../../../core/front/cases/body/ordered-generic.hirsel"),
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn ordered_generic_cranelift() {
    ordered_generic(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn ordered_generic_llvm() {
    ordered_generic(Backend::Llvm);
}

fn generic_view_payload(backend: Backend) {
    ordered_case(backend, &runtime_source("generic-view-payload"));
}
#[test]
#[ignore = "explicit native integration target"]
fn generic_view_payload_cranelift() {
    generic_view_payload(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn generic_view_payload_llvm() {
    generic_view_payload(Backend::Llvm);
}

fn region_recursive_instance(backend: Backend) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    std::fs::create_dir(&app).unwrap();
    std::fs::write(
        app.join("main.hirsel"),
        runtime_source("region-recursive-json"),
    )
    .unwrap();
    let request =
        CheckRequest::directory(&app, &root.join("core"), &dir.path().join("store")).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    let entry = DefPath::from_full("local/app@1/main/main").unwrap();
    let built = product
        .build(&entry, &native_options(backend, dir.path()))
        .unwrap();
    run_clean(&built.executable, 0);
}
#[test]
#[ignore = "explicit native integration target"]
fn region_recursive_instance_cranelift() {
    region_recursive_instance(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn region_recursive_instance_llvm() {
    region_recursive_instance(Backend::Llvm);
}
fn map_update_value(backend: Backend) {
    let source = format!(
        "{}{}",
        include_str!("../../../../core/front/cases/body/map-update.hirsel"),
        runtime_source("map-update-drop")
    );
    let grants = 1 << grant_kind("Stdout").unwrap();
    let output = run(backend, &source, 1_048_576, grants, &[]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(output.stdout, b"D");
    assert!(output.stderr.is_empty());
}
#[test]
#[ignore = "explicit native integration target"]
fn map_update_value_cranelift() {
    map_update_value(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn map_update_value_llvm() {
    map_update_value(Backend::Llvm);
}

fn ordered_stable(backend: Backend) {
    ordered_case(
        backend,
        include_str!("../../../../core/front/cases/body/ordered-stable.hirsel"),
    );
}
fn ordered_compact(backend: Backend) {
    ordered_case(
        backend,
        include_str!("../../../../core/front/cases/body/ordered-compact.hirsel"),
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn ordered_compact_cranelift() {
    ordered_compact(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn ordered_compact_llvm() {
    ordered_compact(Backend::Llvm);
}
fn straight_line_calls(backend: Backend) {
    const DEPTH: u64 = 1024;
    for n in [3000u64, 10000] {
        let mut source = String::from(
            "type Reg { n: u64 }\ntype RegErr = Room(u64) | Dup(u64)\nfn add(mut r: Reg, k: u64) -> Result[(), RegErr] {\n    if k == 1000000000 { return Error(Dup(k)) }\n    r.n += k\n    Ok(())\n}\nfn place(mut r: Reg, depth: u64) -> Result[(), RegErr] {\n    if depth > 1 { place(mut r, depth - 1)? }\n",
        );
        for i in 0..n {
            source.push_str(&format!("    add(mut r, {i})?\n"));
        }
        source.push_str(&format!(
            "    Ok(())\n}}\npub fn main() -> Result[(), Exit] {{\n    let mut r = Reg(n: 0)\n    match place(mut r, {DEPTH}) {{ Ok(_) => {{}}, Error(_) => return Error(Exit(status: 2)) }}\n    if r.n == {} {{ Ok(()) }} else {{ Error(Exit(status: 1)) }}\n}}\n",
            DEPTH * (n * (n - 1) / 2)
        ));
        ordered_case(backend, &source);
    }
}
#[test]
#[ignore = "explicit native integration target"]
fn straight_line_calls_cranelift() {
    straight_line_calls(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn straight_line_calls_llvm() {
    straight_line_calls(Backend::Llvm);
}
fn statement_slot_extents(backend: Backend) {
    ordered_case(
        backend,
        include_str!("../../../../core/front/cases/body/statement-slot-extents.hirsel"),
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn statement_slot_extents_cranelift() {
    statement_slot_extents(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn statement_slot_extents_llvm() {
    statement_slot_extents(Backend::Llvm);
}
#[test]
#[ignore = "explicit native integration target"]
fn ordered_stable_cranelift() {
    ordered_stable(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn ordered_stable_llvm() {
    ordered_stable(Backend::Llvm);
}
