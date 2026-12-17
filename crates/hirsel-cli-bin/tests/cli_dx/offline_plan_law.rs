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
