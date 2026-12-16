use crate::Action;

#[test]
fn fleet_revoke_takes_one_node() {
    let parse = |args: &[&str]| crate::parse(args.iter().map(|word| (*word).to_owned()));
    let Ok(Action::Invoke(crate::Invocation::Fleet(request))) =
        parse(&["fleet", "revoke", "3", "--state", "ctl", "--json"])
    else {
        panic!("fleet revoke did not select the Fleet controller");
    };
    assert_eq!(request.command.name, "fleet revoke");
    assert_eq!(request.positional.as_deref(), Some("3"));
    for args in [
        &["fleet", "revoke", "3", "4", "--state", "ctl"][..],
        &["fleet", "revoke", "3", "--state", "ctl", "--wait"],
    ] {
        assert!(parse(args).is_err(), "accepted {args:?}");
    }
}

#[test]
fn fleet_execution_options_are_stage_specific_and_single_use() {
    for (verb, flag) in [
        ("execution-fence", "--group"),
        ("authorize-execution", "--deployment"),
        ("witness-execution", "--request"),
    ] {
        let args = ["fleet", verb, flag, "value", "--json"];
        let Ok(Action::Invoke(crate::Invocation::Fleet(req))) =
            crate::parse(args.map(str::to_owned))
        else {
            panic!()
        };
        assert_eq!(req.command.name, format!("fleet {verb}"));
        for extra in [
            flag,
            "--key",
            "--sign",
            if flag == "--request" {
                "--deployment"
            } else {
                "--request"
            },
        ] {
            assert!(
                crate::parse(args.into_iter().chain([extra, "value"]).map(str::to_owned)).is_err()
            );
        }
    }
}
