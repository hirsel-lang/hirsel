#[test]
fn inherited_failure_sites_through_core_and_generated_calls() {
    check_failure_inheritance();
}

#[test]
fn public_calls_preserve_the_callers_context_on_success_and_failure() {
    let module = text::parse(
        r#"core v1
sig g0 = (u64) -> ()
inst n0 = test@0/context/leaf [] []
inst n1 = test@0/context/callback [] []
inst n2 = test@0/context/nested [] []
inst n3 = test@0/context/export [] []
inst n4 = test@0/context/helper [] []
fn f0 = n0 g0 {
b0(v0: u64):
  step
  v1: u64 = const 1
  v2: u64 = add v0, v1
  v3: u64 = div v1, v0
  return
}
fn f1 = n1 g0 {
b0(v0: u64):
  v1: ptr(fn g0) = fnref f0
  call v1 g0 (v0)
  return
}
fn f2 = n2 g0 {
b0(v0: u64):
  call f4 g0 (v0)
  return
}
fn f3 = n3 g0 pack_export {
b0(v0: u64):
  call f4 g0 (v0)
  return
}
fn f4 = n4 g0 {
b0(v0: u64):
  v1: ptr(fn g0) = fnref f1
  call v1 g0 (v0)
  return
}
"#,
    )
    .unwrap();
    wf::module(&module).unwrap();
    let mut source = String::from(
        r#"#include "hirsel_core_rt.h"
#undef NDEBUG
#include <assert.h>
extern HirselCoreContext *hirsel_core_test_context_new(uint64_t);
extern uint64_t hirsel_core_test_available(const HirselCoreContext *);
extern uint8_t probe(HirselCoreContext *, uint64_t, uint64_t, void (*)(void)) __asm__("probe");
#ifdef __x86_64__
__asm__(".text\nprobe:\n push %r15\n mov $1234,%r15\n call *%rcx\n"
        "cmp $1234,%r15\n je 1f\n ud2\n1: pop %r15\n ret\n");
#else
__asm__(".text\n.p2align 2\nprobe:\n stp x21,x30,[sp,#-16]!\n mov x21,#1234\n blr x3\n"
        "cmp x21,#1234\n b.eq 1f\n brk #0\n1: ldp x21,x30,[sp],#16\n ret\n");
#endif
static void check(void (*entry)(void), int exported) {
    enum { success = -1, overflow = 0, division = 2, out_of_time = 7 };
    const struct { uint64_t input, steps, left; int cause; } cases[] = {
        {17, 4, 3, success}, {UINT64_MAX, 4, 3, overflow},
        {0, 4, 3, division}, {17, 0, 0, out_of_time}
    };
    for (size_t i = 0; i < sizeof cases / sizeof *cases; i++) {
        HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
        _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
        assert(hirsel_core_step_enter(ctx, bound, cases[i].steps));
        uint64_t x = cases[i].input;
        int fail = cases[i].cause != success;
        assert(probe(ctx, exported ? 0 : x, exported ? x : 0, entry) == fail);
        assert(hirsel_core_step_remaining(ctx) == cases[i].left);
        HirselCoreCauseCell *cause = hirsel_core_causes_take(ctx);
        assert(!!cause == fail);
        if (cause) {
            assert(hirsel_core_cause_kind(hirsel_core_cause_value(cause)) == cases[i].cause);
            assert(!hirsel_core_cause_next(cause));
            hirsel_core_causes_drop(cause);
        }
        hirsel_core_step_leave(ctx);
        assert(hirsel_core_test_available(ctx) == 4096);
        hirsel_core_context_free(ctx);
    }
}
int main(void) {
"#,
    );
    for f in &module.functions {
        let name = module.identity(f.instance).symbol();
        let exported = u8::from(f.pack_export);
        writeln!(
            source,
            "extern void {name}(void); check({name}, {exported});"
        )
        .unwrap();
    }
    source.push_str("return 0; }\n");
    for optimize in [false, true] {
        let scratch = NativeArtifacts::new();
        fs::write(
            scratch.path().join("input.o"),
            module.object(optimize, false, false),
        )
        .unwrap();
        link_run_output(&scratch, &source, false);
    }
}

#[test]
fn live_float_and_integer_values_cross_a_step_refill_and_exact_exhaustion() {
    let module = text::parse(
        r#"core v1
sig g0 = (u64, f64) -> (u64)
inst n0 = test@0/context/sum [] []
fn f0 = n0 g0 {
b0(v0: u64, v1: f64):
  v2: u64 = const 0
  v3: f64 = const 0x0
  v4: u64 = const 1
  jump b1(v2, v3)
b1(v5: u64, v6: f64):
  v7: bool = lt v5, v0
  branch v7, b2, b3
b2:
  v8: f64 = add v6, v1
  step
  v9: u64 = add v5, v4
  jump b1(v9, v8)
b3:
  v10: u64 = reinterpret v6
  return v10
}
"#,
    )
    .unwrap();
    wf::module(&module).unwrap();
    let name = module.identity(module.functions[0].instance).symbol();
    let source = r#"#include "hirsel_core_rt.h"
#undef NDEBUG
#include <assert.h>
#include <string.h>
extern HirselCoreContext *hirsel_core_test_context_new(uint64_t);
struct Result { uint64_t bits; uint8_t status; };
extern struct Result ENTRY(HirselCoreContext *, uint64_t, double, uint64_t);
int main(void) {
    for (uint64_t budget = 65536; budget <= 65538; ++budget) {
        HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
        _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
        assert(hirsel_core_step_enter(ctx, bound, budget));
        struct Result r = ENTRY(ctx, 65537, 1.5, 0);
        HirselCoreCauseCell *cause = hirsel_core_causes_take(ctx);
        if (budget < 65537) {
            assert(r.status && cause && !hirsel_core_cause_next(cause));
            assert(hirsel_core_cause_kind(hirsel_core_cause_value(cause)) == 7);
            hirsel_core_causes_drop(cause);
        } else {
            double sum;
            memcpy(&sum, &r.bits, sizeof sum);
            assert(!r.status && !cause && sum == 98305.5);
        }
        assert(hirsel_core_step_remaining(ctx) == (budget == 65538));
        hirsel_core_step_leave(ctx);
        hirsel_core_context_free(ctx);
    }
}
"#
    .replace("ENTRY", &name);
    let scratch = NativeArtifacts::new();
    fs::write(
        scratch.path().join("input.o"),
        module.object(true, false, false),
    )
    .unwrap();
    link_run_output(&scratch, &source, false);
}

#[test]
fn repeated_checked_index_respects_the_narrower_array_and_overflow() {
    let module = text::parse(
        r#"core v1
type t0 = own "Arrays" { wide: array 4 u64, narrow: array 2 u64 }
sig g0 = (u64, u64) -> (u64)
inst n0 = test@0/index/read [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 field 0 element v2 : u64
  addr a1 = s0 field 1 element v3 : u64
  addr a2 = s0 field 0 element v3 : u64
b0(v0: u64, v1: u64):
  live s0
  v2: u64 = sub v0, v1 fail b1
  address a0 fail b1
  store a0, v0
  v3: u64 = sub v0, v1 fail b1
  address a1 fail b1
  store a1, v1
  address a2 fail b1
  v4: u64 = read a2
  dead s0
  return v4
b1:
  dead s0
  propagate
}
"#,
    )
    .unwrap();
    wf::module(&module).unwrap();
    execute(
        &module,
        &[
            (FuncId(0), vec![8, 7]),
            (FuncId(0), vec![9, 7]),
            (FuncId(0), vec![11, 7]),
            (FuncId(0), vec![6, 7]),
        ],
        true,
    );
}

#[test]
fn fixed_link_checks_tag_window_and_distance_at_each_width() {
    // Frozen literals are validated by CoreIR. Pass a borrowed descriptor
    // through the C boundary to exercise malformed windows at run time.
    let module = text::parse(
        r#"core v1
type t0 = compact u32 "Entry" | Empty { } | Pair { first: link t0, second: link t0 }
type t1 = own "View" { value: locator t0 }
sig g0 = (&view t1) -> (u64)
sig g1 = (&view t1) -> () dest t1
pointee p0 = place t1
inst n0 = test@0/project/read [] []
fn f0 = n0 g0 {
  slot s0 = t1
  addr a0 = v0 : t1
  addr a1 = s0 : t1
b0(v0: ptr p0):
  live s0
  address a0
  address a1
  call rt.locator_field[t1,t1] 1 1 g1 (&a1, &a0) fail b1
  v1: u64 = locator_at a1
  dead s0
  return v1
b1:
  propagate
}
"#,
    )
    .unwrap();
    wf::module(&module).unwrap();
    let name = module.identity(module.functions[0].instance).symbol();
    let source = r#"#include "hirsel_core_rt.h"
#undef NDEBUG
#include <assert.h>
extern HirselCoreContext *hirsel_core_test_context_new(uint64_t);
struct Result { uint64_t at; uint8_t status; };
extern struct Result ENTRY(HirselCoreContext *, const uint64_t *, uint64_t);
static void check(uint64_t width, uint64_t len, uint64_t at, uint8_t tag,
                  uint8_t distance, uint64_t expected) {
    uint8_t data[19] = {0, 0, tag, 3};
    data[3 + width] = distance;
    uint64_t view[] = {(uintptr_t)data, len, at, width};
    HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
    struct Result r = ENTRY(ctx, view, 0);
    HirselCoreCauseCell *cause = hirsel_core_causes_take(ctx);
    if (expected == UINT64_MAX) {
        assert(r.status && cause && !hirsel_core_cause_next(cause));
        assert(hirsel_core_cause_kind(hirsel_core_cause_value(cause)) == 1);
        hirsel_core_causes_drop(cause);
    } else {
        assert(!r.status && !cause && r.at == expected);
    }
    hirsel_core_context_free(ctx);
}
int main(void) {
    for (uint64_t w = 2; w <= 8; w *= 2) {
        uint64_t pos = 3 + w, end = pos + w;
        check(w, end, 2, 1, pos, 0);
        check(w, end, 2, 1, 1, pos - 1);
        check(w, end, 2, 0, pos, UINT64_MAX);
        check(w, end - 1, 2, 1, pos, UINT64_MAX);
        check(w, end, 2, 1, 0, UINT64_MAX);
        check(w, end, 2, 1, pos + 1, UINT64_MAX);
        check(w, end, UINT64_MAX, 1, pos, UINT64_MAX);
        check(w, UINT64_MAX, 2, 1, pos, UINT64_MAX);
    }
    check(3, 9, 2, 1, 6, UINT64_MAX);
}
"#
    .replace("ENTRY", &name);
    for optimize in [false, true] {
        let scratch = NativeArtifacts::new();
        let object = module.object(optimize, false, false);
        let symbol = b"hirsel_core_locator_field";
        assert_eq!(
            object.windows(symbol.len()).any(|name| name == symbol),
            !optimize
        );
        fs::write(scratch.path().join("input.o"), object).unwrap();
        link_run_output(&scratch, &source, false);
    }
}

#[test]
fn straight_line_steps_stop_at_each_original_site_across_a_slice() {
    let module = text::parse(
        r#"core v1
item i0 = test@0/context/chain
sig g0 = (u64, u64) -> (u64)
inst n0 = test@0/context/chain [] []
fn f0 = n0 g0 versioned {
  slot s0 = v4xf64
  addr a0 = s0 : v4xf64
b0(v0: u64, v1: u64):
  v2: u64 = const 0
  v3: u64 = const 1
  jump b1(v2)
b1(v4: u64):
  v5: bool = lt v4, v0
  branch v5, b2, b3
b2:
  step
  v6: u64 = wrapping_add v4, v3
  jump b1(v6)
b3:
  step at i0 10..11
  v7: u64 = wrapping_mul v1, v1
  step at i0 20..21
  v8: u32 = truncate v7
  v9: v4xu32 = simd splat v8
  step at i0 30..31
  live s0
  address a0
  v10: v4xf64 = simd from_int v9
  store a0, v10
  step at i0 40..41
  v11: u64 = add v1, v3 at i0 50..51
  step at i0 60..61
  v12: v4xf64 = read a0
  v13: v4xf64 = simd sqrt v12
  store a0, v13
  step at i0 70..71
  v14: v4xf64 = read a0
  v15: v4xf64 = simd mul v14, v10
  step at i0 80..81
  v16: v4xf64 = simd div v15, v14
  v17: f64 = simd_extract v16, 3
  v18: u64 = reinterpret v17
  v19: u64 = wrapping_add v18, v7
  v20: u64 = wrapping_add v19, v11
  dead s0
  return v20
}
"#,
    )
    .unwrap();
    wf::module(&module).unwrap();
    let mut source = String::from(
        r#"#include "hirsel_core_rt.h"
#undef NDEBUG
#include <assert.h>
#include <stdio.h>
extern HirselCoreContext *hirsel_core_test_context_new(uint64_t);
"#,
    );
    declare_functions(&mut source, &module, &[1000]);
    source.push_str(
        &r#"
int main(void) {
    for (uint64_t prefix = 0; prefix <= 65536; prefix += prefix ? 1 : 65529) {
        for (uint64_t credit = 0; credit <= 8; ++credit) {
            for (int overflow = 0; overflow <= 1; ++overflow) {
                HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
                _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) uint8_t bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
                assert(hirsel_core_step_enter(ctx, bound, prefix + credit));
                struct r0 result = ENTRY(ctx, prefix, overflow ? UINT64_MAX : 3, 0);
                HirselCoreCauseCell *cause = hirsel_core_causes_take(ctx);
                uint64_t cost = overflow ? 4 : 7;
                assert(hirsel_core_step_remaining(ctx) == (credit > cost ? credit - cost : 0));
                if (credit < cost || overflow) {
                    assert(result.status && cause && !hirsel_core_cause_next(cause));
                    const HirselCoreCause *value = hirsel_core_cause_value(cause);
                    assert(hirsel_core_cause_kind(value) == (credit < cost ? 7 : 0));
                    const uint64_t sites[] = {1010, 1020, 1030, 1040, 1060, 1070, 1080};
                    assert(value->site == (credit < cost ? sites[credit] : 1050));
                    hirsel_core_causes_drop(cause);
                } else {
                    assert(!result.status && !cause && result.v0 == UINT64_C(0x402200000000000d));
                }
                hirsel_core_step_leave(ctx);
                hirsel_core_context_free(ctx);
            }
        }
    }
    return 0;
}
"#
        .replace(
            "ENTRY",
            &module.identity(module.functions[0].instance).symbol(),
        ),
    );
    for codegen in [
        hirsel_core_ids::CodegenProfile::Speed,
        hirsel_core_ids::CodegenProfile::Size,
    ] {
        let scratch = NativeArtifacts::new();
        let object = emit_object_for_test(
            &module,
            &[],
            &Options {
                target: NATIVE_TARGET,
                codegen,
                debug_lines: true,
            },
            hirsel_core_ids::ContentHash([0x90; 32]),
        )
        .unwrap();
        fs::write(scratch.path().join("input.o"), object.bytes).unwrap();
        link_run_output(&scratch, &source, false);
    }
}

#[test]
fn packet_prefix_stores_preserve_unwritten_bytes_and_overlapping_input() {
    for width in [16, 32] {
        let module = text::parse(&format!(
            r#"core v1
type t0 = own "Buffer" {{ bytes: array 34 u8 }}
sig g0 = (borrow mut(place t0), u64) -> ()
inst n0 = test@0/packet/append [] []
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
  v6: u64 = const {partial}
  put_lanes a1, v5, v6
  return
}}
"#,
            partial = width - 3
        ))
        .unwrap();
        wf::module(&module).unwrap();
        let name = module.identity(module.functions[0].instance).symbol();
        let caller = format!(
            r#"#include "hirsel_core_rt.h"
#undef NDEBUG
#include <assert.h>
#include <string.h>
extern HirselCoreContext *hirsel_core_test_context_new(uint64_t);
extern uint8_t {name}(HirselCoreContext *, uint8_t *, uint64_t, uint64_t);
int main(void) {{
    HirselCoreContext *ctx = hirsel_core_test_context_new(4096);
    for (unsigned n = 0; n <= {width} + 1; ++n) {{
        uint8_t actual[34], expected[34];
        for (unsigned i = 0; i < 34; ++i) actual[i] = expected[i] = 3 + 7*i;
        memmove(expected + 1, expected, n <= {width} ? n : {width} - 3);
        assert(!{name}(ctx, actual, n, 0));
        assert(!memcmp(expected, actual, sizeof actual));
    }}
    hirsel_core_context_free(ctx);
    return 0;
}}
"#
        );
        for optimize in [false, true] {
            let scratch = NativeArtifacts::new();
            let bytes = module.object(optimize, false, false);
            assert!(!bytes.windows(6).any(|s| s == b"memcpy"));
            fs::write(scratch.path().join("input.o"), bytes).unwrap();
            link_run_output(&scratch, &caller, false);
        }
    }
}

include!("recursive.rs");
