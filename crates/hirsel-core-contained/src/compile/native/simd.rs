use super::{Func, Operator, Result, ValType, address};
use std::fmt::{self, Display, Write};

mod float;
mod integer;
mod memory;
use float::*;
use integer::*;
use memory::Memory;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lane {
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
}
use Lane::*;

#[derive(Clone, Copy)]
enum Sign {
    Signed,
    Unsigned,
}
use Sign::*;

impl Sign {
    fn extend(self) -> &'static str {
        match self {
            Signed => "sext",
            Unsigned => "zext",
        }
    }
}

impl Display for Lane {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "<{} x {}>", self.count(), self.scalar())
    }
}

impl Lane {
    fn count(self) -> u8 {
        match self {
            I8 => 16,
            I16 => 8,
            I32 | F32 => 4,
            I64 | F64 => 2,
        }
    }

    fn scalar(self) -> &'static str {
        match self {
            I8 => "i8",
            I16 => "i16",
            I32 => "i32",
            I64 => "i64",
            F32 => "float",
            F64 => "double",
        }
    }

    fn wasm(self) -> ValType {
        match self {
            I8 | I16 | I32 => ValType::I32,
            I64 => ValType::I64,
            F32 => ValType::F32,
            F64 => ValType::F64,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            I8 => "v16i8",
            I16 => "v8i16",
            I32 => "v4i32",
            I64 => "v2i64",
            F32 => "v4f32",
            F64 => "v2f64",
        }
    }

    fn pop(self, f: &mut Func<'_>) -> Result<String> {
        let v = f.pop(ValType::V128)?;
        Ok(if self == I8 {
            v
        } else {
            f.value(format_args!("bitcast {I8} {v} to {self}"))
        })
    }

    fn pair(self, f: &mut Func<'_>) -> Result<(String, String)> {
        let b = self.pop(f)?;
        Ok((self.pop(f)?, b))
    }

    fn push(self, f: &mut Func<'_>, v: String) {
        let bytes = if self == I8 {
            v
        } else {
            f.value(format_args!("bitcast {self} {v} to {I8}"))
        };
        f.push(ValType::V128, bytes);
    }

    fn resize_i32(self, f: &mut Func<'_>, x: String) -> String {
        match self {
            I8 | I16 => f.value(format_args!("trunc i32 {x} to {}", self.scalar())),
            I64 => f.value(format_args!("zext i32 {x} to i64")),
            _ => x,
        }
    }

    fn insert(self, f: &mut Func<'_>, v: &str, x: &str, lane: u8) -> String {
        f.value(format_args!(
            "insertelement {self} {v}, {} {x}, i32 {lane}",
            self.scalar()
        ))
    }

    fn broadcast(self, f: &mut Func<'_>, x: &str) -> String {
        let first = self.insert(f, "zeroinitializer", x, 0);
        f.value(format_args!(
            "shufflevector {self} {first}, {self} zeroinitializer, <{} x i32> zeroinitializer",
            self.count()
        ))
    }

    fn intrinsic(self, f: &mut Func<'_>, op: &str, a: &str, b: Option<&str>) -> String {
        let name = format!("@llvm.{op}.{}", self.suffix());
        if let Some(b) = b {
            f.declare(format!("declare {self} {name}({self}, {self})"));
            f.value(format_args!("call {self} {name}({self} {a}, {self} {b})"))
        } else {
            f.declare(format!("declare {self} {name}({self})"));
            f.value(format_args!("call {self} {name}({self} {a})"))
        }
    }
}

fn literal(t: &str, values: impl IntoIterator<Item = impl Display>) -> String {
    let mut out = String::from("<");
    for (i, v) in values.into_iter().enumerate() {
        if i != 0 {
            out.push_str(", ");
        }
        write!(out, "{t} {v}").unwrap();
    }
    out.push('>');
    out
}

fn shuffle(
    f: &mut Func<'_>,
    t: impl Display,
    a: &str,
    b: &str,
    indices: impl ExactSizeIterator<Item = u8>,
) -> String {
    let count = indices.len();
    let mask = literal("i32", indices);
    f.value(format_args!(
        "shufflevector {t} {a}, {t} {b}, <{count} x i32> {mask}"
    ))
}

fn extract(f: &mut Func<'_>, k: Lane, lane: u8, sign: Sign) -> Result<()> {
    let v = k.pop(f)?;
    let x = f.value(format_args!("extractelement {k} {v}, i32 {lane}"));
    let x = if matches!(k, I8 | I16) {
        f.value(format_args!("{} {} {x} to i32", sign.extend(), k.scalar()))
    } else {
        x
    };
    f.push(k.wasm(), x);
    Ok(())
}

fn fill(f: &mut Func<'_>, k: Lane, lane: Option<u8>) -> Result<()> {
    let x = f.pop(k.wasm())?;
    let x = if matches!(k, I8 | I16) {
        k.resize_i32(f, x)
    } else {
        x
    };
    let v = if let Some(i) = lane {
        let v = k.pop(f)?;
        k.insert(f, &v, &x, i)
    } else {
        k.broadcast(f, &x)
    };
    k.push(f, v);
    Ok(())
}

fn swizzle(f: &mut Func<'_>) -> Result<()> {
    let (a, indices) = I8.pair(f)?;
    let mut v = "zeroinitializer".to_owned();
    for i in 0..16 {
        let idx = f.value(format_args!("extractelement {I8} {indices}, i32 {i}"));
        let valid = f.value(format_args!("icmp ult i8 {idx}, 16"));
        // Mask before extraction so even discarded lanes have defined values.
        let safe = f.value(format_args!("and i8 {idx}, 15"));
        let x = f.value(format_args!("extractelement {I8} {a}, i8 {safe}"));
        let x = f.value(format_args!("select i1 {valid}, i8 {x}, i8 0"));
        v = I8.insert(f, &v, &x, i);
    }
    I8.push(f, v);
    Ok(())
}

fn compare(f: &mut Func<'_>, k: Lane, op: &str) -> Result<()> {
    let (a, b) = k.pair(f)?;
    let mask = f.value(format_args!("{op} {k} {a}, {b}"));
    let int = match k {
        F32 => I32,
        F64 => I64,
        _ => k,
    };
    let v = f.value(format_args!("sext <{} x i1> {mask} to {int}", k.count()));
    int.push(f, v);
    Ok(())
}

pub(super) fn emit(f: &mut Func<'_>, op: &Operator<'_>) -> Result<bool> {
    use Operator::*;
    match op {
        V128Const { value } => I8.push(f, literal("i8", value.bytes())),
        I8x16Shuffle { lanes } => {
            let (a, b) = I8.pair(f)?;
            let v = shuffle(f, I8, &a, &b, lanes.iter().copied());
            I8.push(f, v);
        }
        I8x16Swizzle => swizzle(f)?,
        I8x16ExtractLaneS { lane } => extract(f, I8, *lane, Signed)?,
        I8x16ExtractLaneU { lane } => extract(f, I8, *lane, Unsigned)?,
        I16x8ExtractLaneS { lane } => extract(f, I16, *lane, Signed)?,
        I16x8ExtractLaneU { lane } => extract(f, I16, *lane, Unsigned)?,
        I32x4ExtractLane { lane } => extract(f, I32, *lane, Signed)?,
        I64x2ExtractLane { lane } => extract(f, I64, *lane, Signed)?,
        F32x4ExtractLane { lane } => extract(f, F32, *lane, Signed)?,
        F64x2ExtractLane { lane } => extract(f, F64, *lane, Signed)?,
        I8x16ReplaceLane { lane } => fill(f, I8, Some(*lane))?,
        I16x8ReplaceLane { lane } => fill(f, I16, Some(*lane))?,
        I32x4ReplaceLane { lane } => fill(f, I32, Some(*lane))?,
        I64x2ReplaceLane { lane } => fill(f, I64, Some(*lane))?,
        F32x4ReplaceLane { lane } => fill(f, F32, Some(*lane))?,
        F64x2ReplaceLane { lane } => fill(f, F64, Some(*lane))?,
        I8x16Splat => fill(f, I8, None)?,
        I16x8Splat => fill(f, I16, None)?,
        I32x4Splat => fill(f, I32, None)?,
        I64x2Splat => fill(f, I64, None)?,
        F32x4Splat => fill(f, F32, None)?,
        F64x2Splat => fill(f, F64, None)?,
        I8x16Eq => compare(f, I8, "icmp eq")?,
        I8x16Ne => compare(f, I8, "icmp ne")?,
        I8x16LtS => compare(f, I8, "icmp slt")?,
        I8x16LtU => compare(f, I8, "icmp ult")?,
        I8x16GtS => compare(f, I8, "icmp sgt")?,
        I8x16GtU => compare(f, I8, "icmp ugt")?,
        I8x16LeS => compare(f, I8, "icmp sle")?,
        I8x16LeU => compare(f, I8, "icmp ule")?,
        I8x16GeS => compare(f, I8, "icmp sge")?,
        I8x16GeU => compare(f, I8, "icmp uge")?,
        I16x8Eq => compare(f, I16, "icmp eq")?,
        I16x8Ne => compare(f, I16, "icmp ne")?,
        I16x8LtS => compare(f, I16, "icmp slt")?,
        I16x8LtU => compare(f, I16, "icmp ult")?,
        I16x8GtS => compare(f, I16, "icmp sgt")?,
        I16x8GtU => compare(f, I16, "icmp ugt")?,
        I16x8LeS => compare(f, I16, "icmp sle")?,
        I16x8LeU => compare(f, I16, "icmp ule")?,
        I16x8GeS => compare(f, I16, "icmp sge")?,
        I16x8GeU => compare(f, I16, "icmp uge")?,
        I32x4Eq => compare(f, I32, "icmp eq")?,
        I32x4Ne => compare(f, I32, "icmp ne")?,
        I32x4LtS => compare(f, I32, "icmp slt")?,
        I32x4LtU => compare(f, I32, "icmp ult")?,
        I32x4GtS => compare(f, I32, "icmp sgt")?,
        I32x4GtU => compare(f, I32, "icmp ugt")?,
        I32x4LeS => compare(f, I32, "icmp sle")?,
        I32x4LeU => compare(f, I32, "icmp ule")?,
        I32x4GeS => compare(f, I32, "icmp sge")?,
        I32x4GeU => compare(f, I32, "icmp uge")?,
        I64x2Eq => compare(f, I64, "icmp eq")?,
        I64x2Ne => compare(f, I64, "icmp ne")?,
        I64x2LtS => compare(f, I64, "icmp slt")?,
        I64x2GtS => compare(f, I64, "icmp sgt")?,
        I64x2LeS => compare(f, I64, "icmp sle")?,
        I64x2GeS => compare(f, I64, "icmp sge")?,
        F32x4Eq => compare(f, F32, "fcmp oeq")?,
        F32x4Ne => compare(f, F32, "fcmp une")?,
        F32x4Lt => compare(f, F32, "fcmp olt")?,
        F32x4Gt => compare(f, F32, "fcmp ogt")?,
        F32x4Le => compare(f, F32, "fcmp ole")?,
        F32x4Ge => compare(f, F32, "fcmp oge")?,
        F64x2Eq => compare(f, F64, "fcmp oeq")?,
        F64x2Ne => compare(f, F64, "fcmp une")?,
        F64x2Lt => compare(f, F64, "fcmp olt")?,
        F64x2Gt => compare(f, F64, "fcmp ogt")?,
        F64x2Le => compare(f, F64, "fcmp ole")?,
        F64x2Ge => compare(f, F64, "fcmp oge")?,
        V128Not => invert(f, false)?,
        V128And => binary(f, I8, "and")?,
        V128AndNot => invert(f, true)?,
        V128Or => binary(f, I8, "or")?,
        V128Xor => binary(f, I8, "xor")?,
        V128Bitselect => bitselect(f)?,
        V128AnyTrue => any_true(f)?,
        I8x16Abs => neg(f, I8, true)?,
        I8x16Neg => neg(f, I8, false)?,
        I8x16Popcnt => popcnt(f)?,
        I8x16AllTrue => mask(f, I8, true)?,
        I8x16Bitmask => mask(f, I8, false)?,
        I8x16NarrowI16x8S => narrow(f, I16, I8, Signed)?,
        I8x16NarrowI16x8U => narrow(f, I16, I8, Unsigned)?,
        I8x16Shl => shift(f, I8, "shl")?,
        I8x16ShrS => shift(f, I8, "ashr")?,
        I8x16ShrU => shift(f, I8, "lshr")?,
        I8x16Add => binary(f, I8, "add")?,
        I8x16AddSatS => int_intrinsic(f, I8, "sadd.sat")?,
        I8x16AddSatU => int_intrinsic(f, I8, "uadd.sat")?,
        I8x16Sub => binary(f, I8, "sub")?,
        I8x16SubSatS => int_intrinsic(f, I8, "ssub.sat")?,
        I8x16SubSatU => int_intrinsic(f, I8, "usub.sat")?,
        I8x16MinS => int_intrinsic(f, I8, "smin")?,
        I8x16MinU => int_intrinsic(f, I8, "umin")?,
        I8x16MaxS => int_intrinsic(f, I8, "smax")?,
        I8x16MaxU => int_intrinsic(f, I8, "umax")?,
        I8x16AvgrU => average(f, I8)?,
        I16x8ExtAddPairwiseI8x16S => pairwise(f, I8, I16, Signed, false)?,
        I16x8ExtAddPairwiseI8x16U => pairwise(f, I8, I16, Unsigned, false)?,
        I16x8Abs => neg(f, I16, true)?,
        I16x8Neg => neg(f, I16, false)?,
        I16x8Q15MulrSatS => q15(f)?,
        I16x8AllTrue => mask(f, I16, true)?,
        I16x8Bitmask => mask(f, I16, false)?,
        I16x8NarrowI32x4S => narrow(f, I32, I16, Signed)?,
        I16x8NarrowI32x4U => narrow(f, I32, I16, Unsigned)?,
        I16x8ExtendLowI8x16S => extend(f, I8, I16, Low, Signed)?,
        I16x8ExtendHighI8x16S => extend(f, I8, I16, High, Signed)?,
        I16x8ExtendLowI8x16U => extend(f, I8, I16, Low, Unsigned)?,
        I16x8ExtendHighI8x16U => extend(f, I8, I16, High, Unsigned)?,
        I16x8Shl => shift(f, I16, "shl")?,
        I16x8ShrS => shift(f, I16, "ashr")?,
        I16x8ShrU => shift(f, I16, "lshr")?,
        I16x8Add => binary(f, I16, "add")?,
        I16x8AddSatS => int_intrinsic(f, I16, "sadd.sat")?,
        I16x8AddSatU => int_intrinsic(f, I16, "uadd.sat")?,
        I16x8Sub => binary(f, I16, "sub")?,
        I16x8SubSatS => int_intrinsic(f, I16, "ssub.sat")?,
        I16x8SubSatU => int_intrinsic(f, I16, "usub.sat")?,
        I16x8Mul => binary(f, I16, "mul")?,
        I16x8MinS => int_intrinsic(f, I16, "smin")?,
        I16x8MinU => int_intrinsic(f, I16, "umin")?,
        I16x8MaxS => int_intrinsic(f, I16, "smax")?,
        I16x8MaxU => int_intrinsic(f, I16, "umax")?,
        I16x8AvgrU => average(f, I16)?,
        I16x8ExtMulLowI8x16S => ext_mul(f, I8, I16, Low, Signed)?,
        I16x8ExtMulHighI8x16S => ext_mul(f, I8, I16, High, Signed)?,
        I16x8ExtMulLowI8x16U => ext_mul(f, I8, I16, Low, Unsigned)?,
        I16x8ExtMulHighI8x16U => ext_mul(f, I8, I16, High, Unsigned)?,
        I32x4ExtAddPairwiseI16x8S => pairwise(f, I16, I32, Signed, false)?,
        I32x4ExtAddPairwiseI16x8U => pairwise(f, I16, I32, Unsigned, false)?,
        I32x4Abs => neg(f, I32, true)?,
        I32x4Neg => neg(f, I32, false)?,
        I32x4AllTrue => mask(f, I32, true)?,
        I32x4Bitmask => mask(f, I32, false)?,
        I32x4ExtendLowI16x8S => extend(f, I16, I32, Low, Signed)?,
        I32x4ExtendHighI16x8S => extend(f, I16, I32, High, Signed)?,
        I32x4ExtendLowI16x8U => extend(f, I16, I32, Low, Unsigned)?,
        I32x4ExtendHighI16x8U => extend(f, I16, I32, High, Unsigned)?,
        I32x4Shl => shift(f, I32, "shl")?,
        I32x4ShrS => shift(f, I32, "ashr")?,
        I32x4ShrU => shift(f, I32, "lshr")?,
        I32x4Add => binary(f, I32, "add")?,
        I32x4Sub => binary(f, I32, "sub")?,
        I32x4Mul => binary(f, I32, "mul")?,
        I32x4MinS => int_intrinsic(f, I32, "smin")?,
        I32x4MinU => int_intrinsic(f, I32, "umin")?,
        I32x4MaxS => int_intrinsic(f, I32, "smax")?,
        I32x4MaxU => int_intrinsic(f, I32, "umax")?,
        I32x4DotI16x8S => pairwise(f, I16, I32, Signed, true)?,
        I32x4ExtMulLowI16x8S => ext_mul(f, I16, I32, Low, Signed)?,
        I32x4ExtMulHighI16x8S => ext_mul(f, I16, I32, High, Signed)?,
        I32x4ExtMulLowI16x8U => ext_mul(f, I16, I32, Low, Unsigned)?,
        I32x4ExtMulHighI16x8U => ext_mul(f, I16, I32, High, Unsigned)?,
        I64x2Abs => neg(f, I64, true)?,
        I64x2Neg => neg(f, I64, false)?,
        I64x2AllTrue => mask(f, I64, true)?,
        I64x2Bitmask => mask(f, I64, false)?,
        I64x2ExtendLowI32x4S => extend(f, I32, I64, Low, Signed)?,
        I64x2ExtendHighI32x4S => extend(f, I32, I64, High, Signed)?,
        I64x2ExtendLowI32x4U => extend(f, I32, I64, Low, Unsigned)?,
        I64x2ExtendHighI32x4U => extend(f, I32, I64, High, Unsigned)?,
        I64x2Shl => shift(f, I64, "shl")?,
        I64x2ShrS => shift(f, I64, "ashr")?,
        I64x2ShrU => shift(f, I64, "lshr")?,
        I64x2Add => binary(f, I64, "add")?,
        I64x2Sub => binary(f, I64, "sub")?,
        I64x2Mul => binary(f, I64, "mul")?,
        I64x2ExtMulLowI32x4S => ext_mul(f, I32, I64, Low, Signed)?,
        I64x2ExtMulHighI32x4S => ext_mul(f, I32, I64, High, Signed)?,
        I64x2ExtMulLowI32x4U => ext_mul(f, I32, I64, Low, Unsigned)?,
        I64x2ExtMulHighI32x4U => ext_mul(f, I32, I64, High, Unsigned)?,
        F32x4Ceil => float_unary(f, F32, "ceil")?,
        F32x4Floor => float_unary(f, F32, "floor")?,
        F32x4Trunc => float_unary(f, F32, "trunc")?,
        F32x4Nearest => float_unary(f, F32, "roundeven")?,
        F32x4Abs => float_unary(f, F32, "fabs")?,
        F32x4Neg => float_unary(f, F32, "fneg")?,
        F32x4Sqrt => float_unary(f, F32, "sqrt")?,
        F32x4Add => float_binary(f, F32, "fadd")?,
        F32x4Sub => float_binary(f, F32, "fsub")?,
        F32x4Mul => float_binary(f, F32, "fmul")?,
        F32x4Div => float_binary(f, F32, "fdiv")?,
        F32x4Min => float_binary(f, F32, "minimum")?,
        F32x4Max => float_binary(f, F32, "maximum")?,
        F32x4PMin => pseudo(f, F32, "ogt")?,
        F32x4PMax => pseudo(f, F32, "olt")?,
        F64x2Ceil => float_unary(f, F64, "ceil")?,
        F64x2Floor => float_unary(f, F64, "floor")?,
        F64x2Trunc => float_unary(f, F64, "trunc")?,
        F64x2Nearest => float_unary(f, F64, "roundeven")?,
        F64x2Abs => float_unary(f, F64, "fabs")?,
        F64x2Neg => float_unary(f, F64, "fneg")?,
        F64x2Sqrt => float_unary(f, F64, "sqrt")?,
        F64x2Add => float_binary(f, F64, "fadd")?,
        F64x2Sub => float_binary(f, F64, "fsub")?,
        F64x2Mul => float_binary(f, F64, "fmul")?,
        F64x2Div => float_binary(f, F64, "fdiv")?,
        F64x2Min => float_binary(f, F64, "minimum")?,
        F64x2Max => float_binary(f, F64, "maximum")?,
        F64x2PMin => pseudo(f, F64, "ogt")?,
        F64x2PMax => pseudo(f, F64, "olt")?,
        I32x4TruncSatF32x4S => trunc_sat(f, F32, Signed)?,
        I32x4TruncSatF32x4U => trunc_sat(f, F32, Unsigned)?,
        I32x4TruncSatF64x2SZero => trunc_sat(f, F64, Signed)?,
        I32x4TruncSatF64x2UZero => trunc_sat(f, F64, Unsigned)?,
        F32x4ConvertI32x4S => convert(f, I32, F32, "sitofp")?,
        F32x4ConvertI32x4U => convert(f, I32, F32, "uitofp")?,
        F64x2ConvertLowI32x4S => convert(f, I32, F64, "sitofp")?,
        F64x2ConvertLowI32x4U => convert(f, I32, F64, "uitofp")?,
        F32x4DemoteF64x2Zero => demote(f)?,
        F64x2PromoteLowF32x4 => convert(f, F32, F64, "fpext")?,
        _ => {
            let Some((access, arg)) = Memory::decode(op) else {
                return Ok(false);
            };
            access.emit(f, arg)?;
        }
    }
    Ok(true)
}
