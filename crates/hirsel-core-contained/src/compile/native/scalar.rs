use super::*;
use ValType::{F32, F64, I32, I64};

pub(super) fn emit(f: &mut Func<'_>, op: &Operator<'_>) -> Result<bool> {
    use Operator::*;
    match op {
        I32Const { value } => f.push(I32, value.to_string()),
        I64Const { value } => f.push(I64, value.to_string()),
        F32Const { value } => f.push(F32, format!("bitcast (i32 {} to float)", value.bits())),
        F64Const { value } => f.push(F64, format!("bitcast (i64 {} to double)", value.bits())),

        I32Eqz => eqz(f, I32)?,
        I64Eqz => eqz(f, I64)?,
        I32Eq => compare(f, I32, "icmp eq")?,
        I32Ne => compare(f, I32, "icmp ne")?,
        I32LtS => compare(f, I32, "icmp slt")?,
        I32LtU => compare(f, I32, "icmp ult")?,
        I32GtS => compare(f, I32, "icmp sgt")?,
        I32GtU => compare(f, I32, "icmp ugt")?,
        I32LeS => compare(f, I32, "icmp sle")?,
        I32LeU => compare(f, I32, "icmp ule")?,
        I32GeS => compare(f, I32, "icmp sge")?,
        I32GeU => compare(f, I32, "icmp uge")?,
        I64Eq => compare(f, I64, "icmp eq")?,
        I64Ne => compare(f, I64, "icmp ne")?,
        I64LtS => compare(f, I64, "icmp slt")?,
        I64LtU => compare(f, I64, "icmp ult")?,
        I64GtS => compare(f, I64, "icmp sgt")?,
        I64GtU => compare(f, I64, "icmp ugt")?,
        I64LeS => compare(f, I64, "icmp sle")?,
        I64LeU => compare(f, I64, "icmp ule")?,
        I64GeS => compare(f, I64, "icmp sge")?,
        I64GeU => compare(f, I64, "icmp uge")?,
        F32Eq => compare(f, F32, "fcmp oeq")?,
        F32Ne => compare(f, F32, "fcmp une")?,
        F32Lt => compare(f, F32, "fcmp olt")?,
        F32Gt => compare(f, F32, "fcmp ogt")?,
        F32Le => compare(f, F32, "fcmp ole")?,
        F32Ge => compare(f, F32, "fcmp oge")?,
        F64Eq => compare(f, F64, "fcmp oeq")?,
        F64Ne => compare(f, F64, "fcmp une")?,
        F64Lt => compare(f, F64, "fcmp olt")?,
        F64Gt => compare(f, F64, "fcmp ogt")?,
        F64Le => compare(f, F64, "fcmp ole")?,
        F64Ge => compare(f, F64, "fcmp oge")?,

        I32Clz => count_zeros(f, I32, "ctlz")?,
        I32Ctz => count_zeros(f, I32, "cttz")?,
        I32Popcnt => unary_intrinsic(f, I32, "ctpop")?,
        I32Add => binary(f, I32, "add")?,
        I32Sub => binary(f, I32, "sub")?,
        I32Mul => binary(f, I32, "mul")?,
        I32DivS => divide(f, I32, "sdiv")?,
        I32DivU => divide(f, I32, "udiv")?,
        I32RemS => divide(f, I32, "srem")?,
        I32RemU => divide(f, I32, "urem")?,
        I32And => binary(f, I32, "and")?,
        I32Or => binary(f, I32, "or")?,
        I32Xor => binary(f, I32, "xor")?,
        I32Shl => shift(f, I32, "shl")?,
        I32ShrS => shift(f, I32, "ashr")?,
        I32ShrU => shift(f, I32, "lshr")?,
        I32Rotl => rotate(f, I32, "fshl")?,
        I32Rotr => rotate(f, I32, "fshr")?,
        I64Clz => count_zeros(f, I64, "ctlz")?,
        I64Ctz => count_zeros(f, I64, "cttz")?,
        I64Popcnt => unary_intrinsic(f, I64, "ctpop")?,
        I64Add => binary(f, I64, "add")?,
        I64Sub => binary(f, I64, "sub")?,
        I64Mul => binary(f, I64, "mul")?,
        I64DivS => divide(f, I64, "sdiv")?,
        I64DivU => divide(f, I64, "udiv")?,
        I64RemS => divide(f, I64, "srem")?,
        I64RemU => divide(f, I64, "urem")?,
        I64And => binary(f, I64, "and")?,
        I64Or => binary(f, I64, "or")?,
        I64Xor => binary(f, I64, "xor")?,
        I64Shl => shift(f, I64, "shl")?,
        I64ShrS => shift(f, I64, "ashr")?,
        I64ShrU => shift(f, I64, "lshr")?,
        I64Rotl => rotate(f, I64, "fshl")?,
        I64Rotr => rotate(f, I64, "fshr")?,

        F32Abs => unary_intrinsic(f, F32, "fabs")?,
        F32Neg => negate(f, F32)?,
        F32Ceil => unary_intrinsic(f, F32, "ceil")?,
        F32Floor => unary_intrinsic(f, F32, "floor")?,
        F32Trunc => unary_intrinsic(f, F32, "trunc")?,
        F32Nearest => unary_intrinsic(f, F32, "roundeven")?,
        F32Sqrt => unary_intrinsic(f, F32, "sqrt")?,
        F32Add => binary(f, F32, "fadd")?,
        F32Sub => binary(f, F32, "fsub")?,
        F32Mul => binary(f, F32, "fmul")?,
        F32Div => binary(f, F32, "fdiv")?,
        F32Min => binary_intrinsic(f, F32, "minimum")?,
        F32Max => binary_intrinsic(f, F32, "maximum")?,
        F32Copysign => binary_intrinsic(f, F32, "copysign")?,
        F64Abs => unary_intrinsic(f, F64, "fabs")?,
        F64Neg => negate(f, F64)?,
        F64Ceil => unary_intrinsic(f, F64, "ceil")?,
        F64Floor => unary_intrinsic(f, F64, "floor")?,
        F64Trunc => unary_intrinsic(f, F64, "trunc")?,
        F64Nearest => unary_intrinsic(f, F64, "roundeven")?,
        F64Sqrt => unary_intrinsic(f, F64, "sqrt")?,
        F64Add => binary(f, F64, "fadd")?,
        F64Sub => binary(f, F64, "fsub")?,
        F64Mul => binary(f, F64, "fmul")?,
        F64Div => binary(f, F64, "fdiv")?,
        F64Min => binary_intrinsic(f, F64, "minimum")?,
        F64Max => binary_intrinsic(f, F64, "maximum")?,
        F64Copysign => binary_intrinsic(f, F64, "copysign")?,

        I32WrapI64 => cast(f, I64, I32, "trunc")?,
        I64ExtendI32S => cast(f, I32, I64, "sext")?,
        I64ExtendI32U => cast(f, I32, I64, "zext")?,
        I32Extend8S => sign_extend(f, I32, "i8")?,
        I32Extend16S => sign_extend(f, I32, "i16")?,
        I64Extend8S => sign_extend(f, I64, "i8")?,
        I64Extend16S => sign_extend(f, I64, "i16")?,
        I64Extend32S => sign_extend(f, I64, "i32")?,
        F32ConvertI32S => cast(f, I32, F32, "sitofp")?,
        F32ConvertI32U => cast(f, I32, F32, "uitofp")?,
        F32ConvertI64S => cast(f, I64, F32, "sitofp")?,
        F32ConvertI64U => cast(f, I64, F32, "uitofp")?,
        F64ConvertI32S => cast(f, I32, F64, "sitofp")?,
        F64ConvertI32U => cast(f, I32, F64, "uitofp")?,
        F64ConvertI64S => cast(f, I64, F64, "sitofp")?,
        F64ConvertI64U => cast(f, I64, F64, "uitofp")?,
        F32DemoteF64 => cast(f, F64, F32, "fptrunc")?,
        F64PromoteF32 => cast(f, F32, F64, "fpext")?,
        I32ReinterpretF32 => cast(f, F32, I32, "bitcast")?,
        I64ReinterpretF64 => cast(f, F64, I64, "bitcast")?,
        F32ReinterpretI32 => cast(f, I32, F32, "bitcast")?,
        F64ReinterpretI64 => cast(f, I64, F64, "bitcast")?,

        I32TruncF32S => truncate(f, F32, I32, "fptosi")?,
        I32TruncF32U => truncate(f, F32, I32, "fptoui")?,
        I32TruncF64S => truncate(f, F64, I32, "fptosi")?,
        I32TruncF64U => truncate(f, F64, I32, "fptoui")?,
        I64TruncF32S => truncate(f, F32, I64, "fptosi")?,
        I64TruncF32U => truncate(f, F32, I64, "fptoui")?,
        I64TruncF64S => truncate(f, F64, I64, "fptosi")?,
        I64TruncF64U => truncate(f, F64, I64, "fptoui")?,
        I32TruncSatF32S => saturate(f, F32, I32, "fptosi")?,
        I32TruncSatF32U => saturate(f, F32, I32, "fptoui")?,
        I32TruncSatF64S => saturate(f, F64, I32, "fptosi")?,
        I32TruncSatF64U => saturate(f, F64, I32, "fptoui")?,
        I64TruncSatF32S => saturate(f, F32, I64, "fptosi")?,
        I64TruncSatF32U => saturate(f, F32, I64, "fptoui")?,
        I64TruncSatF64S => saturate(f, F64, I64, "fptosi")?,
        I64TruncSatF64U => saturate(f, F64, I64, "fptoui")?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn operands(f: &mut Func<'_>, t: ValType) -> Result<(String, String)> {
    let rhs = f.pop(t)?;
    Ok((f.pop(t)?, rhs))
}

fn eqz(f: &mut Func<'_>, t: ValType) -> Result<()> {
    let x = f.pop(t)?;
    let test = f.value(format_args!("icmp eq {} {x}, 0", ty(t)));
    push_bool(f, test);
    Ok(())
}

fn compare(f: &mut Func<'_>, t: ValType, cmp: &str) -> Result<()> {
    let (a, b) = operands(f, t)?;
    let test = f.value(format_args!("{cmp} {} {a}, {b}", ty(t)));
    push_bool(f, test);
    Ok(())
}

fn push_bool(f: &mut Func<'_>, test: String) {
    let result = f.value(format_args!("zext i1 {test} to i32"));
    f.push(I32, result);
}

fn binary(f: &mut Func<'_>, t: ValType, op: &str) -> Result<()> {
    let (a, b) = operands(f, t)?;
    let result = f.value(format_args!("{op} {} {a}, {b}", ty(t)));
    push_arithmetic(f, t, result);
    Ok(())
}

fn divide(f: &mut Func<'_>, t: ValType, op: &str) -> Result<()> {
    let (a, mut b) = operands(f, t)?;
    let int = ty(t);
    let nonzero = f.value(format_args!("icmp ne {int} {b}, 0"));
    f.guard(nonzero);
    if op == "sdiv" {
        let min = if t == I32 {
            i64::from(i32::MIN)
        } else {
            i64::MIN
        };
        let ordinary = f.value(format_args!("icmp ne {int} {a}, {min}"));
        let divisor = f.value(format_args!("icmp ne {int} {b}, -1"));
        let safe = f.value(format_args!("or i1 {ordinary}, {divisor}"));
        f.guard(safe);
    } else if op == "srem" {
        // LLVM srem overflows on MIN % -1. Wasm returns zero for every x % -1.
        let minus_one = f.value(format_args!("icmp eq {int} {b}, -1"));
        b = f.value(format_args!("select i1 {minus_one}, {int} 1, {int} {b}"));
    }
    let result = f.value(format_args!("{op} {int} {a}, {b}"));
    f.push(t, result);
    Ok(())
}

fn shift(f: &mut Func<'_>, t: ValType, op: &str) -> Result<()> {
    let (x, count) = operands(f, t)?;
    let int = ty(t);
    let mask = if t == I32 { 31 } else { 63 };
    let masked = f.value(format_args!("and {int} {count}, {mask}"));
    let result = f.value(format_args!("{op} {int} {x}, {masked}"));
    f.push(t, result);
    Ok(())
}

fn rotate(f: &mut Func<'_>, t: ValType, op: &str) -> Result<()> {
    let (x, count) = operands(f, t)?;
    let int = ty(t);
    let name = format!("llvm.{op}.{int}");
    f.declare(format!("declare {int} @{name}({int}, {int}, {int})"));
    let result = f.value(format_args!(
        "call {int} @{name}({int} {x}, {int} {x}, {int} {count})"
    ));
    f.push(t, result);
    Ok(())
}

fn count_zeros(f: &mut Func<'_>, t: ValType, op: &str) -> Result<()> {
    let x = f.pop(t)?;
    let int = ty(t);
    let name = format!("llvm.{op}.{int}");
    f.declare(format!("declare {int} @{name}({int}, i1 immarg)"));
    let result = f.value(format_args!("call {int} @{name}({int} {x}, i1 false)"));
    f.push(t, result);
    Ok(())
}

fn negate(f: &mut Func<'_>, t: ValType) -> Result<()> {
    let x = f.pop(t)?;
    let result = f.value(format_args!("fneg {} {x}", ty(t)));
    f.push(t, result);
    Ok(())
}

fn suffix(t: ValType) -> &'static str {
    match t {
        F32 => "f32",
        F64 => "f64",
        _ => ty(t),
    }
}

fn unary_intrinsic(f: &mut Func<'_>, t: ValType, op: &str) -> Result<()> {
    let x = f.pop(t)?;
    let name = format!("llvm.{op}.{}", suffix(t));
    let ty = ty(t);
    f.declare(format!("declare {ty} @{name}({ty})"));
    let result = f.value(format_args!("call {ty} @{name}({ty} {x})"));
    if op == "fabs" {
        f.push(t, result);
    } else {
        push_arithmetic(f, t, result);
    }
    Ok(())
}

fn binary_intrinsic(f: &mut Func<'_>, t: ValType, op: &str) -> Result<()> {
    let (a, b) = operands(f, t)?;
    let name = format!("llvm.{op}.{}", suffix(t));
    let ty = ty(t);
    f.declare(format!("declare {ty} @{name}({ty}, {ty})"));
    let result = f.value(format_args!("call {ty} @{name}({ty} {a}, {ty} {b})"));
    if op == "copysign" {
        f.push(t, result);
    } else {
        push_arithmetic(f, t, result);
    }
    Ok(())
}

fn push_arithmetic(f: &mut Func<'_>, t: ValType, result: String) {
    // Match the engine's canonical NaN for arithmetic, preserving bits on sign operations.
    if matches!(t, F32 | F64) {
        let float = ty(t);
        let nan = f.value(format_args!("fcmp uno {float} {result}, {result}"));
        let value = f.value(format_args!(
            "select i1 {nan}, {float} 0x7FF8000000000000, {float} {result}"
        ));
        f.push(t, value);
    } else {
        f.push(t, result);
    }
}

fn sign_extend(f: &mut Func<'_>, t: ValType, narrow: &str) -> Result<()> {
    let x = f.pop(t)?;
    let low = f.value(format_args!("trunc {} {x} to {narrow}", ty(t)));
    let result = f.value(format_args!("sext {narrow} {low} to {}", ty(t)));
    f.push(t, result);
    Ok(())
}

fn cast(f: &mut Func<'_>, from: ValType, to: ValType, op: &str) -> Result<()> {
    let x = f.pop(from)?;
    let result = f.value(format_args!("{op} {} {x} to {}", ty(from), ty(to)));
    if matches!(op, "fpext" | "fptrunc") {
        push_arithmetic(f, to, result);
    } else {
        f.push(to, result);
    }
    Ok(())
}

fn truncate(f: &mut Func<'_>, from: ValType, to: ValType, op: &str) -> Result<()> {
    let x = f.pop(from)?;
    let signed = op == "fptosi";
    let bits = if to == I32 { 32 } else { 64 };
    let high = (1_u128 << (bits - u32::from(signed))) as f64;
    // Only f64 -> i32 can represent signed values between MIN - 1 and MIN.
    let (cmp, low) = if !signed {
        ("ogt", -1.0)
    } else if from == F64 && to == I32 {
        ("ogt", -2_147_483_649.0)
    } else {
        ("oge", -high)
    };
    let float = ty(from);
    let lower = f.value(format_args!(
        "fcmp {cmp} {float} {x}, 0x{:016X}",
        low.to_bits()
    ));
    let upper = f.value(format_args!(
        "fcmp olt {float} {x}, 0x{:016X}",
        high.to_bits()
    ));
    let valid = f.value(format_args!("and i1 {lower}, {upper}"));
    f.guard(valid);
    let result = f.value(format_args!("{op} {float} {x} to {}", ty(to)));
    f.push(to, result);
    Ok(())
}

fn saturate(f: &mut Func<'_>, from: ValType, to: ValType, op: &str) -> Result<()> {
    let x = f.pop(from)?;
    let int = ty(to);
    let float = ty(from);
    let name = format!("llvm.{op}.sat.{int}.{}", suffix(from));
    f.declare(format!("declare {int} @{name}({float})"));
    let result = f.value(format_args!("call {int} @{name}({float} {x})"));
    f.push(to, result);
    Ok(())
}

#[cfg(test)]
mod tests;
