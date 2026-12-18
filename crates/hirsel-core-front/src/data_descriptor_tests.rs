use super::*;
use crate::tests::inputs_with_std;
use hirsel_core_ids::PackageId;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const ORDERS: &str = include_str!("../../hirsel-config-schema/fixtures/orders_v1.hirsel");

fn load_schema_sources() -> BTreeMap<String, Vec<(String, String)>> {
    let path = match std::env::var_os("HIRSEL_SCHEMA_SOURCES").map(PathBuf::from) {
        Some(path) if path.is_absolute() => path,
        Some(path) => Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path),
        None => Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.buck2/hirsel-config-export/schema-sources.json"),
    };
    let raw = std::fs::read(&path)
        .unwrap_or_else(|e| panic!("failed to read schema sources {}: {e}", path.display()));
    serde_json::from_slice(&raw)
        .unwrap_or_else(|e| panic!("invalid schema sources {}: {e}", path.display()))
}

#[test]
fn compiler_and_bootstrap_descriptors_agree() {
    let schema_sources = load_schema_sources();
    assert_eq!(
        schema_sources.len(),
        hirsel_config_schema::rules::MODULES.len()
    );
    for &(module, _, with_grants) in hirsel_config_schema::rules::MODULES {
        let expected_names: Vec<String> = hirsel_config_schema::rules::parts(module, with_grants)
            .into_iter()
            .map(|part| {
                Path::new(&part)
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        let actual_names: Vec<String> = schema_sources
            .get(module)
            .unwrap_or_else(|| panic!("missing schema sources for {module}"))
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        assert_eq!(actual_names, expected_names, "{module} logical filenames");
    }
    let std_lock_schema = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/std/lock-schema.hirsel"),
    )
    .expect("read core/std/lock-schema.hirsel");
    let pkg_lock_schema = schema_sources["pkg_v1"]
        .iter()
        .find(|(name, _)| name == "lock-schema.hirsel")
        .map(|(_, text)| text.as_str())
        .expect("pkg_v1 lock-schema.hirsel");
    assert_eq!(pkg_lock_schema, std_lock_schema, "pkg_v1 lock-schema text");
    let orders = Descriptor::lower("orders_v1", ORDERS, "Site").unwrap();
    let mut roots = BTreeMap::<_, Vec<_>>::new();
    for descriptor in hirsel_config_schema::catalog().into_iter().chain([&orders]) {
        roots
            .entry(descriptor.module())
            .or_default()
            .push(descriptor);
    }
    for (module, embedded) in roots {
        let source = match schema_sources.get(module) {
            Some(files) => files
                .iter()
                .filter(|(name, _)| !(module == "pkg_v1" && name == "lock-schema.hirsel"))
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            None if module == "orders_v1" => ORDERS.to_owned(),
            None => panic!("no schema sources for {module}"),
        };
        let (index, modules) = inputs_with_std(&source, module);
        assert!(
            index.diagnostics.is_empty(),
            "{module}: {:?}",
            index.diagnostics
        );
        let program = Program::declare(&index, &modules);
        let app = modules.last().unwrap().id;
        let issues: Vec<_> = program
            .refusals
            .iter()
            .filter(|r| r.primary.module == app)
            .collect();
        assert!(issues.is_empty(), "{module}: {issues:?}");
        for embedded in embedded {
            let root = embedded.root();
            let path = if (module, root) == ("pkg_v1", "Lock") {
                DefPath::from(hirsel_core_ids::ItemPath {
                    package: PackageId {
                        name: "std".into(),
                        version: "1".into(),
                    },
                    modules: vec!["lock".into()],
                    name: root.into(),
                })
            } else {
                DefPath::from(hirsel_core_ids::ItemPath {
                    package: PackageId {
                        name: "app".into(),
                        version: "1".into(),
                    },
                    modules: vec![module.into()],
                    name: root.into(),
                })
            };
            let compiler = program.data_descriptor(&path, module).unwrap();
            let compiler = if (module, root) == ("user_v1", "Config") {
                compiler.with_empty_list_default("git_auth").unwrap()
            } else {
                compiler
            };
            assert_eq!(compiler.bytes(), embedded.bytes(), "{module}.{root}");
            assert_eq!(compiler.digest(), embedded.digest());
            if module == "orders_v1" {
                let doc = hirsel_data::decode(
                    include_bytes!("../../hirsel-config-schema/fixtures/site.hcfg"),
                    &[&compiler],
                    Default::default(),
                )
                .unwrap();
                assert_eq!(doc.value["retries"], "3");
            }
        }
    }
}
