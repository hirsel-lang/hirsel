use super::*;

#[test]
fn app_class_policy_binds_review_and_checks_the_owning_front() {
    let p = Project::new();
    let source = r#"pub fn compose() -> app.App {
    let hub = app.place("hub", "services/sync")
    let t = app.template("item", "other")
    app.new("sites", [
        app.host(hub),
        http.publish(http.site("*.apps.example", hub)),
        app.class(hub, "sites", app.published(t, 3), app.ClassPolicy(
            children: 2, memory: 4096, retire: app.Keep, room: app.Process, fork: false,
            origin: Some(app.Suffix("*.apps.example")), asset_bytes: 32,
            net_allowances: Some(app.NetAllowances(tcp_kernel_bytes: 16, udp_kernel_bytes: 8, busy_poll_us: 1u32, hw_timestamps: false)),
            delegation: None,
        )),
    ])
}"#;
    let plan = p.plan(source, Command::Deploy).unwrap();
    let policy = plan
        .release
        .classes_for("hub")
        .next()
        .unwrap()
        .class_policy
        .as_ref()
        .unwrap();
    assert_eq!(policy.asset_bytes, 32);
    assert_eq!(
        policy.origin,
        Some(ClassOrigin::Suffix("*.apps.example".into()))
    );
    assert_eq!(policy.net_allowances.as_ref().unwrap().busy_poll_us, 1);
    let same = p
        .plan(
            &source.replace("children: 2, memory: 4096", "memory: 4096, children: 2"),
            Command::Deploy,
        )
        .unwrap();
    assert_eq!(plan.desired_bytes(), same.desired_bytes());
    assert_eq!(
        plan.decision_digest(b"allow"),
        same.decision_digest(b"allow")
    );
    for (from, to) in [
        ("asset_bytes: 32", "asset_bytes: 33"),
        ("tcp_kernel_bytes: 16", "tcp_kernel_bytes: 17"),
        ("udp_kernel_bytes: 8", "udp_kernel_bytes: 9"),
        ("busy_poll_us: 1u32", "busy_poll_us: 2u32"),
        ("hw_timestamps: false", "hw_timestamps: true"),
        (
            "origin: Some(app.Suffix(\"*.apps.example\"))",
            "origin: None",
        ),
    ] {
        let changed = p.plan(&source.replace(from, to), Command::Deploy).unwrap();
        assert_ne!(
            plan.desired_state_digest, changed.desired_state_digest,
            "{from}"
        );
        assert_ne!(
            plan.decision_digest(b"allow"),
            changed.decision_digest(b"allow")
        );
    }
    for (from, to, why) in [
        ("app.Process", "app.Packed", "requires Process"),
        (
            "app.published(t, 3)",
            "app.published(t, 4294967296)",
            "invalid class limits",
        ),
        (
            "Suffix(\"*.apps.example\")",
            "Suffix(\"*.other.example\")",
            "matching HTTP wildcard",
        ),
        (
            "Suffix(\"*.apps.example\")",
            "Suffix(\"*.Bad.example\")",
            "invalid class origin",
        ),
        (
            "Suffix(\"*.apps.example\")",
            "Suffix(\"*.one\")",
            "invalid class origin",
        ),
        (
            "Suffix(\"*.apps.example\")",
            "Suffix(\"apps.example\")",
            "requires a wildcard",
        ),
    ] {
        let err = p
            .plan(&source.replace(from, to), Command::Deploy)
            .unwrap_err();
        assert!(err.message.contains(why), "{err}");
        assert_eq!((err.key.as_str(), err.slot.as_str()), ("hub", "sites"));
    }
    let delegated = source.replace("delegation: None", "delegation: Some(app.Delegation(rights: [app.List, app.Ensure], depth: 1u32, births: 2u32, retained_bytes: 64, templates: 0u32, builds: 0u32))");
    let ordered = p.plan(&delegated, Command::Deploy).unwrap();
    let reversed = p
        .plan(
            &delegated.replace("app.List, app.Ensure", "app.Ensure, app.List"),
            Command::Deploy,
        )
        .unwrap();
    assert_eq!(ordered.desired_bytes(), reversed.desired_bytes());
    assert_ne!(ordered.desired_bytes(), plan.desired_bytes());
    for (from, to) in [
        ("app.List, app.Ensure", "app.List"),
        ("births: 2u32", "births: 1u32"),
        ("retained_bytes: 64", "retained_bytes: 32"),
        ("depth: 1u32", "depth: 2u32"),
        ("templates: 0u32", "templates: 1u32"),
        ("builds: 0u32", "builds: 1u32"),
    ] {
        let changed = p
            .plan(&delegated.replace(from, to), Command::Deploy)
            .unwrap();
        assert_ne!(
            ordered.decision_digest(b"allow"),
            changed.decision_digest(b"allow")
        );
    }
    for (from, to, why) in [
        ("app.Ensure", "app.List", "duplicate delegation right"),
        ("app.Ensure", "app.Fork", "contradicts class policy"),
        ("depth: 1u32", "depth: 0u32", "invalid delegation"),
    ] {
        let err = p
            .plan(&delegated.replace(from, to), Command::Deploy)
            .unwrap_err();
        assert!(err.message.contains(why), "{err}");
    }
    for bad in ["asset_bytes: 3, asset_bytes: 4", "other_bytes: 3"] {
        assert!(
            p.plan(&source.replace("asset_bytes: 32", bad), Command::Deploy)
                .is_err()
        );
    }
}
