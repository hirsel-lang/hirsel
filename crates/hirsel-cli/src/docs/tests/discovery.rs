use super::*;
use crate::discovery_http::RegistryOrigin;
use hirsel_cli_args::{Action, Invocation, parse};
use hirsel_cli_output::RefusalCode;
use hirsel_pkg::package_lock::Mode;
use hirsel_pkg::package_workspace::Workspace;
use hirsel_pkg_registry::package_lock::Lock;
use hirsel_pkg_registry::package_resolve::Resolution;
use hirsel_pkg_registry::package_sources::PackageSources;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

#[test]
fn library_discovery_signed_local_locked_and_offline() {
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    let sidecar = signed_sidecar(dir);
    let work = locked_project(dir);

    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let unreachable = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let search = |args: &[&str]| search_at(&work, args, || sidecar.load_index());

    for flag in ["--local", "--offline"] {
        let (output, text) = search(&[
            "base64",
            flag,
            "--limit",
            "1",
            "--registry-origin",
            &unreachable,
        ]);
        assert_eq!(output["exit"], 0);
        assert_eq!(output["v"], 2);
        assert_eq!(output["contract"], "read");
        assert_eq!(
            output["result"]["sources"]["local"],
            json!({
                "release": "v0.5.0-pre", "locked_deps": true
            })
        );
        assert_eq!(
            output["result"]["sources"]["registry"],
            json!({
                "origin": unreachable, "release_head": null, "status": "skipped"
            })
        );
        let top = &output["result"]["local"][0];
        assert_eq!(top["package"], "std@1");
        assert_eq!(top["module"], "base64");
        assert_eq!(top["doc_id"], "module/std@1/base64");
        assert_eq!(top["use_hint"], "std.base64");
        assert_eq!(top["authority"], json!({"verdict": "pure", "kinds": []}));
        assert_eq!(
            output["next"][0]["argv"],
            json!(["hirsel", "info", "std.base64"])
        );
        assert!(
            text.starts_with("LOCAL (core / std / locked):\n  std@1/base64  [built-in, pure]  "),
            "{text}"
        );
        assert!(text.contains(
            "    use: import/call std.base64.*  (hirsel docs show module/std@1/base64)\n"
        ));
        assert_eq!(output["result"]["registry"], json!([]));
        assert_eq!(output["diagnostics"], json!([]));
    }

    let (output, _) = search(&["base64", "--registry-origin", &unreachable, "--limit", "1"]);
    assert_eq!(output["exit"], 0);
    assert_eq!(
        output["result"]["sources"]["registry"]["status"],
        "unavailable"
    );
    assert_eq!(
        output["result"]["local"][0]["doc_id"],
        "module/std@1/base64"
    );
    assert!(
        output["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|diag| diag["severity"] == "warning" && diag["code"] == "network")
    );

    let (output, _) = search(&["base64", "--registry", "--registry-origin", &unreachable]);
    assert_eq!(output["exit"], 75);
    assert_eq!(output["error"]["code"], "network");
    assert_eq!(output["result"]["local"], json!([]));

    let mut fake_cards = vec![
        registry_card("example.com/postgres@1", "1.0.1"),
        registry_card("hirsel.ai/postgres@1", "1.0.2"),
        registry_card("hirsel.ai/postgres@1", "1.0.1"),
    ];
    fake_cards[1].as_object_mut().unwrap().remove("topics");
    let hostile = "PostgreSQL\u{1b}[2J wire\u{2003}\u{2003}client";
    let long_export = format!("pub fn {}", "é".repeat(170));
    fake_cards[1]["description"] = json!(hostile);
    fake_cards[1]["top_exports"][2] = json!(long_export);
    let (origin, server) = serve(move |route, arguments| {
        assert_eq!(route, "/v1/discovery/search");
        assert_eq!(arguments, json!({"query": "postgres", "limit": 10}));
        json!(fake_cards)
    });
    let (output, text) = search(&["postgres", "--registry-origin", &origin]);
    server.join().unwrap();
    assert_eq!(output["exit"], 0, "{output}");
    assert_eq!(output["result"]["query"], "postgres");
    assert_eq!(output["result"]["mode"], "packages");
    assert_eq!(
        output["result"]["local"][0]["package"],
        "example.com/postgres@1"
    );
    assert_eq!(output["result"]["local"][0]["use_hint"], "pg.postgres");
    let mut expected = registry_card("hirsel.ai/postgres@1", "1.0.2");
    expected["topics"] = json!([]);
    expected["description"] = json!(hostile);
    expected["top_exports"][2] = json!(long_export);
    assert_eq!(output["result"]["registry"], json!([expected]));
    let expected_registry = format!(
        "REGISTRY ({} @ head 184):\n  hirsel.ai/postgres@1  1.0.2  [official, Net+Clock]  PostgreSQL\\u{{1b}}[2J wire client\n    exports (34): type Client, fn connect(net: Net, cfg: Config) -> Result[Client, Error] waits, fn {}...\n    install: hirsel add hirsel.ai/postgres@1 --allow Net,Clock\n",
        origin.strip_prefix("http://").unwrap(),
        "é".repeat(157),
    );
    assert!(text.ends_with(&expected_registry), "{text}");
    assert_eq!(
        output["result"]["sources"]["registry"]["release_head"],
        "184 a1b2000000000000000000000000000000000000000000000000000000000000"
    );
    println!("{text}");

    let (output, _) = info_at(
        &work,
        &[
            "std.base64",
            "--interface",
            "--registry-origin",
            &unreachable,
        ],
        || Ok(sidecar),
    );
    assert_eq!(output["exit"], 0, "{output}");
    let card = &output["result"];
    assert_eq!(card["origin"], "builtin");
    assert_eq!(card["identity"], "std@1");
    assert_eq!(card["version"], "1.0.0");
    assert_eq!(card["modules"], json!(["base64"]));
    assert_eq!(card["authority"], json!({"verdict": "pure", "kinds": []}));
    assert!(card["install"].is_null());
    let exports = card["checked_interface"].as_array().unwrap();
    assert!(
        exports
            .iter()
            .any(|row| row["definition"] == "std@1/base64/encode_url")
    );
    assert!(exports.iter().all(|row| row["module_path"] == "base64"));

    let lock = work.join("hirsel.lock");
    let before = fs::read(&lock).unwrap();
    let (output, text) = info_at(
        &work,
        &["pg", "--interface", "--registry-origin", &unreachable],
        || Err(DocsError::Missing("fixture has no installed prefix".into())),
    );
    assert_eq!(output["exit"], 0, "{output}");
    let card = &output["result"];
    assert_eq!(card["origin"], "locked");
    assert_eq!(card["identity"], "example.com/postgres@1");
    assert_eq!(card["version"], "1.2.3");
    assert_eq!(card["modules"], json!(["postgres"]));
    assert!(card["install"].is_null());
    assert_eq!(
        card["authority"],
        json!({"verdict": "pure", "kinds": []}),
        "{output}"
    );
    assert_eq!(
        card["checked_interface"][0]["definition"],
        "example.com/postgres@1/postgres/fixture"
    );
    assert_eq!(
        card["checked_interface"][0]["signature"],
        "pub fn fixture() -> u64"
    );
    assert_eq!(fs::read(lock).unwrap(), before);
    println!("{text}");
}

#[test]
fn local_discovery_filters_whitespace_and_limit_over_the_real_index() {
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    let sidecar = signed_sidecar(dir);
    let work = locked_project(dir);
    let index = sidecar.load_index().unwrap();
    let local = |args: &[&str]| {
        let args = [args, &["--local"]].concat();
        let (output, _) = search_at(&work, &args, || Ok(index.clone()));
        assert_eq!(output["exit"], 0, "{output}");
        output["result"]["local"].as_array().unwrap().clone()
    };
    let kinds = |hit: &Value| -> Vec<String> {
        serde_json::from_value(hit["authority"]["kinds"].clone()).unwrap()
    };

    let pure = local(&["a", "--pure", "--limit", "100"]);
    assert!(!pure.is_empty());
    assert!(pure.iter().all(|hit| hit["authority"]["verdict"] == "pure"));
    let net = local(&["a", "--authority", "Net", "--limit", "100"]);
    assert!(
        net.iter()
            .any(|hit| hit["package"] == "std@1" && hit["module"] == "dns")
    );
    assert!(
        net.iter()
            .all(|hit| kinds(hit).iter().any(|kind| kind == "Net"))
    );
    let within = local(&["a", "--allow", "Net,Clock", "--limit", "100"]);
    assert!(within.iter().any(|hit| !kinds(hit).is_empty()));
    assert!(within.iter().all(|hit| {
        hit["authority"]["verdict"] != "unknown"
            && kinds(hit)
                .iter()
                .all(|kind| kind == "Net" || kind == "Clock")
    }));
    let scoped = local(&["a", "--scope", "example.com", "--limit", "100"]);
    assert_eq!(scoped.len(), 1);
    assert_eq!(scoped[0]["doc_id"], "dep/pg/postgres");
    assert_eq!(
        local(&["a", "--scope", "zzz", "--limit", "100"]),
        Vec::<Value>::new()
    );

    let symbol = local(&["fixture", "--symbol", "--scope", "example.com/postgres@1"]);
    assert_eq!(symbol.len(), 1);
    assert_eq!(
        symbol[0]["definition"],
        "example.com/postgres@1/postgres/fixture"
    );
    assert_eq!(symbol[0]["signature"], "pub fn fixture() -> u64");

    let spaced = local(&["base64 encode", "--symbol"]);
    assert!(!spaced.is_empty());
    assert_eq!(local(&["base64\u{3000}encode", "--symbol"]), spaced);
    assert_eq!(
        local(&["\u{a0}base64\u{2003}\u{2003}encode\u{a0}", "--symbol"]),
        spaced
    );

    let full = local(&["t", "--limit", "100"]);
    assert_eq!(local(&["t", "--limit", "3"]), full[..3]);
}

#[test]
fn library_discovery_post_selectors_and_server_filters() {
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    let no_index = || panic!("registry-only discovery must not read the sidecar");
    let no_sidecar = || panic!("registry info must not read the sidecar");
    for (mode, endpoint, expected_mode, body) in [
        (
            "--symbol",
            "symbol_search",
            "symbols",
            json!({
                "identity": "hirsel.ai/postgres@1", "module": "postgres", "name": "connect",
                "definition": "hirsel.ai/postgres@1/postgres/connect", "signature": "fn connect(net: Net) waits",
                "authority": {"verdict": "kinds", "kinds": ["Net"], "reached": ["Net"]}, "api_url": "/p/hirsel.ai/postgres@1/api"
            }),
        ),
        (
            "--code",
            "code_search",
            "code",
            json!({
                "identity": "hirsel.ai/postgres@1", "version": "1.0.2", "root": "a".repeat(64),
                "path": "postgres.hirsel", "line": 7, "column": 1,
                "context": [{"line": 7, "text": "pub fn connect(net: Net) waits {"}], "source_url": "/some/source"
            }),
        ),
    ] {
        let selected = body.clone();
        let (origin, server) = serve(move |route, args| {
            assert_eq!(route, format!("/v1/discovery/{endpoint}"));
            assert_eq!(args["filter"]["authority"], "Net");
            assert_eq!(args["filter"]["authority_within"], json!(["Net", "Clock"]));
            assert_eq!(args["filter"]["scope"], "hirsel.ai");
            assert_eq!(args["query"], "connect");
            assert_eq!(args["limit"], 1);
            let packages = [
                ("example.com/postgres@1", ["Net", "Clock"]),
                ("hirsel.ai/postgres@1", ["Net", "Clock"]),
            ];
            let hits = packages
                .iter()
                .filter(|(identity, kinds)| {
                    identity.starts_with(args["filter"]["scope"].as_str().unwrap())
                        && kinds.contains(&args["filter"]["authority"].as_str().unwrap())
                        && kinds.iter().all(|kind| {
                            args["filter"]["authority_within"]
                                .as_array()
                                .unwrap()
                                .contains(&json!(kind))
                        })
                })
                .take(args["limit"].as_u64().unwrap() as usize)
                .map(|_| selected.clone())
                .collect::<Vec<_>>();
            json!({"hits": hits, "page": 1, "has_more": false, "coverage": {"complete": true}})
        });
        let (output, _) = search_at(
            dir,
            &[
                "connect",
                mode,
                "--registry",
                "--registry-origin",
                &origin,
                "--authority",
                "Net",
                "--allow",
                "Net,Clock",
                "--scope",
                "hirsel.ai",
                "--limit",
                "1",
            ],
            no_index,
        );
        server.join().unwrap();
        assert_eq!(output["exit"], 0, "{output}");
        assert_eq!(output["result"]["mode"], expected_mode);
        assert_eq!(output["result"]["registry"], json!([body]));
    }

    let metadata = json!({
        "schema": 1, "origin": "registry", "identity": "hirsel.ai/postgres@1", "version": "1.0.2",
        "root": "a".repeat(64), "overview": {"url": "/p/hirsel.ai/postgres@1/1.0.2"},
        "official": true, "status": "active", "description": "PostgreSQL wire client and pooled queries",
        "authority": {"verdict": ["Net", "Clock"], "carried": {}, "reached": {}},
        "selection": {"automatic_selection_eligible": true}, "flags": [], "advisories": [],
        "deps_count": 1, "dependents_count": 0, "modules": ["postgres/pool"], "module_docs": {},
        "checked_interface": [{"module_path": "postgres/pool", "name": "Pool",
            "definition": "hirsel.ai/postgres@1/postgres/pool/Pool", "signature": "type Pool",
            "item": {"kind": "type"}}],
        "install": "hirsel add hirsel.ai/postgres@1 --allow Net,Clock"
    });
    let response = metadata.clone();
    let (origin, server) = serve(move |route, args| {
        assert_eq!(route, "/v1/discovery/info");
        assert_eq!(
            args,
            json!({
                "identity": "hirsel.ai/postgres@1", "version": "1.0.2",
                "module": "postgres/pool", "include_interface": true
            })
        );
        response
    });
    let (output, _) = info_at(
        dir,
        &[
            "hirsel.ai/postgres@1/1.0.2",
            "--registry-origin",
            &origin,
            "--interface",
            "--module",
            "postgres.pool",
        ],
        no_sidecar,
    );
    server.join().unwrap();
    assert_eq!(output["exit"], 0, "{output}");
    assert_eq!(output["result"], metadata);

    let (origin, server) = serve(|route, args| {
        assert_eq!(route, "/v1/discovery/source");
        assert_eq!(
            args,
            json!({"identity": "hirsel.ai/postgres@1", "path": "postgres.hirsel"})
        );
        json!({"path": "postgres.hirsel", "source": "pub type Client\n"})
    });
    let (output, text) = info_at(
        dir,
        &[
            "hirsel.ai/postgres@1",
            "--registry-origin",
            &origin,
            "--source",
            "postgres.hirsel",
        ],
        no_sidecar,
    );
    server.join().unwrap();
    assert_eq!(output["exit"], 0, "{output}");
    assert_eq!(
        output["result"],
        json!({"path": "postgres.hirsel", "source": "pub type Client\n"})
    );
    assert_eq!(text, "pub type Client\n");
}

#[test]
fn registry_origin_admits_only_loopback_http_with_an_explicit_port() {
    for (raw, origin) in [
        ("http://127.0.0.1:8080", "http://127.0.0.1:8080"),
        ("HTTP://127.255.0.9:1/", "http://127.255.0.9:1"),
        ("http://[::1]:65535", "http://[::1]:65535"),
    ] {
        let admitted = RegistryOrigin::parse(Some(raw)).ok().expect(raw);
        assert_eq!(admitted.as_str(), origin);
    }
    for raw in [
        "http://127.0.0.1",
        "http://127.0.0.1:",
        "http://127.0.0.1:0",
        "http://127.0.0.1:65536",
        "http://127.0.0.1:+80",
        "http://127.0.0.1:8080/v1",
        "http://127.0.0.1:8080//",
        "http://127.0.0.1:8080/?",
        "http://127.0.0.1:8080#top",
        "http://user@127.0.0.1:8080",
        "http://127.0.0.1:8080\\",
        "http://:8080",
        "http://localhost:8080",
        "http://10.0.0.1:8080",
        "http://127.0.0.01:8080",
        "http://[::ffff:127.0.0.1]:8080",
        "http://[127.0.0.1]:8080",
        "http://::1:8080",
        "ftp://127.0.0.1:21",
    ] {
        let failure = RegistryOrigin::parse(Some(raw)).err().expect(raw);
        assert_eq!(failure.refusal.code, RefusalCode::InvalidInput, "{raw}");
        assert_eq!(failure.refusal.field.as_deref(), Some("registry_origin"));
    }
}

#[test]
fn registry_discovery_maps_status_to_refusals() {
    for (status, body, code, message) in [
        (
            "404 Not Found",
            "{}",
            RefusalCode::MissingFile,
            "registry target was not found",
        ),
        (
            "422 Unprocessable Entity",
            r#""query is \"\u00e9\"""#,
            RefusalCode::InvalidInput,
            "query is \"é\"",
        ),
        ("400 Bad Request", r#""""#, RefusalCode::InvalidInput, ""),
        (
            "400 Bad Request",
            "rejected",
            RefusalCode::InvalidInput,
            "registry rejected the request (HTTP 400)",
        ),
        (
            "503 Service Unavailable",
            r#""busy""#,
            RefusalCode::Network,
            "registry discovery unavailable: registry returned HTTP 503",
        ),
    ] {
        let (origin, server) = serve_status(status, move |route, _| {
            assert_eq!(route, "/v1/discovery/search");
            body.to_owned()
        });
        let failure = RegistryOrigin::parse(Some(&origin))
            .ok()
            .unwrap()
            .post::<Value>("search", &json!({"query": "pg"}))
            .err()
            .expect(status);
        server.join().unwrap();
        assert_eq!(
            (failure.refusal.code, failure.refusal.message.as_str()),
            (code, message),
            "{status} {body}"
        );
    }
}

fn signed_sidecar(dir: &Path) -> VerifiedSidecar {
    let (root_pair, _) = write_keypair(dir, "root.der", [41; 32]);
    let (signer_pair, signer_der) = write_keypair(dir, "signer.der", [42; 32]);
    let (root_pub, keys_json, trust) = write_trust_files(dir, &root_pair, &signer_pair, "*");
    let prefix = make_fake_prefix(dir, b"discovery-test-compiler");
    let tag = Tag::try_from("v0.5.0-pre".to_owned()).unwrap();
    produce(
        hirsel_compiler_id::IDENTITY,
        &ProduceOptions {
            prefix: prefix.clone(),
            source_root: make_test_source_root(dir),
            tag: tag.clone(),
            commit: "a".repeat(40),
            sign_key: Some(signer_der),
            trust_root: Some(root_pub),
            trust_keys: Some(keys_json),
        },
    )
    .unwrap();
    VerifiedSidecar::open_verified(
        &prefix.join("share/hirsel/docs"),
        &tag,
        sha256_file(&prefix.join("hirsel")).unwrap(),
        &trust,
    )
    .unwrap()
}

fn locked_project(dir: &Path) -> PathBuf {
    let work = dir.join("workspace");
    fs::create_dir(&work).unwrap();
    let vendor = work.join("vendor");
    let store = PackageSources::with_transport(Some(vendor), Mode::FROZEN.transport()).unwrap();
    let library = Content {
        assets: Default::default(),
        comptime: Default::default(),
        id: Id {
            name: "example.com/postgres".into(),
            major: 1,
        },
        version: hirsel_pkg::package_manifest::name::Version::parse("1.2.3").unwrap(),
        min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 4, 4),
        files: BTreeMap::from([(
            "postgres.hirsel".into(),
            Source {
                module: vec!["postgres".into()],
                bytes: bytes::Bytes::from_static(b"pub fn fixture() -> u64 { 7u64 }\n"),
            },
        )]),
        bindings: BTreeMap::new(),
        foreign: BTreeMap::new(),
        extension: Default::default(),
    };
    let (root, encoded) = library.inventory().unwrap().encode().unwrap();
    store.cache.install_entry(root, &encoded).unwrap();
    fs::write(
        work.join("main.hirsel"),
        "pub fn main() -> u64 { pg.postgres.fixture() }\n",
    )
    .unwrap();
    fs::write(
        work.join("hirsel.hcfg"),
        format!(
            r#"
pkg_v1.Package(
    name: "local/discovery",
    version: "1.0.0",
    min_hirsel: "0.4.4",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [("pg", Published(package: "example.com/postgres", major: 1,
        root: "{root}", locator: Store, authority: []))],
)
"#
        ),
    )
    .unwrap();
    let workspace = Workspace::discover_for(&work, false).unwrap().unwrap();
    let resolved = Resolution::resolve(workspace, store, true).unwrap();
    Lock::compare(&resolved, Mode::UPDATE)
        .unwrap()
        .commit(&resolved.workspace)
        .unwrap();
    work
}

fn search_at(
    dir: &Path,
    args: &[&str],
    index: impl FnOnce() -> Result<super::super::DocsIndex, DocsError>,
) -> (Value, String) {
    let Action::Invoke(Invocation::Search(request)) = parse(
        std::iter::once("search")
            .chain(args.iter().copied())
            .map(str::to_owned),
    )
    .unwrap() else {
        panic!("expected search invocation")
    };
    let (mut output, text) = crate::search::execute(&request, dir, index);
    output.inner.normalize();
    (serde_json::to_value(output).unwrap(), text)
}

fn info_at(
    dir: &Path,
    args: &[&str],
    sidecar: impl FnOnce() -> Result<VerifiedSidecar, DocsError>,
) -> (Value, String) {
    let Action::Invoke(Invocation::Info(request)) = parse(
        std::iter::once("info")
            .chain(args.iter().copied())
            .map(str::to_owned),
    )
    .unwrap() else {
        panic!("expected info invocation")
    };
    let (mut output, text) =
        crate::info::execute(&request, dir, hirsel_compiler_id::IDENTITY, sidecar);
    output.inner.normalize();
    (serde_json::to_value(output).unwrap(), text)
}

fn registry_card(identity: &str, version: &str) -> Value {
    json!({
        "identity": identity, "version": version, "root": "a".repeat(64), "official": true,
        "status": "active", "advisory_count": 0, "description": "PostgreSQL wire client and pooled queries",
        "topics": ["database", "sql", "postgres"],
        "authority": {"verdict": "kinds", "kinds": ["Net", "Clock"], "reached": ["Net", "Clock"]},
        "modules": ["postgres", "postgres/pool"], "exports_count": 34,
        "top_exports": ["type Client", "fn connect(net: Net, cfg: Config) -> Result[Client, Error] waits", "fn query(...)"],
        "install": format!("hirsel add {identity} --allow Net,Clock"),
        "urls": {"overview": format!("/p/{identity}/{version}/overview.md"),
            "metadata": format!("/p/{identity}/{version}/metadata.json")}
    })
}

fn serve(
    respond: impl FnOnce(&str, Value) -> Value + Send + 'static,
) -> (String, thread::JoinHandle<()>) {
    serve_status("200 OK", |route, arguments| {
        respond(route, arguments).to_string()
    })
}

fn serve_status(
    status: &'static str,
    respond: impl FnOnce(&str, Value) -> String + Send + 'static,
) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut reader = BufReader::new(&mut socket);
        let mut request_line = String::new();
        reader.read_line(&mut request_line).unwrap();
        let request_line = request_line.split_whitespace().collect::<Vec<_>>();
        assert_eq!(request_line[0], "POST");
        let mut length = None;
        loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if line == "\r\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = Some(value.trim().parse::<usize>().unwrap());
            }
        }
        let mut body = vec![0; length.expect("JSON request has a content length")];
        reader.read_exact(&mut body).unwrap();
        let reply = respond(request_line[1], serde_json::from_slice(&body).unwrap());
        write!(socket, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nHirsel-Release-Head: 184 a1b2000000000000000000000000000000000000000000000000000000000000\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
    });
    (origin, server)
}
