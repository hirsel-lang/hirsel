use crate::{Action, Invocation, SdkOption, parse};

#[test]
fn browser_only_is_a_typescript_output_option() {
    for args in [
        &["sdk", "ts", "place", "--browser-only"][..],
        &["sdk", "ts-protocol", "-o", "protocol", "--browser-only"],
    ] {
        let Action::Invoke(Invocation::Sdk(request)) =
            parse(args.iter().map(|word| (*word).to_owned())).unwrap()
        else {
            panic!("expected an SDK request");
        };
        assert!(request.options.contains(&SdkOption::BrowserOnly));
    }
    assert!(parse(["sdk", "json", "place", "--browser-only"].map(str::to_owned)).is_err());
}

#[test]
fn describe_out_is_a_typescript_sdk_option_with_a_file() {
    let parse = |args: &[&str]| parse(args.iter().map(|word| (*word).to_owned()));
    let Action::Invoke(Invocation::Sdk(request)) =
        parse(&["sdk", "ts", "place", "--describe-out", "place.describe"]).unwrap()
    else {
        panic!("expected an SDK request");
    };
    assert_eq!(
        request.options,
        [SdkOption::DescribeOut("place.describe".into())]
    );
    assert!(parse(&["sdk", "ts", "place", "--describe-out"]).is_err());
    for command in ["json", "hirsel", "swift", "swift-remote", "rust-remote"] {
        assert!(parse(&["sdk", command, "place"]).is_ok(), "{command}");
        assert!(parse(&["sdk", command, "place", "--describe-out", "d"]).is_err());
    }
}

#[test]
fn opt_goal_is_a_single_value_on_source_codegen_commands() {
    for command in [
        vec!["build"],
        vec!["run"],
        vec!["prof", "run"],
        vec!["test"],
        vec!["sdk", "ts"],
        vec!["cache", "info"],
    ] {
        let parse =
            |extra: &[&str]| crate::parse(command.iter().chain(extra).map(|arg| arg.to_string()));
        assert!(parse(&["--opt-goal", "speed"]).is_ok());
        assert!(parse(&["--opt-goal", "size"]).is_ok());
        assert!(parse(&["--opt-goal", "size", "--opt-goal", "speed"]).is_err());
    }
    assert!(parse(["check", "--opt-goal", "speed"].map(str::to_owned)).is_err());
}

#[test]
fn prof_run_shares_native_build_options_and_keeps_guest_arguments() {
    use crate::{CompilerOption, describe, help, named};

    let options = |name| {
        describe(named(name).unwrap())["options"]
            .as_array()
            .unwrap()
            .clone()
    };
    let run = options("run");
    let profile = options("prof run");
    for flag in options("build") {
        if run.contains(&flag) && flag["names"][0] != "--show-settings" {
            assert!(profile.contains(&flag), "missing native option {flag}");
        }
    }
    let text = help(Some(named("prof run").unwrap()));
    assert!(text.contains("--opt-goal speed|size"));
    for flag in ["--emulator", "--sysroot", "--remote", "--recipe"] {
        assert!(!text.contains(flag));
        assert!(parse(["prof", "run", flag, "value"].map(str::to_owned)).is_err());
    }
    assert!(parse(["prof", "replay", "--opt-goal", "size"].map(str::to_owned)).is_err());
    let Action::Invoke(Invocation::Compiler(request)) = parse(
        [
            "prof",
            "run",
            "--opt-goal",
            "size",
            "-o",
            "program",
            "--out",
            "run.hprof",
            "--",
            "--opt-goal",
            "speed",
        ]
        .map(str::to_owned),
    )
    .unwrap() else {
        panic!("expected a compiler request")
    };
    assert_eq!(
        request.options,
        [
            CompilerOption::OptGoal("size".into()),
            CompilerOption::Output("program".into()),
            CompilerOption::ProfOut("run.hprof".into()),
        ]
    );
    assert_eq!(request.arguments, ["--opt-goal", "speed"]);
}

#[test]
fn product_selects_build_and_swift_products_once() {
    use crate::CompilerOption;
    let parse = |args: &[&str]| parse(args.iter().map(|word| (*word).to_owned()));
    let Action::Invoke(Invocation::Compiler(build)) = parse(&[
        "build",
        "pkg",
        "--product",
        "compute",
        "--emit",
        "staticlib",
        "--target",
        "aarch64-apple-ios",
        "--state",
        "a@1/m/T",
    ])
    .unwrap() else {
        panic!("expected a compiler request");
    };
    assert!(
        build
            .options
            .contains(&CompilerOption::Product("compute".into()))
    );
    assert!(
        build
            .options
            .contains(&CompilerOption::ComputeState("a@1/m/T".into()))
    );
    let Action::Invoke(Invocation::Sdk(swift)) = parse(&[
        "sdk",
        "swift",
        "pkg",
        "--product",
        "compute",
        "--state",
        "a@1/m/T",
        "-o",
        "out",
    ])
    .unwrap() else {
        panic!("expected an SDK request");
    };
    assert!(
        swift
            .options
            .contains(&SdkOption::Product("compute".into()))
    );
    assert!(
        swift
            .options
            .contains(&SdkOption::ComputeState("a@1/m/T".into()))
    );
    for args in [
        &["build", "--product", "compute", "--product", "place"][..],
        &[
            "sdk",
            "swift",
            "pkg",
            "--product",
            "compute",
            "--product",
            "compute",
        ],
        &["build", "--product"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
    for command in [
        &["run"][..],
        &["test"],
        &["sdk", "ts", "pkg"],
        &["sdk", "hirsel", "pkg"],
    ] {
        let args: Vec<_> = command
            .iter()
            .chain(&["--product", "compute"])
            .copied()
            .collect();
        assert!(parse(&args).is_err(), "{command:?}");
    }
}
