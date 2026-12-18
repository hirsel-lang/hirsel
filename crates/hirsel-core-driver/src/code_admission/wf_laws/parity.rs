use super::*;

// Fix expected refusals independently. Both verifiers see the same
// canonical body, including its writer-assigned local numbers.
fn oracle(source: &str, expected: &str) -> Vec<u8> {
    use hirsel_core_ir::{decode::DecodeBudget, text, wf};
    let module = text::parse(source).unwrap_or_else(|e| panic!("{}: {}", e.line, e.message));
    let positions = hirsel_core_ir::source::SourceMap::default();
    let (body, _) = normal::encode_with_annex(&module, FuncId(0), &positions.positions());
    let budget = DecodeBudget::fixture();
    let decoded = normal::decode(&body.bytes, &budget.debit()).unwrap();
    let result = wf::metering_with_budget(&decoded.module, &budget.debit());
    if expected.is_empty() {
        result.unwrap();
    } else {
        assert_eq!(result.unwrap_err().to_string(), expected, "{source}");
    }
    body.bytes
}

pub(super) fn parity_laws(cases: &[(&str, &str)]) {
    for &(source, expected) in cases {
        oracle(source, expected);
    }
    body_laws(cases, false);
}

pub(super) fn differential(law: &str, count: usize, refusals: usize) {
    use super::super::code_store::publication::law_module;
    use hirsel_core_eval::{Outcome, run_stdio};
    let (module, entry) = law_module("", &["tests/body", "tests/differential", law]);
    let run = |generate: bool, input: &[u8]| {
        let report = run_stdio(
            &module,
            entry,
            &[generate.into(), 0, 0],
            32 << 20,
            input,
            None,
        );
        assert!(
            matches!(&report.outcome, Outcome::Returned(v) if v.as_slice() == [0]),
            "{law}: {:?}",
            report.outcome
        );
        String::from_utf8(report.stdout).unwrap()
    };
    let cases = run(true, &[]);
    let mut fields = cases.split_terminator('\0');
    let mut bodies = Vec::new();
    let mut rejected = 0;
    for _ in 0..count {
        let source = fields.next().unwrap();
        let reason = fields.next().unwrap();
        let raw = oracle(source, reason);
        rejected += usize::from(!reason.is_empty());
        bodies.extend(ObjectKind::Body.hash(&raw).0);
        bodies.extend((raw.len() as u64).to_le_bytes());
        bodies.extend(raw);
    }
    assert_eq!(fields.next(), None);
    assert_eq!(rejected, refusals);
    assert!(run(false, &bodies).is_empty());
}

fn runtime_descriptors() {
    let source = r#"core v1
sig g0 = (u64, u32) -> ()
sig g1 = (u64) -> (u64)
sig g2 = (u32, u64) -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
b0(v0: u64, v1: u32):
  v2: u64 = call rt.args_len g1 (v0)
  call rt.telemetry_add g2 (v1, v2)
  return
}
"#;
    let token = r#"core v1
pointee p0 = token task
sig g0 = (borrow view p0) -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
b0(v0: ptr p0):
  call rt.cancel g0 (v0)
  return
}
"#;
    let bad = source
        .replace("g1 = (u64)", "g1 = (u32)")
        .replace("g1 (v0)", "g1 (v1)");
    let mut cases = vec![
        (source.to_owned(), String::new()),
        (token.to_owned(), String::new()),
        (
            token.replace("token task", "token receiver"),
            "f0: b0: Cancel through another signature".to_owned(),
        ),
        (
            token.replace("borrow view", "borrow mut"),
            "f0: b0: Cancel through another signature".to_owned(),
        ),
        (bad, "f0: b0: ArgsLen through another signature".to_owned()),
        (
            source.replace("g2 (v1, v2)", "g0 (v2, v1)"),
            "f0: b0: TelemetryAdd through another signature".to_owned(),
        ),
    ];
    for (name, op) in [
        ("cancel", "Cancel"),
        ("channel_depth", "ChannelDepth"),
        ("cores_available", "CoresAvailable"),
        ("current_grant", "ByteGrant { current: true }"),
        ("root_grant", "ByteGrant { current: false }"),
    ] {
        cases.push((
            source.replace("args_len", name),
            format!("f0: b0: {op} through another signature"),
        ));
    }
    let inputs: Vec<_> = cases
        .iter()
        .map(|(source, why)| (source.as_str(), why.as_str()))
        .collect();
    parity_laws(&inputs);
}

fn vectors() {
    let source = r#"core v1
sig g0 = (v4xf32, v4xu32, v8xi16, u64) -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
b0(v0: v4xf32, v1: v4xu32, v2: v8xi16, v3: u64):
  v4: v4xf32 = simd_select v1, v0, v0
  v5: v4xu32 = simd is_finite v4
  v6: f32 = simd_extract v4, 3
  v7: v4xi32 = simd madd_i16 v2, v2
  v8: v4xf64 = simd widen v4
  v9: v4xf32 = simd_shuffle v4, v0, [0, 3, 5, 6]
  return
}
"#;
    let operands = "f0: b0: vector operand types";
    parity_laws(&[
        (source, ""),
        (
            &source.replace("select v1", "select v0"),
            "f0: b0: v0 is not Vector(U32x4)",
        ),
        (&source.replace("v5: v4xu32", "v5: v4xf32"), operands),
        (
            &source.replace("v4, 3", "v4, 4"),
            "f0: b0: invalid vector index",
        ),
        (
            &source.replace("v6: f32", "v6: u32"),
            "f0: b0: v6 is not Scalar(F32)",
        ),
        (&source.replace("v7: v4xi32", "v7: v8xi16"), operands),
        (
            &source.replace("madd_i16 v2, v2", "madd_i16 v2, v1"),
            operands,
        ),
        (&source.replace("widen v4", "widen v1"), operands),
        (
            &source.replace("shuffle v4, v0", "shuffle v4, v1"),
            "f0: b0: v1 is not Vector(F32x4)",
        ),
        (&source.replace("widen v4", "from v3"), operands),
    ]);
}

pub(super) fn operations() {
    vectors();
    runtime_descriptors();
    let scalar = r#"core v1
sig g0 = () -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
b0:
  v0: u64 = const 8
  v1: u64 = bitnot v0
  return
}
"#;
    let descriptor = r#"core v1
static d0 = align 1 hex 6964
sig g0 = () -> ()
pointee p0 = descriptor g0
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
b0:
  v0: ptr p0 = descriptor f0, d0
  return
}
"#;
    let work = scalar
        .replace("inst n0", "sig g1 = (u64, u64, u64) -> ()\ninst n0")
        .replace("  return", "  call rt.work_steps g1 (v0, v1, v0)\n  return");
    let wrong = work
        .replace("(u64, u64, u64)", "(u64, u64)")
        .replace("(v0, v1, v0)", "(v0, v1)");
    parity_laws(&[
        (scalar, ""),
        (
            &scalar.replace("bitnot", "neg"),
            "f0: b0: Neg on Scalar(U64)",
        ),
        (
            &scalar.replace("bitnot v0", "min_number v0, v0"),
            "f0: b0: MinNumber on Scalar(U64)",
        ),
        (
            &scalar.replace("bitnot v0", "mul_add v0, v0, v0"),
            "f0: b0: mul_add types",
        ),
        (
            &scalar.replace("u64 = bitnot", "u8 = widen"),
            "f0: b0: Widen from Scalar(U64) to Scalar(U8)",
        ),
        (descriptor, ""),
        (
            &descriptor.replace("p0 = descriptor g0", "p0 = fn g0"),
            "f0: b0: bad descriptor reference",
        ),
        (&work, ""),
        (&wrong, "f0: b0: WorkSteps through another signature"),
    ]);
}

pub(super) fn scratch_boundaries(source: &str) {
    use hirsel_core_ir::decode::{DecodeBudget, DecodeLimit, DecodeLimits};
    use hirsel_core_ir::{text, wf};
    let module = text::parse(source).unwrap();
    let positions = hirsel_core_ir::source::SourceMap::default();
    let (body, _) = normal::encode_with_annex(&module, FuncId(0), &positions.positions());
    let decode = DecodeBudget::fixture();
    let decoded = normal::decode(&body.bytes, &decode.debit()).unwrap();
    // Name table, layout base, recipe, offsets and drop rows, layout
    // facts, pointees, runtime-only marks, signatures, colors and stack.
    let recipe = size_of::<hirsel_core_layout::Recipe>();
    let short = |module: &hirsel_core_ir::Module, total: usize| {
        let budget = DecodeBudget::new(DecodeLimits {
            bytes: total - 1,
            members: 4096,
            slots: 4096,
            depth: 32,
            deadline: None,
        });
        let result = wf::metering_with_budget(module, &budget.debit());
        let Err(wf::Error::Limit(DecodeLimit::Bytes { used, limit })) = result else {
            panic!("expected scratch limit at {total}, got {result:?}");
        };
        assert_eq!((used, limit), (total as u64, total as u64 - 1));
        assert_eq!(budget.used_bytes(), 0);
    };
    let mut total = 0;
    for charge in [32, 41, recipe, 56, 24, 32, 3, 96, 4, 16, 32] {
        total += charge;
        short(&decoded.module, total);
    }
    // Growing the signature stack releases its old allocation. The
    // next peaks are the address walk, disagreement, hops and path.
    total -= 16;
    total += size_of::<u32>() + size_of::<bool>();
    for charge in [
        120,
        size_of::<Option<String>>(),
        size_of::<usize>(),
        size_of::<usize>(),
    ] {
        total += charge;
        short(&decoded.module, total);
    }
    // Make graph storage dominate the structural peak. The extra rows
    // are extern declarations and have no blocks or work of their own.
    let mut graph = decoded.module;
    let external = graph.functions[1].clone();
    assert!(external.body.is_none());
    graph.functions.resize(1024, external);
    for total in [8192, 8240, 8256, 8264, 8288, 8289, 8297] {
        short(&graph, total);
    }
    let exact = DecodeBudget::new(DecodeLimits {
        bytes: 8297,
        members: 4096,
        slots: 4096,
        depth: 32,
        deadline: None,
    });
    wf::metering_with_budget(&graph, &exact.debit()).unwrap();
    assert_eq!(exact.used_bytes(), 0);
    assert_eq!(recipe, 328);
    assert_eq!(size_of::<hirsel_core_layout::FieldDrop>(), 40);
    body_laws(&[(source, "")], true);
}
