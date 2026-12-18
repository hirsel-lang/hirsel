use serde_json::json;

#[test]
fn replay_guest_exit_and_first_diagnostic_survive_the_envelope() {
    let mut command = crate::child_env::command("/bin/sh", crate::child_env::Kind::Helper);
    command.args(["-c", r#"
        printf '%s\n' 'Corrupt at 2 in unrelated' 'replay: Truncated at +007 in root.1 detail' \
            'replay: Damaged at block 18446744073709551615' 'replay: sealed: 3 of 17 units; opaque: 0; pruned: 14' >&2
        exit 23
    "#]);
    let mut env = hirsel_cli_output::Envelope::read("tape replay");
    env.result_mut()["source"] = json!("recorded");
    super::verdict::execute(&mut command, None, None, None, false, &mut env).unwrap();
    assert_eq!(env.exit, 23);
    assert_eq!(env.outcome.kind, "Truncated");
    assert_eq!(
        env.error.as_ref().unwrap().code,
        hirsel_cli_output::RefusalCode::ReplayRefused
    );
    assert_eq!(
        env.result_ref(),
        &json!({
            "guest":{"exit":23,"signal":null},
            "source":"recorded",
            "verdict":{"kind":"Truncated","record":"7","unit":"root.1"},
            "units":[{"kind":"Truncated","record":"7","unit":"root.1"},
                     {"kind":"Damaged","block":"18446744073709551615"}],
            "summary":{"sealed":3,"total":17,"opaque":0,"pruned":14}
        })
    );
}

#[test]
fn replay_guest_build_check_overrides_a_successful_exit() {
    for (line, exit, verdict) in [
        (
            "",
            0,
            json!({"kind":"Sealed","sealed":2,"total":3,"opaque":1,"pruned":0}),
        ),
        (
            "replay: build differs",
            2,
            json!({"kind":"Refused","reason":"build"}),
        ),
    ] {
        let mut command = crate::child_env::command("/bin/sh", crate::child_env::Kind::Helper);
        command.args([
            "-c",
            r#"printf '%s\n' 'replay: sealed: 2 of 3 units; opaque: 1' "$1" >&2"#,
            "replay",
            line,
        ]);
        let mut env = hirsel_cli_output::Envelope::read("tape replay");
        super::verdict::execute(&mut command, None, None, None, true, &mut env).unwrap();
        assert_eq!(env.exit, exit);
        assert_eq!(env.result_ref()["verdict"], verdict);
        assert_eq!(
            env.result_ref()["build"],
            if exit == 0 {
                json!("Same")
            } else {
                json!(null)
            }
        );
        assert_eq!(
            env.error.as_ref().and_then(|e| e.field.as_deref()),
            (exit != 0).then_some("build")
        );
    }
}
