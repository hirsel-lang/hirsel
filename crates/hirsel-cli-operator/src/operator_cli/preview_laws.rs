use super::plan_render::*;
use crate::operator::{ClassLine, Code, Disposal, NetAllowances};

fn class_json(
    class: &ClassLine,
    tenant: &str,
    app: &str,
    string_counts: bool,
) -> serde_json::Value {
    classes_json(std::slice::from_ref(class), tenant, app, string_counts)[0].take()
}

#[test]
fn class_json_forces_process_and_renders_non_default_net_allowances() {
    let mut class = ClassLine {
        delegation: None,
        param: "workers".into(),
        code: Code::Pinned([0xaa; 32]),
        ceiling: crate::operator::ClassCeiling {
            front: None,
            cores: None,
            other: Vec::new(),
        },
        children: 8,
        memory: None,
        retire: Disposal::Keep,
        room: None,
        fork: None,
        origin: None,
        asset_bytes: 0,
        net_allowances: Some(NetAllowances {
            tcp_kernel_bytes: 64 * 1024 * 1024,
            udp_kernel_bytes: 16 * 1024 * 1024,
            busy_poll_us: 50,
            hw_timestamps: true,
        }),
    };
    let shown = class_json(&class, "acme", "hub", false);
    assert_eq!(shown["room"], "Process");
    assert_eq!(
        shown["net_allowances"],
        serde_json::json!({
            "tcp_kernel_bytes": 64 * 1024 * 1024,
            "udp_kernel_bytes": 16 * 1024 * 1024,
            "busy_poll_us": 50,
            "hw_timestamps": true,
        })
    );
    for (busy_poll_us, hw_timestamps, process) in
        [(0, false, false), (1, false, true), (0, true, true)]
    {
        let net = class.net_allowances.as_mut().unwrap();
        net.busy_poll_us = busy_poll_us;
        net.hw_timestamps = hw_timestamps;
        assert_eq!(
            class_json(&class, "acme", "hub", false)["room"] == "Process",
            process
        );
    }
    assert!(shown.get("front").is_none());
    class.ceiling.front = Some(crate::operator::ClassFront::WireOnly(
        "feed".into(),
        "/wire".into(),
        vec!["https://a.example".into()],
        false,
        crate::operator::ClassAdmission::ByHub("check".into()),
    ));
    assert_eq!(
        class_json(&class, "acme", "hub", false)["front"],
        serde_json::json!({
            "wire_only": {"surface": "feed", "path": "/wire", "origins": ["https://a.example"],
                "wake": false, "admission": {"by_hub": "check"}}
        })
    );
    class.net_allowances = None;
    class.ceiling.cores = Some(crate::operator::CoreAllowances { dedicated: 2 });
    let shown = class_json(&class, "acme", "hub", false);
    assert_eq!(shown["room"], "Process");
    assert_eq!(shown["cores"], 2);
    assert_eq!(shown["ceiling"], serde_json::json!(["Cores=2"]));
    class.ceiling.cores = Some(crate::operator::CoreAllowances { dedicated: 0 });
    assert_eq!(
        class_json(&class, "acme", "hub", false)["room"]["pool"],
        "acme"
    );
    class.ceiling.other.push(crate::operator::CeilingBinding {
        kind: hirsel_core_ids::launch::GrantKind::Handover,
        parameter: None,
        values: vec!["Handover".into()],
    });
    let shown = class_json(&class, "acme", "hub", false);
    assert_eq!(shown["room"], "Process");
    assert_eq!(shown["ceiling"], serde_json::json!(["Handover", "Cores=0"]));
}

#[test]
fn preview_wire_preserves_revisions_trigger_paths_and_decision_numbers() {
    use crate::{launcher::session::Grants, operator::*};
    use serde_json::json;

    let grants = Grants {
        added: vec!["Clock".into()],
        removed: vec!["Net".into()],
    };
    assert_eq!(grants_text(&grants), ["+ Clock", "- Net"]);
    let triggers = TriggerReport {
        rows: vec![TriggerLine {
            class: 1,
            kind: 3,
            path: b"jobs/run".to_vec(),
            schema: vec![0xab],
            hold: Some(HeldBy::Revision(true)),
            fate: Some(HeldFate::Release),
            count: u64::MAX,
            earliest_due: 0,
        }],
        unmatched: vec![vec![0xff]],
    };
    let preview = preview_json(&Preview {
        grants: grants.clone(),
        entries: vec![EntryLine {
            identity: vec![0x11],
            change: EntryChange::Removed,
            previous_revision: Some(vec![0]),
            revision: None,
        }],
        triggers: triggers.clone(),
        ..Default::default()
    });
    assert_eq!(
        preview["entries"],
        json!([{"identity":"11", "change":"removed", "previous_revision":"00","revision":null}])
    );
    assert_eq!(
        preview["triggers"],
        json!({
            "rows":[{"class":"held","kind":"granted","path":"jobs/run","schema":"ab",
                "hold":{"by":"revision","same_code":true},"fate":"release",
                "count":u64::MAX.to_string(),"earliest_due":"0"}],
            "unmatched":["ff"]
        })
    );
    let decision = decision_json(&Decision {
        gate_toolchain: Some(vec![0x12]),
        tree: None,
        root: None,
        stage: DecisionStage::Retirement(Disposal::Delete),
        grants,
        approvals: None,
        migration: None,
        triggers,
        classes: vec![ClassCount {
            param: "jobs".into(),
            children: u32::MAX,
        }],
        sizing: None,
    });
    assert_eq!(decision["triggers"], preview["triggers"]);
    assert_eq!(decision["grants"], preview["grants"]);
    assert_eq!(decision["stage"], "retirement");
    assert_eq!(decision["store"], "delete");
    assert_eq!(decision["classes"][0]["children"], u32::MAX);
}

#[test]
fn preview_http_routes_keep_order_limits_and_only_header_names() {
    use crate::operator::{Forward, Front, FrontName};
    use hirsel_config_schema::pkg_v1::{EdgeField, EdgePeer, EdgePolicy, EdgeRate, Exposure};
    use serde_json::json;

    let route = EdgePolicy {
        prefix: Some("/a".into()),
        exposure: Exposure::Private,
        methods: vec!["GET".into()],
        allow_query: true,
        trusted_peer: Some(EdgePeer {
            cidrs: vec!["127.0.0.1/32".into()],
            header: "x-peer".into(),
        }),
        rate: Some(EdgeRate {
            requests: 1,
            window_ms: 2,
            burst: 3,
            clients_max: 4,
        }),
        concurrent_max: Some(5),
        body_max: Some(u64::MAX),
        body_timeout_ms: None,
        headers: vec![EdgeField {
            name: "x-test".into(),
            value: "omitted".into(),
        }],
        strip_cookie: true,
    };
    let fallback = EdgePolicy {
        prefix: None,
        exposure: Exposure::Public,
        ..route.clone()
    };
    let result = fronts_json(&[Front {
        names: vec![FrontName {
            name: "*.example.org".into(),
            challenge: None,
        }],
        forward: Forward::Http(vec![route, fallback]),
    }]);
    assert_eq!(result[0]["names"][0]["challenge"], "dns-01");
    assert_eq!(
        result[0]["routes"][0],
        json!({
            "prefix":"/a", "exposure":"private","methods":["GET"],"allow_query":true,
            "trusted_peer":{"cidrs":["127.0.0.1/32"],"header":"x-peer"},
            "rate":{"requests":"1","window_ms":"2","burst":"3","clients_max":"4"},
            "concurrent_max":"5","body_max":u64::MAX.to_string(),"body_timeout_ms":null,
            "headers":["x-test"],"strip_cookie":true
        })
    );
    assert_eq!(result[0]["routes"][1]["exposure"], "public");
    assert!(!result.to_string().contains("omitted"));
}
