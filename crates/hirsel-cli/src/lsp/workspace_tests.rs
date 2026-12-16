use super::*;
use hirsel_compiler::workspace::{Reader, query};
use hirsel_compiler::{CheckLibraryCaps, Limit, Refusal};
use hirsel_compiler_worker::workspace::{Bounds, run_request};
use std::sync::atomic::AtomicBool;

fn component(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u64).to_le_bytes());
    out.extend(bytes);
}

fn open(packages: &[(&str, Vec<(&str, &str)>)]) -> Vec<u8> {
    let mut input = b"HIRSELWS\x00\x01".to_vec();
    component(&mut input, b"host");
    input.extend((packages.len() as u64).to_le_bytes());
    for (dir, files) in packages {
        component(&mut input, dir.as_bytes());
        input.extend((files.len() as u64).to_le_bytes());
        for (path, text) in files {
            component(&mut input, path.as_bytes());
            component(&mut input, text.as_bytes());
        }
    }
    input
}

fn edit(base: &[u8], changes: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut input = b"HIRSELWS\x01".to_vec();
    component(&mut input, base);
    input.extend((changes.len() as u64).to_le_bytes());
    for (dir, path, text) in changes {
        input.push(0);
        component(&mut input, dir.as_bytes());
        component(&mut input, path.as_bytes());
        component(&mut input, text.as_bytes());
    }
    input
}

fn ask(state: &[u8], tag: u8, name: &str, offset: u64) -> (u64, Vec<u8>) {
    let mut input = b"HIRSELWS\x02".to_vec();
    component(&mut input, state);
    input.push(tag);
    component(&mut input, name.as_bytes());
    input.extend(offset.to_le_bytes());
    input.extend(100u64.to_le_bytes());
    query(&input, CheckLibraryCaps::REGISTRY, &AtomicBool::new(false))
}

fn status(answer: &[u8]) -> (Vec<u8>, u8) {
    let mut r = Reader(answer);
    r.text().unwrap();
    r.text().unwrap();
    r.byte().unwrap();
    r.text().unwrap();
    let mut members = vec![];
    for _ in 0..r.count().unwrap() {
        r.text().unwrap();
        r.text().unwrap();
        members.push(r.byte().unwrap());
        r.text().unwrap();
        assert_eq!(r.take(12).unwrap(), [0; 12]);
    }
    (members, r.byte().unwrap())
}

#[test]
fn incremental_inventory_matches_fresh_and_invalidates_absence() {
    let temp = tempfile::tempdir().unwrap();
    let caps = Bounds {
        raw: 1 << 20,
        total: 4 << 20,
        packages: 8,
        output: 4 << 20,
    };
    let build = |frame: Vec<u8>, expected: &[&str]| {
        let mut work = vec![];
        let state = run_request(
            hirsel_compiler_id::IDENTITY,
            temp.path(),
            &caps,
            &frame,
            |dir| work.push(dir.to_owned()),
        )
        .unwrap();
        assert_eq!(work, expected);
        state
    };
    let lib = source_manifest("fixture.test/lib", "main", "lib");
    let other = manifest("fixture.test/extra", "main");
    let app = manifest("local/app", "main").replace(
        "dependencies: []",
        r#"dependencies: [("dep", Path(package: "fixture.test/lib", major: 1, path: "../lib", authority: []))]"#,
    );
    let source =
        "fn use_dep() -> u64 { let _ = \"é\"; dep.value() }\nfn other() -> u64 { use_dep() }";
    let independent = "pub fn unrelated() -> u64 { 7 }";
    let mut packages = vec![
        (
            "lib",
            vec![("hirsel.hcfg", lib.as_str()), ("main.hirsel", LIB_GOOD)],
        ),
        (
            "extra",
            vec![
                ("hirsel.hcfg", other.as_str()),
                ("main.hirsel", independent),
            ],
        ),
    ];
    let base = build(open(&packages), &["extra", "lib"]);
    let empty = ask(&base, 2, "value", 0);
    assert_eq!(empty.0, 0);
    assert_eq!(status(&empty.1), (vec![0, 0], 0));
    assert!(empty.1.ends_with(&[0; 5]));
    let missing = build(edit(&base, &[("app", "hirsel.hcfg", &app)]), &[]);
    assert_eq!(status(&ask(&missing, 2, "value", 0).1), (vec![2, 0, 0], 0));
    let derived = build(edit(&missing, &[("app", "main.hirsel", source)]), &["app"]);
    packages.push(("app", vec![("hirsel.hcfg", &app), ("main.hirsel", source)]));
    let fresh = build(open(&packages), &["app", "extra", "lib"]);
    assert_eq!(status(&ask(&derived, 2, "value", 0).1), (vec![0, 0, 0], 0));
    for (tag, name, offset) in [
        (0, "", 0),
        (1, "app/main.hirsel", source.find("value").unwrap() as u64),
        (2, "value", 0),
        (3, "value", 0),
        (4, "value", 0),
        (5, "value", 0),
    ] {
        let answer = ask(&derived, tag, name, offset);
        assert_eq!(answer.0, 0);
        assert_eq!(answer, ask(&fresh, tag, name, offset));
    }
    assert_eq!(
        ask(
            &derived,
            1,
            "app/main.hirsel",
            source.find('é').unwrap() as u64 + 1
        )
        .0,
        1
    );
    let empty_source = build(edit(&derived, &[("app", "main.hirsel", "")]), &["app"]);
    let no_users = ask(&empty_source, 2, "value", 0);
    assert_eq!(status(&no_users.1), (vec![0, 0, 0], 0));
    assert!(no_users.1.ends_with(&[0; 5]));
    assert_ne!(no_users.1, ask(&derived, 2, "value", 0).1);
    for (name, bad, good, work, coverage) in [
        (
            "main.hirsel",
            "fn broken() -> u64 { false }",
            source,
            &["app"][..],
            1,
        ),
        ("main.hirsel", "fn broken(", source, &["app"][..], 1),
        ("hirsel.hcfg", "pkg_v1.Package(", app.as_str(), &[][..], 2),
    ] {
        let broken = build(edit(&derived, &[("app", name, bad)]), work);
        assert_eq!(
            status(&ask(&broken, 2, "value", 0).1),
            (vec![coverage, 0, 0], 0)
        );
        let diagnostics = ask(&broken, 0, "", 0);
        assert_eq!(diagnostics.0, 0);
        assert!(
            diagnostics
                .1
                .windows(name.len())
                .any(|w| w == name.as_bytes())
        );
        let repaired = build(edit(&broken, &[("app", name, good)]), &["app"]);
        assert_eq!(repaired, fresh);
    }
    let ambiguous = build(
        edit(&derived, &[("extra", "main.hirsel", LIB_GOOD)]),
        &["extra"],
    );
    assert_eq!(status(&ask(&ambiguous, 2, "value", 0).1).1, 2);
    assert_eq!(status(&ask(&ambiguous, 2, "absent", 0).1).1, 1);
    let duplicate = open(&[("lib", vec![("main.hirsel", ""), ("main.hirsel", "")])]);
    let run = |caps: &Bounds, frame: &[u8]| {
        run_request(
            hirsel_compiler_id::IDENTITY,
            temp.path(),
            caps,
            frame,
            |_| panic!("unexpected check"),
        )
    };
    assert!(matches!(run(&caps, &duplicate), Err(Refusal::Rejected(_))));
    assert_eq!(
        run(&Bounds { raw: 1, ..caps }, &open(&packages)),
        Err(Refusal::Limit(Limit::Input))
    );
}

#[test]
fn test_membership_and_authority_evidence_are_explicit() {
    let dir = tempfile::tempdir().unwrap();
    let caps = Bounds {
        raw: 1 << 20,
        total: 4 << 20,
        packages: 8,
        output: 4 << 20,
    };
    let pkg = manifest("fixture.test/clock", "main").replace(
        "dependencies: []",
        r#"dependencies: [], tests: Some(Tests(sources: [("test.hirsel", "main")], root_limit: None, grants: [], runs: []))"#,
    );
    let source = "pub fn sample(_c: Clock) -> u64 { 42u64 }";
    let mut frame = open(&[(
        "clock",
        vec![
            ("hirsel.hcfg", &pkg),
            ("main.hirsel", source),
            ("test.hirsel", "fn consumer(c: Clock) -> u64 { sample(c) }"),
        ],
    )]);
    for include in [0u8, 1] {
        frame[9] = include;
        let state = run_request(
            hirsel_compiler_id::IDENTITY,
            dir.path(),
            &caps,
            &frame,
            |_| {},
        )
        .unwrap();
        let hits = ask(&state, 2, "sample", 0);
        assert_eq!(hits.0, 0);
        assert_eq!(
            status(&hits.1),
            (vec![0], 0),
            "{}",
            String::from_utf8_lossy(&hits.1)
        );
        assert_eq!(
            hits.1.windows(17).any(|p| p == b"clock/test.hirsel"),
            include == 1
        );
        let evidence = ask(&state, 5, "sample", 0);
        assert_eq!(evidence.0, 0);
        assert!(evidence.1.windows(5).any(|p| p == b"Clock"));
    }
}
