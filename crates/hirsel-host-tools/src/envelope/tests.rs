use super::*;
use serde_json::json;

#[test]
fn refusal_codes_have_unique_wire_names() {
    let mut seen = std::collections::BTreeSet::new();
    for &code in RefusalCode::ALL {
        let wire = code.as_str();
        assert!(seen.insert(wire), "duplicate RefusalCode wire name {wire}");
        assert_eq!(serde_json::to_value(code).unwrap(), wire);
        assert!(
            wire.starts_with(|c: char| c.is_ascii_lowercase())
                && wire
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        );
    }
}

#[test]
fn success_emits_only_the_end_record() {
    let mut env = Envelope::ok("check", ContractMode::Read, Some(json!({"accepted": true})));
    let records: Vec<_> = StreamRecord::terminal(json!({"id": 4}), &mut env).collect();
    assert_eq!(
        serde_json::to_value(records).unwrap(),
        json!([{
            "v": 2, "kind": "end", "subject": {"id": 4},
            "payload": {
                "v": 2, "command": "check", "contract": "read", "exit": 0, "exit_class": "ok",
                "outcome": {"kind": "Observed", "effect": "none"},
                "result": {"accepted": true}, "diagnostics": [], "error": null, "next": []
            }
        }])
    );
}

#[test]
fn refusal_is_self_contained_and_end_keeps_diagnostics_outside_error() {
    let mut env: Envelope = Envelope::ok("upgrade", ContractMode::Read, None);
    env.fail(
        Refusal::new(
            RefusalCode::RegistryBusy,
            ExitClass::Transient,
            "retry later",
            RetryPolicy::After { after_seconds: 1 },
            Some("registry".into()),
        ),
        vec![],
    );
    let records: Vec<_> = StreamRecord::terminal(json!("upgrade"), &mut env).collect();
    let diagnostic = json!({"severity":"error", "kind":"transport", "code":"registry_busy",
        "message":"retry later", "field":"registry"});
    let error = json!({"code":"registry_busy", "exit_class":"transient", "message":"retry later",
        "retry":{"kind":"after", "after_seconds":1}, "field":"registry"});
    let mut refusal = error.clone();
    refusal["diagnostics"] = json!([diagnostic]);
    assert_eq!(
        serde_json::to_value(records).unwrap(),
        json!([
            {"v":2,"kind":"refusal","subject":"upgrade","payload":refusal},
            {"v":2,"kind":"end","subject":"upgrade","payload":{
                "v":2,"command":"upgrade","contract":"read","exit":5,"exit_class":"transient",
                "outcome":{"kind":"Refused","effect":"none"},"result":null,
                "diagnostics":[diagnostic],"error":error,"next":[]
            }}
        ])
    );
}

#[test]
fn a_forwarded_exit_synthesizes_one_runtime_diagnostic() {
    let mut env: Envelope = Envelope::ok("run", ContractMode::Read, None);
    env.exit = 42;
    env.normalize();
    env.normalize();
    let result = serde_json::to_value(env).unwrap();
    assert_eq!(result["exit"], 42);
    assert_eq!(result["exit_class"], "forwarded");
    assert_eq!(
        result["diagnostics"],
        json!([{"severity":"error", "kind":"runtime",
        "code":"guest_failed", "message":"run: Observed (exit 42)"}])
    );
}
