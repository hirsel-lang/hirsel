use super::*;
use crate::{PathPolicy, statements};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use flate2::{Compression, write::GzEncoder};
use hirsel_config_schema::{
    Config, Limits,
    product_v1::{HostInventoryV1, HostOs, PayloadEntry},
};
use ring::signature::{Ed25519KeyPair, KeyPair as _};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    sync::{Arc, Mutex},
};
use ureq::{
    Agent, Body, SendBody,
    http::{Request as HttpRequest, Response},
    middleware::MiddlewareNext,
};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const BASE: &str = "https://mirror.example/bytes";

type Files = BTreeMap<String, Vec<u8>>;

#[derive(Clone, Default)]
struct Web {
    files: Arc<Mutex<Files>>,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Web {
    fn attach(&self, source: &ReleaseSource) {
        let web = self.clone();
        source.set_test_agent(
            Agent::config_builder()
                .middleware(
                    move |request: HttpRequest<SendBody>, _: MiddlewareNext<'_>| {
                        let url = request.uri().to_string();
                        assert!(!request.headers().contains_key("authorization"));
                        web.requests.lock().unwrap().push(url.clone());
                        let files = web.files.lock().unwrap();
                        let (status, data) = match files.get(&url) {
                            Some(bytes) => (200, bytes.clone()),
                            None => (404, Vec::new()),
                        };
                        Ok(Response::builder()
                            .status(status)
                            .body(Body::builder().data(data))?)
                    },
                )
                .build()
                .new_agent(),
        );
    }

    fn put(&self, url: String, data: &[u8]) {
        self.files.lock().unwrap().insert(url, data.to_vec());
    }

    fn asset_requests(&self) -> Vec<String> {
        std::mem::take(&mut *self.requests.lock().unwrap())
            .into_iter()
            .filter(|url| !url.starts_with("https://hirsel.ai/releases/v2/"))
            .collect()
    }
}

struct TestRelease {
    tag: Tag,
    record: Digest,
    archive: Vec<u8>,
    image: Vec<u8>,
}

impl TestRelease {
    fn names(&self) -> [String; 2] {
        [format!("hirsel-launcher-{HOST}"), self.tag.asset(HOST)]
    }

    fn assets(&self) -> impl Iterator<Item = (String, &[u8])> {
        self.names()
            .into_iter()
            .zip([self.image.as_slice(), &self.archive])
    }
}

struct Published {
    web: Web,
    bytes: ReleaseSource,
    root: [u8; 32],
    grants: Vec<u8>,
    signer: Ed25519KeyPair,
}

impl Published {
    fn new() -> Self {
        let web = Web::default();
        let bytes = ReleaseSource::published();
        web.attach(&bytes);
        let root = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let signer = Ed25519KeyPair::from_seed_unchecked(&[8; 32]).unwrap();
        let payload = json!({"schema": 2, "sequence": 1, "keys": [{
            "role": "record", "scope": "*", "public_key": STANDARD.encode(signer.public_key()),
        }]});
        let grants = statements::authorize(&root, &serde_json::to_vec(&payload).unwrap()).unwrap();
        web.put("https://hirsel.ai/releases/v2/keys.json".into(), &grants);
        Self {
            web,
            bytes,
            root: root.public_key().as_ref().try_into().unwrap(),
            grants,
            signer,
        }
    }

    fn release(&self, version: &str) -> TestRelease {
        let tag: Tag = version.parse().unwrap();
        let archive = archive(version);
        let image = format!("fixture launcher for {version}").into_bytes();
        let payload = serde_json::to_vec(&json!({
            "schema": 3, "tag": tag.canonical(), "class": "stable", "commit": COMMIT,
            "published_at": 1700000000, "sums_sha256": Digest::of(b"fixture sums"),
            "hosts": [{
                "host": HOST, "name": tag.asset(HOST), "size": archive.len(),
                "sha256": Digest::of(&archive), "targets": [HOST],
                "assets": [{
                    "role": "launcher", "name": format!("hirsel-launcher-{HOST}"), "host": HOST,
                    "sha256": Digest::of(&image),
                }],
            }],
        }))
        .unwrap();
        let trust = statements::Trust::update(&self.root, &self.grants, 0).unwrap();
        let signed = statements::sign_record(&trust, &self.signer, &payload, &tag).unwrap();
        let record = Digest::of(&payload);
        let encoded_tag = tag.canonical().replace('+', "%2B");
        for path in [format!("tags/{encoded_tag}"), format!("records/{record}")] {
            self.web.put(
                format!("https://hirsel.ai/releases/v2/{path}.json"),
                &signed,
            );
        }
        TestRelease {
            tag,
            record,
            archive,
            image,
        }
    }

    fn authority(&self) -> Authority<'_> {
        Authority {
            root: &self.root,
            grants: &self.grants,
            ..Authority::production(&self.bytes)
        }
    }
}

fn archive(version: &str) -> Vec<u8> {
    let contract = HostInventoryV1::read(
        include_bytes!("../../../../tools/sdk-dist/host-inventory-v1.hcfg"),
        Limits::default(),
    )
    .unwrap();
    let host = contract
        .hosts
        .iter()
        .find(|(host, _)| host == HOST)
        .unwrap();
    let (floor, llvm) = match &host.1 {
        HostOs::Linux(floor) => (
            json!({
                "glibc": floor.glibc, "interpreter": floor.interpreter,
                "shared_libraries": floor.shared_libraries,
            }),
            "lib/libLLVM.so.1",
        ),
        HostOs::Darwin => (serde_json::Value::Null, "lib/libLLVM.1.dylib"),
    };
    let runtime = "runtime/hirsel.a";
    let helper = "runtime/hirsel-exec-helper";
    let link = "link/host.json";
    let kit = format!("link/kit/{HOST}/stub");
    let mut payload = contract.payload;
    payload.assembly.extend([
        PayloadEntry::Executable(helper.into()),
        PayloadEntry::Data(runtime.into()),
        PayloadEntry::Data(link.into()),
        PayloadEntry::Data(kit),
        PayloadEntry::Data(llvm.into()),
    ]);
    let compiler = format!(
        r#"#!/bin/sh
case "$1" in
    --version) printf 'hirsel {version}\n' ;;
    env) printf '{{"version":"{version}","target":"{HOST}","installed_root":"%s","products":{{"core":{{"registered":true}},"std":{{"registered":true}}}}}}\n' "${{0%/*}}" ;;
    *) exit 2 ;;
esac
"#,
    );
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let mut append = |name: &str, data: &[u8], mode| {
        let mut header = tar::Header::new_gnu();
        header.set_mode(mode);
        header.set_size(data.len() as u64);
        tar.append_data(&mut header, name, data).unwrap();
    };
    let mut roles = BTreeMap::new();
    let mut files = BTreeMap::new();
    for (role, entries) in [
        ("assembly", payload.assembly),
        ("certificates", payload.certificates),
        ("fleet", payload.fleet),
        ("ingress", payload.ingress),
        ("platform", payload.platform),
        ("serving-pack", vec![payload.serving_pack]),
        ("storage", payload.storage),
    ] {
        let mut paths = Vec::new();
        for entry in entries {
            let (path, mode) = match entry {
                PayloadEntry::Data(path) => (path, 0o644),
                PayloadEntry::Executable(path) => (path, 0o755),
            };
            files
                .entry(path.clone())
                .and_modify(|current| *current |= mode)
                .or_insert(mode);
            paths.push(path);
        }
        paths.sort();
        roles.insert(role, paths);
    }
    files.remove("hirsel");
    files.remove("hirsel-core-toolchain.json");
    for (path, mode) in files {
        append(&path, path.as_bytes(), mode);
    }
    append("hirsel", compiler.as_bytes(), 0o755);
    for (name, data) in [
        (
            "hirsel-host.json",
            json!({"version": 1, "target": HOST, "linux_floor": floor, "roles": roles}),
        ),
        (
            "hirsel-build.json",
            json!({"commit": COMMIT, "hirsel_sha256": Digest::of(compiler.as_bytes())}),
        ),
        (
            "hirsel-core-toolchain.json",
            json!({
                "version": 1, "runtimes": [{"path": runtime, "target": HOST}],
                "links": {HOST: link}, "exec_helpers": {HOST: helper},
            }),
        ),
    ] {
        append(name, &serde_json::to_vec(&data).unwrap(), 0o644);
    }
    tar.into_inner().unwrap().finish().unwrap()
}

fn install(home: &Path, release: &TestRelease, authority: &Authority<'_>) {
    bootstrap(
        &Bootstrap {
            prefix: home,
            channel: &crate::Channel::Exact(release.tag.clone()),
            path: PathPolicy::NoModify,
            mode: Extent::Apply,
            check_path: false,
        },
        authority,
    )
    .unwrap();
}

fn upgrade_to(
    home: &Path,
    release: &TestRelease,
    flags: &[&str],
    authority: &Authority<'_>,
) -> Result<i32> {
    let args = ["upgrade", "--version"]
        .into_iter()
        .map(Into::into)
        .chain([release.tag.canonical().into()])
        .chain(flags.iter().copied().map(Into::into))
        .collect();
    let invocation = Invocation::parse(home, args, None)?;
    upgrade::run(
        home,
        &home.join("bin/hirsel"),
        &invocation,
        authority,
        upgrade::contract(&invocation.arguments),
    )
}

#[test]
fn asset_mirror_https_upgrade_fails_closed() {
    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().canonicalize().unwrap().join("home");
    let published = Published::new();
    let old = published.release("9.0.0");
    let skipped = published.release("9.0.1");
    let next = published.release("9.1.0+build.1");
    for release in [&old, &next] {
        let tag = release.tag.canonical().replace('+', "%2B");
        for (name, data) in release.assets() {
            let name = name.replace('+', "%2B");
            published.web.put(
                format!("https://github.com/hirsel-lang/hirsel/releases/download/{tag}/{name}"),
                data,
            );
        }
    }
    install(&home, &old, &published.authority());
    assert_eq!(published.web.asset_requests().len(), 2);
    fs::remove_file(
        home.join(".install/archives")
            .join(Digest::of(&old.archive).to_string()),
    )
    .unwrap();
    let mirror = ReleaseSource::mirror(BASE.as_ref(), DOWNLOAD_BASE).unwrap();
    published.web.attach(&mirror);
    let authority = published.authority().with_assets(&mirror);
    let active = home.join(".install/default.json");
    let before = fs::read(&active).unwrap();
    let image = format!("{BASE}/v9.1.0%2Bbuild.1/hirsel-launcher-{HOST}");
    let archive = format!("{BASE}/v9.1.0%2Bbuild.1/hirsel-v9.1.0%2Bbuild.1-{HOST}.tar.gz");
    for (flags, code) in [(&["--check"][..], 1), (&["--dry-run"][..], 0)] {
        assert_eq!(upgrade_to(&home, &next, flags, &authority).unwrap(), code);
        assert_eq!(fs::read(&active).unwrap(), before);
        assert!(published.web.asset_requests().is_empty());
    }
    let missing = upgrade_to(&home, &next, &[], &authority).unwrap_err();
    assert_eq!(missing.code, Code::ReleaseMissing);
    assert!(
        missing
            .detail
            .contains("release mirror is missing hirsel-launcher-")
    );
    assert_eq!(published.web.asset_requests(), [image.clone()]);
    assert_eq!(fs::read(&active).unwrap(), before);

    published.web.put(image.clone(), &next.image);
    let missing = upgrade_to(&home, &next, &[], &authority).unwrap_err();
    assert_eq!(missing.code, Code::ReleaseMissing);
    assert!(
        missing
            .detail
            .contains("release mirror is missing hirsel-v")
    );
    assert_eq!(
        published.web.asset_requests(),
        [image.clone(), archive.clone()]
    );
    assert_eq!(fs::read(&active).unwrap(), before);

    published
        .web
        .put(archive.clone(), &vec![0; next.archive.len()]);
    let corrupt = upgrade_to(&home, &next, &[], &authority).unwrap_err();
    assert_eq!(corrupt.code, Code::IntegrityFailure);
    assert!(corrupt.detail.contains("checksum mismatch"));
    assert_eq!(
        published.web.asset_requests(),
        [image.clone(), archive.clone()]
    );
    assert_eq!(fs::read(&active).unwrap(), before);
    assert_eq!(fs::read(home.join("bin/hirsel")).unwrap(), old.image);

    published.web.put(archive.clone(), &next.archive);
    assert_eq!(upgrade_to(&home, &next, &[], &authority).unwrap(), 0);
    assert_eq!(published.web.asset_requests(), [image, archive]);
    assert!(
        !home
            .join("toolchains")
            .join(skipped.tag.canonical())
            .exists()
    );
    assert_eq!(
        default_release(state(&home).unwrap().as_ref())
            .unwrap()
            .unwrap()
            .record,
        next.record
    );
    assert_eq!(upgrade_to(&home, &old, &[], &authority).unwrap(), 0);
    assert_eq!(upgrade_to(&home, &next, &[], &authority).unwrap(), 0);
    assert!(published.web.asset_requests().is_empty());
}

#[test]
fn asset_mirror_flat_file_worker_and_offline() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().canonicalize().unwrap();
    let mirror = root.join("flat mirror");
    fs::create_dir(&mirror).unwrap();
    let base = format!("file://{}", mirror.display());
    let published = Published::new();
    let release = published.release("9.0.1");
    let home = root.join("home");
    let [image, archive] = release.names();
    fs::write(mirror.join(&archive), &release.archive).unwrap();
    let real_image = root.join("real-image");
    fs::write(&real_image, &release.image).unwrap();
    let run_worker = || {
        crate::worker::run(
            [
                OsStr::new("install"),
                OsStr::new("--prefix"),
                home.as_os_str(),
                OsStr::new("--version"),
                OsStr::new("9.0.1"),
                OsStr::new("--no-modify-path"),
                OsStr::new("--asset-base"),
                base.as_ref(),
            ]
            .into_iter()
            .map(Into::into)
            .collect(),
            &published.authority(),
        )
    };
    std::os::unix::fs::symlink(&real_image, mirror.join(&image)).unwrap();
    assert_eq!(run_worker().unwrap_err().code, Code::Filesystem);
    fs::remove_file(mirror.join(&image)).unwrap();
    let fifo = mirror.join(&image);
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(run_worker().unwrap_err().code, Code::IntegrityFailure);
    fs::remove_file(fifo).unwrap();
    assert!(!home.join("bin/hirsel").exists());
    fs::write(mirror.join(&image), &release.image).unwrap();
    assert_eq!(run_worker().unwrap(), 0);
    assert_eq!(fs::read(home.join("bin/hirsel")).unwrap(), release.image);
    assert!(published.web.asset_requests().is_empty());

    let source = ReleaseSource::mirror(base.as_ref(), DOWNLOAD_BASE).unwrap();
    let authority = published.authority().with_assets(&source);
    let uncached = published.release("9.0.2");
    for (name, data) in uncached.assets() {
        fs::write(mirror.join(name), data).unwrap();
    }
    let project = root.join("project");
    fs::create_dir(&project).unwrap();
    let manifest = format!(
        r#"pkg_v1.Package(toolchain: Some(ToolchainPin(request: "9.0.2", release: "9.0.2", record_sha256: "{}")))"#,
        uncached.record,
    );
    fs::write(project.join("hirsel.hcfg"), &manifest).unwrap();
    let command = |arguments: &[&str], offline| {
        let invocation = Invocation::parse(
            &project,
            arguments.iter().copied().map(Into::into).collect(),
            offline,
        )
        .unwrap();
        dispatch(&home, &home.join("bin/hirsel"), &invocation, &authority)
    };
    command(
        &[
            "toolchain",
            "setup",
            "resolve",
            "--checkout-root",
            project.to_str().unwrap(),
        ],
        None,
    )
    .unwrap();
    let record = uncached.record.to_string();
    let install = ["toolchain", "setup", "install", "--record", &record];
    let refused = command(&install, Some(OsStr::new("1"))).unwrap_err();
    assert_eq!(refused.code, Code::ReleaseMissing);
    let generation = home
        .join("toolchains/v9.0.2")
        .join(HOST)
        .join(Digest::of(&uncached.archive).to_string());
    assert!(!generation.exists());
    command(&install, None).unwrap();
    let compiler = generation.join("hirsel");
    let archive_of = |image: &Path| {
        crate::installed_archive(
            &compiler,
            &image.metadata().unwrap(),
            &generation,
            "9.0.2",
            HOST,
        )
    };
    assert_eq!(archive_of(&compiler), Some(Digest::of(&uncached.archive)));
    assert_eq!(archive_of(&home.join("bin/hirsel")), None);
    assert_eq!(
        fs::read_to_string(project.join("hirsel.hcfg")).unwrap(),
        manifest
    );
    fs::rename(mirror, root.join("unavailable")).unwrap();
    let input = root.join("supplied");
    let export = root.join("export");
    let offline = Some(OsStr::new("1"));
    let supplied = [&install[..], &["--archive", input.to_str().unwrap()]].concat();
    let bytes = fs::read(generation.join("hirsel")).unwrap();
    let active = fs::read(home.join(".install/default.json")).unwrap();
    let cache = home
        .join(".install/archives")
        .join(Digest::of(&uncached.archive).to_string());
    let mut corrupt = uncached.archive.clone();
    corrupt[0] ^= 1;
    for data in [
        &corrupt[..],
        &uncached.archive[..uncached.archive.len() - 1],
    ] {
        fs::write(&input, data).unwrap();
        let failure = command(&supplied, offline).unwrap_err();
        assert_eq!(failure.code, Code::IntegrityFailure);
        assert_eq!(failure.field, Some("archive"));
        assert_eq!(fs::read(&cache).unwrap(), uncached.archive);
        assert_eq!(fs::read(generation.join("hirsel")).unwrap(), bytes);
        assert_eq!(
            fs::read(home.join(".install/default.json")).unwrap(),
            active
        );
    }
    fs::remove_file(&input).unwrap();
    assert_eq!(
        command(&supplied, offline).unwrap_err().code,
        Code::Filesystem
    );
    let exporting = [
        &install[..],
        &["--export-archive", export.to_str().unwrap()],
    ]
    .concat();
    fs::write(&cache, &corrupt).unwrap();
    assert_eq!(
        command(&exporting, offline).unwrap_err().code,
        Code::IntegrityFailure
    );
    assert!(!export.exists());
    fs::write(&input, &uncached.archive).unwrap();
    command(&supplied, offline).unwrap();
    command(&exporting, offline).unwrap();
    assert_eq!(fs::read(&export).unwrap(), uncached.archive);
    assert_eq!(
        command(&exporting, offline).unwrap_err().field,
        Some("export-archive")
    );
    command(&install, Some(OsStr::new("1"))).unwrap();
    command(&install, None).unwrap();
    assert!(published.web.asset_requests().is_empty());

    let empty = root.join("empty");
    let catalog = root.join("catalog");
    for (url, data) in published.web.files.lock().unwrap().iter() {
        let local = catalog.join(url.strip_prefix("https://hirsel.ai/releases/v2/").unwrap());
        fs::create_dir_all(local.parent().unwrap()).unwrap();
        fs::write(local, data).unwrap();
    }
    let seed = |arguments: &[&str]| {
        let invocation = Invocation::parse(
            &project,
            arguments.iter().copied().map(Into::into).collect(),
            offline,
        )
        .unwrap();
        dispatch(&empty, &root.join("launcher"), &invocation, &authority)
    };
    seed(&[
        "toolchain",
        "setup",
        "resolve",
        "--catalog",
        catalog.to_str().unwrap(),
        "--checkout-root",
        project.to_str().unwrap(),
    ])
    .unwrap();
    assert_eq!(seed(&install).unwrap_err().code, Code::ReleaseMissing);
    seed(&[&install[..], &["--archive", export.to_str().unwrap()]].concat()).unwrap();
    let seeded = empty.join(generation.strip_prefix(&home).unwrap());
    assert_eq!(fs::read(seeded.join("hirsel")).unwrap(), bytes);
    assert_eq!(
        fs::read(
            empty
                .join(".install/archives")
                .join(Digest::of(&uncached.archive).to_string())
        )
        .unwrap(),
        uncached.archive
    );
    assert!(published.web.requests.lock().unwrap().is_empty());
}

#[test]
fn archive_promotion_across_interruption() {
    use crate::{Barrier, Hooks};
    use std::os::unix::fs::MetadataExt;

    struct During<F>(F);
    impl<F: Fn()> Hooks for During<F> {
        fn after(&self, barrier: Barrier) {
            if barrier == Barrier::Extract {
                (self.0)();
            }
        }
    }
    struct Crash;
    impl Hooks for Crash {
        fn after_archive_rename(&self) {
            std::process::exit(86);
        }
    }
    const CHILD: &str = "HIRSEL_TEST_PROMOTION_PREFIX";
    let published = Published::new();
    let old = published.release("9.0.0");
    let next = published.release("9.1.0");
    for release in [&old, &next] {
        for (name, data) in release.assets() {
            published
                .web
                .put(format!("{BASE}/{}/{name}", release.tag.canonical()), data);
        }
    }
    let mirror = ReleaseSource::mirror(BASE.as_ref(), DOWNLOAD_BASE).unwrap();
    published.web.attach(&mirror);
    let authority = published.authority().with_assets(&mirror);
    if let Some(home) = std::env::var_os(CHILD) {
        upgrade_to(
            Path::new(&home),
            &next,
            &[],
            &Authority {
                hooks: &Crash,
                ..authority
            },
        )
        .unwrap();
        panic!("did not reach archive rename");
    }
    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().canonicalize().unwrap().join("home");
    let state = home.join(".install");
    let partial = |r: &TestRelease| {
        state.join(format!(
            "partial-{}-{}",
            Digest::of(&r.archive),
            r.archive.len()
        ))
    };
    let staged = partial(&next);
    let cached = |release: &TestRelease| {
        state
            .join("archives")
            .join(Digest::of(&release.archive).to_string())
    };
    let observe = std::cell::Cell::new(0);
    install(
        &home,
        &old,
        &Authority {
            hooks: &During(|| {
                let file = fs::metadata(partial(&old)).unwrap();
                assert_eq!(file.len(), old.archive.len() as u64);
                observe.set(file.ino());
                assert!(!cached(&old).exists());
            }),
            ..authority
        },
    );
    assert_eq!(fs::metadata(cached(&old)).unwrap().ino(), observe.get());
    assert_eq!(fs::read(cached(&old)).unwrap(), old.archive);
    let active = state.join("default.json");
    let before = fs::read(&active).unwrap();
    let target = home
        .join("toolchains/v9.1.0")
        .join(HOST)
        .join(Digest::of(&next.archive).to_string());
    for swap in [false, true] {
        let sabotage = During(|| {
            if swap {
                fs::rename(&staged, state.join("moved")).unwrap();
                fs::copy(state.join("moved"), &staged).unwrap();
            }
            fs::write(&staged, vec![0; next.archive.len()]).unwrap();
        });
        let error = upgrade_to(
            &home,
            &next,
            &[],
            &Authority {
                hooks: &sabotage,
                ..authority
            },
        )
        .unwrap_err();
        assert_eq!(error.code, Code::IntegrityFailure);
        assert!(
            matches!(
                error.detail.as_str(),
                "archive changed during admission" | "verified archive was replaced"
            ),
            "{error:?}"
        );
        assert_eq!(fs::read(&active).unwrap(), before);
        assert!(!cached(&next).exists() && !staged.exists() && !target.exists());
        assert!(!state.join("staging-generation").exists());
    }
    let competing = During(|| {
        let failure = upgrade_to(&home, &next, &[], &authority).unwrap_err();
        assert_eq!(failure.code, Code::Busy);
        assert_eq!(fs::read(&active).unwrap(), before);
        assert!(!cached(&next).exists());
        fs::remove_file(&staged).unwrap();
    });
    let failure = upgrade_to(
        &home,
        &next,
        &[],
        &Authority {
            hooks: &competing,
            ..authority
        },
    )
    .unwrap_err();
    assert_eq!(failure.code, Code::IntegrityFailure);
    assert!(!cached(&next).exists());

    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "launcher::mirror_laws::archive_promotion_across_interruption",
        ])
        .env(CHILD, &home)
        .status()
        .unwrap();
    assert_eq!(child.code(), Some(86));
    assert_eq!(fs::read(&active).unwrap(), before);
    assert_eq!(fs::read(cached(&next)).unwrap(), next.archive);
    assert!(!target.exists());
    published.web.asset_requests();
    assert_eq!(upgrade_to(&home, &next, &[], &authority).unwrap(), 0);
    assert_eq!(
        published.web.asset_requests(),
        [format!("{BASE}/v9.1.0/hirsel-launcher-{HOST}")]
    );
    assert!(target.join("hirsel").is_file());
    assert_ne!(fs::read(&active).unwrap(), before);
}

#[test]
fn asset_mirror_refuses_ambiguous_bases() {
    for base in [
        "",
        "http://example.test",
        "https://user@example.test",
        "https://example.test:bad",
        "https://example.test/path?q",
        "https://example.test/path#fragment",
        "https://example.test/../a",
        "https://example.test//a",
        "https://example.test/a%2Fb",
        "https://example.test/%2e%2e/a",
        "https://example.test/a%5cb",
        "file://elsewhere/var/releases",
        "file://relative",
        "file:////releases",
        "file:///var/../releases",
        "file:///var/releases?query",
        "file:///var/releases#fragment",
        "file:///var/a%2fb",
        "file:///var/a\\b",
    ] {
        let Err(error) = ReleaseSource::mirror(base.as_ref(), DOWNLOAD_BASE) else {
            panic!("accepted {base:?}");
        };
        assert_eq!(error.code, Code::InvalidInput, "{base}");
        assert_eq!(error.field, Some(DOWNLOAD_BASE), "{base}");
    }
}

#[test]
fn interrupted_host_download() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Reply {
        Cut(usize),
        Resume,
        Ignore,
        WrongRange,
        WrongLength,
        Encoded,
        WrongTarget,
        Expired,
        ChangedPrefix,
        Revoked(usize),
    }
    let published = Published::new();
    let release = published.release("9.0.0");
    let other = published.release("9.1.0");
    let data = [&release, &other]
        .into_iter()
        .flat_map(|r| {
            r.assets()
                .map(|(name, bytes)| (format!("/{}/{name}", r.tag.canonical()), bytes.to_vec()))
        })
        .collect::<Files>();
    let work = tempfile::tempdir().unwrap();
    let root = work.path().canonicalize().unwrap();
    let slow = root.join("10-Resume");
    let homes = root.clone();
    let once = std::sync::Once::new();
    let replies = Arc::new(Mutex::new((Reply::Resume, Vec::new())));
    let script = replies.clone();
    let mirror = crate::transport::tests::mirror(move |path, range| {
        let bytes = &data[path];
        let size = bytes.len();
        let full = |n| {
            [
                format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
                &bytes[..n],
            ]
            .concat()
        };
        if path.ends_with(&format!("hirsel-launcher-{HOST}")) {
            assert!(range.is_none());
            return full(size);
        }
        once.call_once(|| {
            let start = std::time::Instant::now();
            let writer = super::lock(&slow, false).unwrap().unwrap();
            let acquired = start.elapsed();
            let held = std::time::Instant::now();
            assert_eq!(generations::collect(&writer, false, false).unwrap_err().code, Code::Busy);
            assert_eq!(super::remove_managed(&writer, true).err().unwrap().code, Code::Busy);
            std::thread::sleep(std::time::Duration::from_millis(250));
            let elapsed = held.elapsed();
            drop(writer);
            eprintln!("stalled HTTPS, competing prefix writer acquired in {acquired:?}, held for {elapsed:?}");
        });
        let mut state = script.lock().unwrap();
        state.1.push(range.map(str::to_owned));
        let reply = state.0;
        if let Reply::Revoked(percent) = reply {
            let home = homes.join(format!("{percent}-{reply:?}"));
            let writer = super::lock(&home, false).unwrap().unwrap();
            let root = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
            let keys = br#"{"schema":2,"sequence":2,"keys":[]}"#;
            let envelope = statements::authorize(&root, keys).unwrap();
            fsx::write_record(
                writer.state(),
                "release-keys.json",
                &json!({
                    "sequence": 2, "digest": Digest::of(keys),
                    "envelope": String::from_utf8(envelope).unwrap(),
                }),
            )
            .unwrap();
        }
        match reply {
            Reply::Cut(n) => full(n),
            Reply::Ignore | Reply::WrongTarget | Reply::Expired => full(size),
            _ => {
                let start: usize = range
                    .unwrap()
                    .strip_prefix("bytes=")
                    .unwrap()
                    .strip_suffix('-')
                    .unwrap()
                    .parse()
                    .unwrap();
                let first = start + usize::from(reply == Reply::WrongRange);
                let length = size - start + usize::from(reply == Reply::WrongLength);
                let encoding = if reply == Reply::Encoded {
                    "Content-Encoding: gzip\r\n"
                } else {
                    ""
                };
                [format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {first}-{}/{size}\r\nContent-Length: {length}\r\n{encoding}Connection: close\r\n\r\n",size-1).as_bytes(), &bytes[start..]].concat()
            }
        }
    });
    let authority = published.authority().with_assets(&mirror);
    for percent in [10, 50, 90] {
        let n = release.archive.len() * percent / 100;
        for reply in [
            Reply::Resume,
            Reply::Ignore,
            Reply::WrongTarget,
            Reply::Expired,
            Reply::WrongRange,
            Reply::WrongLength,
            Reply::Encoded,
            Reply::ChangedPrefix,
            Reply::Revoked(percent),
        ] {
            let home = root.join(format!("{percent}-{reply:?}"));
            let run = |r: &TestRelease| {
                bootstrap(
                    &Bootstrap {
                        prefix: &home,
                        channel: &crate::Channel::Exact(r.tag.clone()),
                        path: PathPolicy::NoModify,
                        mode: Extent::Apply,
                        check_path: false,
                    },
                    &authority,
                )
            };
            *replies.lock().unwrap() = (Reply::Cut(n), Vec::new());
            let failure = run(&release).err().unwrap();
            assert!(
                matches!(failure.code, Code::IntegrityFailure | Code::Unavailable),
                "{failure:?}"
            );
            let state = home.join(".install");
            let partial = state.join(format!(
                "partial-{}-{}",
                Digest::of(&release.archive),
                release.archive.len()
            ));
            assert_eq!(fs::read(&partial).unwrap(), &release.archive[..n]);
            assert!(!state.join("archives").exists() && !state.join("default.json").exists());
            if reply == Reply::ChangedPrefix || reply == Reply::Ignore {
                fs::write(&partial, vec![0; n]).unwrap();
            }
            if reply == Reply::Expired {
                fs::File::open(&partial)
                    .unwrap()
                    .set_modified(std::time::UNIX_EPOCH)
                    .unwrap();
            }
            replies.lock().unwrap().0 = reply;
            let target = if reply == Reply::WrongTarget {
                &other
            } else {
                &release
            };
            let result = run(target);
            assert_eq!(
                replies.lock().unwrap().1,
                [
                    None,
                    (!matches!(reply, Reply::WrongTarget | Reply::Expired))
                        .then(|| format!("bytes={n}-"))
                ]
            );
            assert!(!partial.exists());
            let cache = state
                .join("archives")
                .join(Digest::of(&target.archive).to_string());
            if matches!(
                reply,
                Reply::Resume | Reply::Ignore | Reply::WrongTarget | Reply::Expired
            ) {
                result.unwrap();
                assert_eq!(fs::read(cache).unwrap(), target.archive);
                assert_eq!(fs::read(home.join("bin/hirsel")).unwrap(), target.image);
            } else {
                let failure = result.err().unwrap();
                assert_eq!(
                    failure.code,
                    Code::IntegrityFailure,
                    "{reply:?}: {failure:?}"
                );
                if matches!(reply, Reply::Revoked(_)) {
                    assert_eq!(failure.detail, "unauthorized signer for release scope");
                    assert!(!home.join("toolchains").exists() && !home.join("bin/hirsel").exists());
                }
                assert!(!cache.exists() && !state.join("default.json").exists());
            }
        }
    }
}
