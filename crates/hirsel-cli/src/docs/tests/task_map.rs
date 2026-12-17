use super::*;

const MAP: &str = include_str!("../../../../../docs/index.md");

#[test]
fn network_examples_use_valid_scoped_grants() {
    for guide in [MAP, include_str!("../../scaffold/AGENTS.md")] {
        let mut found = false;
        for span in guide.split('`').skip(1).step_by(2) {
            let Some((_, value)) = span.split_once("--grant ") else {
                continue;
            };
            let rule = value.trim_matches('\'');
            if rule.starts_with("Net") {
                let mut grants = hirsel_pkg::package_dir::Grants::default();
                grants.grant(rule).unwrap_or_else(|e| panic!("{span}: {e}"));
                assert!(!grants.net_rules.is_empty(), "{span}");
                found = true;
            }
        }
        assert!(found, "missing network grant example");
    }
}

/// The task map (`guide/index`) is where `hirsel help`, the primer and the scaffold send a
/// newcomer. A renamed guide or heading would leave it pointing at nothing, and these
/// everyday phrases matched no document before the map named them.
#[test]
fn task_map_ids_open_and_everyday_task_phrases_find_it() {
    use super::super::cli::{execute_search, execute_show};
    use super::super::overlay::DependencyOverlay;

    let scratch = tempfile::tempdir().unwrap();
    let (root_pair, _) = write_keypair(scratch.path(), "root.der", [21u8; 32]);
    let (signer_pair, signer_der) = write_keypair(scratch.path(), "signer.der", [22u8; 32]);
    let (root_pub, keys_json, trust) =
        write_trust_files(scratch.path(), &root_pair, &signer_pair, "*");
    let source_root = scratch.path().join("src-root");
    fs::create_dir_all(&source_root).unwrap();
    for entry in ["docs", "core", "README.md"] {
        let target = fs::canonicalize(repo_root().join(entry)).unwrap();
        std::os::unix::fs::symlink(target, source_root.join(entry)).unwrap();
    }
    let prefix = make_fake_prefix(scratch.path(), b"fake-hirsel-binary-task-map");
    let tag = Tag::try_from("v0.4.6-pre".to_owned()).unwrap();
    produce(
        hirsel_compiler_id::IDENTITY,
        &ProduceOptions {
            prefix: prefix.clone(),
            source_root,
            tag: tag.clone(),
            commit: "c".repeat(40),
            sign_key: Some(signer_der),
            trust_root: Some(root_pub),
            trust_keys: Some(keys_json),
        },
    )
    .unwrap();
    let sidecar = VerifiedSidecar::open_verified(
        &prefix.join("share/hirsel/docs"),
        &tag,
        sha256_file(&prefix.join("hirsel")).unwrap(),
        &trust,
    )
    .unwrap();
    let overlay = DependencyOverlay::default();

    let map = MAP;
    let shown = execute_show(&sidecar, &overlay, "guide/index").unwrap();
    assert_eq!(shown.text, map);
    let mut ids = std::collections::BTreeSet::new();
    for span in map.split('`').skip(1).step_by(2) {
        let id = span.strip_prefix("hirsel docs show ").unwrap_or(span);
        if id.starts_with("guide/") || id.starts_with("spec/") {
            ids.insert(id.split('#').next().unwrap());
            if let Err(error) = execute_show(&sidecar, &overlay, id) {
                panic!("the task map names `{id}`, which does not open: {error}");
            }
        }
    }
    for required in [
        "guide/places",
        "guide/place-store",
        "guide/runner-spec",
        "spec/cli",
        "spec/capabilities",
        "spec/profiling",
    ] {
        assert!(ids.contains(required), "missing {required} in the task map");
    }

    for query in ["getting started", "durable workflows", "hot reload"] {
        let hits = execute_search(&sidecar, &overlay, query, None, 10).unwrap();
        assert_eq!(
            hits.hits.first().map(|hit| hit.id.as_str()),
            Some("guide/index"),
            "`hirsel docs search \"{query}\"`"
        );
    }
}
