#[test]
fn pqc_private_kernel_native_trace() {
    let source = r#"
@private_kernel
fn observe(left: Bytes, right: Bytes, table: Bytes, index: u8) -> u64 noalloc {
    let chosen = ct.select_u32(ct.eq_fixed(left, right), 7, 9)
    let upper: u64 = int.widen(ct.lookup_u8(table, index))
    ct.barrier_u64((upper << 32) | int.widen(chosen))
}
"#;
    let (program, names) = hirsel_core_program_tests::SourceProgram::lower(source, None);
    let entry = names["observe"];
    let name = program
        .identity(program.functions[entry.index()].instance)
        .symbol();
    let caller = format!(
        r#"
#include <assert.h>
#include <stdint.h>
#include <string.h>
#include <valgrind/memcheck.h>
#include "hirsel_core_rt.h"
#include "hirsel_core_rt_host.h"
{sites}
extern HirselCoreContext *hirsel_core_test_context_new(uint64_t);
typedef struct {{uint64_t value; uint8_t status;}} Word;
extern Word {name}(HirselCoreContext *, const HirselCoreBuffer *, const HirselCoreBuffer *, const HirselCoreBuffer *, uint8_t, uint64_t);
int main(int argc, char **argv) {{
    uint8_t x[32] = {{0}}, y[32] = {{0}}, t[256];
    for (unsigned i=0; i<256; ++i) t[i] = i ^ 0xa5;
    HirselCoreBuffer a = {{x,32,32}}, b = {{y,32,32}}, table = {{t,256,256}};
    HirselCoreContext *ctx = hirsel_core_test_context_new(65536);
    _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) unsigned char bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
    assert(ctx && hirsel_core_step_enter(ctx, bound, 2000000));
    for (unsigned run=0; run<6; ++run) {{
        uint8_t idx = (uint8_t)(run * 51);
        y[run % 2 ? 31 : 0] = run & 1;
        uint64_t expected = ((uint64_t)t[idx]<<32) | (memcmp(x,y,32) ? 9 : 7);
        VALGRIND_MAKE_MEM_UNDEFINED(x,sizeof(x));
        VALGRIND_MAKE_MEM_UNDEFINED(y,sizeof(y));
        VALGRIND_MAKE_MEM_UNDEFINED(t,sizeof(t));
        VALGRIND_MAKE_MEM_UNDEFINED(&idx,sizeof(idx));
        if (argc > 1) {{
            volatile uint8_t *v = &idx;
            if (*v == 17) return 7;
        }}
        Word w = {name}(ctx,&a,&b,&table,idx,0);
        VALGRIND_MAKE_MEM_DEFINED(&w.value,sizeof(w.value));
        assert(w.status == 0 && w.value == expected);
        VALGRIND_MAKE_MEM_DEFINED(x,sizeof(x));
        VALGRIND_MAKE_MEM_DEFINED(y,sizeof(y));
        VALGRIND_MAKE_MEM_DEFINED(t,sizeof(t));
        memset(y,0,sizeof(y));
    }}
    hirsel_core_step_leave(ctx);
    hirsel_core_context_free(ctx);
    return 0;
}}"#,
        sites = program.site_bindings()
    );
    for object in [
        program.cranelift_object(NATIVE_TARGET, true, false, false),
        program.llvm_program(NATIVE, false, false, &[entry]),
    ] {
        let scratch = NativeArtifacts::new();
        fs::write(scratch.path().join("input.o"), object).unwrap();
        let valgrind = input_path("HIRSEL_VALGRIND");
        let mut cc = host_compiler(true);
        cc.arg("-I")
            .arg(valgrind.parent().unwrap().parent().unwrap().join("include"));
        let image = link_program_with(&scratch, &caller, cc);
        let control = native_command(&image, true)
            .arg("control")
            .output()
            .unwrap();
        assert_eq!(
            control.status.code(),
            Some(99),
            "{}",
            String::from_utf8_lossy(&control.stderr)
        );
        assert!(
            String::from_utf8_lossy(&control.stderr).contains("depends on uninitialised value")
        );
        let valid = native_command(&image, true).output().unwrap();
        assert!(
            valid.status.success(),
            "{}",
            String::from_utf8_lossy(&valid.stderr)
        );
    }
}

#[test]
fn pqc_private_kernel_refusals() {
    use hirsel_core_program_tests::Checked;
    let sources = [
        ("private conditional", "if x == 0 { x } else { 1 }"),
        (
            "private loop bound",
            "let mut r = 0u64\n for i in 0u64 .. x { r ^= i }\n r",
        ),
        ("private address", "int.widen(data[x])"),
        ("private division", "x / 3"),
        ("possible private overflow", "x + 1"),
        ("unchecked direct call", "ordinary(x)"),
    ];
    for (name, body) in sources {
        let source = format!(
            "fn ordinary(x: u64) -> u64 {{x}}\n@private_kernel\nfn probe(x: u64, data: Bytes) -> u64 {{ {body} }}"
        );
        let checked = Checked::source(&source, None);
        let refusals: Vec<_> = checked
            .product
            .diagnostics
            .iter()
            .filter(|r| {
                checked.product.index.module_path(r.primary.module).package
                    == hirsel_core_program_tests::package("app")
            })
            .collect();
        assert_eq!(refusals.len(), 1, "{name}: {refusals:?}");
        assert_eq!(refusals[0].rule, "CT-1", "{name}: {refusals:?}");
    }
}

#[test]
fn pqc_private_kernel_array_loans() {
    use hirsel_core_program_tests::Checked;

    let prelude = r#"
@private_kernel
fn fill(mut out: Inline[u32, 4], secret: u32) noalloc { out[1] = secret }
@private_kernel
fn forward(mut out: Inline[u32, 4], secret: u32) noalloc { fill(mut out, secret) }
@private_kernel
fn put(mut out: Bytes, secret: u8) noalloc { out[1] = secret }
type Lanes { lo: u64, hi: u64 }
@private_kernel
fn lanes(mut s: Bytes) -> Lanes noalloc {
    let mut lo = 0u64
    for j in 0u64 .. 8 { lo = lo ^ (int.widen(s[j]) << (8 * j)) }
    Lanes(lo: lo, hi: int.widen(s[8]))
}
@private_kernel
fn permute(mut s: Bytes) noalloc {
    let p = lanes(mut s)
    for j in 0u64 .. 8 { s[8 + j] = int.truncate(p.lo >> (8 * j)) }
}
@private_kernel
fn probe(secret: u32, table: Inline[u32, 4], mut scratch: Inline[u32, 4], key: Bytes, mut out: Bytes) -> u32 noalloc {
    forward(mut scratch, secret)
    put(mut out, int.truncate(secret))
    permute(mut out)
    if list.len(out) > 2 { out[2] = key[0] ^ out[1] }
"#;
    for (body, refusal) in [
        ("int.wrapping_add(scratch[1], table[0])", None),
        (
            "if scratch[1] == 0 { 0 } else { 1 }",
            Some("private branch"),
        ),
        ("table[int.widen(scratch[1])]", Some("private")),
        (
            "let mut copy_of_key = table\ncopy_of_key[0] = secret\nint.wrapping_add(table[0], copy_of_key[1])",
            Some("Copy"),
        ),
        (
            "scratch[int.widen(table[0])] = 1; scratch[0]",
            Some("private"),
        ),
        ("out[int.widen(key[1])] = 1; 0", Some("private address")),
        ("if out[1] == 0 { 0 } else { 1 }", Some("private branch")),
        ("int.saturating_add(secret, 1)", Some("Saturating")),
    ] {
        let checked = Checked::source(&format!("{prelude}{body}\n}}"), None);
        let diagnostics: Vec<_> = checked
            .product
            .diagnostics
            .iter()
            .filter(|d| {
                checked.product.index.module_path(d.primary.module).package
                    == hirsel_core_program_tests::package("app")
            })
            .collect();
        if let Some(reason) = refusal {
            assert_eq!(diagnostics.len(), 1, "{body}: {diagnostics:?}");
            assert_eq!(diagnostics[0].rule, "CT-1", "{body}: {diagnostics:?}");
            assert!(
                diagnostics[0].message.contains(reason),
                "{body}: {diagnostics:?}"
            );
        } else {
            assert!(diagnostics.is_empty(), "{body}: {diagnostics:?}");
        }
    }
}

fn erase_observer(memcheck: bool) -> Command {
    let mut cc = host_compiler(memcheck);
    // GNU ld skips --wrap for calls in the same object as the erase definition.
    cc.arg("-B")
        .arg(input_path("LLVM_SYS_231_PREFIX").join("bin"))
        .args(["-fuse-ld=lld", "-Wl,--wrap=hirsel_core_ct_erase"]);
    cc
}

#[test]
fn pqc_private_storage_released_on_every_exit() {
    let source = r#"
fn run_case(mode: u64) -> u64 {
    let input: Bytes = [0x53; 17]
    let slot = result.unwrap(ct.from_bytes(input))
    if mode == 1 { fail("leave with a live private slot") }
    if mode == 2 { task.check_cancel() }
    let mut total = 0u64
    if mode == 3 {
        for i in 0u64 .. 4096 { total ^= i }
    }
    ct.wipe(take slot)
    total
}
fn child(take mode: u64) -> u64 { run_case(mode) }
fn cancel_case(tasks: Tasks) -> u64 waits {
    let mut h = task.spawn(tasks, bytes 65536, 2u64, child)
    task.cancel(mut h)
    match task.join(take h) {
        Ok(_) => 0,
        Error(Cancelled(take cause)) => { let _ = take cause; 1 },
        Error(Failed(take cause)) => { let _ = take cause; 2 },
    }
}
"#;
    let (program, names) = hirsel_core_program_tests::SourceProgram::lower(source, None);
    let symbol = |f| {
        program
            .identity(program.functions[names[f].index()].instance)
            .symbol()
    };
    let caller = format!(
        r#"
#include <assert.h>
#include <stdint.h>
#include <string.h>
#include "hirsel_core_rt.h"
{sites}
typedef struct {{uint64_t value; uint8_t status;}} Word;
extern Word {run}(HirselCoreContext *,uint64_t,uint64_t);
extern Word {cancel}(HirselCoreContext *,uint64_t,uint64_t);
extern HirselCoreContext *hirsel_core_test_context_new(uint64_t);
extern uint8_t hirsel_core_test_run(HirselCoreContext *,uint8_t (*)(HirselCoreContext*,void*,void*),void*,void*,size_t,size_t);
static unsigned wipes;
extern void __real_hirsel_core_ct_erase(uint8_t *,uint64_t);
void __wrap_hirsel_core_ct_erase(uint8_t *p,uint64_t n) {{
    assert(n == 17);
    for (unsigned i=0; i<n; ++i) assert(p[i] == 0x53);
    __real_hirsel_core_ct_erase(p,n);
    for (unsigned i=0; i<n; ++i) assert(p[i] == 0);
    ++wipes;
}}
static uint8_t cancelled(HirselCoreContext *ctx,void *out,void *in) {{
    *(Word*)out = {cancel}(ctx,0,0);
    return 0;
}}
int main(void) {{
    uint8_t adjacent[19];
    memset(adjacent,0x53,sizeof adjacent);
    __real_hirsel_core_ct_erase(adjacent+1,17);
    assert(adjacent[0] == 0x53 && adjacent[18] == 0x53);
    for(unsigned i=1;i<=17;++i) assert(adjacent[i] == 0);
    for(unsigned mode=0;mode<4;++mode) {{
        HirselCoreContext *ctx=hirsel_core_test_context_new(1u<<20);
        Word result;
        unsigned before=wipes;
        if(mode==2) {{
            uint64_t in=0;
            assert(hirsel_core_test_run(ctx,cancelled,&in,&result,sizeof in,sizeof result)==0);
            assert(result.status==0 && result.value==1);
        }} else {{
            _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) unsigned char bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
            assert(hirsel_core_step_enter(ctx, bound, mode==3 ? 300 : 10000));
            result={run}(ctx,mode,0);
            assert((mode==0) == (result.status==0));
            hirsel_core_step_leave(ctx);
        }}
        assert(wipes == before+1);
        hirsel_core_context_free(ctx);
    }}
    return 0;
}}"#,
        sites = program.site_bindings(),
        run = symbol("run_case"),
        cancel = symbol("cancel_case"),
    );
    let exports = [names["run_case"], names["cancel_case"]];
    for object in [
        program.cranelift_object(NATIVE_TARGET, true, false, false),
        program.llvm_program(NATIVE, false, false, &exports),
    ] {
        let scratch = NativeArtifacts::new();
        fs::write(scratch.path().join("input.o"), object).unwrap();
        let binary = link_program_with(&scratch, &caller, erase_observer(false));
        let run = native_command(&binary, false).output().unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

#[test]
fn pqc_private_kernel_kpke_decryption() {
    let input =
        hirsel_core_program_tests::repo().join("core/core/tests/vectors/mlkem/acvp-pke-26.bin");
    assert_eq!(fs::metadata(&input).unwrap().len(), 1152 + 1088 + 32);
    let (program, names) =
        hirsel_core_program_tests::SourceProgram::core_entries(&["core@1/mlkem_pke/decrypt"]);
    let entry = names["decrypt"];
    let name = program
        .identity(program.functions[entry.index()].instance)
        .symbol();
    let caller = format!(
        r#"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <valgrind/memcheck.h>
#include "hirsel_core_rt.h"
{sites}
extern HirselCoreContext *hirsel_core_test_context_new(uint64_t);
extern uint8_t {name}(HirselCoreContext *, const uint8_t *, const uint8_t *, const uint8_t *,
    const uint8_t *, const uint8_t *, const uint8_t *, const uint8_t *,
    uint32_t *, uint32_t *, uint32_t *, uint8_t *, uint64_t);
int main(int argc, char **argv) {{
    assert(argc == 2);
    FILE *f = fopen(argv[1], "rb");
    uint8_t key[1152], c[1088], expected[32], message[32];
    assert(f && fread(key, sizeof key, 1, f) == 1 && fread(c, sizeof c, 1, f) == 1);
    assert(fread(expected, sizeof expected, 1, f) == 1 && fgetc(f) == EOF);
    fclose(f);
    uint32_t product[256], s[256], u[256];
    HirselCoreContext *ctx = hirsel_core_test_context_new(1u << 20);
    _Alignas(HIRSEL_CORE_BOUND_SLOT_ALIGN) unsigned char bound[HIRSEL_CORE_BOUND_SLOT_BYTES];
    assert(ctx && hirsel_core_step_enter(ctx, bound, 2000000));
    VALGRIND_MAKE_MEM_UNDEFINED(key, sizeof key);
    assert({name}(ctx, key, key+384, key+768, c, c+320, c+640, c+960,
                  product, s, u, message, 0) == 0);
    VALGRIND_MAKE_MEM_DEFINED(message, sizeof message);
    assert(memcmp(expected, message, sizeof message) == 0);
    hirsel_core_step_leave(ctx);
    hirsel_core_context_free(ctx);
    return 0;
}}"#,
        sites = program.site_bindings()
    );
    for object in [
        program.cranelift_object(NATIVE_TARGET, true, false, false),
        program.llvm_program(NATIVE, false, false, &[entry]),
    ] {
        let scratch = NativeArtifacts::new();
        fs::write(scratch.path().join("input.o"), object).unwrap();
        let valgrind = input_path("HIRSEL_VALGRIND");
        let mut cc = host_compiler(true);
        cc.arg("-I")
            .arg(valgrind.parent().unwrap().parent().unwrap().join("include"));
        let image = link_program_with(&scratch, &caller, cc);
        let result = native_command(&image, true).arg(&input).output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
fn pqc_private_kernel_mlkem_vectors() {
    let paths = [
        "core@1/mlkem/keygen_vector",
        "core@1/mlkem/encap_vector",
        "core@1/mlkem/seeded_vector",
        "core@1/mlkem/expanded_vector",
        "core@1/mlkem/expanded_key_ok",
    ];
    let (program, names) = hirsel_core_program_tests::SourceProgram::core_fixture_entries(
        &paths,
        Some(("mlkem", include_str!("mlkem_vectors.hirsel"))),
    );
    let mut caller = program.site_bindings();
    let mut entries = Vec::new();
    for path in paths {
        let name = path.rsplit('/').next().unwrap();
        let entry = names[name];
        let symbol = program
            .identity(program.functions[entry.index()].instance)
            .symbol();
        caller.push_str(&format!("\n#define {name} {symbol}\n"));
        entries.push(entry);
    }
    caller.push_str(include_str!("pqc_mlkem.c"));
    let vectors = hirsel_core_program_tests::repo().join("core/core/tests/vectors/mlkem");
    let input = NativeArtifacts::new();
    let fixture = input.path().join("cases.bin");
    let mut cases = fs::File::create(&fixture).unwrap();
    for file in [
        "keygen.bin",
        "encapsulation.bin",
        "decapsulation.bin",
        "seed-decapsulation.bin",
        "expanded-key-check.bin",
    ] {
        std::io::copy(&mut fs::File::open(vectors.join(file)).unwrap(), &mut cases).unwrap();
    }
    drop(cases);
    for object in [
        program.cranelift_object(NATIVE_TARGET, true, false, false),
        program.llvm_program(NATIVE, false, false, &entries),
    ] {
        let scratch = NativeArtifacts::new();
        fs::write(scratch.path().join("input.o"), object).unwrap();
        let valgrind = input_path("HIRSEL_VALGRIND");
        let mut cc = erase_observer(true);
        cc.arg("-I")
            .arg(valgrind.parent().unwrap().parent().unwrap().join("include"));
        let binary = link_program_with(&scratch, &caller, cc);
        for trace in [false, true] {
            let mut command = native_command(&binary, trace);
            command.arg(&fixture);
            if trace {
                command.arg("trace");
            }
            let result = command.output().unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
    }
}

#[test]
fn pqc_private_kernel_entries_lend_only_private_storage() {
    use hirsel_core_program_tests::{Checked, package};
    let real = hirsel_core_program_tests::repo().join("core/core");
    let mlkem = fs::read_to_string(real.join("mlkem.hirsel")).unwrap();
    let edit = |from: &str, to: &str| {
        assert_eq!(mlkem.matches(from).count(), 1, "{from}");
        mlkem.replacen(from, to, 1)
    };
    let spill = edit(
        "        mut w.key,\n        mut w.secrets,",
        "        mut spill,\n        mut w.secrets,",
    )
    .replacen(
        "fn decap_into(key: DecapKey, mut w: Workspace) noalloc {\n",
        "fn decap_into(key: DecapKey, mut w: Workspace) noalloc {\n    let mut spill: Inline[u8, 32] = [0; 32]\n",
        1,
    );
    let result = format!("{mlkem}\nfn leak(x: u64) -> u64 noalloc {{\n    ct.barrier_u64(x)\n}}\n");
    let counted = edit(
        "    ek: Inline[u8, 1184]\n}",
        "    ek: Inline[u8, 1184],\n    uses: u64\n}",
    )
    .replacen(
        "        ek: [0; 1184],\n    ) {",
        "        ek: [0; 1184],\n        uses: 0,\n    ) {",
        1,
    );
    let writes = "writes only into private storage";
    for (name, source, expected) in [
        ("unchanged", mlkem.clone(), vec![]),
        ("write into a local", spill, vec![writes]),
        ("value result", result, vec!["cannot return a value"]),
        ("storage with a scalar field", counted, vec![writes; 3]),
    ] {
        let core = tempfile::tempdir().unwrap();
        for entry in fs::read_dir(&real).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "hirsel") {
                fs::copy(&path, core.path().join(path.file_name().unwrap())).unwrap();
            }
        }
        fs::write(core.path().join("mlkem.hirsel"), &source).unwrap();
        let checked = Checked::source_with_core("fn main() {}", None, core.path());
        let found: Vec<_> = checked
            .product
            .diagnostics
            .iter()
            .filter(|r| {
                checked.product.index.module_path(r.primary.module).package == package("core")
            })
            .collect();
        assert_eq!(found.len(), expected.len(), "{name}: {found:?}");
        for (refusal, message) in found.iter().zip(expected) {
            assert_eq!(refusal.rule, "CT-1", "{name}: {found:?}");
            assert!(refusal.message.contains(message), "{name}: {found:?}");
        }
    }

    let app = Checked::source("fn f(x: u64) -> u64 noalloc { ct.barrier_u64(x) }", None);
    let refusals: Vec<_> = app
        .product
        .diagnostics
        .iter()
        .filter(|r| app.product.index.module_path(r.primary.module).package == package("app"))
        .collect();
    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].rule, "CT-1");
    assert!(
        refusals[0]
            .message
            .contains("require a checked private kernel"),
        "{refusals:?}"
    );
}

#[test]
fn pqc_private_storage_is_core_fixed_word_resources() {
    use hirsel_core_ir::{AllocKind, Inst};
    let private_rows = |program: &hirsel_core_program_tests::SourceProgram| {
        let mut rows = std::collections::BTreeMap::new();
        for body in program.functions.iter().filter_map(|f| f.body.as_ref()) {
            for inst in &body.insts {
                if let Inst::Alloc {
                    kind: kind @ AllocKind::Resource { ty, .. },
                    ..
                } = inst
                {
                    rows.insert(
                        program.types[ty.index()].name.clone(),
                        kind.private_resource(&program.types),
                    );
                }
            }
        }
        rows
    };
    let (core, _) = hirsel_core_program_tests::SourceProgram::core_entries(&[
        "core@1/mlkem/workspace",
        "core@1/mlkem/empty_key",
    ]);
    let rows = private_rows(&core);
    assert_eq!(rows.get("core@1/mlkem/DecapKey"), Some(&true), "{rows:?}");
    assert_eq!(rows.get("core@1/mlkem/Workspace"), Some(&true), "{rows:?}");
    let (app, _) = hirsel_core_program_tests::SourceProgram::lower(
        r#"
resource type Pad {
    a: Inline[u8, 32]
}
fn make() -> u64 {
    match Pad(a: [0; 32]) {
        Ok(take p) => {
            let _ = take p
            1
        },
        Error(_) => 0,
    }
}
"#,
        None,
    );
    let rows = private_rows(&app);
    assert_eq!(rows.get("app@1/main/Pad"), Some(&false), "{rows:?}");
}

#[test]
fn private_resource_custody_and_cleanup() {
    let source = r#"
resource type Expansion: cross {
    seed: Inline[u8, 32],
    public_part: Inline[u8, 32],
    private_part: Inline[u8, 32],
    state: Inline[u64, 25],
    row: Inline[u64, 5]
}

fn expand(take byte: u8) -> Result[Expansion, Capacity] {
    match Expansion(seed: [0; 32], public_part: [0; 32], private_part: [0; 32],
                    state: [0; 25], row: [0; 5]) {
        Error((c, _)) => Error(c),
        Ok(take slot) => {
            let mut w = take slot
            for i in 0u64 .. 32 { w.seed[i] = byte }
            mlkem_hash.expand_seed(view w.seed, mut w.public_part, mut w.private_part,
                                   mut w.state, mut w.row)
            Ok(take w)
        },
    }
}

fn produce(take byte: u8) -> Expansion { result.unwrap(expand(byte)) }

fn room() -> u64 {
    let probe: Result[(Client[u64], Inbox[u64]), Capacity] = conn.new(1, bytes 4320)
    match probe {
        Ok(take pair) => { drop(take pair); 4392 },
        Error(c) => c.available,
    }
}

fn custody(tasks: Tasks, mut out: Bytes) -> u64 waits {
    result.unwrap(bound bytes 4392 {
        let h = result.unwrap(task.spawn_unit(tasks, bytes 4096, 0x53u8, produce))
        let w = result.unwrap(task.join(take h))
        let held = room()
        let _ = bytebuf.append_inline(mut out, w.public_part, 0, 32)
        drop(take w)
        assert(room() == 4392)
        held
    })
}

fn discard() -> u64 waits {
    result.unwrap(bound bytes 4392 {
        let (c, i): (Client[Expansion], Inbox[Expansion]) = result.unwrap(conn.new(1, bytes 0))
        let w = produce(0x53)
        result.unwrap(conn.send(c, take w))
        drop(take c)
        drop(take i)
        room()
    })
}

fn deliver(take c: Client[Expansion]) -> u64 waits {
    result.unwrap(conn.send(c, produce(0x53)))
    1
}

fn bounce(take w: Expansion) -> Expansion { take w }

fn forward(tasks: Tasks) -> u64 waits {
    result.unwrap(bound bytes 4392 {
        let (c, i): (Client[Expansion], Inbox[Expansion]) = result.unwrap(conn.new(1, bytes 0))
        let h = result.unwrap(task.spawn_unit(tasks, bytes 2048, take c, deliver))
        assert(result.unwrap(task.join(take h)) == 1)
        let w = result.unwrap(conn.receive(i))
        drop(take i)
        assert(room() == 4024)
        let again = result.unwrap(task.spawn_unit(tasks, bytes 2048, take w, bounce))
        let returned = result.unwrap(task.join(take again))
        assert(room() == 4024 && returned.public_part[0] == 0x59)
        drop(take returned)
        room()
    })
}

fn local_case(mode: u64) -> u64 {
    let w = produce(0x53)
    if mode == 1 { fail("live expansion") }
    let remaining = match expand(0x54) {
        Error(c) => { assert(c.requested == 368); c.available },
        Ok(_) => fail("double allocation"),
    }
    drop(take w)
    remaining
}
"#;
    let (program, names) = hirsel_core_program_tests::SourceProgram::core_fixture_entries(
        &[
            "core@1/ct/custody",
            "core@1/ct/local_case",
            "core@1/ct/discard",
            "core@1/ct/forward",
        ],
        Some(("ct", source)),
    );
    let [custody, local, discard, forward] =
        ["custody", "local_case", "discard", "forward"].map(|name| names[name]);
    for (f, args) in [(discard, &[][..]), (forward, &[0][..])] {
        let report = eval::run(&program, f, args, 1_000_000);
        assert_eq!(report.outcome, eval::Outcome::Returned(vec![4392]));
        assert_eq!(report.used, 0);
    }
    let symbol = |f: hirsel_core_ir::FuncId| {
        program
            .identity(program.functions[f.index()].instance)
            .symbol()
    };
    let caller = format!(
        r#"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "hirsel_core_rt.h"
{sites}
typedef struct {{uint64_t value; uint8_t status;}} Word;
extern Word {custody}(HirselCoreContext *,uint64_t,HirselCoreBuffer *,uint64_t);
extern Word {forward}(HirselCoreContext *,uint64_t,uint64_t);
extern Word {discard}(HirselCoreContext *,uint64_t);
extern Word {local}(HirselCoreContext *,uint64_t,uint64_t);
extern HirselCoreContext *hirsel_core_test_context_new(uint64_t);
extern uint64_t hirsel_core_test_available(const HirselCoreContext *);
extern int hirsel_core_test_launch_units(int (*)(void));
extern uint8_t hirsel_core_test_run(HirselCoreContext *,uint8_t (*)(HirselCoreContext*,void*,void*),void*,void*,size_t,size_t);
static unsigned wipes;
extern void __real_hirsel_core_ct_erase(uint8_t *,uint64_t);
void __wrap_hirsel_core_ct_erase(uint8_t *p,uint64_t n) {{
    assert(n == 336);
    unsigned nonzero = 0;
    for (unsigned i=0; i<n; ++i) nonzero |= p[i];
    assert(nonzero);
    __real_hirsel_core_ct_erase(p,n);
    for (unsigned i=0; i<n; ++i) assert(!p[i]);
    ++wipes;
}}
static uint8_t transfer(HirselCoreContext *ctx,void *out,void *in) {{
    *(Word*)out = {custody}(ctx,0,in,0);
    assert(((HirselCoreBuffer*)in)->len == 32);
    return 0;
}}
static uint8_t abandon(HirselCoreContext *ctx,void *out,void *in) {{
    *(Word*)out = {discard}(ctx,0);
    return 0;
}}
static uint8_t bounce(HirselCoreContext *ctx,void *out,void *in) {{
    *(Word*)out = {forward}(ctx,0,0);
    return 0;
}}
static int run_cases(void) {{
    for (unsigned mode=0; mode<2; ++mode) {{
        HirselCoreContext *ctx=hirsel_core_test_context_new(368);
        Word result={local}(ctx,mode,0);
        assert(mode ? result.status != 0 : result.status == 0 && result.value == 0);
        assert(wipes == mode+1);
        assert(hirsel_core_test_available(ctx) == 368);
        hirsel_core_context_free(ctx);
    }}
    HirselCoreContext *ctx=hirsel_core_test_context_new(1u<<20);
    Word result;
    uint8_t buf[33] = {{0}};
    HirselCoreBuffer out = {{buf,0,sizeof buf}};
    assert(hirsel_core_test_run(ctx,transfer,&out,&result,sizeof out,sizeof result)==0);
    assert(result.status == 0);
    // First half of SHA3-512(0x53 repeated 32 times || 0x03).
    const uint8_t expected[] = {{
        0x59,0x35,0x84,0x0f,0xf1,0x28,0x62,0xdc,0xf8,0x38,0x6e,0x49,0xc7,0x68,0x5d,0xff,
        0x83,0x85,0x54,0x78,0x78,0xd3,0xa8,0x9b,0x78,0x92,0xb1,0x84,0xb9,0xc9,0x17,0x6d
    }};
    assert(!memcmp(buf,expected,32) && buf[32] == 0);
    assert(wipes == 3);
    hirsel_core_context_free(ctx);
    uint64_t held = result.value;
    ctx=hirsel_core_test_context_new(1u<<20);
    assert(hirsel_core_test_run(ctx,abandon,&out,&result,sizeof out,sizeof result)==0);
    assert(result.status == 0);
    hirsel_core_context_free(ctx);
    fprintf(stderr,"room at join: %lu, after discard: %lu, wipes: %u\n",held,result.value,wipes);
    assert(held == 4024 && result.value == 4392 && wipes == 4);
    ctx=hirsel_core_test_context_new(1u<<20);
    assert(hirsel_core_test_run(ctx,bounce,&out,&result,sizeof out,sizeof result)==0);
    assert(result.status == 0 && result.value == 4392 && wipes == 5);
    hirsel_core_context_free(ctx);
    return 0;
}}
int main(void) {{ return hirsel_core_test_launch_units(run_cases); }}
"#,
        sites = program.site_bindings(),
        custody = symbol(custody),
        local = symbol(local),
        discard = symbol(discard),
        forward = symbol(forward),
    );
    let mut failures = Vec::new();
    for (backend, object) in [
        (
            "Cranelift",
            program.cranelift_object(NATIVE_TARGET, true, false, false),
        ),
        (
            "LLVM",
            program.llvm_program(NATIVE, false, false, &[custody, local, discard, forward]),
        ),
    ] {
        let scratch = NativeArtifacts::new();
        fs::write(scratch.path().join("input.o"), object).unwrap();
        let binary = link_program_with(&scratch, &caller, erase_observer(false));
        let run = native_command(&binary, false).output().unwrap();
        if !run.status.success() {
            failures.push(format!(
                "{backend}: {}",
                String::from_utf8_lossy(&run.stderr)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn pqc_private_kernel_callees_are_checked_where_kernels_reach_them() {
    use hirsel_core_program_tests::{Checked, package};
    let real = hirsel_core_program_tests::repo().join("core/core");
    let rename = |file: &str, source: String| match file {
        "sha3.hirsel" | "mlkem_hash.hirsel" => source.replace("keccak_f", "permute_lanes"),
        _ => source,
    };
    let divide = |file: &str, source: String| {
        if file != "sha3.hirsel" {
            return source;
        }
        let from = "    let mut a00 = a[0]\n";
        assert_eq!(source.matches(from).count(), 1);
        source.replacen(from, "    let mut a00 = a[0] / 3\n", 1)
    };
    let unreached = |file: &str, source: String| {
        if file != "sha3.hirsel" {
            return source;
        }
        format!(
            "{source}\npkg fn spread(mut a: Inline[u64, 25]) noalloc {{\n    a[0] = a[0] / 3\n}}\n"
        )
    };
    type Edit<'a> = &'a dyn Fn(&str, String) -> String;
    let cases: [(&str, &[Edit], usize); 5] = [
        ("unchanged", &[], 0),
        ("renamed", &[&rename], 0),
        ("division in a reached callee", &[&divide], 1),
        (
            "division in a renamed reached callee",
            &[&rename, &divide],
            1,
        ),
        ("division in an unreached callee", &[&unreached], 0),
    ];
    for (name, edits, expected) in cases {
        let core = tempfile::tempdir().unwrap();
        for entry in fs::read_dir(&real).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "hirsel") {
                let file = path.file_name().unwrap().to_str().unwrap();
                let source = edits
                    .iter()
                    .fold(fs::read_to_string(&path).unwrap(), |s, edit| edit(file, s));
                fs::write(core.path().join(file), source).unwrap();
            }
        }
        let checked = Checked::source_with_core("fn main() {}", None, core.path());
        let found: Vec<_> = checked
            .product
            .diagnostics
            .iter()
            .filter(|r| {
                checked.product.index.module_path(r.primary.module).package == package("core")
            })
            .collect();
        assert_eq!(found.len(), expected, "{name}: {found:?}");
        for refusal in found {
            assert_eq!(refusal.rule, "CT-1", "{name}: {refusal:?}");
            assert_eq!(
                checked
                    .product
                    .index
                    .module_path(refusal.primary.module)
                    .modules,
                ["sha3"],
                "{name}: {refusal:?}"
            );
        }
    }

    let app = Checked::source(
        "@private_kernel\nfn k(x: u64) -> u64 noalloc { mix(x) }\nfn mix(x: u64) -> u64 noalloc { x ^ 1 }",
        None,
    );
    let refusals: Vec<_> = app
        .product
        .diagnostics
        .iter()
        .filter(|r| app.product.index.module_path(r.primary.module).package == package("app"))
        .collect();
    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].rule, "CT-1");
    assert!(
        refusals[0].message.contains("unchecked operation"),
        "{refusals:?}"
    );
}
