//! Workspace dependency edges from the prepared or live Cargo metadata.

use serde_json::Value;
use std::process::Command;

pub(super) const TEST_FEATURE_EDGES: [(&str, &str, &str); 3] = [
    (
        "hirsel-core-check",
        "hirsel-driver-fixtures",
        "test-fixtures",
    ),
    ("hirsel-core-rt", "hirsel-rt-crash-model", "testing"),
    ("hirsel-core-rt", "hirsel-rt-sim", "sim-world"),
];

const FAULT_LAWS: &str = "cfg(hirsel_fault_laws)";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Production,
    Dev,
    Build,
}

#[derive(Clone, Debug)]
pub(super) struct EdgeRow {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) kind: Kind,
    pub(super) workspace: bool,
    pub(super) from_library: bool,
}

pub(super) fn metadata() -> Value {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let prepared = std::path::Path::new(root).join("tools/buck2/workspace-metadata.json");
    if prepared.is_file() {
        return serde_json::from_slice(&std::fs::read(prepared).unwrap())
            .expect("prepared Cargo metadata JSON");
    }
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let output = Command::new(cargo)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .current_dir(root)
        .output()
        .expect("run cargo metadata");
    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("cargo metadata JSON")
}

pub(super) fn edges(metadata: &Value) -> (Vec<String>, Vec<EdgeRow>) {
    let mut members = Vec::new();
    let mut edges = Vec::new();
    for package in metadata["packages"].as_array().expect("packages") {
        let from = package["name"].as_str().expect("package name").to_string();
        let from_library = package["targets"]
            .as_array()
            .expect("targets")
            .iter()
            .flat_map(|target| target["kind"].as_array().expect("target kinds"))
            .any(|kind| {
                matches!(
                    kind.as_str(),
                    Some("lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro")
                )
            });
        for dependency in package["dependencies"].as_array().expect("dependencies") {
            let to = dependency["name"].as_str().expect("dependency name");
            let kind = match dependency["kind"].as_str() {
                _ if dependency["target"] == FAULT_LAWS => Kind::Dev,
                None => Kind::Production,
                Some("dev") => Kind::Dev,
                Some("build") => Kind::Build,
                Some(other) => panic!("unknown dependency kind {other}"),
            };
            if let Some((_, _, feature)) = TEST_FEATURE_EDGES
                .iter()
                .find(|(owner, fixture, _)| (*owner, *fixture) == (from.as_str(), to))
                .filter(|_| kind == Kind::Production)
            {
                assert_eq!(dependency["optional"], true, "{from} -> {to}");
                let owners: Vec<_> = package["features"]
                    .as_object()
                    .expect("features")
                    .iter()
                    .filter(|(_, features)| {
                        features
                            .as_array()
                            .expect("feature list")
                            .iter()
                            .any(|f| f.as_str() == Some(&format!("dep:{to}")))
                    })
                    .map(|(name, _)| name.as_str())
                    .collect();
                assert_eq!(owners, [*feature], "{from} -> {to}");
            }
            edges.push(EdgeRow {
                from: from.clone(),
                to: to.into(),
                kind,
                workspace: dependency.get("path").is_some_and(|p| !p.is_null()),
                from_library,
            });
        }
        members.push(from);
    }
    (members, edges)
}
