use super::{Dev, Fixture, PUBLIC, place_starter};
use std::{fs, path::Path, process::Command};

pub(super) fn write_dev_diff_fixture(fixture: &Fixture) {
    let testdata = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/testdata");
    place_starter::checked(
        Command::new("/bin/sh")
            .arg(testdata.join("dev_diff_fixture.sh"))
            .arg(&testdata)
            .arg(fixture.law.path("runner/dev_place.hirsel")),
    );
}

pub(super) fn dev_public_address(dev: &Dev) -> String {
    let stdout = fs::read_to_string(&dev.output).unwrap();
    stdout
        .lines()
        .find_map(|line| line.strip_prefix(PUBLIC))
        .and_then(|rest| rest.strip_suffix(" place=runner"))
        .unwrap()
        .to_owned()
}

pub(super) fn dev_call_entry(
    fixture: &Fixture,
    address: &str,
    entry: &str,
    args: &[&str],
) -> serde_json::Value {
    let mut cmd = Command::new(&fixture.compiler);
    cmd.args([
        "call",
        "--url",
        &format!("ws://{address}/hirsel"),
        "--credential-env",
        "HIRSEL_TEST_DEV_CRED",
        "--",
        entry,
    ])
    .args(args)
    .current_dir(fixture.law.dir.path())
    // `hirsel call` sends `Authorization: Bearer <bytes>` and `dev_fixture_caller` requires 16 bytes total (7 + 9).
    .env("HIRSEL_TEST_DEV_CRED", "414141414141414141");
    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "call {entry} {args:?} failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    serde_json::from_str(stdout.lines().last().unwrap()).unwrap()
}

#[test]
fn package_dev_store_diff_last_and_out_of_window_refusal() {
    let fixture = Fixture::new();
    write_dev_diff_fixture(&fixture);

    let mut dev = fixture.dev("diff-last", &[]);
    dev.wait_for(PUBLIC);
    let address = dev_public_address(&dev);

    dev_call_entry(
        &fixture,
        &address,
        "runner/dev_fixture_put_row",
        &["--k", "10", "--v", "100"],
    );
    dev_call_entry(
        &fixture,
        &address,
        "runner/dev_fixture_swap_rows",
        &["--k", "20", "--v", "200", "--del", "10"],
    );

    let diff_last = Command::new(&fixture.compiler)
        .args(["store", "diff", "dev:runner", "--last", "dev_data"])
        .current_dir(fixture.law.dir.path())
        .env("XDG_RUNTIME_DIR", fixture.law.path("run"))
        .output()
        .unwrap();
    assert!(
        diff_last.status.success(),
        "store diff --last failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&diff_last.stdout),
        String::from_utf8_lossy(&diff_last.stderr)
    );
    let last_lines: Vec<&str> = std::str::from_utf8(&diff_last.stdout)
        .unwrap()
        .lines()
        .collect();
    assert_eq!(
        last_lines,
        vec!["removed 10 \"100\"", "added 20 \"200\""],
        "unexpected --last diff lines: {last_lines:?}"
    );
    let machine = |args: &[&str], expected: i32| -> serde_json::Value {
        let output = Command::new(&fixture.compiler)
            .arg("store")
            .args(args)
            .arg("--json")
            .current_dir(fixture.law.dir.path())
            .env("XDG_RUNTIME_DIR", fixture.law.path("run"))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(expected), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        hirsel_envelope::schema::validate_envelope(&doc).unwrap();
        assert_eq!(doc["command"], format!("store {}", args[0]));
        assert_eq!(doc["exit"], expected);
        doc
    };
    let diff = machine(
        &["diff", "dev:runner", "--last", "dev_data", "--explain"],
        0,
    );
    assert_eq!(diff["result"]["changes"].as_array().unwrap().len(), 2);
    assert!(diff["result"]["plan"].is_string());
    let rows = machine(&["rows", "dev:runner", "dev_data"], 0);
    assert_eq!(rows["result"]["rows"][0]["value"], "200");
    machine(&["rows", "dev:runner", "no_such_collection"], 1);
    let export = machine(
        &[
            "export",
            "dev:runner",
            "dev_data",
            "--format",
            "jsonl",
            "--out",
            "dump",
        ],
        0,
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture.law.path("dump/manifest.json")).unwrap())
            .unwrap();
    assert_eq!(export["result"], manifest);
    let rows = fs::read_to_string(fixture.law.path("dump/part-0000.jsonl")).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&rows).unwrap(),
        serde_json::json!({"key": "20", "value": "200"}),
    );
    dev.stop();

    // Capture, transport and retained images share the timeline. Observe the
    // floor without pinning an image that would prevent its own eviction.
    let mut dev_small = fixture.dev(
        "diff-window",
        &["--fresh", "--set", "host.dev.desk.timeline_bytes=2097152"],
    );
    dev_small.wait_for(PUBLIC);
    let address2 = dev_public_address(&dev_small);
    let below_floor = |from: &str| {
        let evicted = Command::new(&fixture.compiler)
            .args([
                "store",
                "diff",
                "dev:runner",
                "--from",
                from,
                "--to",
                "latest",
                "dev_data",
            ])
            .current_dir(fixture.law.dir.path())
            .env("XDG_RUNTIME_DIR", fixture.law.path("run"))
            .output()
            .unwrap();
        assert_eq!(evicted.status.code(), Some(1), "{evicted:?}");
        assert!(
            evicted.stdout.is_empty(),
            "out-of-window diff printed a partial diff: {}",
            String::from_utf8_lossy(&evicted.stdout)
        );
        let stderr = String::from_utf8_lossy(&evicted.stderr);
        stderr
            .trim_end()
            .strip_prefix("hirsel store: refused: BelowFloor: oldest pinned version is ")
            .and_then(|floor| floor.parse::<u64>().ok())
            .unwrap_or_else(|| {
                panic!("expected refusal naming oldest pinned version, got: {stderr}")
            })
    };
    assert_eq!(below_floor("version:0"), 1);
    for k in 1u64..=288 {
        let ks = k.to_string();
        let vs = (k * 10).to_string();
        dev_call_entry(
            &fixture,
            &address2,
            "runner/dev_fixture_put_row",
            &["--k", &ks, "--v", &vs],
        );
        if k % 12 == 0 && below_floor("version:0") > 1 {
            break;
        }
    }
    assert!(below_floor("version:1") > 1);
    dev_small.stop();
}
