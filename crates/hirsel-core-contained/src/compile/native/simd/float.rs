use super::*;

fn arithmetic_result(f: &mut Func<'_>, k: Lane, v: String) {
    let n = k.count();
    let nan = literal(k.scalar(), (0..n).map(|_| "0x7FF8000000000000"));
    let mask = f.value(format_args!("fcmp uno {k} {v}, {v}"));
    let result = f.value(format_args!("select <{n} x i1> {mask}, {k} {nan}, {k} {v}"));
    k.push(f, result);
}

pub(super) fn float_unary(f: &mut Func<'_>, k: Lane, op: &str) -> Result<()> {
    let a = k.pop(f)?;
    let v = if op == "fneg" {
        f.value(format_args!("fneg {k} {a}"))
    } else {
        k.intrinsic(f, op, &a, None)
    };
    if matches!(op, "fneg" | "fabs") {
        k.push(f, v);
    } else {
        arithmetic_result(f, k, v);
    }
    Ok(())
}

pub(super) fn float_binary(f: &mut Func<'_>, k: Lane, op: &str) -> Result<()> {
    let (a, b) = k.pair(f)?;
    let v = if matches!(op, "minimum" | "maximum") {
        k.intrinsic(f, op, &a, Some(&b))
    } else {
        f.value(format_args!("{op} {k} {a}, {b}"))
    };
    arithmetic_result(f, k, v);
    Ok(())
}

pub(super) fn pseudo(f: &mut Func<'_>, k: Lane, pred: &str) -> Result<()> {
    let (a, b) = k.pair(f)?;
    // Equal or unordered lanes retain every bit of the left operand.
    let take_b = f.value(format_args!("fcmp {pred} {k} {a}, {b}"));
    let v = f.value(format_args!(
        "select <{} x i1> {take_b}, {k} {b}, {k} {a}",
        k.count()
    ));
    k.push(f, v);
    Ok(())
}

pub(super) fn trunc_sat(f: &mut Func<'_>, src: Lane, sign: Sign) -> Result<()> {
    let a = src.pop(f)?;
    let n = src.count();
    let op = match sign {
        Signed => "fptosi",
        Unsigned => "fptoui",
    };
    let name = format!("@llvm.{op}.sat.v{n}i32.{}", src.suffix());
    let t = format!("<{n} x i32>");
    f.declare(format!("declare {t} {name}({src})"));
    let v = f.value(format_args!("call {t} {name}({src} {a})"));
    let v = if src == F64 {
        shuffle(f, t, &v, "zeroinitializer", 0..4)
    } else {
        v
    };
    I32.push(f, v);
    Ok(())
}

pub(super) fn convert(f: &mut Func<'_>, src: Lane, dst: Lane, op: &str) -> Result<()> {
    let a = src.pop(f)?;
    let n = dst.count();
    let a = if src.count() != n {
        shuffle(f, src, &a, "zeroinitializer", 0..n)
    } else {
        a
    };
    let v = f.value(format_args!("{op} <{n} x {}> {a} to {dst}", src.scalar()));
    if src == F32 {
        arithmetic_result(f, dst, v);
    } else {
        dst.push(f, v);
    }
    Ok(())
}

pub(super) fn demote(f: &mut Func<'_>) -> Result<()> {
    let a = F64.pop(f)?;
    let half = "<2 x float>";
    let low = f.value(format_args!("fptrunc {F64} {a} to {half}"));
    let v = shuffle(f, half, &low, "zeroinitializer", 0..4);
    arithmetic_result(f, F32, v);
    Ok(())
}
