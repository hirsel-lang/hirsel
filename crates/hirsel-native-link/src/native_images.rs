//! One closed CoreIR export, called through the module loader and from final
//! executables. A foreign image is still linked and inspected. Only the host
//! that called its entry can report native execution.

use crate::module_link::{self, Root};
use hirsel_code::{Loader, Signature, TARGET};
use hirsel_core_ids::{CodegenProfile, ContentHash};
use hirsel_core_layout::Target;
use hirsel_mod::{Backend, Density, EntryRole, Header};
use object::LittleEndian as Le;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

mod linux;
mod macos;

const SOURCE: &str = r#"core v1
type t0 = own "Answer" { value: u64 }
sig g0 = (u64) -> () dest t0
inst n0 = example@1/main/increment [] []
fn f0 = n0 g0 pack_export {
  addr a0 = v0 : t0
  addr a1 = a0 field 0 : u64
b0(v0: ptr(place t0), v1: u64):
  address a0
  address a1
  v2: u64 = const 1
  v3: u64 = wrapping_add v1, v2
  store a1, v3
  return
}
"#;

fn objects(target: Target, mut check: impl FnMut(Backend, &str, Vec<u8>)) {
    let module = hirsel_core_ir::text::parse(SOURCE).unwrap();
    hirsel_core_ir::wf::module(&module).unwrap();
    let symbol = &module.link_symbols()[0];
    let clif = hirsel_cranelift::core::emit_object_with_layouts(
        &module,
        &hirsel_core_layout::compute(&module.types).unwrap(),
        &hirsel_cranelift::core::Options {
            target: target.triple(),
            codegen: CodegenProfile::Dev,
            debug_lines: false,
        },
        ContentHash::of_bytes(SOURCE.as_bytes()),
    )
    .unwrap();
    check(Backend::Cranelift, symbol, clif.bytes);
    let llvm = hirsel_llvm_lazy::core::emit_object_for_target(
        &module,
        target,
        hirsel_llvm_lazy::core::Optimization::Speed,
        false,
        &[],
    )
    .unwrap();
    check(Backend::Llvm, symbol, llvm);
}

fn host_page() -> usize {
    let (os, arch, page) = match TARGET {
        Target::X86_64Linux => ("linux", "x86_64", 4096),
        Target::Aarch64Linux => ("linux", "aarch64", 4096),
        Target::Aarch64Darwin => ("macos", "aarch64", 16384),
        Target::Aarch64Ios | Target::Aarch64IosSim => panic!("expected a desktop host"),
    };
    assert_eq!((std::env::consts::OS, std::env::consts::ARCH), (os, arch));
    // SAFETY: sysconf reads a process constant and takes no pointers.
    assert_eq!(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }, page);
    assert_eq!(1 << TARGET.page_log2(), page);
    eprintln!("host={} page={page}", TARGET.triple());
    page as usize
}

fn executed() {
    println!("\nhirsel-native-executed: {}", TARGET.triple());
}

#[repr(transparent)]
#[derive(Clone, Copy)]
struct Increment(unsafe extern "C" fn(*mut (), *mut u64, u64) -> u8);

// SAFETY: SOURCE is a PACK-15 export with a single-word result place.
unsafe impl Signature for Increment {
    const DIGEST: ContentHash = ContentHash([7; 32]);
}

#[test]
fn loaded_module() {
    let page = host_page();
    let loader = Loader::new(hirsel_code::Config {
        abi: hirsel_mod::abi(),
        policy: 0,
        mask: hirsel_mod::Mask::PURE,
        band_bytes: 16 << 20,
        installed_bytes: 4 << 20,
        retired_bytes: 4 << 20,
        batch: hirsel_code::Config::BATCH,
        row: Box::new(|_| None),
        prelinked: &[],
        cause_data: None,
    })
    .unwrap_or_else(|error| {
        panic!(
            "Loader::new({} slab) refused: {error:?} (PACK-5 requires a per-thread JIT write window on macOS)",
            TARGET.triple()
        )
    });
    let (text, data) = (loader.text_band(), loader.data_band());
    assert_eq!(text.1, data.0);
    for address in [text.0, text.1, data.1] {
        assert_eq!(address % page, 0);
    }
    objects(TARGET, |backend, symbol, bytes| {
        let identity = ContentHash::of_bytes(symbol.as_bytes());
        let header = Header {
            target: TARGET,
            backend,
            policy: 0,
            abi: hirsel_mod::abi(),
            compiler: ContentHash::of_bytes(b"synthetic"),
            coreir: ContentHash::of_bytes(SOURCE.as_bytes()),
            text_align: 0,
            data_align: 0,
            density: Density::Packed,
        };
        let root = Root {
            role: EntryRole::Callable,
            identity: Some(identity),
            symbol,
            descriptor: None,
            signature: Increment::DIGEST,
            waits: false,
        };
        let image = module_link::link(header, &[&bytes], &[root], vec![], None).unwrap();
        let key = image.header.key();
        let encoded = image.encode();
        let load = || loader.load::<Increment>(&encoded, &identity, true);
        assert_eq!(load().err(), Some(hirsel_code::Refusal::NotAdmitted));
        loader.admit(key, hirsel_mod::digest(&encoded));
        let code = load().unwrap();
        assert!((text.0..text.1).contains(&code.text()));
        assert!((data.0..data.1).contains(&code.data()));
        // The Linux loader checks the RX and RW aliases have the same backing.
        match TARGET {
            Target::X86_64Linux | Target::Aarch64Linux => {
                assert_eq!(loader.mappings(), Some((2, 0)))
            }
            Target::Aarch64Darwin => (), // MAP_JIT uses a per-thread write window.
            Target::Aarch64Ios | Target::Aarch64IosSim => unreachable!(),
        }
        for value in [41, u64::MAX] {
            let mut answer = 0;
            // SAFETY: this leaf uses no context or imports. Its only store
            // initializes the live, aligned result under the entry handle.
            let status = code
                .with_entry(|entry| unsafe { (entry.0)(std::ptr::null_mut(), &mut answer, value) });
            assert_eq!(status, 0);
            assert_eq!(answer, value.wrapping_add(1));
        }
        eprintln!("{backend:?} module loaded and called");
    });
    executed();
}

unsafe extern "C" fn prelinked_increment(_ctx: *mut (), out: *mut u64, value: u64) -> u8 {
    // SAFETY: `Increment` passes a live, aligned result slot for this leaf.
    unsafe { out.write(value.wrapping_add(1)) };
    0
}

#[test]
fn prelinked_module() {
    let page = host_page();
    let mut linked = Vec::new();
    objects(TARGET, |backend, symbol, bytes| {
        let identity = ContentHash::of_bytes(symbol.as_bytes());
        let header = Header {
            target: TARGET,
            backend,
            policy: 0,
            abi: hirsel_mod::abi(),
            compiler: ContentHash::of_bytes(b"synthetic"),
            coreir: ContentHash::of_bytes(SOURCE.as_bytes()),
            text_align: 0,
            data_align: 0,
            density: Density::Packed,
        };
        let root = Root {
            role: EntryRole::Callable,
            identity: Some(identity),
            symbol,
            descriptor: None,
            signature: Increment::DIGEST,
            waits: false,
        };
        let image = module_link::link(header, &[&bytes], &[root], vec![], None).unwrap();
        assert!((image.header.text_align as usize) <= page);
        assert!((image.header.data_align as usize) <= page);
        let key = image.header.key();
        let encoded = image.encode();
        let digest = hirsel_mod::digest(&encoded);
        hirsel_mod::Module::parse(&encoded).unwrap();
        linked.push((backend, identity, key, digest, encoded));
    });
    assert_eq!(linked.len(), 2);
    let (backend, identity, key, digest, ref encoded) = linked[0];
    let (_, other_identity, other_key, _, ref other_encoded) = linked[1];
    assert_ne!(key, other_key);
    let entries = vec![hirsel_code::PrelinkedEntry {
        role: EntryRole::Callable,
        identity,
        signature: Increment::DIGEST,
        waits: false,
        address: prelinked_increment as *const () as usize,
        descriptor: 0,
    }];
    let prelinked = vec![hirsel_code::Prelinked {
        key,
        digest,
        imports: &[],
        text: prelinked_increment as *const () as usize,
        text_bytes: 1,
        data: 0,
        data_bytes: 0,
        entries: entries.leak(),
    }];
    let loader = Loader::new(hirsel_code::Config {
        abi: hirsel_mod::abi(),
        policy: 0,
        mask: hirsel_mod::Mask::PURE,
        band_bytes: 0,
        installed_bytes: 0,
        retired_bytes: 0,
        batch: hirsel_code::Config::BATCH,
        row: Box::new(|_| None),
        prelinked: prelinked.leak(),
        cause_data: None,
    })
    .unwrap();
    assert_eq!(loader.text_band(), (0, 0));
    assert_eq!(loader.data_band(), (0, 0));
    assert_eq!(
        loader
            .load::<Increment>(other_encoded, &other_identity, true)
            .err(),
        Some(hirsel_code::Refusal::NotPrelinked)
    );
    let code = loader.load::<Increment>(encoded, &identity, true).unwrap();
    assert_eq!(loader.installed(), 0);
    let slot = loader.slot::<Increment>();
    assert_eq!(slot.activate(0, code.clone()), Ok(1));
    let mut worker = loader.worker();
    for value in [41, u64::MAX] {
        let mut direct = 0;
        // SAFETY: `prelinked_increment` initializes `direct` under the live handle.
        let status =
            code.with_entry(|entry| unsafe { (entry.0)(std::ptr::null_mut(), &mut direct, value) });
        assert_eq!((status, direct), (0, value.wrapping_add(1)));
        let mut dispatched = 0;
        // SAFETY: `prelinked_increment` initializes `dispatched` under the worker borrow.
        let status = worker
            .dispatch(&slot, |entry| unsafe {
                (entry.0)(std::ptr::null_mut(), &mut dispatched, value)
            })
            .unwrap();
        assert_eq!((status, dispatched), (0, value.wrapping_add(1)));
    }
    eprintln!("{backend:?} prelinked module loaded and called without a slab");
}

fn tool(name: &str) -> Command {
    let prefix = PathBuf::from(std::env::var_os("LLVM_SYS_231_PREFIX").unwrap());
    Command::new(prefix.join("bin").join(name))
}

fn compile(dir: &Path, target: Target, file: &str, source: &str) -> PathBuf {
    let output = dir.join(format!("{file}.o"));
    let input = dir.join(file);
    fs::write(&input, source).unwrap();
    let result = tool("clang")
        .arg(format!("--target={}", target.llvm_triple()))
        .args(["-c", "-fPIC", "-ffreestanding", "-fno-stack-protector"])
        .arg(input)
        .arg("-o")
        .arg(&output)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    output
}

// Force a relocated pointer into immutable data and write through it after
// loading. No system headers, runtime calls or library search are needed.
fn main_object(dir: &Path, target: Target, symbol: &str) -> PathBuf {
    compile(
        dir,
        target,
        "main.c",
        &format!(
            r#"
typedef unsigned long word;
extern unsigned char {symbol}(void *, word *, word);
static word answer = 1;
word *const slot = &answer;
static word *read_slot(word *const *p) {{ return *p; }}
int main(void) {{
    word *out = read_slot(&slot);
    return {symbol}(0, out, 41) ? 1 : (int)*out;
}}
"#
        ),
    )
}

fn run(command: &mut Command, expected: i32) {
    let result = command.output().unwrap();
    assert_eq!(result.status.code(), Some(expected), "{result:?}");
    assert!(
        result.stdout.is_empty() && result.stderr.is_empty(),
        "{result:?}"
    );
}
