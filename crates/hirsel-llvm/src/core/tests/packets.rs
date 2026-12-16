use super::*;

#[test]
fn sparse_arithmetic_debits_once_and_exhausts_at_each_original_site() {
    let module = text::parse(
        r#"core v1
item i0 = test@0/steps/chain
sig g0 = (u64) -> (u64)
inst n0 = test@0/steps/chain [] []
fn f0 = n0 g0 versioned {
b0(v0: u64):
  step at i0 10..11
  v1: u64 = wrapping_mul v0, v0
  v2: u32 = truncate v1
  v3: u64 = widen v2
  step at i0 20..21
  v4: u64 = wrapping_add v3, v0
  v5: u32 = truncate v4
  v6: u64 = widen v5
  step at i0 30..31
  v7: u64 = wrapping_sub v6, v0
  v8: u32 = truncate v7
  v9: u64 = widen v8
  step at i0 40..41
  v10: u64 = add v9, v0 at i0 45..46
  step at i0 50..51
  v11: v4xu32 = simd splat v8
  v12: v4xf64 = simd from_int v11
  v13: v4xf64 = simd sqrt v12
  step at i0 60..61
  v14: v4xf64 = simd add v13, v13
  v15: v4xf64 = simd mul v14, v13
  v16: v4xf64 = simd sub v15, v12
  step at i0 70..71
  v17: v4xf64 = simd add v16, v12
  v18: v4xf64 = simd mul v17, v13
  v19: v4xf64 = simd sub v18, v12
  step at i0 80..81
  v20: v4xf64 = simd add v19, v12
  v21: v4xf64 = simd mul v20, v13
  v22: v4xf64 = simd sub v21, v12
  step at i0 90..91
  v23: f64 = simd_extract v22, 3
  v24: u64 = reinterpret v23
  v25: u64 = wrapping_add v24, v10
  step at i0 100..101
  return v25
}
"#,
    )
    .unwrap();
    wf::module(&module).unwrap();
    let ir = emit_ir(&module).unwrap();
    let guards = ir
        .lines()
        .filter(|l| l.contains("icmp sgt i64") && !l.ends_with(", 0"));
    assert_eq!(guards.count(), 2, "{ir}");
    for cost in [4, 6] {
        assert!(
            ir.lines()
                .any(|l| l.contains("icmp sgt i64") && l.ends_with(&format!(", {cost}"))),
            "{ir}"
        );
        assert!(
            ir.lines()
                .any(|l| l.contains("sub i64") && l.ends_with(&format!(", {cost}"))),
            "{ir}"
        );
    }
    let bindings = format!(
        r#"
static void check_chain(void) {{
    for (unsigned left=1; left<=11; ++left) for (unsigned credit=0; credit<=11; ++credit) {{
        HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
        _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t slot[HIRSEL_CORE_BOUND_SLOT_BYTES];
        unsigned prefix = 65536-left;
        assert(hirsel_core_step_enter(ctx,slot,prefix+credit));
        assert(!hirsel_core_work_steps(ctx,prefix,0,0,0));
        R0 r = {chain}(ctx,3,0);
        if (credit<10) {{
            assert(r.r1);
            HirselStepCatch c = hirsel_core_step_catch(ctx);
            assert(c.caught && c.site == {base}+10*(credit+1));
        }} else {{
            assert(!r.r1 && r.r0 == UINT64_C(0x406320000000000c));
            assert(hirsel_core_step_remaining(ctx)==credit-10);
            hirsel_core_step_leave(ctx);
        }}
        hirsel_core_context_free(ctx);
    }}
}}
#define SETUP_CASE(ctx) check_chain()
"#,
        chain = symbol(&module, FuncId(0)),
        base = module.sites()[0]
    );
    let case = Case {
        function: FuncId(0),
        args: vec![3],
        limit: 4096,
        injection: None,
    };
    for opt in [Optimization::None, Optimization::Speed] {
        let got = execute_optimized(&module, std::slice::from_ref(&case), &bindings, "", opt);
        assert_eq!(
            got[0].outcome,
            eval::Outcome::Returned(vec![153f64.to_bits() + 12])
        );
    }
}

#[test]
fn packet_prefix_snapshots_overlapping_bytes_without_a_copy_call() {
    for width in [16, 32] {
        let module = text::parse(&format!(
            r#"core v1
type t0 = own "Buffer" {{ bytes: array 34 u8 }}
sig g0 = (borrow mut(place t0), u64) -> ()
sig g1 = () -> (u64)
inst n0 = test@0/packet/shift [] []
inst n1 = test@0/packet/width [] []
fn f0 = n0 g0 versioned {{
  addr a0 = v0 : t0
  addr a1 = a0 byte v2 : u8
b0(v0: ptr(place t0), v1: u64):
  v2: u64 = const 1
  v3: u64 = const {width}
  address a0
  address a1
  v4: bool = le v1, v3
  v5: v{width}xu8 = simd lanes v0
  branch v4, b1, b2
b1:
  put_lanes a1, v5, v1
  return
b2:
  return
}}
fn f1 = n1 g1 {{
b0:
  v0: u64 = const {width}
  return v0
}}
"#
        ))
        .unwrap();
        wf::module(&module).unwrap();
        let ir = emitted_ir(&module, Optimization::Speed).unwrap();
        assert!(
            !ir.lines().any(|l| l.contains("call void @llvm.memcpy")),
            "{ir}"
        );
        let object = emit_object(&module, Optimization::Speed).unwrap();
        let scratch = tempfile::tempdir().unwrap();
        let path = scratch.path().join("prefix.o");
        fs::write(&path, object).unwrap();
        let prefix = PathBuf::from(std::env::var_os("LLVM_SYS_231_PREFIX").unwrap());
        let asm = output(
            Command::new(prefix.join("bin/llvm-objdump"))
                .arg("-dr")
                .arg(path),
        );
        assert!(!asm.contains("memcpy") && !asm.contains("memmove"), "{asm}");
        let bindings = format!(
            r#"
static void check_bytes(HirselCoreContext *ctx) {{
    for (unsigned n=0; n<={width}+1; ++n) {{
        uint8_t bytes[34], expected[34];
        for (unsigned i=0; i<34; ++i) bytes[i] = expected[i] = 7*i+3;
        if (n <= {width}) memmove(expected+1,expected,n);
        assert(!{shift}(ctx,bytes,n,0));
        assert(!memcmp(expected,bytes,sizeof bytes));
    }}
}}
#define SETUP_CASE(ctx) check_bytes(ctx)
"#,
            shift = symbol(&module, FuncId(0))
        );
        let case = Case {
            function: FuncId(1),
            args: vec![],
            limit: 4096,
            injection: None,
        };
        for opt in [Optimization::None, Optimization::Speed] {
            let got = execute_optimized(&module, std::slice::from_ref(&case), &bindings, "", opt);
            assert_eq!(got[0].outcome, eval::Outcome::Returned(vec![width]));
        }
    }
}
