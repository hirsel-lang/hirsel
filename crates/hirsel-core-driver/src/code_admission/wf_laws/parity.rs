use super::*;

// Fix expected refusals independently. Both verifiers see the same
// canonical body, including its writer-assigned local numbers.
pub(super) fn parity_laws(cases: &[(&str, &str)]) {
    use hirsel_core_ir::{decode::DecodeBudget, text, wf};
    for &(source, expected) in cases {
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
    }
    body_laws(cases, false);
}

fn stale_borrows() {
    let owner = r#"core v1
type t0 = own "app@1/main/Cell" { x: u64 }
pointee p0 = node box t0
pointee p1 = place u64
sig g0 = (own p0) -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 : u64
  addr a1 = v2 : u64
b0(v0: ptr p0):
  v1: u64 = const 8
  address a0
  v2: ptr p1 = pointer a0
  ORDER
  return
}
"#;
    let live = "address a1\n  v3: u64 = read a1\n  free v0 charge v1";
    let stale = "free v0 charge v1\n  address a1\n  v3: u64 = read a1";
    let edge = |order: &str| {
        owner.replace(
            "ORDER",
            &format!(
                "jump b1(v0)\nb1(v4: ptr p0):\n  {}",
                order.replace("v0", "v4")
            ),
        )
    };
    let holder = r#"core v1
type t0 = own "app@1/main/Cell" { x: u64 }
type t1 = own "app@1/main/Holder" { b: box t0 }
pointee p0 = node box t0
sig g0 = (&take t1) -> (u64)
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
  addr a0 = v0 : t1
  addr a1 = v0 field 0 : ptr p0
  addr a2 = v1 field 0 : u64
b0(v0: ptr(place t1)):
  address a0
  address a1
  v1: ptr p0 = read a1
  address a2
  ORDER
  return v2
}
"#;
    let carrier = r#"core v1
type t0 = own "app@1/main/List" { items: seq u64 }
sig g0 = (&mut t0, u64, u64) -> ()
pointee p0 = storage seq u64
pointee p1 = place u64
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 seq len : u64
  addr a1 = v0 field 0 deref index v1 : u64
  addr a2 = v0 : t0
  addr a3 = v5 : u64
b0(v0: ptr(place t0), v1: u64, v2: u64):
  address a0
  v3: u64 = read a0
  v4: bool = lt v1, v3
  branch v4, b1, b2
b1:
  address a1
  v5: ptr p1 = pointer a1
  address a2
  address a3
  ORDER
  return
b2:
  return
}
"#;
    let grow = "v6: ptr p0, v7: u64 = grow a2 align 8 charge v2 capacity v2 moved v3 refund v2";
    parity_laws(&[
        (&owner.replace("ORDER", live), ""),
        (
            &owner.replace("ORDER", stale),
            "f0: b0: v2: a borrow used where its place may have died",
        ),
        (&edge(live), ""),
        (
            &edge(stale),
            "f0: b1: v2: a borrow used where its place may have died",
        ),
        (
            &holder.replace("ORDER", "v2: u64 = read a2\n  drop a0 t1"),
            "",
        ),
        (
            &holder.replace("ORDER", "drop a0 t1\n  v2: u64 = read a2"),
            "f0: b0: v1: a borrow used where its place may have died",
        ),
        (
            &carrier.replace("ORDER", &format!("store a3, v2\n  {grow}")),
            "",
        ),
        (
            &carrier.replace("ORDER", &format!("{grow}\n  store a3, v2")),
            "f0: b1: v5: a borrow used where its place may have died",
        ),
    ]);
}

pub(super) fn owner_and_writer_modes() {
    stale_borrows();
    let owner = r#"core v1
type t0 = own "app@1/main/Leaf" { x: u64 }
pointee p0 = node box t0
sig g0 = (own p0) -> ()
sig g1 = (borrow view p0) -> ()
inst n0 = app@1/main/f [] []
inst n1 = app@1/main/g [] []
fn f0 = n0 g0 {
b0(v0: ptr p0):
  v1: u64 = const 8
  call f1 g1 (v0)
  free v0 charge v1
  return
}
fn f1 = n1 g1 extern
"#;
    let writer = r#"core v1
pointee p0 = writer indexed text
pointee p1 = token region
sig g0 = (own p0, borrow view p1, bool) -> () keep (input 0 from region 1)
sig g1 = (borrow mut p0, borrow view p1) -> () keep (input 0 from region 1)
inst n0 = app@1/main/forward [] []
inst n1 = app@1/main/use_writer [] []
fn f0 = n0 g0 {
b0(v0: ptr p0, v1: ptr p1, v2: bool):
  branch v2, b1(v0), b1(v0)
b1(v3: ptr p0):
  call f1 g1 (v3, v1)
  return
}
fn f1 = n1 g1 extern
"#;
    let edge = owner.replace("  return", "  jump b1(v0)\nb1(v2: ptr p0):\n  return");
    let join = owner
        .replace("own p0", "own p0, borrow view p0, bool")
        .replace("b0(v0: ptr p0):", "b0(v0: ptr p0, v2: ptr p0, v3: bool):")
        .replace(
            "  free v0 charge v1",
            "  branch v3, b1(v0), b1(v2)\nb1(v4: ptr p0):",
        );
    parity_laws(&[
        (owner, ""),
        (
            &owner.replace("  return", "  free v0 charge v1\n  return"),
            "f0: b0: v0: consumed where it may be consumed already",
        ),
        (
            &owner.replace("  return", "  call f1 g1 (v0)\n  return"),
            "f0: b0: v0: used where it may be consumed",
        ),
        (
            &owner.replace("own p0", "borrow mut p0"),
            "f0: b0: v0: owns nothing, but is given up as an owner",
        ),
        (
            &edge,
            "f0: b0: v0: an edge gives it up where it may be consumed",
        ),
        (
            &join,
            "f0: b1: v4: joins an owned pointer with one that owns nothing",
        ),
        (writer, ""),
        (
            &writer.replace("own p0", "borrow view p0"),
            "f0: b1: a read loan cannot give mutable writer authority",
        ),
        (
            &writer.replacen(" keep (input 0 from region 1)", "", 1),
            "g0: writer parameter 0 requires exactly one region witness",
        ),
        (
            &writer.replace("  return", "  v4: bool = eq v3, v3\n  return"),
            "f0: b1: writer handle outside a writer operation",
        ),
    ]);
}

pub(super) fn projected_writes() {
    let pair = r#"core v1
type t0 = own "app@1/main/Pair" { a: u64, b: u64 }
sig g0 = () -> (u64)
inst n0 = app@1/main/entry [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
  addr a1 = a0 field 0 : u64
  addr a2 = s0 field 1 : u64
b0:
  live s0
  address a0
  address a1
  address a2
  v0: u64 = const 7
  store a1, v0
  v1: u64 = read a2
  return v1
}
"#;
    let guarded = pair
        .replace("  addr a0", "  slot s1 = bool\n  addr a0")
        .replace("b0:", "  addr a3 = s1 : bool\nb0:")
        .replace(
            "  store a1, v0",
            r#"  live s1
  address a3
  v2: bool = const true
  v3: bool = const false
  branch v2, b1, b2
b1:
  store a2, v0
  store a3, v2
  jump b3
b2:
  store a1, v0
  store a3, v3
  jump b3
b3:
  v4: bool = read a3
  branch v4, b4, b5
b4:"#,
        )
        .replace("  return v1", "  return v1\nb5:\n  return v0");
    let drops = r#"core v1
type t0 = own "app@1/main/Empty" { }
type t1 = own "app@1/main/Pair" { a: t0, b: t0 }
sig g0 = () -> ()
inst n0 = app@1/main/entry [] []
fn f0 = n0 g0 {
  slot s0 = t1
  addr a0 = s0 : t1
  addr a1 = a0 field 0 : t0
  addr a2 = s0 field 1 : t0
b0:
  live s0
  address a0
  address a1
  address a2
  drop a1 t0
  drop a2 t0
  return
}
"#;
    parity_laws(&[
        (drops, ""),
        (
            &drops.replace("s0 field 1", "s0 field 0"),
            "f0: b0: a2: drops s0.0 where it may be dropped already",
        ),
        (
            pair,
            "f0: b0: s0.1 is read on a path that does not write it",
        ),
        (&pair.replace("s0 field 1", "s0 field 0"), ""),
        (
            &pair.replace("s0 field 1", "s0 field 2"),
            "f0: a2: t0 has no such field",
        ),
        (&guarded, ""),
        (
            &guarded.replace("store a3, v3", "store a3, v2"),
            "f0: b3: s0.1 is read on a path that does not write it",
        ),
    ]);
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

pub(super) fn frames() {
    let source = r#"core v1
sig g0 = () -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
  slot s0 = u64
  addr a0 = s0 : u64
b0:
  live s0
  address a0
  v0: u64 = const 8
  v1: bool, v2: u64 = frame_admit a0 charge v0
  branch v1, b1, b2
b1:
  frame_refund a0
  return
b2:
  return
}
"#;
    let replace = source.replace("b2", "b3").replace(
        "  frame_refund a0",
        "  v3: bool, v4: u64 = frame_admit a0 charge v0 replace\n  branch v3, b2, b2\nb2:\n  frame_refund a0",
    );
    parity_laws(&[
        (source, ""),
        (&replace, ""),
        (
            &source.replace("  frame_refund a0\n", ""),
            "f0: b1: exit loses a live frame obligation",
        ),
        (
            &source.replace("frame_refund a0", "frame_refund a0\n  frame_refund a0"),
            "f0: b1: refund requires a live frame obligation",
        ),
        (
            &source.replace("frame_refund a0", "step\n  frame_refund a0"),
            "f0: b1: implicit failure loses a live frame obligation",
        ),
        (
            &source.replace("charge v0", "charge v0 replace"),
            "f0: b0: frame admission requires a live obligation",
        ),
        (
            &replace.replace(" replace", ""),
            "f0: b1: frame admission requires a vacant obligation",
        ),
        (
            &source.replace("branch v1", "v3: u64 = const 1\n  branch v1"),
            "f0: b0: frame admission or activity test must immediately branch on its result",
        ),
    ]);
}

fn frame_storage() {
    let lent = r#"core v1
type t0 = own "app@1/main/Frame" { words: array 19 u64 }
pointee p0 = storage seq u64
sig g0 = () -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
b0:
  live s0
  address a0
  v0: u64 = const 16
  v1: u64 = const 128
  v2: ptr p0, v3: u64 = alloc for seq u64 capacity v0 align 8 charge v1 lent_frame a0
  dead s0
  return
}
"#;
    let carrier = r#"core v1
type t0 = own "app@1/main/Frame" { words: array 16 u64 }
type t1 = scoped "app@1/main/Buf" { items: seq u64 }
sig g0 = () -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
  slot s0 = t0
  slot s1 = t1
  addr a0 = s0 : t0
  addr a1 = s1 : t1
b0:
  live s0
  live s1
  address a0
  v0: u64 = const 128
  v1: bool, v2: u64 = frame_admit a0 charge v0
  branch v1, b1, b2
b1:
  v3: u64 = const 16
  v4: u64 = const 16
  address a1
  carrier a1 frame a0, v3, v4
  frame_refund a0
  dead s1
  dead s0
  return
b2:
  dead s1
  dead s0
  return
}
"#;
    let guarded = r#"core v1
type t0 = own "app@1/main/Frame" { words: array 19 u64 }
pointee p0 = storage seq u64
sig g0 = (u64) -> ()
inst n0 = app@1/main/lend [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
b0(v0: u64):
  live s0
  address a0
  v1: u64 = const 16
  v2: bool = le v0, v1
  branch v2, b1, b2
b1:
  v3: u64 = const 128
  v4: ptr p0, v5: u64 = alloc for seq u64 capacity v0 align 8 charge v3 lent_frame a0
  dead s0
  return
b2:
  dead s0
  return
}
"#;
    let limit = "f0: b1: lent frame capacity v0 exceeds frame capacity 16";
    let compound = |cmp, op, arms| {
        guarded
            .replace("v5", "v7")
            .replace("v4", "v6")
            .replace("v3", "v5")
            .replace("le v0", &format!("{cmp} v0"))
            .replace(
                "branch v2, b1, b2",
                &format!("v3: bool = ne v0, v1\n  v4: bool = {op} v2, v3\n  branch v4, {arms}"),
            )
    };
    let negations = |depth: usize| {
        let mut chain = String::new();
        for v in 2..2 + depth {
            chain.push_str(&format!("v{}: bool = not v{v}\n  ", v + 1));
        }
        let arms = if depth % 2 == 0 { "b1, b2" } else { "b2, b1" };
        guarded
            .replace("v5", &format!("v{}", 5 + depth))
            .replace("v4", &format!("v{}", 4 + depth))
            .replace("v3", &format!("v{}", 3 + depth))
            .replace(
                "branch v2, b1, b2",
                &format!("{chain}branch v{}, {arms}", 2 + depth),
            )
    };
    let arithmetic = |op: &str, cap| {
        guarded
            .replace("const 16", &format!("const {cap}"))
            .replace(
                "v2: bool = le v0, v1\n  branch v2, b1, b2\nb1:",
                &format!("v2: u64 = {op}"),
            )
            .replace("capacity v0", "capacity v2")
            .replace("b2:\n  dead s0\n  return\n", "")
    };
    let computed = "f0: b0: lent frame capacity v2 exceeds frame capacity 16";
    parity_laws(&[
        (&compound("le", "bitand", "b1, b2"), ""),
        (&compound("le", "bitor", "b1, b2"), limit),
        (&compound("gt", "bitor", "b2, b1"), ""),
        (
            &compound("gt", "bitand", "b2, b1"),
            "f0: b2: lent frame capacity v0 exceeds frame capacity 16",
        ),
        (&negations(1), ""),
        (&negations(7), ""),
        (&negations(8), limit),
        (&arithmetic("min v0, v1", 16), ""),
        (&arithmetic("min v1, v0", 17), computed),
        (&arithmetic("max v1, v0", 16), computed),
        (&arithmetic("bitand v1, v0", 16), ""),
        (&arithmetic("bitor v1, v0", 16), computed),
        (&arithmetic("rem v0, v1", 17), ""),
        (&arithmetic("rem v0, v1", 18), computed),
        (&arithmetic("sub v1, v0", 16), ""),
        (&arithmetic("wrapping_sub v1, v0", 16), computed),
        (&arithmetic("shr v1, v0", 16), ""),
        (&arithmetic("shl v1, v0", 16), computed),
    ]);
    let strict = guarded
        .replace("le v0", "lt v0")
        .replace("const 16", "const 17");
    let inverted = guarded
        .replace("le v0", "gt v0")
        .replace("v2, b1, b2", "v2, b2, b1");
    let dynamic = r#"core v1
type t0 = own "app@1/main/Frame" { words: array 16 u64 }
type t1 = scoped "app@1/main/Buf" { items: seq u64 }
sig g0 = (u64, u64) -> ()
inst n0 = app@1/main/bounded [] []
fn f0 = n0 g0 {
  slot s0 = t0
  slot s1 = t1
  addr a0 = s0 : t0
  addr a1 = s1 : t1
b0(v0: u64, v1: u64):
  v2: u64 = const 16
  v3: bool = le v1, v2
  branch v3, b1, b5
b1:
  v4: bool = le v0, v1
  branch v4, b2, b5
b2:
  live s0
  live s1
  address a0
  v5: u64 = const 128
  v6: bool, v7: u64 = frame_admit a0 charge v5
  branch v6, b3, b4
b3:
  address a1
  carrier a1 frame a0, v0, v1
  frame_refund a0
  dead s1
  dead s0
  return
b4:
  dead s1
  dead s0
  return
b5:
  return
}
"#;
    parity_laws(&[
        (guarded, ""),
        (&strict, ""),
        (&inverted, ""),
        (&guarded.replace("le v0, v1", "ge v1, v0"), ""),
        (&guarded.replace("const 16", "const 17"), limit),
        (&strict.replace("const 17", "const 18"), limit),
        (&guarded.replace("le v0", "gt v0"), limit),
        (
            &guarded
                .replace("branch v2, b1, b2", "branch v2, b1, b1")
                .replace("b2:\n  dead s0\n  return\n", ""),
            limit,
        ),
        (dynamic, ""),
        (
            &dynamic.replace("le v0, v1", "le v1, v0"),
            "f0: b3: a1: carrier frame len v0 not proven <= capacity v1",
        ),
        (
            &dynamic.replace("const 16", "const 17"),
            "f0: b3: a1: carrier frame capacity v1 exceeds frame capacity 16",
        ),
    ]);
    parity_laws(&[
        (lent, ""),
        (
            &lent.replace("array 19", "array 18"),
            "f0: a0: frame storage slot size 144 is smaller than 152 bytes",
        ),
        (
            &lent.replace("array 19 u64", "seq u64"),
            "f0: a0: frame storage slot must have a plain type",
        ),
        (
            &lent.replace("seq u64", "seq seq u64"),
            "f0: lent frame storage requires a plain element type",
        ),
        (
            &lent.replace("const 16", "const 17"),
            "f0: b0: lent frame capacity v0 exceeds frame capacity 16",
        ),
        (
            &lent
                .replace("seq u64", "seq u32")
                .replace("const 16", "const 32"),
            "",
        ),
        (carrier, ""),
        (
            &carrier.replace("array 16", "array 15"),
            "f0: a0: frame storage slot size 120 is smaller than 128 bytes",
        ),
        (
            &carrier.replace("items: seq u64", "items: seq seq u64"),
            "f0: a1: carrier frame requires a plain element type",
        ),
        (
            &carrier.replace("v3: u64 = const 16", "v3: u64 = const 17"),
            "f0: b1: a1: carrier frame len v3 not proven <= capacity v4",
        ),
        (
            &carrier.replace("v4: u64 = const 16", "v4: u64 = const 17"),
            "f0: b1: a1: carrier frame capacity v4 exceeds frame capacity 16",
        ),
    ]);
}

pub(super) fn allocations() {
    frame_storage();
    let source = r#"core v1
type t0 = own "app@1/main/Leaf" { a: u8, b: u64, c: u8 }
pointee p0 = node box t0
sig g0 = () -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
b0:
  v0: u64 = const 16
  v1: ptr p0, v2: u64 = alloc for box t0 v0 align 8 charge v0
  free v1 charge v0
  return
}
"#;
    let variant = |cases: &str| source.replace("{ a: u8, b: u64, c: u8 }", cases);
    let direct = variant("| None { } | Some { x: u64 }");
    let unit = variant("| No { } | Yes { }").replace("const 16", "const 1");
    let boolean = variant("| None { } | Some { x: bool }").replace("const 16", "const 1");
    let sequence = variant("| None { } | Some { x: seq u8 }").replace("const 16", "const 24");
    let shared = variant("| Pair { x: u64, v: bool } | Single { x: u64 }");
    let inner = variant("| None { } | Some { x: t1 }").replace(
        "pointee p0",
        "type t1 = own \"app@1/main/Inner\" { x: u64, v: bool }\npointee p0",
    );
    let too_small = "f0: alloc Own { edge: Box(TypeRef(0)) }: size 15 align 8 does not cover its 16 bytes aligned to 8";
    let too_small_bit = "f0: alloc Own { edge: Box(TypeRef(0)) }: size 0 align 8 does not cover its 1 bytes aligned to 1";
    parity_laws(&[
        (&direct, ""),
        (&direct.replace("const 16", "const 15"), too_small),
        (&unit, ""),
        (&unit.replace("const 1", "const 0"), too_small_bit),
        (&boolean, ""),
        (&boolean.replace("const 1", "const 0"), too_small_bit),
        (&sequence, ""),
        (
            &sequence.replace("const 24", "const 23"),
            "f0: alloc Own { edge: Box(TypeRef(0)) }: size 23 align 8 does not cover its 24 bytes aligned to 8",
        ),
        (&shared, ""),
        (&shared.replace("const 16", "const 15"), too_small),
        (&inner, ""),
        (&inner.replace("const 16", "const 15"), too_small),
    ]);
    let size = source.replace("const 16", "held_size t0");
    let constant = source
        .replace("const 16", "const 8")
        .replace(
            "  v1: ptr p0, v2: u64 = alloc for box t0 v0",
            "  v1: u64 = wrapping_add v0, v0\n  v2: ptr p0, v3: u64 = alloc for box t0 v1",
        )
        .replace("free v1", "free v2");
    parity_laws(&[
        (source, ""),
        (&size, ""),
        (&constant, ""),
        (
            &source.replace("align 8", "align 3"),
            "f0: b0: alignment is not a power of two",
        ),
        (
            &source.replace("align 8", "align 4"),
            "f0: alloc Own { edge: Box(TypeRef(0)) }: size 16 align 4 does not cover its 16 bytes aligned to 8",
        ),
        (
            &source.replace("const 16", "const 15"),
            "f0: alloc Own { edge: Box(TypeRef(0)) }: size 15 align 8 does not cover its 16 bytes aligned to 8",
        ),
        (
            &constant.replace("const 8", "const 7"),
            "f0: alloc Own { edge: Box(TypeRef(0)) }: size 14 align 8 does not cover its 16 bytes aligned to 8",
        ),
        (
            &source.replace("box t0 v0", "box t0 capacity v0"),
            "f0: alloc Own { edge: Box(TypeRef(0)) }: only a carrier's storage states a capacity",
        ),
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

pub(super) fn repeat_layout() {
    // The pair is 16 bytes in storage and nine bytes of metered work.
    let source = r#"core v1
type t0 = own "app@1/main/Pair" { a: u8, b: u64 }
type t1 = own "app@1/main/Array" { items: array 513 t0 }
sig g0 = (borrow mut(place t1), borrow mut(place t0)) -> ()
sig g1 = (u64, u64, u64) -> ()
inst n0 = app@1/main/fill [] []
fn f0 = n0 g0 {
  addr a0 = v0 : t1
  addr a1 = a0 field 0 element v7 : t0
  addr a2 = v1 : t0
b0(v0: ptr(place t1), v1: ptr(place t0)):
  address a0
  v2: u64 = const 4617
  v3: u64 = const 12
  v4: u64 = const 0
  call rt.work_steps g1 (v2, v3, v4)
  v5: u64 = const 513
  v6: u64 = const 1
  jump b1(v4)
b1(v7: u64):
  v8: bool = lt v7, v5
  branch v8, b2, b3
b2:
  address a1
  address a2
  v9: u64 = held_size t0
  copy a1, a2, whole
  v10: u64 = wrapping_add v7, v6
  jump b1(v10)
b3:
  return
}
"#;
    let refused = "b1: element repeat lacks matching MEM-30 precharge";
    let wider = source.replace("a: u8", "a: u64");
    // Physical size is one byte. Logical work includes an eight-byte
    // case tag and the largest active payload, even with a spare bit pattern.
    let optional = source.replace("{ a: u8, b: u64 }", "| None { } | Some { v: bool }");
    parity_laws(&[(&optional, ""), (&optional.replace("4617", "513"), refused)]);
    parity_laws(&[
        (source, ""),
        (&source.replace("4617", "4616"), refused),
        (&source.replace("4617", "8208"), refused),
        (&wider, refused),
        (&wider.replace("4617", "8208"), ""),
    ]);
}

pub(super) fn nested_drops() {
    let source = r#"core v1
type t0 = own "app@1/main/Holder" { inner: map u64 held }
sig g0 = (&take t0) -> ()
sig g1 = (u64) -> (bool, u64)
sig g2 = () -> ()
inst n0 = app@1/main/clean [] []
fn f0 = n0 g0 {
  addr a0 = v0 : t0
b0(v0: ptr(place t0)):
  step
  address a0
  v1: u64 = const 8
  v2: bool, v3: u64 = call rt.step_enter g1 (v1)
  branch v2, b1, b2
b1:
  drop a0 t0
  call rt.step_leave g2 ()
  return
b2:
  drop a0 t0
  return
}
"#;
    let refused = "unbalanced local step scope";
    parity_laws(&[
        (source, refused),
        (&source.replace("map u64 held", "map u64 u64"), ""),
        (&source.replace("map u64 held", "seq array 0 held"), ""),
        (&source.replace("map u64 held", "seq array 1 held"), refused),
        (&source.replace("map u64 held", "map u64 seq held"), refused),
    ]);
}
