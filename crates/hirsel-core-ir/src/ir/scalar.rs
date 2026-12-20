use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ReadMode {
    Bits,
    DescriptorCode,
    Take,
    PackEntry,
    LocatorAt,
    LocatorWidth,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum UnaryOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    BitAnd,
    BitOr,
    BitXor,
    Min,
    Max,
    MinNumber,
    MaxNumber,
    Rotl,
    MulHigh,
}
impl BinaryOp {
    pub fn can_fail(self, ty: Ty) -> bool {
        ty.int().is_some()
            && matches!(
                self,
                Self::Add | Self::Sub | Self::Mul | Self::Div | Self::Rem | Self::Shl | Self::Shr
            )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum CompareOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ConvertMode {
    Widen,
    Truncate,
    TryNarrow,
    FloatToInt,
    IntToFloat,
    Reinterpret,
    FloatResize,
    PtrToInt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ArithMode {
    Wrapping,
    Saturating,
    Checked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ArithOp {
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ScalarUnaryOp {
    Sqrt,
    Floor,
    Ceil,
    Trunc,
    Round,
    RoundEven,
    Abs,
    LeadingZeros,
    TrailingZeros,
    CountOnes,
    SwapBytes,
    ReverseBits,
}
impl ScalarUnaryOp {
    pub const fn is_float(self) -> bool {
        matches!(
            self,
            Self::Sqrt
                | Self::Floor
                | Self::Ceil
                | Self::Trunc
                | Self::Round
                | Self::RoundEven
                | Self::Abs
        )
    }
}
