#[test]
fn recursive_scalar_and_result_callers_preserve_values_steps_and_sites() {
    let module = text::parse(
        r#"core v1
item i0 = test@0/rec/suite
type t0 = own "core@1/core/Result[i64, i32]" send | Ok { 0: i64 } | Error { 0: i32 }
sig g0 = (i32) -> (i64)
sig g1 = (i32, i32) -> (i64)
sig g2 = (i32) -> () dest t0
sig g3 = (i32) -> (i64, i64)
pointee p0 = place t0
inst n0 = test@0/rec/fib [] []
inst n1 = test@0/rec/tri [] []
inst n2 = test@0/rec/res [] []
inst n3 = test@0/rec/pair [] []
inst n4 = test@0/rec/neg_ovf [] []
inst n5 = test@0/rec/res_err [] []
fn f0 = n0 g0 {
b0(v0: i32):
  stack_check at i0 10..90
  v1: i32 = const 2 at i0 20..21
  v2: bool = lt v0, v1 at i0 18..21
  branch v2, b1, b2 at i0 18..21
b1:
  step at i0 30..31
  v3: i64 = widen v0 at i0 30..31
  return v3 at i0 30..31
b2:
  jump b3 at i0 42..45
b3:
  v4: i32 = const 1 at i0 50..51
  v5: i32 = sub v0, v4 at i0 48..51
  step at i0 52..53
  v6: i64 = call f0 g0 (v5) at i0 52..53
  v7: i32 = const 2 at i0 60..61
  v8: i32 = sub v0, v7 at i0 58..61
  step at i0 62..63
  v9: i64 = call f0 g0 (v8) at i0 62..63
  v10: i64 = add v6, v9 at i0 70..71
  return v10 at i0 10..90
}
fn f1 = n1 g1 {
b0(v0: i32, v1: i32):
  stack_check at i0 100..190
  v2: i32 = const 0
  v3: bool = le v0, v2
  branch v3, b1, b2
b1:
  step at i0 110..111
  v4: i64 = widen v1
  return v4
b2:
  jump b3
b3:
  v5: i32 = const 0
  v6: bool = le v1, v5
  branch v6, b4, b5
b4:
  v7: i32 = const 1
  v8: i32 = sub v0, v7
  v9: i32 = const 1
  step at i0 120..121
  v10: i64 = call f1 g1 (v8, v9)
  return v10
b5:
  jump b6
b6:
  v11: i32 = const 1
  v12: i32 = sub v0, v11
  step at i0 130..131
  v13: i64 = call f1 g1 (v12, v1)
  v14: i32 = const 1
  v15: i32 = sub v0, v14
  v16: i32 = const 1
  v17: i32 = sub v1, v16
  step at i0 140..141
  v18: i64 = call f1 g1 (v15, v17)
  v19: i64 = add v13, v18 at i0 150..151
  return v19
}
fn f2 = n2 g2 {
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
  stack_check at i0 200..290
  address a0
  v2: i32 = const 0
  v3: bool = lt v1, v2
  branch v3, b1, b2
b1:
  set_case a0, 1
  address a1
  store a1, v1
  v4: ptr p0 = pointer a0
  return
b2:
  jump b3
b3:
  v5: i32 = const 2
  v6: bool = lt v1, v5
  branch v6, b4, b5
b4:
  step at i0 210..211
  v7: i64 = widen v1
  set_case a0, 0
  address a2
  store a2, v7
  v8: ptr p0 = pointer a0
  return
b5:
  jump b6
b6:
  v9: i32 = const 1
  v10: i32 = sub v1, v9
  step at i0 220..221
  live s0
  address a3
  call f2 g2 (&a3, v10)
  v11: ptr p0 = pointer a3
  address a4
  v12: u32 = case a4
  v13: u32 = const 1
  v14: bool = eq v12, v13
  branch v14, b7, b8
b7:
  address a5
  address a6
  v15: i32 = read a6
  live s1
  address a7
  set_case a7, 1
  address a8
  store a8, v15
  v16: ptr p0 = pointer a7
  address a9
  copy a0, a9, whole
  return
b8:
  address a10
  address a11
  v17: i64 = read a11
  v18: i32 = const 2
  v19: i32 = sub v1, v18
  step at i0 230..231
  live s2
  address a12
  call f2 g2 (&a12, v19)
  v20: ptr p0 = pointer a12
  address a13
  v21: u32 = case a13
  v22: u32 = const 1
  v23: bool = eq v21, v22
  branch v23, b9, b10
b9:
  address a14
  address a15
  v24: i32 = read a15
  live s3
  address a16
  set_case a16, 1
  address a17
  store a17, v24
  v25: ptr p0 = pointer a16
  address a18
  copy a0, a18, whole
  return
b10:
  address a19
  address a20
  v26: i64 = read a20
  v27: i64 = add v17, v26 at i0 240..241
  set_case a0, 0
  address a21
  store a21, v27
  v28: ptr p0 = pointer a0
  return
}
fn f3 = n3 g3 {
b0(v0: i32):
  stack_check at i0 300..390
  v1: i32 = const 2
  v2: bool = lt v0, v1
  branch v2, b1, b2
b1:
  step at i0 310..311
  v3: i64 = widen v0
  v4: i64 = const 1
  return v3, v4
b2:
  v5: i32 = const 1
  v6: i32 = sub v0, v5
  step at i0 320..321
  v7: i64, v8: i64 = call f3 g3 (v6)
  v9: i32 = const 2
  v10: i32 = sub v0, v9
  step at i0 330..331
  v11: i64, v12: i64 = call f3 g3 (v10)
  v13: i64 = add v7, v11 at i0 340..341
  v14: i64 = add v8, v12 at i0 350..351
  return v13, v14
}
fn f4 = n4 g0 {
b0(v0: i32):
  v1: i32 = const 0
  v2: bool = lt v0, v1
  branch v2, b1, b2
b1:
  v3: i32 = const 1
  v4: i32 = sub v0, v3 at i0 410..411
  v5: i64 = widen v4
  return v5
b2:
  v6: i64 = widen v0
  return v6
}
fn f5 = n5 g2 {
  slot s0 = t0
  slot s1 = t0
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
  addr a12 = a0 case 0 0 : i64
b0(v0: ptr p0, v1: i32):
  stack_check at i0 500..590
  address a0
  v2: i32 = const 0
  v3: bool = lt v1, v2
  branch v3, b1, b2
b1:
  set_case a0, 1
  address a1
  store a1, v1
  v4: ptr p0 = pointer a0
  return
b2:
  v5: i32 = const 0
  v6: bool = eq v1, v5
  branch v6, b3, b4
b3:
  step at i0 510..511
  v7: i64 = const 1
  set_case a0, 0
  address a2
  store a2, v7
  v8: ptr p0 = pointer a0
  return
b4:
  v9: i32 = const 2
  v10: i32 = sub v1, v9
  step at i0 520..521
  live s0
  address a3
  call f5 g2 (&a3, v10)
  v11: ptr p0 = pointer a3
  address a4
  v12: u32 = case a4
  v13: u32 = const 1
  v14: bool = eq v12, v13
  branch v14, b5, b6
b5:
  address a5
  address a6
  v15: i32 = read a6
  live s1
  address a7
  set_case a7, 1
  address a8
  store a8, v15
  v16: ptr p0 = pointer a7
  address a9
  copy a0, a9, whole
  return
b6:
  address a10
  address a11
  v17: i64 = read a11
  v18: i64 = const 1
  v19: i64 = add v17, v18
  set_case a0, 0
  address a12
  store a12, v19
  v20: ptr p0 = pointer a0
  return
}
"#,
    )
    .unwrap();
    wf::module(&module).unwrap();
    let layouts = hirsel_core_layout::compute(&module.types).unwrap();
    let mut source = String::from(
        r#"#include "hirsel_core_rt.h"
#undef NDEBUG
#include <assert.h>
#include <limits.h>
#include <stdio.h>
extern HirselCoreContext *hirsel_core_test_context_new(uint64_t);
"#,
    );
    declare_functions(&mut source, &module, &[1000]);
    let syms: Vec<_> = module
        .functions
        .iter()
        .map(|f| module.identity(f.instance).symbol())
        .collect();
    source.push_str(
        &r#"
struct Res { uint8_t tag; uint8_t pad[7]; union { int64_t ok; int32_t err; } u; };

static int64_t oracle_fib(int32_t n) {
    if (n < 2) return n;
    return oracle_fib(n - 1) + oracle_fib(n - 2);
}

static uint64_t oracle_fib_steps(int32_t n) {
    if (n < 2) return 1;
    return 2 + oracle_fib_steps(n - 1) + oracle_fib_steps(n - 2);
}

static int64_t oracle_tri(int32_t a, int32_t b) {
    if (a <= 0) return b;
    if (b <= 0) return oracle_tri(a - 1, 1);
    return oracle_tri(a - 1, b) + oracle_tri(a - 1, b - 1);
}

static uint64_t oracle_tri_steps(int32_t a, int32_t b) {
    if (a <= 0) return 1;
    if (b <= 0) return 1 + oracle_tri_steps(a - 1, 1);
    return 2 + oracle_tri_steps(a - 1, b) + oracle_tri_steps(a - 1, b - 1);
}

static uint64_t oracle_fib_site_at(int32_t n, uint64_t *rem) {
    if (n < 2) {
        if (*rem == 0) return 1030;
        (*rem)--;
        return 0;
    }
    if (*rem == 0) return 1052;
    (*rem)--;
    uint64_t s = oracle_fib_site_at(n - 1, rem);
    if (s) return s;
    if (*rem == 0) return 1062;
    (*rem)--;
    return oracle_fib_site_at(n - 2, rem);
}

int main(void) {
    for (int32_t n = 0; n <= 12; ++n) {
        HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
        _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
        uint64_t expect_steps = oracle_fib_steps(n);
        assert(hirsel_core_step_enter(ctx, bound, expect_steps + 10));
        struct r0 r = FIB(ctx, n, 0);
        assert(!r.status && r.v0 == oracle_fib(n));
        assert(hirsel_core_step_remaining(ctx) == 10);
        hirsel_core_step_leave(ctx);

        assert(hirsel_core_step_enter(ctx, bound, expect_steps + 10));
        struct Res res = {0};
        assert(!RES(ctx, &res, n, 0));
        assert(res.tag == 0 && res.u.ok == oracle_fib(n));
        assert(hirsel_core_step_remaining(ctx) == 10);
        hirsel_core_step_leave(ctx);

        assert(hirsel_core_step_enter(ctx, bound, expect_steps + 10));
        struct r3 pr = PAIR(ctx, n, 0);
        assert(!pr.status && pr.v0 == oracle_fib(n) && pr.v1 == oracle_fib(n + 1));
        assert(hirsel_core_step_remaining(ctx) == 10);
        hirsel_core_step_leave(ctx);
        hirsel_core_context_free(ctx);
    }

    for (int32_t neg = -1; neg >= -7; neg -= 3) {
        HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
        _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
        assert(hirsel_core_step_enter(ctx, bound, 10));
        struct Res res = {0};
        assert(!RES(ctx, &res, neg, 0));
        assert(res.tag == 1 && res.u.err == neg);
        assert(hirsel_core_step_remaining(ctx) == 10);
        hirsel_core_step_leave(ctx);
        hirsel_core_context_free(ctx);
    }

    for (int32_t a = 0; a <= 5; ++a) {
        for (int32_t b = 0; b <= 4; ++b) {
            HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
            _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
            uint64_t steps = oracle_tri_steps(a, b);
            assert(hirsel_core_step_enter(ctx, bound, steps + 5));
            struct r1 r = TRI(ctx, a, b, 0);
            assert(!r.status && r.v0 == oracle_tri(a, b));
            assert(hirsel_core_step_remaining(ctx) == 5);
            hirsel_core_step_leave(ctx);
            hirsel_core_context_free(ctx);
        }
    }

    uint64_t fib7_steps = oracle_fib_steps(7);
    for (uint64_t credit = 0; credit <= fib7_steps; ++credit) {
        HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
        _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
        assert(hirsel_core_step_enter(ctx, bound, credit));
        struct r0 r = FIB(ctx, 7, 0);
        HirselCoreCauseCell *cause = hirsel_core_causes_take(ctx);
        assert(hirsel_core_step_remaining(ctx) == 0);
        if (credit < fib7_steps) {
            uint64_t rem = credit;
            uint64_t expect_site = oracle_fib_site_at(7, &rem);
            assert(r.status && cause && !hirsel_core_cause_next(cause));
            const HirselCoreCause *value = hirsel_core_cause_value(cause);
            assert(hirsel_core_cause_kind(value) == 7);
            assert(value->site == expect_site);
            hirsel_core_causes_drop(cause);
        } else {
            assert(!r.status && !cause && r.v0 == oracle_fib(7));
        }
        hirsel_core_step_leave(ctx);
        hirsel_core_context_free(ctx);
    }

    {
        HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
        _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
        uint64_t steps = oracle_fib_steps(22);
        assert(steps > 65536);
        assert(hirsel_core_step_enter(ctx, bound, steps));
        struct r0 r = FIB(ctx, 22, 0);
        assert(!r.status && r.v0 == oracle_fib(22));
        assert(hirsel_core_step_remaining(ctx) == 0);
        hirsel_core_step_leave(ctx);
        hirsel_core_context_free(ctx);
    }

    {
        HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
        struct r0 r = NEG_OVF(ctx, INT32_MIN, 0);
        HirselCoreCauseCell *cause = hirsel_core_causes_take(ctx);
        assert(r.status && cause && !hirsel_core_cause_next(cause));
        const HirselCoreCause *value = hirsel_core_cause_value(cause);
        assert(hirsel_core_cause_kind(value) == 0 && value->site == 1410);
        hirsel_core_causes_drop(cause);
        hirsel_core_context_free(ctx);
    }

    {
        HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
        _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
        assert(hirsel_core_step_enter(ctx, bound, 100));
        struct Res r_ok = {0}, r_err = {0};
        assert(!RES_ERR(ctx, &r_ok, 6, 0));
        assert(r_ok.tag == 0 && r_ok.u.ok == 4);
        assert(!RES_ERR(ctx, &r_err, 7, 0));
        assert(r_err.tag == 1 && r_err.u.err == -1);
        hirsel_core_step_leave(ctx);
        hirsel_core_context_free(ctx);
    }

    return 0;
}
"#
        .replace("FIB", &syms[0])
        .replace("TRI", &syms[1])
        .replace("RES_ERR", &syms[5])
        .replace("RES", &syms[2])
        .replace("PAIR", &syms[3])
        .replace("NEG_OVF", &syms[4]),
    );
    for codegen in [
        hirsel_core_ids::CodegenProfile::Speed,
        hirsel_core_ids::CodegenProfile::Size,
        hirsel_core_ids::CodegenProfile::Dev,
    ] {
        let scratch = NativeArtifacts::new();
        let object = emit_object_for_test(
            &module,
            &layouts,
            &Options {
                target: NATIVE_TARGET,
                codegen,
                debug_lines: true,
            },
            hirsel_core_ids::ContentHash([0x91; 32]),
        )
        .unwrap();
        fs::write(scratch.path().join("input.o"), object.bytes).unwrap();
        link_run_output(&scratch, &source, false);
    }
}
