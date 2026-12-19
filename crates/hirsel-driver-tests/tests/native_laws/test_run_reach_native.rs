#[test]
fn package_reach_lists_unreached_sites_and_skips_test_source() {
    let law = PackageLaw::new();
    law.app("app", "dependencies: [], tests: Some(Tests(sources: [(\"laws.hirsel\", \"laws\")], root_limit: Some(67108864), grants: [], runs: [])),");
    law.write(
        "app/main.hirsel",
        "pub fn reached(n: u64) -> u64 {\n    assert(n < 10u64)\n    n\n}\n\npub fn unreached(n: u64) -> u64 {\n    assert(n == 5u64)\n    n\n}\n",
    );
    law.write(
        "app/laws.hirsel",
        "@test\nfn calls_reached() -> Result[(), ()] {\n    assert(main.reached(3u64) == 3u64)\n    Ok(())\n}\n",
    );
    let driver = hirsel_native_fixtures::ClosedTestDriver::install(&law);
    let json = PackageLaw::pass(driver.run(&law, &["test", "app", "--laws", "--json", "--rerun"]));
    let json = serde_json::from_str::<serde_json::Value>(&json).unwrap()["result"].take();
    assert_eq!(json["tests"][0]["reach"], 1, "{json}");
    assert_eq!(
        json["reach"],
        serde_json::json!({
            "package": "local/app@1",
            "tripwires": {"reached": 1, "total": 2},
            "sites": [
                {"site": "local/app@1/main/reached#assert1", "kind": "assert",
                 "definition": "local/app@1/main/reached", "file": "local/app@1/main.hirsel",
                 "line": 2, "col": 5, "tests": 1, "hits": 1, "fails": 0},
                {"site": "local/app@1/main/unreached#assert1", "kind": "assert",
                 "definition": "local/app@1/main/unreached", "file": "local/app@1/main.hirsel",
                 "line": 7, "col": 5, "tests": 0, "hits": 0, "fails": 0},
            ],
            "definitions": [{"definition": "local/app@1/main/unreached", "total": 1,
                             "unreached": ["local/app@1/main/unreached#assert1"]}],
            "reached_outside": [],
        })
    );
    let text = PackageLaw::pass(driver.run(&law, &["test", "app", "--laws"]));
    for line in [
        "pass cached local/app@1/laws/calls_reached none",
        "reach 1 tripwires",
        "reach  local/app@1  tripwires 1/2   1 definitions with unreached",
        "local/app@1/main/unreached  1 of 1 unreached",
        "local/app@1/main/unreached#assert1   local/app@1/main.hirsel:7:5",
    ] {
        assert!(
            text.lines().any(|actual| actual.trim() == line),
            "missing {line}:\n{text}"
        );
    }
}
