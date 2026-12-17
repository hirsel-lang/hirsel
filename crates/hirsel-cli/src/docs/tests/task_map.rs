use super::*;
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

    let map = include_str!("../../../../../docs/index.md");
    let shown = execute_show(&sidecar, &overlay, "guide/index").unwrap();
    assert_eq!(shown.text, map);
    let mut ids = 0;
    for id in map.split('`').skip(1).step_by(2) {
        if id.starts_with("guide/") || id.starts_with("spec/") {
            ids += 1;
            if let Err(error) = execute_show(&sidecar, &overlay, id) {
                panic!("the task map names `{id}`, which does not open: {error}");
            }
        }
    }
    assert!(ids > 0, "the task map names no document IDs");

    for query in ["getting started", "durable workflows", "hot reload"] {
        let hits = execute_search(&sidecar, &overlay, query, None, 10).unwrap();
        assert_eq!(
            hits.hits.first().map(|hit| hit.id.as_str()),
            Some("guide/index"),
            "`hirsel docs search \"{query}\"`"
        );
    }
}
