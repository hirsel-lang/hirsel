use crate::support::{native_options, source_request};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::{CheckRequest, Driver, Meter, native::Backend, package};
use hirsel_core_ids::{DefPath, PackageId};
use hirsel_core_resolve::PackageManifest;
use hirsel_driver_fixtures::run_clean;
use std::path::Path;
use std::process::Command;

pub(super) fn run_lines_native(backend: Backend, case: &str) {
    let mut checks = String::new();
    let mut arms = String::new();
    let mut failures = vec![];
    let runs = case.lines().filter_map(|l| {
        l.strip_prefix("// expect: run ")
            .or_else(|| l.strip_prefix("// native: run "))
    });
    for (i, line) in runs.enumerate() {
        let (call, want) = line.split_once(" = ").expect("a run line");
        let want = want.split_once(" trace ").map_or(want, |(v, _)| v);
        let want = want.split_once(" used ").map_or(want, |(v, _)| v);
        if let Some(cause) = want.strip_prefix("fail ") {
            failures.push((call, cause));
            arms += &format!("    {} => {{ let _ = {call}; Ok(()) }},\n", failures.len());
        } else {
            checks += &format!(
                "      if {call} != {want} {{ return Error(Exit(status: {})) }}\n",
                i + 1
            );
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let executable = build(
        backend,
        &format!(
            "{case}\npub fn main(a: Args) -> Result[(), Exit] {{\n  match args.len(a) {{\n    0 => {{\n{checks}      Ok(())\n    }},\n{arms}    _ => Error(Exit(status: 255)),\n  }}\n}}\n"
        ),
        dir.path(),
    );
    run_clean(&executable, 0);
    for (k, (call, cause)) in failures.into_iter().enumerate() {
        let output = Command::new(&executable)
            .args(std::iter::repeat_n("x", k + 1))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(101), "{call}: {output:?}");
        assert!(output.stdout.is_empty(), "{call}: {output:?}");
        if let Some((kind, site)) = cause.split_once('@') {
            let site = if site.contains(".hirsel:") {
                site.to_owned()
            } else {
                format!("app@1/main.hirsel:{site}")
            };
            assert_eq!(
                output.stderr,
                format!("{kind} at {site}\n").as_bytes(),
                "{call}: {output:?}"
            );
        } else {
            assert!(
                output.stderr.starts_with(cause.as_bytes()),
                "{call}: {output:?}"
            );
        }
    }
}

pub(super) fn case_request(source: &str, dir: &Path) -> CheckRequest {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let mut request = source_request(source, dir);
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core"), package("core"), true).unwrap();
    for (name, path) in source
        .lines()
        .filter_map(|l| l.strip_prefix("// fixture: package ")?.split_once(' '))
    {
        let id = PackageId::v1(name);
        let mut library = PackageManifest::directory(&root.join(path), id.clone(), false).unwrap();
        library.dependencies.push(package("core"));
        request.inputs.packages[0].dependencies.push(id);
        request.inputs.packages.push(library);
    }
    request
}

fn build(backend: Backend, source: &str, dir: &Path) -> std::path::PathBuf {
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(case_request(source, dir), &mut Meter::new(false))
        .unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    product
        .build(&entry, &native_options(backend, dir))
        .unwrap()
        .executable
}

pub(super) fn ordered_case(backend: Backend, source: &str) {
    let dir = tempfile::tempdir().unwrap();
    run_clean(&build(backend, source, dir.path()), 0);
}
