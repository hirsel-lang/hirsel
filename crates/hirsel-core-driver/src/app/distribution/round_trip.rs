use super::*;
use crate::app::{Command, Discovery, Evaluator, Selection, discover};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn fixture() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let write = |p: &str, text: &str| {
        let p = dir.path().join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    write(
        "hirsel.hcfg",
        r#"pkg_v1.Workspace(members: ["api", "worker", "unused"])"#,
    );
    for (key, name, grants, params) in [
        (
            "api",
            "pkg.example/ada/api",
            r#"ReadOnlyDir("static")"#,
            "static: Dir",
        ),
        ("worker", "local/worker", "Clock", ""),
        ("unused", "local/unused", "", ""),
    ] {
        write(
            &format!("{key}/hirsel.hcfg"),
            &format!(
                r#"pkg_v1.Package(name: "{name}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([{grants}]))))"#
            ),
        );
        write(
            &format!("{key}/main.hirsel"),
            &format!("pub fn main({params}) -> Result[(), ()] {{ Ok(()) }}"),
        );
    }
    write(
        "ceiling/hirsel.hcfg",
        r#"pkg_v1.Package(name: "local/ceiling", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [], dependencies: [], program: Some(Program(grants: Some([Clock]))))"#,
    );
    write("assets/.well-known/index", "one");
    write("assets/index", "one");
    write(
        "app.hirsel",
        r#"pub fn compose() -> app.App {
    let a = app.place("api", "api")
    let b = app.place("worker", "worker")
    let t = app.template("item", "ceiling")
    app.new("notes", [
        app.host(a), app.host(b),
        app.placement(a, app.region("home")),
        turn.publish(turn.site(app.origin("voice"), b, 60)) ,
        http.publish(http.site(app.suffix("children"), b)),
        http.publish(http.site(app.origin("web"), a)),
        app.place_assets(a, "static", "assets"),
        app.class(b, "items", app.published(t, 3), app.ClassPolicy(children: 2, memory: 4096, retire: app.Keep, room: app.Process, fork: false, origin: Some(app.Suffix(app.suffix("children"))), asset_bytes: 0, net_allowances: None, delegation: None)),
    ])
}"#,
    );
    dir
}

#[test]
fn two_place_offline() {
    hirsel_core_eval::validate::install();
    let cache = tempfile::tempdir().unwrap();
    let compiler = CompilerIdentity::new(ContentHash::of_parts(
        "hirsel.app.test.v1",
        [b"app".as_slice()],
    ));
    let mut evaluator = Evaluator::new(compiler, cache.path()).unwrap();
    let deploy = Selection {
        command: Command::Deploy,
        offline: true,
        ..Default::default()
    };
    let pack = |e: &mut Evaluator, dir: &Path| {
        let Discovery::Composition(c) = discover(dir, Path::new("app.hirsel")).unwrap() else {
            panic!("no App")
        };
        e.portable(&c, &Selection::default()).unwrap().0
    };
    let a = fixture();
    let b = fixture();
    let first = pack(&mut evaluator, a.path());
    let bytes = first.archive(None).unwrap();
    let root = first.root();
    let p = first.members()["api"].unwrap();
    assert_eq!(first.members()["worker"], None);
    assert!(!first.members().contains_key("unused"));
    assert!(
        !bytes
            .windows(a.path().as_os_str().len())
            .any(|s| s == a.path().as_os_str().as_encoded_bytes())
    );
    fs::write(b.path().join("unused/main.hirsel"), "pub fn main() {}").unwrap();
    let second = pack(&mut evaluator, b.path());
    assert_eq!(second.root(), root);
    assert_eq!(second.archive(None).unwrap(), bytes);
    drop(a);
    let reopened = evaluator
        .reopen(&bytes, Some(root), &deploy, |_, _, _| panic!())
        .unwrap();
    assert_eq!(reopened.plan.release.roots, ["api", "worker"]);
    assert_eq!(reopened.content.declarations(), first.declarations());
    assert_eq!(reopened.content.members()["api"], Some(p));
    assert_eq!(
        fs::read(reopened.plan.workspace.join("assets/.well-known/index")).unwrap(),
        b"one"
    );
    assert!(!reopened.plan.workspace.join("unused").exists());
    assert!(reopened.plan.sources.0.transport.is_offline());
    let capture = evaluator.revalidate(&reopened.plan).unwrap();
    assert!(
        reopened
            .plan
            .unresolved
            .iter()
            .any(|p| p == "deploy.origin.web")
    );
    assert!(
        SiteBindings::parse(&[
            "deploy.origin.web=one.example".into(),
            "deploy.origin.web=two.example".into()
        ])
        .is_err()
    );
    for first in [
        "deploy.origin.web=voice.example",
        "deploy.origin.unused=one.example",
        "deploy.region.web=west",
    ] {
        let bindings =
            SiteBindings::parse(&[first.into(), "deploy.origin.voice=voice.example".into()])
                .unwrap();
        assert!(evaluator.check_at(&capture, &deploy, &bindings).is_err());
    }
    let mut previous = None;
    for value in ["one.example", "two.example"] {
        let bindings = SiteBindings::parse(&[
            format!("deploy.origin.web={value}"),
            "deploy.origin.voice=voice.example".into(),
            "deploy.region.home=west".into(),
            "deploy.suffix.children=*.apps.example".into(),
        ])
        .unwrap();
        let bound = evaluator.check_at(&capture, &deploy, &bindings).unwrap();
        assert!(
            bound
                .release
                .configuration
                .iter()
                .any(|r| r.kind == crate::app::Kind::Publish && r.slot == value)
                || bound.connect.exports.iter().any(|r| r.slot == value)
        );
        assert_ne!(
            previous.replace(bound.desired_state_digest.clone()),
            Some(bound.desired_state_digest)
        );
        assert_eq!(reopened.content.root(), root);
    }
    fs::write(b.path().join("assets/index"), "two").unwrap();
    let changed = pack(&mut evaluator, b.path());
    assert_ne!(changed.root(), root);
    assert_eq!(changed.members()["api"], Some(p));
    assert_eq!(changed.declarations(), first.declarations());
    let file = b.path().join("worker/hirsel.hcfg");
    fs::write(
        &file,
        fs::read_to_string(&file)
            .unwrap()
            .replace("Clock", "Random"),
    )
    .unwrap();
    let grants = pack(&mut evaluator, b.path());
    assert_ne!(grants.declarations(), changed.declarations());
    assert_ne!(grants.root(), changed.root());
    assert_eq!(grants.members()["api"], Some(p));
    let refuse = |e: &mut Evaluator, b: &[u8]| {
        e.reopen(b, Some(root), &deploy, |_, _, _| panic!())
            .err()
            .unwrap()
    };
    assert_eq!(
        refuse(&mut evaluator, &bytes[..bytes.len() - 1]),
        "truncated App record"
    );
    let mut bad = bytes.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert_eq!(refuse(&mut evaluator, &bad), "App wire digest mismatch");
    let mut bad = bytes;
    bad.push(0);
    assert_eq!(refuse(&mut evaluator, &bad), "trailing App archive bytes");
}
