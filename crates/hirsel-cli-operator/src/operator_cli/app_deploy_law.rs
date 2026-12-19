//! Deploy of an `app.hirsel` release binds the operator's recipes and review to the checked plan
//! and reopens the reviewed inputs before any effect.
use super::app_deploy::{Bindings, Review};
use super::finite::Envelope;
use std::{fs, path::Path, sync::OnceLock};

const COMPOSE: &str = r#"pub fn compose() -> app.App {
    let api = app.place("api", "api")
    let seed = app.place("seed", "seed")
    app.new("release", [app.host(api), app.job(seed), app.place_assets(api, "site", "assets/site")])
}
"#;

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub(super) fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "hirsel.hcfg",
        r#"pkg_v1.Workspace(members: ["api", "seed"])"#,
    );
    for (i, (member, grants, main)) in [
        (
            "api",
            r#"ReadOnlyDir("site")"#,
            "pub fn main(site: Dir) -> Result[(), ()] { Ok(()) }",
        ),
        ("seed", "", "pub fn main() -> Result[(), ()] { Ok(()) }"),
    ]
    .into_iter()
    .enumerate()
    {
        write(
            root,
            &format!("{member}/hirsel.hcfg"),
            &format!(
                r#"pkg_v1.Package(name: "local/p{i}", version: "1.0.0", min_hirsel: "0.4.4", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([{grants}]))))"#
            ),
        );
        write(root, &format!("{member}/main.hirsel"), main);
    }
    write(root, "assets/site/index", "first");
    write(root, "app.hirsel", COMPOSE);
    dir
}

fn open(root: &Path, offline: bool, recipes: &[&str], settings: &[&str]) -> Result<Review, String> {
    static STORE: OnceLock<tempfile::TempDir> = OnceLock::new();
    let store = STORE.get_or_init(|| tempfile::tempdir().unwrap());
    let recipes = recipes.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let settings = settings.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let bindings = Bindings::parse(&recipes).map_err(|f| format!("{f:?}"))?;
    Review::open(
        crate::TEST_COMPILER,
        store.path(),
        root,
        offline,
        None,
        &bindings,
        &settings,
    )
    .map_err(|f| format!("{f:?}"))?
    .ok_or_else(|| "no composition".to_owned())
}

/// A required slot without a binding stays missing; a supplied hash fills only its own slot and
/// stays unverified, since nothing has checked its object yet.
#[test]
fn recipe_bindings_fill_named_slots_and_stay_unverified() {
    let p = project();
    let hash = "ab".repeat(32);
    let unresolved = |r: &Review| {
        r.plan
            .unresolved
            .iter()
            .filter(|e| e.contains("recipe"))
            .cloned()
            .collect::<Vec<_>>()
    };
    let absent = open(p.path(), true, &[], &[]).unwrap();
    assert_eq!(
        unresolved(&absent),
        [
            "missing required recipe api",
            "missing required recipe seed"
        ]
    );
    let bound = open(p.path(), true, &[&format!("api={hash}")], &[]).unwrap();
    assert_eq!(
        unresolved(&bound),
        ["missing required recipe seed", "unverified recipe api"]
    );
    assert_eq!(
        bound.plan.release.recipes["api"].as_deref(),
        Some(hash.as_str())
    );
    assert_eq!(bound.plan.release.recipes["seed"], None);
    assert_ne!(
        bound.plan.desired_state_digest,
        absent.plan.desired_state_digest
    );
    for (args, why) in [
        (
            vec![hash.clone()],
            "ambiguous across recipe slots api, seed",
        ),
        (
            vec![format!("other={hash}")],
            "unknown recipe key other; recipe slots: api, seed",
        ),
        (
            vec![format!("api={hash}"), format!("api={hash}")],
            "duplicate --recipe binding for api",
        ),
        (
            vec![hash.clone(), format!("api={hash}")],
            "combine no bare --recipe HASH",
        ),
        (vec!["api=AB".into()], "--recipe api:"),
    ] {
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        let err = open(p.path(), true, &args, &[]).err().unwrap();
        assert!(err.contains(why), "{args:?}: {err}");
    }
}

/// The operator's settings are part of what an approval reviewed: changing one changes the
/// decision identity without changing the desired state, and their order does not.
#[test]
fn operator_settings_bind_the_decision_not_the_desired_state() {
    let p = project();
    let plan = |settings: &[&str]| open(p.path(), true, &[], settings).unwrap().plan;
    let [one, two, ordered, reordered] = [
        plan(&["deploy.trusted=false"]),
        plan(&["deploy.trusted=true"]),
        plan(&["deploy.trusted=true", "deploy.wait=5"]),
        plan(&["deploy.wait=5", "deploy.trusted=true"]),
    ];
    assert_eq!(one.desired_state_digest, two.desired_state_digest);
    assert_ne!(one.operator_decision_digest, two.operator_decision_digest);
    assert!(one.operator_decision_digest.is_some());
    assert_eq!(
        ordered.operator_decision_digest,
        reordered.operator_decision_digest
    );
}

/// A plan reviewed before an asset or the composition changed performs no effect.
#[test]
fn changed_inputs_after_review_refuse_before_effects() {
    let p = project();
    let mut env = Envelope::read("deploy");
    open(p.path(), true, &[], &[])
        .unwrap()
        .deliver(inputs(p.path()), None, &mut env)
        .unwrap();
    for (file, text) in [
        ("assets/site/index", "second"),
        (
            "app.hirsel",
            &COMPOSE.replace("\"site\", \"assets/site\"", "\"site\", \"assets\""),
        ),
    ] {
        let review = open(p.path(), true, &[], &[]).unwrap();
        let before = fs::read_to_string(p.path().join(file)).unwrap();
        write(p.path(), file, text);
        let mut env = Envelope::read("deploy");
        let err = format!(
            "{:?}",
            review
                .deliver(inputs(p.path()), None, &mut env)
                .err()
                .unwrap()
        );
        assert!(err.contains("APP-STALE"), "{file}: {err}");
        assert!(env.result_ref().is_null(), "{file}");
        write(p.path(), file, &before);
    }
}

fn inputs(root: &Path) -> super::receipt::Inputs {
    super::receipt::Inputs {
        manifest: root.to_owned(),
        ..Default::default()
    }
}

#[test]
fn explicit_front_decisions_bind_before_review() {
    let dir = project();
    let source = COMPOSE.replace("app.host(api),", r#"app.host(api),
        http.publish(http.site("*.jobs.example", api)),
        app.wire_class(api, "jobs", app.pinned(app.template("worker","seed")),
            app.ClassPolicy(children: 2, memory: 4096, retire: app.Keep, room: app.Process, fork: false, origin: Some(app.Suffix("*.jobs.example")), asset_bytes: 0, net_allowances: None, delegation: None),
            app.WireOnly(surface: "feed", path: "/live", origins: ["https://a.example","https://b.example"], wake: false, admission: app.ByHub("check"))),"#);
    write(dir.path(), "app.hirsel", &source);
    let bind = |values: &[&str]| open(dir.path(), true, &[], values);
    let allowed = "deploy.front.api.jobs=*.jobs.example,no-wake,https://a.example";
    let approved = bind(&[allowed]).unwrap();
    let private = bind(&["deploy.front.api.jobs=*.jobs.example,private"]).unwrap();
    assert!(
        private
            .plan
            .approved_class_front("api", "jobs")
            .unwrap()
            .is_none()
    );
    assert!(
        approved
            .plan
            .approved_class_front("api", "jobs")
            .unwrap()
            .is_some()
    );
    assert_ne!(
        private.plan.operator_decision_digest,
        approved.plan.operator_decision_digest
    );
    for bad in [
        allowed.replace("api.jobs", "other.jobs"),
        allowed.replace("*.jobs", "*.other"),
        allowed.replace("no-wake", "wake"),
        allowed.replace("a.example", "other.example"),
        format!("{allowed},https://a.example"),
    ] {
        assert!(bind(&[&bad]).is_err());
    }
    assert!(bind(&[allowed, allowed]).is_err());
}

#[test]
fn site_review_binds_approved_browser_front_and_exact_issuer() {
    use super::app_deploy::distribution::site;
    let dir = project();
    let template = dir.path().join("seed/hirsel.hcfg");
    let manifest = fs::read_to_string(&template).unwrap();
    fs::write(
        template,
        manifest.replace("Some([])", r#"Some([ReadOnlyDir("site")])"#),
    )
    .unwrap();
    let source = COMPOSE.replace("app.host(api),", r#"app.host(api),
        http.publish(http.site("*.jobs.example", api)),
        app.browser_class(api, "jobs", app.pinned(app.template("worker","seed")),
            app.ClassPolicy(children: 2, memory: 4096, retire: app.Keep, room: app.Process, fork: false, origin: Some(app.Suffix("*.jobs.example")), asset_bytes: 4096, net_allowances: None, delegation: None),
            app.BrowserAssets(surface: "site", path: "/app/", origins: ["https://a.example"], wake: false, admission: app.ByHub("check"))),"#);
    write(dir.path(), "app.hirsel", &source);
    let front = "deploy.front.api.jobs=*.jobs.example,no-wake,https://a.example";
    let plan = open(dir.path(), true, &[], &[front]).unwrap().plan;
    let issuer = "aa".repeat(32);
    let site = format!("deploy.site.api.jobs=jobs.example,dev,{issuer},1950000000000");
    let other = "deploy.trusted.api=true".to_owned();
    let mut settings = vec![other.clone(), site.clone()];
    let rows = site::reviews(&plan, &mut settings).unwrap();
    assert_eq!(settings, [other]);
    assert!(site::reviews(&plan, &mut settings).unwrap().is_empty());
    assert_eq!(
        site::report(&rows),
        serde_json::json!([{"hub":"api","param":"jobs","suffix":"jobs.example","environment":"dev","issuer_spki_sha256":issuer,"until_ms":"1950000000000"}])
    );
    let private = open(
        dir.path(),
        true,
        &[],
        &["deploy.front.api.jobs=*.jobs.example,private"],
    )
    .unwrap();
    assert!(site::reviews(&private.plan, &mut vec![site.clone()]).is_err());
    assert!(site::reviews(&plan, &mut vec![site.clone(), site.clone()]).is_err());
    for bad in [
        site.replace("jobs.example", "*.jobs.example"),
        site.replace("jobs.example", "other.example"),
        site.replace("api.jobs", "api.unknown"),
        site.replace(",dev,", ",auto,"),
        site.replace(&issuer, "1234"),
        site.replace("1950000000000", "0"),
        format!("{site},extra"),
    ] {
        assert!(site::reviews(&plan, &mut vec![bad]).is_err());
    }
    let rows = site::reviews(&plan, &mut vec![site.replace(",dev,", ",hosted,")]).unwrap();
    assert_eq!(site::report(&rows)[0]["environment"], "hosted");
}

#[test]
fn missing_native_helper_refuses_before_review() {
    use hirsel_test_platform::process;
    const CHILD: &str = "HIRSEL_TEST_MISSING_NATIVE";
    if std::env::var_os(CHILD).is_none() {
        let temp = tempfile::tempdir().unwrap();
        let mut child = process::command();
        child
            .env(CHILD, "1")
            .env("HIRSEL_NATIVE_CLI", temp.path().join("missing"));
        process::run_exactly(child, std::thread::current().name().unwrap());
        return;
    }
    let p = project();
    let why = open(p.path(), true, &[], &[]).err().unwrap();
    assert!(why.contains("hirsel-native"), "{why}");
    assert!(!p.path().join("hirsel.lock").exists());
}

#[test]
fn lower_refuses_an_unbound_reviewed_asset() {
    let dir = project();
    let mut review = open(dir.path(), true, &[], &[]).unwrap();
    let file = review
        .plan
        .ship
        .files
        .iter_mut()
        .find(|f| f.owner == "api")
        .expect("reviewed site");
    file.destination = "assets/elsewhere/index".into();
    let why = review
        .declaration(&[])
        .err()
        .expect("unbound reviewed asset accepted");
    assert!(
        why.to_string()
            .contains("unbound reviewed asset assets/elsewhere/index"),
        "{why}"
    );
}
