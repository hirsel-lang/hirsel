use super::*;

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Void => f.write_str("void"),
            Self::Int(bits) => write!(f, "i{bits}"),
            Self::Float => f.write_str("float"),
            Self::Double => f.write_str("double"),
            Self::Ptr => f.write_str("ptr"),
            Self::Metadata => f.write_str("metadata"),
            Self::Array(count, element) => write!(f, "[{count} x {element}]"),
            Self::Vector(count, element) => write!(f, "<{count} x {element}>"),
            Self::Struct(fields, packed) => {
                if *packed {
                    f.write_char('<')?;
                }
                f.write_str("{ ")?;
                for (i, field) in fields.iter().enumerate() {
                    if i != 0 {
                        f.write_str(", ")?;
                    }
                    field.fmt(f)?;
                }
                f.write_str(" }")?;
                if *packed {
                    f.write_char('>')?;
                }
                Ok(())
            }
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Local(name) => name.fmt(f),
            Self::Int(n) => n.fmt(f),
            Self::Bool(value) => value.fmt(f),
            Self::Null => f.write_str("null"),
            Self::Poison => f.write_str("poison"),
            Self::Zero => f.write_str("zeroinitializer"),
            Self::Global(name) => write_global(f, name),
            Self::Bitcast { from, bits, to } => write!(f, "bitcast ({from} {bits} to {to})"),
            Self::IntToPtr(bits) => write!(f, "inttoptr (i64 {bits} to ptr)"),
            Self::PtrToInt(name) => {
                f.write_str("ptrtoint (ptr ")?;
                write_global(f, name)?;
                f.write_str(" to i64)")
            }
            Self::Difference(left, right) => {
                f.write_str("sub (i64 ptrtoint (ptr ")?;
                write_global(f, left)?;
                f.write_str(" to i64), i64 ptrtoint (ptr ")?;
                write_global(f, right)?;
                f.write_str(" to i64))")
            }
            Self::Add(left, right) => write!(f, "add (i64 {left}, i64 {right})"),
            Self::Struct { packed, fields } => {
                if *packed {
                    f.write_char('<')?;
                }
                f.write_str("{ ")?;
                for (i, (ty, value)) in fields.iter().enumerate() {
                    if i != 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{ty} {value}")?;
                }
                f.write_str(" }")?;
                if *packed {
                    f.write_char('>')?;
                }
                Ok(())
            }
            Self::Bytes(bytes) => {
                f.write_str("c\"")?;
                for b in bytes {
                    write!(f, "\\{b:02X}")?;
                }
                f.write_char('"')
            }
            Self::RegisterName(name) => write!(f, "!{{!\"{name}\"}}"),
            Self::InlineAsm(text, constraints, side_effects) => {
                let effect = if *side_effects { " sideeffect" } else { "" };
                write!(f, "asm{effect} \"{text}\", \"{constraints}\"")
            }
            Self::Metadata(ids) => {
                f.write_str("!{")?;
                list(f, ids)?;
                f.write_char('}')
            }
        }
    }
}
