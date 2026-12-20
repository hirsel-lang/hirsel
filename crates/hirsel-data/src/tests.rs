use super::*;
use serde_json::json;

fn record(module: &str, name: &str, fields: Vec<(&str, Shape, Option<Value>)>) -> Descriptor {
    let fields = fields
        .into_iter()
        .map(|(name, shape, default)| Field {
            name: name.into(),
            shape,
            default,
        })
        .collect();
    Descriptor::from_parts(
        module.into(),
        vec![Nominal {
            module: module.into(),
            name: name.into(),
            body: Body::Record(fields),
            validate: None,
        }],
    )
    .unwrap()
}

fn site() -> Descriptor {
    record(
        "orders_v1",
        "Site",
        vec![
            ("banner", Shape::Scalar(Scalar::String), None),
            (
                "labels",
                Shape::Map(Box::new(Shape::Scalar(Scalar::U64))),
                None,
            ),
            ("attempts", Shape::Scalar(Scalar::U8), Some(json!(3))),
            (
                "credential",
                Shape::Option(Box::new(Shape::Scalar(Scalar::String))),
                None,
            ),
        ],
    )
}

#[test]
fn checked_data_laws() {
    for (nodes, depth, key) in [
        (0, 1, "host.data.schema_nodes"),
        (65_537, 1, "host.data.schema_nodes"),
        (1, 0, "host.data.schema_depth"),
        (1, 65, "host.data.schema_depth"),
    ] {
        assert_eq!(SchemaLimits::new(nodes, depth), Err(key));
    }
    let schema = site();
    let read = |text: &str| decode(text.as_bytes(), &[&schema], Limits::default());
    let doc = read(
        r#"orders_v1.Site(labels: [("k", 18446744073709551615)], // stays
        banner: "hello")"#,
    )
    .unwrap();
    assert_eq!(
        doc.value,
        json!({"labels":[["k", "18446744073709551615"]],"banner":"hello","attempts":3,"credential":{"case":"None","fields":[]}})
    );
    for bad in [
        "other.Site(labels: [], banner: \"secret\")",
        "orders_v1.Site(labels: [])",
        "orders_v1.Site(labels: [], banner: include(\"secret\"))",
        "orders_v1.Site(labels: [], banner: \"secret\" + \"rest\")",
        "orders_v1.Site(labels: [], banner: \"secret\", banner: \"again\")",
    ] {
        let error = read(bad).unwrap_err();
        assert!(!format!("{error:?}").contains("secret"));
    }
    let duplicate = r#"orders_v1.Site(banner: "", labels: [("a", 1), ("\u{61}", 2)])"#;
    let error = read(duplicate).unwrap_err();
    assert_eq!(
        &duplicate[error.issues[0].primary.span.start as usize
            ..error.issues[0].primary.span.end as usize],
        r#""\u{61}""#
    );
    let first = error.issues[0].related.unwrap().span;
    assert_eq!(
        &duplicate[first.start as usize..first.end as usize],
        r#""a""#
    );
    let limits = Limits {
        input_bytes: 1,
        ..Limits::default()
    };
    assert_eq!(
        decode(b"not utf8\xff", &[&schema], limits)
            .unwrap_err()
            .outcome,
        Outcome::Limit("input bytes")
    );
}

#[test]
fn structural_discovery_cannot_admit_an_unwitnessed_hook() {
    let mut types = site().types;
    types[0].validate = Some("check_site".into());
    let schema = Descriptor::from_parts("orders_v1".into(), types).unwrap();
    let bytes = br#"orders_v1.Site(banner: "ready", labels: [])"#;
    let roots = [&schema];
    assert_eq!(
        structure(bytes, &roots, Limits::default()).unwrap().value["banner"],
        "ready"
    );
    let report = decode(bytes, &roots, Limits::default()).unwrap_err();
    assert_eq!(report.outcome, Outcome::Invalid);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].code, "data.structure");
    assert!(report.issues[0].message.contains("carries no rule image"));
}

// tools/decoder-fuzz builds this crate's test configuration with the libFuzzer
// callback for nightly discovery. No other build compiles it.
#[cfg(fuzzing)]
#[path = "../../../tools/decoder-fuzz/host_target.rs"]
mod host_target;
const REVIEWED_LIMITS: Limits = Limits {
    input_bytes: 4096,
    depth: 16,
    nodes: 256,
    collection: 8,
    decoded_bytes: 1024,
    comparison_bytes: 4096,
    diagnostics: 1,
    validation_steps: 1 << 22,
    validation_bytes: 1 << 22,
};

#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Observed {
    Decoded(serde_json::Value),
    Invalid(String),
    Limit(String),
}

fn orders() -> Descriptor {
    let (digest, json) = include_str!("../../hirsel-config-schema/fixtures/orders_v1.descriptor")
        .trim_end()
        .split_once(' ')
        .unwrap();
    Descriptor::embedded(json.as_bytes(), digest).unwrap()
}

fn observe(schema: &Descriptor, bytes: &[u8]) -> Observed {
    let host = decode(bytes, &[schema], REVIEWED_LIMITS).map(|document| document.value);
    match host {
        Ok(value) => Observed::Decoded(value),
        Err(error) => match error.outcome {
            Outcome::Invalid => Observed::Invalid(error.issues[0].message.clone()),
            Outcome::Limit(limit) => Observed::Limit(limit.into()),
            resource => panic!("the reader ran out of {resource:?}"),
        },
    }
}

/// Discovery's entry to the owner predicate. `expect` is a declared status
/// that the observation must also meet. Returns the observation.
#[cfg(fuzzing)]
fn discovered(input: &[u8], _schedule: usize, expect: Option<&str>) -> String {
    let observation = match observe(&orders(), input) {
        Observed::Decoded(value) => format!("decoded {value}"),
        Observed::Invalid(reason) => format!("invalid {reason}"),
        Observed::Limit(limit) => format!("limit {limit}"),
    };
    if let Some(expect) = expect {
        let status = observation.split(' ').next().unwrap();
        assert_eq!(status, expect, "discovered: declared status");
    }
    observation
}

#[test]
fn reviewed_hcfg() {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Setup {
        schema: String,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Schedule {
        kind: String,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Budget {
        input_bytes: u64,
        depth: u64,
        nodes: u64,
        collection: u64,
        decoded_bytes: u64,
        comparison_bytes: u64,
        diagnostics: u64,
    }
    type Case = hirsel_reviewed_corpus::Case<Budget, Setup, Observed, Schedule>;
    let cases: Vec<(Case, Vec<u8>)> = hirsel_reviewed_corpus::read(
        hirsel_reviewed_corpus::HCFG,
        "hcfg",
        "reviewed_hcfg",
        "hcfg-document",
        "hirsel-data-projection",
    )
    .unwrap();
    let mut statuses = [0; 3];
    for (case, bytes) in cases {
        let id = &case.id;
        let budget = &case.limits;
        let limits = Limits::from([
            budget.input_bytes,
            budget.depth,
            budget.nodes,
            budget.collection,
            budget.decoded_bytes,
            budget.comparison_bytes,
            budget.diagnostics,
            REVIEWED_LIMITS.validation_steps,
            REVIEWED_LIMITS.validation_bytes,
        ]);
        assert_eq!(
            format!("{limits:?}"),
            format!("{REVIEWED_LIMITS:?}"),
            "{id}"
        );
        assert_eq!(case.setup.schema, "orders_v1.Site", "{id}");
        assert!(
            matches!(case.schedules.as_slice(), [one] if one.kind == "contiguous"),
            "{id}"
        );
        let first = observe(&orders(), &bytes);
        assert_eq!(observe(&orders(), &bytes), first, "{id}: replay");
        assert_eq!(first, case.expected, "{id}");
        let status = match first {
            Observed::Decoded(_) => 0,
            Observed::Invalid(_) => 1,
            Observed::Limit(_) => 2,
        };
        statuses[status] += 1;
        eprintln!("{id}: {} twice", ["decoded", "invalid", "limit"][status]);
    }
    assert!(statuses.iter().all(|&count| count > 0), "{statuses:?}");
}

#[test]
fn occurrence_reports_admit_only_complete_values() {
    let byte = Shape::Scalar(Scalar::U8);
    let schema = record(
        "app",
        "R",
        vec![
            ("n", byte.clone(), None),
            ("xs", Shape::List(Box::new(byte.clone())), None),
            ("m", Shape::Map(Box::new(byte.clone())), None),
            ("retry", byte.clone(), Some(json!(3))),
            ("opt", Shape::Option(Box::new(byte)), None),
        ],
    );
    let valid = r#"app.R(n: 1, xs: [2, 0x02], m: [("a", 7)])"#;
    let field = |name: &str| PathPart::Field(name.to_owned());
    let limits = Limits {
        diagnostics: 0,
        ..Limits::default()
    };
    let doc = decode(valid.as_bytes(), &[&schema], limits).unwrap();
    let location = |spelling: &str, role| {
        let start = valid.find(spelling).unwrap() as u32;
        Origin {
            role,
            span: Span {
                start,
                end: start + spelling.len() as u32,
            },
        }
    };
    assert_eq!(
        doc.key_origin(&[field("xs")]),
        Some(location("xs", Role::Label))
    );
    assert_eq!(
        doc.origin(&[field("xs"), PathPart::Index(0)]),
        Some(location("2", Role::Value))
    );
    assert_eq!(
        doc.origin(&[field("xs"), PathPart::Index(1)]),
        Some(location("0x02", Role::Value))
    );
    assert_eq!(
        doc.key_origin(&[field("m"), PathPart::Index(0)]),
        Some(location("\"a\"", Role::MapKey))
    );
    assert_eq!(
        doc.origin(&[field("m"), PathPart::Index(0)]),
        Some(location("7", Role::Value))
    );
    let close = valid.rfind(')').unwrap() as u32;
    for (name, role) in [("opt", Role::Omitted), ("retry", Role::DeclaredDefault)] {
        assert_eq!(
            doc.origin(&[field(name)]),
            Some(Origin {
                role,
                span: Span {
                    start: close,
                    end: close
                }
            })
        );
        assert_eq!(doc.literal_span(&[field(name)]), None);
    }
    let bad = r#"app.R(z: 1, b: 9, a: 7, xs: [false, "x"], m: [("a", 2), ("\u{61}", 1)])"#;
    let verify = |source: &str, limits| decode(source.as_bytes(), &[&schema], limits).unwrap_err();
    for cap in [0, 1, 2, 6, 7, 8] {
        let report = verify(
            bad,
            Limits {
                diagnostics: cap,
                ..limits
            },
        );
        let expected = [
            ("data.unknown_field", "", Role::Label, "a", None),
            ("data.unknown_field", "", Role::Label, "b", None),
            ("data.unknown_field", "", Role::Label, "z", None),
            ("data.missing_field", "n", Role::Omitted, "", None),
            ("data.scalar", "xs", Role::Value, "false", None),
            ("data.scalar", "xs", Role::Value, "\"x\"", None),
            (
                "data.duplicate_key",
                "m",
                Role::MapKey,
                r#""\u{61}""#,
                Some("\"a\""),
            ),
        ];
        let slice = |span: Span| &bad[span.start as usize..span.end as usize];
        let details: Vec<_> = report
            .issues
            .iter()
            .map(|issue| {
                (
                    issue.code.as_str(),
                    issue.path.first().map_or("", String::as_str),
                    issue.primary.role,
                    slice(issue.primary.span),
                    issue.related.map(|r| slice(r.span)),
                )
            })
            .collect();
        assert_eq!(details, expected[..cap.min(expected.len())]);
        assert_eq!(report.truncated, cap < expected.len());
        assert_eq!(
            report.outcome,
            if cap == 0 {
                Outcome::Limit("diagnostics")
            } else {
                Outcome::Invalid
            }
        );
        if let Some(issue) = report.issues.get(3) {
            assert_eq!(issue.primary.span.start as usize, bad.len() - 1);
        }
    }
    let hard = verify(
        "app.R(n: false, xs: [1], m: [])",
        Limits {
            depth: 2,
            diagnostics: 4,
            ..limits
        },
    );
    assert_eq!(hard.outcome, Outcome::Limit("depth"));
    assert_eq!(
        hard.issues
            .iter()
            .map(|i| (i.message.as_str(), i.path.as_slice()))
            .collect::<Vec<_>>(),
        [("expected scalar literal", ["n".to_owned()].as_slice())]
    );
    let syntax = verify(
        "app.R(n: @)",
        Limits {
            diagnostics: 1,
            ..limits
        },
    );
    assert_eq!(syntax.outcome, Outcome::Invalid);
    assert_eq!(syntax.issues[0].code, "data.syntax");
    assert_eq!(
        verify("app.R(n: @)", limits).outcome,
        Outcome::Limit("diagnostics")
    );
}

#[test]
fn human_readable_hcfg_errors_render_location_line_suggestion_and_legal_fields() {
    let schema = site();
    let doc = "orders_v1.Site(\n    baner: \"hi\",\n    labels: [],\n)\n";
    let report = decode(doc.as_bytes(), &[&schema], Limits::default()).unwrap_err();
    assert_eq!(report.issues[0].code, "data.unknown_field");
    assert_eq!(report.issues[0].message, "unknown field");
    let rendered = report.render(Some(std::path::Path::new("site.hcfg")), doc.as_bytes());
    assert!(
        rendered.contains("site.hcfg:2:5: unknown field `baner`"),
        "{rendered}"
    );
    assert!(rendered.contains("baner: \"hi\","), "{rendered}");
    assert!(rendered.contains("^^^^^"), "{rendered}");
    assert!(rendered.contains("did you mean `banner`?"), "{rendered}");
    assert!(
        rendered.contains("legal fields: banner, labels, attempts, credential"),
        "{rendered}"
    );
    assert!(!rendered.contains("Invalid("), "{rendered}");
    assert!(!report.to_string().contains("Invalid("), "{report}");

    let fix = report.issues[0].fix.as_ref().expect("a near field");
    assert_eq!(
        &doc[fix.span.start as usize..fix.span.end as usize],
        "baner"
    );
    assert_eq!(fix.replacement, "banner");
    decode(fix.apply(doc).as_bytes(), &[&schema], Limits::default()).unwrap();

    for doc in [
        "orders_v1.Site(qqqqqqqq: \"hi\", banner: \"x\", labels: [])",
        "orders_v1.Site(baner: \"hi\", banner: \"x\", labels: [])",
    ] {
        let report = decode(doc.as_bytes(), &[&schema], Limits::default()).unwrap_err();
        assert_eq!(report.issues[0].code, "data.unknown_field");
        assert_eq!(report.issues[0].fix, None);
    }

    let fault = ReadFault {
        kind: ErrorKind::Invalid("wrong nominal root"),
        span: Span { start: 0, end: 5 },
    };
    assert!(
        fault
            .render(Some(std::path::Path::new("site.hcfg")), doc.as_bytes())
            .starts_with("site.hcfg:1:1: wrong nominal root\n  orders_v1.Site(")
    );
    let fault_text = fault.to_string();
    assert!(!fault_text.contains("Invalid("), "{fault_text}");
    assert!(fault_text.contains("wrong nominal root"), "{fault_text}");

    let text = Shape::Scalar(Scalar::String);
    let user_schema = record(
        "user_v1",
        "Config",
        vec![
            ("host", Shape::Option(Box::new(text.clone())), None),
            ("routes", Shape::List(Box::new(text.clone())), None),
            ("cache", Shape::Option(Box::new(text)), None),
        ],
    );
    let old = "user_v1.Config(contexts: [], routes: [])\n";
    let old_report = decode(old.as_bytes(), &[&user_schema], Limits::default()).unwrap_err();
    let old_rendered = old_report.render(
        Some(std::path::Path::new(
            "/home/alice/.config/hirsel/config.hcfg",
        )),
        old.as_bytes(),
    );
    assert!(
        old_rendered
            .contains("/home/alice/.config/hirsel/config.hcfg:1:16: unknown field `contexts`"),
        "{old_rendered}"
    );
    assert!(
        old_rendered.contains("operator contexts were removed from user_v1.Config"),
        "{old_rendered}"
    );
    assert!(
        old_rendered.contains("legal fields: host, routes, cache"),
        "{old_rendered}"
    );
}
