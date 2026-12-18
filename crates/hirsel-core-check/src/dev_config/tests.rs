use super::*;

fn parse(text: &str) -> Module {
    hirsel_core_ir::text::parse(text).unwrap()
}

#[test]
fn pure_plain_configs_with_equal_types_and_distinct_needs_get_distinct_digests() {
    let make = |flags: u64| {
        parse(&format!(
            r#"core v1
type t0 = own "Config" send {{ flags: u64 }}
sig g0 = () -> () dest t0
inst n0 = app@1/main/dev_config [] []
fn f0 = n0 g0 {{
  addr a0 = v0 : t0
  addr a1 = a0 field 0 : u64
b0(v0: ptr(place t0)):
  step
  address a0
  address a1
  v1: u64 = const {flags}
  store a1, v1
  return
}}
"#
        ))
    };
    let a = evaluate_dev_config(&make(1), FuncId(0), DevConfigBudget::default()).unwrap();
    let b = evaluate_dev_config(&make(2), FuncId(0), DevConfigBudget::default()).unwrap();
    let a_again = evaluate_dev_config(&make(1), FuncId(0), DevConfigBudget::default()).unwrap();
    assert_eq!(a.digest, a_again.digest);
    assert_ne!(a.digest, b.digest);
}

#[test]
fn pure_config_may_read_code_identity_of_effectful_handler_descriptor() {
    let hex_id = "61707040312f6d61696e2f6875625f68616e646c6572282977616974732d3e2829";
    let via_carrier = parse(&format!(
        r#"core v1
type t0 = own "Bytes" send held seq u8 {{ bytes: seq u8 }}
static d0 align 1 hex {hex_id}
sig g0 = () -> () dest t0
sig g1 = () -> ()
inst n0 = app@1/main/dev_config [] []
inst n1 = app@1/main/hub_handler [] []
inst n2 = core@1/provide/random [] []
fn f0 = n0 g0 {{
  addr a0 = v0 : t0
b0(v0: ptr(place t0)):
  step
  v1: u64 = descriptor f1, d0
  address a0
  carrier a0 descriptor_identity v1
  return
}}
fn f1 = n1 g1 {{
b0:
  call f2 g1 ()
  return
}}
fn f2 = n2 g1 extern
"#
    ));
    let checked = evaluate_dev_config(&via_carrier, FuncId(0), DevConfigBudget::default()).unwrap();
    assert_eq!(checked.bytes, b"app@1/main/hub_handler()waits->()");

    let via_rt = parse(&format!(
        r#"core v1
type t0 = own "Bytes" send held seq u8 {{ bytes: seq u8 }}
static d0 align 1 hex {hex_id}
sig g0 = () -> () dest t0
sig g1 = () -> ()
sig g2 = (u64, &mut t0) -> ()
inst n0 = app@1/main/dev_config [] []
inst n1 = app@1/main/hub_handler [] []
inst n2 = core@1/provide/random [] []
fn f0 = n0 g0 {{
  addr a0 = v0 : t0
b0(v0: ptr(place t0)):
  step
  v1: u64 = descriptor f1, d0
  address a0
  call rt.code_identity g2 (v1, &a0)
  return
}}
fn f1 = n1 g1 {{
b0:
  call f2 g1 ()
  return
}}
fn f2 = n2 g1 extern
"#
    ));
    let checked_rt = evaluate_dev_config(&via_rt, FuncId(0), DevConfigBudget::default()).unwrap();
    assert_eq!(checked_rt.bytes, b"app@1/main/hub_handler()waits->()");
    assert_eq!(checked_rt.digest, checked.digest);
}

#[test]
fn dead_branch_closed_ops_fresh_identities_imports_and_host_ops_are_refused() {
    let cases: &[(&str, fn(&DevConfigRefusal) -> bool)] = &[
        (
            r#"core v1
sig g0 = () -> (u64)
sig g1 = () -> ()
inst n0 = app@1/main/dev_config [] []
inst n1 = core@1/unique/new [] []
fn f0 = n0 g0 {
b0:
  v0: bool = const false
  branch v0, b1, b2
b1:
  call f1 g1 ()
  jump b2
b2:
  v1: u64 = const 7
  return v1
}
fn f1 = n1 g1 extern
"#,
            |r| {
                matches!(
                    r,
                    DevConfigRefusal::ClosedOperation {
                        name: "unique.new",
                        ..
                    }
                )
            },
        ),
        (
            r#"core v1
sig g0 = () -> (u64)
sig g1 = () -> ()
inst n0 = app@1/main/dev_config [] []
fn f0 = n0 g0 {
b0:
  v0: bool = const false
  branch v0, b1, b2
b1:
  call rt.closed_10 g1 ()
  jump b2
b2:
  v1: u64 = const 7
  return v1
}
"#,
            |r| {
                matches!(
                    r,
                    DevConfigRefusal::ClosedOperation {
                        name: "task.check_cancel",
                        ..
                    }
                )
            },
        ),
        (
            r#"core v1
sig g0 = () -> (u64)
sig g1 = () -> ()
inst n0 = app@1/main/dev_config [] []
inst n1 = app@1/foreign/import_fn [] []
fn f0 = n0 g0 {
b0:
  v0: bool = const false
  branch v0, b1, b2
b1:
  call f1 g1 ()
  jump b2
b2:
  v1: u64 = const 7
  return v1
}
fn f1 = n1 g1 extern
"#,
            |r| matches!(r, DevConfigRefusal::ForeignImport { .. }),
        ),
        (
            r#"core v1
sig g0 = () -> (u64)
sig g1 = () -> (u64)
inst n0 = app@1/main/dev_config [] []
fn f0 = n0 g0 {
b0:
  v0: bool = const false
  branch v0, b1, b2
b1:
  v2: u64 = call rt.launch_word g1 ()
  jump b2
b2:
  v1: u64 = const 7
  return v1
}
"#,
            |r| matches!(r, DevConfigRefusal::EffectfulOperation { .. }),
        ),
        (
            r#"core v1
sig g0 = () -> (u64)
sig g1 = (u64, u64) -> (u64)
inst n0 = app@1/main/dev_config [] []
fn f0 = n0 g0 {
b0:
  v0: bool = const false
  branch v0, b1, b2
b1:
  v2: u64 = const 0
  v3: u64 = call rt.code_revision g1 (v2, v2)
  jump b2
b2:
  v1: u64 = const 7
  return v1
}
"#,
            |r| matches!(r, DevConfigRefusal::EffectfulOperation { .. }),
        ),
        (
            r#"core v1
sig g0 = () -> (u64)
sig g1 = () -> ()
inst n0 = app@1/main/dev_config [] []
inst n1 = app@1/main/helper [] []
fn f0 = n0 g0 {
b0:
  v0: bool = const false
  branch v0, b1, b2
b1:
  v2: ptr(fn g1) = fnref f1
  call v2 g1 ()
  jump b2
b2:
  v1: u64 = const 7
  return v1
}
fn f1 = n1 g1 {
b0:
  return
}
"#,
            |r| matches!(r, DevConfigRefusal::IndirectCall { .. }),
        ),
    ];

    for (index, (src, check)) in cases.iter().enumerate() {
        let module = parse(src);
        let err = evaluate_dev_config(&module, FuncId(0), DevConfigBudget::default())
            .expect_err(&format!("case {index} must be refused"));
        assert!(check(&err), "case {index} got unexpected refusal: {err:?}");
    }
}

#[test]
fn budget_exhaustion_is_refused_deterministically() {
    let looping = parse(
        r#"core v1
sig g0 = () -> (u64)
inst n0 = app@1/main/dev_config [] []
fn f0 = n0 g0 {
b0:
  jump b1
b1:
  step
  jump b1
}
"#,
    );
    assert_eq!(
        evaluate_dev_config(
            &looping,
            FuncId(0),
            DevConfigBudget {
                steps: 8,
                ..DevConfigBudget::default()
            },
        )
        .unwrap_err(),
        DevConfigRefusal::BudgetExhausted(BudgetKind::Steps)
    );

    let step_free_loop = parse(
        r#"core v1
sig g0 = () -> (u64)
inst n0 = app@1/main/dev_config [] []
fn f0 = n0 g0 {
b0:
  jump b1
b1:
  jump b1
}
"#,
    );
    assert_eq!(
        evaluate_dev_config(
            &step_free_loop,
            FuncId(0),
            DevConfigBudget {
                instructions: 64,
                ..DevConfigBudget::default()
            },
        )
        .unwrap_err(),
        DevConfigRefusal::BudgetExhausted(BudgetKind::Instructions)
    );

    let deep_recursion = parse(
        r#"core v1
sig g0 = () -> (u64)
sig g1 = (u64) -> (u64)
inst n0 = app@1/main/dev_config [] []
inst n1 = app@1/main/recur [] []
fn f0 = n0 g0 {
b0:
  v0: u64 = const 10
  v1: u64 = call f1 g1 (v0)
  return v1
}
fn f1 = n1 g1 {
b0(v0: u64):
  v1: u64 = const 0
  v2: bool = eq v0, v1
  branch v2, b1, b2
b1:
  return v1
b2:
  v3: u64 = const 1
  v4: u64 = sub v0, v3
  v5: u64 = call f1 g1 (v4)
  return v5
}
"#,
    );
    assert_eq!(
        evaluate_dev_config(
            &deep_recursion,
            FuncId(0),
            DevConfigBudget {
                activations: 4,
                ..DevConfigBudget::default()
            },
        )
        .unwrap_err(),
        DevConfigRefusal::BudgetExhausted(BudgetKind::Activations)
    );
}

#[test]
fn runtime_parameters_and_non_closed_return_types_are_refused() {
    let with_param = parse(
        r#"core v1
sig g0 = (u64) -> (u64)
inst n0 = app@1/main/dev_config [] []
fn f0 = n0 g0 {
b0(v0: u64):
  return v0
}
"#,
    );
    assert_eq!(
        evaluate_dev_config(&with_param, FuncId(0), DevConfigBudget::default()).unwrap_err(),
        DevConfigRefusal::ParametersUnsupported(1)
    );

    let resource_return = parse(
        r#"core v1
type t0 = resource "Cap" send { id: u64 }
sig g0 = () -> () dest t0
inst n0 = app@1/main/dev_config [] []
fn f0 = n0 g0 {
b0(v0: ptr(place t0)):
  return
}
"#,
    );
    assert!(matches!(
        evaluate_dev_config(&resource_return, FuncId(0), DevConfigBudget::default()).unwrap_err(),
        DevConfigRefusal::NonClosedReturnType(_)
    ));
}

#[test]
fn startup_freezes_nested_wire_schemas_without_reading_revisions() {
    use crate::{CheckRequest, Driver, Meter};
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    std::fs::create_dir(&app).unwrap();
    std::fs::write(
        app.join("main.hirsel"),
        r#"
type Token: codec via u8(to: raw, from: token) { n: u8 }
fn raw(t: Token) -> View[u8] in t { view t.n }
fn token(take n: u8) -> Result[Token, ()] { Ok(Token(n: n)) }
type Row: codec { id: Token }
pub fn startup() -> FrozenBytes {
    let c: std.codec.Codec[Row] = std.codec.of()
    let k: std.codec.Key[(u8, bool)] = std.codec.key_of()
    let mut out: Bytes = list.new()
    result.unwrap(std.codec.schema(c, mut out))
    result.unwrap(std.codec.key_schema(k, mut out))
    bytebuf.freeze(take out)
}
"#,
    )
    .unwrap();
    let library = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core");
    let mut request = CheckRequest::program(&app, &library, &dir.path().join("store")).unwrap();
    request.entry = None;
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    let id = hirsel_core_ir::Identity::plain(
        hirsel_core_ids::DefPath::from_full("local/app@1/main/startup").unwrap(),
    );
    let (module, entry) = product
        .units_for(
            [id.clone()],
            crate::instances::InstanceLimit::fixed(crate::instances::DEFAULT_INSTANCE_LIMIT),
            crate::host::HOST_TARGET,
        )
        .unwrap()
        .joined(&id)
        .unwrap();
    let expected = b"\x03\x02\0\0\0\
        \x12\0\0\0local/app.main.Row\0\0\0\0\0\x01\0\0\0\
        \0\x02\0\0\0id\x13\x01\0\0\0\
        \x14\0\0\0local/app.main.Token\0\0\0\0\x02\x03\
        \x13\0\0\0\0\x04\0\0\0\0\x12\x02\0\0\0\x03\x01";
    let startup = evaluate_startup_frozen_bytes(&module, entry, Default::default()).unwrap();
    assert_eq!(startup.bytes, expected);
}

#[test]
fn startup_frozen_bytes_verifies_digest_and_rejects_non_frozen_return() {
    let hex_plan = "706c616e3a66697865643a687562";
    let frozen_mod = parse(&format!(
        r#"core v1
type t0 = own "FrozenBytes" send held frozen_bytes {{ bytes: frozen_bytes }}
static d0 align 1 hex {hex_plan}
sig g0 = () -> () dest t0
inst n0 = app@1/main/startup [] []
fn f0 = n0 g0 {{
  addr a0 = v0 : t0
b0(v0: ptr(place t0)):
  step
  v1: ptr(static d0) = static d0
  v2: u64 = const 28
  v3: u64 = const 0
  address a0
  carrier a0 block v1, v2, v3
  return
}}
"#
    ));
    let checked =
        evaluate_startup_frozen_bytes(&frozen_mod, FuncId(0), DevConfigBudget::default()).unwrap();
    assert_eq!(checked.bytes, b"plan:fixed:hub");
    let ty_hash = frozen_mod.closure(TypeId(0)).hash;
    verify_config_digest(ty_hash, checked.digest, &checked.bytes).unwrap();
    assert!(verify_config_digest(ty_hash, checked.digest, b"plan:fixed:tampered").is_err());

    let scalar_mod = parse(
        r#"core v1
sig g0 = () -> (u64)
inst n0 = app@1/main/startup [] []
fn f0 = n0 g0 {
b0:
  v0: u64 = const 1
  return v0
}
"#,
    );
    assert!(matches!(
        evaluate_startup_frozen_bytes(&scalar_mod, FuncId(0), DevConfigBudget::default())
            .unwrap_err(),
        DevConfigRefusal::NonClosedReturnType(_)
    ));
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_str(out: &mut Vec<u8>, s: &str) {
    push_u32(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

fn encode_empty_closed(out: &mut Vec<u8>, n_place: u64, with_http: bool) {
    push_u64(out, n_place);
    push_u64(out, 16);
    push_u32(out, 0); // publisher_bytes = None
    push_u32(out, 0); // needs = []
    push_u32(out, 0); // wire = None
    if with_http {
        push_u32(out, 1); // http = Some
        push_str(out, "HTTP");
        push_u32(out, 0); // identities
        push_u32(out, 0); // routes
        push_u32(out, 0); // entries
        push_u32(out, 0); // limits
        push_u32(out, 0); // slots
    } else {
        push_u32(out, 0); // http = None
    }
    for _ in 0..7 {
        push_u32(out, 0); // triggers, attempt, bind, claim, members, hub, call = None
    }
}

#[test]
fn startup_plan_decodes_resolves_arms_and_refuses_no_service_and_trailing_bytes() {
    // NoService refuses resolution and never acts as an empty serving plan.
    let mut no_service = Vec::new();
    push_u32(&mut no_service, 0);
    let decoded = StartupPlan::decode(&no_service).unwrap();
    assert_eq!(decoded, StartupPlan::NoService);
    assert_eq!(decoded.resolve(&[]), Err(DevConfigRefusal::NoService));

    // Trailing bytes are rejected.
    no_service.push(0);
    assert!(matches!(
        StartupPlan::decode(&no_service),
        Err(DevConfigRefusal::MalformedPlan(_))
    ));

    // FirstValue("--routes", "wire", http_absent, http_present) selects deterministically.
    let mut first_val = Vec::new();
    push_u32(&mut first_val, 2);
    push_str(&mut first_val, "--routes");
    push_str(&mut first_val, "wire");
    encode_empty_closed(&mut first_val, 4096, false);
    encode_empty_closed(&mut first_val, 8192, true);
    let plan = StartupPlan::decode(&first_val).unwrap();
    let wire_arm = plan.resolve(&["--routes".into(), "wire".into()]).unwrap();
    assert_eq!(wire_arm.n_place, 4096);
    assert!(wire_arm.all_non_hub_siblings_absent());
    let eq_wire_arm = plan.resolve(&["--routes=wire".into()]).unwrap();
    assert_eq!(eq_wire_arm.n_place, 8192);
    assert_eq!(
        plan.select(&[
            "--routes".into(),
            "other".into(),
            "--routes".into(),
            "wire".into()
        ])
        .unwrap(),
        (1, eq_wire_arm)
    );
    assert_eq!(
        plan.select(&["--routes".into(), "wire".into()]).unwrap(),
        (0, wire_arm)
    );
    let default_arm = plan.resolve(&[]).unwrap();
    assert_eq!(default_arm.n_place, 8192);
    assert!(default_arm.http.is_some());
    assert!(!default_arm.all_non_hub_siblings_absent());

    // Unknown group mode is refused at decode.
    let mut bad_mode = Vec::new();
    push_u32(&mut bad_mode, 1); // Fixed
    push_u64(&mut bad_mode, 4096);
    push_u64(&mut bad_mode, 16);
    push_u32(&mut bad_mode, 0);
    push_u32(&mut bad_mode, 0);
    push_u32(&mut bad_mode, 1); // wire = Some
    push_str(&mut bad_mode, "BogusMode");
    for _ in 0..5 {
        push_u32(&mut bad_mode, 0);
    }
    for _ in 0..8 {
        push_u32(&mut bad_mode, 0);
    }
    assert!(matches!(
        StartupPlan::decode(&bad_mode),
        Err(DevConfigRefusal::MalformedPlan(_))
    ));
}

#[test]
fn granted_trigger_requires_a_distinct_attempt_provider_and_exact_slots() {
    let mut bytes = Vec::new();
    push_u32(&mut bytes, 1);
    encode_empty_closed(&mut bytes, 4096, false);
    let StartupPlan::Fixed(mut closed) = StartupPlan::decode(&bytes).unwrap() else {
        unreachable!()
    };
    closed.triggers = Some(GroupFact {
        mode: "Triggers".into(),
        identities: vec![],
        routes: vec![],
        limits: vec![],
        slots: vec![],
        entries: vec![EntryFact {
            path: b"alarm".to_vec(),
            schema: vec![1],
            granted: true,
            host: None,
        }],
    });
    assert_eq!(
        closed.validate(),
        Err(DevConfigRefusal::MalformedPlan(
            "inconsistent attempt provider".into()
        ))
    );
    closed.needs.push(ProviderNeed {
        slot: 3,
        kind: "Clock".into(),
        purpose: "alarm".into(),
        operations: vec!["read".into()],
    });
    closed.attempt = Some(MintFact {
        identity: vec![1],
        mint_bytes: 4096,
        mint_steps: 128,
        slots: vec![3],
    });
    closed.validate().unwrap();
    assert!(!closed.all_non_hub_siblings_absent());
    for slots in [vec![], vec![2], vec![3, 3]] {
        closed.attempt.as_mut().unwrap().slots = slots;
        assert!(closed.validate().is_err());
    }
    closed.attempt.as_mut().unwrap().slots = vec![3];
    closed.needs[0].operations.push("read".into());
    assert!(closed.validate().is_err());
}

#[test]
fn descriptor_indirect_allows_pure_codec_and_refuses_effectful_target() {
    let pure_desc = parse(
        r#"core v1
static d0 align 1 hex 61707040312f6d61696e2f656e63
sig g0 = () -> (u64)
sig g1 = (u64) -> (u64)
inst n0 = app@1/main/dev_config [] []
inst n1 = app@1/main/pure_encoder [] []
fn f0 = n0 g0 {
  addr a0 = v0 : ptr(fn g1)
b0:
  step
  v0: ptr(descriptor g1) = descriptor f1, d0
  address a0
  v1: ptr(fn g1) = descriptor_code a0
  v2: u64 = const 40
  v3: u64 = call v1 g1 (v2)
  return v3
}
fn f1 = n1 g1 {
b0(v0: u64):
  step
  v1: u64 = const 2
  v2: u64 = add v0, v1
  return v2
}
"#,
    );
    let checked = evaluate_dev_config(&pure_desc, FuncId(0), DevConfigBudget::default()).unwrap();
    assert_eq!(checked.bytes, 42u64.to_le_bytes());
    let effectful_desc = parse(
        r#"core v1
static d0 align 1 hex 61707040312f6d61696e2f626164
sig g0 = () -> (u64)
sig g1 = (u64) -> (u64)
sig g2 = () -> (u64)
inst n0 = app@1/main/dev_config [] []
inst n1 = app@1/main/bad_encoder [] []
fn f0 = n0 g0 {
  addr a0 = v0 : ptr(fn g1)
b0:
  v0: ptr(descriptor g1) = descriptor f1, d0
  v1: bool = const false
  branch v1, b1, b2
b1:
  address a0
  v2: ptr(fn g1) = descriptor_code a0
  v3: u64 = const 40
  v4: u64 = call v2 g1 (v3)
  return v4
b2:
  v5: u64 = const 7
  return v5
}
fn f1 = n1 g1 {
b0(v0: u64):
  v1: u64 = call rt.closed_11 g2 ()
  return v1
}
"#,
    );
    let err =
        evaluate_dev_config(&effectful_desc, FuncId(0), DevConfigBudget::default()).unwrap_err();
    assert!(
        matches!(
            err,
            DevConfigRefusal::ClosedOperation {
                name: "unique.new",
                ..
            }
        ),
        "expected unique.new refusal, got {err:?}"
    );
}

#[test]
fn runner_configuration_freezes_the_actual_codec_output() {
    use crate::instances::{DEFAULT_INSTANCE_LIMIT, InstanceLimit, InstanceSet, Units};
    use crate::{CheckRequest, Driver, Meter};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let mut request = CheckRequest::program(
        &root.join("core/programs/runner"),
        &root.join("core"),
        dir.path(),
    )
    .unwrap();
    request.entry = None;
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    let id = hirsel_core_ir::Identity::plain(
        hirsel_core_ids::DefPath::from_full("runner@1/runner/no_service").unwrap(),
    );
    let mut set = InstanceSet::compact();
    let reached = product
        .instances_into(
            [id.clone()],
            InstanceLimit::fixed(DEFAULT_INSTANCE_LIMIT),
            &mut set,
        )
        .unwrap();
    let (module, entry) = Units::new(reached, set).joined(&id).unwrap();
    let checked = evaluate_startup_frozen_bytes(&module, entry, Default::default()).unwrap();
    assert_eq!(checked.bytes, 0u32.to_le_bytes());
    assert_eq!(
        StartupPlan::decode(&checked.bytes).unwrap(),
        StartupPlan::NoService
    );
}
