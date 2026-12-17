//! An instance contains the translated globals, recursion counters, terminal
//! control projection, then the untouched fixed-offset Compute memory image.
use super::{Initial, Module, marker};
use std::fmt::Write;

fn constant(out: &mut String, name: &str, bytes: &[u8]) {
    write!(
        out,
        "@{name} = private unnamed_addr constant [{} x i8] c\"",
        bytes.len()
    )
    .unwrap();
    for b in bytes {
        write!(out, "\\{b:02x}").unwrap();
    }
    out.push_str("\"\n");
}

pub(super) fn emit(
    out: &mut String,
    m: &Module,
    init: &Initial<'_>,
    descriptor: &[u8],
    symbol: &str,
    private_memory: bool,
) {
    let poison = m.globals.len() * 16 + m.recursive.len() * 4;
    let terminal = poison + 4;
    let arena = (terminal + 40).next_multiple_of(16);
    let bytes = m.memory_bytes;
    let total = bytes + arena as u64;
    let base = m.funcs.len();
    let dl = descriptor.len();
    constant(out, "descriptor", descriptor);
    for (i, (_, data)) in init.data.iter().enumerate() {
        constant(out, &format!("data{i}"), data);
    }
    writeln!(out,r#"
declare void @llvm.experimental.stackmap(i64, i32, ...)
declare ptr @calloc(i64, i64)
declare void @free(ptr)
declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1 immarg)
%Api = type {{ i32, i32, i64, ptr, i64, ptr, ptr, ptr, ptr, ptr, ptr, ptr, ptr, ptr }}
@api = internal constant %Api {{ i32 2, i32 104, i64 {bytes}, ptr @descriptor, i64 {dl}, ptr @create, ptr @destroy, ptr @memory, ptr @control, ptr @begin, ptr @run, ptr @detail, ptr @release, ptr @close }}
define ptr @{symbol}() nounwind {{
  ret ptr @api
}}
define internal ptr @create() noinline nounwind {{"#).unwrap();
    marker(out, base);
    writeln!(
        out,
        r#"  %ctx = call ptr @calloc(i64 1, i64 {total})
  %failed = icmp eq ptr %ctx, null
  br i1 %failed, label %done, label %init
init:
  %mem = getelementptr i8, ptr %ctx, i64 {arena}
  %terminal = getelementptr i8, ptr %ctx, i64 {terminal}
  store i32 2, ptr %terminal
  %phase = getelementptr i8, ptr %terminal, i64 4
  store i32 4, ptr %phase"#
    )
    .unwrap();
    for (i, v) in init.globals.iter().enumerate() {
        writeln!(
            out,
            "  %g{i} = getelementptr i8, ptr %ctx, i64 {}\n  store i32 {v}, ptr %g{i}",
            16 * i
        )
        .unwrap();
    }
    for (i, (offset, data)) in init.data.iter().enumerate() {
        writeln!(out,"  %d{i} = getelementptr i8, ptr %mem, i64 {offset}\n  call void @llvm.memcpy.p0.p0.i64(ptr %d{i}, ptr @data{i}, i64 {}, i1 false)",data.len()).unwrap();
    }
    out.push_str("  br label %done\ndone:\n  ret ptr %ctx\n}\ndefine internal void @destroy(ptr %ctx) noinline nounwind {\n");
    marker(out, base + 1);
    // Volatile to keep the wipe observable even before free. Private bytes
    // may still occupy the arena when a machine is retired by an engine fault.
    if private_memory {
        writeln!(
            out,
            r#"  %present = icmp ne ptr %ctx, null
  br i1 %present, label %drop, label %done
drop:
  call void @llvm.memset.p0.i64(ptr %ctx, i8 0, i64 {total}, i1 true)
  br label %done
done:"#
        )
        .unwrap();
    }
    out.push_str("  call void @free(ptr %ctx)\n  ret void\n}\ndefine internal ptr @memory(ptr %ctx) noinline nounwind {\n");
    marker(out, base + 2);
    writeln!(
        out,
        "  %mem = getelementptr i8, ptr %ctx, i64 {arena}\n  ret ptr %mem\n}}"
    )
    .unwrap();
    for (i, name) in ["control", "begin", "run", "detail", "release", "close"]
        .iter()
        .copied()
        .enumerate()
    {
        let control = name == "control";
        let result = if control { "ptr" } else { "i32" };
        let params = match name {
            "begin" => ", i32 %entry, i32 %length, i64 %bytes, i64 %steps, i64 %lo, i64 %hi",
            "detail" => ", i32 %index",
            _ => "",
        };
        let function = init.exports[format!("hc_{name}").as_str()];
        writeln!(out,"define internal {result} @{name}(ptr %ctx{params}) noinline nounwind {{\n  %slot = alloca i32").unwrap();
        marker(out, base + i + 3);
        writeln!(
            out,
            r#"  %state = getelementptr i8, ptr %ctx, i64 {poison}
  %flag = load i32, ptr %state
  %ok = icmp eq i32 %flag, 0
  br i1 %ok, label %invoke, label %retired
invoke:
  %mem = getelementptr i8, ptr %ctx, i64 {arena}
  %status = call i32 @f{function}(ptr %ctx, ptr %mem{params}, ptr %slot)
  %success = icmp eq i32 %status, 0
  br i1 %success, label %return, label %fault
return:
  %value = load i32, ptr %slot"#
        )
        .unwrap();
        if control {
            writeln!(
                out,
                r#"  %off = zext i32 %value to i64
  %inrange = icmp ule i64 %off, {}
  %aligned = and i32 %value, 3
  %natural = icmp eq i32 %aligned, 0
  %valid = and i1 %inrange, %natural
  br i1 %valid, label %record, label %fault
record:
  %address = getelementptr i8, ptr %mem, i64 %off
  ret ptr %address
fault:
  store i32 1, ptr %state
  br label %retired
retired:
  %fallback = getelementptr i8, ptr %ctx, i64 {terminal}
  ret ptr %fallback
}}"#,
                bytes - 40
            )
            .unwrap();
        } else {
            out.push_str("  ret i32 %value\nfault:\n  store i32 1, ptr %state\n  ret i32 8\nretired:\n  ret i32 4\n}\n");
        }
    }
}
