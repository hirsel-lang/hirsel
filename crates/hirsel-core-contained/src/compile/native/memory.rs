use super::*;

pub(super) fn emit(f: &mut Func<'_>, op: &Operator<'_>) -> Result<bool> {
    use Operator::*;
    use ValType::*;
    let load = match op {
        I32Load { memarg } => Some((memarg, I32, 4, false)),
        I64Load { memarg } => Some((memarg, I64, 8, false)),
        F32Load { memarg } => Some((memarg, F32, 4, false)),
        F64Load { memarg } => Some((memarg, F64, 8, false)),
        I32Load8S { memarg } => Some((memarg, I32, 1, true)),
        I32Load8U { memarg } => Some((memarg, I32, 1, false)),
        I32Load16S { memarg } => Some((memarg, I32, 2, true)),
        I32Load16U { memarg } => Some((memarg, I32, 2, false)),
        I64Load8S { memarg } => Some((memarg, I64, 1, true)),
        I64Load8U { memarg } => Some((memarg, I64, 1, false)),
        I64Load16S { memarg } => Some((memarg, I64, 2, true)),
        I64Load16U { memarg } => Some((memarg, I64, 2, false)),
        I64Load32S { memarg } => Some((memarg, I64, 4, true)),
        I64Load32U { memarg } => Some((memarg, I64, 4, false)),
        _ => None,
    };
    if let Some((arg, result, width, signed)) = load {
        let base = f.pop(I32)?;
        let p = address(f, base, arg.offset, width);
        let narrow = width < if result == I64 { 8 } else { 4 };
        let repr = if narrow {
            format!("i{}", width * 8)
        } else {
            ty(result).into()
        };
        let mut v = f.value(format!("load {repr}, ptr {p}, align 1"));
        if narrow {
            v = f.value(format!(
                "{} {repr} {v} to {}",
                if signed { "sext" } else { "zext" },
                ty(result)
            ));
        }
        f.push(result, v);
        return Ok(true);
    }
    let store = match op {
        I32Store { memarg } => Some((memarg, I32, 4)),
        I64Store { memarg } => Some((memarg, I64, 8)),
        F32Store { memarg } => Some((memarg, F32, 4)),
        F64Store { memarg } => Some((memarg, F64, 8)),
        I32Store8 { memarg } => Some((memarg, I32, 1)),
        I64Store8 { memarg } => Some((memarg, I64, 1)),
        I32Store16 { memarg } => Some((memarg, I32, 2)),
        I64Store16 { memarg } => Some((memarg, I64, 2)),
        I64Store32 { memarg } => Some((memarg, I64, 4)),
        _ => None,
    };
    if let Some((arg, t, width)) = store {
        let mut v = f.pop(t)?;
        let base = f.pop(I32)?;
        let p = address(f, base, arg.offset, width);
        let mut repr = ty(t).to_owned();
        if width < if t == I64 { 8 } else { 4 } {
            repr = format!("i{}", width * 8);
            v = f.value(format!("trunc {} {v} to {repr}", ty(t)));
        }
        writeln!(f.out, "  store {repr} {v}, ptr {p}, align 1").unwrap();
        return Ok(true);
    }
    match *op {
        GlobalGet { global_index } | GlobalSet { global_index } => {
            let t = f.module.globals[global_index as usize];
            let p = f.value(format!(
                "getelementptr i8, ptr %ctx, i64 {}",
                16 * u64::from(global_index)
            ));
            if matches!(op, GlobalGet { .. }) {
                let v = f.value(format!("load {}, ptr {p}, align 1", ty(t)));
                f.push(t, v);
            } else {
                let v = f.pop(t)?;
                writeln!(f.out, "  store {} {v}, ptr {p}, align 1", ty(t)).unwrap();
            }
        }
        MemorySize { .. } => f.push(I32, (f.module.memory_bytes >> 16).to_string()),
        MemoryFill { .. } | MemoryCopy { .. } => {
            let n = f.pop(I32)?;
            let len = f.value(format!("zext i32 {n} to i64"));
            let from = f.pop(I32)?;
            let to = f.pop(I32)?;
            let dst = region(f, &to, &len);
            if matches!(op, MemoryFill { .. }) {
                let byte = f.value(format!("trunc i32 {from} to i8"));
                f.declare("declare void @llvm.memset.p0.i64(ptr, i8, i64, i1 immarg)".into());
                writeln!(
                    f.out,
                    "  call void @llvm.memset.p0.i64(ptr {dst}, i8 {byte}, i64 {len}, i1 false)"
                )
                .unwrap();
            } else {
                let src = region(f, &from, &len);
                f.declare("declare void @llvm.memmove.p0.p0.i64(ptr, ptr, i64, i1 immarg)".into());
                writeln!(
                    f.out,
                    "  call void @llvm.memmove.p0.p0.i64(ptr {dst}, ptr {src}, i64 {len}, i1 false)"
                )
                .unwrap();
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn region(f: &mut Func<'_>, base: &str, len: &str) -> String {
    let start = f.value(format!("zext i32 {base} to i64"));
    let end = f.value(format!("add i64 {start}, {len}"));
    let valid = f.value(format!("icmp ule i64 {end}, {}", f.module.memory_bytes));
    f.guard(valid);
    f.value(format!("getelementptr i8, ptr %mem, i64 {start}"))
}
