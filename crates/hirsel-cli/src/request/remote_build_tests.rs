use super::*;

fn parse(args: &str) -> Request<Opt> {
    let Ok(hirsel_cli_args::Action::Invoke(hirsel_cli_args::Invocation::Compiler(request))) =
        hirsel_cli_args::parse(args.split(' ').map(str::to_owned))
    else {
        panic!("{args} does not parse as a compiler request");
    };
    request
}

#[test]
fn admission_keeps_only_flags_that_leave_the_remote_build_unchanged() {
    let origin = "https://builder.example";
    let admitted = parse(&format!(
        "build app --release --remote {origin} -o out/app --entry main --locked --json \
         --grant Env=HOME --set build.root_limit=1048576 --set host.remote.read_s=30"
    ));
    assert_eq!(admit(&admitted).unwrap().as_deref(), Some(origin));
    assert_eq!(admit(&parse("build app --release")).unwrap(), None);
    for refused in [
        "--offline",
        "--frozen",
        "--recipe 00",
        "--code-store cs",
        "--workspace",
        "--show-settings",
        "--source-std",
        "--target wasm32-unknown-unknown",
        "--emit module",
        "--backend cranelift",
        "--opt-goal size",
        "--grant Foreign=libz@1/c/z",
        "--set host.cache.dir=x",
    ] {
        let request = parse(&format!("build app --release --remote {origin} {refused}"));
        let flag = refused.split(' ').next().unwrap();
        let error = admit(&request).unwrap_err().to_string();
        assert!(error.starts_with(flag), "{refused}: {error}");
    }
    assert_eq!(
        admit(&parse(&format!("build app --remote {origin}")))
            .unwrap_err()
            .to_string(),
        "build --remote requires --release"
    );
}

fn cache(url: &str, trusted: &[&str]) -> hirsel_config_schema::user_v1::Remote {
    hirsel_config_schema::user_v1::Remote {
        url: url.into(),
        namespace: None,
        trusted: trusted.iter().map(|k| (*k).into()).collect(),
        trusted_checkers: Vec::new(),
        trusted_testers: Vec::new(),
        signing_key: None,
        verdict_epochs: Vec::new(),
        read_auth: None,
        write_auth: None,
        settings: None,
    }
}

#[test]
fn builder_key_is_the_single_https_trust_root() {
    let key = "AB".repeat(32);
    let url = "https://depot.example";
    assert_eq!(
        builder(Some(&cache(url, &[&key]))).unwrap(),
        "ab".repeat(32)
    );
    for refused in [
        cache(url, &[]),
        cache(url, &[&key, &"cd".repeat(32)]),
        cache(url, &[&"ab".repeat(31)]),
        cache("http://depot.example", &[&key]),
        cache("file:///depot", &[&key]),
    ] {
        assert!(builder(Some(&refused)).is_err(), "{:?}", refused.url);
    }
    assert!(builder(None).is_err());
}

#[test]
fn driver_wrapped_executor_stops_keep_their_exit_codes() {
    fn exit(error: io::Error, json: bool) -> i32 {
        let wrapped: Error = Box::new(io::Error::other(error));
        match outcome(Err(wrapped), json) {
            Ok(Outcome::Exit(code)) => code,
            Err(error) => match error.downcast::<hirsel_cli_output::Failure>() {
                Ok(failure) => failure.refusal.exit_class.code(),
                Err(error) => panic!("unmapped: {error}"),
            },
            Ok(_) => panic!("unexpected outcome"),
        }
    }
    let busy = || into_io(Failure::Unavailable("HTTP 429".into()));
    let interrupted = || into_io(Failure::Interrupted);
    assert_eq!(exit(busy(), false), 75);
    assert_eq!(exit(busy(), true), 75);
    assert_eq!(exit(interrupted(), false), 130);
    assert_eq!(exit(interrupted(), true), 130);
    assert_ne!(interrupted().kind(), io::ErrorKind::Interrupted);
    let invalid = into_io(Failure::Invalid("remote builder failed: x".into()));
    assert_ne!(invalid.kind(), io::ErrorKind::InvalidData);
    assert!(matches!(
        outcome(Err(Box::new(invalid)), false),
        Err(error) if error.to_string() == "remote builder failed: x"
    ));
}
