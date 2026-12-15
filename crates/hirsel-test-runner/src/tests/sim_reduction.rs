#[test]
fn sim_world_law1_race_minimizes_and_replays() {
    let law = PackageLaw::new();
    let driver = hirsel_native_fixtures::ClosedTestDriver::install(&law);
    law.manifest(
        "app",
        "local/app",
        "1.0.0",
        r#"
            sources: [("main.hirsel", "main")],
            dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
            tests: Some(Tests(sources: [], root_limit: Some(4194304), grants: [Tasks], runs: [])),
        "#,
    );
    law.write(
        "app/main.hirsel",
        r#"
type Msg: cross {
    id: u64,
    out: Client[u64]
}

fn sender(take m: Msg) -> u64 waits {
    let Msg(id: id, out: out) = take m
    result.unwrap(conn.send(out, id))
    id
}

@test
fn cross_unit_race(tasks: Tasks) -> Result[(), ()] waits {
    let (tx, rx): (Client[u64], Inbox[u64]) = result.unwrap(conn.new(4, bytes 0))
    let m1 = Msg(id: 1u64, out: conn.client(tx))
    let m2 = Msg(id: 2u64, out: conn.client(tx))
    let u1 = result.unwrap(task.spawn_unit(tasks, bytes 4096, take m1, sender))
    let u2 = result.unwrap(task.spawn_unit(tasks, bytes 4096, take m2, sender))
    let first = result.unwrap(conn.receive(rx))
    let _second = result.unwrap(conn.receive(rx))
    let _ = result.unwrap(task.join(take u1))
    let _ = result.unwrap(task.join(take u2))
    if first == 1u64 { Ok(()) } else { Error(()) }
}
"#,
    );

    let (status, stdout, stderr) = driver.run_sim(
        &law,
        &[
            "test",
            "app",
            "--sim",
            "--seeds",
            "16",
            "--sim-strategy",
            "uniform",
            "--json",
        ],
    );
    assert_eq!(status, Some(1), "{stdout}\n{stderr}");
    let envelope: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let rows = envelope["result"]["tests"].as_array().unwrap();
    assert_eq!(rows.len(), 16);
    let failed = rows
        .iter()
        .find(|row| row["passed"] == false)
        .expect("at least one uniform seed must expose the cross-Unit ordering bug");
    let failing_seed = failed["seed"].as_u64().unwrap();
    let sim = &failed["sim"];
    assert_eq!(sim["minimized"], true, "expected minimization: {failed}");
    assert!(
        sim["minimized_preemptions"].as_u64().unwrap() <= 4,
        "expected <= 4 preemptions after minimization: {failed}"
    );
    let token = sim["token"].as_str().expect("sim replay token");
    assert!(token.starts_with("hsim1:"), "{token}");
    let repro = failed["repro"].as_str().expect("repro command");
    assert!(
        repro.contains(&format!("--seed {failing_seed}"))
            && repro.contains("--sim-strategy uniform")
            && repro.contains("--sim")
            && !repro.contains("--sim-replay"),
        "original run must stay authoritative: {repro}"
    );

    assert_eq!(sim["authoritative"], "seed-build-settings");
    assert_eq!(
        sim["participation"]["ran_units"].as_array().unwrap().len(),
        3
    );
    assert_eq!(
        sim["participation"]["ran_tasks"].as_array().unwrap().len(),
        3
    );
    assert_eq!(sim["participation"]["unrun_units"], serde_json::json!([]));
    let replay = failed["sim_replay"].as_str().unwrap();
    assert!(
        replay.contains(&format!("--sim-replay {token}"))
            && replay.contains("--sim-strategy uniform")
    );
    let seed_arg = failing_seed.to_string();
    let (text_status, text_stdout, text_stderr) = driver.run_sim(
        &law,
        &[
            "test",
            "app",
            "--sim",
            "--seed",
            &seed_arg,
            "--sim-strategy",
            "uniform",
        ],
    );
    assert_eq!(text_status, Some(1), "{text_stdout}\n{text_stderr}");
    let expected_skew = sim["skew_mode"].as_str().unwrap();
    let expected_header = format!(
        "FAILED local/app@1/main/cross_unit_race [sim seed 0x{failing_seed:016x} profile=uniform skew={expected_skew}]"
    );
    assert!(
        text_stdout.contains(&expected_header),
        "missing §1.6 compact header `{expected_header}` in:\n{text_stdout}"
    );
    assert!(
        text_stdout.contains("--sim-replay hsim1:"),
        "missing --sim-replay repro line in:\n{text_stdout}"
    );

    let mut replay_digests = Vec::new();
    for _ in 0..2 {
        let (r_status, r_stdout, r_stderr) = driver.run_sim(
            &law,
            &[
                "test",
                "app",
                "--sim-replay",
                token,
                "--sim-strategy",
                "uniform",
                "--json",
            ],
        );
        assert_eq!(r_status, Some(1), "{r_stdout}\n{r_stderr}");
        let r_env: serde_json::Value = serde_json::from_str(&r_stdout).unwrap();
        let r_row = &r_env["result"]["tests"][0];
        assert_eq!(r_row["passed"], false, "{r_row}");
        assert_eq!(r_row["status"], 1, "{r_row}");
        let digest = r_row["sim"]["trace_digest"]
            .as_str()
            .expect("trace_digest on replay")
            .to_owned();
        assert!(!digest.is_empty(), "{r_row}");
        assert_eq!(r_row["sim"]["participation"], sim["participation"]);
        assert_eq!(digest, sim["trace_digest"]);
        replay_digests.push(digest);
    }
    assert_eq!(
        replay_digests[0], replay_digests[1],
        "identical --sim-replay token must reproduce identical trace digest"
    );

    let parts: Vec<&str> = token.split(':').collect();
    assert_eq!(parts.len(), 5, "unexpected token format: {token}");
    let drifted = format!(
        "{}:0000000000000000:{}:{}:{}",
        parts[0], parts[2], parts[3], parts[4]
    );
    let (drift_status, drift_stdout, drift_stderr) =
        driver.run_sim(&law, &["test", "app", "--sim-replay", &drifted, "--json"]);
    assert_ne!(
        drift_status,
        Some(0),
        "drifted token must fail without --allow-build-drift: {drift_stdout}\n{drift_stderr}"
    );
    assert!(
        drift_stdout.contains("--allow-build-drift")
            || drift_stderr.contains("--allow-build-drift"),
        "drifted token refusal should mention --allow-build-drift:\n{drift_stdout}\n{drift_stderr}"
    );

    let (allow_status, allow_stdout, allow_stderr) = driver.run_sim(
        &law,
        &[
            "test",
            "app",
            "--sim-replay",
            &drifted,
            "--allow-build-drift",
            "--sim-strategy",
            "uniform",
            "--json",
        ],
    );
    assert_eq!(allow_status, Some(1), "{allow_stdout}\n{allow_stderr}");
    let allow_env: serde_json::Value = serde_json::from_str(&allow_stdout).unwrap();
    let allow_row = &allow_env["result"]["tests"][0];
    assert_eq!(allow_row["passed"], false, "{allow_row}");
    assert!(allow_row["sim"]["token"].is_null() && allow_row.get("sim_replay").is_none());
    assert_eq!(
        allow_row["sim"]["trace_digest"].as_str(),
        Some(replay_digests[0].as_str()),
        "replay with --allow-build-drift should reproduce the same trace"
    );

    let sweep_digests = |jobs: &str| {
        let (st, out, err) = driver.run_sim(
            &law,
            &[
                "test",
                "app",
                "--sim",
                "--seeds",
                "8",
                "--sim-strategy",
                "uniform",
                "--no-sim-minimize",
                "--rerun",
                "-j",
                jobs,
                "--json",
            ],
        );
        assert_eq!(st, Some(1), "{out}\n{err}");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        v["result"]["tests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                (
                    r["seed"].as_u64(),
                    r["passed"].as_bool(),
                    r["sim"]["trace_digest"].as_str().map(str::to_owned),
                )
            })
            .collect::<Vec<_>>()
    };
    let seq = sweep_digests("1");
    let par = sweep_digests("4");
    assert_eq!(seq, par, "-j 4 vs -j 1 must match per-seed trace digests");
    assert!(
        seq.iter().any(|(_, _, d)| d.is_some()),
        "expected failing seed trace_digest in -j comparison"
    );
}
