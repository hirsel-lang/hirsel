//! Lowering a checked release onto host registrations: the desired state depends only on the
//! release, and operator settings must name what the release declares.
use super::{Declaration, open_release, settle};
use std::{fs, path::Path, sync::OnceLock};

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A hosted Place behind one public site with a memory limit, and a job that waits for nothing.
fn project(memory: u64) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "hirsel.hcfg",
        r#"pkg_v1.Workspace(members: ["api", "seed"])"#,
    );
    for (i, member) in ["api", "seed"].into_iter().enumerate() {
        write(
            root,
            &format!("{member}/hirsel.hcfg"),
            &format!(
                r#"pkg_v1.Package(name: "local/p{i}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([Clock]))))"#
            ),
        );
        write(
            root,
            &format!("{member}/main.hirsel"),
            "pub fn main() -> Result[(), ()] { Ok(()) }",
        );
    }
    write(
        root,
        "app.hirsel",
        &format!(
            r#"pub fn compose() -> app.App {{
    let api = app.place("api", "api")
    let seed = app.place("seed", "seed")
    app.new("release", [app.host(api), app.job(seed), http.publish(http.site("api.example.test", api)), app.limits(api, {memory}u64)])
}}
"#
        ),
    );
    dir
}

fn lower(root: &Path, settings: &[&str]) -> Result<Declaration, String> {
    static STORE: OnceLock<tempfile::TempDir> = OnceLock::new();
    let store = STORE.get_or_init(|| tempfile::tempdir().unwrap());
    let (evaluator, mut plan) = open_release(
        hirsel_compiler_id::IDENTITY,
        store.path(),
        root,
        false,
        None,
    )
    .map_err(|d| d.to_string())?
    .ok_or("no composition")?;
    settle(&mut plan)?;
    let capture = evaluator.revalidate(&plan).map_err(|d| d.to_string())?;
    let settings = settings.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    Declaration::from_plan(&plan, &capture, &settings).map_err(|e| e.to_string())
}

#[test]
fn release_checks_the_selected_store_before_standalone_fallback() {
    use hirsel_test_platform::process;
    if std::env::var("HIRSEL_CACHE_DIR").as_deref() != Ok("relative-cache") {
        let mut child = process::command();
        child.env("HIRSEL_CACHE_DIR", "relative-cache");
        process::run_exactly(child, std::thread::current().name().unwrap());
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let open = |packages| {
        open_release(hirsel_compiler_id::IDENTITY, root, root, true, packages)
            .err()
            .expect("invalid store or standalone --package-store")
    };
    assert_eq!(
        open(None).to_string(),
        "APP-STORE: HIRSEL_CACHE_DIR must be absolute"
    );
    assert_eq!(
        open(Some(root)).to_string(),
        "APP-STORE: --package-store requires an app.hirsel composition"
    );
}

/// Two checkouts of one release at different paths lower to the same desired bytes, so a host
/// path never reaches what an approval reviewed; a declared limit does.
#[test]
fn desired_state_excludes_the_host_environment() {
    let [one, two, larger] = [project(1 << 26), project(1 << 26), project(1 << 27)];
    let [one, two, larger] = [&one, &two, &larger].map(|p| lower(p.path(), &[]).unwrap());
    assert_eq!(one.desired, two.desired);
    assert_eq!(one.desired_digest, two.desired_digest);
    assert_ne!(one.desired_digest, larger.desired_digest);
    assert_eq!(one.group("api").unwrap().registration.memory, Some(1 << 26));
}

/// A per-Place operator setting must name a Place of this release, and a target triple must be
/// the selected host's.
#[test]
fn settings_name_declared_places_and_the_host_target() {
    let p = project(1 << 26);
    let tenant = lower(p.path(), &["deploy.tenant.api=one"]).unwrap();
    assert_eq!(tenant.group("api").unwrap().registration.tenant, "one");
    for (setting, why) in [
        (
            "deploy.tenant.other=one",
            "deploy.tenant.other: unknown Place other",
        ),
        (
            "deploy.memory_bytes.other=1",
            "deploy.memory_bytes.other: unknown Place other",
        ),
        (
            "deploy.target=other-unknown-none",
            "other-unknown-none: target is incompatible with the selected host",
        ),
        (
            "deploy.challenge.other.example.test=dns-01",
            "certificate challenge names an undeclared listener",
        ),
    ] {
        let err = lower(p.path(), &[setting]).err().unwrap();
        assert!(err.contains(why), "{setting}: {err}");
    }
}

#[test]
fn manifest_only_ceiling_uses_the_revalidated_bytes() {
    let dir = classes_project(false);
    let root = dir.path();
    write(
        root,
        "hirsel.hcfg",
        r#"pkg_v1.Workspace(members: ["hub", "room"])"#,
    );
    let path = root.join("site/hirsel.hcfg");
    let reviewed = fs::read_to_string(&path)
        .unwrap()
        .replace(r#"[("main.hirsel", "main")]"#, "[]");
    fs::write(&path, &reviewed).unwrap();
    let store = tempfile::tempdir().unwrap();
    let (evaluator, mut plan) =
        open_release(hirsel_compiler_id::IDENTITY, store.path(), root, true, None)
            .unwrap()
            .unwrap();
    settle(&mut plan).unwrap();
    let capture = evaluator.revalidate(&plan).unwrap();
    let ceiling = |capture| {
        let group = Declaration::from_plan(&plan, capture, &[])
            .unwrap()
            .group("hub")
            .unwrap();
        let sites = group
            .registration
            .classes
            .into_iter()
            .find(|line| line.param == "sites");
        sites.unwrap().ceiling
    };
    assert_eq!(ceiling(&capture).lines().collect::<Vec<_>>(), ["Clock"]);
    // An edit after review never reaches the lowered ceiling, and the next revalidation refuses it.
    fs::write(&path, reviewed.replace("[Clock]", "[Clock, Random]")).unwrap();
    assert_eq!(ceiling(&capture).lines().collect::<Vec<_>>(), ["Clock"]);
    let error = evaluator.revalidate(&plan).err().unwrap();
    assert!(error.to_string().contains("APP-STALE"), "{error}");
    fs::write(&path, reviewed).unwrap();
    let restored = evaluator.revalidate(&plan).unwrap();
    assert_eq!(ceiling(&restored).lines().collect::<Vec<_>>(), ["Clock"]);
}

/// A Hub with two Published classes, each its own template and ceiling, and optionally a Pinned
/// one.
fn classes_project(pinned: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "hirsel.hcfg",
        r#"pkg_v1.Workspace(members: ["hub", "site", "room"])"#,
    );
    for (i, (member, grants)) in [
        ("hub", "Clock"),
        ("site", "Clock"),
        ("room", "Clock, Dir(\".\")"),
    ]
    .into_iter()
    .enumerate()
    {
        write(
            root,
            &format!("{member}/hirsel.hcfg"),
            &format!(
                r#"pkg_v1.Package(name: "local/c{i}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([{grants}]))))"#
            ),
        );
        write(
            root,
            &format!("{member}/main.hirsel"),
            "pub fn main() -> Result[(), ()] { Ok(()) }",
        );
    }
    let extra = if pinned {
        r#", app.class(hub, "fixed", app.pinned(room), app.ClassPolicy(children: 1, memory: 4096u64, retire: app.Keep, room: app.Packed, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None))"#
    } else {
        ""
    };
    write(
        root,
        "app.hirsel",
        &format!(
            r#"pub fn compose() -> app.App {{
    let hub = app.place("hub", "hub")
    let site = app.template("site", "site")
    let room = app.template("room", "room")
    app.new("classes", [
        app.host(hub),
        http.publish(http.site("*.apps.example", hub)),
        app.class(hub, "sites", app.published(site, 2), app.ClassPolicy(
            children: 2, memory: 1048576u64, retire: app.Keep, room: app.Process, fork: false,
            origin: Some(app.Suffix("*.apps.example")), asset_bytes: 4096,
            net_allowances: Some(app.NetAllowances(tcp_kernel_bytes: 8192, udp_kernel_bytes: 128, busy_poll_us: 3u32, hw_timestamps: true)),
            delegation: Some(app.Delegation(rights: [app.List, app.Ensure], depth: 1u32, births: 2u32, retained_bytes: 2048, templates: 0u32, builds: 0u32)),
        )),
        app.class(hub, "rooms", app.published(room, 4), app.ClassPolicy(
            children: 3, memory: 2097152u64, retire: app.Delete, room: app.Process, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None,
        )){extra}
    ])
}}
"#
        ),
    );
    dir
}

fn dev_lines(root: &Path) -> Result<Vec<crate::operator::ClassLine>, String> {
    use hirsel_core_driver::app::{Command, Discovery, Evaluator, Selection, discover};
    hirsel_core_eval::validate::install();
    let store = tempfile::tempdir().unwrap();
    let Discovery::Composition(capture) = discover(root, Path::new(".")).unwrap() else {
        panic!("no composition");
    };
    let mut evaluator = Evaluator::new(hirsel_compiler_id::IDENTITY, store.path()).unwrap();
    let selection = Selection {
        command: Command::Dev,
        ..Default::default()
    };
    let plan = evaluator
        .check(&capture, &selection)
        .map_err(|d| d.to_string())?;
    let capture = evaluator.revalidate(&plan).map_err(|d| d.to_string())?;
    super::dev_class_lines(&plan, &capture, "hub", &Default::default()).map_err(|e| e.to_string())
}

/// A dev session reviews and its Catalog installs exactly the lines a release of the same App
/// registers. Refuse an unbound pin and a Hub grant that collides with its managed parameter.
#[test]
fn dev_class_lines_are_the_release_lines() {
    let p = classes_project(false);
    let mut dev = dev_lines(p.path()).unwrap();
    let release = lower(p.path(), &[]).unwrap();
    let mut hosted = release.group("hub").unwrap().registration.classes;
    dev.sort_by(|a, b| a.param.cmp(&b.param));
    hosted.sort_by(|a, b| a.param.cmp(&b.param));
    assert_eq!(dev, hosted);
    let [rooms, sites] = [&dev[0], &dev[1]];
    assert_eq!(
        (rooms.param.as_str(), sites.param.as_str()),
        ("rooms", "sites")
    );
    assert!(matches!(sites.code, crate::operator::Code::Published(_, 2)));
    assert!(matches!(rooms.code, crate::operator::Code::Published(_, 4)));
    assert_eq!((sites.children, sites.memory), (2, Some(1048576)));
    assert_eq!((rooms.children, rooms.memory), (3, Some(2097152)));
    use crate::operator::{ClassOrigin, ClassRoom, NetAllowances};
    assert_eq!(
        sites.origin,
        Some(ClassOrigin::Suffix("*.apps.example".into()))
    );
    assert_eq!(sites.asset_bytes, 4096);
    assert_eq!(sites.room, Some(ClassRoom::Process));
    assert_eq!(
        sites.net_allowances,
        Some(NetAllowances {
            tcp_kernel_bytes: 8192,
            udp_kernel_bytes: 128,
            busy_poll_us: 3,
            hw_timestamps: true,
        })
    );
    assert_eq!(
        (&rooms.origin, rooms.asset_bytes, &rooms.net_allowances),
        (&None, 0, &None)
    );
    use crate::operator::{Delegation, PlaceRight};
    assert_eq!(
        sites.delegation,
        Some(Delegation {
            rights: vec![PlaceRight::Ensure, PlaceRight::List],
            depth: 1,
            births: 2,
            retained_bytes: 2048,
            templates: 0,
            builds: 0,
        })
    );
    assert_eq!(rooms.delegation, None);
    assert_eq!(sites.ceiling, rooms.ceiling);
    assert_eq!(sites.ceiling.lines().collect::<Vec<_>>(), ["Clock"]);

    let manifest = p.path().join("room/hirsel.hcfg");
    let text = fs::read_to_string(&manifest).unwrap().replace(
        r#"Dir(".")"#,
        r#"ReadOnlyDir("assets"), Dir("store"), Dir("extra")"#,
    );
    fs::write(&manifest, text).unwrap();
    let mut extra = dev_lines(p.path()).unwrap();
    extra.sort_by(|a, b| a.param.cmp(&b.param));
    let release = lower(p.path(), &[]).unwrap();
    let mut hosted = release.group("hub").unwrap().registration.classes;
    hosted.sort_by(|a, b| a.param.cmp(&b.param));
    assert_eq!(extra, hosted);
    assert_ne!(extra[0].ceiling, sites.ceiling);
    assert_eq!(
        extra[0].ceiling.lines().collect::<Vec<_>>(),
        ["Clock", "ReadOnlyDir=assets", "Dir=extra"]
    );
    let store = tempfile::tempdir().unwrap();
    let (_, review) = open_release(
        hirsel_compiler_id::IDENTITY,
        store.path(),
        p.path(),
        true,
        None,
    )
    .unwrap()
    .unwrap();
    assert_eq!(review.class_ceilings["site"], ["Clock"]);
    assert_eq!(
        review.class_ceilings["room"],
        ["Clock", r#"ReadOnlyDir("assets")"#, r#"Dir("extra")"#]
    );
    assert_eq!(
        review.requested_grants["room"],
        [
            "Clock",
            r#"ReadOnlyDir("assets")"#,
            r#"Dir("store")"#,
            r#"Dir("extra")"#
        ]
    );
    assert!(super::ceiling(vec![super::G::Dir(String::new())]).is_err());

    let pinned = classes_project(true);
    let err = dev_lines(pinned.path()).unwrap_err();
    assert!(
        err.contains("Places `fixed`: missing attested recipe for room"),
        "{err}"
    );

    let delegated = classes_project(false);
    let manifest = delegated.path().join("hub/hirsel.hcfg");
    let text = std::fs::read_to_string(&manifest).unwrap().replace(
        "grants: Some([Clock])",
        r#"grants: Some([Clock, Places(parameter: "sites", class: "sites")])"#,
    );
    std::fs::write(&manifest, text).unwrap();
    let why = "Places `sites`: the Hub manages this class";
    let err = dev_lines(delegated.path()).unwrap_err();
    assert!(err.contains(why), "{err}");
    let err = lower(delegated.path(), &[]).err().unwrap();
    assert!(err.contains(why), "{err}");
}

#[test]
fn release_preserves_reviewed_files_and_empty_asset_roots() {
    let dir = project(1 << 26);
    let root = dir.path();
    let manifest = root.join("api/hirsel.hcfg");
    let source = fs::read_to_string(&manifest).unwrap().replace(
        "[Clock]",
        r#"[Clock, ReadOnlyDir("web"), ReadOnlyDir("web2")]"#,
    );
    fs::write(manifest, source).unwrap();
    write(
        root,
        "api/main.hirsel",
        "pub fn main(web: Dir, web2: Dir) -> Result[(), ()] { Ok(()) }",
    );
    write(root, "public/routes/index.html", "abc");
    fs::create_dir(root.join("empty")).unwrap();
    let app = fs::read_to_string(root.join("app.hirsel")).unwrap().replace(
        "app.host(api),",
        r#"app.host(api), app.place_assets(api, "web", "public"), app.place_assets(api, "web2", "empty"),"#,
    );
    write(root, "app.hirsel", &app);
    let plan = lower(root, &[]).unwrap().group("api").unwrap();
    let [
        super::h::Asset::LocalAssets { from, to, files },
        super::h::Asset::LocalAssets {
            to: empty,
            files: none,
            ..
        },
    ] = plan.assets.as_slice()
    else {
        panic!("expected both declared roots")
    };
    assert_eq!(
        (from.as_str(), to.as_str(), empty.as_str()),
        ("public", "web", "web2")
    );
    assert!(none.is_empty());
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "routes/index.html");
    assert_eq!(files[0].len, 3);
    assert_eq!(
        files[0].digest,
        hirsel_core_ids::ContentHash::of_bytes(b"abc").to_string()
    );
}
