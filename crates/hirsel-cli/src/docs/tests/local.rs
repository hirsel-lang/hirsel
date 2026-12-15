use super::*;
use crate::docs::cli::{execute, human_suggestions};
use hirsel_cli_args::{Action, Invocation, parse};
use hirsel_pkg::package_lock::{LockSource, Row, RowKind, encode as encode_lock};
use hirsel_pkg_registry::package_sources::PackageSources;
use serde_json::Value;

struct Docs {
    dir: PathBuf,
    tag: Tag,
    compiler: Digest,
    trust: Trust,
}

impl Docs {
    /// Signed sidecar whose toolchain declares `api/add_one`, the name the local
    /// package and the dependency also declare.
    fn new(scratch: &Path) -> Self {
        let (root_pair, _) = write_keypair(scratch, "root.der", [61; 32]);
        let (signer_pair, signer_der) = write_keypair(scratch, "signer.der", [62; 32]);
        let (root_pub, keys_json, trust) =
            write_trust_files(scratch, &root_pair, &signer_pair, "*");
        let prefix = make_fake_prefix(scratch, b"local-docs-test-compiler");
        write_synthetic_toolchain_hpkg(
            &prefix,
            "runner",
            b"/// Built-in increment.\npub fn add_one(x: u64) -> u64 { x }\n",
        );
        let tag = Tag::try_from("v0.5.0-pre".to_owned()).unwrap();
        produce(
            hirsel_compiler_id::IDENTITY,
            &ProduceOptions {
                prefix: prefix.clone(),
                source_root: make_test_source_root(scratch),
                tag: tag.clone(),
                commit: "d".repeat(40),
                sign_key: Some(signer_der),
                trust_root: Some(root_pub),
                trust_keys: Some(keys_json),
            },
        )
        .unwrap();
        Self {
            dir: prefix.join("share/hirsel/docs"),
            tag,
            compiler: sha256_file(&prefix.join("hirsel")).unwrap(),
            trust,
        }
    }

    /// Runs `hirsel docs ARGS --json` and the same request in human mode from `cwd`.
    /// Returns the JSON envelope, the human stdout and the human stderr suggestions.
    fn run(&self, cwd: &Path, args: &[&str]) -> (Value, String, String) {
        let request = |json: bool| {
            let argv = ["docs"]
                .into_iter()
                .chain(args.iter().copied())
                .chain(json.then_some("--json"))
                .map(str::to_owned);
            let Action::Invoke(Invocation::Docs(request)) = parse(argv).unwrap() else {
                panic!("expected a docs invocation for {args:?}")
            };
            request
        };
        let open =
            || VerifiedSidecar::open_verified(&self.dir, &self.tag, self.compiler, &self.trust);
        let (env, machine_stdout) = execute(&request(true), cwd, open);
        assert_valid_docs_envelope(&env, env.command.as_ref(), env.exit);
        let (human_env, stdout) = execute(&request(false), cwd, open);
        assert_eq!(human_env.exit, env.exit);
        let doc = serde_json::to_value(&*env).unwrap();
        if env.error.is_some() {
            assert_eq!(machine_stdout, "", "a refusal has no document text");
        }
        (doc, stdout, human_suggestions(&human_env))
    }
}

fn package(dir: &Path, name: &str, sources: &[(&str, &str, &str)], deps: &str) {
    fs::create_dir_all(dir).unwrap();
    let listed: Vec<String> = sources
        .iter()
        .map(|(file, module, text)| {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
            format!("(\"{file}\", \"{module}\")")
        })
        .collect();
    fs::write(
        dir.join("hirsel.hcfg"),
        format!(
            "pkg_v1.Package(\n    name: \"{name}\",\n    version: \"1.0.0\",\n    min_hirsel: \"0.4.4\",\n    charge: ChargeV1,\n    sources: [{}],\n    dependencies: [{deps}],\n)\n",
            listed.join(", ")
        ),
    )
    .unwrap();
}

fn ids(doc: &Value) -> Vec<String> {
    let mut ids: Vec<String> = doc["result"]["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hit| hit["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

fn hit<'a>(doc: &'a Value, id: &str) -> &'a Value {
    doc["result"]["hits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|hit| hit["id"] == id)
        .unwrap_or_else(|| panic!("no hit `{id}` in {doc}"))
}

fn warnings(doc: &Value) -> Vec<(String, String)> {
    doc["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|diag| diag["severity"] == "warning")
        .map(|diag| {
            (
                diag["field"].as_str().unwrap_or("").to_owned(),
                diag["message"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

const MATH: &str = "//! Small arithmetic helpers.\n\n/// Add one to `x`.\npub fn add_one(x: u64) -> u64 { x + 1u64 }\n\n/// Fails type checking but still parses.\npub fn mistyped() -> u64 { true }\n\nfn hidden() -> u64 { 0u64 }\n";
const BROKEN: &str = "pub fn half(x: u64 -> u64 { x }\n";
const FIXED: &str = "/// Halve `x`.\npub fn half(x: u64) -> u64 { x }\n";

/// A workspace member's saved public declarations answer `docs search` and `docs show`
/// offline with no lock, while a sibling file has a syntax error and another a type error.
/// Local entries are marked parsed and unchecked, never verified, and stay distinct from a
/// built-in and a locked dependency that declare the same name.
#[test]
fn local_package_docs_answer_during_broken_edits() {
    let scratch = tempfile::tempdir().unwrap();
    let docs = Docs::new(scratch.path());
    let work = scratch.path().join("work");
    fs::create_dir_all(&work).unwrap();
    fs::write(
        work.join("hirsel.hcfg"),
        "pkg_v1.Workspace(members: [\"calc\"])\n",
    )
    .unwrap();
    let member = work.join("calc");

    let widget_id = Id {
        name: "example.com/widget".into(),
        major: 1,
    };
    let widget = Content {
        extension: Default::default(),
        assets: Default::default(),
        comptime: Default::default(),
        id: widget_id.clone(),
        version: hirsel_pkg::package_manifest::name::Version::parse("1.2.3").unwrap(),
        min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 4, 4),
        bindings: BTreeMap::new(),
        files: BTreeMap::from([(
            "widget.hirsel".into(),
            Source {
                module: vec!["widget".into()],
                bytes: bytes::Bytes::from_static(
                    b"/// Dependency increment.\npub fn add_one(x: u64) -> u64 { x }\n",
                ),
            },
        )]),
        foreign: BTreeMap::new(),
    };
    let (widget_root, widget_encoded) = widget.inventory().unwrap().encode().unwrap();
    package(
        &member,
        "example.com/calc",
        &[
            ("src/math.hirsel", "math", MATH),
            ("src/halves.hirsel", "halves", BROKEN),
            (
                "src/more.hirsel",
                "math",
                "pub fn add_one() -> u64 { 2u64 }\n",
            ),
        ],
        &format!(
            "(\"widget\", Published(package: \"example.com/widget\", major: 1, root: \"{widget_root}\", locator: Store, authority: []))"
        ),
    );
    let nested = member.join("src");

    // No lock: local declarations answer from a nested directory; the dependency is unavailable.
    let (doc, stdout, _) = docs.run(&nested, &["search", "add_one"]);
    assert_eq!(doc["exit"], 0, "{doc}");
    assert_eq!(
        ids(&doc),
        [
            "local/math/add_one",
            "module/runner@1/api",
            "symbol/runner@1/api/add_one"
        ],
        "{doc}"
    );
    let local = hit(&doc, "local/math/add_one");
    assert_eq!(
        local["origin"],
        json!({
            "kind": "local", "package": "example.com/calc@1", "version": "1.0.0",
            "dir": "calc", "trust": "parsed_unchecked_local"
        })
    );
    assert_eq!(local["section"], "local");
    assert_eq!(local["source_path"], "calc/src/math.hirsel:4");
    assert_eq!(local["signature"], "pub fn add_one(x: u64) -> u64");
    assert_eq!(
        hit(&doc, "symbol/runner@1/api/add_one")["origin"]["kind"],
        "builtin"
    );
    assert!(
        stdout.contains(
            "local/math/add_one#math-add-one-function\tsymbol\tlocal-unchecked:example.com/calc@1\tmath/add_one — Add one to `x`.\n"
        ),
        "{stdout}"
    );
    let warned = warnings(&doc);
    assert!(
        warned
            .iter()
            .any(|(field, message)| field == "calc/src/halves.hirsel"
                && message.starts_with(
                    "omitted local source `calc/src/halves.hirsel` from docs: line 1: "
                )),
        "{warned:?}"
    );
    assert!(
        warned.iter().any(|(field, message)| field == "calc/src/more.hirsel"
            && message.contains("duplicate declaration `math/add_one` at line 1; showing the one at calc/src/math.hirsel:4")),
        "{warned:?}"
    );
    assert!(
        warned
            .iter()
            .any(|(field, message)| field == "hirsel.lock"
                && message.contains("no hirsel.lock found")),
        "{warned:?}"
    );
    assert_eq!(warned.len(), 3, "{warned:?}");

    // A type error leaves the file's declarations answerable; private ones stay hidden.
    let (doc, _, _) = docs.run(&member, &["search", "mistyped", "--section", "local"]);
    assert_eq!(ids(&doc), ["local/math/mistyped"]);
    let (doc, _, _) = docs.run(&member, &["search", "hidden", "--section", "local"]);
    assert_eq!(ids(&doc), Vec::<String>::new());

    let (doc, stdout, _) = docs.run(&member, &["show", "local/math/add_one"]);
    assert_eq!(doc["exit"], 0, "{doc}");
    assert_eq!(doc["result"]["origin"]["trust"], "parsed_unchecked_local");
    assert_eq!(doc["result"]["source_path"], "calc/src/math.hirsel:4");
    assert_eq!(
        stdout,
        "[parsed unchecked local source: example.com/calc@1 1.0.0 in `calc`; not type-checked; public declarations only]\n\n# `math/add_one` (function)\n\nDeclared at `calc/src/math.hirsel:4`.\n\n```hirsel\npub fn add_one(x: u64) -> u64\n```\n\nAdd one to `x`.\n"
    );
    let (doc, stdout, _) = docs.run(&member, &["show", "local/math"]);
    assert!(stdout.contains("Small arithmetic helpers."), "{stdout}");
    assert_eq!(doc["result"]["source_path"], "calc/src/math.hirsel");
    let (doc, _, _) = docs.run(&member, &["show", "symbol/runner@1/api/add_one"]);
    assert_eq!(doc["result"]["origin"]["kind"], "builtin");
    assert_eq!(doc["result"]["origin"]["trust"], "signed_release");

    // Misses: exit 1 with no document, up to five suggestions as `next` and on stderr.
    let (doc, stdout, stderr) = docs.run(&member, &["show", "local/math/add_onr"]);
    assert_eq!(doc["exit"], 1);
    assert_eq!(doc["error"]["code"], "invalid_input");
    assert_eq!(stdout, "");
    let next = doc["next"].as_array().unwrap();
    assert!((1..=5).contains(&next.len()), "{doc}");
    assert_eq!(
        next[0],
        json!({"kind": "argv", "argv": ["hirsel", "docs", "show", "local/math/add_one"], "summary": "did you mean"})
    );
    assert!(
        stderr.starts_with("did you mean:\n  hirsel docs show local/math/add_one\n"),
        "{stderr}"
    );
    assert_eq!(warnings(&doc).len(), 3, "overlay warnings survive a miss");
    let (doc, stdout, stderr) = docs.run(&member, &["search", "mistypd"]);
    assert_eq!(doc["exit"], 0);
    assert_eq!(stdout, "no matches for `mistypd`\n");
    assert_eq!(doc["next"][0]["argv"][3], "local/math/mistyped");
    assert!(
        stderr.contains("hirsel docs show local/math/mistyped"),
        "{stderr}"
    );
    let (doc, _, stderr) = docs.run(&member, &["show", "local/zzzz/qqqqqqqqqqqqqqqqqqq"]);
    assert_eq!(doc["exit"], 1);
    assert!(
        doc.get("next").is_none_or(|next| next == &json!([])),
        "{doc}"
    );
    assert_eq!(stderr, "");

    // Edit and retry: fixing the broken sibling adds its declarations and drops its warning.
    fs::write(member.join("src/halves.hirsel"), FIXED).unwrap();
    let (doc, _, _) = docs.run(&member, &["search", "half", "--section", "local"]);
    assert_eq!(ids(&doc), ["local/halves/half"]);
    assert!(
        !warnings(&doc)
            .iter()
            .any(|(field, _)| field.ends_with("halves.hirsel")),
        "{doc}"
    );

    // Locking the dependency adds its declaration beside, not over, the local one.
    let store_dir = scratch.path().join("pkg-store");
    PackageSources::new(Some(store_dir.clone()))
        .unwrap()
        .cache
        .install_entry(widget_root, &widget_encoded)
        .unwrap();
    fs::write(
        work.join("hirsel.lock"),
        encode_lock(&BTreeMap::from([(
            widget_id,
            Row {
                kind: RowKind::Published {
                    version: hirsel_pkg::package_manifest::name::Version::parse("1.2.3").unwrap(),
                    root: widget_root,
                    source: LockSource::Store,
                    tested: vec![],
                },
                edges: Default::default(),
            },
        )])),
    )
    .unwrap();
    let store_arg = store_dir.to_str().unwrap();
    let (doc, _, _) = docs.run(
        &member,
        &["search", "add_one", "--package-store", store_arg],
    );
    assert_eq!(
        ids(&doc),
        [
            "dep/widget/widget/add_one",
            "local/math/add_one",
            "module/runner@1/api",
            "symbol/runner@1/api/add_one",
        ],
        "{doc}"
    );
    for (id, trust) in [
        ("dep/widget/widget/add_one", "untrusted_third_party"),
        ("local/math/add_one", "parsed_unchecked_local"),
        ("symbol/runner@1/api/add_one", "signed_release"),
    ] {
        assert_eq!(hit(&doc, id)["origin"]["trust"], trust);
    }
    let (doc, _, _) = docs.run(
        &member,
        &[
            "show",
            "dep/widget/widget/add_one",
            "--package-store",
            store_arg,
        ],
    );
    assert_eq!(doc["result"]["origin"]["kind"], "dependency");

    // A standalone package at its own root keeps working, and its location has no prefix.
    let solo = scratch.path().join("solo");
    package(
        &solo,
        "example.com/solo",
        &[("lib.hirsel", "lib", FIXED)],
        "",
    );
    let (doc, _, _) = docs.run(&solo, &["search", "half", "--section", "local"]);
    assert_eq!(ids(&doc), ["local/lib/half"]);
    assert_eq!(hit(&doc, "local/lib/half")["source_path"], "lib.hirsel:2");
    assert_eq!(hit(&doc, "local/lib/half")["origin"]["dir"], ".");
    assert_eq!(doc["diagnostics"], json!([]));
}
