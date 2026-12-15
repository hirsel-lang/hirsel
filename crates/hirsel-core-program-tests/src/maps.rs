use crate::cases::inputs_with_core;
use crate::core_dir;
use hirsel_core_eval as eval;
use hirsel_core_front::Program;

/// A copy of core whose `map` module ends with `extra`.
fn core_with_map(extra: &str) -> tempfile::TempDir {
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    for file in std::fs::read_dir(core_dir()).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|e| e == "hirsel") {
            std::fs::copy(&path, dir.join(path.file_name().unwrap())).unwrap();
        }
    }
    let map = dir.join("map.hirsel");
    let mut source = std::fs::read_to_string(&map).unwrap();
    source.push_str(extra);
    std::fs::remove_file(&map).unwrap();
    std::fs::write(map, source).unwrap();
    scratch
}

#[test]
fn churn_capacity_and_order() {
    let scratch = core_with_map(include_str!(
        "../../../core/front/fixtures/map-test-capacity.hirsel"
    ));
    let dir = scratch.path();
    let (index, inputs) = inputs_with_core(
        include_str!("../../../core/front/fixtures/map-churn.hirsel"),
        dir,
    );
    let p = Program::declare(&index, &inputs);
    assert!(
        p.refusals.is_empty() && p.gaps.is_empty(),
        "{:?} {:?}",
        p.refusals,
        p.gaps
    );
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &inputs, |d| d.package_is("app", "1"));
    for (peak, live) in [(1, 1), (3, 3), (8, 8), (33, 33), (33, 1)] {
        let report = eval::run(&module, functions["churn"], &[peak, live], 1 << 20);
        assert_eq!(
            report.outcome,
            eval::Outcome::Returned(vec![live]),
            "peak{peak} live{live}"
        );
        assert_eq!(report.used, 0);
        let max_admissions = 2 + (64 - (4 * peak).max(4).leading_zeros()) as usize;
        assert!(
            report.admissions <= max_admissions,
            "admissions{} bound{}",
            report.admissions,
            max_admissions
        );
    }
    let report = eval::run(&module, functions["no_room"], &[], 1 << 20);
    assert_eq!(report.outcome, eval::Outcome::Returned(vec![134]));
    assert_eq!(report.used, 0);
    assert_eq!(
        report.admissions, 2,
        "only the bound and initial four entries admit; compaction admits nothing"
    );
}

#[test]
fn grouped_map_probe_cap_and_promotion() {
    use std::fmt::Write as _;

    let keys: Vec<u64> = include_str!("../../../core/front/fixtures/map-flood-keys.txt")
        .lines()
        .map(|line| line.parse().unwrap())
        .collect();
    assert_eq!(
        (keys.len(), keys[128], keys[9999]),
        (10_000, 8543169, 655975409)
    );
    let mut encoded = String::new();
    for key in keys {
        write!(&mut encoded, "{key:08x}").unwrap();
    }
    let source = r#"
fn key_at(xs: Bytes, i: u64) -> u64 {
    let mut key: u64 = 0
    for j in 0u64 .. 8u64 {
        let c = option.unwrap(list.get(xs, i * 8 + j))
        let digit: u8 = if c < 97 { c - 48 } else { c - 87 }
        let widened: u64 = int.widen(digit)
        key = key * 16 + widened
    }
    key
}
fn probe_keys(n: u64, clone_rebuild: bool) -> u64 {
    let encoded_keys = string.as_bytes("@KEYS@")
    let mut m: Map[u64, u64] = map.new()
    if clone_rebuild {
        map.reserve(mut m, 1048576)
    }
    for i in 0u64 .. n {
        map.insert(mut m, key_at(encoded_keys, i), i + 1)
    }
    if clone_rebuild {
        let copied: Map[u64, u64] = clone(m)
        return tally(copied, encoded_keys, n)
    }
    tally(m, encoded_keys, n)
}
fn tally(m: Map[u64, u64], encoded_keys: Bytes, n: u64) -> u64 {
    let mut sum: u64 = 0
    for i in 0u64 .. n {
        match map.get(m, key_at(encoded_keys, i)) {
            Some(found) => { sum += found },
            None => { return 0 },
        }
    }
    sum
}
"#
    .replace("@KEYS@", &encoded);
    let (program, functions) = crate::SourceProgram::lower(&source, None);
    let run = |n, clone_rebuild| {
        let limit = if clone_rebuild { 1 << 26 } else { 1 << 22 };
        eval::run_map_observed(
            &program,
            functions["probe_keys"],
            &[n, u64::from(clone_rebuild)],
            limit,
            [0; 16],
        )
    };

    let (at_cap, checked) = run(128, false);
    assert_eq!(at_cap.outcome, eval::Outcome::Returned(vec![8256]));
    let stats = checked.maps.unwrap();
    assert_eq!((stats.fast_peak, stats.promotions), (8, 0));
    assert!(!stats.last_word_strong);

    let (after, checked) = run(10_000, false);
    assert_eq!(after.outcome, eval::Outcome::Returned(vec![50_005_000]));
    assert_eq!(after.used, 0);
    let stats = checked.maps.unwrap();
    assert_eq!(
        (stats.fast_peak, stats.promotions, stats.rebuild_promotions),
        (8, 1, 0)
    );
    assert!(stats.rebuilds > 0);
    assert!(stats.last_word_strong);
    assert!(stats.strong_searches >= 10_000);
    assert!((1..=4).contains(&stats.strong_peak));
    assert!(stats.strong_groups * 10 < stats.strong_searches * 11);
    println!("{stats:?}");

    let (cloned, checked) = run(129, true);
    assert_eq!(cloned.outcome, eval::Outcome::Returned(vec![8385]));
    let stats = checked.maps.unwrap();
    assert_eq!((stats.promotions, stats.rebuild_promotions), (1, 1));
    assert_eq!(stats.resumed_installs, 0);
    assert!(stats.last_word_strong);
}

#[test]
fn option_equality_compares_map_iteration_views_by_value() {
    let source = r#"
type Row: key { left: u64, right: u64 }
fn agrees(a: Map[u64, Row], b: Map[u64, Row]) -> bool {
    for (k, v) in a {
        if map.get(b, k) != Some(v) { return false }
    }
    true
}
fn probe(k: u64, right: u64) -> bool {
    let mut a: Map[u64, Row] = map.new()
    let mut b: Map[u64, Row] = map.new()
    map.insert(mut a, 1, Row(left: 2, right: 3))
    map.insert(mut b, k, Row(left: 2, right: right))
    agrees(a, b)
}
"#;
    let (program, functions) = crate::SourceProgram::lower(source, None);
    let mut module = (*program).clone();
    hirsel_core_ir::residue::specialize(&mut module, None);
    for (k, right, expected) in [(1, 3, 1), (1, 4, 0), (0, 3, 0)] {
        let report = eval::run(&module, functions["probe"], &[k, right], 1 << 20);
        assert_eq!(report.outcome, eval::Outcome::Returned(vec![expected]));
    }
}

/// `Inline[u8, N]` keys hash the words `map_hash::State::bytes` gives their N bytes: the
/// length, each full little-endian word, then the zero-padded tail. That holds for the inline
/// word folds up to 64 bytes and the byte-hash call above, at offset 0 and at odd offsets.
#[test]
fn fixed_byte_arrays_fold_the_bytes_stream() {
    use hirsel_core_layout::map_hash::State;

    const SIZES: [u64; 24] = [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 15, 16, 17, 31, 32, 33, 56, 63, 64, 65, 72, 100, 256, 257,
    ];
    const OFFSET: [u64; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 33, 64, 65];
    let core = core_with_map(include_str!(
        "../../../core/front/fixtures/map-test-strong.hirsel"
    ));
    let (program, functions) = crate::SourceProgram::lower_with_core(
        include_str!("../../../core/front/fixtures/map-strong-byte-arrays.hirsel"),
        None,
        core.path(),
    );
    let run = |key: [u8; 16], name: &str, args: &[u64]| {
        let (report, _) = eval::run_map_observed(&program, functions[name], args, 1 << 24, key);
        match report.outcome {
            eval::Outcome::Returned(words) => words[0],
            other => panic!("{name}{args:?}: {other:?}"),
        }
    };

    // The known answers in docs/implementation/map-index.md: run key 00 01 … 0f, bytes 00 01 ….
    let spec_key = std::array::from_fn(|i| i as u8);
    for (name, want) in [
        ("h0", 0xe8b70260e432308d),
        ("h1", 0x937595d24088f37c),
        ("h7", 0x33db8904357bce14),
        ("h8", 0x9d02b8f93aec0d1a),
        ("h9", 0x1beca06a1d13d126),
        ("h64", 0xd7e95c2ea7996c75),
        ("h65", 0x12e2b3a0d8a40163),
    ] {
        assert_eq!(run(spec_key, name, &[0, 1]), want, "{name}");
    }
    assert_eq!(run(spec_key, "tagged9", &[0xff, 0, 1]), 0x31f04f711ae746fd);

    let key = [0x5a; 16];
    let strong = hirsel_core_layout::map_index::derive(&key).2;
    let bytes =
        |n: u64, seed: u64, step: u64| (0..n).map(|i| (i * step + seed) as u8).collect::<Vec<_>>();
    for (seed, step) in [(1, 37), (200, 37), (0, 1)] {
        for n in SIZES {
            let want = hirsel_core_layout::map_hash::bytes(&strong, &bytes(n, seed, step));
            assert_eq!(run(key, &format!("h{n}"), &[seed, step]), want, "N={n}");
        }
        for n in OFFSET {
            let lead = if n % 2 == 0 { n + 1 } else { n + 2 };
            let mut s = State::new(&strong);
            s.bytes(&bytes(lead, seed + 1, step));
            s.bytes(&bytes(n, seed, step));
            assert_eq!(
                run(key, &format!("o{n}"), &[seed, step]),
                s.finish(),
                "at {lead}, N={n}"
            );
        }
        let mut s = State::new(&strong);
        s.word(seed);
        s.bytes(&bytes(9, seed, step));
        assert_eq!(
            run(key, "tagged9", &[seed, seed, step]),
            s.finish(),
            "tuple"
        );
        assert_eq!(run(key, "mismatches", &[seed, step]), 0);
    }
}
