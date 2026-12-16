use super::*;
const MEMBER: &[u8] = include_bytes!("../fixtures/app/hirsel.hcfg");
const WORKSPACE: &[u8] = include_bytes!("../fixtures/hirsel.hcfg");
const CONFIG: &[u8] = include_bytes!("../fixtures/config.hcfg");

#[test]
fn proposal_roots_and_app_edits() {
    hirsel_core_eval::validate::install();
    use hirsel_data::{Descriptor, PathPart, decode};
    let limits = Limits::default();
    let pkg = pkg_v1::Package::read(MEMBER, limits).unwrap();
    assert_eq!(pkg.sources, [("main.hirsel".into(), "main".into())]);
    assert!(
        matches!(&pkg.dependencies[0].1,pkg_v1::Dependency::Path{path,..} if path=="../ffi_laws")
    );
    assert_eq!(
        pkg_v1::Workspace::read(WORKSPACE, limits).unwrap().members,
        ["app", "ffi_laws"]
    );
    let private = user_v1::Config::read(CONFIG, limits).unwrap();
    assert!(private.routes.is_empty());
    let retired = br#"user_v1.Config(contexts: [("lab", Host(state: "/srv/host", catalog_id: "00000000000000000000000000000001", principal: Uid(1001)))], default_context: Some("lab"), routes: [])"#;
    assert!(user_v1::Config::read(retired, limits).is_err());
    let s = Descriptor::lower(
        "orders_v1",
        include_str!("../fixtures/orders_v1.hirsel"),
        "Site",
    )
    .unwrap();
    let source = include_str!("../fixtures/site.hcfg")
        .replace("    timeout:", "    // author comment\n    timeout:");
    let doc = decode(source.as_bytes(), &[&s], limits).unwrap();
    assert_eq!(doc.value["retries"], "3");
    let labels = PathPart::Field("labels".into());
    let sample = [labels.clone(), PathPart::Key("role".into())];
    assert!(
        doc.replace(&sample, "\"writer\"", limits)
            .unwrap()
            .is_none()
    );
    let edited = doc.replace(&sample, "\"reader\"", limits).unwrap().unwrap();
    let mut result = source.clone();
    result.replace_range(
        edited.span.start as usize..edited.span.end as usize,
        &edited.replacement,
    );
    assert_eq!(result, source.replace("\"writer\"", "\"reader\""));
    let insert = doc
        .insert(&[labels], PathPart::Key("rack".into()), "\"blue\"", limits)
        .unwrap()
        .unwrap();
    let at = source.find("(\"region\"").unwrap();
    assert_eq!(
        (insert.span.start as usize, insert.span.end as usize),
        (at, at)
    );
    assert_eq!(insert.replacement, "(\"rack\", \"blue\"), ");
}

#[test]
fn launch_settings_law() {
    hirsel_core_eval::validate::install();
    use crate::launch::{self, RootLimit};
    let read = |fields| {
        let text = format!(
            "pkg_v1.Package(name:\"local/law\", version:\"1.0.0\", min_hirsel: \"0.4.4\", charge:ChargeV1, sources:[], dependencies:[], {fields})"
        );
        pkg_v1::Package::read(text.as_bytes(), Limits::default())
    };
    assert!(read("program:Some(Program(limit:Some(67108864)))").is_err());
    assert!(read("program:Some(Program(limit:Some(67108864))), build:Some(Build(root_limit:Some(33554432)) )").is_err());
    for removed in [
        "tests:Some(Tests(sources:[], grants:[], runs:[], limit:67108864))",
        "tests:Some(Tests(sources:[], grants:[], runs:[], limit:67108864, root_limit:Some(67108864)))",
        "tests:Some(Tests(sources:[], grants:[], runs:[(\"local/law@1/main/law\", TestRun(limit:Some(33554432)))]))",
        "tests:Some(Tests(sources:[], grants:[], runs:[(\"local/law@1/main/law\", TestRun(limit:Some(33554432), root_limit:Some(33554432)))]))",
    ] {
        assert!(read(removed).is_err(), "{removed}");
    }
    for (field, bytes) in [
        ("", 1 << 30),
        ("root_bytes: 8192", 8192),
        ("root_bytes: 288", 288),
        ("root_bytes: 287", 287),
    ] {
        let product = format!(
            r#"product_v1.Product(build: Build(store_tool: StoreTool({field})), hosts: [], runtime_targets: [], runtime_slots: [], sockets: Sockets(launcher: "", operator: ""), helpers: [], host_inventory: Inventory(version: 1, additions: []))"#
        );
        let root = product_v1::Product::read(product.as_bytes(), Limits::default())
            .unwrap()
            .build
            .store_tool
            .root_bytes;
        assert_eq!(root, bytes);
        assert_eq!(launch::BUILD_ROOT.check(root).is_ok(), bytes >= 288);
    }
    for old in ["host_v1.Group", "host_v1.Admission"] {
        assert!(schema(old).is_none());
        let doc = format!("{old}()");
        assert!(hirsel_data::decode(doc.as_bytes(), &catalog(), Limits::default()).is_err());
    }
    for key in ["record_bytes", "blob_bytes", "work_bytes"] {
        for replacement in [
            "",
            ", settings: Some(RemoteSettings(record_bytes: Some(1), blob_bytes: Some(1), work_bytes: Some(1)))",
        ] {
            let doc = format!(
                r#"user_v1.Config(routes: [], cache: Some(Remote(url: "https://cache", trusted: [], trusted_checkers: [], trusted_testers: [], verdict_epochs: [], {key}: 1{replacement})))"#
            );
            let error = user_v1::Config::read(doc.as_bytes(), Limits::default()).unwrap_err();
            assert_eq!(error.outcome, hirsel_data::Outcome::Invalid);
            assert_eq!(error.issues[0].message, "unknown field");
            let span = error.issues[0].primary.span;
            assert_eq!(&doc[span.start as usize..span.end as usize], key);
        }
    }
    let input = read("build:Some(Build(root_limit:Some(33554432), workers:Some(4)))").unwrap();
    let build = input.build.unwrap();
    assert_eq!(
        launch::BUILD_ROOT.check(build.root_limit.unwrap()),
        Ok(33554432)
    );
    assert_eq!(
        launch::BUILD_WORKERS.check(u64::from(build.workers.unwrap())),
        Ok(4)
    );
    assert_eq!(launch::BUILD_WORKERS.check(1), Ok(1));
    assert_eq!(launch::BUILD_WORKERS.check(1024), Ok(1024));
    assert!(launch::BUILD_WORKERS.check(0).is_err());
    assert!(launch::BUILD_WORKERS.check(1025).is_err());
    assert_eq!(
        launch::root_limit(None, RootLimit::Development),
        Ok(67108864)
    );
    assert!(launch::root_limit(None, RootLimit::Release).is_err());
    for setting in launch::NUMERIC {
        let allows_zero = matches!(
            setting.key,
            "evolve.pause_rows"
                | "host.compiler.retired_code_bytes"
                | "host.compiler.resident.budget"
                | "host.compiler.resident.pressure"
                | "host.compiler.resident.remembered_links"
                | "host.dev.desk.timeline_bytes"
                | "host.places.pack_processes"
                | "host.places.workspace.reserve"
                | "host.registry.min_age_s"
                | "host.registry.witness_fresh_s"
        );
        assert_eq!(setting.check(0).is_ok(), allows_zero, "{}", setting.key);
    }
    const FLOOR: u64 = 16_515_072;
    assert_eq!(hirsel_core_layout::stack::RESERVATION_FLOOR, FLOOR);
    for page in [4096, 16384] {
        assert_eq!(launch::stack_reserve(Some(FLOOR), page), Ok(FLOOR));
        assert!(launch::stack_reserve(Some(FLOOR - page), page).is_err());
        assert_eq!(
            launch::stack_reserve(Some(FLOOR + 3 * 4096), page).is_ok(),
            page == 4096
        );
    }
    assert_eq!(launch::stack_reserve(None, 16384), Ok(16 << 20));
    assert!(launch::PLACE_TIMEOUT.check(u64::MAX).is_err());
    use launch::{BUILD_ROOT, MANIFEST_BYTES, PLACE_BYTES, SOURCE_BYTES, check_bounds};
    assert!(check_bounds(&[(PLACE_BYTES, 33_554_433), (BUILD_ROOT, 33_554_432)]).is_err());
    assert!(check_bounds(&[(PLACE_BYTES, 33_554_432), (BUILD_ROOT, 33_554_432)]).is_ok());
    let frame = launch::LAUNCHER_FRAME;
    assert!(check_bounds(&[(SOURCE_BYTES, frame / 2 + 1), (MANIFEST_BYTES, frame / 2)]).is_err());
    assert!(check_bounds(&[(SOURCE_BYTES, frame / 2), (MANIFEST_BYTES, frame / 2)]).is_ok());
    assert_eq!(
        launch::reference(),
        include_str!("../../../docs/launch-settings.md")
    );
}

#[test]
fn launch_defaults_satisfy_their_bounds() {
    let listed = |key: &str| launch::NUMERIC.iter().any(|n| n.key == key);
    let mut defaults = Vec::new();
    for setting in launch::NUMERIC {
        if let Some(value) = setting.default {
            assert_eq!(setting.check(value), Ok(value), "{}", setting.key);
            defaults.push((*setting, value));
        }
    }
    for bound in launch::BOUNDS {
        for part in bound.parts {
            assert!(listed(part.key), "{}", part.key);
        }
        if let launch::Limit::Key(limit) = bound.limit {
            assert!(listed(limit.key), "{}", limit.key);
        }
    }
    assert_eq!(launch::check_bounds(&defaults), Ok(()));
}

#[test]
fn compute_wire_bytes_defaults_and_bounds() {
    hirsel_core_eval::validate::install();
    let limits = Limits::default();
    let omitted = pkg_v1::Compute::omitted();
    assert_eq!(omitted.wire_bytes, COMPUTE_WIRE_BYTES_DEFAULT);
    assert_eq!(omitted.wire_bytes, 1_048_576);

    let read = |compute: &str| {
        let doc = format!(
            r#"pkg_v1.Package(name: "local/wire", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [], dependencies: []{compute})"#
        );
        pkg_v1::Package::read(doc.as_bytes(), limits)
    };

    assert!(read("").unwrap().compute.is_none());
    let partial = read(", compute: Some(Compute(memory_pages: 256))")
        .unwrap()
        .compute
        .unwrap();
    assert_eq!(partial.memory_pages, 256);
    assert_eq!(partial.wire_bytes, 1_048_576);

    for valid in [1u32, 4_194_304, COMPUTE_WIRE_BYTES_MAX] {
        let parsed = read(&format!(
            ", compute: Some(Compute(memory_pages: 256, wire_bytes: {valid}))"
        ))
        .unwrap()
        .compute
        .unwrap();
        assert_eq!(parsed.wire_bytes, valid);
    }

    for invalid in [0u64, u64::from(COMPUTE_WIRE_BYTES_MAX) + 1] {
        let report = read(&format!(
            ", compute: Some(Compute(memory_pages: 256, wire_bytes: {invalid}))"
        ))
        .unwrap_err();
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.message.contains("compute.wire_bytes")),
            "expected compute.wire_bytes refusal for {invalid}, got {report:?}"
        );
    }

    for overflow in ["4294967296", "-1"] {
        assert!(
            read(&format!(", compute: Some(Compute(wire_bytes: {overflow}))")).is_err(),
            "expected parse refusal for wire_bytes {overflow}"
        );
    }
}

#[test]
fn host_cores_defaults_and_pure_park() {
    for (fields, expected) in [("", (0, 50)), ("dedicated: 3, spin_us: 0", (3, 0))] {
        let text = format!("host_v1.Host(cores: Some(CoresSettings({fields})))");
        let settings = host_v1::Host::read(text.as_bytes(), Limits::default())
            .unwrap()
            .cores
            .unwrap();
        assert_eq!((settings.dedicated, settings.spin_us), expected);
    }
}

/// Retired desired rows still identify the package even though a mutable
/// source directory alone can no longer identify reviewed assets.
#[test]
fn saved_desired_rows_with_retired_deploy_still_decode() {
    hirsel_core_eval::validate::install();
    use serde_json::json;
    let checked =
        hirsel_data::decode(MEMBER, &[pkg_v1::Package::schema()], Limits::default()).unwrap();
    let mut package = checked.value.clone();
    let asset = json!({"case": "LocalAssets", "fields": {"from": ".work/web", "to": "web"}});
    package["deploy"] = json!({"case": "Some", "fields": [{
        "places": [],
        "assets": {"case": "Some", "fields": [[asset.clone()]]},
    }]});
    let rows = json!({"orders/app": {"package": package}});
    let canonical = serde_json::to_vec(&("hirsel.deploy.desired.v1", rows)).unwrap();
    let recovered = deployment::member_package(&canonical, "app").unwrap();
    assert_eq!(recovered.name, "local/app");
    assert!(
        matches!(&recovered.dependencies[0].1, pkg_v1::Dependency::Path { path, .. } if path == "../ffi_laws")
    );
}

#[test]
fn saved_local_assets_require_reviewed_files() {
    use serde_json::json;
    let mut asset = json!({"case": "LocalAssets", "fields": {"from": ".work/web", "to": "web"}});
    assert!(pkg_v1::SavedAssets::from_value(&json!({"assets": [asset.clone()]})).is_none());
    asset["fields"]["files"] = json!([{"path":"index", "len":"3", "digest":"ab".repeat(32)}]);
    let saved = pkg_v1::SavedAssets::from_value(&json!({"assets": [asset]})).unwrap();
    assert!(matches!(
        saved.assets.as_slice(),
        [pkg_v1::Asset::LocalAssets { from, to, files }] if from == ".work/web" && to == "web"
            && matches!(files.as_slice(), [f] if f.path == "index" && f.len == 3 && f.digest == "ab".repeat(32))
    ));
}

#[test]
fn a_driver_program_reads_its_entry_and_host_exports_under_the_package_rules() {
    hirsel_core_eval::validate::install();
    let read = |entry: &str| {
        let text = format!(
            r#"pkg_v1.Package(name:"local/proc", version:"1.0.0", min_hirsel:"0.4.4", charge:ChargeV1, sources:[], dependencies:[("client", Open)], program:Some(Program({entry}exports:Some([("serve", Export(role:Host, function:"serve")), ("process", Export(role:Public, module:Some("api"), function:"process"))]))))"#
        );
        pkg_v1::Package::read(text.as_bytes(), Limits::default())
            .unwrap()
            .program
            .unwrap()
    };
    for (entry, expected) in [
        ("", None),
        ("entry:Some(Process), ", Some(pkg_v1::Entry::Process)),
        (
            "entry:Some(ExportsOnly), ",
            Some(pkg_v1::Entry::ExportsOnly),
        ),
        (
            r#"entry:Some(Hosted(key:"serve", produce:Some("client.configure"))), "#,
            Some(pkg_v1::Entry::Hosted {
                key: "serve".into(),
                produce: Some("client.configure".into()),
            }),
        ),
    ] {
        let program = read(entry);
        assert_eq!(program.entry, expected, "{entry}");
        let exports = program.exports.unwrap();
        assert!(
            matches!(&exports[..], [(serve, s), (process, p)]
                if serve == "serve" && s.role == pkg_v1::Role::Host
                && process == "process" && p.role == pkg_v1::Role::Public
                && p.module.as_deref() == Some("api")),
            "{entry}"
        );
    }
}
