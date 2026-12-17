use super::*;
use wasmparser::{BinaryReader, ValType::*};

fn module() -> Module {
    Module {
        types: vec![
            FuncType::new([I32, I32], [I32]),
            FuncType::new([I32], [I32]),
            FuncType::new([I32], [I32]),
            FuncType::new([I32], [I64]),
            FuncType::new([I32], []),
        ],
        funcs: vec![0, 1, 2, 3, 4],
        table: vec![None, Some(2), Some(3), Some(2), Some(1), Some(4)],
        ..Module::default()
    }
}

fn lower(m: &Module, code: &[u8]) -> Result<String> {
    let body = FunctionBody::new(BinaryReader::new(code, 0));
    emit(m, 0, body, &mut BTreeSet::new())
}

#[test]
fn branch_table_routes_the_same_result_to_three_distinct_exits() {
    let ir = lower(
        &module(),
        &[
            0, 0x02, 0x7f, 0x02, 0x7f, // two nested i32 blocks
            0x20, 1, 0x20, 0, 0x0e, 3, 0, 1, 1, 2, // br_table inner, outer, outer, return
            0x1a, 0x02, 0x40, 0x00, 0x0b, // polymorphic tail
            0x0b, 0x0b, 0x0b,
        ],
    )
    .unwrap();
    assert!(ir.contains("store i32 %v3, ptr %scratch, align 1\n  switch i32 %v4, label %b0 [\n    i32 0, label %b2\n    i32 1, label %b1\n    i32 2, label %b1\n  ]"));
    for label in ["b2", "b1", "b0"] {
        let join = ir.split_once(&format!("\n{label}:\n")).unwrap().1;
        assert!(
            join.lines()
                .next()
                .unwrap()
                .ends_with("load i32, ptr %scratch, align 1")
        );
    }
    assert!(!ir.contains("br label %fault"));
    assert!(ir.contains("ptr %ret, align 1\n  ret i32 0"));
}

#[test]
fn loop_backedge_has_no_argument_even_when_loop_has_result() {
    let ir = lower(
        &module(),
        &[
            1, 1, 0x7f, // one local
            0x03, 0x7f, 0x20, 1, 0x22, 2, 0x20, 0, 0x0d, 0, // loop i32, tee, br_if loop
            0x0b, 0x0b,
        ],
    )
    .unwrap();
    let (entry, rest) = ir.split_once("  br label %b2\nb2:\n").unwrap();
    assert!(entry.contains(") noinline nounwind {\nentry:\n"));
    assert!(entry.contains("store i32 zeroinitializer, ptr %l2"));
    assert!(!rest.contains("alloca"));
    let (backedge, exit) = rest.split_once(", label %b2, label ").unwrap();
    assert!(backedge.contains("store i32 %v3, ptr %l2"));
    assert!(!backedge.contains("%scratch"));
    assert!(exit.contains("store i32 %v3, ptr %scratch, align 1"));
}

#[test]
fn else_restores_reachability_and_br_if_keeps_the_fallthrough_operand() {
    let ir = lower(
        &module(),
        &[
            0, 0x20, 0, 0x04, 0x7f, 0x00, 0x1a, 0x05, // if i32, trap, dead drop, else
            0x20, 1, 0x20, 0, 0x0d, 0, // carry argument 1 on br_if
            0x20, 0, 0x20, 1, 0x1b, 0x0b,
            0x0b, // select from fallthrough value and argument 0
        ],
    )
    .unwrap();
    assert!(ir.contains("br label %fault\n"));
    let carried = ir
        .lines()
        .find(|line| line.contains("ptr %scratch, align 1"))
        .unwrap()
        .split_whitespace()
        .nth(2)
        .unwrap();
    let select = ir.lines().find(|line| line.contains("select i1")).unwrap();
    assert!(select.contains(&format!(", i32 {carried} i32 ")));
    assert!(ir.ends_with("  ret i32 0\nfault:\n  ret i32 8\n}\n"));
}

#[test]
fn return_in_then_arm_and_implicit_else_reach_one_success_exit() {
    let ir = lower(
        &module(),
        &[
            0, 0x20, 0, 0x04, 0x40, // if parameter 0
            0x20, 1, 0x0f, 0x0b, // return parameter 1
            0x20, 0, 0x0b,
        ],
    )
    .unwrap();
    let (then_arm, implicit_else) = ir.split_once("b5:\n").unwrap();
    assert!(then_arm.ends_with("store i32 %v6, ptr %scratch, align 1\n  br label %b0\n"));
    assert!(implicit_else.contains("load i32, ptr %l0"));
    assert!(implicit_else.contains("br label %b0\nb0:\n"));
    assert_eq!(ir.matches("ret i32 0").count(), 1);
}

#[test]
fn calls_preserve_mixed_argument_order_and_full_width_result() {
    let mut m = module();
    let sig = FuncType::new([F32, I64, V128, F64], [V128]);
    m.types[0] = sig.clone();
    m.types[1] = sig;
    let ir = lower(&m, &[0, 0x20, 0, 0x20, 1, 0x20, 2, 0x20, 3, 0x10, 1, 0x0b]).unwrap();
    assert!(ir.contains("call i32 @f1(ptr %ctx, ptr %mem, float %v1, i64 %v2, <16 x i8> %v3, double %v4, ptr %scratch)"));
    assert!(ir.contains("load <16 x i8>, ptr %scratch, align 1"));
    assert!(
        ir.lines()
            .any(|line| line.contains("store <16 x i8>") && line.ends_with("ptr %ret, align 1"))
    );
}

#[test]
fn indirect_dispatch_filters_holes_and_signatures_and_guards_each_call() {
    let code = [0, 0x20, 1, 0x20, 0, 0x11, 1, 0, 0x0b];
    let mut m = module();
    let ir = lower(&m, &code).unwrap();
    assert_eq!(lower(&m, &code).unwrap(), ir);
    assert!(ir.contains("switch i32 %v2, label %fault [\n    i32 1, label %b3\n    i32 3, label %b3\n    i32 4, label %b4\n  ]"));
    assert!(!ir.contains("call i32 @f3"));
    assert!(!ir.contains("call i32 @f4"));
    for index in [1, 2] {
        let call = format!("call i32 @f{index}(ptr %ctx, ptr %mem, i32 %v1, ptr %scratch)");
        let mut lines = ir.split_once(&call).unwrap().1.trim().lines();
        assert!(lines.next().unwrap().contains("icmp eq i32"));
        assert!(lines.next().unwrap().ends_with("label %fault"));
    }
    m.table = vec![None, Some(3)];
    let trap = lower(&m, &code).unwrap();
    assert!(trap.contains("label %fault [\n  ]"));
    assert!(!trap.contains("call i32") && !trap.contains("ret i32 0"));
}

#[test]
fn direct_calls_check_status_before_reading_any_result() {
    let ir = lower(&module(), &[0, 0x20, 1, 0x10, 4, 0x20, 0, 0x10, 1, 0x0b]).unwrap();
    let (_, after_void) = ir
        .split_once("call i32 @f4(ptr %ctx, ptr %mem, i32 %v1, ptr null)")
        .unwrap();
    let (between, after) = after_void.split_once("call i32 @f1(").unwrap();
    assert!(between.contains("label %fault") && !between.contains("%scratch"));
    let (guard, _) = after.split_once("load i32, ptr %scratch, align 1").unwrap();
    assert!(guard.contains("icmp eq i32") && guard.contains("label %fault"));
}

#[test]
fn invalid_reachable_operations_fail_closed() {
    let m = module();
    for (body, error) in [
        (&[0, 0x20, 2, 0x0b][..], "unknown local"),
        (&[0, 0x0c, 1, 0x0b], "invalid branch depth"),
        (
            &[0, 0x20, 1, 0x02, 0x40, 0x1a, 0x0b, 0x0b],
            "operand stack underflow",
        ),
        (
            &[0, 0x20, 0, 0x10, 3, 0x0b],
            "expected i32 operand, got i64",
        ),
        (&[0, 0x10, 1, 0x0b], "missing call arguments"),
        (
            &[0, 0x02, 0, 0x0b, 0x0b],
            "unsupported native block signature",
        ),
        (
            &[1, 0xff, 0xff, 0xff, 0xff, 0x0f, 0x7f, 0x0b],
            "too many function locals",
        ),
    ] {
        let actual = lower(&m, body).unwrap_err();
        assert!(actual.contains(error), "{actual}");
    }
}
