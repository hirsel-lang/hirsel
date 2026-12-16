use super::{
    Client, capture, cli, driver, file_uri, folder, has_rule, manifest, point, rename_tests, write,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Stdio;

#[test]
fn detached_buffers_use_the_toolchain_without_a_disk_file() {
    let driver = driver();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let workspace = root.join("workspace");
    let path = root.join("scratch.hirsel");
    let cache = root.join("cache");
    fs::create_dir(&workspace).unwrap();
    let before = capture(&root);
    let body = "fn collect() -> u64 { let _ = std.string.starts_with(\"hirsel\", \"hir\"); let count = 1u64; count }";
    let bad = "fn broken() -> u64 { true }";
    let source = format!("{body}\n{bad}\n");
    let mut client = Client::start(&driver, &root, &cache);
    client.request(
        1,
        "initialize",
        json!({"workspaceFolders": [folder(&workspace)]}),
    );
    assert!(client.response(1)["result"].is_object());
    client.open(&path, &source);
    let position = point(body, body.rfind("count").unwrap(), 0, "utf-16");
    let mut query = json!({"textDocument": {"uri": file_uri(&path)}, "position": position});
    client.request(2, "textDocument/hover", query.clone());
    let hover = client.response(2);
    assert!(hover["result"].to_string().contains("u64"), "{hover}");
    client.request(3, "textDocument/completion", query.clone());
    let completion = client.response(3);
    assert!(
        completion["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["label"] == "count"),
        "{completion}"
    );
    let use_std = point(body, body.find("starts_with").unwrap(), 0, "utf-16");
    client.request(
        4,
        "textDocument/definition",
        json!({
            "textDocument": {"uri": file_uri(&path)}, "position": use_std
        }),
    );
    let definition = client.response(4);
    let target = definition["result"][0]["uri"].as_str().unwrap();
    let target = super::super::text::file_path(target).unwrap();
    assert!(
        fs::read_to_string(target)
            .unwrap()
            .contains("fn starts_with")
    );
    query["newName"] = json!("length");
    client.request(5, "textDocument/rename", query);
    let rename = client.response(5);
    let before_files = BTreeMap::from([(path.clone(), (Some(1), source.clone()))]);
    let (edited, after_files) =
        rename_tests::apply_workspace_edits(&rename["result"], &before_files, "utf-16");
    assert_eq!(edited, std::collections::BTreeSet::from([path.clone()]));
    assert_eq!(
        after_files[&path],
        format!(
            "fn collect() -> u64 {{ let _ = std.string.starts_with(\"hirsel\", \"hir\"); let length = 1u64; length }}\n{bad}\n"
        )
    );
    client.shutdown(6);

    let mut client = Client::start(&driver, &root, &cache);
    client.request(1, "initialize", json!({}));
    assert!(client.response(1)["result"].is_object());
    client.open(&path, &source);
    let diagnostics = client.diagnostics(&path, Some(1));
    assert!(has_rule(&diagnostics, "LANG-11"), "{diagnostics}");
    assert_eq!(diagnostics.as_array().unwrap().len(), 1, "{diagnostics}");
    client.shutdown(2);
    assert_eq!(capture(&root), before);
}

#[test]
fn unlocked_package_explains_how_to_restore_analysis_in_the_open_file() {
    let driver = driver();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let path = root.join("main.hirsel");
    let manifest_path = root.join("hirsel.hcfg");
    let source = "fn broken() -> u64 { true }\n";
    write(&manifest_path, &manifest("local/app", "main"));
    write(&path, source);
    let before = capture(&root);
    let mut client = Client::start(&driver, &root, &root.join("cache"));
    client.request(1, "initialize", json!({}));
    assert!(client.response(1)["result"].is_object());
    client.open(&path, source);
    let diagnostics = client.diagnostics(&path, Some(1));
    assert!(
        diagnostics.to_string().contains("hirsel lock"),
        "{diagnostics}"
    );
    client.shutdown(2);
    assert_eq!(capture(&root), before);
}

#[test]
fn watching_manifest_and_lock_republishes_open_buffer_diagnostics() {
    let driver = driver();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let workspace = root.join("workspace");
    let path = workspace.join("main.hirsel");
    let manifest_path = workspace.join("hirsel.hcfg");
    let lock = workspace.join("hirsel.lock");
    let initial = manifest("local/app", "main");
    let source = "fn broken() -> u64 { true }\n";
    write(&manifest_path, &initial);
    write(&path, source);
    cli(&driver, &root, &workspace, &["lock"], 0);
    let mut client = Client::start(&driver, &root, &root.join("cache"));
    client.request(
        1,
        "initialize",
        json!({"workspaceFolders": [folder(&workspace)]}),
    );
    assert!(client.response(1)["result"].is_object());
    client.open(&path, source);
    assert!(has_rule(&client.diagnostics(&path, Some(1)), "LANG-11"));

    write(
        &manifest_path,
        &initial.replace("local/app", "local/changed"),
    );
    client.watch(&manifest_path, 2);
    let diagnostics = client.diagnostics(&path, Some(1));
    assert!(
        diagnostics.to_string().contains("hirsel lock"),
        "{diagnostics}"
    );

    cli(&driver, &root, &workspace, &["lock"], 0);
    client.watch(&lock, 2);
    assert!(has_rule(&client.diagnostics(&path, Some(1)), "LANG-11"));

    let contents = fs::read_to_string(&lock).unwrap();
    fs::remove_file(&lock).unwrap();
    client.watch(&lock, 3);
    let diagnostics = client.diagnostics(&path, Some(1));
    assert!(
        diagnostics.to_string().contains("hirsel lock"),
        "{diagnostics}"
    );
    assert!(!lock.exists());

    write(&lock, &contents);
    client.watch(&lock, 1);
    assert!(has_rule(&client.diagnostics(&path, Some(1)), "LANG-11"));
    client.shutdown(2);
}

fn detached_edits(driver: &Path, root: &Path, cache: &Path, steps: &[(&str, &str)]) -> Vec<Value> {
    let path = root.join("scratch.hirsel");
    let call = "fn caller() -> u64 { pick(5u64) }";
    let (mut client, stderr) = Client::spawn(
        hirsel_test_platform::offline::offline_editor(driver)
            .current_dir(root)
            .env("XDG_CACHE_HOME", cache)
            .env("TMPDIR", root)
            .env("HIRSEL_LSP_STATS", "1")
            .stderr(Stdio::piped()),
    );
    let mut work = BufReader::new(stderr.unwrap()).lines();
    client.request(
        1,
        "initialize",
        json!({"workspaceFolders": [folder(&root.join("workspace"))]}),
    );
    assert!(client.response(1)["result"].is_object());
    let mut replies = Vec::new();
    for (version, (name, body)) in (1..).zip(steps) {
        let source = format!(
            "fn pick({name}: u64) -> u64 {{ {body} }}\n{call}\nfn untouched() -> u64 {{ 9u64 }}\n"
        );
        if version == 1 {
            client.open(&path, &source);
        } else {
            client.change(&path, version, json!([{"text": source}]));
        }
        let diagnostics = client.diagnostics(&path, Some(version));
        let stats = loop {
            let line = work.next().unwrap().unwrap();
            if let Some(entry) = line.strip_prefix("hirsel-lsp-work ") {
                let entry: Value = serde_json::from_str(entry).unwrap();
                if entry["event"] == "published" {
                    break entry["stats"].clone();
                }
            }
        };
        let id = 100 + version as u64;
        client.request(
            id,
            "textDocument/signatureHelp",
            json!({
                "textDocument": {"uri": file_uri(&path)},
                "position": point(call, call.find("5u64").unwrap(), 1, "utf-16"),
            }),
        );
        let signature = client.response(id)["result"].clone();
        replies.push(json!({
            "signature": signature,
            "diagnostics": diagnostics,
            "work": [stats["body_checks"], stats["body_hits"]],
        }));
    }
    client.shutdown(99);
    replies
}

#[test]
fn detached_parameter_rename_and_diagnostic_edits_match_fresh_sessions() {
    let driver = driver();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join("workspace")).unwrap();
    let steps = [
        ("amount", "amount", None, [3, 0]),
        ("size", "size", None, [1, 2]),
        ("size", "size", None, [0, 3]),
        ("size", "true", Some("LANG-11"), [1, 2]),
        ("size", "missing", Some("LANG-7"), [1, 2]),
        ("size", "size", None, [0, 3]),
        ("amount", "amount", None, [0, 3]),
    ];
    let texts: Vec<_> = steps
        .iter()
        .map(|(name, body, ..)| (*name, *body))
        .collect();
    let warm = detached_edits(&driver, &root, &root.join("warm"), &texts);
    let mut fresh = BTreeMap::new();
    for (version, (step, reply)) in (1..).zip(steps.iter().zip(&warm)) {
        let (name, body, rule, work) = *step;
        assert_eq!(
            reply["signature"]["signatures"][0]["label"],
            format!("fn pick({name}: u64) -> u64"),
            "version {version}: {reply}"
        );
        let rules: Vec<_> = reply["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["code"].as_str().unwrap())
            .collect();
        assert_eq!(rules, Vec::from_iter(rule), "version {version}: {reply}");
        assert_eq!(
            reply["work"],
            json!(work),
            "version {version}: checked/reused"
        );
        let fresh = fresh.entry((name, body)).or_insert_with(|| {
            let cache = root.join(format!("fresh-{version}"));
            detached_edits(&driver, &root, &cache, &[(name, body)]).remove(0)
        });
        assert_eq!(
            [&reply["signature"], &reply["diagnostics"]],
            [&fresh["signature"], &fresh["diagnostics"]],
            "version {version}: {name} {body}"
        );
    }
}
