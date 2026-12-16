use super::*;
use hirsel_config_schema::user_v1::{ClientHost, Config, DataSettings};
use hirsel_core_driver::installation::Environment;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[test]
fn environment_worker_configure_source_appends_schema_settings_for_source_commands() {
    let config = Config {
        host: Some(ClientHost {
            prof: None,
            data: Some(DataSettings {
                schema_nodes: Some(256),
                schema_depth: Some(12),
            }),
            registry: None,
        }),
        routes: Vec::new(),
        cache: None,
        store_capacity_bytes: None,
        image_capacity_bytes: None,
        foreign: None,
        git_auth: Vec::new(),
    };
    let check_cmd = hirsel_cli_args::COMMANDS
        .iter()
        .find(|spec| spec.name == "check")
        .unwrap();
    let mut req = Request {
        command: check_cmd,
        positional: None,
        options: Vec::new(),
        arguments: Vec::new(),
        typed: Vec::new(),
    };
    configure_source(&mut req, "check", &config);
    assert_eq!(
        req.options,
        vec![
            Opt::Setting("host.data.schema_nodes=256".into()),
            Opt::Setting("host.data.schema_depth=12".into()),
        ]
    );
    req.options.clear();
    configure_source(&mut req, "test", &config);
    assert!(req.options.is_empty());
}

#[test]
fn environment_worker_libraries_and_package_store_path() {
    let explicit = Path::new("/tmp/custom-libs");
    assert_eq!(libraries(Some(explicit), false), Some(explicit));
    assert_eq!(libraries(None, false), None);
    let err: Result<hirsel_pkg_registry::package_sources::PackageSources, &'static str> =
        Err("offline");
    assert!(package_store_path("build", Some(&err)).is_none());
    assert_eq!(package_store_path("env", Some(&err)), Some(Err("offline")));
}

#[test]
fn environment_worker_formats_environment_report() {
    let report = Environment {
        version: "0.6.0",
        docs: "https://docs.example",
        executable: PathBuf::from("/usr/bin/hirsel"),
        installed_root: None,
        store: PathBuf::from("/tmp/store"),
        test_cache: PathBuf::from("/tmp/test-cache"),
        core_product: PathBuf::from("/tmp/core-product"),
        packages: PathBuf::from("/tmp/packages"),
        guest_archives: PathBuf::from("/tmp/guest-archives"),
        package_cache: PathBuf::from("/tmp/package-cache"),
        products: BTreeMap::new(),
        target: "x86_64-unknown-linux-gnu".into(),
        runtime: None,
        recording_runtime: Some(PathBuf::from("/opt/rec.a")),
        prof_runtime: None,
        prof_recording_runtime: None,
        observed_runtime: None,
        observed_recording_runtime: None,
        exec_helper: None,
    };
    let text = format_environment(&report);
    assert!(text.contains("installed root: none\n"));
    assert!(text.contains("runtime: none; select --runtime\n"));
    assert!(text.contains("recording runtime: /opt/rec.a\n"));
    assert!(text.contains("charge observation recording runtime: none\n"));
}
