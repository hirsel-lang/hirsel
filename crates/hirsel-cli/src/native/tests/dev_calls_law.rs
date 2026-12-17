use super::{
    Fixture, PUBLIC, PackageLaw,
    diff_law::{dev_call_entry, dev_public_address, write_dev_diff_fixture},
    place_starter::{address, start_dev, starter},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
    time::SystemTime,
};

fn run_json(fixture: &Fixture, args: &[&str]) -> (i32, Value) {
    let output = Command::new(&fixture.compiler)
        .args(args)
        .current_dir(fixture.law.dir.path())
        .env("XDG_RUNTIME_DIR", fixture.law.path("run"))
        .output()
        .unwrap();
    let code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let value: Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|e| {
        panic!("invalid JSON from {args:?} (exit {code}): {e}\nstdout: {stdout}\nstderr: {stderr}")
    });
    (code, value)
}

#[test]
fn package_dev_calls_ring_and_replay_watch() {
    let fixture = Fixture::dedicated();
    write_dev_diff_fixture(&fixture);
    let mut dev = fixture.dev("calls-replay", &[]);
    dev.wait_for(PUBLIC);
    let address = dev_public_address(&dev);

    dev_call_entry(
        &fixture,
        &address,
        "runner/dev_fixture_put_row",
        &["--k", "0", "--v", "10"],
    );
    dev_call_entry(
        &fixture,
        &address,
        "runner/dev_fixture_put_row",
        &["--k", "7", "--v", "70"],
    );
    dev_call_entry(&fixture, &address, "runner/dev_fixture_read", &[]);

    let (calls_code, calls_doc) = run_json(&fixture, &["dev", "calls", "runner", "--json"]);
    assert_eq!(calls_code, 0, "{calls_doc}");
    let calls = calls_doc["calls"].as_array().expect("calls array");
    assert!(
        calls.len() >= 3,
        "expected at least 3 captured calls, got: {calls_doc}"
    );
    let ring_path = fixture.law.path("runner/.hirsel-dev/calls.ring");
    let ring_mode = fs::metadata(&ring_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(ring_mode, 0o600, "calls.ring must be owner-only 0o600");

    let transact_rec = calls
        .iter()
        .find(|c| {
            c["entry_path"]
                .as_str()
                .is_some_and(|p| p.ends_with("dev_fixture_put_row"))
                && c["args_json"]["k"] == 7
        })
        .unwrap_or_else(|| panic!("missing Transact call for k=7: {calls_doc}"));
    let transact_seq = transact_rec["seq"].as_u64().unwrap();
    assert_eq!(transact_rec["entry_kind"], "Transact");

    let query_rec = calls
        .iter()
        .find(|c| {
            c["entry_path"]
                .as_str()
                .is_some_and(|p| p.ends_with("dev_fixture_read"))
        })
        .unwrap_or_else(|| panic!("missing Query call: {calls_doc}"));
    let query_seq = query_rec["seq"].as_u64().unwrap();
    assert_eq!(query_rec["entry_kind"], "Query");

    let seq_arg = transact_seq.to_string();
    let (rep_code, rep_doc) = run_json(&fixture, &["dev", "replay", &seq_arg, "runner", "--json"]);
    assert_eq!(rep_code, 0, "{rep_doc}");
    assert_eq!(rep_doc["seq"], transact_seq);
    assert_eq!(rep_doc["mode"], "exact");
    let base = calls.iter().find(|c| c["args_json"]["k"] == 0).unwrap()["post_call_version"]
        .as_u64()
        .unwrap();
    assert_eq!(rep_doc["requested_head"], base, "{rep_doc}");
    assert_eq!(rep_doc["effective_head"], base, "{rep_doc}");
    assert_eq!(rep_doc["new_value"], "Ok(Ok(70))", "{rep_doc}");

    let (rep_code, rep_doc) = run_json(
        &fixture,
        &["dev", "replay", &seq_arg, "runner", "--latest", "--json"],
    );
    assert_eq!(rep_code, 0, "{rep_doc}");
    assert_eq!(rep_doc["mode"], "latest");
    assert_eq!(rep_doc["requested_head"], base);
    assert_eq!(rep_doc["effective_head"], transact_rec["post_call_version"]);
    assert_eq!(rep_doc["entry_kind"], "Transact");
    assert!(
        rep_doc["new_value"]
            .as_str()
            .is_some_and(|v| v.contains("70")),
        "expected replayed value 70: {rep_doc}"
    );

    dev_call_entry(
        &fixture,
        &address,
        "runner/dev_fixture_put_row",
        &["--k", "0", "--v", "99"],
    );
    let query = query_seq.to_string();
    for (mode, expected) in [("exact", "10"), ("latest", "99")] {
        let mut args = vec!["dev", "replay", &query, "runner", "--json"];
        if mode == "latest" {
            args.push("--latest");
        }
        let (code, doc) = run_json(&fixture, &args);
        assert_eq!(code, 0, "{doc}");
        assert_eq!(doc["seq"], query_seq);
        assert_eq!(doc["entry_kind"], "Query");
        assert_eq!(doc["mode"], mode);
        assert_eq!(
            doc["requested_head"], transact_rec["post_call_version"],
            "{doc}"
        );
        let requested = doc["requested_head"].as_u64().unwrap();
        let effective = doc["effective_head"].as_u64().unwrap();
        if mode == "exact" {
            assert_eq!(effective, requested);
        } else {
            assert!(effective > requested);
        }
        assert!(
            doc["new_value"]
                .as_str()
                .is_some_and(|v| v.contains(expected)),
            "{doc}"
        );
    }

    let granted_call = Command::new(&fixture.compiler)
        .args([
            "call",
            "--url",
            &format!("ws://{address}/hirsel"),
            "--credential-env",
            "HIRSEL_TEST_DEV_CRED",
            "--",
            "runner/dev_fixture_run",
            "0",
        ])
        .current_dir(fixture.law.dir.path())
        .env("HIRSEL_TEST_DEV_CRED", "414141414141414141")
        .output()
        .unwrap();
    let _ = granted_call;
    let (_, calls_after_granted) = run_json(&fixture, &["dev", "calls", "runner", "--json"]);
    if let Some(granted_rec) = calls_after_granted["calls"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["entry_kind"] == "Granted")
    {
        let g_seq = granted_rec["seq"].as_u64().unwrap().to_string();
        let (g_code, g_doc) = run_json(&fixture, &["dev", "replay", &g_seq, "runner", "--json"]);
        assert_eq!(g_code, 1, "Granted replay must be refused: {g_doc}");
        assert!(
            g_doc["refused"]
                .as_str()
                .is_some_and(|r| r.contains("Granted") && r.contains("tape replay")),
            "expected Granted tape-replay refusal: {g_doc}"
        );
    }

    let mut watch_child = Command::new(&fixture.compiler)
        .args(["dev", "replay", &seq_arg, "runner", "--watch", "--json"])
        .current_dir(fixture.law.dir.path())
        .env("XDG_RUNTIME_DIR", fixture.law.path("run"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(watch_child.stdout.take().unwrap());
    let mut first_line = String::new();
    reader.read_line(&mut first_line).unwrap();
    let first_json: Value = serde_json::from_str(first_line.trim())
        .unwrap_or_else(|e| panic!("invalid watch line 1 `{first_line}`: {e}"));
    assert!(
        first_json["new_value"]
            .as_str()
            .is_some_and(|v| v.contains("70")),
        "expected initial watch value 70: {first_json}"
    );

    let place_path = fixture.law.path("runner/dev_place.hirsel");
    let before_src = fs::read_to_string(&place_path).unwrap();
    let edited_src = before_src.replacen("    Ok(input.v)\n", "    Ok(input.v + 1u64)\n", 1);
    assert_ne!(before_src, edited_src, "dev_fixture_put_row body moved");
    fs::write(&place_path, edited_src).unwrap();

    let mut second_line = String::new();
    reader.read_line(&mut second_line).unwrap();
    let second_json: Value = serde_json::from_str(second_line.trim())
        .unwrap_or_else(|e| panic!("invalid watch line 2 `{second_line}`: {e}"));
    assert_eq!(second_json["seq"], transact_seq);
    assert_eq!(second_json["mode"], "exact");
    assert_eq!(second_json["requested_head"], base);
    assert_eq!(second_json["effective_head"], base);
    assert!(
        second_json["new_value"]
            .as_str()
            .is_some_and(|v| v.contains("71")),
        "{second_json}"
    );
    let _ = watch_child.kill();
    let _ = watch_child.wait();

    let wait_out = Command::new(&fixture.compiler)
        .args(["dev", "wait", "runner"])
        .current_dir(fixture.law.dir.path())
        .env("XDG_RUNTIME_DIR", fixture.law.path("run"))
        .output()
        .unwrap();
    assert!(
        wait_out.status.success(),
        "dev wait failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&wait_out.stdout),
        String::from_utf8_lossy(&wait_out.stderr)
    );
    let (count_code, count_doc) = run_json(
        &fixture,
        &[
            "eval",
            "--dev",
            "--in-package",
            "runner",
            "--json",
            "desk.count(db, \"dev_data\")",
        ],
    );
    assert_eq!(count_code, 0, "{count_doc}");
    assert_eq!(count_doc["value"], "Ok(2)");

    dev.stop();
}

fn line_json(reader: &mut BufReader<ChildStdout>) -> Value {
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    serde_json::from_str(line.trim())
        .unwrap_or_else(|e| panic!("invalid replay line `{line}`: {e}"))
}

fn line_text(reader: &mut BufReader<ChildStdout>) -> String {
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    line
}

fn replay_child(
    cwd: &Path,
    compiler: &Path,
    run: &Path,
    args: &[&str],
) -> (Child, BufReader<ChildStdout>) {
    let mut child = Command::new(compiler)
        .args(["dev", "replay"])
        .args(args)
        .current_dir(cwd)
        .env("XDG_RUNTIME_DIR", run)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let reader = BufReader::new(child.stdout.take().unwrap());
    (child, reader)
}

fn edit_source(path: &Path, from: &str, to: &str) {
    let before = fs::read_to_string(path).unwrap();
    let after = before.replacen(from, to, 1);
    assert_ne!(before, after, "`{from}` moved in {}", path.display());
    fs::write(path, after).unwrap();
}

#[test]
fn dev_replay_refuses_an_unbound_head_unless_latest_is_requested() {
    let fixture = Fixture::new();
    write_dev_diff_fixture(&fixture);
    let mut dev = fixture.dev("replay-bound", &["--fresh"]);
    dev.wait_for(PUBLIC);
    let address = dev_public_address(&dev);
    for k in 1u64..=3u64 {
        let (ks, vs) = (k.to_string(), (k * 10).to_string());
        dev_call_entry(
            &fixture,
            &address,
            "runner/dev_fixture_put_row",
            &["--k", &ks, "--v", &vs],
        );
    }
    let (_, calls_doc) = run_json(&fixture, &["dev", "calls", "runner", "--json"]);
    let calls = calls_doc["calls"].as_array().unwrap();
    let first = calls
        .iter()
        .find(|c| c["args_json"]["k"] == 1)
        .unwrap_or_else(|| panic!("missing the k=1 call: {calls_doc}"));
    let seq = first["seq"].as_u64().unwrap().to_string();
    let (code, exact) = run_json(&fixture, &["dev", "replay", &seq, "runner", "--json"]);
    assert_eq!(code, 0, "{exact}");
    assert_eq!(exact["mode"], "exact");
    assert_eq!(exact["requested_head"], exact["effective_head"]);
    assert!(
        exact["effective_head"].as_u64().unwrap() < first["post_call_version"].as_u64().unwrap()
    );
    assert_eq!(exact["new_value"], "Ok(Ok(10))", "{exact}");
    dev.stop();
    let mut dev = fixture.dev("replay-unbound", &[]);
    dev.wait_for(PUBLIC);
    let address = dev_public_address(&dev);
    dev_call_entry(
        &fixture,
        &address,
        "runner/dev_fixture_put_row",
        &["--k", "4", "--v", "40"],
    );
    let (_, resumed) = run_json(&fixture, &["dev", "calls", "runner", "--json"]);
    let latest = resumed["calls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["args_json"]["k"] == 4)
        .unwrap()["post_call_version"]
        .as_u64()
        .unwrap();

    let (code, refused) = run_json(&fixture, &["dev", "replay", &seq, "runner", "--json"]);
    assert_eq!(code, 1, "{refused}");
    assert_eq!(refused["mode"], "exact");
    assert_eq!(refused["requested_head"], Value::Null);
    assert_eq!(refused["effective_head"], Value::Null);
    assert!(refused.get("new_value").is_none(), "{refused}");
    let reason = refused["refused"].as_str().unwrap();
    assert!(
        reason.starts_with("exact replay unavailable: ")
            && reason.contains("no proved history join")
            && reason.contains("--latest"),
        "{refused}"
    );
    let human = Command::new(&fixture.compiler)
        .args(["dev", "replay", &seq, "runner"])
        .current_dir(fixture.law.dir.path())
        .env("XDG_RUNTIME_DIR", fixture.law.path("run"))
        .output()
        .unwrap();
    assert_eq!(human.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&human.stdout).starts_with("refused: exact replay unavailable: "),
        "{}",
        String::from_utf8_lossy(&human.stdout)
    );

    let (code, doc) = run_json(
        &fixture,
        &["dev", "replay", &seq, "runner", "--latest", "--json"],
    );
    assert_eq!(code, 0, "{doc}");
    assert_eq!(doc["mode"], "latest");
    assert_eq!(doc["requested_head"], Value::Null);
    assert_eq!(doc["effective_head"], latest);
    assert!(
        doc["new_value"].as_str().is_some_and(|v| v.contains("10")),
        "{doc}"
    );

    let cwd = fixture.law.dir.path();
    let run = fixture.law.path("run");
    let source = fixture.law.path("runner/dev_place.hirsel");
    let watch = [seq.as_str(), "runner", "--latest", "--watch"];
    let (mut machine, mut lines) = replay_child(
        cwd,
        &fixture.compiler,
        &run,
        &[&watch[..], &["--json"]].concat(),
    );
    let (mut human, mut text) = replay_child(cwd, &fixture.compiler, &run, &watch);
    let heads = format!("requested - effective v{latest} (latest)");
    let one = line_json(&mut lines);
    assert_eq!(one["effective_head"], latest, "{one}");
    assert!(
        one["new_value"].as_str().is_some_and(|v| v.contains("10")),
        "{one}"
    );
    let one = line_text(&mut text);
    assert!(one.contains(&heads) && one.contains("10"), "{one}");

    edit_source(&source, "    Ok(input.v)\n", "    Ok(input.v + 1u64)\n");
    let two = line_json(&mut lines);
    assert_eq!(two["mode"], "latest");
    assert!(
        two["new_value"].as_str().is_some_and(|v| v.contains("11")),
        "{two}"
    );
    let two_text = line_text(&mut text);
    // Activating the edit committed past the pre-edit latest, and the replays left the head
    // for the next live call, which commits strictly after it.
    let effective = two["effective_head"].as_u64().unwrap();
    assert!(effective > latest, "{two}");
    dev_call_entry(
        &fixture,
        &address,
        "runner/dev_fixture_put_row",
        &["--k", "13", "--v", "130"],
    );
    let (_, calls_doc) = run_json(&fixture, &["dev", "calls", "runner", "--json"]);
    let probe = calls_doc["calls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["args_json"]["k"] == 13)
        .unwrap();
    assert!(
        probe["post_call_version"].as_u64().unwrap() > effective,
        "{probe}"
    );
    let heads = format!("requested - effective v{effective} (latest)");
    assert!(
        two_text.contains(&heads) && two_text.contains("11"),
        "{two_text}"
    );
    for child in [&mut machine, &mut human] {
        let _ = child.kill();
        let _ = child.wait();
    }
    dev.stop();
}

#[test]
fn dev_replay_runs_an_emitting_writer_on_its_pre_call_head_across_edits() {
    let law = PackageLaw::new();
    let command = starter(&law);
    let dev = start_dev(&law, command("dev"), false);
    let output = fs::read_to_string(&dev.output).unwrap();
    let public = address(&output, PUBLIC);
    let token = command("dev").arg("token").output().unwrap();
    assert!(
        token.status.success(),
        "{}",
        String::from_utf8_lossy(&token.stderr)
    );
    let token = hirsel_core_ids::hex::encode(
        std::str::from_utf8(&token.stdout)
            .unwrap()
            .trim()
            .as_bytes(),
    );
    fs::write(
        law.path("app/write.jsonl"),
        format!("{}\n", json!({"id": 1, "text": "hello"})),
    )
    .unwrap();
    let birth = SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis();
    let written = command("call")
        .args([
            "--url",
            &format!("ws://{public}/hirsel"),
            "--credential-env",
            "HIRSEL_TEST_PLACE_CREDENTIAL",
            "--stream",
            &format!("{birth:016x}0000000000000001"),
            "--each",
            "write.jsonl",
            "--",
            "main/write_note",
        ])
        .env("HIRSEL_TEST_PLACE_CREDENTIAL", token)
        .output()
        .unwrap();
    let receipt = String::from_utf8_lossy(&written.stdout);
    assert!(written.status.success(), "{receipt}\n{}", dev.log());
    assert!(
        receipt.contains(r#""value":{"tag":"Ok","value":1}"#),
        "{receipt}"
    );

    let ring = || -> Value {
        let calls = command("dev").args(["calls", "--json"]).output().unwrap();
        serde_json::from_slice(&calls.stdout).unwrap()
    };
    let live_notes = || -> Value {
        let rows = command("store")
            .args(["rows", "dev", "notes", "--json"])
            .output()
            .unwrap();
        assert!(
            rows.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&rows.stdout),
            String::from_utf8_lossy(&rows.stderr)
        );
        serde_json::from_slice(&rows.stdout).unwrap()
    };
    let before = ring();
    let notes_before = live_notes();
    let calls = before["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 1, "{before}");
    let save = &calls[0];
    assert!(
        save["entry_path"]
            .as_str()
            .is_some_and(|p| p.ends_with("main/write_note")),
        "{before}"
    );
    assert_eq!(save["entry_kind"], "Transact", "{before}");
    let seq = save["seq"].as_u64().unwrap().to_string();
    let post = save["post_call_version"].as_u64().unwrap();

    let mut watch_cmd = |extra: &[&str]| -> (Child, BufReader<ChildStdout>) {
        let mut child = command("dev")
            .args(["replay", &seq, "--watch"])
            .args(extra)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        (child, out)
    };
    let (mut machine, mut lines) = watch_cmd(&["--json"]);
    let (mut human, mut text) = watch_cmd(&[]);

    let one = line_json(&mut lines);
    assert_eq!(one["exit_code"], 0, "{one}");
    assert_eq!(one["mode"], "exact", "{one}");
    let requested = one["requested_head"]
        .as_u64()
        .unwrap_or_else(|| panic!("{one}"));
    assert!(requested < post, "{one}");
    assert_eq!(one["effective_head"], requested, "{one}");
    assert!(
        one["new_value"]
            .as_str()
            .is_some_and(|v| v.contains("Ok(1)") && !v.contains("Error")),
        "{one}"
    );
    assert!(
        one["diff"]
            .as_array()
            .is_some_and(|d| d.iter().any(|e| e["collection"] == "notes")),
        "{one}"
    );
    assert_eq!(
        one["events"].as_array().map(Vec::len),
        Some(1),
        "expected 1 validated would-be edit event: {one}"
    );
    assert!(
        one["events"][0]["payload_bytes"]
            .as_u64()
            .is_some_and(|n| n > 0),
        "{one}"
    );

    let heads = format!("requested v{requested} effective v{requested} (exact)");
    let one_header = line_text(&mut text);
    assert!(
        one_header.contains(&heads) && one_header.contains("Ok(1)"),
        "{one_header}"
    );
    let mut saw_event_line = false;
    for _ in 0..4 {
        let line = line_text(&mut text);
        if line.contains("! event feed#") {
            saw_event_line = true;
            break;
        }
    }
    assert!(
        saw_event_line,
        "human replay output missing would-be event line"
    );

    // Tighten the note bound below the recorded five bytes; only the replay sees it.
    let main_path = law.path("app/main.hirsel");
    let original_source = fs::read_to_string(&main_path).unwrap();
    edit_source(&main_path, "> 16384u64", "> 4u64");
    let two = line_json(&mut lines);
    assert_eq!(two["exit_code"], 0, "{two}");
    assert_eq!(
        (&two["requested_head"], &two["effective_head"]),
        (&json!(requested), &json!(requested))
    );
    assert!(
        two["new_value"]
            .as_str()
            .is_some_and(|v| v.contains("Error(Invalid)")),
        "{two}"
    );
    assert!(two.get("diff").is_none(), "{two}");
    assert!(two.get("events").is_none(), "{two}");
    let two_text = line_text(&mut text);
    assert!(
        two_text.contains(&heads) && two_text.contains("Error(Invalid)"),
        "{two_text}"
    );
    for child in [&mut machine, &mut human] {
        let _ = child.kill();
        let _ = child.wait();
    }

    let wait_edit = || {
        let waited = command("dev").arg("wait").output().unwrap();
        assert!(
            waited.status.success(),
            "dev wait failed: {}\n{}\n{}",
            String::from_utf8_lossy(&waited.stdout),
            String::from_utf8_lossy(&waited.stderr),
            dev.log()
        );
    };
    let replay_once = || -> (Option<i32>, Value) {
        let replayed = command("dev")
            .args(["replay", &seq, "--json"])
            .output()
            .unwrap();
        let doc = serde_json::from_slice(&replayed.stdout).unwrap_or_else(|e| {
            panic!(
                "{e}: {}\n{}",
                String::from_utf8_lossy(&replayed.stdout),
                String::from_utf8_lossy(&replayed.stderr)
            )
        });
        (replayed.status.code(), doc)
    };

    // Exceed registered EventLimits(count: 1u32, ...) -> fail closed.
    let over_limit = original_source.replace(
        "runner.emit(mut tx, edit_feed(), (), edit) ?=> |_| Store",
        "runner.emit(mut tx, edit_feed(), (), edit) ?=> |_| Store\n    runner.emit(mut tx, edit_feed(), (), edit) ?=> |_| Store",
    );
    assert_ne!(over_limit, original_source);
    fs::write(&main_path, &over_limit).unwrap();
    wait_edit();
    let (over_code, over_doc) = replay_once();
    assert_eq!(over_code, Some(1), "{over_doc}");
    assert!(over_doc.get("new_value").is_none(), "{over_doc}");
    assert!(over_doc.get("diff").is_none(), "{over_doc}");
    assert!(over_doc.get("events").is_none(), "{over_doc}");
    assert!(
        over_doc["causes"]
            .as_array()
            .is_some_and(|c| c.iter().any(|m| {
                m.as_str()
                    .is_some_and(|s| s.contains("replay event budget exhausted"))
            })),
        "{over_doc}"
    );

    // Emit to an undeclared feed -> fail closed.
    let undeclared = original_source
        .replace(
            "fn edit_feed() -> runner.Feed[Tables, (), (), Edit] {",
            "fn ghost_edits(\n    _tx: store.Tx,\n    _tables: Tables,\n    _caller: runner.Caller,\n    take _topic: (),\n) -> Result[runner.Access[()], Capacity] {\n    Ok(Allow(runner.Answer(value: (), covers: runner.covers())))\n}\n\nfn ghost_feed() -> runner.Feed[Tables, (), (), Edit] {\n    runner.feed(code.describe(ghost_edits), std.codec.of())\n}\n\nfn edit_feed() -> runner.Feed[Tables, (), (), Edit] {",
        )
        .replace(
            "runner.emit(mut tx, edit_feed(), (), edit) ?=> |_| Store",
            "runner.emit(mut tx, ghost_feed(), (), edit) ?=> |_| Store",
        );
    assert_ne!(undeclared, original_source);
    fs::write(&main_path, &undeclared).unwrap();
    wait_edit();
    let (undec_code, undec_doc) = replay_once();
    assert_eq!(undec_code, Some(1), "{undec_doc}");
    assert!(undec_doc.get("new_value").is_none(), "{undec_doc}");
    assert!(undec_doc.get("diff").is_none(), "{undec_doc}");
    assert!(undec_doc.get("events").is_none(), "{undec_doc}");
    assert!(
        undec_doc["causes"]
            .as_array()
            .is_some_and(|c| c.iter().any(|m| {
                m.as_str()
                    .is_some_and(|s| s.contains("replay event feed undeclared"))
            })),
        "{undec_doc}"
    );

    assert_eq!(ring(), before, "replay touched the call ring");
    assert_eq!(live_notes(), notes_before, "replay mutated live notes");
    dev.stop();
}
