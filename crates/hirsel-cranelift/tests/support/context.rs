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
