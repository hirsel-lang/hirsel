use super::*;

#[test]
fn recursive_scalar_fib_specializes_speed_and_preserves_size() {
    let source = r#"core v1
item i0 = test@0/rec/fib
sig g0 = (i32) -> (i64)
inst n0 = test@0/rec/fib [] []
fn f0 = n0 g0 {
b0(v0: i32):
  stack_check at i0 10..90
  v1: i32 = const 2 at i0 20..21
  v2: bool = lt v0, v1 at i0 18..21
  branch v2, b1, b2 at i0 18..21 decision
b1:
  step at i0 30..40
  v3: i64 = widen v0 at i0 30..40
  return v3 at i0 30..40
b2:
  jump b3 at i0 42..45
b3:
  v4: i32 = const 1 at i0 50..51
  v5: i32 = sub v0, v4 at i0 48..51
  step at i0 52..58
  v6: i64 = call f0 g0 (v5) at i0 52..58
  v7: i32 = const 2 at i0 60..61
  v8: i32 = sub v0, v7 at i0 58..61
  step at i0 62..68
  v9: i64 = call f0 g0 (v8) at i0 62..68
  v10: i64 = add v6, v9 at i0 70..76
  return v10 at i0 10..90
}
"#;
    let parsed = text::parse(source).unwrap();
    let layouts = hirsel_core_layout::compute(&parsed.types).unwrap();
    let inlined = self_inline::inline_self_calls(std::borrow::Cow::Borrowed(&parsed), &layouts);
    c::wf::module(&inlined).unwrap();

    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let speed = fixture(source, target, CodegenProfile::Speed);
        let clif = speed.clif.into_inner();
        let header = clif.lines().next().unwrap();
        assert!(
            header.contains("(i32) -> i64, i8"),
            "{target} speed header: {header}"
        );
        assert_eq!(clif.matches("ssub_overflow").count(), 0, "{target}\n{clif}");
        assert!(
            clif.contains("iconst.i64 -2") && clif.contains("iadd.i64"),
            "{target} missing coalesced 2-step debit:\n{clif}"
        );
        let asm = speed.assembly.into_inner();
        let entry_check = asm.split_once("\n  ").map_or(asm.as_str(), |(_, r)| r);
        assert!(
            !entry_check.contains("hirsel_core_stack_out")
                || asm.matches("hirsel_core_stack_out").count() == 1,
            "{target} expected single entry stack check:\n{asm}"
        );

        let size = fixture(source, target, CodegenProfile::Size);
        let size_clif = size.clif.into_inner();
        let size_header = size_clif.lines().next().unwrap();
        assert!(
            size_header.contains("(i32) -> i64, i8"),
            "{target} size header: {size_header}"
        );
        assert_eq!(
            size_clif.matches("ssub_overflow").count(),
            0,
            "{target}\n{size_clif}"
        );
        assert_eq!(
            size_clif.matches("call fn2(").count(),
            2,
            "{target} size must not self-inline:\n{size_clif}"
        );
    }
}

#[test]
fn recursive_result_and_pair_callers_use_register_returns_and_promoted_slots() {
    let rec_result = r#"core v1
item i0 = test@0/rec/result
type t0 = own "core@1/core/Result[i64, i32]" send | Ok { 0: i64 } | Error { 0: i32 }
sig g0 = (i32) -> () dest t0
pointee p0 = place t0
inst n0 = test@0/rec/result [] []
fn f0 = n0 g0 {
  slot s0 = t0
  slot s1 = t0
  slot s2 = t0
  slot s3 = t0
  addr a0 = v0 : t0
  addr a1 = a0 case 1 0 : i32
  addr a2 = a0 case 0 0 : i64
  addr a3 = s0 : t0
  addr a4 = v11 : t0
  addr a5 = v11 : t0
  addr a6 = a5 case 1 0 : i32
  addr a7 = s1 : t0
  addr a8 = a7 case 1 0 : i32
  addr a9 = v16 : t0
  addr a10 = v11 : t0
  addr a11 = a10 case 0 0 : i64
  addr a12 = s2 : t0
  addr a13 = v20 : t0
  addr a14 = v20 : t0
  addr a15 = a14 case 1 0 : i32
  addr a16 = s3 : t0
  addr a17 = a16 case 1 0 : i32
  addr a18 = v25 : t0
  addr a19 = v20 : t0
  addr a20 = a19 case 0 0 : i64
  addr a21 = a0 case 0 0 : i64
b0(v0: ptr p0, v1: i32):
  stack_check at i0 10..120
  address a0 at i0 10..120
  v2: i32 = const 0 at i0 15..16
  v3: bool = lt v1, v2 at i0 14..16
  branch v3, b1, b2 at i0 14..16 decision
b1:
  set_case a0, 1 at i0 20..25
  address a1 at i0 20..25
  store a1, v1 at i0 20..25
  v4: ptr p0 = pointer a0 at i0 20..25
  return at i0 20..25
b2:
  jump b3 at i0 26..27
b3:
  v5: i32 = const 2 at i0 30..31
  v6: bool = lt v1, v5 at i0 29..31
  branch v6, b4, b5 at i0 29..31 decision
b4:
  step at i0 35..40
  v7: i64 = widen v1 at i0 35..40
  set_case a0, 0 at i0 35..40
  address a2 at i0 35..40
  store a2, v7 at i0 35..40
  v8: ptr p0 = pointer a0 at i0 35..40
  return at i0 35..40
b5:
  jump b6 at i0 42..43
b6:
  v9: i32 = const 1 at i0 50..51
  v10: i32 = sub v1, v9 at i0 48..51
  step at i0 52..58
  live s0 at i0 52..58
  address a3 at i0 52..58
  call f0 g0 (&a3, v10) at i0 52..58
  v11: ptr p0 = pointer a3 at i0 52..58
  address a4 at i0 52..58
  v12: u32 = case a4 at i0 52..58
  v13: u32 = const 1 at i0 52..58
  v14: bool = eq v12, v13 at i0 52..58
  branch v14, b7, b8 at i0 52..58 decision
b7:
  address a5 at i0 60..65
  address a6 at i0 60..65
  v15: i32 = read a6 at i0 60..65
  live s1 at i0 60..65
  address a7 at i0 60..65
  set_case a7, 1 at i0 60..65
  address a8 at i0 60..65
  store a8, v15 at i0 60..65
  v16: ptr p0 = pointer a7 at i0 60..65
  address a9 at i0 60..65
  copy a0, a9, whole at i0 60..65
  return at i0 60..65
b8:
  address a10 at i0 70..75
  address a11 at i0 70..75
  v17: i64 = read a11 at i0 70..75
  v18: i32 = const 2 at i0 80..81
  v19: i32 = sub v1, v18 at i0 78..81
  step at i0 82..88
  live s2 at i0 82..88
  address a12 at i0 82..88
  call f0 g0 (&a12, v19) at i0 82..88
  v20: ptr p0 = pointer a12 at i0 82..88
  address a13 at i0 82..88
  v21: u32 = case a13 at i0 82..88
  v22: u32 = const 1 at i0 82..88
  v23: bool = eq v21, v22 at i0 82..88
  branch v23, b9, b10 at i0 82..88 decision
b9:
  address a14 at i0 90..95
  address a15 at i0 90..95
  v24: i32 = read a15 at i0 90..95
  live s3 at i0 90..95
  address a16 at i0 90..95
  set_case a16, 1 at i0 90..95
  address a17 at i0 90..95
  store a17, v24 at i0 90..95
  v25: ptr p0 = pointer a16 at i0 90..95
  address a18 at i0 90..95
  copy a0, a18, whole at i0 90..95
  return at i0 90..95
b10:
  address a19 at i0 100..105
  address a20 at i0 100..105
  v26: i64 = read a20 at i0 100..105
  v27: i64 = add v17, v26 at i0 110..115
  set_case a0, 0 at i0 110..115
  address a21 at i0 110..115
  store a21, v27 at i0 110..115
  v28: ptr p0 = pointer a0 at i0 110..115
  return at i0 10..120
}
"#;
    let pair_rec = r#"core v1
item i0 = test@0/rec/pair
sig g0 = (i32) -> (i64, i64)
inst n0 = test@0/rec/pair [] []
fn f0 = n0 g0 {
b0(v0: i32):
  stack_check at i0 10..80
  v1: i32 = const 2 at i0 15..16
  v2: bool = lt v0, v1 at i0 14..16
  branch v2, b1, b2 at i0 14..16
b1:
  step at i0 20..25
  v3: i64 = widen v0 at i0 20..25
  v4: i64 = const 1 at i0 25..26
  return v3, v4 at i0 20..26
b2:
  v5: i32 = const 1 at i0 30..31
  v6: i32 = sub v0, v5 at i0 28..31
  step at i0 32..38
  v7: i64, v8: i64 = call f0 g0 (v6) at i0 32..38
  v9: i32 = const 2 at i0 40..41
  v10: i32 = sub v0, v9 at i0 38..41
  step at i0 42..48
  v11: i64, v12: i64 = call f0 g0 (v10) at i0 42..48
  v13: i64 = add v7, v11 at i0 50..55
  v14: i64 = add v8, v12 at i0 56..60
  return v13, v14 at i0 10..80
}
"#;
    let parsed = text::parse(rec_result).unwrap();
    let layouts = hirsel_core_layout::compute(&parsed.types).unwrap();
    let inlined = self_inline::inline_self_calls(std::borrow::Cow::Borrowed(&parsed), &layouts);
    c::wf::module(&inlined).unwrap();

    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let clif = fixture(rec_result, target, CodegenProfile::Speed)
            .clif
            .into_inner();
        let header = clif.lines().next().unwrap();
        assert!(
            header.contains("(i64, i32) -> i64, i8"),
            "{target} rec_result .ok header: {header}"
        );
        assert_eq!(clif.matches("ssub_overflow").count(), 0, "{target}\n{clif}");
        assert!(
            clif.contains("iconst.i64 -2") && clif.contains("iadd.i64"),
            "{target} rec_result missing coalesced 2-step debit:\n{clif}"
        );
        assert_eq!(
            clif.matches("store.i64 notrap").count(),
            0,
            "{target} Ok path must not store i64 payload to Result slots:\n{clif}"
        );

        let pair_clif = fixture(pair_rec, target, CodegenProfile::Speed)
            .clif
            .into_inner();
        let pair_header = pair_clif.lines().next().unwrap();
        assert!(
            pair_header.contains("(i32) -> i64, i64, i8"),
            "{target} pair_rec must return 3 scalars directly without sret: {pair_header}"
        );
        assert!(
            !pair_header.contains("sret"),
            "{target} pair_rec private body must omit sret: {pair_header}"
        );
        assert_eq!(
            pair_clif.matches("ssub_overflow").count(),
            0,
            "{target}\n{pair_clif}"
        );
    }
}
