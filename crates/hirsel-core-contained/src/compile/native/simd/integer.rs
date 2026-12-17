use super::*;

pub(super) fn binary(f: &mut Func<'_>, k: Lane, op: &str) -> Result<()> {
    let (a, b) = k.pair(f)?;
    let v = f.value(format_args!("{op} {k} {a}, {b}"));
    k.push(f, v);
    Ok(())
}

pub(super) fn int_intrinsic(f: &mut Func<'_>, k: Lane, name: &str) -> Result<()> {
    let (a, b) = k.pair(f)?;
    let v = k.intrinsic(f, name, &a, Some(&b));
    k.push(f, v);
    Ok(())
}

pub(super) fn neg(f: &mut Func<'_>, k: Lane, abs: bool) -> Result<()> {
    let a = k.pop(f)?;
    let n = f.value(format_args!("sub {k} zeroinitializer, {a}"));
    let v = if abs {
        k.intrinsic(f, "smax", &a, Some(&n))
    } else {
        n
    };
    k.push(f, v);
    Ok(())
}

pub(super) fn popcnt(f: &mut Func<'_>) -> Result<()> {
    let a = I8.pop(f)?;
    let v = I8.intrinsic(f, "ctpop", &a, None);
    I8.push(f, v);
    Ok(())
}

pub(super) fn invert(f: &mut Func<'_>, and: bool) -> Result<()> {
    let b = I8.pop(f)?;
    let ones = literal("i8", [-1; 16]);
    let v = f.value(format_args!("xor {I8} {b}, {ones}"));
    let v = if and {
        let a = I8.pop(f)?;
        f.value(format_args!("and {I8} {a}, {v}"))
    } else {
        v
    };
    I8.push(f, v);
    Ok(())
}

pub(super) fn bitselect(f: &mut Func<'_>) -> Result<()> {
    let mask = I8.pop(f)?;
    let (a, b) = I8.pair(f)?;
    let diff = f.value(format_args!("xor {I8} {a}, {b}"));
    let change = f.value(format_args!("and {I8} {diff}, {mask}"));
    let v = f.value(format_args!("xor {I8} {b}, {change}"));
    I8.push(f, v);
    Ok(())
}

pub(super) fn any_true(f: &mut Func<'_>) -> Result<()> {
    let a = I8.pop(f)?;
    let bits = f.value(format_args!("bitcast {I8} {a} to i128"));
    let set = f.value(format_args!("icmp ne i128 {bits}, 0"));
    let v = f.value(format_args!("zext i1 {set} to i32"));
    f.push(ValType::I32, v);
    Ok(())
}

pub(super) fn mask(f: &mut Func<'_>, k: Lane, all_true: bool) -> Result<()> {
    let a = k.pop(f)?;
    let n = k.count();
    let pred = if all_true { "ne" } else { "slt" };
    let flags = f.value(format_args!("icmp {pred} {k} {a}, zeroinitializer"));
    // On the little-endian Compute targets lane zero becomes bit zero.
    let bits = f.value(format_args!("bitcast <{n} x i1> {flags} to i{n}"));
    let v = if all_true {
        let all = f.value(format_args!("icmp eq i{n} {bits}, -1"));
        f.value(format_args!("zext i1 {all} to i32"))
    } else {
        f.value(format_args!("zext i{n} {bits} to i32"))
    };
    f.push(ValType::I32, v);
    Ok(())
}

pub(super) fn shift(f: &mut Func<'_>, k: Lane, op: &str) -> Result<()> {
    let count = f.pop(ValType::I32)?;
    let a = k.pop(f)?;
    let mask = 128 / k.count() - 1;
    let count = f.value(format_args!("and i32 {count}, {mask}"));
    let count = k.resize_i32(f, count);
    let b = k.broadcast(f, &count);
    let v = f.value(format_args!("{op} {k} {a}, {b}"));
    k.push(f, v);
    Ok(())
}

pub(super) fn average(f: &mut Func<'_>, k: Lane) -> Result<()> {
    let (a, b) = k.pair(f)?;
    let union = f.value(format_args!("or {k} {a}, {b}"));
    let diff = f.value(format_args!("xor {k} {a}, {b}"));
    let ones = literal(k.scalar(), (0..k.count()).map(|_| 1));
    let half = f.value(format_args!("lshr {k} {diff}, {ones}"));
    let v = f.value(format_args!("sub {k} {union}, {half}"));
    k.push(f, v);
    Ok(())
}

fn bounds(dst: Lane, sign: Sign) -> (i32, i32) {
    let bits = 128 / dst.count();
    match sign {
        Signed => (-(1 << (bits - 1)), (1 << (bits - 1)) - 1),
        Unsigned => (0, (1 << bits) - 1),
    }
}

pub(super) fn narrow(f: &mut Func<'_>, src: Lane, dst: Lane, sign: Sign) -> Result<()> {
    let (a, b) = src.pair(f)?;
    let (lo, hi) = bounds(dst, sign);
    let lo = literal(src.scalar(), (0..src.count()).map(|_| lo));
    let hi = literal(src.scalar(), (0..src.count()).map(|_| hi));
    let half = format!("<{} x {}>", src.count(), dst.scalar());
    let mut clamp = |x: &str| {
        // Both forms interpret the wide input as signed.
        let x = src.intrinsic(f, "smax", x, Some(&lo));
        let x = src.intrinsic(f, "smin", &x, Some(&hi));
        f.value(format_args!("trunc {src} {x} to {half}"))
    };
    let a = clamp(&a);
    let b = clamp(&b);
    let v = shuffle(f, half, &a, &b, 0..dst.count());
    dst.push(f, v);
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum Part {
    Low,
    High,
    Even,
    Odd,
}
pub(super) use Part::*;

impl Part {
    fn indices(self, n: u8) -> impl ExactSizeIterator<Item = u8> {
        (0..n).map(move |i| match self {
            Low => i,
            High => i + n,
            Even => 2 * i,
            Odd => 2 * i + 1,
        })
    }
}

fn widen(f: &mut Func<'_>, src: Lane, dst: Lane, x: &str, part: Part, sign: Sign) -> String {
    let n = dst.count();
    let a = shuffle(f, src, x, "zeroinitializer", part.indices(n));
    f.value(format_args!(
        "{} <{n} x {}> {a} to {dst}",
        sign.extend(),
        src.scalar()
    ))
}

pub(super) fn extend(f: &mut Func<'_>, src: Lane, dst: Lane, part: Part, sign: Sign) -> Result<()> {
    let a = src.pop(f)?;
    let v = widen(f, src, dst, &a, part, sign);
    dst.push(f, v);
    Ok(())
}

pub(super) fn ext_mul(
    f: &mut Func<'_>,
    src: Lane,
    dst: Lane,
    part: Part,
    sign: Sign,
) -> Result<()> {
    let (a, b) = src.pair(f)?;
    let a = widen(f, src, dst, &a, part, sign);
    let b = widen(f, src, dst, &b, part, sign);
    let v = f.value(format_args!("mul {dst} {a}, {b}"));
    dst.push(f, v);
    Ok(())
}

pub(super) fn pairwise(
    f: &mut Func<'_>,
    src: Lane,
    dst: Lane,
    sign: Sign,
    dot: bool,
) -> Result<()> {
    let b = if dot { Some(src.pop(f)?) } else { None };
    let a = src.pop(f)?;
    let mut terms = |part| {
        let x = widen(f, src, dst, &a, part, sign);
        if let Some(b) = &b {
            let y = widen(f, src, dst, b, part, sign);
            f.value(format_args!("mul {dst} {x}, {y}"))
        } else {
            x
        }
    };
    let even = terms(Even);
    let odd = terms(Odd);
    let sum = f.value(format_args!("add {dst} {even}, {odd}"));
    dst.push(f, sum);
    Ok(())
}

pub(super) fn q15(f: &mut Func<'_>) -> Result<()> {
    let (a, b) = I16.pair(f)?;
    let wide = "<8 x i32>";
    let a = f.value(format_args!("sext {I16} {a} to {wide}"));
    let b = f.value(format_args!("sext {I16} {b} to {wide}"));
    let p = f.value(format_args!("mul {wide} {a}, {b}"));
    let biased = f.value(format_args!(
        "add {wide} {p}, {}",
        literal("i32", [16384; 8])
    ));
    let q = f.value(format_args!(
        "ashr {wide} {biased}, {}",
        literal("i32", [15; 8])
    ));
    // Only (-1) * (-1) overflows the signed Q15 range.
    let overflow = f.value(format_args!(
        "icmp eq {wide} {q}, {}",
        literal("i32", [32768; 8])
    ));
    let v = f.value(format_args!("trunc {wide} {q} to {I16}"));
    let v = f.value(format_args!(
        "select <8 x i1> {overflow}, {I16} {}, {I16} {v}",
        literal("i16", [32767; 8])
    ));
    I16.push(f, v);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widening_selects_halves_or_adjacent_pairs() {
        assert!(Low.indices(2).eq([0, 1]));
        assert!(High.indices(2).eq([2, 3]));
        assert!(High.indices(4).eq([4, 5, 6, 7]));
        assert!(High.indices(8).eq([8, 9, 10, 11, 12, 13, 14, 15]));
        assert!(
            Even.indices(4)
                .zip(Odd.indices(4))
                .eq([(0, 1), (2, 3), (4, 5), (6, 7)])
        );
        assert!(Even.indices(8).eq([0, 2, 4, 6, 8, 10, 12, 14]));
        assert!(Odd.indices(8).eq([1, 3, 5, 7, 9, 11, 13, 15]));
    }

    #[test]
    fn narrowing_clamps_at_destination_limits() {
        assert_eq!(bounds(I8, Signed), (-128, 127));
        assert_eq!(bounds(I8, Unsigned), (0, 255));
        assert_eq!(bounds(I16, Signed), (-32768, 32767));
        assert_eq!(bounds(I16, Unsigned), (0, 65535));
    }
}
