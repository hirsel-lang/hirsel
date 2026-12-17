use super::*;
use wasmparser::{BinaryReader, FuncType};

fn lower(params: &[ValType], instruction: &[u8], result: ValType) -> String {
    let module = Module {
        types: vec![FuncType::new(params.iter().copied(), [result])],
        funcs: vec![0],
        globals: vec![],
        table: vec![],
        memory_bytes: 65536,
        ..Module::default()
    };
    let mut code = vec![0];
    for i in 0..params.len() {
        code.extend([0x20, i as u8]);
    }
    code.extend_from_slice(instruction);
    code.push(0x0b);
    let body = FunctionBody::new(BinaryReader::new(&code, 0));
    function::emit(&module, 0, body, &mut Default::default()).unwrap()
}

#[test]
fn signed_division_traps_but_remainder_substitutes_a_safe_divisor() {
    for (t, opcode, min) in [
        (I32, 0x6d, "-2147483648"),
        (I64, 0x7f, "-9223372036854775808"),
    ] {
        let ir = lower(&[t, t], &[opcode], t);
        let (before, _) = ir.split_once("sdiv ").unwrap();
        assert!(before.contains(min) && before.contains(", -1"));
        assert_eq!(before.matches("label %fault").count(), 2);

        let ir = lower(&[t, t], &[opcode + 2], t);
        let (before, rem) = ir.split_once("srem ").unwrap();
        assert_eq!(before.matches("label %fault").count(), 1);
        let select = before
            .lines()
            .find(|line| line.contains("select i1"))
            .unwrap();
        assert!(select.contains(&format!(", {} 1,", ty(t))));
        let divisor = select.split_once('=').unwrap().0.trim();
        assert!(rem.lines().next().unwrap().ends_with(divisor));
    }
}

#[test]
fn shifts_mask_counts_and_zero_counts_are_defined_at_zero() {
    for (t, shl, clz, mask) in [(I32, 0x74, 0x67, 31), (I64, 0x86, 0x79, 63)] {
        for (opcode, op) in [(shl, "shl"), (shl + 1, "ashr"), (shl + 2, "lshr")] {
            let ir = lower(&[t, t], &[opcode], t);
            let and = ir.lines().find(|line| line.contains(" = and ")).unwrap();
            assert!(and.ends_with(&format!(", {mask}")));
            let count = and.split_once('=').unwrap().0.trim();
            let shift = ir
                .lines()
                .find(|line| line.contains(&format!(" = {op} ")))
                .unwrap();
            assert!(shift.ends_with(count));
        }
        for opcode in [clz, clz + 1] {
            assert!(lower(&[t], &[opcode], t).contains(", i1 false)"));
        }
    }
}

#[test]
fn float_to_int_guards_the_source_before_conversion_and_allows_fractional_margins() {
    for (op, from, to, predicate, low, high) in [
        (
            0xa8,
            F32,
            I32,
            "oge",
            "C1E0000000000000",
            "41E0000000000000",
        ),
        (
            0xaa,
            F64,
            I32,
            "ogt",
            "C1E0000000200000",
            "41E0000000000000",
        ),
        (
            0xae,
            F32,
            I64,
            "oge",
            "C3E0000000000000",
            "43E0000000000000",
        ),
        (
            0xb0,
            F64,
            I64,
            "oge",
            "C3E0000000000000",
            "43E0000000000000",
        ),
    ] {
        let ir = lower(&[from], &[op], to);
        let (guard, _) = ir.split_once("fptosi ").unwrap();
        assert!(guard.contains(&format!("fcmp {predicate} ")) && guard.contains(low));
        assert!(guard.contains("fcmp olt ") && guard.contains(high));
        assert!(guard.contains("label %fault"));

        let ir = lower(&[from], &[op + 1], to);
        let (guard, _) = ir.split_once("fptoui ").unwrap();
        assert!(guard.contains("fcmp ogt ") && guard.contains("BFF0000000000000"));
        let upper = if to == I32 {
            "41F0000000000000"
        } else {
            "43F0000000000000"
        };
        assert!(guard.contains("fcmp olt ") && guard.contains(upper));
        assert!(guard.contains("label %fault"));
    }
}

#[test]
fn saturating_conversions_cannot_fault() {
    for opcode in 0..8 {
        let from = if opcode & 2 == 0 { F32 } else { F64 };
        let to = if opcode < 4 { I32 } else { I64 };
        let ir = lower(&[from], &[0xfc, opcode], to);
        let op = if opcode % 2 == 0 { "fptosi" } else { "fptoui" };
        assert!(ir.contains(&format!("@llvm.{op}.sat.{}.{}", ty(to), suffix(from))));
        assert!(!ir.contains("label %fault"));
    }
}

#[test]
fn min_max_order_signed_zeros_and_canonicalize_nans_while_sign_ops_preserve_payloads() {
    for (t, min, abs) in [(F32, 0x96, 0x8b), (F64, 0xa4, 0x99)] {
        for (opcode, name) in [(min, "minimum"), (min + 1, "maximum")] {
            let ir = lower(&[t, t], &[opcode], t);
            assert!(ir.contains(&format!("@llvm.{name}.")));
            assert!(ir.contains("fcmp uno") && ir.contains("0x7FF8000000000000"));
        }
        for ir in [
            lower(&[t], &[abs], t),
            lower(&[t], &[abs + 1], t),
            lower(&[t, t], &[min + 2], t),
        ] {
            assert!(!ir.contains("fcmp uno"));
        }
    }
    let raw = lower(&[], &[0x43, 1, 0, 0x80, 0xff, 0xbc], I32);
    assert!(raw.contains("bitcast (i32 4286578689 to float)"));
    assert!(!raw.contains("fcmp uno"));
}
