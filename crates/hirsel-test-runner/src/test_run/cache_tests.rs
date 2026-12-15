use super::*;

#[test]
fn a_snapshot_frame_recording_past_the_evidence_limit_is_a_miss() {
    let dir = tempfile::tempdir().unwrap();
    let cache = TestCache::open(&dir.path().join("passes")).unwrap();
    let digest = ContentHash([3; 32]);
    cache
        .store
        .put_keyed(digest, &hirsel_zstd::forged_frame(1 << 40))
        .unwrap();
    assert_eq!(cache.snapshot(digest), None);
    cache.save_snapshot(digest, b"snapshot").unwrap();
    assert_eq!(cache.snapshot(digest).as_deref(), Some(&b"snapshot"[..]));
}

#[test]
fn lookup_rejects_non_passed_and_mismatched_claim_verdicts() {
    let dir = tempfile::tempdir().unwrap();
    let cache = TestCache::open(&dir.path().join("passes")).unwrap();
    let stdout = Blob::save(b"ok\n", &cache.store).unwrap();
    let stderr = Blob::save(b"", &cache.store).unwrap();
    let laws = Blob::save(
        &hirsel_core_driver::encode(&LawReport::Off).unwrap(),
        &cache.store,
    )
    .unwrap();
    let coverage = Blob::save(
        &hirsel_core_driver::encode(&RunCoverage::Off).unwrap(),
        &cache.store,
    )
    .unwrap();
    let evidence = Evidence {
        stdout,
        stderr,
        laws,
        coverage,
    };
    let expected = Claim::of_law();
    let cases = [
        (
            "sampled",
            expected.clone(),
            Outcome::Sampled {
                seeds_lo: 0,
                seeds_hi: 1,
                law: ContentHash::of_bytes(b"law"),
            },
        ),
        (
            "refuted",
            expected.clone(),
            Outcome::RefutedExpected {
                label: "mutant-1".into(),
                depth: None,
            },
        ),
        (
            "proved",
            expected.clone(),
            Outcome::Proved {
                axioms: Default::default(),
            },
        ),
        (
            "wrong-domain",
            Claim {
                domain: Domain::Tool {
                    name: "other".into(),
                    version: 1,
                },
                ..expected.clone()
            },
            Outcome::Passed,
        ),
        (
            "wrong-epoch",
            Claim {
                epoch: 7,
                ..expected.clone()
            },
            Outcome::Passed,
        ),
        (
            "wrong-config",
            Claim {
                config: ContentHash::of_bytes(b"different comparable inputs"),
                ..expected.clone()
            },
            Outcome::Passed,
        ),
    ];
    for (tag, claim, outcome) in cases {
        let key = ContentHash::of_bytes(tag.as_bytes());
        let record = Record::new(
            key,
            claim.config,
            claim.domain,
            claim.epoch,
            Basis::default(),
            outcome,
            Metrics::default(),
            evidence,
        );
        cache
            .store
            .put_mutable(key, &hirsel_core_driver::encode(&record).unwrap())
            .unwrap();
        cache.store.commit().unwrap();
        assert!(
            cache.lookup(key, &expected, false, false).is_err(),
            "{tag} verdict was served as a native test pass"
        );
    }
    let key = ContentHash::of_bytes(b"matching-pass");
    let valid = Record::new(
        key,
        expected.config,
        expected.domain.clone(),
        expected.epoch,
        Basis::default(),
        Outcome::Passed,
        Metrics::default(),
        evidence,
    );
    cache
        .store
        .put_mutable(key, &hirsel_core_driver::encode(&valid).unwrap())
        .unwrap();
    cache.store.commit().unwrap();
    let (out, ..) = cache.lookup(key, &expected, false, false).unwrap();
    assert_eq!(out.stdout, b"ok\n");
}

#[test]
fn read_only_missing_directory_reports_cold_miss_without_creating_dir() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("fresh-cache");
    let cache = TestCache::read_only(&missing).expect("missing dir is an empty read-only cache");
    let key = ContentHash::of_bytes(b"fresh-key");
    let miss = cache
        .lookup(key, &Claim::of_law(), false, false)
        .unwrap_err();
    assert_eq!(miss.reason(), "no pass record");
    assert!(
        !missing.exists(),
        "read-only lookup must not create a missing cache directory"
    );

    let insecure = dir.path().join("world-writable");
    fs::create_dir(&insecure).unwrap();
    fs::set_permissions(&insecure, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(
        TestCache::read_only(&insecure).is_none(),
        "non-private existing cache directory must remain unavailable"
    );
}

#[test]
fn serve_records_opt_in_cache_hits_and_miss_reasons() {
    let dir = tempfile::tempdir().unwrap();
    let cache = TestCache::open(&dir.path().join("passes")).unwrap();
    let claim = Claim::of_law();
    let key = ContentHash::of_bytes(b"diag-test-key");

    let mut meter = hirsel_meter::Meter::new(true);
    let execution = cache
        .serve(key, claim.clone(), false, false, false)
        .err()
        .flatten()
        .expect("cold serve starts execution");
    let output = Output {
        status: ExitStatus::from_raw(0),
        stdout: b"ok\n".to_vec(),
        stderr: Vec::new(),
    };
    execution
        .finish(
            &output,
            false,
            &LawReport::Off,
            &RunCoverage::Off,
            true,
            Duration::from_millis(5),
        )
        .unwrap();
    drop(execution);
    cache.store.commit().unwrap();

    let (hit, ..) = cache
        .serve(key, claim.clone(), false, false, false)
        .ok()
        .expect("second serve hits local pass");
    assert_eq!(hit.stdout, b"ok\n");

    let (proxy_hit, ..) = cache
        .get(key, &claim, false, false)
        .expect("proxy fast-path get hits local pass");
    assert_eq!(proxy_hit.stdout, b"ok\n");

    let rerun_exec = cache
        .serve(key, claim.clone(), true, false, false)
        .err()
        .flatten()
        .expect("rerun misses pass cache");
    drop(rerun_exec);

    meter.finish("cache");
    let stats = meter.result.cache;
    assert_eq!(stats.local_hits.test_verdicts, 2);
    assert_eq!(stats.remote_hits.test_verdicts, 0);
    assert_eq!(stats.misses.test_verdicts, 2);
    assert_eq!(stats.miss_reasons.test_cold, 1);
    assert_eq!(stats.miss_reasons.test_rerun, 1);
    assert!(stats.local_hits.store_reads > 0);
    assert!(stats.bytes.local_read > 0);
    assert!(stats.bytes.local_written > 0);

    let value = serde_json::to_value(stats).unwrap();
    fn assert_numeric_only(v: &serde_json::Value) {
        match v {
            serde_json::Value::Object(map) => {
                for child in map.values() {
                    assert_numeric_only(child);
                }
            }
            serde_json::Value::Number(_) => {}
            other => panic!("unexpected non-numeric leaf in CacheStats: {other}"),
        }
    }
    assert_numeric_only(&value);
}

#[test]
fn explicit_non_private_test_cache_reports_mode_and_chmod_remedy() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing-cache");
    assert_eq!(TestCache::non_private_diagnostic(&missing), None);

    let shared = dir.path().join("shared-cache");
    fs::create_dir(&shared).unwrap();
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o775)).unwrap();

    assert!(
        TestCache::open(&shared).is_none(),
        "0775 test cache directory must remain refused"
    );
    assert_eq!(
        fs::symlink_metadata(&shared).unwrap().mode() & 0o7777,
        0o775,
        "TestCache::open must never chmod user directories"
    );
    let diagnostic = TestCache::non_private_diagnostic(&shared)
        .expect("0775 directory owned by current user must produce a diagnostic");
    assert!(diagnostic.contains("0775"), "{diagnostic}");
    assert!(diagnostic.contains("0700"), "{diagnostic}");
    assert!(
        diagnostic.contains(&format!("chmod 0700 {}", shared.display())),
        "{diagnostic}"
    );
    assert_eq!(
        fs::symlink_metadata(&shared).unwrap().mode() & 0o7777,
        0o775,
        "diagnostic check must never chmod user directories"
    );

    let private = dir.path().join("private-cache");
    assert!(TestCache::open(&private).is_some());
    assert_eq!(TestCache::non_private_diagnostic(&private), None);
}
