use crate::support::{native_defaults, native_options, source_request, workspace};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::{CheckRequest, Driver, Meter, native::Backend, package};
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::{ModuleSource, PackageManifest};
use hirsel_driver_fixtures::{assert_not_started, run_clean};
use hirsel_pkg::grant::kind as grant_kind;
use std::path::Path;
use std::process::Command;

#[test]
fn websocket_world_reply() {
    let dir = tempfile::tempdir().unwrap();
    let libraries = workspace().join("core");
    let entry = DefPath::from_full("std@1/tests/websocket_upgrade/websocket_world_reply").unwrap();
    let mut request = CheckRequest::libraries(&libraries, &dir.path().join("store")).unwrap();
    let std = request
        .inputs
        .packages
        .iter_mut()
        .find(|p| p.package == package("std"))
        .unwrap();
    std.sources.push(ModuleSource {
        package_path: None,
        file: libraries.join("std/tests/websocket_upgrade.hirsel"),
        modules: vec!["tests".into(), "websocket_upgrade".into()],
        signatures: false,
        foreign: None,
        captured: None,
    });
    request.entry = Some(entry.clone());
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    let mut options = native_defaults(dir.path());
    options.root_limit = 16 << 20;
    options.grant_mask = ["Net", "Clock", "Tasks"]
        .into_iter()
        .fold(0, |mask, kind| mask | 1 << grant_kind(kind).unwrap());
    options.net_rules = [
        "Connect 127.0.0.1/32 1-65535",
        "Listen 127.0.0.1/32 0-65535",
    ]
    .map(|rule| hirsel_core_net::GrantRule::parse(rule).unwrap())
    .to_vec();
    let built = product.build(&entry, &options).unwrap();
    run_clean(&built.executable, 0);
}

fn wire_net_source(backend: Backend) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let mut request = source_request(
        r#"
fn one_rule(take r: Rule) -> List[Rule] {
    let mut rules: List[Rule] = list.new()
    list.push(mut rules, take r)
    take rules
}
pub fn main(n: Net) -> Result[(), Exit] waits {
    match host.connect(n, Addr(ip: V4(8, 8, 8, 8), port: 80), Never) { Error(Denied) => {}, _ => return Error(Exit(status: 1)) }
    let (listener0, local) = match host.listen(n, Addr(ip: V4(127, 0, 0, 1), port: 0), 16) {
        Ok(take opened) => take opened,
        Error(Denied) => return Error(Exit(status: 3)),
        Error(_) => return Error(Exit(status: 2))
    }
    let mut listener = listener0
    let client = result.unwrap(host.connect(n, local, Never))
    let (server, peer) = result.unwrap(host.accept(mut listener, Never))
    if local.port == 0 || peer.port == 0 { return Error(Exit(status: 6)) }
    match peer.ip { V4(127, 0, 0, 1) => {}, _ => return Error(Exit(status: 7)) }
    match host.listen(n, Addr(ip: V4(0, 0, 0, 0), port: 0), 16) { Error(Denied) => {}, _ => return Error(Exit(status: 4)) }
    let child = result.unwrap(net.narrow(n, one_rule(Rule(dir: Connect, prefix: V4(127, 0, 0, 1), bits: 32, ports: (80u16, 80u16), reach: Any))))
    match host.connect(child, Addr(ip: V4(127, 0, 0, 1), port: 81), Never) { Error(Denied) => {}, _ => return Error(Exit(status: 5)) }
    // NET-18: 126.0.0.0/7 holds public addresses, so the public child keeps it,
    // and a loopback connect it covers is refused and counted once.
    let public = result.unwrap(net.narrow(n, one_rule(Rule(dir: Connect, prefix: V4(0, 0, 0, 0), bits: 0, ports: (1u16, 65535u16), reach: Public))))
    match host.connect(public, local, Never) { Error(Denied) => {}, _ => return Error(Exit(status: 8)) }
    if net.denials(n).not_public != 1 { return Error(Exit(status: 9)) }
    match net.class(V4(127, 0, 0, 1)) { Loopback => {}, _ => return Error(Exit(status: 10)) }
    match net.narrow(n, one_rule(Rule(dir: Listen, prefix: V4(0, 0, 0, 0), bits: 0, ports: (1u16, 65535u16), reach: Public))) { Error(_) => {}, _ => return Error(Exit(status: 11)) }
    Ok(())
}
"#,
        dir.path(),
    );
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{}",
        serde_json::to_string(&product.machine_diagnostics().unwrap()).unwrap()
    );
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let mut options = native_options(backend, dir.path());
    options.grant_mask = 1 << 1;
    let bare = product.build(&entry, &options).unwrap();
    assert_not_started(
        &Command::new(bare.executable).output().unwrap(),
        &format!(
            "not started: Net requires --grant {}\n",
            hirsel_core_net::RULE_SYNTAX
        ),
    );
    options.net_rules = ["Connect 126.0.0.0/7 1-65535", "Listen 127.0.0.0/8 0-65535"]
        .map(|r| hirsel_core_net::GrantRule::parse(r).unwrap())
        .to_vec();
    let granted = product.build(&entry, &options).unwrap();
    assert!(
        granted.linked,
        "the executable key includes explicit Net rules"
    );
    run_clean(&granted.executable, 0);
    options.net_rules =
        vec![hirsel_core_net::GrantRule::parse("Connect 127.0.0.0/8 1-65535").unwrap()];
    let changed = product.build(&entry, &options).unwrap();
    assert!(changed.linked);
    run_clean(&changed.executable, 3);
}
#[test]
fn wire_net_source_cranelift() {
    wire_net_source(Backend::Cranelift);
}
#[test]
fn wire_net_source_llvm() {
    wire_net_source(Backend::Llvm);
}
