// End-to-end Cross-Unit DST integration tests (P1 Slice S4: Laws 1, 6, 7).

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
        repro.contains(&format!("--sim-replay {token}")),
        "repro should contain replay token: {repro}"
    );

    // Compact §1.6 plain-text failure line check.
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

    // Replaying the minimized token twice reproduces the exact failure & trace digest.
    let mut replay_digests = Vec::new();
    for _ in 0..2 {
        let (r_status, r_stdout, r_stderr) =
            driver.run_sim(&law, &["test", "app", "--sim-replay", token, "--json"]);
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
        replay_digests.push(digest);
    }
    assert_eq!(
        replay_digests[0], replay_digests[1],
        "identical --sim-replay token must reproduce identical trace digest"
    );

    // Mutated build digest is refused without --allow-build-drift and admitted with it.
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
            "--json",
        ],
    );
    assert_eq!(allow_status, Some(1), "{allow_stdout}\n{allow_stderr}");
    let allow_env: serde_json::Value = serde_json::from_str(&allow_stdout).unwrap();
    let allow_row = &allow_env["result"]["tests"][0];
    assert_eq!(allow_row["passed"], false, "{allow_row}");
    assert_eq!(
        allow_row["sim"]["trace_digest"].as_str(),
        Some(replay_digests[0].as_str()),
        "replay with --allow-build-drift should reproduce the same trace"
    );

    // Law 7: `-j 4` vs `-j 1` produces identical per-seed outcomes and trace digests.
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

#[test]
fn sim_world_law6_whole_world_deadlock_stops_fast() {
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
fn waiter(take tx: Client[u64]) -> u64 waits {
    let (peer_tx, peer_rx): (Client[u64], Inbox[u64]) = result.unwrap(conn.new(1, bytes 0))
    let v = result.unwrap(conn.receive(peer_rx))
    result.unwrap(conn.send(peer_tx, v))
    result.unwrap(conn.send(tx, v))
    v
}

@test
fn mutual_deadlock(tasks: Tasks) -> Result[(), ()] waits {
    let (tx, rx): (Client[u64], Inbox[u64]) = result.unwrap(conn.new(1, bytes 0))
    let child = result.unwrap(task.spawn_unit(tasks, bytes 4096, take tx, waiter))
    let _ = result.unwrap(conn.receive(rx))
    let _ = result.unwrap(task.join(take child))
    Ok(())
}
"#,
    );

    let (status, stdout, stderr) = driver.run_sim(
        &law,
        &[
            "test",
            "app",
            "--sim",
            "--seed",
            "0",
            "--no-sim-minimize",
            "--test-timeout",
            "10",
            "--json",
        ],
    );
    assert_eq!(status, Some(1), "{stdout}\n{stderr}");
    let envelope: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let row = &envelope["result"]["tests"][0];
    assert_eq!(row["passed"], false, "{row}");
    assert_eq!(
        row["timed_out"], false,
        "deadlock must not hit watchdog: {row}"
    );
    assert_eq!(row["status"], 102, "expected SimDeadlock exit 102: {row}");
    let failure_json = serde_json::to_string(&row["failure"]).unwrap();
    assert!(
        failure_json.contains("SimDeadlock"),
        "expected SimDeadlock in failure payload: {row}"
    );
    let wall_ms = row["wall_ms"].as_f64().unwrap();
    assert!(
        wall_ms < 2000.0,
        "whole-world deadlock should terminate immediately without waiting for timeout, took {wall_ms}ms: {row}"
    );
}

#[test]
fn sim_world_law7_boundaries_providers_parallel_and_cache() {
    let law = PackageLaw::new();
    let driver = hirsel_native_fixtures::ClosedTestDriver::install(&law);
    let cache_dir = law.path("sim-cache");

    // 1. Auto-bound WorldSimFs + WorldSimNet + SimClock + SimRandom, plus explicit HostClock refusal.
    law.manifest(
        "app",
        "local/app",
        "1.0.0",
        r#"
            sources: [("main.hirsel", "main")],
            dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
        "#,
    );
    law.write(
        "app/main.hirsel",
        r#"
fn worker(take n: u64) -> u64 {
    n + 1u64
}

@test
fn auto_world_providers(tasks: Tasks, c: Clock, d: Dir, _n: Net) -> Result[(), ()] waits {
    let t0 = host.mono_ns(c)
    result.unwrap(host.mkdir(d, "sub"))
    let child = result.unwrap(task.spawn_unit(tasks, bytes 4096, 41u64, worker))
    let got = result.unwrap(task.join(take child))
    assert(got == 42u64)
    assert(host.mono_ns(c) >= t0)
    Ok(())
}
"#,
    );

    let (status, stdout, stderr) = driver.run_sim(
        &law,
        &[
            "test",
            "app",
            "--set",
            "tests.root_limit=4194304",
            "--grant",
            "Tasks",
            "--sim",
            "--seed",
            "0",
            "--sim-skew",
            "off",
            "--test-cache",
            cache_dir.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(status, Some(0), "{stdout}\n{stderr}");
    let env_off: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(env_off["result"]["tests"][0]["source"], "executed");
    assert_eq!(env_off["result"]["tests"][0]["passed"], true);

    // Different skew mode must NOT alias cache key.
    let (status_b, stdout_b, stderr_b) = driver.run_sim(
        &law,
        &[
            "test",
            "app",
            "--set",
            "tests.root_limit=4194304",
            "--grant",
            "Tasks",
            "--sim",
            "--seed",
            "0",
            "--sim-skew",
            "bounded",
            "--test-cache",
            cache_dir.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(status_b, Some(0), "{stdout_b}\n{stderr_b}");
    let env_bounded: serde_json::Value = serde_json::from_str(&stdout_b).unwrap();
    assert_eq!(
        env_bounded["result"]["tests"][0]["source"], "executed",
        "different --sim-skew must miss cache"
    );

    // Repeating same skew mode hits cache.
    let (status_w, stdout_w, stderr_w) = driver.run_sim(
        &law,
        &[
            "test",
            "app",
            "--set",
            "tests.root_limit=4194304",
            "--grant",
            "Tasks",
            "--sim",
            "--seed",
            "0",
            "--sim-skew",
            "bounded",
            "--test-cache",
            cache_dir.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(status_w, Some(0), "{stdout_w}\n{stderr_w}");
    let env_warm: serde_json::Value = serde_json::from_str(&stdout_w).unwrap();
    assert_eq!(env_warm["result"]["tests"][0]["source"], "cached");

    // Parallel runner (-j 4 vs -j 1) determinism over multiple seeds.
    let run_seeds = |jobs: &str| {
        let (st, out, err) = driver.run_sim(
            &law,
            &[
                "test",
                "app",
                "--set",
                "tests.root_limit=4194304",
                "--grant",
                "Tasks",
                "--sim",
                "--seeds",
                "4",
                "--rerun",
                "-j",
                jobs,
                "--json",
            ],
        );
        assert_eq!(st, Some(0), "{out}\n{err}");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        v["result"]["tests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                (
                    r["seed"].as_u64(),
                    r["passed"].as_bool(),
                    r["status"].as_i64(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(run_seeds("1"), run_seeds("4"));

    // 2. SimHostGrant: explicit host Clock grant refused fail-closed, admitted uncached with --allow-host-grants.
    law.manifest(
        "host_grant_app",
        "local/host_grant_app",
        "1.0.0",
        r#"
            sources: [("main.hirsel", "main")],
            dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
            tests: Some(Tests(sources: [], root_limit: Some(4194304), grants: [Clock], runs: [])),
        "#,
    );
    law.write(
        "host_grant_app/main.hirsel",
        r#"
@test
fn uses_host_clock(c: Clock) -> Result[(), ()] {
    let _ = host.mono_ns(c)
    Ok(())
}
"#,
    );

    let (hg_status, hg_out, hg_err) = driver.run_sim(
        &law,
        &["test", "host_grant_app", "--sim", "--seed", "0", "--json"],
    );
    assert_eq!(hg_status, Some(1), "{hg_out}\n{hg_err}");
    assert!(
        hg_out.contains("SimHostGrant"),
        "expected SimHostGrant refusal: {hg_out}\n{hg_err}"
    );

    for run_idx in 0..2 {
        let (ok_status, ok_out, ok_err) = driver.run_sim(
            &law,
            &[
                "test",
                "host_grant_app",
                "--sim",
                "--seed",
                "0",
                "--allow-host-grants",
                "--test-cache",
                cache_dir.to_str().unwrap(),
                "--json",
            ],
        );
        assert_eq!(ok_status, Some(0), "run {run_idx}: {ok_out}\n{ok_err}");
        let env: serde_json::Value = serde_json::from_str(&ok_out).unwrap();
        let row = &env["result"]["tests"][0];
        assert_eq!(row["passed"], true, "{row}");
        assert_eq!(row["verdict"], "host-nondeterministic", "{row}");
        assert_eq!(
            row["source"], "executed",
            "host-nondeterministic run must never cache (run {run_idx}): {row}"
        );
    }

    // 3. SimForeign: contained Wasm admitted under --sim; native foreign refused fail-closed.
    let wasm_bytes = std::fs::read(law.libraries.join("programs/wasm_laws/box.wasm")).unwrap();
    law.write("foreign_app/box.wasm", wasm_bytes);
    law.write("foreign_app/laws.hirsel", "pub opaque type Box {}\n");
    law.write(
        "foreign_app/native.hirsel",
        "pub fn straight(f: Foreign[laws.Box]) -> i32\n",
    );
    law.write(
        "foreign_app/tests.hirsel",
        r#"
@test
fn contained_wasm(f: Foreign[laws.Box]) -> Result[(), ()] {
    if native.straight(f) == 2000i32 { Ok(()) } else { Error(()) }
}
"#,
    );
    law.manifest(
        "foreign_app",
        "local/foreign_app",
        "1.0.0",
        r#"
            sources: [("laws.hirsel", "laws"), ("native.hirsel", "native")],
            dependencies: [],
            foreign: Some([("native", Contained(symbols: "hwl_", file: "box.wasm",
                sha256: "3114870b9be53676e3e932272e06ba8205f1865da56902d6ff7a37c99b36afc7"))]),
            tests: Some(Tests(sources: [("tests.hirsel", "tests")], root_limit: Some(67108864),
                grants: [Foreign("local/foreign_app@1/laws/Box")], runs: [])),
        "#,
    );
    let (wasm_st, wasm_out, wasm_err) = driver.run_sim(
        &law,
        &["test", "foreign_app", "--sim", "--seed", "0", "--json"],
    );
    assert_eq!(
        wasm_st,
        Some(0),
        "contained Wasm must be admitted under --sim: {wasm_out}\n{wasm_err}"
    );

    let native_target = hirsel_core_driver::host::HOST_TARGET.triple();
    let (archive_file, archive_sha) = match hirsel_core_driver::host::HOST_TARGET.object_format() {
        hirsel_core_layout::ObjectFormat::MachO => (
            "libffi_laws-aarch64-apple-darwin.a",
            "fdea66ce7e912319569c743959134a975b3f9aa88496a015b6d39fadb850d1d5",
        ),
        hirsel_core_layout::ObjectFormat::Elf => (
            "libffi_laws.a",
            "ec5823989814d3ab5a0554b291f00720d91e3bcd9a4c952b01a02d9208cea7db",
        ),
    };
    let ffi_dir = law.libraries.join("programs/ffi_laws");
    law.write(
        &format!("native_foreign_app/{archive_file}"),
        std::fs::read(ffi_dir.join(archive_file)).unwrap(),
    );
    law.write(
        "native_foreign_app/laws.hirsel",
        std::fs::read(ffi_dir.join("laws.hirsel")).unwrap(),
    );
    law.write(
        "native_foreign_app/native.hirsel",
        std::fs::read(ffi_dir.join("native.hirsel")).unwrap(),
    );
    law.write(
        "native_foreign_app/tests.hirsel",
        r#"
@test
fn native_call(f: Foreign[laws.Laws]) -> Result[(), ()] {
    let _ = native.touch(f)
    Ok(())
}
"#,
    );
    law.manifest(
        "native_foreign_app",
        "local/native_foreign_app",
        "1.0.0",
        &format!(
            r#"
                sources: [("laws.hirsel", "laws"), ("native.hirsel", "native")],
                dependencies: [],
                foreign: Some([("native", Native(symbols: "hfl_", archives: [
                    ArchiveFile(target: {native_target:?}, file: {archive_file:?}, sha256: {archive_sha:?}),
                ]))]),
                tests: Some(Tests(sources: [("tests.hirsel", "tests")], root_limit: Some(67108864),
                    grants: [Foreign("local/native_foreign_app@1/laws/Laws")], runs: [])),
            "#
        ),
    );
    let (nf_st, nf_out, nf_err) = driver.run_sim(
        &law,
        &[
            "test",
            "native_foreign_app",
            "--sim",
            "--seed",
            "0",
            "--allow-host-grants",
            "--grant",
            "Foreign=local/native_foreign_app@1/laws/Laws",
            "--json",
        ],
    );
    assert_eq!(
        nf_st,
        Some(1),
        "native foreign must be refused under --sim: {nf_out}\n{nf_err}"
    );
    assert!(
        nf_out.contains("SimForeign"),
        "expected SimForeign refusal: {nf_out}\n{nf_err}"
    );
}
