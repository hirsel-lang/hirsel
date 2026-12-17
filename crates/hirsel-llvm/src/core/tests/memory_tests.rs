use super::*;
use crate::context::{Context, Module as LlvmModule, TargetMachine};

#[test]
fn every_memory_sample_admission_refusal_matches_the_evaluator() {
    for source in [
        include_str!("../../../../hirsel-core-ir/samples/admission.core"),
        include_str!("../../../../hirsel-core-ir/samples/cleanup.core"),
        include_str!("../../../../hirsel-core-ir/samples/counted.core"),
        include_str!("../../../../hirsel-core-ir/samples/failure.core"),
        include_str!("../../../../hirsel-core-ir/samples/variants.core"),
    ] {
        let module = text::parse(source).unwrap();
        wf::module(&module).unwrap();
        let mut cases = Vec::new();
        let baseline_cases = sample_cases(&module, source);
        assert!(
            !baseline_cases.is_empty(),
            "a memory sample lost its run lines"
        );
        for case in baseline_cases {
            let baseline = eval::run(&module, case.function, &case.args, case.limit);
            for nth in 1..=baseline.admissions {
                for later in [false, true] {
                    cases.push(Case {
                        function: case.function,
                        args: case.args.clone(),
                        limit: case.limit,
                        injection: Some((nth, later)),
                    });
                }
            }
            cases.push(case);
        }
        agree_cases(&module, &cases, true);
    }
}

#[test]
fn unwritten_holder_words_read_null_after_dirty_memory() {
    let source = include_str!("../../../../hirsel-core-ir/samples/zeroed.core");
    let module = text::parse(source).unwrap();
    wf::module(&module).unwrap();
    agree_cases(&module, &sample_cases(&module, source), true);
}

#[test]
fn shared_inline_variants_do_not_duplicate_counted_cleanup_code() {
    let mut source = String::from("core v1\ntype t0 = own \"Leaf\" { task: task }\n");
    let depth = 9;
    for i in 1..=depth {
        let child = i - 1;
        source.push_str(&format!(
            "type t{i} = own \"Choice{i}\" | L {{ x: t{child} }} | R {{ pad: u64, x: t{child} }}\n"
        ));
    }
    source.push_str(&format!(
        "sig g0 = (own p0) -> ()\npointee p0 = node rc t{depth}\ninst n0 = test@1/drop/last [] []\nfn f0 = n0 g0 {{\nb0(v0: ptr p0):\n  release v0 rc t{depth}\n  return\n}}\n"
    ));
    let module = text::parse(&source).unwrap();
    wf::module(&module).unwrap();
    let ir = emit_ir(&module).unwrap();
    let releases = ir
        .lines()
        .filter(|l| l.contains("call") && l.contains("@hirsel_core_task_release("))
        .count();
    assert_eq!(releases, 1, "one body releases the shared task field");
}

#[test]
fn wide_move_overwrites_only_a_disjoint_complete_destination() {
    let source = r#"
declare void @llvm.memset.p0.i64(ptr, i8, i64, i1)
declare void @llvm.memmove.p0.p0.i64(ptr, ptr, i64, i1)
declare i64 @operand(i64)
declare ptr @admit()
declare void @drop_record(ptr)
declare void @retain(ptr)
declare void @inspect(ptr)
define void @publish() {
  %record = alloca [2048 x i8], align 8
  call void @llvm.memset.p0.i64(ptr %record, i8 0, i64 2048, i1 false)
  %a = call i64 @operand(i64 1)
  store i64 %a, ptr %record
  %end = getelementptr i8, ptr %record, i64 2040
  %b = call i64 @operand(i64 2)
  store i64 %b, ptr %end
  ; fields
  ; retain
  %dest = call ptr @admit()
  %denied = icmp eq ptr %dest, null
  br i1 %denied, label %deny, label %ok
deny:
  call void @drop_record(ptr %record)
  ret void
ok:
  call void @llvm.memset.p0.i64(ptr %dest, i8 0, i64 2048, i1 false)
  ; inspect
  call void @llvm.memmove.p0.p0.i64(ptr %dest, ptr %record, i64 2048, i1 false)
  call void @drop_record(ptr %dest)
  ret void
}"#;
    let check = r#"
#include <assert.h>
#include <stdint.h>
#include <stddef.h>
extern void publish(void);
static uint64_t out[256], *saved;
static int denied, calls, drops, seen;
void retain(uint64_t *p) { saved = p; }
uint64_t operand(uint64_t n) { assert(++calls == n); return 40 + n; }
void *admit(void) { assert(++calls == 3); fills = 0; return denied ? NULL : saved ? saved : out; }
void inspect(uint64_t *p) {
    ++seen;
    for (int i = 0; i < 256; ++i) assert(!p[i]);
}
void drop_record(uint64_t *p) {
    ++drops;
    assert(calls == 3 && (p == out) == (!denied && !ALIAS));
    for (int i = 0; i < 256; ++i) {
        uint64_t word = i < 192 && i % 3 == 0 ? 41 : i == 255 ? 42 : 0;
        if (!denied && (ALIAS || (PARTIAL && i == 255))) word = 0;
        assert(p[i] == word);
    }
}
int main(void) {
    for (denied = 0; denied <= 1; ++denied) {
        for (int i = 0; i < 256; ++i) out[i] = 77;
        calls = drops = seen = fills = copies = 0;
        saved = NULL;
        publish();
        assert(calls == 3 && drops == 1 && seen == (OBSERVE && !denied));
        if (denied) for (int i = 0; i < 256; ++i) assert(out[i] == 77);
        if (!PARTIAL) assert(fills == (!denied && (ALIAS || OBSERVE)));
        assert(copies == (!denied && !PARTIAL));
    }
}"#;
    let mut fields = String::new();
    for index in 1..64 {
        use std::fmt::Write as _;
        writeln!(
            &mut fields,
            "  %at{index} = getelementptr i8, ptr %record, i64 {}\n  store i64 %a, ptr %at{index}",
            index * 24
        )
        .unwrap();
    }
    for (alias, partial, observe) in [(0, 0, 0), (1, 0, 0), (2, 0, 0), (0, 1, 0), (0, 0, 1)] {
        let mut ir = source.replace("; fields", &fields);
        if alias == 1 {
            ir = ir.replace("; retain", "call void @retain(ptr %record)");
        } else if alias == 2 {
            ir = ir.replace("%dest = call", "%fresh = call")
                .replace("eq ptr %dest", "eq ptr %fresh")
                .replace("ok:", "ok:\n  %same = icmp eq i64 %b, 42\n  %dest = select i1 %same, ptr %record, ptr %fresh");
        }
        if partial == 1 {
            ir = ir.replace("ptr %record, i64 2048", "ptr %record, i64 2040");
        }
        if observe == 1 {
            ir = ir.replace("; inspect", "call void @inspect(ptr %dest)");
        }
        let (_, object) = copy_tests::optimized(&ir);
        copy_tests::count_writes(
            object,
            &format!(
                "#define ALIAS {alias}\n#define PARTIAL {partial}\n#define OBSERVE {observe}\n{check}"
            ),
        );
    }
}

#[test]
fn conditional_slot_initialization_preserves_cleanup_bytes_and_early_reads() {
    let (_, object) = copy_tests::optimized(
        r#"
declare void @llvm.memset.p0.i64(ptr, i8, i64, i1)
declare void @llvm.lifetime.start.p0(ptr)
declare void @llvm.lifetime.end.p0(ptr)
declare i32 @check_limit()
declare i32 @refill()
declare void @observe(ptr)
declare void @consume(ptr)
declare i32 @advance(ptr)
define i32 @construct(ptr %other) {
entry:
  %slot = alloca [2048 x i8], align 8
  call void @llvm.lifetime.start.p0(ptr %slot)
  call void @llvm.memset.p0.i64(ptr %slot, i8 0, i64 2048, i1 false)
  %tag = getelementptr i8, ptr %slot, i64 120
  store i64 43, ptr %tag, align 8
  %result = call i32 @check_limit()
  switch i32 %result, label %slow [i32 0, label %done
                                   i32 2, label %later]
slow:
  %refused = call i32 @refill()
  %failed = icmp ne i32 %refused, 0
  br i1 %failed, label %cleanup, label %done
later:
  call void @observe(ptr %other)
  br label %cleanup
cleanup:
  %selected = phi ptr [ %slot, %slow ], [ %other, %later ]
  call void @consume(ptr %selected)
  br label %done
done:
  call void @llvm.lifetime.end.p0(ptr %slot)
  ret i32 %result
}
define void @repeat() {
  %slot = alloca [2048 x i8], align 8
  call void @llvm.memset.p0.i64(ptr %slot, i8 0, i64 2048, i1 false)
  br label %loop
loop:
  %more = call i32 @advance(ptr %slot)
  %again = icmp ne i32 %more, 0
  br i1 %again, label %loop, label %done
done:
  ret void
}
define void @partial() {
  %slot = alloca [2048 x i8], align 8
  call void @llvm.memset.p0.i64(ptr %slot, i8 0, i64 2048, i1 false)
  call void @observe(ptr %slot)
  %tag = getelementptr i8, ptr %slot, i64 120
  store i64 43, ptr %tag, align 8
  %result = call i32 @check_limit()
  %failed = icmp ne i32 %result, 0
  br i1 %failed, label %fail, label %done
fail:
  call void @consume(ptr %slot)
  br label %done
done:
  ret void
}"#,
    );
    copy_tests::link_and_run(
        object,
        &["-Wl,--wrap=memset"],
        r#"
#include <assert.h>
#include <stddef.h>
extern int construct(void *);
extern void partial(void);
extern void repeat(void);
static int status, clears, checks, refills, reads, drops;
static unsigned char other[2048];
void *__wrap_memset(void *p, int c, size_t n) {
    if (n == sizeof other) ++clears;
    for (size_t i = 0; i < n; ++i) ((volatile unsigned char *)p)[i] = c;
    return p;
}
int refill(void) {
    assert(checks == 1 && !clears);
    ++refills;
    return status == 1;
}
int check_limit(void) { ++checks; return status; }
int advance(unsigned char *p) {
    assert(p[111] == reads);
    p[111] = ++reads;
    return reads < 3;
}
void observe(unsigned char *p) {
    ++reads;
    for (size_t i = 0; i < sizeof other; ++i) assert(!p[i]);
    p[73] = 9;
}
void consume(unsigned char *p) {
    ++drops;
    assert(checks == 1 && (p == other) == (status == 2));
    for (size_t i = 0; i < sizeof other; ++i)
        assert(p[i] == (i == 120 && p != other ? 43 : i == 73 && reads ? 9 : 0));
}
int main(void) {
    for (status = 0; status <= 3; ++status) {
        clears = checks = refills = reads = drops = 0;
        assert(construct(other) == status);
        assert(checks == 1 && refills == (status == 1 || status == 3));
        assert(reads == (status == 2) && drops == (status == 1 || status == 2));
        assert(clears == (status == 1));
    }
    clears = reads = 0;
    repeat();
    assert(clears == 1 && reads == 3);
    for (status = 0; status <= 1; ++status) {
        clears = checks = reads = drops = 0;
        partial();
        assert(checks == 1 && reads == 1 && drops == status && clears == 1);
    }
}"#,
    );
}

#[test]
fn branch_slots_share_a_machine_frame_unless_a_backedge_can_keep_both() {
    let bytes = hirsel_core_layout::stack::FRAME_CEILING / 2 + 1;
    for repeat in [false, true] {
        let join = if repeat {
            "br i1 %again, label %choose, label %exit"
        } else {
            "br label %exit"
        };
        let ir = format!(
            "declare void @fill(ptr)
             declare i1 @retain(ptr)
             declare i1 @next()
             define void @run() {{
             entry:
               %a = alloca [{bytes} x i8], align 8
               %b = alloca [{bytes} x i8], align 8
               br label %choose
             choose:
               %flag = call i1 @next()
               br i1 %flag, label %left, label %right
             left:
               call void @fill(ptr %a)
               br label %join
             right:
               call void @fill(ptr %b)
               br label %join
             join:
               %p = phi ptr [ %a, %left ], [ %b, %right ]
               %again = call i1 @retain(ptr %p)
               {join}
             exit:
               ret void
             }}"
        );
        let context = Context::new();
        let machine = TargetMachine::core(Target::X86_64Linux, true).unwrap();
        let module = LlvmModule::parse(&context, "branch-slots", &ir).unwrap();
        module.set_target(&machine);
        module.verify().unwrap();
        let object = module.emit_object(&machine);
        if repeat {
            assert!(object.unwrap_err().contains("past the"));
        } else {
            object.unwrap();
        }
    }
}

#[test]
fn sequential_exchanges_release_their_scratch_after_the_last_copy() {
    let bytes = hirsel_core_layout::stack::FRAME_CEILING / 2 + 1;
    let input = format!(
        "core v1
         type t0 = own \"slots@1/test/Buffer\" {{ data: array {bytes} u8 }}
         sig g0 = (&mut t0, &mut t0, &mut t0) -> ()
         inst n0 = slots@1/test/rotate [] []
         fn f0 = n0 g0 {{
           addr a0 = v0 : t0
           addr a1 = v1 : t0
           addr a2 = v2 : t0
         b0(v0: ptr(place t0), v1: ptr(place t0), v2: ptr(place t0)):
           address a0
           address a1
           address a2
           exchange a0, a1
           exchange a1, a2
           return
         }}"
    );
    let module = text::parse(&input).unwrap();
    wf::module(&module).unwrap();
    let raw = emit_ir(&module).unwrap();
    let markers: Vec<_> = raw
        .lines()
        .filter(|l| l.contains("call void @llvm.lifetime."))
        .collect();
    assert_eq!(markers.len(), 4, "{raw}");
    for pair in markers.chunks_exact(2) {
        let (_, slot) = pair[0].split_once("lifetime.start.p0(").unwrap();
        assert_eq!(pair[1].split_once("lifetime.end.p0(").unwrap().1, slot);
    }
    emit_object(&module, Optimization::Speed).unwrap();
}
