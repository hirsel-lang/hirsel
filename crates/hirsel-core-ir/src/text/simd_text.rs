use super::*;

names!(SimdOp {
    WrappingAdd = "wrapping_add",
    WrappingSub = "wrapping_sub",
    SaturatingAdd = "saturating_add",
    SaturatingSub = "saturating_sub",
    Eq = "eq",
    Lt = "lt",
    Splat = "splat",
    From = "from",
    Swizzle = "swizzle",
    Cast = "cast",
    Any = "any",
    Bitmask = "bitmask",
    BitAnd = "bit_and",
    BitOr = "bit_or",
    BitXor = "bit_xor",
    BitNot = "bit_not",
    Shl = "shl",
    Shr = "shr",
    Lanes = "lanes",
    WrappingMul = "wrapping_mul",
    MaddI16 = "madd_i16",
    MulhiI16 = "mulhi_i16",
    FNeg = "neg",
    FAbs = "abs",
    FSqrt = "sqrt",
    IsNan = "is_nan",
    IsFinite = "is_finite",
    Sum = "sum",
    ReduceMin = "reduce_min",
    ReduceMax = "reduce_max",
    ToBits = "to_bits",
    FromBits = "from_bits",
    FWiden = "widen",
    FWidenLow = "widen_low",
    FWidenHigh = "widen_high",
    FNarrow = "narrow",
    FromInt = "from_int",
    FAdd = "add",
    FSub = "sub",
    FMul = "mul",
    FDiv = "div",
    MinNumber = "min",
    MaxNumber = "max",
    Ne = "ne",
    Le = "le",
    Gt = "gt",
    Ge = "ge",
    Dot = "dot",
    FNarrowPair = "narrow_pair",
    PackSaturating = "pack_saturating",
});

impl BodyParser {
    pub(super) fn parse_simd(&self, op: &str, result: ValueId, l: &mut Line) -> R<Inst> {
        let inst = if op == "simd" {
            let name = l.next()?;
            let op = SimdOp::from_name(name)
                .ok_or_else(|| format!("unknown vector operation `{name}`"))?;
            let first = l.value()?;
            let second = if op.binary() {
                l.expect(",")?;
                Some(l.value()?)
            } else {
                None
            };
            Inst::Simd {
                result,
                op,
                first,
                second,
                fail: l.fail()?,
            }
        } else if matches!(op, "simd_mul_add" | "simd_select" | "simd_shuffle") {
            let left = l.value()?;
            l.expect(",")?;
            let right = l.value()?;
            l.expect(",")?;
            if op == "simd_shuffle" {
                Inst::SimdShuffle {
                    result,
                    left,
                    right,
                    lanes: LaneMap::new(&l.seq("[", "]", |l| l.num())?)
                        .filter(|map| map.fits(self.types[result.index()].unwrap()))
                        .ok_or("invalid vector shuffle")?,
                }
            } else {
                let op = if op == "simd_select" {
                    SimdTernaryOp::Select
                } else {
                    SimdTernaryOp::FMulAdd
                };
                Inst::SimdTernary {
                    result,
                    op,
                    left,
                    right,
                    third: l.value()?,
                }
            }
        } else {
            let operand = l.value()?;
            l.expect(",")?;
            Inst::SimdExtract {
                result,
                operand,
                index: l.num()?,
            }
        };
        Ok(inst)
    }
}
