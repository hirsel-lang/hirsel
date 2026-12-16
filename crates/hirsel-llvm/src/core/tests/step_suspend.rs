use super::super::*;

#[test]
fn arc_hooks_and_suspending_storage_flush_and_reload_step_counter() {
    let module = text::parse(
        r#"core v1
type t0 = own "Leaf" { x: u64 }
type t1 = own "ArcBox" { r: arc t0 }
type t2 = own "RcOfArc" { r: rc t1 }
type t3 = own "Buf" { items: seq u8 }
sig g0 = (u64) -> (bool)
sig g1 = (borrow mut p0) -> (bool)
pointee p0 = node arc t0
pointee p1 = node rc t1
pointee p2 = storage seq u8
inst n0 = tests@0/arc_step_reload/main [] []
inst n1 = tests@0/arc_step_reload/unwrap_helper [] []
fn f0 = n0 g0 {
  slot s0 = t1
  slot s1 = t2
  slot s2 = t3
  addr a0 = s0 field 0 : ptr p0
  addr a1 = s0 : t1
  addr a2 = s1 field 0 : ptr p1
  addr a3 = s1 : t2
  addr a4 = s2 : t3
b0(v0: u64):
  live s0
  live s1
  live s2
  address a0
  address a1
  address a2
  address a3
  address a4
  step
  v1: bool, v2: u64 = limit_enter v0
  branch v1, b1, b9
b1:
  v3: u64 = const 16
  v4: ptr p0, v5: u64 = alloc for arc t0 v3 align 8 charge v3
  v6: ptr p0 = const 0x0
  v7: bool = ne v4, v6
  branch v7, b2, b8
b2:
  v8: ptr p0 = share v4 arc
  step
  v9: bool = try_unwrap v4 arc
  v10: bool = call f1 g1 (v4)
  step
  release v8 arc t0
  store a0, v4
  v11: ptr p1, v12: u64 = alloc for rc t1 v3 align 8 charge v3
  v13: ptr p1 = const 0x0
  v14: bool = ne v11, v13
  branch v14, b3, b7
b3:
  store a2, v11
  v15: ptr p2, v16: u64 = alloc for seq u8 capacity v3 align 8 charge v3
  v17: ptr p2 = const 0x0
  v18: bool = ne v15, v17
  branch v18, b4, b6
b4:
  v20: u64 = const 0
  carrier a4 block v15, v20, v3
  drop a4 t3
  v21: ptr p2, v22: u64 = alloc for seq u8 capacity v3 align 8 charge v3
  v23: bool = ne v21, v17
  branch v23, b5, b6
b5:
  free v21 charge v3
  drop a3 t2
  drop a1 t1
  limit_exit
  step
  v19: bool = eq v9, v10
  dead s2
  dead s1
  dead s0
  return v19
b6:
  drop a3 t2
  drop a1 t1
  limit_exit
  return v9
b7:
  drop a1 t1
  limit_exit
  return v9
b8:
  limit_exit
  return v1
b9:
  return v1
}
fn f1 = n1 g1 {
b0(v0: ptr p0):
  v1: bool = try_unwrap v0 arc
  return v1
}
"#,
    )
    .unwrap();
    wf::module(&module).unwrap();
    let ir = emit_ir_target_with_facts(
        &module,
        Target::X86_64Linux,
        false,
        facts_enabled(),
        SourceEmission {
            batch_steps: true,
            test_hooks: false,
            relocatable_sites: false,
            debug_lines: false,
            fixed_sites: &[],
        },
    )
    .unwrap();
    let helper = symbol(&module, FuncId(1));
    let must_not_be_neutral = [
        "@hirsel_core_arc_initialized(",
        "@hirsel_core_arc_shared(",
        "@hirsel_core_arc_released(",
        "@hirsel_core_arc_unwrapped(",
        "@hirsel_core_counted_init(",
        "@hirsel_core_share(",
        "@hirsel_core_try_unwrap(",
        "@hirsel_core_arc_decrement_for_replay(",
        "@hirsel_core_alloc(",
        "@hirsel_core_limit_enter(",
        "@hirsel_core_limit_exit(",
        "@hirsel_core_free_value(",
        "@core_release_last_",
    ];
    for needle in must_not_be_neutral {
        let mut saw = false;
        for line in ir.lines() {
            if line.contains("call ") && line.contains(needle) {
                saw = true;
                assert!(
                    !line.contains("\"hirsel-step-neutral\""),
                    "suspending call marked step-neutral: {line}"
                );
            }
        }
        assert!(saw, "expected call {needle} in IR");
    }
    let helper_call = format!("@{helper}");
    assert!(
        ir.lines()
            .any(|line| line.contains("call ") && line.contains(&helper_call)),
        "expected helper call {helper_call}"
    );
    for line in ir.lines() {
        if line.contains("call ") && line.contains(&helper_call) {
            assert!(
                !line.contains("\"hirsel-step-neutral\""),
                "Arc-unwrapping helper call marked step-neutral: {line}"
            );
        }
    }
    assert!(
        ir.lines().any(|line| {
            line.contains("call ")
                && line.contains("@hirsel_core_alloc_admitted(")
                && line.contains("\"hirsel-step-neutral\"")
        }),
        "non-suspending alloc_admitted hot call should remain step-neutral"
    );

    let main_name = symbol(&module, FuncId(0));
    let mut arc_blocks = 0;
    for def in ir.split("\ndefine ").filter(|def| {
        def.lines()
            .next()
            .is_some_and(|l| l.contains(&format!("@{main_name}")))
    }) {
        let body = def.split("\n}").next().unwrap();
        let mut blocks: Vec<Vec<&str>> = Vec::new();
        for line in body.lines().skip(1) {
            if !line.starts_with(' ') && line.ends_with(':') {
                blocks.push(vec![line]);
            } else if let Some(current) = blocks.last_mut() {
                current.push(line);
            }
        }
        for lines in blocks {
            if !lines[0].starts_with("arc_event_call") {
                continue;
            }
            arc_blocks += 1;
            let call_pos = lines
                .iter()
                .position(|l| l.contains("call void @hirsel_core_arc_"))
                .unwrap_or_else(|| panic!("missing arc hook call in {}", lines.join("\n")));
            let flushed_before = lines[..call_pos]
                .iter()
                .any(|l| l.contains("load i64, ptr %hirsel.step.counter"));
            let reloaded_after = lines[call_pos + 1..]
                .iter()
                .any(|l| l.contains("store i64") && l.contains("ptr %hirsel.step.counter"));
            assert!(
                flushed_before,
                "missing step flush before arc hook:\n{}",
                lines.join("\n")
            );
            assert!(
                reloaded_after,
                "missing step reload after arc hook:\n{}",
                lines.join("\n")
            );
        }
    }
    assert!(
        arc_blocks >= 4,
        "expected all arc hook sites in main body, saw {arc_blocks}"
    );

    for opt in [Optimization::None, Optimization::Speed] {
        let opt_ir = emitted_ir(&module, opt).unwrap();
        for needle in [
            "@hirsel_core_arc_initialized(",
            "@hirsel_core_arc_shared(",
            "@hirsel_core_arc_released(",
            "@hirsel_core_arc_unwrapped(",
        ] {
            for line in opt_ir.lines() {
                if line.contains("call ") && line.contains(needle) {
                    assert!(!line.contains("\"hirsel-step-neutral\""), "{opt:?}: {line}");
                }
            }
        }
    }
}

#[test]
fn arc_unwrap_poll_turn_suspension_reloads_shared_step_window() {
    let module = text::parse(
        r#"core v1
item i0 = tests@0/arc_suspend/main
type t0 = own "Leaf" { x: u64 }
type t1 = own "ChildIn" { n: u64 }
type t2 = own "ChildOut" { n: u64 }
sig g0 = () -> (u64)
sig g1 = (borrow mut p0) -> (bool)
sig g2 = (u64) -> (bool, u64)
sig g3 = () -> ()
sig g4 = () -> (bool, u64)
sig g5 = (u64, u64, u64) -> ()
sig g6 = (borrow view p1, &take t1) -> () dest t2
sig g7 = (u64, &take t1, borrow view p2, u64) -> (own p3, u64)
sig g8 = (borrow view p3, &mut t2) -> (u8, own p4)
pointee p0 = node arc t0
pointee p1 = token env
pointee p2 = fn g6
pointee p3 = token task
pointee p4 = token causes
pointee p5 = place t2
pointee p6 = place t1
inst n0 = tests@0/arc_suspend/main [] []
inst n1 = tests@0/arc_suspend/unwrap_helper [] []
inst n2 = tests@0/arc_suspend/peer [] []
fn f0 = n0 g0 {
  slot s0 = t1
  slot s1 = t2
  addr a0 = s0 field 0 : u64
  addr a1 = s0 : t1
  addr a2 = s1 field 0 : u64
  addr a3 = s1 : t2
b0:
  live s0
  live s1
  address a0
  address a1
  address a2
  address a3
  v0: u64 = const 200000
  v1: u64 = const 1024
  v2: u64 = const 0
  v3: u64 = const 1
  v4: u64 = const 128
  v5: u64 = const 16
  v6: bool, v7: u64 = call rt.step_enter g2 (v0) at i0 1..2
  branch v6, b1, b9
b1:
  store a0, v4
  v8: ptr p2 = fnref f2
  v9: ptr p3, v10: u64 = call rt.spawn[t1, t2] g7 (v1, &a1, v8, v1) fail b13
  v11: ptr p3 = const 0x0
  v12: bool = ne v9, v11
  branch v12, b2, b8
b2:
  v13: ptr p0, v14: u64 = alloc for arc t0 v5 align 8 charge v5
  v15: ptr p0 = const 0x0
  v16: bool = ne v13, v15
  branch v16, b3, b7
b3:
  v17: ptr p0 = share v13 arc
  jump b4(v2)
b4(v18: u64):
  v19: bool = lt v18, v4
  branch v19, b5, b6
b5:
  step fail b10 at i0 2..3
  v20: bool = try_unwrap v13 arc
  step fail b10 at i0 3..4
  v21: bool = call f1 g1 (v13) fail b10
  step fail b10 at i0 4..5
  v23: u64 = wrapping_add v18, v3
  jump b4(v23)
b6:
  v22: u64 = const 65536
  call rt.work_steps g5 (v22, v2, v2) fail b10 at i0 5..6
  release v17 arc t0
  release v13 arc t0
  v27: u8, v28: ptr p4 = call rt.join[t2] g8 (v9, &a3) fail b13
  v24: u64 = read a2
  call rt.step_leave g3 ()
  dead s1
  dead s0
  return v24
b7:
  v29: u8, v30: ptr p4 = call rt.join[t2] g8 (v9, &a3) fail b13
  call rt.step_leave g3 ()
  return v2
b8:
  call rt.step_leave g3 ()
  return v2
b9:
  return v2
b10:
  v25: bool, v26: u64 = call rt.step_catch g4 ()
  branch v25, b11, b12
b11:
  release v17 arc t0
  release v13 arc t0
  v31: u8, v32: ptr p4 = call rt.join[t2] g8 (v9, &a3)
  return v3
b12:
  release v17 arc t0
  release v13 arc t0
  v33: u8, v34: ptr p4 = call rt.join[t2] g8 (v9, &a3)
  propagate
b13:
  v35: bool, v36: u64 = call rt.step_catch g4 ()
  branch v35, b14, b15
b14:
  return v3
b15:
  propagate
}
fn f1 = n1 g1 {
b0(v0: ptr p0):
  v1: bool = try_unwrap v0 arc
  return v1
}
fn f2 = n2 g6 {
  addr a0 = v2 : t1
  addr a1 = a0 field 0 : u64
  addr a2 = v0 : t2
  addr a3 = a2 field 0 : u64
b0(v0: ptr p5, v1: ptr p1, v2: ptr p6):
  address a0
  address a1
  address a2
  address a3
  v3: u64 = read a1
  v4: u64 = const 0
  v5: u64 = const 1
  jump b1(v4)
b1(v6: u64):
  v7: bool = lt v6, v3
  branch v7, b2, b3
b2:
  step
  v8: u64 = wrapping_add v6, v5
  jump b1(v8)
b3:
  store a3, v6
  return
}
"#,
    )
    .unwrap();
    wf::module(&module).unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    let prefix =
        PathBuf::from(std::env::var_os("LLVM_SYS_231_PREFIX").expect("pinned LLVM prefix"));
    let runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(
            std::env::var_os("HIRSEL_CORE_RT_ARCHIVE").expect("CoreIR native runtime test input"),
        );
    let main_sym = symbol(&module, FuncId(0));
    for opt in [Optimization::None, Optimization::Speed] {
        fs::write(dir.join("core.o"), emit_object(&module, opt).unwrap()).unwrap();
        fs::write(
            dir.join("test.c"),
            format!(
                r#"
#include <stdint.h>
#include "hirsel_core_rt.h"
struct R {{ uint64_t value; uint8_t status; }};
extern struct R {main_sym}(HirselCoreContext *, uint64_t);
extern HirselCoreAllocation hirsel_core_task_start(HirselCoreContext *);
extern uint8_t hirsel_core_test_run(HirselCoreContext *, HirselCoreTaskBody, void *, void *, size_t, size_t);
static uint8_t entry(HirselCoreContext *ctx, void *out, void *input) {{
    (void)input;
    struct R r = {main_sym}(ctx, 0);
    *(uint64_t *)out = r.value;
    return r.status;
}}
int main(void) {{
    HirselCoreContext *ctx = hirsel_core_context_new(UINT64_C(1000000));
    if (!hirsel_core_task_start(ctx).pointer) return 10;
    hirsel_core_task_bind(ctx);
    uint64_t out = 0;
    uint8_t status = hirsel_core_test_run(ctx, entry, 0, &out, 0, sizeof out);
    hirsel_core_task_bind(NULL);
    hirsel_core_context_free(ctx);
    if (status != 0) return 11;
    if (out != 128) return 12;
    return 0;
}}
"#,
            ),
        )
        .unwrap();
        output(
            Command::new(prefix.join("bin/clang"))
                .arg(format!("--ld-path={}", prefix.join("bin/ld.lld").display()))
                .args(["-std=c11", "-O0", "-fPIC", "-pie", "-I"])
                .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hirsel-core-rt/include"))
                .arg(dir.join("test.c"))
                .arg(dir.join("core.o"))
                .arg(&runtime)
                .arg(runtime.with_file_name("libhirsel_data_decode_component.a"))
                .args([
                    "-lgcc_s",
                    "-lpthread",
                    "-ldl",
                    "-lm",
                    "-lrt",
                    "-lutil",
                    "-o",
                ])
                .arg(dir.join("test")),
        );
        let run = Command::new(dir.join("test")).output().unwrap();
        assert!(
            run.status.success(),
            "{opt:?}: status={:?}, stderr={}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        );
    }
}
