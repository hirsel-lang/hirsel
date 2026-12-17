//! A build's reachable set over refused, incomplete and declaration-only
//! callees: what it refuses, censuses and reports first.
use super::*;
use crate::prelude::*;

#[test]
fn reachable_build_refuses_and_censuses_the_incomplete_callee() {
    let dir = tempfile::tempdir().unwrap();
    let source = "fn answer() -> u8 { unfinished() }\nfn unfinished() -> u8 { let _ = b\"bytes\"; 7u8 }\nfn unused[T](take x: T) -> T { x }\n";
    let entry = DefPath::from_full("app@1/main/answer").unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request(source, dir.path()), &mut Meter::new(false))
        .unwrap();
    let reachable = product.reachable(&entry, Limit::fixed(64)).unwrap();
    assert!(!reachable.accepted());
    let stopped = reachable.require().unwrap_err().to_string();
    assert!(stopped.contains("unfinished"), "{stopped}");
    assert!(
        reachable
            .first_stops
            .iter()
            .any(|s| s.definition == "app@1/main/unfinished")
    );
    assert!(
        !reachable
            .first_stops
            .iter()
            .any(|s| s.definition == "app@1/main/unused")
    );
    assert_eq!(reachable.census().values().sum::<usize>(), 1);
}

#[test]
fn reachable_build_reports_the_refusal_ahead_of_the_instance_stop_it_causes() {
    let dir = tempfile::tempdir().unwrap();
    let source = "fn answer() -> u8 { zeta(7u8) }\nfn zeta(x: Missing) -> u8 { 7u8 }\n";
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request(source, dir.path()), &mut Meter::new(false))
        .unwrap();
    let reachable = product
        .reachable(
            &DefPath::from_full("app@1/main/answer").unwrap(),
            Limit::fixed(64),
        )
        .unwrap();
    let stopped = reachable.require().unwrap_err().to_string();
    assert!(
        stopped.starts_with("check: app@1/main/zeta: app@1/main:2:12-19: LANG-7 "),
        "{stopped}"
    );
}

#[test]
fn reachable_build_keeps_refusals_in_named_signature_declarations() {
    for source in [
        "type Broken = Missing\nfn inspect(x: Broken) -> u8 { 7u8 }\nfn answer() -> u8 { inspect(7u8) }\n",
        "fn inspect(x: Broken) -> u8 { 7u8 }\nfn answer() -> u8 { inspect(7u8) }\ntype Broken = Missing\n",
    ] {
        reachable_build_keeps_the_declaration_refusal(source);
    }
}
fn reachable_build_keeps_the_declaration_refusal(source: &str) {
    let dir = tempfile::tempdir().unwrap();
    let entry = DefPath::from_full("app@1/main/answer").unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request(source, dir.path()), &mut Meter::new(false))
        .unwrap();
    let reachable = product.reachable(&entry, Limit::fixed(64)).unwrap();
    assert!(!reachable.accepted());
    assert!(!reachable.diagnostics.is_empty());
    assert!(reachable.declares(&DefPath::from_full("app@1/main/Broken").unwrap()));
    assert!(
        reachable
            .first_stops
            .iter()
            .any(|s| s.definition == "app@1/main/Broken")
    );
}

#[test]
fn reachable_census_retains_a_named_function_without_a_native_body() {
    let dir = tempfile::tempdir().unwrap();
    let mut req = request("fn answer() -> u8 { external() }\n", dir.path());
    let library = dir.path().join("core.hirsel");
    std::fs::write(&library, "pub fn external() -> u8\n").unwrap();
    add_core_signature(&mut req, library, "core");
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(req, &mut Meter::new(false))
        .unwrap();
    let reachable = product
        .reachable(
            &DefPath::from_full("app@1/main/answer").unwrap(),
            Limit::fixed(64),
        )
        .unwrap();
    assert!(!reachable.accepted());
    assert!(
        reachable
            .first_stops
            .iter()
            .any(|s| s.definition == "core@1/core/external"
                && s.construct.contains("only a declaration is available"))
    );
    let error = reachable.require().unwrap_err().to_string();
    assert!(error.contains("core@1/core:1:"), "{error}");
    assert!(error.contains("only a declaration is available"), "{error}");
}

#[test]
fn body_edit_reuses_reached_sites_and_binds_them_to_current_lines() {
    let dir = tempfile::tempdir().unwrap();
    let mut options = crate::test_fixtures::native_options(
        hirsel_compiler_id::IDENTITY,
        crate::native::Backend::Cranelift,
        dir.path(),
    );
    options.standalone = true;
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let base = "fn leaf() -> u8 { 6u8 }\nfn add() -> u8 { leaf() + 1u8 }\npub fn main() -> Result[(), Exit] { Error(Exit(status: add())) }\n";
    let edited = base.replace("6u8", "\n  18u8\n");
    for (source, expected) in [(base, 7), (edited.as_str(), 19)] {
        let request = crate::test_fixtures::source_request(
            hirsel_driver_fixtures::native_source_inputs(source, dir.path()),
            dir.path(),
        );
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(request, &mut Meter::new(false))
            .unwrap();
        let mut reached = product.reachable_objects(&entry, &options).unwrap();
        let fresh = product.reachable(&entry, Limit::fixed(256)).unwrap();
        assert_eq!(
            crate::test_inputs::retained_test_closure(&product, &reached).unwrap(),
            crate::test_inputs::retained_test_closure(&product, &fresh).unwrap()
        );
        meter::trace::begin();
        let built = product
            .build_objects(&entry, &mut reached, &options)
            .unwrap();
        let reused = meter::trace::work("reach site records reused");
        if source == base {
            assert_eq!(reused, 0);
        } else {
            assert_eq!(names(&product), ["leaf"]);
            assert_eq!(built.compiled, 1);
            assert_eq!(built.reach.instance_path, 1);
            assert!(reused >= 2);
            assert_eq!(reused, built.reach.expanded);
        }
        let status = std::process::Command::new(&built.executable)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(expected));
    }
}

#[test]
fn module_reuses_objects_and_keeps_local_callables_in_one_walk() {
    let dir = tempfile::tempdir().unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let mut options = crate::native::NativeOptions::module(
        hirsel_compiler_id::IDENTITY,
        crate::host::HOST_TARGET.triple().into(),
        dir.path().join("cas"),
    );
    options.output = dir.path().join("program.mod");
    let source = r#"
fn increment(take n: u64) -> u64 { n + 1u64 }
fn run(n: u64) -> u64 {
    let call = code.bind(increment)
    call(n)
}
pub fn main() -> Result[(), Exit] {
    if run(41u64) == 42u64 { Ok(()) } else { Error(Exit(status: 1u8)) }
}
"#;
    let mut previous = None;
    for input in [source.to_owned(), source.replace("41u64", "40u64")] {
        let mut req = request(&input, dir.path());
        req.entry = Some(entry.clone());
        req.inputs.packages[0]
            .dependencies
            .push(PackageId::v1("core"));
        req.inputs
            .packages
            .push(PackageProduct::bundled_manifest(Path::new("core/core")));
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(req, &mut Meter::new(false))
            .unwrap();
        assert!(product.accepted(), "{:?}", product.diagnostics);
        meter::trace::begin();
        let mut reached = product.reachable_objects(&entry, &options).unwrap();
        let instances = reached.require().unwrap().len();
        let built = product
            .build_objects(&entry, &mut reached, &options)
            .unwrap();
        let steps = meter::trace::work("instance walk steps");
        assert_eq!(steps, instances as u64);
        let bytes = std::fs::read(&options.output).unwrap();
        let module = hirsel_mod::Module::parse(&bytes).unwrap();
        let callable = module
            .entry_records()
            .find(|row| row.role == hirsel_mod::EntryRole::LocalCallable)
            .expect("the program binds increment");
        if let Some((identity, address)) = previous {
            assert_ne!(built.address, address);
            assert_eq!(built.compiled, 1);
            assert_eq!(callable.identity, identity);
        }
        previous = Some((callable.identity, built.address));
    }
}
