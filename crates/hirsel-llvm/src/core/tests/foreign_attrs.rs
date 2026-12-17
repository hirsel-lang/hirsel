use super::*;

fn signature<'a>(
    ir: &'a str,
    kind: &str,
    symbol: &str,
) -> Option<(&'a str, Vec<&'a str>, &'a str)> {
    let symbol = format!(" @{symbol}(");
    let (prefix, tail) = ir
        .lines()
        .find_map(|line| line.strip_prefix(kind)?.split_once(&symbol))?;
    let (params, suffix) = tail.rsplit_once(')')?;
    let params = params
        .split(", ")
        .map(|param| param.rsplit_once(" %").map_or(param, |(attrs, _)| attrs))
        .collect();
    let group = suffix
        .split_whitespace()
        .find(|word| word.starts_with('#'))?;
    let attrs = ir
        .lines()
        .find_map(|line| line.strip_prefix(&format!("attributes {group} = ")))
        .unwrap();
    Some((
        prefix.strip_prefix("hidden ").unwrap_or(prefix),
        params,
        attrs,
    ))
}

#[test]
fn release_partition_foreign_declarations_copy_definition_attributes() {
    let module = text::parse(
        "core v1
type t0 = own \"Bytes\" { data: seq u8 }
sig g0 = (&view t0) -> ()
inst n0 = tests@0/partition_attrs/stop0 [] []
inst n1 = tests@0/partition_attrs/caller0 [] []
fn f0 = n0 g0 cold {
b0(v0: ptr(place t0)):
  unreachable
}
fn f1 = n1 g0 {
  addr a0 = v0 : t0
b0(v0: ptr(place t0)):
  v1: u64 = const 0
  address a0
  call f0 g0 (&a0)
  return
}
",
    )
    .unwrap();
    wf::module(&module).unwrap();
    let facts = hirsel_core_ir::roles::Facts::new(&module);
    let symbols = module.link_symbols();
    let callee = format!("{}.infallible", symbols[0]);
    let caller = format!("{}.infallible", symbols[1]);
    let Ok(partitions) = hirsel_llvm_lazy::lower_release(
        module,
        &hirsel_core_ids::PackageId {
            name: "tests".into(),
            version: "0".into(),
        },
        &facts,
        Target::X86_64Linux,
        false,
        true,
        1,
        |_| hirsel_llvm_lazy::ReleaseSchedule::fixed(1, 1),
        tempfile::tempfile,
        &|partition: hirsel_llvm_lazy::ReleasePartition<'_>| partition.print(),
    ) else {
        panic!("the unit lowers");
    };

    let definition = partitions
        .iter()
        .find_map(|ir| signature(ir, "define ", &callee))
        .expect("the callee's partition defines it");
    let caller_ir = partitions
        .iter()
        .find(|ir| signature(ir, "define ", &caller).is_some())
        .expect("the caller's partition defines it");
    let declaration = signature(caller_ir, "declare ", &callee)
        .expect("the caller's partition declares the callee");
    assert!(definition.2.contains("noreturn") && definition.2.contains("nounwind"));
    assert!(definition.1.iter().any(|param| param.contains("readonly")));
    assert_eq!(declaration, definition);
}

#[test]
fn release_inlines_metered_codec_reader() {
    let module = text::parse(
        "core v1
sig g0 = (u64) -> (u64)
inst n0 = std@1/codec/take_u64 [] []
inst n1 = tests@0/codec/decode [] []
fn f0 = n0 g0 {
b0(v0: u64):
  step
  step
  v1: u64 = swap_bytes v0
  step
  step
  return v1
}
fn f1 = n1 g0 {
b0(v0: u64):
  step
  v1: u64 = call f0 g0 (v0)
  return v1
}
",
    )
    .unwrap();
    wf::module(&module).unwrap();
    let ir = emit_optimized_ir_for_test(&module, Target::X86_64Linux).unwrap();
    let reader = symbol(&module, FuncId(0));
    let decoder = symbol(&module, FuncId(1));
    let mut decoded = false;
    for definition in ir.split("\ndefine ").skip(1) {
        let (body, _) = definition.split_once("\n}").unwrap();
        if body.lines().next().unwrap().contains(&decoder) {
            assert!(!body.contains(&format!("@{reader}")), "{body}");
            decoded |= body.contains("@llvm.bswap.i64(");
        }
    }
    assert!(decoded, "{ir}");
}

fn partition_imports() -> Module {
    let module = text::parse(
        "core v1
sig g0 = (u64) -> (u64)
sig g1 = (u64, u64, u64) -> ()
inst n0 = tests@0/partition_import/leaf0 [] []
inst n1 = tests@0/partition_import/step_helper0 [] []
inst n2 = tests@0/partition_import/work_helper0 [] []
inst n3 = tests@0/partition_import/caller0 [] []
fn f0 = n0 g0 {
b0(v0: u64):
  v1: u64 = const 1
  v2: u64 = wrapping_add v0, v1
  return v2
}
fn f1 = n1 g0 {
b0(v0: u64):
  step
  v1: u64 = call f0 g0 (v0)
  return v1
}
fn f2 = n2 g0 {
b0(v0: u64):
  v1: u64 = const 9
  v2: u64 = const 5
  v3: u64 = const 0
  call rt.work_steps g1 (v1, v2, v3)
  v4: u64 = wrapping_add v0, v1
  return v4
}
fn f3 = n3 g0 {
b0(v0: u64):
  v1: u64 = call f1 g0 (v0)
  v2: u64 = call f2 g0 (v1)
  return v2
}
",
    )
    .unwrap();
    wf::module(&module).unwrap();
    module
}

#[test]
fn work_steps_debits_every_fast_path_and_checks_a_full_turn() {
    for units in ["v0", "v2", "v3", "v4"] {
        let module = text::parse(&format!(
            "core v1
sig g0 = (u64) -> ()
sig g1 = (u64, u64, u64) -> ()
inst n0 = tests@0/steps/work [] []
fn f0 = n0 g0 {{
b0(v0: u64):
  v1: u64 = const 0
  v2: u64 = const 65535
  v3: u64 = const 65536
  v4: u64 = const 65537
  call rt.work_steps g1 ({units}, v1, v1)
  return
}}
",
        ))
        .unwrap();
        wf::module(&module).unwrap();
        let ir = emit_ir(&module).unwrap();
        assert!(ir.contains("@hirsel_core_work_steps("), "{ir}");
        assert!(
            !ir.lines()
                .any(|line| line.contains("icmp sgt i64") && line.ends_with(", 65536")),
            "{ir}"
        );
        if matches!(units, "v3" | "v4") {
            assert!(!ir.contains("work_steps_fast"), "{ir}");
            continue;
        }
        let (guard, tail) = ir
            .split_once("\nwork_steps_fast")
            .unwrap_or_else(|| panic!("{ir}"));
        assert!(guard.contains("icmp sgt i64"), "{ir}");
        if units == "v0" {
            assert!(
                guard.contains("icmp ult i64")
                    && guard.contains(", 65536")
                    && guard.contains("and i1"),
                "{ir}"
            );
        }
        let (fast, _) = tail.split_once("\nwork_steps_slow").unwrap();
        assert!(!fast.contains("select i1"), "{ir}");
        let (before, _) = fast
            .split_once(" = sub i64 ")
            .unwrap_or_else(|| panic!("{ir}"));
        let debit = before.split_whitespace().last().unwrap();
        assert!(fast.contains(&format!("store i64 {debit},")), "{ir}");
    }
}

#[test]
fn growing_packed_workers_preserve_partition_keys_and_objects() {
    use hirsel_llvm_lazy::{Lend, ReleaseSchedule, Unheld, lower_release};
    let mut module = partition_imports();
    module.pack_module = true;
    let facts = hirsel_core_ir::roles::Facts::new(&module);
    let exports = module.link_symbols();
    let emit = |schedule| {
        let Ok(parts) = lower_release(
            module.clone(),
            &hirsel_core_ids::PackageId {
                name: "tests".into(),
                version: "0".into(),
            },
            &facts,
            Target::X86_64Linux,
            false,
            true,
            // After exposure the four bodies have 5, 4, 3 and 2 instructions.
            4,
            |large| {
                assert_eq!(large, Some(1));
                schedule
            },
            tempfile::tempfile,
            &|partition| {
                let key = partition.key.expect("packed projection");
                let (lowered, _) = partition.lower()?;
                let program = lowered.emit(
                    hirsel_core_ids::CodegenProfile::Speed,
                    &exports,
                    1,
                    &mut Unheld,
                    Lend::None,
                )?;
                Ok::<_, String>((key, program.objects))
            },
        ) else {
            panic!("packed partitions lower and emit");
        };
        assert_eq!(parts.len(), 4);
        assert!(parts.iter().all(|(_, objects)| !objects.is_empty()));
        parts
    };
    let serial = emit(ReleaseSchedule::fixed(1, 1));
    let growing = emit(ReleaseSchedule {
        workers: 1,
        codegen_jobs: 1,
        grow_after: vec![1],
    });
    assert_eq!(serial, growing);
}

#[test]
fn release_partition_imports_always_inline_with_steps_and_leaf_calls() {
    let module = partition_imports();
    let facts = hirsel_core_ir::roles::Facts::new(&module);
    let symbols = module.link_symbols();
    let step_helper = symbols[1].clone();
    let work_helper = symbols[2].clone();
    let caller = symbols[3].clone();
    let Ok(partitions) = hirsel_llvm_lazy::lower_release(
        module,
        &hirsel_core_ids::PackageId {
            name: "tests".into(),
            version: "0".into(),
        },
        &facts,
        Target::X86_64Linux,
        false,
        true,
        1,
        |_| hirsel_llvm_lazy::ReleaseSchedule::fixed(1, 1),
        tempfile::tempfile,
        &|partition: hirsel_llvm_lazy::ReleasePartition<'_>| partition.print(),
    ) else {
        panic!("the unit lowers");
    };

    let caller_ir = partitions
        .iter()
        .find(|ir| ir.contains("define hidden") && ir.contains(&format!("@{caller}")))
        .expect("caller partition defines caller");
    assert!(
        caller_ir
            .lines()
            .any(|line| line.starts_with("define available_externally ")
                && line.contains(&format!("@{step_helper}"))),
        "caller partition should import Inline::Always helper with Inst::Step and leaf call:\n{caller_ir}"
    );
    let work_ir = caller_ir
        .split("define available_externally ")
        .skip(1)
        .find(|body| {
            body.lines()
                .next()
                .unwrap()
                .contains(&format!("@{work_helper}"))
        })
        .expect("caller partition imports the inline work helper")
        .split_once("\n}")
        .unwrap()
        .0;
    // Nine units at quantum 32 cost one step. The native sink numbers blocks.
    assert!(
        work_ir
            .lines()
            .any(|line| line.contains("icmp sgt i64") && line.contains(", 1,"))
            && work_ir.contains("sub i64")
            && !work_ir.contains("select i1")
            && work_ir.contains("@hirsel_core_work_steps("),
        "RtOp::WorkSteps should emit inline fast path and cold slow path:\n{work_ir}"
    );
    assert!(
        !caller_ir.contains(&format!("define weak_odr {{ i64, i8 }} @{step_helper}("))
            && !caller_ir.contains(&format!("define weak_odr {{ i64, i8 }} @{work_helper}(")),
        "imported helpers must not emit duplicate weak_odr public wrappers:\n{caller_ir}"
    );
}

#[test]
fn paired_work_preserves_charge_and_refuses_mismatched_spans() {
    let source = r#"core v1
type t0 = own "H" { w: array 5 u32 }
sig g0 = (borrow mut(place t0), borrow mut(storage seq u8)) -> ()
sig g1 = (u64, u64, u64) -> ()
sig g2 = (borrow mut(place t0), borrow view(storage seq u8), u64) -> ()
inst n0 = sample@1/count/kernel [] []
fn f0 = n0 g0 {
b0(v0: ptr(place t0), v1: ptr(storage seq u8)):
  step
  v2: u64 = const 5
  v3: u64 = const 320
  v4: u64 = const 8
  v5: u64 = const 0
  call rt.work_steps g1 (v3, v4, v5)
  call rt.sha1_compress g2 (v0, v1, v2)
  return
}
"#;

    let emit = |s: &str| {
        let m = text::parse(s).unwrap();
        wf::module(&m).unwrap();
        emit_ir(&m).unwrap()
    };
    let ir = emit(source);
    assert!(ir.contains("@hirsel_core_sha1_compress_work("), "{ir}");
    assert!(!ir.contains("@hirsel_core_work_steps("), "{ir}");
    for other in [
        source.replace("const 320", "const 319"),
        source.replace("const 8", "const 9"),
        source.replace("const 0", "const 1"),
        source.replace("  call rt.sha1", "  step\n  call rt.sha1"),
    ] {
        let ir = emit(&other);
        assert!(ir.contains("@hirsel_core_work_steps("), "{ir}");
        assert!(!ir.contains("@hirsel_core_sha1_compress_work("), "{ir}");
    }
}

#[test]
fn paired_work_advances_only_after_the_byte_fill() {
    let source = r#"core v1
type t0 = own "sample@1/count/Buf" { bytes: seq u8 }
sig g0 = (&mut t0, u64, u8) -> ()
sig g1 = (u64, u64, u64) -> ()
inst n0 = sample@1/count/bytes [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 deref index v6 : u8
  addr a1 = v0 field 0 seq len : u64
b0(v0: ptr(place t0), v1: u64, v2: u8):
  v3: u64 = const 0
  v4: u64 = const 12
  v5: u64 = const 1
  address a1
  v9: u64 = read a1
  v10: bool = le v1, v9
  branch v10, b4, b3
b1(v6: u64):
  v7: bool = lt v6, v1
  branch v7, b2, b3
b2:
  address a0
  store a0, v2
  v8: u64 = wrapping_add v6, v5
  jump b1(v8)
b3:
  return
b4:
  call rt.work_steps g1 (v1, v4, v3)
  jump b1(v3)
}
"#;

    let m = text::parse(source).unwrap();
    wf::module(&m).unwrap();
    let ir = emit_ir(&m).unwrap();
    let block = |label: &str| {
        ir.split_once(label)
            .unwrap()
            .1
            .split_once("  br ")
            .unwrap()
            .0
    };
    let latch = block("\nb2:");
    let (_, after) = latch.split_once("call void @llvm.memset.p0.i64").unwrap();
    assert!(
        after.contains("call zeroext i8 @hirsel_core_work_next("),
        "{ir}"
    );
    assert!(
        block("\nb4:").contains("call zeroext i8 @hirsel_core_work_begin("),
        "{ir}"
    );
    assert!(!latch.contains("store i8 "), "{ir}");
    assert!(!ir.contains("work_advance"), "{ir}");
    assert!(!ir.contains("@hirsel_core_work_steps("), "{ir}");
}

#[test]
fn metered_loops_follow_the_release_goal() {
    let source = r#"core v1
sig g0 = (u64) -> (u64)
inst n0 = tests@0/meter/reverse [] []
inst n1 = tests@0/meter/fold [] []
fn f0 = n0 g0 {
b0(v0: u64):
  step
  step
  v1: u64 = swap_bytes v0
  step
  step
  return v1
}
fn f1 = n1 g0 {
b0(v0: u64):
  v1: u64 = const 0
  v2: u64 = const 1
  jump b1(v1, v1)
b1(v3: u64, v4: u64):
  v5: bool = lt v3, v0
  branch v5, b2, b3
b2:
  step
  v6: u64 = call f0 g0 (v3)
  v7: u64 = wrapping_add v4, v6
  step
  v8: u64 = wrapping_add v3, v2
  jump b1(v8, v7)
b3:
  return v4
}
"#;
    check_metered_loop(source);
    // Refill edges alone can put a scalar leaf above the exposure budget.
    check_metered_loop(&source.replacen("  step\n", &"  step\n".repeat(16), 1));
}

fn check_metered_loop(source: &str) {
    use hirsel_core_ids::CodegenProfile::{Size, Speed};
    use hirsel_llvm_lazy::{Lend, ReleaseSchedule, Unheld, lower_release};
    use object::{Object, ObjectSection, ObjectSymbol};

    let mut module = text::parse(source).unwrap();
    wf::module(&module).unwrap();
    let target = Target::X86_64Linux;
    let exports = module.link_symbols();
    let ir = emit_optimized_ir_for_test(&module, target).unwrap();
    let fold = ir
        .split("\ndefine ")
        .skip(1)
        .find(|def| {
            def.lines()
                .next()
                .unwrap()
                .contains(&format!("@{}(", exports[1]))
        })
        .unwrap();
    let (body, _) = fold.split_once("\n}").unwrap();
    assert!(body.contains("@llvm.bswap.i64("), "{body}");
    assert!(!body.contains(&format!("@{}", exports[0])), "{body}");

    for packed in [false, true] {
        module.pack_module = packed;
        let facts = hirsel_core_ir::roles::Facts::new(&module);
        for goal in [Size, Speed] {
            let Ok(units) = lower_release(
                module.clone(),
                &hirsel_core_ids::PackageId {
                    name: "tests".into(),
                    version: "0".into(),
                },
                &facts,
                target,
                false,
                packed,
                if packed { 1 } else { usize::MAX },
                |_| ReleaseSchedule::fixed(1, 1),
                tempfile::tempfile,
                &|partition| {
                    let (lowered, _) = partition.lower()?;
                    let program = lowered.emit(goal, &exports, 0, &mut Unheld, Lend::None)?;
                    Ok::<_, String>(program.objects)
                },
            ) else {
                panic!("could not emit {goal:?} packed={packed}");
            };
            assert_eq!(units.len(), if packed { 2 } else { 1 });
            // The loop can stay in a private body or be inlined into its
            // public entry. Only speed should align it as a hot loop.
            let entry = format!(".text.{}", exports[1]);
            let (align, calls_leaf) = units
                .iter()
                .flatten()
                .find_map(|bytes| {
                    let file = object::File::parse(bytes.as_slice()).unwrap();
                    let section = file
                        .section_by_name(&format!("{entry}.body"))
                        .or_else(|| file.section_by_name(&entry))?;
                    let calls_leaf = section.relocations().any(|(_, relocation)| {
                        let object::RelocationTarget::Symbol(index) = relocation.target() else {
                            return false;
                        };
                        file.symbol_by_index(index)
                            .unwrap()
                            .name()
                            .unwrap()
                            .starts_with(&exports[0])
                    });
                    Some((section.align(), calls_leaf))
                })
                .expect("loop definition");
            assert_eq!(align >= 64, goal == Speed, "{goal:?} packed={packed}");
            assert_eq!(
                calls_leaf,
                packed || goal == Size,
                "{goal:?} packed={packed}"
            );
        }
    }
}

#[test]
fn repeated_checked_loops_share_a_body_but_scalar_leaves_still_inline() {
    let scalar = r#"  step
  step
  v1: u64 = swap_bytes v0
  step
  step
  return v1"#;
    let counted = r#"  v1: u64 = const 0
  v2: u64 = const 1
  jump b1(v1, v1)
b1(v3: u64, v4: u64):
  v5: bool = lt v3, v0
  branch v5, b2, b3
b2:
  step
  v6: u64 = swap_bytes v3
  v7: u64 = wrapping_add v4, v6
  step
  v8: u64 = wrapping_add v3, v2
  jump b1(v8, v7)
b3:
  return v4"#;
    for (helper, calls) in [(scalar, 0), (counted, 2)] {
        let source = r#"core v1
sig g0 = (u64) -> (u64)
inst n0 = tests@0/meter/reverse [] []
inst n1 = tests@0/meter/fanout [] []
fn f0 = n0 g0 {
b0(v0: u64):
HELPER
}
fn f1 = n1 g0 {
b0(v0: u64):
  v1: u64 = call f0 g0 (v0)
  v2: u64 = wrapping_add v0, v1
  v3: u64 = call f0 g0 (v2)
  v4: u64 = wrapping_add v2, v3
  return v4
}
"#
        .replace("HELPER", helper);
        let module = text::parse(&source).unwrap();
        wf::module(&module).unwrap();
        let symbols = module.link_symbols();
        let ir = emit_optimized_ir_for_test(&module, Target::X86_64Linux).unwrap();
        let caller = ir
            .split("\ndefine ")
            .skip(1)
            .find(|f| {
                f.lines()
                    .next()
                    .unwrap()
                    .contains(&format!("@{}(", symbols[1]))
            })
            .unwrap()
            .split_once("\n}")
            .unwrap()
            .0;
        assert_eq!(caller.contains("@llvm.bswap.i64("), calls == 0, "{caller}");
        // The helper's outlined cold refill can survive scalar inlining.
        let callee = &symbols[0];
        let direct = caller.matches(&format!("@{callee}(")).count()
            + caller.matches(&format!("@{callee}.body(")).count();
        assert_eq!(direct, calls, "{caller}");
    }
}

#[test]
fn shared_refill_site_tail_calls_the_runtime_without_changing_live_callers() {
    use object::{Object, ObjectSection, ObjectSymbol};
    // A duplicated relocated site is shared after the release passes.
    // The last call still needs the ordinary register-preserving adapter.
    let (ir, object) = copy_tests::optimized(
        r#"
declare zeroext i8 @hirsel_core_step_out(ptr, i64) cold
define i64 @poll(ptr %ctx, i64 %live) {
  %a = call zeroext i8 @hirsel_core_step_out(ptr %ctx, i64 4294967297)
  %b = call zeroext i8 @hirsel_core_step_out(ptr %ctx, i64 4294967297)
  %c = call zeroext i8 @hirsel_core_step_out(ptr %ctx, i64 4294967297)
  %d = call zeroext i8 @hirsel_core_step_out(ptr %ctx, i64 4294967297)
  %e = call zeroext i8 @hirsel_core_step_out(ptr %ctx, i64 42)
  %ab = add i8 %a, %b
  %cd = add i8 %c, %d
  %abcd = add i8 %ab, %cd
  %sum = add i8 %abcd, %e
  %z = zext i8 %sum to i64
  %answer = add i64 %live, %z
  ret i64 %answer
}
"#,
    );
    assert!(ir.contains("@hirsel.step.out("), "{ir}");
    let file = object::File::parse(object.as_slice()).unwrap();
    let mut jumps = 0;
    let mut calls = 0;
    for section in file
        .sections()
        .filter(|s| s.kind() == object::SectionKind::Text)
    {
        for (at, relocation) in section.relocations() {
            let object::RelocationTarget::Symbol(id) = relocation.target() else {
                continue;
            };
            if file.symbol_by_index(id).unwrap().name().unwrap() != "hirsel_core_step_out" {
                continue;
            }
            match section.data().unwrap()[at as usize - 1] {
                0xe9 => jumps += 1,
                0xe8 => calls += 1,
                op => panic!("unexpected refill opcode {op:x}"),
            }
        }
    }
    assert_eq!((jumps, calls), (1, 1), "{ir}");
    copy_tests::link_and_run(
        object,
        &[],
        r#"
#include <assert.h>
#include <stdint.h>
extern uint64_t poll(void *, uint64_t);
uint8_t hirsel_core_step_out(void *ctx, uint64_t site) {
    unsigned n = ++*(unsigned *)ctx;
    assert(site == (n == 5 ? 42 : UINT64_C(4294967297)));
    return n;
}
int main(void) {
    unsigned n = 0;
    assert(poll(&n, 123) == 138 && n == 5);
}
"#,
    );
}
