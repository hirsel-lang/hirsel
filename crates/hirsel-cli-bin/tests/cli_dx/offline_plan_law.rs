//! An offline deploy preview performs no network, build,
//! enrollment, discovery or deployment effect, and a static hint never establishes
//! readiness. The real CLI runs with sockets and forks denied by seccomp.
use super::{hirsel_bin, stderr, stdout};
use serde_json::Value;
use std::{fs, path::Path};

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn offline_preview_succeeds_without_network_and_verifies_no_runtime_fact() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let app = root.join("app");
    write(&app, "hirsel.hcfg", r#"pkg_v1.Workspace(members: ["web"])"#);
    write(
        &app,
        "web/hirsel.hcfg",
        r#"pkg_v1.Package(name: "local/web", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([]))))"#,
    );
    write(
        &app,
        "web/main.hirsel",
        "pub fn main() -> Result[(), ()] { Ok(()) }",
    );
    write(
        &app,
        "app.hirsel",
        "pub fn compose() -> app.App {\n    let web = app.place(\"web\", \"web\")\n    app.new(\"release\", [app.host(web), app.limits(web, 268435456u64)])\n}\n",
    );
    // A bound digest whose object is in no local store: a declaration, not evidence.
    let recipe = format!("web={}", "a".repeat(64));
    let state = root.join("state");
    let plan = root.join("plan.json");
    let output = hirsel_test_platform::offline::offline_editor(&hirsel_bin())
        .current_dir(root)
        .env("HOME", root.join("home"))
        .env("XDG_STATE_HOME", &state)
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .args(["deploy", "app", "--plan", "--offline", "--recipe", &recipe])
        .args(["--plan-out", plan.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let (out, err) = (stdout(&output), stderr(&output));
    assert_eq!(
        output.status.code(),
        Some(0),
        "offline preview needs no socket or child process: {:?}\nstdout:\n{out}\nstderr:\n{err}",
        output.status
    );
    let doc: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(doc["contract"], "plan");
    assert_eq!(doc["outcome"]["kind"], "Planned");
    assert_eq!(doc["outcome"]["effect"], "none");
    assert!(
        !state.join("hirsel/operations").exists(),
        "a preview saved an operation or parent receipt"
    );
    let saved: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    assert_eq!(saved, doc, "--plan-out must hold the rendered envelope");

    let topology = &doc["result"]["topology"];
    assert!(topology["snapshot_revision"].is_null(), "{topology}");
    let web = &topology["roots"][0];
    assert_eq!(web["group"], "web");
    let state_of = |fact: &str| web["facts"][fact]["state"].as_str().unwrap().to_owned();
    assert_eq!(state_of("recipe"), "Declared", "{web}");
    for fact in ["catalog", "contact", "store", "headroom"] {
        assert_eq!(state_of(fact), "Unknown", "{fact}: {web}");
    }
    let missing = web["missing_evidence"].as_array().unwrap();
    for fact in ["recipe", "catalog", "contact"] {
        assert!(missing.iter().any(|m| m == fact), "{fact}: {web}");
    }
}

/// The synthetic one-Place release of the laws above, in `root/app`.
fn release(root: &Path) {
    let app = root.join("app");
    write(&app, "hirsel.hcfg", r#"pkg_v1.Workspace(members: ["web"])"#);
    write(
        &app,
        "web/hirsel.hcfg",
        r#"pkg_v1.Package(name: "local/web", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([]))))"#,
    );
    write(
        &app,
        "web/main.hirsel",
        "pub fn main() -> Result[(), ()] { Ok(()) }",
    );
    write(
        &app,
        "app.hirsel",
        "pub fn compose() -> app.App {\n    let web = app.place(\"web\", \"web\")\n    app.new(\"release\", [app.host(web)])\n}\n",
    );
}

/// An offline plan of `target`; the release binds its one slot by key, a package by hash.
fn offline(root: &Path, target: &str, args: &[&str]) -> std::process::Output {
    let hash = "a".repeat(64);
    let recipe = if target == "app" {
        format!("web={hash}")
    } else {
        hash
    };
    hirsel_test_platform::offline::offline_editor(&hirsel_bin())
        .current_dir(root)
        .env("HOME", root.join("home"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .args(["deploy", target, "--plan", "--offline", "--recipe", &recipe])
        .args(args)
        .output()
        .unwrap()
}

/// Write a private file the way the operator's durable receipts are kept.
fn private(path: &Path, bytes: &[u8]) {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path.parent().unwrap())
        .unwrap();
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

/// Resume reads the durable parent map, offline too: the preview
/// shows exactly the recorded children by role, Catalog and request; a parent that may have
/// reached its Catalogs is unresolved until resumed with its own request ID; and a dispatch
/// marker without its map is an unresolved operation, never a fresh start.
#[test]
fn offline_preview_reads_the_recorded_parent_and_never_restarts_an_unresolved_one() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    release(root);
    let request = "0123456789abcdef0123456789abcdef";
    let catalog = "3333444455556666777788889999aaaa";
    let children = serde_json::json!([{
        "catalog": catalog,
        "request": "fedcba9876543210fedcba9876543210",
        "group": "web",
        "role": "root",
        "operation": "register",
        "predecessor": "00",
        "input_digest": "11".repeat(32),
        "intent_digest": "22".repeat(32),
    }]);
    let parent = serde_json::json!({
        "request": request,
        "review_digest": "33".repeat(32),
        "children": children,
    });
    let operations = root.join("state/hirsel/operations");
    let map = operations.join(format!("deployment-{request}.json"));
    private(&map, &serde_json::to_vec(&parent).unwrap());

    let json = |output: &std::process::Output| -> Value {
        serde_json::from_str(&stdout(output)).unwrap_or_else(|e| {
            panic!(
                "{e}\nstdout:\n{}\nstderr:\n{}",
                stdout(output),
                stderr(output)
            )
        })
    };
    // Reviewed but never sent: the preview reports the map and sends nothing.
    let reviewed = offline(root, "app", &["--request-id", request, "--json"]);
    assert_eq!(reviewed.status.code(), Some(0), "{}", stderr(&reviewed));
    let doc = json(&reviewed);
    assert_eq!(doc["outcome"]["effect"], "none");
    let operation = &doc["operation"];
    assert_eq!(operation["request_id"], request, "{operation}");
    assert_eq!(operation["review_digest"], parent["review_digest"]);
    assert_eq!(operation["children"], children);
    assert_eq!(operation["dispatch"], "none");
    assert!(
        !map.with_extension("issued").exists(),
        "a preview marked dispatch"
    );

    // Possibly sent: the first blocker is the unknown outcome at its Catalog and request.
    private(&map.with_extension("issued"), b"\"marker\"");
    let sent = offline(root, "app", &["--request-id", request]);
    assert_eq!(sent.status.code(), Some(0), "{}", stderr(&sent));
    let text = stdout(&sent);
    let first = text
        .lines()
        .find(|line| line.starts_with("blocker "))
        .unwrap_or_else(|| panic!("no blocker line:\n{text}"));
    assert!(first.starts_with("blocker OutcomeUnknown: "), "{first}");
    assert!(first.contains(&format!("catalog/{catalog}")), "{first}");
    assert!(
        first.contains(&format!("--request-id {request}")),
        "{first}"
    );

    // The map is gone but dispatch may have happened: refuse, and name the recovery identity.
    fs::remove_file(&map).unwrap();
    let lost = offline(root, "app", &["--request-id", request, "--json"]);
    assert_ne!(lost.status.code(), Some(0), "{}", stdout(&lost));
    let doc = json(&lost);
    let message = doc["error"]["message"].as_str().unwrap();
    assert!(message.starts_with("OutcomeUnknown: "), "{doc}");
    assert!(!map.exists(), "an offline preview recreated a parent map");

    // A standalone package records no parent; its request ID is refused, not ignored.
    let standalone = offline(root, "app/web", &["--request-id", request, "--json"]);
    assert_ne!(standalone.status.code(), Some(0), "{}", stdout(&standalone));
    assert_eq!(json(&standalone)["error"]["field"], "request-id");
}

/// Two Places in `root/NAME`: `web` placed in each of `web`, `api` in `nl-ams` only.
fn placed(root: &Path, name: &str, web: &[&str]) -> std::path::PathBuf {
    let app = root.join(name);
    write(
        &app,
        "hirsel.hcfg",
        r#"pkg_v1.Workspace(members: ["web", "api"])"#,
    );
    for member in ["web", "api"] {
        write(
            &app,
            &format!("{member}/hirsel.hcfg"),
            &format!(
                r#"pkg_v1.Package(name: "local/{member}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([]))))"#
            ),
        );
        write(
            &app,
            &format!("{member}/main.hirsel"),
            "pub fn main() -> Result[(), ()] { Ok(()) }",
        );
    }
    let mut decls = vec![
        "app.host(web)".to_owned(),
        "app.host(api)".to_owned(),
        r#"app.placement(api, "nl-ams")"#.to_owned(),
    ];
    decls.extend(web.iter().map(|r| format!("app.placement(web, {r:?})")));
    write(
        &app,
        "app.hirsel",
        &format!(
            "pub fn compose() -> app.App {{\n    let web = app.place(\"web\", \"web\")\n    let api = app.place(\"api\", \"api\")\n    app.new(\"release\", [{}])\n}}\n",
            decls.join(", ")
        ),
    );
    app
}

/// `hirsel deploy DIR` for both Places with network and child processes denied.
fn deploy(root: &Path, app: &Path, args: &[&str]) -> (std::process::Output, Value) {
    let hash = "a".repeat(64);
    let output = hirsel_test_platform::offline::offline_editor(&hirsel_bin())
        .current_dir(root)
        .env("HOME", root.join("home"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .arg("deploy")
        .arg(app)
        .args([
            "--recipe",
            &format!("web={hash}"),
            "--recipe",
            &format!("api={hash}"),
        ])
        .args(args)
        .args(["--json"])
        .output()
        .unwrap();
    let doc = serde_json::from_str(&stdout(&output)).unwrap_or(Value::Null);
    (output, doc)
}

/// Multi-region intent describes the eligible locations of each distinct placement; one
/// writer still occupies one host. Offline the preview lists them with every runtime fact
/// unknown, and a static conflict or invalid region is refused.
#[test]
fn offline_multi_region_intent_lists_eligible_locations_per_placement() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let spread = placed(root, "spread", &["fr-par", "nl-ams"]);
    let (output, doc) = deploy(root, &spread, &["--plan", "--offline"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(doc["outcome"]["effect"], "none");
    let topology = &doc["result"]["topology"];
    assert!(topology["snapshot_revision"].is_null(), "{topology}");
    let roots = topology["roots"].as_array().unwrap();
    let root_of = |group: &str| roots.iter().find(|r| r["group"] == group).unwrap();
    assert_eq!(
        root_of("web")["regions"],
        serde_json::json!(["fr-par", "nl-ams"])
    );
    assert_eq!(root_of("api")["regions"], serde_json::json!(["nl-ams"]));
    for r in roots {
        assert!(r["target"].is_string(), "one writer on one host: {r}");
        for fact in ["catalog", "contact", "store", "headroom"] {
            assert_eq!(r["facts"][fact]["state"], "Unknown", "{fact}: {r}");
        }
    }

    let twice = placed(root, "twice", &["fr-par", "fr-par"]);
    let (output, doc) = deploy(root, &twice, &["--plan", "--offline"]);
    assert_eq!(output.status.code(), Some(2), "{doc}");
    assert!(doc["error"]["message"].is_string(), "{doc}");

    let invalid = placed(root, "invalid", &["fr-par", "eu\u{2028}west"]);
    let (output, doc) = deploy(root, &invalid, &["--plan", "--offline"]);
    assert_ne!(output.status.code(), Some(0));
    let message = doc["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("spread region"), "{doc}");

    assert!(!root.join("state/hirsel/operations").exists());
}
