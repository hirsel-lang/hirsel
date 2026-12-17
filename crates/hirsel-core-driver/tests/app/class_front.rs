use super::*;

#[test]
fn app_class_front_requires_scoped_approval_before_narrowing() {
    use hirsel_core_ids::launch::{ClassAdmission, ClassFront};
    let project = Project::new();
    let source = r#"pub fn compose() -> app.App {
        let host = app.place("manager", "services/sync")
        let worker = app.template("worker", "other")
        let policy = app.ClassPolicy(children: 8, memory: 2048, retire: app.Keep, room: app.Process, fork: false, origin: Some(app.Suffix("*.jobs.example")), asset_bytes: 0, net_allowances: None, delegation: None)
        app.new("demo", [
            app.host(host),
            http.publish(http.site("*.jobs.example", host)),
            app.wire_class(host, "jobs", app.published(worker, 3), policy,
                app.WireOnly(surface: "feed", path: "/live", origins: ["https://a.example", "https://b.example"], wake: true, admission: app.ByHub("admit"))),
            app.wire_class(host, "trusted", app.pinned(worker), policy,
                app.WireOnly(surface: "feed", path: "/live", origins: ["https://a.example"], wake: false, admission: app.ChildManaged)),
            app.class(host, "private", app.pinned(worker), policy),
        ])
    }"#;
    let wire = |origins: &[&str], wake, admission| ClassFront::WireOnly {
        surface: "feed".into(),
        path: "/live".into(),
        origins: origins.iter().map(|s| s.to_string()).collect(),
        wake,
        admission,
    };
    let a = "https://a.example";
    let b = "https://b.example";
    let suffix = "*.jobs.example";
    let hub = ClassAdmission::ByHub("admit".into());
    let child = wire(&[a], false, ClassAdmission::ChildManaged);
    let allowed = wire(&[a], false, hub.clone());
    for command in [Command::Deploy, Command::Dev] {
        let mut plan = project.plan(source, command).unwrap();
        let before = plan.desired_state_digest.clone();
        let pending = plan.unresolved.clone();
        plan.operator_decision_digest = Some("old".into());
        assert_eq!(
            plan.check_class_front("manager", "jobs", suffix, &allowed)
                .unwrap_err(),
            "class Front is not approved"
        );
        for (manager, param, origin, request, why) in [
            (
                "other",
                "jobs",
                suffix,
                allowed.clone(),
                "unknown or private class Front",
            ),
            (
                "manager",
                "private",
                suffix,
                allowed.clone(),
                "unknown or private class Front",
            ),
            (
                "manager",
                "jobs",
                "*.other.example",
                allowed.clone(),
                "unapproved class Front origin suffix",
            ),
            (
                "manager",
                "jobs",
                suffix,
                child.clone(),
                "unapproved WireOnly admission",
            ),
            (
                "manager",
                "jobs",
                suffix,
                wire(&["https://c.example"], false, hub.clone()),
                "missing, duplicate or unapproved WireOnly Origin",
            ),
            (
                "manager",
                "trusted",
                "*.jobs.example",
                allowed.clone(),
                "unapproved WireOnly admission",
            ),
        ] {
            assert_eq!(
                plan.bind_class_front(manager, param, origin, Some(request))
                    .unwrap_err(),
                why
            );
            assert_eq!(plan.unresolved, pending);
            assert_eq!(plan.desired_state_digest, before);
            assert_eq!(plan.operator_decision_digest.as_deref(), Some("old"));
        }
        plan.bind_class_front(
            "manager",
            "jobs",
            suffix,
            Some(wire(&[a, b], false, hub.clone())),
        )
        .unwrap();
        assert_eq!(plan.operator_decision_digest, None);
        assert_ne!(plan.desired_state_digest, before);
        plan.check_class_front("manager", "jobs", suffix, &allowed)
            .unwrap();
        assert_eq!(
            plan.check_class_front("manager", "jobs", suffix, &wire(&[b], true, hub.clone()))
                .unwrap_err(),
            "unapproved WireOnly wake"
        );
        assert_eq!(
            plan.bind_class_front("manager", "jobs", suffix, None)
                .unwrap_err(),
            "duplicate class Front decision"
        );
        plan.bind_class_front("manager", "trusted", "*.jobs.example", Some(child.clone()))
            .unwrap();
        plan.check_class_front("manager", "trusted", "*.jobs.example", &child)
            .unwrap();
        assert!(
            !plan
                .unresolved
                .iter()
                .any(|e| e.starts_with("class Front "))
        );
    }
    let mut private = project.plan(source, Command::Deploy).unwrap();
    private
        .bind_class_front("manager", "jobs", suffix, None)
        .unwrap();
    assert!(
        private
            .check_class_front("manager", "jobs", suffix, &allowed)
            .is_err()
    );
    for bad in [
        source.replace("app.pinned(worker)", "app.published(worker, 1)"),
        source.replace("https://b.example", "https://a.example"),
        source.replace("https://a.example", "http://a.example"),
        source.replace("/live", "/live?query"),
        source.replace("ByHub(\"admit\")", "ByHub(\"\")"),
    ] {
        assert!(project.plan(&bad, Command::Deploy).is_err());
    }
}

#[test]
fn browser_class_requires_hub_approval_of_the_same_kind() {
    use hirsel_core_ids::launch::{ClassAdmission, ClassFront};
    let project = Project::new();
    let source = r#"pub fn compose() -> app.App {
        let host = app.place("manager", "services/sync")
        let worker = app.template("worker", "other")
        let policy = app.ClassPolicy(children: 8, memory: 2048, retire: app.Keep, room: app.Process, fork: false, origin: Some(app.Suffix("*.jobs.example")), asset_bytes: 4096, net_allowances: None, delegation: None)
        app.new("demo", [
            app.host(host),
            http.publish(http.site("*.jobs.example", host)),
            app.browser_class(host, "jobs", app.pinned(worker), policy,
                app.BrowserAssets(surface: "site", path: "/app/", origins: ["https://a.example"], wake: false, admission: app.ByHub("admit"))),
        ])
    }"#;
    let suffix = "*.jobs.example";
    for template in ["app.pinned(worker)", "app.published(worker, 3)"] {
        let declaration = source.replace("app.pinned(worker)", template);
        for grants in [
            "",
            r#"ReadOnlyDir("other")"#,
            r#"Dir("."), Dir("site")"#,
            r#"ReadOnlyDir("site"), ReadOnlyDir("site/other")"#,
            r#"Dir("."), ReadOnlyDir("site"), Dir("site/cache")"#,
        ] {
            project.package("other", "local/p6", grants);
            let err = project.plan(&declaration, Command::Deploy).unwrap_err();
            assert_eq!(err.category, "APP-INPUT");
            assert_eq!(err.key, "manager");
            assert_eq!(err.slot, "jobs");
            assert_eq!(err.sites[0].line, 8);
            assert!(err.message.contains("ReadOnlyDir(\"site\")"), "{err}");
        }
        project.package("other", "local/p6", r#"ReadOnlyDir("site"), Dir(".")"#);
        project.write("other/main.hirsel", "pub fn main(site: Dir, data: Dir) {}");
        project.plan(&declaration, Command::Deploy).unwrap();
    }
    let pack = |text: &str| {
        project.write("app.hirsel", text);
        let capture = project.capture(".").unwrap();
        evaluator()
            .portable(&capture, &Selection::default())
            .unwrap()
            .0
    };
    let app = pack(source);
    for changed in [
        source.replace("/app/", "/public/"),
        source.replace("a.example", "b.example"),
        source
            .replace("app.browser_class", "app.wire_class")
            .replace("app.BrowserAssets", "app.WireOnly"),
    ] {
        assert_ne!(pack(&changed).declarations(), app.declarations());
    }
    let mut reopened = evaluator()
        .reopen(
            &app.archive(None).unwrap(),
            Some(app.root()),
            &request(Command::Deploy, &[]),
            |_, _, _| panic!(),
        )
        .unwrap();
    assert_eq!(reopened.content.declarations(), app.declarations());
    assert!(
        reopened
            .plan
            .approved_class_front("manager", "jobs")
            .is_err()
    );
    let mut plan = project.plan(source, Command::Deploy).unwrap();
    let wire = ClassFront::WireOnly {
        surface: "site".into(),
        path: "/app/".into(),
        origins: vec!["https://a.example".into()],
        wake: false,
        admission: ClassAdmission::ByHub("admit".into()),
    };
    assert_eq!(
        plan.bind_class_front("manager", "jobs", suffix, Some(wire))
            .unwrap_err(),
        "unapproved class surface kind"
    );
    let approved = ClassFront::BrowserAssets {
        surface: "site".into(),
        path: "/app/".into(),
        origins: vec!["https://a.example".into()],
        wake: false,
        admission: ClassAdmission::ByHub("admit".into()),
    };
    reopened
        .plan
        .bind_class_front("manager", "jobs", suffix, Some(approved.clone()))
        .unwrap();
    plan.bind_class_front("manager", "jobs", suffix, Some(approved.clone()))
        .unwrap();
    plan.check_class_front("manager", "jobs", suffix, &approved)
        .unwrap();
    for bad in [
        source.replace(r#"ByHub("admit")"#, "ChildManaged"),
        source.replace("/app/", "/app"),
        source.replace("https://a.example", "http://a.example"),
    ] {
        assert!(project.plan(&bad, Command::Deploy).is_err());
    }
}
