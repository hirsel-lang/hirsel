use crate::{Action, Invocation, ObserveOption as O, describe, named, parse, render};

#[test]
fn telemetry_tail_args_and_ndjson_schema() {
    let read = |args: &[&str]| parse(args.iter().copied().map(str::to_owned));
    let Action::Invoke(Invocation::Observe(tail)) = read(&[
        "tail",
        "--context",
        "prod",
        "--group",
        "orders@7",
        "--follow",
        "--after",
        "deadbeef",
        "--json",
    ])
    .unwrap() else {
        panic!("expected tail invocation");
    };
    assert_eq!(tail.command.name, "tail");
    assert_eq!(tail.positional, None);
    assert_eq!(
        tail.options,
        [
            O::Context("prod".into()),
            O::GroupName("orders@7".into()),
            O::Follow,
            O::After("deadbeef".into()),
            O::Json,
        ]
    );

    assert!(read(&["tail", "unexpected-positional"]).is_err());
    assert!(read(&["tail", "--group", "a", "--group", "b"]).is_err());
    assert!(read(&["tail", "--follow", "--follow"]).is_err());
    assert!(read(&["tail", "--after", "aa", "--after", "bb"]).is_err());
    assert!(read(&["tail", "--ready"]).is_err());

    assert_eq!(
        render::detect_json_invocation(&["tail", "--group", "orders", "--json"]),
        Some(("tail".into(), true))
    );
    let schema = describe(named("tail").unwrap());
    assert_eq!(schema["formats"], serde_json::json!(["text", "json"]));
    assert_eq!(schema["result"]["type"], "ndjson");
    assert_eq!(schema["result"]["contract"], "read");
    assert_eq!(schema["result"]["target_kind"], "host");
    assert_eq!(schema["result"]["authority"], "operator_uid");
    assert_eq!(schema["result"]["stream_ref"], "#/$defs/StreamRecord");
}
