use super::*;

fn request(command: &'static str, options: Vec<Opt>) -> Request<Opt> {
    let spec = hirsel_cli_args::COMMANDS
        .iter()
        .find(|spec| spec.name == command)
        .expect("command spec");
    Request {
        command: spec,
        positional: None,
        options,
        arguments: Vec::new(),
        typed: Vec::new(),
    }
}

#[test]
fn rebind_worker_detects_flag_before_separator() {
    let args = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert!(requested(&args(&["run", "--rebind-dir", "data=."])));
    assert!(requested(&args(&["run", "--rebind-dir=data=."])));
    assert!(!requested(&args(&["run", "--", "--rebind-dir", "data=."])));
    assert!(!requested(&args(&["run", "--rebind-dirs"])));
}

#[test]
fn rebind_worker_validates_conflicts_and_test_exact() {
    assert_eq!(validate(&request("run", vec![Opt::Workspace])), Ok(()));
    assert_eq!(
        validate(&request(
            "run",
            vec![Opt::RebindDir("a=b".into()), Opt::Workspace]
        )),
        Err("--rebind-dir cannot be used with --workspace".into())
    );
    assert_eq!(
        validate(&request(
            "run",
            vec![
                Opt::RebindDir("a=b".into()),
                Opt::TestBackend("native, eval".into()),
            ]
        )),
        Err("--rebind-dir cannot be used with --backend eval".into())
    );
    assert_eq!(
        validate(&request("test", vec![Opt::RebindDir("a=b".into())])),
        Err("--rebind-dir on test requires one --exact definition".into())
    );
    assert_eq!(
        validate(&request(
            "test",
            vec![Opt::RebindDir("a=b".into()), Opt::TestExact("a".into())]
        )),
        Ok(())
    );
}

#[test]
fn rebind_worker_reads_assets_and_ceiling_lines() {
    let (dirs, assets, ceiling) = read(&[
        Opt::AppImageAsset("static".into()),
        Opt::AppImageCeiling("first\n".into()),
        Opt::AppImageCeiling("one\r\ntwo\n".into()),
    ])
    .expect("read");
    assert!(dirs.is_empty());
    assert_eq!(assets, vec!["static"]);
    assert_eq!(ceiling, Some(vec!["one".into(), "two".into()]));
}
