use hirsel_native_fixtures::PackageLaw;
use serde_json::Value;

mod rounds {
    use super::super::*;
    use hirsel_core_driver::{Applicability, DiagnosticKind, Edit, Fix, RefusalCode, SourceSite};
    use hirsel_envelope::{Span, Verified};
    use std::os::unix::fs::MetadataExt;

    fn row(
        rule: &str,
        module: &str,
        span: (u32, u32),
        fix: Option<(Applicability, Vec<Edit>)>,
    ) -> Diagnostic {
        let mut diag = Diagnostic::error(DiagnosticKind::Refusal, RefusalCode::CheckRefused, rule);
        diag.rule = Some(rule.to_owned());
        diag.primary = Some(SourceSite {
            module: module.into(),
            span: Span {
                start: span.0,
                end: span.1,
            },
            line: None,
            column: None,
            end_line: None,
            end_column: None,
            line_text: None,
        });
        if let Some((applicability, edits)) = fix {
            diag.fixes.push(Fix {
                verified: None,
                applicability,
                edits,
                signature: None,
            });
        }
        diag
    }

    fn edit(module: &str, start: u32, old: &str, text: &str) -> Edit {
        Edit {
            module: module.into(),
            span: Span {
                start,
                end: start + old.len() as u32,
            },
            line: None,
            column: None,
            end_line: None,
            end_column: None,
            old: old.into(),
            text: text.into(),
        }
    }

    fn files(dir: &Path, files: &[(&str, &str)]) -> BTreeMap<String, (PathBuf, Vec<u8>)> {
        files
            .iter()
            .map(|(module, text)| {
                let path = dir.join(module);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, text).unwrap();
                ((*module).to_owned(), (path, text.as_bytes().to_vec()))
            })
            .collect()
    }

    fn read(path: &Path) -> String {
        String::from_utf8(std::fs::read(path).unwrap()).unwrap()
    }

    fn safe() -> Admit {
        Admit::default()
    }

    /// Round 1 fixes `a.hirsel`; round 2's candidate writes `broken` into
    /// `b.hirsel` and its check reports a new diagnostic in `a.hirsel`.
    #[test]
    fn a_rejected_round_is_never_written_and_the_round_before_stays() {
        let mut reports = Vec::new();
        for dry_run in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let files = files(
                dir.path(),
                &[("a.hirsel", "old tail"), ("b.hirsel", "other")],
            );
            let (a, b) = (files["a.hirsel"].0.clone(), files["b.hirsel"].0.clone());
            let b_inode = std::fs::metadata(&b).unwrap().ino();
            let mut bad = row(
                "LANG-11",
                "a.hirsel",
                (4, 8),
                Some((
                    Applicability::Maybe,
                    vec![edit("b.hirsel", 0, "other", "broken")],
                )),
            );
            bad.fixes[0].verified = Some(Verified {
                answered: false,
                introduced: vec![],
            });
            let mut good = row(
                "LANG-7",
                "a.hirsel",
                (0, 3),
                Some((
                    Applicability::Maybe,
                    vec![edit("a.hirsel", 0, "old", "kept")],
                )),
            );
            good.fixes[0].verified = Some(Verified {
                answered: true,
                introduced: vec![],
            });
            let mut moved = bad.clone();
            moved.primary.as_mut().unwrap().span = Span { start: 5, end: 9 };
            let mut run = Run::new(
                Admit {
                    maybe: true,
                    placeholder: false,
                },
                dry_run,
            );
            let mut writes = Vec::new();
            let tree = run
                .settle(
                    Tree {
                        state: (),
                        rows: vec![bad, good],
                        files,
                    },
                    |(), texts| {
                        let mut rows = vec![moved.clone()];
                        if texts.get("b.hirsel").is_some_and(|text| text == b"broken") {
                            rows.push(row("LANG-11", "a.hirsel", (0, 3), None));
                        }
                        Some(((), rows))
                    },
                    |path, bytes| {
                        writes.push((path.to_owned(), bytes.to_vec()));
                        hirsel_pkg::fs::atomic_write(path, bytes)
                    },
                )
                .unwrap();
            assert_eq!(read(&b), "other");
            assert_eq!(std::fs::metadata(&b).unwrap().ino(), b_inode);
            if dry_run {
                assert!(writes.is_empty());
                assert_eq!(read(&a), "old tail");
            } else {
                assert_eq!(writes, [(a.clone(), b"kept tail".to_vec())]);
                assert_eq!(read(&a), "kept tail");
            }
            assert_eq!(tree.files["a.hirsel"].1, b"kept tail");
            assert_eq!(tree.files["b.hirsel"].1, b"other");
            assert_eq!(tree.rows, [moved]);
            reports.push(serde_json::to_value(&run.report).unwrap());
        }
        assert_eq!(reports[0], reports[1]);
        let report = &reports[0];
        assert_eq!(report["rounds"], 1);
        assert_eq!(report["converged"], false);
        assert_eq!(report["applied"].as_array().unwrap().len(), 1);
        assert_eq!(report["applied"][0]["rule"], "LANG-7");
        assert_eq!(
            report["refused"],
            serde_json::json!([{
                "rule": "LANG-11",
                "module": "a.hirsel",
                "span": {"start": 5, "end": 9},
                "reason": "introduced",
            }])
        );
        assert_eq!(
            report["rejected"],
            serde_json::json!({
                "round": 2,
                "reason": "introduced",
                "introduced": {
                    "rule": "LANG-11",
                    "message": "LANG-11",
                    "module": "a.hirsel",
                    "span": {"start": 0, "end": 3},
                },
                "fixes": [{
                    "round": 2,
                    "rule": "LANG-11",
                    "module": "a.hirsel",
                    "span": {"start": 5, "end": 9},
                    "applicability": "maybe",
                    "edits": [serde_json::to_value(edit("b.hirsel", 0, "other", "broken")).unwrap()],
                }],
                "candidates": [{
                    "module": "b.hirsel",
                    "sha256": "f526795c95399cea27c055c842c3d6ab018ed0fa4f66f701c28ab22dec28237b",
                }],
            })
        );
    }

    /// Each fix adds the same helper definition; either alone is clean (the
    /// other name stays unresolved), both together define it twice.
    #[test]
    fn safe_fixes_that_conflict_only_together_are_refused_unwritten() {
        let source = "fn f() -> u64 { missing }\nfn h() -> u64 { absent }\n";
        let helper = "fn helper() -> u64 { 0u64 }\n";
        let missing = source.find("missing").unwrap() as u32;
        let absent = source.find("absent").unwrap() as u32;
        let x = row(
            "NAME-1",
            "m.hirsel",
            (missing, missing + 7),
            Some((
                Applicability::Safe,
                vec![
                    edit("m.hirsel", missing, "missing", "helper()"),
                    edit("m.hirsel", source.len() as u32, "", helper),
                ],
            )),
        );
        let y = row(
            "NAME-1",
            "m.hirsel",
            (absent, absent + 6),
            Some((
                Applicability::Safe,
                vec![
                    edit("m.hirsel", 0, "", helper),
                    edit("m.hirsel", absent, "absent", "helper()"),
                ],
            )),
        );
        let check = |(): &(), texts: &BTreeMap<String, Vec<u8>>| {
            let text = String::from_utf8(texts["m.hirsel"].clone()).unwrap();
            let mut rows = Vec::new();
            for (at, _) in text.match_indices(helper).skip(1) {
                rows.push(row(
                    "NAME-2",
                    "m.hirsel",
                    (at as u32 + 3, at as u32 + 9),
                    None,
                ));
            }
            for name in ["missing", "absent"] {
                if let Some(at) = text.find(name) {
                    rows.push(row(
                        "NAME-1",
                        "m.hirsel",
                        (at as u32, (at + name.len()) as u32),
                        None,
                    ));
                }
            }
            Some(((), rows))
        };
        for alone in [&x, &y] {
            let dir = tempfile::tempdir().unwrap();
            let mut run = Run::new(safe(), false);
            run.settle(
                Tree {
                    state: (),
                    rows: [&x, &y]
                        .map(|row| {
                            let mut row = row.clone();
                            if row != *alone {
                                row.fixes.clear();
                            }
                            row
                        })
                        .into(),
                    files: files(dir.path(), &[("m.hirsel", source)]),
                },
                check,
                hirsel_pkg::fs::atomic_write,
            )
            .unwrap();
            assert_eq!(run.report.rounds, 1);
            assert!(run.report.rejected.is_none());
        }
        let dir = tempfile::tempdir().unwrap();
        let mut run = Run::new(safe(), false);
        let tree = run
            .settle(
                Tree {
                    state: (),
                    rows: vec![x, y],
                    files: files(dir.path(), &[("m.hirsel", source)]),
                },
                check,
                |path, _| panic!("wrote {}", path.display()),
            )
            .unwrap();
        assert_eq!(read(&tree.files["m.hirsel"].0), source);
        assert_eq!(run.report.rounds, 0);
        let rejected = run.report.rejected.as_ref().unwrap();
        assert_eq!(rejected.reason, Reason::Introduced);
        assert_eq!(rejected.fixes.len(), 2);
        assert_eq!(
            rejected.introduced.as_ref().unwrap().rule.as_deref(),
            Some("NAME-2")
        );
    }

    fn renames(names: &[(&str, &str, &str)]) -> Vec<Diagnostic> {
        names
            .iter()
            .map(|(module, old, text)| {
                row(
                    "NAME-1",
                    module,
                    (0, old.len() as u32),
                    Some((Applicability::Safe, vec![edit(module, 0, old, text)])),
                )
            })
            .collect()
    }

    /// The manifest goes stale like any source: a grant edit is checked
    /// against the bytes captured once, and is not written over a manifest
    /// edited since.
    #[test]
    fn a_file_changed_while_its_round_was_checked_keeps_its_bytes_and_the_round_writes_nothing() {
        for stale in ["b.hirsel", MANIFEST] {
            let dir = tempfile::tempdir().unwrap();
            let files = files(dir.path(), &[("a.hirsel", "one"), (stale, "two")]);
            let (a, b) = (files["a.hirsel"].0.clone(), files[stale].0.clone());
            let mut run = Run::new(safe(), false);
            run.settle(
                Tree {
                    state: (),
                    rows: renames(&[("a.hirsel", "one", "uno"), (stale, "two", "dos")]),
                    files,
                },
                |(), _| {
                    std::fs::write(&b, "concurrent").unwrap();
                    Some(((), Vec::new()))
                },
                |path, _| panic!("wrote {}", path.display()),
            )
            .unwrap();
            assert_eq!(read(&a), "one");
            assert_eq!(read(&b), "concurrent");
            assert_eq!(run.report.rounds, 0);
            assert_eq!(run.report.rejected.as_ref().unwrap().reason, Reason::Stale);
        }
    }

    #[test]
    fn a_round_whose_check_cannot_decide_is_refused_unwritten() {
        let dir = tempfile::tempdir().unwrap();
        let files = files(dir.path(), &[("a.hirsel", "one")]);
        let a = files["a.hirsel"].0.clone();
        let mut run = Run::new(safe(), false);
        run.settle(
            Tree {
                state: (),
                rows: renames(&[("a.hirsel", "one", "uno")]),
                files,
            },
            |(), _| None,
            |path, _| panic!("wrote {}", path.display()),
        )
        .unwrap();
        assert_eq!(read(&a), "one");
        assert_eq!(
            run.report.rejected.as_ref().unwrap().reason,
            Reason::Inconclusive
        );
        assert!(!run.report.converged);
    }

    #[test]
    fn a_failed_write_restores_the_files_its_round_wrote() {
        for third_party in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let files = files(dir.path(), &[("a.hirsel", "one"), ("z/b.hirsel", "two")]);
            let a = files["a.hirsel"].0.clone();
            let mut run = Run::new(safe(), false);
            let error = run
                .settle(
                    Tree {
                        state: (),
                        rows: renames(&[("a.hirsel", "one", "uno"), ("z/b.hirsel", "two", "dos")]),
                        files,
                    },
                    |(), _| Some(((), Vec::new())),
                    |path, bytes| {
                        if path == a {
                            return hirsel_pkg::fs::atomic_write(path, bytes);
                        }
                        if third_party {
                            std::fs::write(&a, "edited").unwrap();
                        }
                        Err(WriteError {
                            error: io::Error::other("no space left"),
                            renamed: false,
                        })
                    },
                )
                .err()
                .unwrap()
                .to_string();
            if third_party {
                assert!(
                    error.contains("changed after hirsel fix wrote it"),
                    "{error}"
                );
                assert_eq!(read(&a), "edited");
            } else {
                assert_eq!(error, "no space left");
                assert_eq!(read(&a), "one");
            }
            assert_eq!(read(&dir.path().join("z/b.hirsel")), "two");
        }
    }

    /// A write that fails after its rename put the new bytes in place, for
    /// example at the directory barrier, is restored with the files written
    /// before it, whether it is the round's first file or a later one. A
    /// write that fails before its rename leaves its file to whoever else
    /// wrote it, and a published file edited since is still refused.
    #[test]
    fn a_write_that_fails_after_its_rename_is_restored_with_the_round() {
        // (failing file, renamed, file another writer edits at the failure, a, b)
        let cases = [
            ("a", true, None, "one", "two"),
            ("b", true, None, "one", "two"),
            ("b", false, Some("b"), "one", "edited"),
            ("b", true, Some("b"), "one", "edited"),
            ("a", true, Some("a"), "edited", "two"),
        ];
        for (failing, renamed, edited, a_left, b_left) in cases {
            let dir = tempfile::tempdir().unwrap();
            let files = files(dir.path(), &[("a.hirsel", "one"), ("b.hirsel", "two")]);
            let (a, b) = (files["a.hirsel"].0.clone(), files["b.hirsel"].0.clone());
            let path = |name: &str| dir.path().join(format!("{name}.hirsel"));
            let mut run = Run::new(safe(), false);
            let left = run
                .settle(
                    Tree {
                        state: (),
                        rows: renames(&[("a.hirsel", "one", "uno"), ("b.hirsel", "two", "dos")]),
                        files,
                    },
                    |(), _| Some(((), Vec::new())),
                    |target, bytes| {
                        if target != path(failing) {
                            return hirsel_pkg::fs::atomic_write(target, bytes);
                        }
                        if renamed {
                            hirsel_pkg::fs::atomic_write(target, bytes)?;
                        }
                        if let Some(name) = edited {
                            std::fs::write(path(name), "edited").unwrap();
                        }
                        Err(WriteError {
                            error: io::Error::other("barrier failed"),
                            renamed,
                        })
                    },
                )
                .err()
                .unwrap()
                .to_string();
            let case = (failing, renamed, edited);
            let error = match edited.filter(|_| renamed) {
                Some(name) => {
                    let path = path(name);
                    let path = path.display();
                    format!("{path}: barrier failed; then {path} changed after hirsel fix wrote it")
                }
                None => "barrier failed".to_owned(),
            };
            assert_eq!(left, error, "{case:?}");
            assert_eq!(
                (read(&a), read(&b)),
                (a_left.into(), b_left.into()),
                "{case:?}"
            );
        }
    }
}

/// The final check reads the files the run wrote back from disk. An edit
/// made there after the write that introduces a diagnostic is kept, and the
/// run reports that it did not converge; without the edit the run converges.
#[test]
fn the_final_check_of_written_files_reports_an_edit_made_since() {
    use super::{Admit, Run, warm_check};
    use hirsel_core_driver::{CheckRequest, Driver, Meter, SourceFiles};
    let source = "fn eat(take xs: List[u64]) {}\nfn owned(take ys: List[u64]) { eat(mut ys) }\n";
    let fixed = source.replace("eat(mut ys)", "eat(take ys)");
    let edited = format!("{fixed}fn bad() -> u64 {{ missing }}\n");
    for edit in [false, true] {
        let law = PackageLaw::new();
        law.app("app", "");
        law.write("app/main.hirsel", source);
        let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
        let mut meter = Meter::new(false);
        let mut run = Run::new(
            Admit {
                maybe: true,
                placeholder: false,
            },
            false,
        );
        let mut round = |run: &mut Run, driver: &mut Driver| {
            let request =
                CheckRequest::program(&law.path("app"), &law.libraries, &law.path("store"))
                    .and_then(|mut request| request.capture_sources().map(|()| request));
            let captured = run.capture(&request);
            let mut sources = SourceFiles::of(request.as_ref().unwrap(), Default::default());
            let mut checked = request.and_then(|request| warm_check(driver, request, &mut meter));
            run.after(&mut checked, &mut sources, true, (driver, captured))
                .unwrap()
        };
        assert!(round(&mut run, &mut driver));
        let main = law.path("app/main.hirsel");
        assert_eq!(std::fs::read_to_string(&main).unwrap(), fixed);
        if edit {
            std::fs::write(&main, &edited).unwrap();
        }
        assert!(!round(&mut run, &mut driver));
        let left = std::fs::read_to_string(&main).unwrap();
        assert_eq!(&left, if edit { &edited } else { &fixed });
        assert_eq!(run.report.rounds, 1);
        assert_eq!(run.report.converged, !edit, "{:?}", run.terminal);
        let missing = run.terminal.iter().any(|row| {
            row.primary.as_ref().is_some_and(|site| {
                let span = site.span.start as usize..site.span.end as usize;
                left.get(span) == Some("missing")
            })
        });
        assert_eq!(missing, edit, "{:?}", run.terminal);
    }
}

const GRANTS_MANIFEST: &str = r#"sources: [("main.hirsel", "main")], dependencies: [],
    program: Some(Program(grants: Some([]))),
    tests: Some(Tests(
        sources: [("tests.hirsel", "tests")],
        root_limit: Some(1048576),
        grants: [],
        runs: [
            ("local/app@1/tests/ticks", TestRun(grant_change: Some(ReplaceAll([])))),
            ("local/app@1/tests/other", TestRun(grant_change: Some(ReplaceAll([Stdout])))),
        ],
    )),"#;

fn grants_law() -> PackageLaw {
    let law = PackageLaw::new();
    law.manifest("app", "local/app", "1.0.0", GRANTS_MANIFEST);
    law.write(
        "app/main.hirsel",
        "pub fn main(a: Args, c: Clock, r: Random) -> Result[(), Exit] { Ok(()) }\n",
    );
    law.write(
        "app/tests.hirsel",
        "@test\nfn ticks(c: Clock) -> Result[(), ()] { Ok(()) }\n\
         @test\nfn other(o: Stdout) -> Result[(), ()] { Ok(()) }\n\
         @test\nfn plain(c: Clock) -> Result[(), ()] { Ok(()) }\n",
    );
    law
}

fn fix(law: &PackageLaw, extra: &[&str]) -> String {
    let libraries = law.libraries.to_str().unwrap();
    let mut args = vec!["fix", "app", "--libraries", libraries];
    args.extend(extra);
    PackageLaw::pass(law.run(&args))
}

/// Two missing program grants share one insertion site, so the second is
/// added by round 2 against round 1's manifest; a dry run must chain the
/// same way without the manifest on disk changing.
#[test]
fn grant_fixes_preview_and_apply_the_same_declared_lists() {
    let preview = grants_law();
    let manifest = std::fs::read_to_string(preview.path("app/hirsel.hcfg")).unwrap();
    let planned: Value = serde_json::from_str(&fix(&preview, &["--dry-run", "--json"])).unwrap();
    assert_eq!(
        std::fs::read_to_string(preview.path("app/hirsel.hcfg")).unwrap(),
        manifest
    );
    assert!(!preview.path("app/hirsel.lock").exists());
    assert_eq!(planned["contract"], "plan");
    assert_eq!(planned["outcome"]["effect"], "none");

    let apply = grants_law();
    let applied: Value = serde_json::from_str(&fix(&apply, &["--json"])).unwrap();
    assert_eq!(applied["contract"], "execute");
    assert_eq!(applied["outcome"]["effect"], "committed");
    let ticks = "tests.runs[local/app@1/tests/ticks].grants";
    assert_eq!(
        applied["result"]["fix"]["grants"],
        serde_json::json!([
            {"round": 1, "declaration": "program.grants", "before": [], "after": ["Clock"]},
            {"round": 1, "declaration": "tests.grants", "before": [], "after": ["Clock"]},
            {"round": 1, "declaration": ticks, "run": "local/app@1/tests/ticks",
             "variant": "ReplaceAll", "before": [], "after": ["Clock"]},
            {"round": 2, "declaration": "program.grants", "before": ["Clock"], "after": ["Clock", "Random"]},
        ])
    );
    assert_eq!(applied["result"]["fix"], planned["result"]["fix"]);
    assert_eq!(applied["result"]["check"], planned["result"]["check"]);
    assert_eq!(applied["result"]["check"]["accepted"], true);
    let expected = manifest
        .replace(
            "program: Some(Program(grants: Some([])))",
            "program: Some(Program(grants: Some([Clock, Random])))",
        )
        .replace("        grants: [],", "        grants: [Clock],")
        .replace(
            "TestRun(grant_change: Some(ReplaceAll([]))))",
            "TestRun(grant_change: Some(ReplaceAll([Clock]))))",
        );
    assert_eq!(
        std::fs::read_to_string(apply.path("app/hirsel.hcfg")).unwrap(),
        expected
    );

    let again: Value = serde_json::from_str(&fix(&apply, &["--json"])).unwrap();
    assert_eq!(again["outcome"]["effect"], "none");
    assert_eq!(again["result"]["fix"]["grants"], serde_json::json!([]));
    assert_eq!(
        std::fs::read_to_string(apply.path("app/hirsel.hcfg")).unwrap(),
        expected
    );

    let preview = fix(&grants_law(), &["--dry-run"]);
    let apply = fix(&grants_law(), &[]);
    assert_eq!(
        preview.strip_prefix("dry run: no file was written\n"),
        Some(apply.as_str())
    );
    assert!(
        apply.contains(
            "granted in hirsel.hcfg program.grants: [Clock] -> [Clock, Random] (round 2)\n"
        ),
        "{apply}"
    );
}

#[test]
fn maybe_moves_owned_arguments_and_clones_borrowed_places() {
    let law = PackageLaw::new();
    law.app("app", "");
    let libraries = law.libraries.to_str().unwrap();
    let source = "\
type Inbox { items: List[u64] }
fn eat(take xs: List[u64]) {}
fn borrowed(mut xs: List[u64]) { eat(mut xs) }
fn owned(take ys: List[u64]) { eat(mut ys) }
fn projected(mut inbox: Inbox) { eat(mut inbox.items) }
";
    let expected = "\
type Inbox { items: List[u64] }
fn eat(take xs: List[u64]) {}
fn borrowed(mut xs: List[u64]) { eat(clone(xs)) }
fn owned(take ys: List[u64]) { eat(take ys) }
fn projected(mut inbox: Inbox) { eat(clone(inbox.items)) }
";
    law.write("app/main.hirsel", source);
    let stdout =
        PackageLaw::pass(law.run(&["fix", "app", "--maybe", "--json", "--libraries", libraries]));
    let reply: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(reply["result"]["check"]["accepted"], true);
    assert_eq!(
        std::fs::read_to_string(law.path("app/main.hirsel")).unwrap(),
        expected
    );
}

#[test]
fn maybe_leaves_a_possible_sink_reorder_for_the_author() {
    let law = PackageLaw::new();
    law.app(
        "app",
        r#"dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],"#,
    );
    let libraries = law.libraries.to_str().unwrap();
    let source = "\
fn f(c: std.codec.Codec[String], value: String, mut out: Bytes) {
    let _ = std.codec.encode(c, value, mut out)
}
";
    law.write("app/main.hirsel", source);
    let (status, stdout, stderr) =
        law.run(&["fix", "app", "--maybe", "--json", "--libraries", libraries]);
    assert_eq!(status, Some(1), "{stdout}\n{stderr}");
    assert_eq!(
        std::fs::read_to_string(law.path("app/main.hirsel")).unwrap(),
        source
    );
    let reply: Value = serde_json::from_str(&stdout).unwrap();
    let diagnostics = reply["diagnostics"].as_array().unwrap();
    for (declared, required) in [("unmarked", "mut"), ("mut", "view")] {
        assert!(
            diagnostics.iter().any(|row| row["rule"] == "OWN-7"
                && row["declared"] == declared
                && row["required"] == required
                && row.get("fixes").is_none()),
            "{stdout}"
        );
    }

    let reordered = source.replace("encode(c, value, mut out)", "encode(c, mut out, value)");
    law.write("app/main.hirsel", reordered);
    PackageLaw::pass(law.run(&["check", "app"]));
}
