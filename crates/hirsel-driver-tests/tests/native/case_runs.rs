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
        let name = call.split_once('(').map_or(call, |(n, _)| n);
        let call = if case.contains(&format!("fn {name}(tasks: Tasks)")) {
            format!("{name}(tasks)")
        } else {
            call.to_owned()
        };
        let want = want.split_once(" trace ").map_or(want, |(v, _)| v);
        let want = want.split_once(" used ").map_or(want, |(v, _)| v);
        if let Some(cause) = want.strip_prefix("fail ") {
            let cause = cause.split_once(',').map_or(cause, |(first, _)| first);
            arms += &format!(
                "    {} => {{ let _ = {call}; Ok(()) }},\n",
                failures.len() + 1
            );
            failures.push((call, cause));
        } else {
            checks += &format!(
                "      if {call} != {want} {{ return Error(Exit(status: {})) }}\n",
                i + 1
            );
        }
    }
    let tasks = case.contains("(tasks: Tasks)");
    let (params, waits) = if tasks {
        (", tasks: Tasks", " waits")
    } else {
        ("", "")
    };
    let dir = tempfile::tempdir().unwrap();
    let executable = build(
        backend,
        tasks,
        &format!(
            "{case}\npub fn main(a: Args{params}) -> Result[(), Exit]{waits} {{\n  match args.len(a) {{\n    0 => {{\n{checks}      Ok(())\n    }},\n{arms}    _ => Error(Exit(status: 255)),\n  }}\n}}\n"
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

fn build(backend: Backend, tasks: bool, source: &str, dir: &Path) -> std::path::PathBuf {
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(case_request(source, dir), &mut Meter::new(false))
        .unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let mut options = native_options(backend, dir);
    if tasks {
        options.grant_mask = 1 << hirsel_pkg::grant::kind("Tasks").unwrap();
    }
    product.build(&entry, &options).unwrap().executable
}

pub(super) fn ordered_case(backend: Backend, source: &str) {
    let dir = tempfile::tempdir().unwrap();
    run_clean(&build(backend, false, source, dir.path()), 0);
}

pub(super) fn refused_case(backend: Backend, case: &str) {
    let rules: Vec<&str> = case
        .lines()
        .filter_map(|l| l.strip_prefix("// expect: refuse ")?.split(' ').next())
        .collect();
    assert!(!rules.is_empty(), "a refuse line");
    let dir = tempfile::tempdir().unwrap();
    let source = format!("{case}\npub fn main() -> Result[(), Exit] {{ Ok(()) }}\n");
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(case_request(&source, dir.path()), &mut Meter::new(false))
        .unwrap();
    let found: Vec<&str> = product
        .diagnostics
        .iter()
        .map(|d| d.rule.as_str())
        .collect();
    assert_eq!(found, rules);
    assert!(product.incomplete.is_empty());
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    assert!(matches!(
        product.build(&entry, &native_options(backend, dir.path())),
        Err(hirsel_core_driver::NativeStop::Check(message)) if message.contains(rules[0])
    ));
}
