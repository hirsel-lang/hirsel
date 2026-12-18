use super::desk::{Collection, DeskReply, DeskRequest, Form, Identity, Row, State, decode, encode};
use super::desk_host::DeskTransport;
use super::{EvalWireRequest, execute_standalone, execute_warm, execute_with_driver};
use crate::launcher::session::DeskTarget;
use hirsel_core_driver::{Driver, dev_build::Session};
use hirsel_core_ids::CompilerIdentity;
use serde_json::json;
use std::collections::BTreeMap;

struct MockDeskTransport {
    rows: Vec<Row>,
}

impl DeskTransport for MockDeskTransport {
    fn exchange(
        &mut self,
        _pin: u64,
        _target: DeskTarget,
        frame: &[u8],
    ) -> Result<(u64, Vec<u8>), String> {
        let req = decode::<DeskRequest>(frame)?;
        let reply = match req {
            DeskRequest::Catalog => DeskReply::Cataloged(
                Identity {
                    store_hi: 1,
                    store_lo: 2,
                    head: 5,
                },
                vec![Collection {
                    name: "notes".into(),
                    table: "notes".into(),
                    form: Form::Table,
                    state: State::Public,
                    revision: Vec::new(),
                    key: Vec::new(),
                    values: Vec::new(),
                    rows: self.rows.len() as u64,
                    charge: 64,
                    tiered: false,
                }],
            ),
            DeskRequest::Count { .. } => DeskReply::Counted(self.rows.len() as u64),
            DeskRequest::Page { limits, .. } => {
                let take = (limits.rows as usize).min(self.rows.len());
                DeskReply::Paged {
                    rows: self.rows[..take].to_vec(),
                    next: None,
                }
            }
            DeskRequest::Get { keys, .. } => {
                let vals = keys
                    .iter()
                    .map(|k| {
                        self.rows
                            .iter()
                            .find(|r| r.key == *k)
                            .map(|r| r.value.clone())
                    })
                    .collect();
                DeskReply::Got(vals)
            }
            DeskRequest::Stats => DeskReply::Sized(
                Identity {
                    store_hi: 1,
                    store_lo: 2,
                    head: 5,
                },
                Vec::new(),
                Vec::new(),
            ),
            DeskRequest::ChangesPage { .. } => DeskReply::Changed {
                changes: Vec::new(),
                next: None,
            },
        };
        Ok((1, encode(&reply)?))
    }
}

fn test_compiler() -> CompilerIdentity {
    CompilerIdentity::new(hirsel_core_ids::ContentHash::of_parts(
        "hirsel.eval.test.v1",
        [b"eval-test".as_slice()],
    ))
}

#[test]
fn eval_replay_schema_plan_supplies_store_fields() {
    use hirsel_core_syntax::{NodeId, NodeKind, ParseMode, Symbols, parse};

    let mut head = super::PackageManifest::mapped(
        std::path::Path::new("."),
        hirsel_core_ids::PackageId::v1("app"),
        vec![("api.hirsel".into(), "api".into())],
        false,
        vec![],
    );
    head.sources[0].captured = Some(super::CapturedSource {
        bytes: "fn schema(mut d: store.Declare) -> Result[(), store.Error] { Ok(()) }".into(),
        name: None,
        on_disk: false,
        test: false,
    });
    let spec = super::EvalReplaySpec {
        entry_path: "app@1/api/read".into(),
        entry_kind: "Query".into(),
        args_hex: String::new(),
        caller_issuer: 0,
        caller_subject_hex: String::new(),
        history: Some(super::EvalHistory {
            token: 1,
            version: 1,
            at: 0,
            seed: 0,
            trace_hex: String::new(),
        }),
        event_meta_hex: None,
        event_meta_error: None,
    };
    let (_, _, helper, _) = super::plan_eval_replay(&head, &spec, true).unwrap();
    let store =
        std::fs::read_to_string("../../core/programs/store/store-api-migration.hirsel").unwrap();
    let syntax = |text: &str| {
        let parsed = parse(text, ParseMode::Source, &mut Symbols::default());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        parsed.syntax
    };
    let store_file = syntax(&store);
    let declaration = &store_file.tree;
    let plan = store_file
        .items()
        .find(|item| {
            let node = declaration.node(item.root);
            node.kind == NodeKind::TypeDecl
                && declaration.token_text(&store, node.token.unwrap()) == "SchemaPlan"
        })
        .expect("Store SchemaPlan");
    let mut expected = declaration
        .children(plan.root)
        .iter()
        .copied()
        .filter(|&id| declaration.node(id).kind == NodeKind::Fields)
        .flat_map(|id| declaration.children(id))
        .map(|&id| declaration.token_text(&store, declaration.node(id).token.unwrap()))
        .collect::<Vec<_>>();
    assert!(!expected.is_empty());
    expected.sort_unstable();

    let generated = syntax(&helper).tree;
    let mut plans = generated.nodes.iter().enumerate().filter_map(|(i, node)| {
        if node.kind != NodeKind::Call {
            return None;
        }
        let (callee, args) = generated.children(NodeId(i as u32)).split_first()?;
        let name = generated.token_text(&helper, generated.node(*callee).token?);
        (name == "SchemaPlan").then_some(args)
    });
    let mut supplied = plans
        .next()
        .expect("replay SchemaPlan")
        .iter()
        .map(|&id| {
            let arg = generated.node(id);
            assert_eq!(arg.kind, NodeKind::LabelledArgument);
            generated.token_text(&helper, arg.token.unwrap())
        })
        .collect::<Vec<_>>();
    assert!(plans.next().is_none());
    supplied.sort_unstable();
    assert_eq!(supplied, expected);
}

#[test]
fn eval_guest_fail_cannot_claim_a_replay_refusal() {
    let req = EvalWireRequest {
        source: r#"pub fn main() -> u64 { fail("replay event budget exhausted") }"#.into(),
        is_module: true,
        ..EvalWireRequest::default()
    };
    let reply = execute_standalone(test_compiler(), &req);
    assert_eq!(reply.exit_code, 2, "{reply:?}");
    assert_eq!(reply.receipt.status, "failed");
    assert_eq!(reply.causes, ["Fail"]);
    assert!(reply.value.is_none() && reply.diff.is_empty() && reply.events.is_empty());
}

#[test]
fn eval_pure_expression_and_module_and_json() {
    let compiler = test_compiler();
    let req = EvalWireRequest {
        source: "1u64 + 2u64 * 3u64".into(),
        ..EvalWireRequest::default()
    };
    let reply = execute_standalone(compiler, &req);
    assert_eq!(reply.exit_code, 0, "{reply:?}");
    assert_eq!(reply.value.as_deref(), Some("7"));
    assert_eq!(reply.json, Some(json!(7)));

    let str_req = EvalWireRequest {
        source: "\"hirsel\"".into(),
        ..EvalWireRequest::default()
    };
    let str_reply = execute_standalone(compiler, &str_req);
    assert_eq!(str_reply.exit_code, 0, "{str_reply:?}");
    assert_eq!(str_reply.value.as_deref(), Some("\"hirsel\""));
    assert_eq!(str_reply.json, Some(json!("hirsel")));

    let mod_req = EvalWireRequest {
        source:
            "type Pair { a: u64, b: bool }\npub fn main() -> Pair { Pair(a: 42u64, b: true) }\n"
                .into(),
        is_module: true,
        ..EvalWireRequest::default()
    };
    let mod_reply = execute_standalone(compiler, &mod_req);
    assert_eq!(mod_reply.exit_code, 0, "{mod_reply:?}");
    assert_eq!(mod_reply.value.as_deref(), Some("Pair(a: 42, b: true)"));
    assert_eq!(mod_reply.json, Some(json!({"a": 42, "b": true})));
}

#[test]
fn eval_pure_refuses_desk_and_unbound_capabilities_e_l1() {
    let compiler = test_compiler();
    let req = EvalWireRequest {
        source: "desk.count(db, \"notes\")".into(),
        ..EvalWireRequest::default()
    };
    let reply = execute_standalone(compiler, &req);
    assert_eq!(
        reply.exit_code, 1,
        "desk must not resolve in pure eval: {reply:?}"
    );
    assert!(reply.value.is_none());
    assert!(!reply.diagnostics.is_empty());
}

#[test]
fn eval_desk_row_cap_is_uncatchable_e_l2() {
    let compiler = test_compiler();
    let mut driver = Driver::new(compiler);
    let mut transport = MockDeskTransport {
        rows: vec![
            Row {
                key: vec![0, 0, 0, 0, 0, 0, 0, 1],
                value: vec![1, 0, 10],
            },
            Row {
                key: vec![0, 0, 0, 0, 0, 0, 0, 2],
                value: vec![1, 0, 20],
            },
        ],
    };
    let script = r#"
pub fn main(db: desk.Db) -> u64 {
    match desk.scan_raw(db, "notes", 10u64) {
        Ok(rows) => list.len(rows),
        Error(_) => 999u64,
    }
}
"#;
    let capped_req = EvalWireRequest {
        source: script.into(),
        is_module: true,
        row_limit: 1,
        ..EvalWireRequest::default()
    };
    let capped = execute_with_driver(
        &mut driver,
        None,
        false,
        &capped_req,
        &BTreeMap::new(),
        Some(&mut transport),
        None,
    );
    assert_eq!(capped.exit_code, 3, "row-limit cap must exit 3: {capped:?}");
    assert!(capped.value.is_none(), "capped run must print no value");
    assert_eq!(capped.receipt.cap.as_deref(), Some("row-limit"));

    let ok_req = EvalWireRequest {
        row_limit: 2,
        ..capped_req
    };
    let ok = execute_with_driver(
        &mut driver,
        None,
        false,
        &ok_req,
        &BTreeMap::new(),
        Some(&mut transport),
        None,
    );
    assert_eq!(ok.exit_code, 0, "{ok:?}");
    assert_eq!(ok.value.as_deref(), Some("2"));

    let expr_req = EvalWireRequest {
        source: "desk.count_at(db, schema.notes(), Unbounded, Unbounded)".into(),
        ..EvalWireRequest::default()
    };
    let expr_ok = execute_with_driver(
        &mut driver,
        None,
        false,
        &expr_req,
        &BTreeMap::new(),
        Some(&mut transport),
        None,
    );
    assert_eq!(expr_ok.exit_code, 0, "{expr_ok:?}");
    assert_eq!(expr_ok.value.as_deref(), Some("Ok(2)"));
}

#[test]
fn eval_warm_session_reuses_core_image() {
    let compiler = test_compiler();
    let mut session = Session::default();
    let req1 = EvalWireRequest {
        source: "10u64 + 20u64".into(),
        ..EvalWireRequest::default()
    };
    let r1 = execute_warm(compiler, &mut session, &req1);
    assert_eq!(r1.exit_code, 0, "{r1:?}");
    assert_eq!(r1.value.as_deref(), Some("30"));

    let req2 = EvalWireRequest {
        source: "30u64 + 12u64".into(),
        ..EvalWireRequest::default()
    };
    let r2 = execute_warm(compiler, &mut session, &req2);
    assert_eq!(r2.exit_code, 0, "{r2:?}");
    assert_eq!(r2.value.as_deref(), Some("42"));
    assert!(
        r2.receipt.warm,
        "second warm eval must hit cached image: {r2:?}"
    );
}
#[test]
fn eval_what_if_cow_overlay_reads_own_writes_and_emits_diff() {
    let compiler = test_compiler();
    let mut driver = Driver::new(compiler);
    let mut transport = MockDeskTransport {
        rows: vec![
            Row {
                key: vec![0, 0, 0, 0, 0, 0, 0, 1],
                value: vec![1, 0, 10],
            },
            Row {
                key: vec![0, 0, 0, 0, 0, 0, 0, 2],
                value: vec![1, 0, 20],
            },
        ],
    };
    let original_rows = transport.rows.clone();

    let script = r#"
pub fn main(db: desk.Db) -> (u64, u64, bool, bool) {
    let mut v1: Bytes = list.new()
    list.push(mut v1, 99u8)
    let mut v3: Bytes = list.new()
    list.push(mut v3, 33u8)
    let _ = desk.put_u64(db, "notes", 3u64, v3)
    let _ = desk.put_u64(db, "notes", 1u64, v1)
    let _ = desk.delete_u64(db, "notes", 2u64)
    let _ = desk.put_u64(db, "notes", 4u64, v3)
    let _ = desk.delete_u64(db, "notes", 4u64)
    let c = match desk.count(db, "notes") {
        Ok(n) => n,
        Error(_) => 999u64,
    }
    let scan_n = match desk.scan_raw(db, "notes", 10u64) {
        Ok(rs) => list.len(rs),
        Error(_) => 999u64,
    }
    let saw_3 = match desk.get_u64(db, "notes", 3u64) {
        Ok(Some(take b)) => list.len(b) == 1u64 && b[0u64] == 33u8,
        _ => false,
    }
    let gone_2 = match desk.get_u64(db, "notes", 2u64) {
        Ok(None) => true,
        _ => false,
    }
    (c, scan_n, saw_3, gone_2)
}
"#;
    let req = EvalWireRequest {
        source: script.into(),
        is_module: true,
        what_if: true,
        ..EvalWireRequest::default()
    };
    let reply = execute_with_driver(
        &mut driver,
        None,
        false,
        &req,
        &BTreeMap::new(),
        Some(&mut transport),
        None,
    );
    assert_eq!(reply.exit_code, 0, "{reply:?}");
    assert_eq!(reply.value.as_deref(), Some("(2, 2, true, true)"));
    assert_eq!(transport.rows, original_rows);
    assert_eq!(reply.diff.len(), 3, "{:?}", reply.diff);
    assert_eq!(reply.diff[0].kind, "changed");
    assert_eq!(reply.diff[0].key_hex, "0000000000000001");
    assert_eq!(reply.diff[0].before_hex.as_deref(), Some("01000a"));
    assert_eq!(reply.diff[0].after_hex.as_deref(), Some("63"));
    assert_eq!(reply.diff[1].kind, "removed");
    assert_eq!(reply.diff[1].key_hex, "0000000000000002");
    assert_eq!(reply.diff[1].before_hex.as_deref(), Some("010014"));
    assert!(reply.diff[1].after_hex.is_none());
    assert_eq!(reply.diff[2].kind, "added");
    assert_eq!(reply.diff[2].key_hex, "0000000000000003");
    assert!(reply.diff[2].before_hex.is_none());
    assert_eq!(reply.diff[2].after_hex.as_deref(), Some("21"));
    let (out, err) = reply.terminal(false).unwrap();
    assert_eq!(
        out,
        concat!(
            "(2, 2, true, true)\n",
            "~ notes 0000000000000001 01000a -> 63\n",
            "- notes 0000000000000002 010014\n",
            "+ notes 0000000000000003 21\n"
        )
    );
    assert!(err.is_empty());
}

#[test]
fn eval_writes_refused_without_what_if_l_d7() {
    let compiler = test_compiler();
    let mut driver = Driver::new(compiler);
    let mut transport = MockDeskTransport {
        rows: vec![Row {
            key: vec![0, 0, 0, 0, 0, 0, 0, 1],
            value: vec![1, 0, 10],
        }],
    };
    let original_rows = transport.rows.clone();
    let script = r#"
pub fn main(db: desk.Db) -> u64 {
    let mut v: Bytes = list.new()
    list.push(mut v, 7u8)
    match desk.put_u64(db, "notes", 9u64, v) {
        Ok(()) => 1u64,
        Error(_) => 2u64,
    }
}
"#;
    let req = EvalWireRequest {
        source: script.into(),
        is_module: true,
        what_if: false,
        ..EvalWireRequest::default()
    };
    let reply = execute_with_driver(
        &mut driver,
        None,
        false,
        &req,
        &BTreeMap::new(),
        Some(&mut transport),
        None,
    );
    assert_eq!(
        reply.exit_code, 2,
        "write without --what-if must stop uncatchably (exit 2): {reply:?}"
    );
    assert!(reply.value.is_none(), "refused write must emit no value");
    assert!(reply.diff.is_empty());
    assert_eq!(transport.rows, original_rows);
}

#[test]
fn desk_catalog_checks_nested_metadata_before_exposing_the_head() {
    use super::desk_host::DeskState;

    struct Catalog(Vec<u8>);
    impl DeskTransport for Catalog {
        fn exchange(
            &mut self,
            _: u64,
            _: DeskTarget,
            frame: &[u8],
        ) -> Result<(u64, Vec<u8>), String> {
            assert_eq!(frame, &[0; 4]);
            Ok((0, self.0.clone()))
        }
    }

    let mut reply = vec![0; 20];
    reply.extend_from_slice(&u64::MAX.to_le_bytes());
    reply.extend_from_slice(b"\x01\0\0\0\x01\0\0\0t\x01\0\0\0t");
    reply.extend_from_slice(b"\x01\0\0\0\x02\0\0\0");
    reply.extend_from_slice(&[0; 8]);
    reply.extend_from_slice(b"\x01\0\0\0\x02\x01");
    reply.extend_from_slice(&42u64.to_le_bytes());
    reply.extend_from_slice(b"\x02\0\0\0\xff\0");
    reply.extend_from_slice(&[0; 16]);
    let read = |bytes: Vec<u8>| {
        DeskState::new(
            &mut Catalog(bytes),
            DeskTarget::Latest,
            10,
            1024,
            false,
            false,
        )
        .fetch_catalog()
    };
    assert_eq!(read(reply.clone()).unwrap_err(), "Truncated");
    reply.push(2);
    assert_eq!(read(reply.clone()).unwrap_err(), "InvalidTag");
    *reply.last_mut().unwrap() = 1;
    let (head, cols) = read(reply.clone()).unwrap();
    assert_eq!(head, u64::MAX);
    assert_eq!(cols[0].form, Form::SeqTable);
    assert_eq!(cols[0].state, State::Failed);
    assert!(cols[0].tiered);
    assert_eq!(cols[0].values[0].number, 258);
    assert_eq!(cols[0].values[0].fingerprint, 42);
    assert_eq!(cols[0].values[0].schema, [255, 0]);
    reply.push(0);
    assert_eq!(read(reply).unwrap_err(), "TrailingBytes");
}

#[test]
fn eval_reply_keeps_diagnostics_exclusive_and_machine_fields_distinct() {
    let mut reply = super::EvalWireReply::error_reply(1, "bad input", "EVAL");
    reply.diagnostics[0].file = Some("main.hirsel".into());
    reply.diagnostics[0].line = Some(8);
    reply.diagnostics[0].column = Some(13);
    reply.diagnostics.push(super::EvalDiagnostic {
        message: "no location".into(),
        ..Default::default()
    });
    reply.trace.push("extra".into());
    reply.desk_head = Some(999);
    assert_eq!(
        reply.terminal(false).unwrap(),
        (
            String::new(),
            "error[EVAL]: main.hirsel:8:13: bad input\nerror: no location\n".into()
        )
    );
    let (machine, stderr) = reply.terminal(true).unwrap();
    assert!(machine.ends_with('\n') && stderr.is_empty());
    let json: serde_json::Value = serde_json::from_str(&machine).unwrap();
    assert_eq!(json["desk_head"], 999);
    assert_eq!(json["exit_code"], 1);
    assert!(json.get("causes").is_none());
    assert_eq!(
        super::reply_to_lsp_json(&reply),
        json!({
            "exitCode": 1, "status": "diagnostics", "value": null, "json": null,
            "diagnostics": json["diagnostics"], "trace": ["extra"], "diff": [], "causes": [],
            "receipt": json["receipt"],
        })
    );
}

#[test]
fn eval_reply_preserves_nested_values_and_orders_terminal_details() {
    let defaults = EvalWireRequest::default();
    assert_eq!(
        (
            defaults.step_limit,
            defaults.byte_limit,
            defaults.row_limit,
            defaults.read_limit
        ),
        (50_000_000, 64 << 20, 100_000, 64 << 20)
    );
    let reply = super::EvalWireReply {
        value: Some("λ".into()),
        json: Some(json!({"key": [u64::MAX, "/receipt/status"]})),
        trace: vec!["a".into(), "b".into()],
        causes: vec!["outer".into(), "inner".into()],
        receipt: super::EvalReceipt {
            status: "capped row-limit".into(),
            cap: Some("row-limit".into()),
            steps: 42,
            rows_read: 2,
            bytes_read: 99,
            check_ms: 0.0001234567890123456,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(reply.terminal(false).unwrap(), ("λ\n".into(),
        "trace: a\ntrace: b\nfailed: outer -> inner\ncapped row-limit (42 steps, 2 rows, 99 bytes)\n".into()));
    let editor = super::reply_to_lsp_json(&reply);
    assert_eq!(
        editor["json"],
        json!({"key": [u64::MAX, "/receipt/status"]})
    );
    assert_eq!(editor["receipt"]["check_ms"], reply.receipt.check_ms);
    assert_eq!(editor["status"], "capped row-limit");
    assert_eq!(editor["diagnostics"], json!([]));
}

struct Image(Vec<u8>);

impl hirsel_core_layout::show::Memory for Image {
    fn read(&self, at: u64, out: &mut [u8]) {
        out.copy_from_slice(&self.0[at as usize..at as usize + out.len()]);
    }
}

#[test]
fn eval_json_all_scalar_widths_and_float_edges() {
    use hirsel_core_layout::{
        Scalar::*,
        show::{Node, Show},
    };
    for (scalar, bits, expected) in [
        (Bool, 2u64, json!(true)),
        (Char, 0x1f6b2, json!("🚲")),
        (Char, 0xd800, json!("�")),
        (I8, 0x80, json!(i8::MIN)),
        (I16, 0x7fff, json!(i16::MAX)),
        (I32, 0x80000000, json!(i32::MIN)),
        (I64, u64::MAX, json!(-1)),
        (U8, u64::MAX, json!(u8::MAX)),
        (U16, u64::MAX, json!(u16::MAX)),
        (U32, u64::MAX, json!(u32::MAX)),
        (U64, u64::MAX, json!(u64::MAX)),
        (F32, u64::from(0.1f32.to_bits()), json!(f64::from(0.1f32))),
        (F32, u64::from(f32::NAN.to_bits()), json!(null)),
        (F64, 1, json!(f64::from_bits(1))),
        (F64, f64::NEG_INFINITY.to_bits(), json!(null)),
    ] {
        let show = Show {
            nodes: vec![Node::Scalar(scalar)],
            ..Default::default()
        };
        let memory = Image(bits.to_le_bytes().to_vec());
        assert_eq!(
            super::desk_host::render_json(&show, 0, &memory),
            expected,
            "{scalar:?}"
        );
    }
}

#[test]
fn eval_json_variant_shapes_and_memory_offsets() {
    use hirsel_core_layout::{
        Encoding, Scalar, Tag,
        show::{Case, Node, Part, Show},
    };
    let part = |label: Option<&str>, offset| Part {
        label: label.map(str::to_owned),
        offset,
        node: 1,
    };
    let case = |name: &str, parts| Case {
        name: name.into(),
        parens: true,
        parts,
    };
    let show = Show {
        root: 0,
        offset: 1,
        nodes: vec![
            Node::Variant {
                tag: Some(Tag {
                    offset: 0,
                    width: 1,
                    encoding: Encoding::Direct,
                }),
                cases: vec![
                    case("Empty", vec![]),
                    case("Single", vec![part(None, 1)]),
                    case("Pair", vec![part(None, 1), part(None, 2)]),
                    case("Named", vec![part(Some("y"), 2), part(Some("x"), 1)]),
                ],
            },
            Node::Scalar(Scalar::U8),
        ],
    };
    for (tag, expected) in [
        json!("Empty"),
        json!({"Single": 42}),
        json!({"Pair": [42, 7]}),
        json!({"Named": {"x": 42, "y": 7}}),
        json!("<variant>"),
    ]
    .into_iter()
    .enumerate()
    {
        let memory = Image(vec![0, 0, tag as u8, 42, 7]);
        assert_eq!(super::desk_host::render_json(&show, 1, &memory), expected);
    }
}

#[test]
fn eval_json_depth_limit_applies_to_the_value_not_worker_calls() {
    use hirsel_core_layout::show::{Node, Show};
    let show = Show {
        nodes: vec![Node::Array {
            element: 0,
            stride: 0,
            count: 1,
        }],
        ..Default::default()
    };
    let value = super::desk_host::render_json(&show, 0, &Image(vec![]));
    let mut at = &value;
    for _ in 0..128 {
        at = &at.as_array().unwrap()[0];
    }
    assert_eq!(at, "<depth>");
}
