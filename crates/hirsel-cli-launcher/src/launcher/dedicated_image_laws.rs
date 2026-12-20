use super::*;
use hirsel_core_ids::ContentHash;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Query,
    Web,
    ReviewedSite,
}

const PUBLISH_BYTES: u64 = 1 << 30;
const IMAGE_BYTES: u64 = 64 << 20;

// Exercise the same source admission, law gate, Describe and retained image
// as an open class with room: Process. Each case starts with empty stores.
fn publish(place: Place, limit: u64, memory_bytes: u64) {
    crate::install_settings_validator();
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path();
    let exe = super::super::super::admit::test_installation::path().join("hirsel");
    let app = work.join("app");
    fs::create_dir(&app).unwrap();
    let mut manifest = include_str!("../testdata/hosted_open_place/hirsel.hcfg").to_owned();
    let mut source = include_str!("../testdata/hosted_open_place/main.hirsel").replace("_registry", "registry").replacen(
        "    Ok(())",
        "    runner.query(mut registry, code.describe(count), runner.slots(), 65536u64, runner.DEFAULT_STEPS)", 1,
    );
    source.push_str(
        r#"
fn count(_tx: store.Tx, _handles: (), take _arg: ()) -> Result[runner.Answer[u64], Capacity] {
    Ok(runner.Answer(value: 7u64, covers: runner.covers()))
}
"#,
    );
    if place != Place::Query {
        manifest = manifest.replace("Random, Tasks", "Random, Tasks, Stderr");
        let (directory, errors, inputs, identity, fallback) = if place == Place::ReviewedSite {
            (
                1,
                5,
                "web",
                "[clone(code.identity(code.describe(respond)))]",
                r#"runner.fallback_http(assets, ".", Some(respond), errors)"#,
            )
        } else {
            (
                0,
                4,
                "dir",
                "list.new()",
                r#"runner.fallback_http(assets, "public", None, errors)"#,
            )
        };
        let startup = format!(
            r#"
fn startup() -> FrozenBytes {{
    let mut plan = runner.empty_startup(1048576u64, 2u64, Some(8388608u64))
    plan.needs = [
        runner.ProviderNeed(slot: {directory}u32, kind: "Dir", purpose: "http_fallback", operations: ["read"]),
        runner.ProviderNeed(slot: {errors}u32, kind: "Stderr", purpose: "http_errors", operations: ["write"]),
    ]
    plan.http = Some(runner.fallback_http_fact({identity}, [{directory}u32, {errors}u32]))
    runner.freeze_startup(Fixed(take plan))
}}

type Inputs: send {{ assets: Dir, errors: Stderr }}

fn provide(_plan: runner.Closed, take inputs: Inputs) -> Result[runner.StartupLive[(), (), (), ()], Exit] {{
    let Inputs(assets, errors) = take inputs
    Ok(runner.StartupLive(wire: None, http: Some({fallback}), author: None, members: None,
        attempt: None, bind: None, claim: None, call: None))
}}

"#
        );
        let begin = source.find("fn startup()").unwrap();
        let end = source.find("fn place_setup(").unwrap();
        source.replace_range(begin..end, &startup);
        let (setup, entry) = source.split_once("pub fn main(").unwrap();
        let entry = entry
            .replace("    args: Args,", "    errors: Stderr,\n    args: Args,")
            .replace(
                "        (),\n",
                &format!("        Inputs(assets: {inputs}, errors: errors),\n"),
            );
        source = format!("{setup}pub fn main({entry}");
    }
    if place == Place::ReviewedSite {
        manifest = manifest
            .replace(
                "dependencies: [",
                r#"dependencies: [
        ("assets", Published(package: "hirsel.ai/assets", major: 1,
            root: "sha256:824d5d896962e61293cae8f05f16106e01997a035622d4f466f833f6cee25465",
            locator: Store, authority: [Dir, Stderr])),"#,
            )
            .replace(
                "Dir(\".\"), Clock",
                "Dir(\".\"), ReadOnlyDir(\"web\"), Clock",
            );
        source = source
            .replace("    dir: Dir,", "    dir: Dir,\n    web: Dir,")
            .replace("place_setup(dir, clock", "place_setup(dir, web, clock");
        source.push_str(
            r#"
fn respond(
    req: std.http.Request,
    dir: Dir,
    path: String,
    report: Stderr,
) -> Result[std.http.Response, std.http.HandlerError] waits {
    assets.respond_site(
        std.http.method(req),
        std.http.target(req),
        assets.Site(dir, path: string.from(path), find: asset, sdk: false),
        Some(report),
    )
}

fn asset(path: Bytes) -> Option[assets.SiteAsset] {
    if path == b"/" {
        return Some(assets.SiteAsset(name: "index.html", content_type: "text/html"))
    }
    if path == b"/app.js" {
        return Some(assets.SiteAsset(name: "app.js", content_type: "text/javascript"))
    }
    None
}
"#,
        );
    }
    fs::write(app.join("hirsel.hcfg"), &manifest).unwrap();
    fs::write(app.join("main.hirsel"), &source).unwrap();
    let command = || {
        let mut command = Command::new(&exe);
        command
            .current_dir(&app)
            .env("XDG_RUNTIME_DIR", work.join("run"))
            .env("HIRSEL_CACHE_DIR", work.join("cache"));
        command
    };
    let locked = command().args(["lock", ".", "--offline"]).output().unwrap();
    assert!(locked.status.success(), "{locked:?}");
    let lock = fs::read(app.join("hirsel.lock")).unwrap();
    let packages: Vec<_> = hirsel_pkg::package_lock::pinned_roots(&lock)
        .unwrap()
        .into_iter()
        .map(|(_, root, _)| root.0)
        .collect();
    let tree = Tree {
        package: ".".into(),
        files: vec![
            ("hirsel.hcfg".into(), manifest.into_bytes()),
            ("hirsel.lock".into(), lock),
            ("main.hirsel".into(), source.into_bytes()),
        ],
        ..Default::default()
    };
    let state = super::super::super::private_dir(work.join("host")).unwrap();
    let log = work.join("launcher.log");
    let mut launcher = command();
    if memory_bytes < PUBLISH_BYTES {
        launcher.stderr(fs::File::create(&log).unwrap());
    }
    let (_launcher, mut session) = bound_launcher(launcher, &state);
    let supplied = if place == Place::ReviewedSite {
        assert_eq!(packages.len(), 8);
        stage_packages(&mut session, &packages);
        stage_site(&mut session);
        packages.clone()
    } else {
        Vec::new()
    };
    let id = attempt(1);
    let start = Instant::now();
    let deadline = std::time::SystemTime::now() + Duration::from_secs(300);
    let admitted = ask(
        &mut session,
        Request::Admit(
            group(),
            id,
            Input::HubSource(tree.encode(), limit, supplied),
            Approvals {
                packages,
                publish: Some(PublishLimits {
                    cpu_seconds: 120,
                    memory_bytes,
                    wall_ms: 300_000,
                }),
                room: Some(crate::operator::ClassRoom::Process),
                ..Default::default()
            },
            deadline
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
                .try_into()
                .unwrap(),
        ),
    );
    if memory_bytes < PUBLISH_BYTES {
        assert!(
            matches!(&admitted, Event::AdmissionFailed(a, Failure::Limited(PublishChild::Build, PublishLimit::Memory(n), _)) if *a == id && *n == memory_bytes),
            "{admitted:?}"
        );
        let log = fs::read_to_string(log).unwrap();
        let line = log
            .lines()
            .find(|line| line.contains("BuildMemory"))
            .expect("memory refusal in launcher log");
        let peak = line
            .strip_prefix(
                "hirsel launcher: publication refused (BuildMemory, phase Build, child peak RSS ",
            )
            .and_then(|value| {
                value.strip_suffix(&format!(
                    " bytes, allowed {memory_bytes} bytes by host.places.publish.memory_bytes)"
                ))
            })
            .and_then(|value| value.parse::<u64>().ok());
        assert!(peak.is_some_and(|n| n > 0), "{line}");
        assert!(!log.contains("HIRSEL_MEMORY_LIMIT"), "{log}");
        return;
    }
    let Event::PublishAdmitted(owner, root, summary, evidence) = admitted else {
        panic!("{admitted:?}")
    };
    assert_eq!(owner, id);
    assert_eq!(root, evidence.inputs.recipe);
    if place == Place::ReviewedSite {
        assert_eq!(summary.root_limit, 512 << 20);
        assert_eq!(evidence.rows.len(), 8);
    }
    assert!(summary.dedicated.is_some());
    let assembled = ask(&mut session, Request::Assemble(id, None));
    assert!(start.elapsed() < Duration::from_secs(300));
    let objects = state.join("objects");
    if limit == 1 {
        assert_eq!(
            assembled,
            Event::AdmissionFailed(id, Failure::ImageFull(limit))
        );
        for name in ["images", "assemblies"] {
            assert!(fs::read_dir(objects.join(name)).unwrap().next().is_none());
        }
        return;
    }
    let Event::PublishAssembled(owner, key, len, recipe_len, describe) = assembled else {
        panic!("{assembled:?}")
    };
    assert_eq!(owner, id);
    let records = super::super::super::objects::Records::read_only(&objects).unwrap();
    let record = records
        .assembly(ContentHash(key.try_into().unwrap()))
        .unwrap();
    assert!(!record.packed);
    assert_eq!(record.recipe.0.as_slice(), root);
    assert_eq!(record.recipe_len, recipe_len);
    let image = records.open_image(record.digest).unwrap();
    assert_eq!(image.metadata().unwrap().len(), len);
    assert!((1..=limit).contains(&len));
    let description = crate::launcher::place_description::Describe::read(&describe).unwrap();
    assert_eq!(description.digest, record.digest.0);
    assert_eq!(description.exported.len(), 1);
    assert!(matches!(
        description.exported[0].kind,
        crate::launcher::place_description::EntryKind::Query
    ));
    eprintln!(
        "dedicated Place place={place:?} bytes={len} elapsed={:?}",
        start.elapsed()
    );
}

#[test]
fn cold_query_place_fits_64_mib_image() {
    publish(Place::Query, IMAGE_BYTES, PUBLISH_BYTES);
}

#[test]
fn cold_web_place_fits_64_mib_image() {
    publish(Place::Web, IMAGE_BYTES, PUBLISH_BYTES);
}

#[test]
fn cold_dedicated_image_over_limit_refuses_before_retention() {
    publish(Place::Query, 1, PUBLISH_BYTES);
}

#[test]
fn publisher_compiler_jobs_fit_the_memory_allowance_and_operator_cap() {
    for (child, request, expected) in [
        (PublishChild::Build, None, "2"),
        (PublishChild::Gate, Some("32"), "2"),
        (PublishChild::Build, Some("1"), "1"),
    ] {
        let mut command = Command::new("sh");
        command.env_clear().args([
            "-c",
            r#"test "$HIRSEL_NO_RESIDENT" = 1 && printf %s "$HIRSEL_JOBS""#,
        ]);
        if let Some(jobs) = request {
            command.env("HIRSEL_JOBS", jobs);
        }
        let result = super::super::super::admit::bounded::run(
            &mut command,
            None,
            child,
            PublishLimits {
                cpu_seconds: 10,
                memory_bytes: 1 << 30,
                wall_ms: 10_000,
            },
            &Default::default(),
            Instant::now() + Duration::from_secs(10),
            Some(64),
            64,
            "compiler jobs",
        )
        .unwrap()
        .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, expected.as_bytes());
    }
}

fn stage_packages(session: &mut std::os::unix::net::UnixStream, packages: &[[u8; 32]]) {
    use hirsel_pkg::package_content::{Root, vendored};
    let id = attempt(2);
    let entries: Vec<_> = packages
        .iter()
        .map(|&root| vendored(Root(root)).unwrap().unwrap().encoded)
        .collect();
    let manifest = packages
        .iter()
        .zip(&entries)
        .map(|(&root, bytes)| PackageRoot {
            root,
            len: bytes.len() as u64,
        })
        .collect();
    assert_eq!(
        ask(session, Request::StagePackages(id, manifest, vec![])),
        Event::AssetsNeed(
            id,
            packages.iter().map(|root| root.to_vec()).collect(),
            true
        )
    );
    for bytes in entries {
        for chunk in bytes.chunks(65536) {
            assert_eq!(
                ask(session, Request::StageAssetsData(id, chunk.to_vec())),
                Event::AssetsAccepted(id)
            );
        }
    }
    assert_eq!(
        ask(session, Request::StageAssetsEnd(id)),
        Event::PackagesStaged(id)
    );
}

fn stage_site(session: &mut std::os::unix::net::UnixStream) {
    use sha2::{Digest, Sha256};
    let files = [
        ("web/app.js", b"console.log(1)".as_slice()),
        ("web/index.html", br#"<script src="/app.js"></script>"#),
    ];
    let manifest = files
        .iter()
        .map(|(path, bytes)| ManifestFile {
            path: (*path).into(),
            digest: Sha256::digest(bytes).to_vec(),
            len: bytes.len() as u64,
        })
        .collect();
    let id = attempt(3);
    let needed = ask(
        session,
        Request::StageAssets(
            group(),
            id,
            vec!["web".into()],
            manifest,
            u64::MAX,
            Some(ClassAssetReuse {
                byte_limit: 255,
                generations: vec![],
            }),
        ),
    );
    let Event::AssetsNeed(_, digests, true) = needed else {
        panic!("{needed:?}")
    };
    assert_eq!(digests.len(), 2);
    for digest in digests {
        let (_, bytes) = files
            .iter()
            .find(|(_, bytes)| Sha256::digest(bytes).as_slice() == digest)
            .unwrap();
        assert_eq!(
            ask(session, Request::StageAssetsData(id, bytes.to_vec())),
            Event::AssetsAccepted(id)
        );
    }
    assert!(
        matches!(ask(session, Request::StageAssetsEnd(id)), Event::AssetsStaged(a, _) if a == id)
    );
}

#[test]
fn cold_reviewed_site_fits_1_gib_publisher_and_64_mib_image() {
    publish(Place::ReviewedSite, IMAGE_BYTES, PUBLISH_BYTES);
}

#[test]
fn tiny_reviewed_site_publisher_reports_build_memory() {
    publish(Place::ReviewedSite, IMAGE_BYTES, 64 << 20);
}
