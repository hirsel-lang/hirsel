use super::*;
use wasmparser::MemArg;

#[derive(Clone, Copy)]
pub(super) enum Memory {
    Load,
    Store,
    Extend(Lane, Lane, Sign),
    Splat(Lane),
    Zero(Lane),
    LoadLane(Lane, u8),
    StoreLane(Lane, u8),
}

impl Memory {
    pub(super) fn decode(op: &Operator<'_>) -> Option<(Self, MemArg)> {
        use Memory::*;
        use Operator::*;
        Some(match *op {
            V128Load { memarg } => (Load, memarg),
            V128Store { memarg } => (Store, memarg),
            V128Load8x8S { memarg } => (Extend(I8, I16, Signed), memarg),
            V128Load8x8U { memarg } => (Extend(I8, I16, Unsigned), memarg),
            V128Load16x4S { memarg } => (Extend(I16, I32, Signed), memarg),
            V128Load16x4U { memarg } => (Extend(I16, I32, Unsigned), memarg),
            V128Load32x2S { memarg } => (Extend(I32, I64, Signed), memarg),
            V128Load32x2U { memarg } => (Extend(I32, I64, Unsigned), memarg),
            V128Load8Splat { memarg } => (Splat(I8), memarg),
            V128Load16Splat { memarg } => (Splat(I16), memarg),
            V128Load32Splat { memarg } => (Splat(I32), memarg),
            V128Load64Splat { memarg } => (Splat(I64), memarg),
            V128Load32Zero { memarg } => (Zero(I32), memarg),
            V128Load64Zero { memarg } => (Zero(I64), memarg),
            V128Load8Lane { memarg, lane } => (LoadLane(I8, lane), memarg),
            V128Load16Lane { memarg, lane } => (LoadLane(I16, lane), memarg),
            V128Load32Lane { memarg, lane } => (LoadLane(I32, lane), memarg),
            V128Load64Lane { memarg, lane } => (LoadLane(I64, lane), memarg),
            V128Store8Lane { memarg, lane } => (StoreLane(I8, lane), memarg),
            V128Store16Lane { memarg, lane } => (StoreLane(I16, lane), memarg),
            V128Store32Lane { memarg, lane } => (StoreLane(I32, lane), memarg),
            V128Store64Lane { memarg, lane } => (StoreLane(I64, lane), memarg),
            _ => return None,
        })
    }

    fn width(self) -> u64 {
        match self {
            Self::Load | Self::Store => 16,
            Self::Extend(..) => 8,
            Self::Splat(k) | Self::Zero(k) | Self::LoadLane(k, _) | Self::StoreLane(k, _) => {
                16 / u64::from(k.count())
            }
        }
    }

    pub(super) fn emit(self, f: &mut Func<'_>, arg: MemArg) -> Result<()> {
        if arg.memory != 0 {
            return Err("SIMD access requires the Compute memory".into());
        }
        let ptr = |f: &mut Func<'_>| -> Result<String> {
            let base = f.pop(ValType::I32)?;
            Ok(address(f, base, arg.offset, self.width()))
        };
        match self {
            Self::Load => {
                let p = ptr(f)?;
                let v = f.value(format_args!("load {I8}, ptr {p}, align 1"));
                I8.push(f, v);
            }
            Self::Store => {
                let v = I8.pop(f)?;
                let p = ptr(f)?;
                writeln!(f.out, "  store {I8} {v}, ptr {p}, align 1").unwrap();
            }
            Self::Extend(src, dst, sign) => {
                let p = ptr(f)?;
                let half = format!("<{} x {}>", dst.count(), src.scalar());
                let x = f.value(format_args!("load {half}, ptr {p}, align 1"));
                let v = f.value(format_args!("{} {half} {x} to {dst}", sign.extend()));
                dst.push(f, v);
            }
            Self::StoreLane(k, lane) => {
                let v = k.pop(f)?;
                let p = ptr(f)?;
                let x = f.value(format_args!("extractelement {k} {v}, i32 {lane}"));
                writeln!(f.out, "  store {} {x}, ptr {p}, align 1", k.scalar()).unwrap();
            }
            Self::Splat(k) | Self::Zero(k) | Self::LoadLane(k, _) => {
                let old = if let Self::LoadLane(_, lane) = self {
                    Some((k.pop(f)?, lane))
                } else {
                    None
                };
                let p = ptr(f)?;
                let x = f.value(format_args!("load {}, ptr {p}, align 1", k.scalar()));
                let v = if let Some((old, i)) = old {
                    k.insert(f, &old, &x, i)
                } else if matches!(self, Self::Zero(_)) {
                    k.insert(f, "zeroinitializer", &x, 0)
                } else {
                    k.broadcast(f, &x)
                };
                k.push(f, v);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wasmparser::{BinaryReader, OperatorsReader};

    #[test]
    fn exact_access_extent_for_unaligned_vector_memory() {
        // Opcodes 0..11 read or store whole vectors, extend, or splat.
        for (byte, width) in (0..=11)
            .zip([16, 8, 8, 8, 8, 8, 8, 1, 2, 4, 8, 16])
            .chain((84..=93).zip([1, 2, 4, 8, 1, 2, 4, 8, 4, 8]))
        {
            let bytes = [0xfd, byte, 0, 0xff, 0xff, 0xff, 0xff, 0x0f, 1];
            let mut reader = OperatorsReader::new(BinaryReader::new(&bytes, 0));
            let op = reader.read().unwrap();
            let (access, arg) = Memory::decode(&op).unwrap();
            assert_eq!(access.width(), width, "{op:?}");
            assert_eq!(arg.offset, u64::from(u32::MAX));
            assert_eq!(arg.align, 0);
            if (84..=91).contains(&byte) {
                assert!(matches!(
                    access,
                    Memory::LoadLane(_, 1) | Memory::StoreLane(_, 1)
                ));
            }
        }
    }
}
