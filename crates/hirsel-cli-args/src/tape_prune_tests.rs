use crate::{Action, Invocation, TapeOption, parse};

#[test]
fn tape_prune_parses_drop_unit_and_keep_last_epochs() {
    let read = |args: &[&str]| parse(args.iter().copied().map(str::to_owned));

    let Action::Invoke(Invocation::Tape(prune)) = read(&[
        "tape",
        "prune",
        "run.htape",
        "--out",
        "pruned.htape",
        "--keep-last-epochs",
        "2",
        "--drop-unit",
        "root.0",
        "--drop-unit",
        "root.1",
        "--json",
    ])
    .unwrap() else {
        panic!("expected tape prune invocation");
    };
    assert_eq!(prune.command.name, "tape prune");
    assert_eq!(prune.positional.as_deref(), Some("run.htape"));
    assert_eq!(
        prune.options,
        [
            TapeOption::TapeOut("pruned.htape".into()),
            TapeOption::TapeKeepLastEpochs("2".into()),
            TapeOption::TapeDropUnit("root.0".into()),
            TapeOption::TapeDropUnit("root.1".into()),
            TapeOption::Json,
        ]
    );
}
