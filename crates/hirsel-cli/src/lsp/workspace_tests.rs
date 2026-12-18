use super::*;
use hirsel_compiler::workspace::{Reader, query};
use hirsel_compiler::{CheckLibraryCaps, Limit, Refusal};
use hirsel_compiler_worker::workspace::{Bounds, run_request};
use hirsel_core_driver::editor_cache::completion;
use std::sync::atomic::AtomicBool;

fn component(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u64).to_le_bytes());
    out.extend(bytes);
}

fn open(packages: &[(&str, Vec<(&str, &str)>)]) -> Vec<u8> {
    open_with_pin(packages, None)
}

fn open_with_pin(
    packages: &[(&str, Vec<(&str, &str)>)],
    pin: Option<(hirsel_pkg::package_content::Root, &[u8])>,
) -> Vec<u8> {
    let mut input = b"HIRSELWS\x00\x01".to_vec();
    component(&mut input, b"host");
    input.extend((packages.len() as u64 + u64::from(pin.is_some())).to_le_bytes());
    for (dir, files) in packages {
        component(&mut input, dir.as_bytes());
        input.extend((files.len() as u64).to_le_bytes());
        for (path, text) in files {
            component(&mut input, path.as_bytes());
            component(&mut input, text.as_bytes());
        }
    }
    if let Some((root, bytes)) = pin {
        component(
            &mut input,
            format!("@{}", hirsel_core_ids::ContentHash(root.0)).as_bytes(),
        );
        input.extend(1u64.to_le_bytes());
        component(&mut input, b"content");
        component(&mut input, bytes);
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
        assert_eq!(r.take(20).unwrap(), [0; 20]);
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
            &super::super::text::format,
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
    assert!(empty.1.ends_with(&[0; 9]));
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
    assert!(no_users.1.ends_with(&[0; 9]));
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
            &super::super::text::format,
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
            &super::super::text::format,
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

#[test]
fn inherited_workspace_edits_rebind_references_and_charge() {
    let temp = tempfile::tempdir().unwrap();
    let caps = Bounds {
        raw: 1 << 20,
        total: 4 << 20,
        packages: 8,
        output: 4 << 20,
    };
    let run = |input: Vec<u8>| {
        run_request(
            hirsel_compiler_id::IDENTITY,
            temp.path(),
            &caps,
            &input,
            &super::super::text::format,
            |_| {},
        )
        .unwrap()
    };
    let root = r#"pkg_v1.Workspace(members: ["app", "left", "right"], charge: Some(ChargeV1),
        dependencies: Some([("dep", Path(package: "fixture.test/left", major: 1, path: "left", authority: []))]))"#;
    let app = manifest("local/app", "main")
        .replace("ChargeV1", "WorkspaceCharge")
        .replace("dependencies: []", r#"dependencies: [("dep", Inherit)]"#);
    let left = source_manifest("fixture.test/left", "main", "left");
    let right = source_manifest("fixture.test/right", "main", "right");
    let fresh = |root: &str| {
        run(open(&[
            ("ws", vec![("hirsel.hcfg", root)]),
            (
                "ws/app",
                vec![
                    ("hirsel.hcfg", &app),
                    ("main.hirsel", "pub fn call() -> u64 { dep.value() }"),
                ],
            ),
            (
                "ws/left",
                vec![("hirsel.hcfg", &left), ("main.hirsel", LIB_GOOD)],
            ),
            (
                "ws/right",
                vec![("hirsel.hcfg", &right), ("main.hirsel", LIB_GOOD)],
            ),
        ]))
    };
    let before = fresh(root);
    let change = |text: &str| run(edit(&before, &[("ws", "hirsel.hcfg", text)]));
    let redirected = root
        .replace("fixture.test/left", "fixture.test/right")
        .replace("path: \"left\"", "path: \"right\"");
    let after = change(&redirected);
    assert_eq!(after, fresh(&redirected));
    for (state, target) in [
        (&before, "ws/left/main.hirsel"),
        (&after, "ws/right/main.hirsel"),
    ] {
        let (tag, result) = ask(state, 1, "ws/app/main.hirsel", 27);
        assert_eq!(tag, 0);
        assert_eq!(status(&result), (vec![0; 4], 0));
        assert!(result.windows(target.len()).any(|s| s == target.as_bytes()));
    }
    for (bad, expected) in [
        (root.replace("Some(ChargeV1)", "None"), "declares no charge"),
        (root.replace("\"dep\"", "\"other\""), "declares no dep"),
        (
            root.replace("path: \"left\"", "path: \"right\""),
            "binding mismatch",
        ),
        (
            root.replace("path: \"left\"", "path: \"../ws/left\""),
            "invalid member path",
        ),
        (root.replace("\"app\", ", ""), "not a member"),
    ] {
        let state = change(&bad);
        assert_eq!(status(&ask(&state, 2, "call", 0).1).0, [0, 2, 0, 0]);
        let (tag, result) = ask(&state, 0, "", 0);
        assert_eq!(tag, 0);
        assert!(
            result
                .windows(expected.len())
                .any(|s| s == expected.as_bytes()),
            "{expected}: {}",
            String::from_utf8_lossy(&result)
        );
        assert_eq!(run(edit(&state, &[("ws", "hirsel.hcfg", root)])), before);
    }
    let missing = change(&root.replace("\"app\", ", "\"absent\", \"app\", "));
    assert_eq!(status(&ask(&missing, 2, "call", 0).1).0, [2, 0, 0, 0]);
}

#[test]
fn workspace_requires_exact_pin_bytes_even_with_archive_locator() {
    use hirsel_pkg::package_content::PackageArchive;
    let temp = tempfile::tempdir().unwrap();
    let caps = Bounds {
        raw: 1 << 20,
        total: 4 << 20,
        packages: 8,
        output: 4 << 20,
    };
    let archive = temp.path().join("dep.hpkg");
    let expected = package_archive(temp.path(), &archive, LIB_GOOD);
    let read = || {
        PackageArchive::read(std::fs::File::open(&archive).unwrap(), false)
            .unwrap()
            .0
    };
    let correct = read();
    let wrong = package_archive(temp.path(), &archive, "pub fn value() -> u64 { 7u64 }");
    let other = read();
    std::fs::write(
        &archive,
        PackageArchive::encode(expected, &correct.entries, None).unwrap(),
    )
    .unwrap();
    let app = manifest("local/app", "main").replace("dependencies: []", &format!(
        r#"dependencies: [("dep", Published(package: "fixture.test/archive", major: 1, root: "{expected}", locator: Archive("dep.hpkg"), authority: []))]"#,
    ));
    let run = |pin: Option<(hirsel_pkg::package_content::Root, &[u8])>| {
        let frame = open_with_pin(
            &[(
                "app",
                vec![
                    ("hirsel.hcfg", &app),
                    ("main.hirsel", "pub fn call() -> u64 { dep.value() }"),
                ],
            )],
            pin,
        );
        run_request(
            hirsel_compiler_id::IDENTITY,
            temp.path(),
            &caps,
            &frame,
            &super::super::text::format,
            |_| {},
        )
        .unwrap()
    };
    let bytes = &correct.entries[&expected].encoded;
    let other_bytes = &other.entries[&wrong].encoded;
    let state = run(Some((expected, bytes)));
    assert_eq!(status(&ask(&state, 2, "value", 0).1), (vec![0, 0], 0));
    for (state, coverage, reason) in [
        (run(None), vec![2], "missing dependency"),
        (
            run(Some((wrong, other_bytes))),
            vec![0, 2],
            "binding mismatch",
        ),
        (
            run(Some((expected, other_bytes))),
            vec![2, 2],
            "invalid pinned content",
        ),
    ] {
        assert_eq!(status(&ask(&state, 2, "value", 0).1).0, coverage);
        let (tag, result) = ask(&state, 0, "", 0);
        assert_eq!(tag, 0);
        assert!(result.windows(reason.len()).any(|s| s == reason.as_bytes()));
    }
}

#[test]
fn workspace_shared_pin_closure_rechecks_edits_and_consumer_authority() {
    use hirsel_pkg::package_content::{Binding, Content, Id, Root, Source};
    let temp = tempfile::tempdir().unwrap();
    let caps = Bounds {
        raw: 1 << 20,
        total: 4 << 20,
        packages: 16,
        output: 4 << 20,
    };
    let id = |name: &str| Id {
        name: format!("fixture.test/{name}"),
        major: 1,
    };
    let pin = |name: &str, dependency: Option<Root>, text: &'static str| {
        let content = Content {
            id: id(name),
            version: hirsel_pkg::package_manifest::name::Version::parse("1.0.0").unwrap(),
            min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 6, 0),
            bindings: dependency
                .map(|root| BTreeMap::from([("leaf".into(), (id("leaf"), Binding::Exact(root)))]))
                .unwrap_or_default(),
            files: BTreeMap::from([(
                "lib.hirsel".into(),
                Source {
                    module: vec![name.into()],
                    bytes: text.into(),
                },
            )]),
            assets: Default::default(),
            comptime: Default::default(),
            foreign: Default::default(),
            extension: Default::default(),
        };
        content.inventory().unwrap().encode().unwrap()
    };
    let leaf = pin(
        "leaf",
        None,
        "pub fn now(c: Clock) -> u64 { host.wall_ms(c) }",
    );
    let left = pin(
        "left",
        Some(leaf.0),
        "pub fn read_left(c: Clock) -> u64 { leaf.now(c) }",
    );
    let right = pin(
        "right",
        Some(leaf.0),
        "pub fn read_right(c: Clock) -> u64 { leaf.now(c) }",
    );
    let app = |grant: &str| {
        manifest("local/app","main").replace("dependencies: []",&format!(
        r#"dependencies: [("left", Published(package: "fixture.test/left", major: 1, root: "{}", locator: Store, authority: [{grant}])), ("right", Published(package: "fixture.test/right", major: 1, root: "{}", locator: Store, authority: [Clock]))], tests: Some(Tests(sources: [("test.hirsel", "main")], root_limit: None, grants: [], runs: []))"#,left.0,right.0
    ))
    };
    let source = "pub fn sample(c: Clock) -> u64 { left.read_left(c) }";
    let test = "fn verify(c: Clock) -> u64 { right.read_right(c) }";
    let frame = |grant: &str, text: &str, bytes: &[u8]| {
        let mut frame = open(&[(
            "0app",
            vec![
                ("hirsel.hcfg", &app(grant)),
                ("main.hirsel", text),
                ("test.hirsel", test),
            ],
        )]);
        let at = 10 + 8 + "host".len();
        frame[at..at + 8].copy_from_slice(&4u64.to_le_bytes());
        for (root, content) in [(leaf.0, bytes), (left.0, &left.1), (right.0, &right.1)] {
            component(
                &mut frame,
                format!("@{}", hirsel_core_ids::ContentHash(root.0)).as_bytes(),
            );
            frame.extend(1u64.to_le_bytes());
            component(&mut frame, b"content");
            component(&mut frame, content);
        }
        frame
    };
    let run = |input: Vec<u8>| {
        let mut checked = Vec::new();
        let state = run_request(
            hirsel_compiler_id::IDENTITY,
            temp.path(),
            &caps,
            &input,
            &super::super::text::format,
            |dir| checked.push(dir.to_owned()),
        )
        .unwrap();
        (state, checked)
    };
    let (state, checked) = run(frame("Clock", source, &leaf.1));
    // The consumer sorts first in the inventory. Its check must have
    // prepared the shared leaf once, before either parent and the consumer.
    assert_eq!(checked.len(), 4, "{checked:?}");
    assert_eq!(
        checked[0],
        format!("@{}", hirsel_core_ids::ContentHash(leaf.0.0))
    );
    assert_eq!(checked[3], "0app");
    assert_eq!(
        checked
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        4
    );
    let refs = ask(&state, 2, "now", 0);
    assert_eq!(status(&refs.1), (vec![0; 4], 0));
    for root in [left.0, right.0] {
        let path = format!(
            "@{}/sources/lib.hirsel",
            hirsel_core_ids::ContentHash(root.0)
        );
        assert!(refs.1.windows(path.len()).any(|p| p == path.as_bytes()));
    }
    let evidence = |state: &[u8]| {
        ask(state, 5, "sample", 0)
            .1
            .windows(5)
            .any(|p| p == b"Clock")
    };
    assert!(evidence(&state));
    assert!(
        ask(&state, 2, "read_right", 0)
            .1
            .windows(16)
            .any(|p| p == b"0app/test.hirsel")
    );
    assert!(run(edit(&state, &[])).1.is_empty());
    let reduced = run(edit(&state, &[("0app", "hirsel.hcfg", &app(""))])).0;
    assert_eq!(reduced, run(frame("", source, &leaf.1)).0);
    assert!(!evidence(&reduced));
    let changed = "pub fn sample(c: Clock) -> u64 { right.read_right(c) }";
    let revised = run(edit(&state, &[("0app", "main.hirsel", changed)])).0;
    assert_ne!(state, revised);
    assert_eq!(revised, run(frame("Clock", changed, &leaf.1)).0);
    // Two new consumers of the same ordered layers in a single open.
    // Reusing the directory must not carry a previous consumer's ceiling.
    let shared = run(edit(
        &state,
        &[
            (
                "one",
                "hirsel.hcfg",
                &app("").replace("local/app", "local/one"),
            ),
            ("one", "main.hirsel", &source.replace("sample", "denied")),
            ("one", "test.hirsel", test),
            (
                "two",
                "hirsel.hcfg",
                &app("Clock").replace("local/app", "local/two"),
            ),
            ("two", "main.hirsel", &source.replace("sample", "allowed")),
            ("two", "test.hirsel", test),
        ],
    ))
    .0;
    for (name, granted) in [("denied", false), ("allowed", true)] {
        let (tag, result) = ask(&shared, 5, name, 0);
        assert_eq!(tag, 0);
        assert_eq!(status(&result), (vec![0; 6], 0));
        assert_eq!(result.windows(5).any(|p| p == b"Clock"), granted);
    }
    let mut invalid = edit(&state, &[]);
    invalid.truncate(invalid.len() - 8);
    invalid.extend(1u64.to_le_bytes());
    invalid.push(0);
    component(
        &mut invalid,
        format!("@{}", hirsel_core_ids::ContentHash(leaf.0.0)).as_bytes(),
    );
    component(&mut invalid, b"content");
    component(&mut invalid, &right.1);
    let broken = run(invalid).0;
    assert_eq!(broken, run(frame("Clock", source, &right.1)).0);
    assert_eq!(status(&ask(&broken, 2, "now", 0).1).0, [2; 4]);
}

type Row = (String, Option<String>, Option<String>, u64, u64);

fn complete_at(
    state: &[u8],
    path: &str,
    offset: u64,
    work: &mut Vec<String>,
) -> (Vec<u8>, Vec<Row>) {
    let (tag, members, rows) = complete_within(state, path, offset, 1 << 16, work);
    assert_eq!(tag, 0);
    (members, rows)
}

fn complete_within(
    state: &[u8],
    path: &str,
    offset: u64,
    max_rows: u64,
    work: &mut Vec<String>,
) -> (u64, Vec<u8>, Vec<Row>) {
    let temp = tempfile::tempdir().unwrap();
    let caps = Bounds {
        raw: 1 << 20,
        total: 4 << 20,
        packages: 8,
        output: 4 << 20,
    };
    let mut input = b"HIRSELWS\x03".to_vec();
    component(&mut input, state);
    input.push(6);
    component(&mut input, path.as_bytes());
    input.extend(offset.to_le_bytes());
    input.extend(max_rows.to_le_bytes());
    let (tag, answer) = hirsel_compiler::workspace::complete(
        &input,
        CheckLibraryCaps::REGISTRY,
        &AtomicBool::new(false),
        || {
            let rows = run_request(
                hirsel_compiler_id::IDENTITY,
                temp.path(),
                &caps,
                &input,
                &super::super::text::format,
                |dir| work.push(dir.to_owned()),
            )
            .unwrap();
            (0, rows)
        },
    );
    if tag != 0 {
        return (tag, vec![], vec![]);
    }
    let (members, resolution) = status(&answer);
    assert_eq!(resolution, 0);
    let mut r = Reader(answer.as_slice());
    r.text().unwrap();
    r.text().unwrap();
    r.byte().unwrap();
    r.text().unwrap();
    for _ in 0..r.count().unwrap() {
        r.text().unwrap();
        r.text().unwrap();
        r.byte().unwrap();
        r.text().unwrap();
        r.take(20).unwrap();
    }
    assert_eq!(r.take(7).unwrap(), [0; 7]);
    let optional =
        |r: &mut Reader<'_>| (r.byte().unwrap() != 0).then(|| r.text().unwrap().to_owned());
    let mut spans = vec![];
    let candidates: Vec<_> = (0..r.count().unwrap())
        .map(|_| {
            let label = r.text().unwrap().to_owned();
            let role = match r.text().unwrap() {
                "local" => "local",
                "function" => "function",
                "constant" => "constant",
                "type" => "type",
                "module" => "module",
                "variant" => "variant",
                "field" => "field",
                other => panic!("role {other}"),
            };
            let imported = r.byte().unwrap() != 0;
            let detail = optional(&mut r);
            let documentation = optional(&mut r);
            spans.push((r.count().unwrap() as u64, r.count().unwrap() as u64));
            completion::Suggestion {
                label,
                role,
                imported,
                detail,
                documentation,
            }
        })
        .collect();
    r.finish().unwrap();
    let rows = completion::select(&candidates, &super::super::text::format)
        .unwrap()
        .into_iter()
        .map(|(index, _, _)| {
            let row = &candidates[index];
            let (start, end) = spans[index];
            (
                row.label.clone(),
                row.detail.clone(),
                row.documentation.clone(),
                start,
                end,
            )
        })
        .collect();
    (0, members, rows)
}

#[test]
fn workspace_completion_matches_editor_at_same_offset() {
    use super::super::text::{Document, Encoding, Position, Text};
    use super::super::workspace::{EditorInputs, EditorSession};

    let driver = driver();
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().canonicalize().unwrap().join("ws");
    let caps = Bounds {
        raw: 1 << 20,
        total: 4 << 20,
        packages: 8,
        output: 4 << 20,
    };
    let workspace = r#"pkg_v1.Workspace(members: ["app", "lib"])"#;
    let lib = source_manifest("fixture.test/lib", "main", "lib");
    let app = manifest("local/app", "main").replace(
        "dependencies: []",
        r#"dependencies: [("dep", Path(package: "fixture.test/lib", major: 1, path: "../lib", authority: []))]"#,
    );
    let library = "/// The result.\npub fn value() -> u64 { 1u64 }\npub fn other() -> u64 { 2u64 }";
    let start = "fn read(n: u64) -> u64 { n }";
    write(&root.join("hirsel.hcfg"), workspace);
    write(&root.join("app/hirsel.hcfg"), &app);
    write(&root.join("lib/hirsel.hcfg"), &lib);
    write(&root.join("app/main.hirsel"), start);
    write(&root.join("lib/main.hirsel"), library);
    cli(&driver, &root, &root, &["lock"], 0);
    let run = |frame: Vec<u8>| {
        let temp = tempfile::tempdir().unwrap();
        run_request(
            hirsel_compiler_id::IDENTITY,
            temp.path(),
            &caps,
            &frame,
            &super::super::text::format,
            |_| {},
        )
        .unwrap()
    };
    let mut state = run(open(&[
        ("ws", vec![("hirsel.hcfg", workspace)]),
        (
            "ws/app",
            vec![("hirsel.hcfg", &app), ("main.hirsel", start)],
        ),
        (
            "ws/lib",
            vec![("hirsel.hcfg", &lib), ("main.hirsel", library)],
        ),
    ]));
    let mut session = EditorSession::new(hirsel_compiler_id::IDENTITY);
    let app_path = root.join("app/main.hirsel");
    let lib_path = root.join("lib/main.hirsel");
    let mut lib_text = library.to_owned();
    for (generation, (source, cursor, library_edit, coverage, expected, absent)) in [
        (
            "fn read(n: u64) -> u64 { dep.val }",
            "dep.val",
            None,
            1,
            &["value"][..],
            &[][..],
        ),
        ("fn read(n: u64) -> u64 { n }", "n", None, 0, &["n"][..], &[][..]),
        ("fn read(n: u64) -> bool { n }", "n", None, 1, &["n"][..], &[][..]),
        (
            "type Point { x: u64, y: u64 }\nfn read(point: Point) -> u64 { point. }",
            "point.",
            None,
            1,
            &["x", "y"][..],
            &[][..],
        ),
        (
            "fn read(n: u64) -> u64 { dep.val }",
            "dep.val",
            Some("pub fn other() -> u64 { 2u64 }"),
            1,
            &[][..],
            &[][..],
        ),
        (
            "fn read(n: u64) -> u64 {\n    let m = n\n\n    m\n}",
            "= n\n",
            None,
            0,
            &["n", "m"][..],
            &[][..],
        ),
        ("fn read(n: u64) -> u64 {\n    n\n}", "{\n", None, 0, &["n"][..], &[][..]),
        (
            "fn read(n: u64) -> u64 {\n    if n > 1u64 {\n        let inner = n\n    }\n\n    n\n}",
            "}\n",
            None,
            0,
            &["n"][..],
            &["inner"][..],
        ),
        ("fn read(n: u64) -> u64 {\n    return n\n}", "return", None, 0, &[][..], &["n"][..]),
        ("fn read(n: u64) -> u64 { 1u64 }", "{ ", None, 0, &[][..], &["n"][..]),
        ("fn read[T](n: T, m: T) -> u64 { 1u64 }", "m: ", None, 0, &["T"][..], &["n"][..]),
        (
            "type Shape = Dot(u64) | Line(u64)\nfn read(n: Shape) -> u64 {\n    match n {\n        Dot(v) => v,\n        Line(w) => w,\n    }\n}",
            "v,\n        ",
            None,
            0,
            &[][..],
            &["n", "v"][..],
        ),
        (
            "type Shape = Dot(u64) | Line(u64)\nfn read(n: Shape) -> u64 {\n    match n {\n        Dot(v) => v,\n        Line(w) => w,\n    }\n}",
            "Dot(v) => ",
            None,
            0,
            &["v", "n"][..],
            &["w"][..],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut changes = vec![("ws/app", "main.hirsel", source)];
        if let Some(text) = library_edit {
            lib_text = text.to_owned();
            changes.push(("ws/lib", "main.hirsel", text));
        }
        state = run(edit(&state, &changes));
        let offset = source.rfind(cursor).unwrap() + cursor.len();
        let mut work = vec![];
        let (members, rows) = complete_at(&state, "ws/app/main.hirsel", offset as u64, &mut work);
        assert_eq!(members, [0, coverage, 0], "{source}");
        assert_eq!(work, ["ws/app"]);
        let labels: Vec<_> = rows.iter().map(|row| row.0.as_str()).collect();
        for label in expected {
            assert!(labels.contains(label), "{source}: {labels:?}");
        }
        for label in absent {
            assert!(!labels.contains(label), "{source}: {labels:?}");
        }
        if library_edit.is_some() {
            assert!(!labels.contains(&"value"), "{labels:?}");
        }
        let fresh = run(open(&[
            ("ws", vec![("hirsel.hcfg", workspace)]),
            (
                "ws/app",
                vec![("hirsel.hcfg", &app), ("main.hirsel", source)],
            ),
            (
                "ws/lib",
                vec![("hirsel.hcfg", &lib), ("main.hirsel", &lib_text)],
            ),
        ]));
        assert_eq!(
            complete_at(&fresh, "ws/app/main.hirsel", offset as u64, &mut vec![]).1,
            rows
        );

        let generation = generation as u64 + 1;
        let snapshot = session.check(
            EditorInputs {
                generation,
                overlay: BTreeMap::from([
                    (
                        app_path.clone(),
                        Document::open(file_uri(&app_path), generation as i64, source.to_owned()),
                    ),
                    (
                        lib_path.clone(),
                        Document::open(file_uri(&lib_path), generation as i64, lib_text.clone()),
                    ),
                ]),
                ..EditorInputs::default()
            },
            || false,
        );
        let text = Text::new(source.as_bytes().to_vec().into());
        let position: Position =
            serde_json::from_value(text.position(offset as u32, Encoding::Utf8).unwrap()).unwrap();
        let editor = snapshot
            .complete(&app_path, position, Encoding::Utf8)
            .unwrap_or_else(|| json!([]));
        let editor: Vec<Row> = editor
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                let range = &item["textEdit"]["range"];
                let at = |p: &Value| {
                    text.offset(serde_json::from_value(p.clone()).unwrap(), Encoding::Utf8)
                        .unwrap() as u64
                };
                (
                    item["label"].as_str().unwrap().to_owned(),
                    item["detail"].as_str().map(str::to_owned),
                    item["documentation"]["value"].as_str().map(str::to_owned),
                    at(&range["start"]),
                    at(&range["end"]),
                )
            })
            .collect();
        assert_eq!(rows, editor, "{source}");
    }
    let shadowed = "fn x() -> u64 { 1u64 }\nfn read(x: u64) -> u64 { x }";
    state = run(edit(&state, &[("ws/app", "main.hirsel", shadowed)]));
    let offset = shadowed.len() as u64 - 2;
    let (tag, _, rows) = complete_within(&state, "ws/app/main.hirsel", offset, 1, &mut vec![]);
    assert_eq!(tag, 0);
    assert_eq!(
        rows,
        [(
            "x".to_owned(),
            Some("u64".to_owned()),
            None,
            offset - 1,
            offset
        )]
    );
    let (tag, _, _) = complete_within(&state, "ws/app/main.hirsel", offset, 0, &mut vec![]);
    assert_eq!(tag, 7);
}
