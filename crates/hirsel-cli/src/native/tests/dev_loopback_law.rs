#[path = "dev_exec_law.rs"]
mod exec_law;

use super::{
    Fixture, PUBLIC,
    commit_law::commits,
    diff_law::{dev_call_entry, dev_public_address, write_dev_diff_fixture},
    place_starter,
};
use std::{fs, process::Command};

#[test]
fn package_dev_refuses_recording_before_creating_state() {
    let package = tempfile::tempdir().unwrap();
    fs::write(
        package.path().join("main.hirsel"),
        "pub fn main() -> () {}\n",
    )
    .unwrap();
    let result = Command::new(place_starter::input("HIRSEL_DEV_TEST_DRIVER"))
        .arg("dev")
        .arg(package.path())
        .args(["--record", "--settings"])
        .arg(package.path().join("missing.hcfg"))
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2), "{result:?}");
    let log = String::from_utf8_lossy(&result.stderr);
    assert!(
        log.contains("hirsel dev does not support --record"),
        "{log}"
    );
    assert!(!package.path().join(".hirsel-dev").exists());
}

#[derive(serde::Deserialize)]
pub(super) struct StoreHead {
    pub store: super::StoreId,
    pub epoch: u64,
    pub activation: u64,
    pub binding: [u8; 32],
}

fn head(state: &std::path::Path, prior: Option<&std::path::Path>) -> StoreHead {
    member_head(state, "runner", prior)
}

fn member_head(
    state: &std::path::Path,
    member: &str,
    prior: Option<&std::path::Path>,
) -> StoreHead {
    use hirsel_cli_launcher::operator::{Answer, Ask, connect};
    let mut operator = connect(state).unwrap();
    operator
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    operator.send(&Ask::Node).unwrap();
    let Some(Answer::Node(node)) = operator.recv().unwrap() else {
        panic!("the package Catalog gave no node view");
    };
    assert_eq!(node.enrolled, Some(1));
    assert!(node.journal_ready);
    let assignment = node
        .assignments
        .iter()
        .find(|row| row.group == member)
        .unwrap();
    let bucket = node.seed.unwrap().bucket;
    let key = format!("{}place/{}/head", bucket.prefix, assignment.place);
    let result = Command::new("python3")
        .args(["-c", include_str!("../../testdata/dev_loopback_head.py")])
        .arg(state)
        .args([&bucket.endpoint, &bucket.name, &bucket.aws_region, &key])
        .args(prior)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

pub(super) fn store_id(store: &std::path::Path) -> super::StoreId {
    store_head(store).store
}

pub(super) fn store_head(store: &std::path::Path) -> StoreHead {
    head(&store.join("fleet"), None)
}

fn rows(fixture: &Fixture) -> String {
    let result = Command::new(&fixture.compiler)
        .args(["store", "rows", "dev:runner", "dev_data"])
        .current_dir(fixture.law.dir.path())
        .env("XDG_RUNTIME_DIR", fixture.law.path("run"))
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    String::from_utf8(result.stdout).unwrap()
}

fn reopen_packed(fixture: &Fixture, label: &str, value: u64) {
    use hirsel_code_admission::code_store::{CodeStore, ObjectKind};
    use hirsel_core_ir::decode::DecodeBudget;
    use hirsel_core_ir::release_recipe::{Recipe, Role, Serve};

    let mut dev = fixture.dev(label, &[]);
    dev.wait_for("installed activation ");
    // The installer runs main, but installs the packed factory's identity.
    // Read the admitted module independently of the Store and the ready reply.
    let state = fixture.state();
    let locator = &state[2];
    let candidate = if locator["pending"].is_null() {
        &locator["active"]
    } else {
        &locator["pending"]["new"]
    };
    let place = fixture.executable(candidate);
    let (module, _) = hirsel_mod::named(&fs::File::open(&place).unwrap()).unwrap();
    let code = CodeStore::new(fixture.law.path("runner/.hirsel-dev/code"));
    let bytes = fs::read(code.path(ObjectKind::Recipe, module.coreir)).unwrap();
    assert_eq!(Recipe::hash(&bytes), module.coreir);
    let recipe = Recipe::decode(&bytes, &DecodeBudget::listed(1 << 26).debit()).unwrap();
    let Role::Serve(Serve::Place(placement)) = &recipe.serve().unwrap().role else {
        panic!("expected a packed Place");
    };
    let raw = crate::describe::describe_child_at(
        &place.with_file_name("install"),
        super::ALLOWANCE,
        std::time::Duration::from_secs(10),
        None,
        &[],
    )
    .unwrap();
    let (description, binding) = hirsel_sdk::Describe::read_with_identity(&raw).unwrap();
    assert_eq!(
        description.revision,
        hirsel_core_ir::code_revision(placement.factory.address).0,
        "{}",
        dev.log()
    );
    assert_eq!(description.n_place, super::ALLOWANCE);

    dev.wait_for(PUBLIC);
    let current = store_head(&fixture.store());
    assert_eq!(current.binding, binding);
    assert_eq!(
        fixture.probe(&dev, current.activation, value),
        current.store
    );
    let log = dev.stop();
    assert!(
        log.contains(&format!("installed activation {}\n", current.activation)),
        "{log}"
    );
    assert!(!log.contains("recovery pending"), "{log}");
    assert_eq!(commits(&log)[0]["linked"], true, "{log}");
    let state = fixture.state();
    assert!(state[2]["pending"].is_null());
    assert_eq!(state[2]["active"]["identity"], serde_json::json!(binding));
}

#[test]
fn package_dev_loopback_serves_a_streamed_store() {
    let mut fixture = Fixture::new();
    let prior = fixture.law.path("prior-head.json");
    write_dev_diff_fixture(&fixture);
    let mut dev = fixture.dev("streamed", &[]);
    dev.wait_for(PUBLIC);
    let address = dev_public_address(&dev);
    dev_call_entry(&fixture, &address, "runner/dev_fixture_seed", &[]);
    dev_call_entry(
        &fixture,
        &address,
        "runner/dev_fixture_put_row",
        &["--k", "17", "--v", "9455"],
    );
    let source = fixture.law.path("runner/dev_place.hirsel");
    let old = fs::read_to_string(&source).unwrap();
    let edit = old.replace("value + DEV_FIXTURE_RELEASE", "value + 2u64");
    assert_ne!(edit, old);
    fs::write(&source, &edit).unwrap();
    dev.wait_for("hirsel dev: serving generation 2,");
    assert!(rows(&fixture).contains("9455"));
    head(&fixture.store().join("fleet"), Some(&prior));
    let log = dev.stop();
    assert!(log.contains("(objects@1)"), "{log}");
    assert!(!log.contains("installed activation"), "{log}");
    assert!(!fixture.store().join("LOCK").exists());

    fixture.trace_commit = true;
    let saved = fixture.state()[2]["active"].clone();
    let mut restarted = fixture.dev("streamed-restart", &[]);
    restarted.wait_for(PUBLIC);
    let recovered = rows(&fixture);
    assert!(recovered.contains("9455"), "{recovered}");
    head(&fixture.store().join("fleet"), Some(&prior));
    let log = restarted.stop();
    assert!(log.contains("(objects@1)"), "{log}");

    let work = commits(&log);
    assert_eq!(work.len(), 1, "{log}");
    assert_eq!(work[0]["compiled"], 0, "{log}");
    assert_eq!(work[0]["linked"], false, "{log}");
    assert_eq!(fixture.state()[2]["active"], saved);

    let changed = edit.replace("grace_ms: 1000u64", "grace_ms: 1001u64");
    assert_ne!(changed, edit);
    fs::write(&source, changed).unwrap();
    reopen_packed(&fixture, "packed-changed", 271830);
    fs::write(&source, &old).unwrap();
    reopen_packed(&fixture, "packed-rollback", 271828);

    let changed_source = edit.replace(
        "DEV_FIXTURE_RELEASE: u64 = 0u64",
        "DEV_FIXTURE_RELEASE: u64 = 4u64",
    );
    assert_ne!(changed_source, edit);
    fs::write(&source, changed_source).unwrap();
    let mut changed = fixture.dev("streamed-changed", &[]);
    changed.wait_for("hirsel-build-commit ");
    let log = changed.stop();
    let work = commits(&log);
    assert_eq!(work.len(), 1, "{log}");
    assert_eq!(work[0]["linked"], true, "{log}");

    let mut installed = fixture.dev(
        "predecessor-install",
        &[
            "--grant",
            "Net=Listen 127.0.0.1/32 0-65535;UdpBind 127.0.0.1/32 32000-32000",
        ],
    );
    installed.wait_for("installed activation");
    installed.wait_for(PUBLIC);
    assert_ne!(fixture.state()[2]["active"]["identity"], saved["identity"]);
    assert!(rows(&fixture).contains("9455"));
    head(&fixture.store().join("fleet"), Some(&prior));
    assert!(installed.stop().contains("(objects@1)"));

    let mut fresh = fixture.dev("fresh", &["--fresh"]);
    fresh.wait_for(PUBLIC);
    let fresh_rows = rows(&fixture);
    assert!(!fresh_rows.contains("9455"), "{fresh_rows}");
    assert!(fresh.stop().contains("(objects@1)"));
}

#[test]
fn package_dev_refuses_an_existing_directory_store() {
    let package = tempfile::tempdir().unwrap();
    fs::write(
        package.path().join("main.hirsel"),
        "pub fn main() -> () {}\n",
    )
    .unwrap();
    let store = tempfile::tempdir().unwrap();
    let lock = store.path().join("LOCK");
    fs::write(&lock, b"pre-cutover").unwrap();
    let result = Command::new(place_starter::input("HIRSEL_DEV_TEST_DRIVER"))
        .arg("dev")
        .arg(package.path())
        .arg("--store")
        .arg(store.path())
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2), "{result:?}");
    let log = String::from_utf8_lossy(&result.stderr);
    assert!(
        log.contains("a Directory dev Store cannot open on local_bucket"),
        "{log}"
    );
    assert_eq!(fs::read(lock).unwrap(), b"pre-cutover");
    assert!(!store.path().join("fleet").exists());
}

#[test]
fn package_dev_loopback_refuses_nonzero_objects_cache() {
    let package = tempfile::tempdir().unwrap();
    fs::write(
        package.path().join("main.hirsel"),
        "pub fn main() -> () {}\n",
    )
    .unwrap();
    let compiler = place_starter::input("HIRSEL_DEV_TEST_DRIVER");
    for key in ["host.objects_cache_bytes", "host.warmup_budget_bytes"] {
        let result = Command::new(&compiler)
            .arg("dev")
            .arg(package.path())
            .args(["--set", &format!("{key}=1")])
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2), "{result:?}");
        let log = String::from_utf8_lossy(&result.stderr);
        assert!(log.contains("objects-cache=0 invariant violated"), "{log}");
        assert!(!package.path().join(".hirsel-dev").exists());
    }
}

#[test]
fn package_dev_recovers_after_controller_and_bucket_loss() {
    use std::{
        io::{Read, Write},
        net::TcpStream,
        os::unix::fs::{PermissionsExt, symlink},
        time::{Duration, Instant},
    };
    let law = super::PackageLaw::new();
    let cli = place_starter::starter_at(&law, place_starter::install_path().join("hirsel"));
    // Run the package directly. Keep the starter's real credential verifier and
    // use a transaction whose replay would change the observed counter.
    fs::remove_file(law.path("app/app.hirsel")).unwrap();
    let source = fs::read_to_string(law.path("app/main.hirsel")).unwrap();
    let (main, serve) = source.split_once("\nfn serve(").unwrap();
    let (_, rest) = serve.split_once("\n}\n").unwrap();
    let main = main.replace(
        "    runner.http_fallback(mut entries, respond_site)",
        "    register_counter(mut entries)?\n    runner.http_fallback(mut entries, respond_site)",
    );
    let counter = include_str!("../../testdata/dev_counter.hirsel");
    law.write("app/main.hirsel", format!("{main}\n{counter}{rest}"));
    let state = law.path("app/.hirsel-dev/stores/1/fleet");
    let proxy = law.path("proxy");
    law.write("proxy", include_str!("../../testdata/dev_bucket_outage.py"));
    fs::set_permissions(&proxy, fs::Permissions::from_mode(0o700)).unwrap();
    let helpers = place_starter::install_path().join("libexec/hirsel");
    symlink(helpers.join("local_bucket"), law.path("bucket")).unwrap();
    let mut command = cli("dev");
    command
        .args(["--backend", "cranelift", "--fresh", "--no-reload"])
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HIRSEL_LOCAL_BUCKET_BIN", proxy);
    let mut dev = place_starter::start_dev(&law, command, false);
    let output = fs::read_to_string(&dev.output).unwrap();
    let address = place_starter::address(&output, PUBLIC);
    let call = |entry: &str| {
        let token = cli("dev").arg("token").output().unwrap();
        assert!(token.status.success());
        let token = std::str::from_utf8(&token.stdout).unwrap().trim();
        let reply = cli("call")
            .args([
                "--url",
                &format!("ws://{address}/hirsel"),
                "--credential-env",
                "HIRSEL_TEST_PLACE_CREDENTIAL",
                "--",
                entry,
            ])
            .env(
                "HIRSEL_TEST_PLACE_CREDENTIAL",
                hirsel_core_ids::hex::encode(token.as_bytes()),
            )
            .output()
            .unwrap();
        assert!(reply.status.success(), "{reply:?}");
        let text = std::str::from_utf8(&reply.stdout).unwrap();
        serde_json::from_str::<serde_json::Value>(text.lines().last().unwrap()).unwrap()
    };
    for n in 1..=2 {
        call("main/increment");
        assert_eq!(call("main/count")["value"], n);
    }
    let before = member_head(&state, "app", None);
    let control = |args: &[&str], success: bool| {
        let start = Instant::now();
        let reply = cli(args[0]).args(&args[1..]).output().unwrap();
        assert!(
            reply.status.success() == success && start.elapsed() < Duration::from_secs(5),
            "{reply:?}"
        );
        eprintln!(
            "{args:?} returned {} in {:?}",
            reply.status,
            start.elapsed()
        );
        reply.stdout
    };
    let ready = |expected| {
        let reply = control(
            &["status", "--context", "dev", "--json", "--ready"],
            expected,
        );
        let status: serde_json::Value = serde_json::from_slice(&reply).unwrap();
        assert_eq!(status["result"]["active"].is_object(), expected, "{status}");
        status["result"].clone()
    };
    let refuse_second_controller = || {
        let start = Instant::now();
        let reply = cli("fleet")
            .args(["control", "--state"])
            .arg(&state)
            .args(["--listen", "127.0.0.1:7443"])
            .output()
            .unwrap();
        assert!(
            !reply.status.success() && start.elapsed() < Duration::from_secs(5),
            "{reply:?}"
        );
        let reason = String::from_utf8_lossy(&reply.stderr);
        assert!(reason.contains("another controller owns"), "{reply:?}");
        eprintln!(
            "second controller refused in {:?}: {reason}",
            start.elapsed()
        );
    };
    let initial = ready(true);
    refuse_second_controller();
    let outage = |dev: &super::Dev| {
        let children = dev.children();
        let helper = |name: &str| {
            *children
                .iter()
                .find(|pid| {
                    let comm = Command::new("ps")
                        .args(["-o", "comm=", "-p", &pid.to_string()])
                        .output()
                        .unwrap();
                    comm.status.success()
                        && std::path::Path::new(String::from_utf8_lossy(&comm.stdout).trim())
                            .file_name()
                            == Some(std::ffi::OsStr::new(name))
                })
                .unwrap_or_else(|| panic!("missing {name}: {}", dev.log()))
        };
        let targets = [helper("fleet_control"), helper("pack_host")];
        law.write("offline", "");
        for pid in targets {
            assert!(dev.children().contains(&pid));
            // SAFETY: both helpers are direct children of this test's live dev process.
            assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
        }
    };
    let lost = Instant::now();
    outage(&dev);
    dev.wait_for("PlaceCrashed");
    dev.wait_for("RestartFailed");
    let failed = ready(false);
    assert_eq!(failed["crashes"]["first"]["generation"], "1");
    assert_eq!(failed["crashes"]["last"]["reason"], "Signal(9)");
    refuse_second_controller();
    dev.wait_for("restarting in 16s");
    std::thread::sleep(Duration::from_secs(20).saturating_sub(lost.elapsed()));
    assert!(law.path("rejected").exists());
    let status: serde_json::Value =
        serde_json::from_slice(&control(&["status", "--context", "dev", "--json"], true)).unwrap();
    assert!(status["result"]["active"].is_null(), "{status}");
    assert_eq!(status["result"]["crashes"], failed["crashes"]);
    let mut connection = TcpStream::connect(address).unwrap();
    connection
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    assert_eq!(connection.read(&mut [0]).unwrap(), 0);
    assert!(!dev.log().contains("Restarted"));
    fs::remove_file(law.path("offline")).unwrap();
    eprintln!("restored bucket after {:?}", lost.elapsed());
    dev.wait_for("Restarted");
    let recovered = ready(true);
    assert_eq!(recovered["active"], initial["active"]);
    assert_eq!(recovered["crashes"]["first"], failed["crashes"]["first"]);
    refuse_second_controller();
    let mut socket = TcpStream::connect(address).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    socket
        .write_all(b"GET /hirsel/status HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200 "));
    let health: serde_json::Value =
        serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(health["phase"], "ready");
    assert_eq!(health["n_place"], 16777216);
    assert_eq!(call("main/count")["value"], 2);
    call("main/increment");
    assert_eq!(call("main/count")["value"], 3);
    let after = member_head(&state, "app", None);
    assert_eq!(after.store, before.store);
    assert_eq!(
        (after.binding, after.activation),
        (before.binding, before.activation)
    );
    assert!(after.epoch > before.epoch);
    assert!(!dev.log().contains("installed activation"));
    let prior = dev.log().len();
    outage(&dev);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !dev.log()[prior..].contains("PlaceCrashed") {
        assert!(Instant::now() < deadline, "{}", dev.log());
        std::thread::sleep(Duration::from_millis(20));
    }
    dev.wait_for("restarting in 32s");
    let stopped = ready(false);
    assert_eq!(stopped["crashes"]["first"], failed["crashes"]["first"]);
    assert_eq!(stopped["crashes"]["last"]["reason"], "Signal(9)");
    eprintln!("counter 1, 2, recovered 2, then 3; {}", dev.log());
    control(&["dev", "stop"], true);
    assert!(dev.status().success(), "{}", dev.log());
}
