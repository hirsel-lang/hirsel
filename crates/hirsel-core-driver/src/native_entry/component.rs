//! The private ClosedComponent product: a closed root compiled without the
//! guest runtime and linked into its host. Its object may define one global,
//! the entry, and may import only the row's providers and the C memory
//! intrinsics. Anything else is refused before the object reaches a link.
use crate::native::{Backend, NativeOptions};
use crate::{CheckProduct, NativeStop};
use hirsel_core_ids::DefPath;
use hirsel_core_ir::Identity;
use hirsel_core_layout::{Arch, ObjectFormat, Target};
use object::{Object as _, ObjectSection as _, ObjectSymbol as _, SectionKind, SymbolKind};
use std::collections::BTreeSet;

pub(crate) mod binding;
mod close;
mod executable;

pub struct Row {
    pub abi: &'static str,
    pub root: &'static str,
    pub entry: &'static str,
    pub providers: &'static [&'static str],
}

pub const DATA_DECODE: Row = Row {
    abi: "data_decode/1",
    root: "hirsel.ai/guest_eval@1/component/component",
    entry: "hirsel_data_decode_component",
    providers: &[
        "hirsel_data_decode_admit",
        "hirsel_data_decode_alloc",
        "hirsel_data_decode_free",
        "hirsel_data_decode_block",
    ],
};

pub const RELEASE_ZSTD: Row = Row {
    abi: "release_zstd/1",
    root: "hirsel.ai/release_zstd@1/component/component",
    entry: "hirsel_release_zstd_v1",
    providers: &["hirsel_release_zstd_alloc", "hirsel_release_zstd_free"],
};

impl Row {
    fn admits(&self, backend: Backend, target: Target) -> bool {
        self.abi != RELEASE_ZSTD.abi
            || (backend == Backend::Cranelift
                && target
                    .admits(hirsel_core_layout::OutputKind::Executable)
                    .is_ok())
    }
}

/// The closed component rows a build may emit.
pub const ROWS: [&Row; 2] = [&DATA_DECODE, &RELEASE_ZSTD];

pub(crate) fn row(root: &DefPath) -> Option<&'static Row> {
    ROWS.into_iter()
        .find(|row| DefPath::from_full(row.root).as_ref() == Some(root))
}

const INTRINSICS: [&str; 3] = ["memcpy", "memmove", "memset"];

const INITIALIZERS: [&str; 7] = [
    ".init_array",
    ".preinit_array",
    ".fini_array",
    ".ctors",
    ".dtors",
    "__mod_init_func",
    "__mod_term_func",
];

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Violation {
    Unreadable(String),
    Target,
    NoEntry,
    EntryNotCode,
    Export(String),
    Import(String),
    MissingProvider(&'static str),
    ThreadLocal(String),
    Initializer(String),
}

pub(crate) fn check(row: &Row, target: Target, bytes: &[u8]) -> Result<(), Vec<Violation>> {
    check_object(row.entry, row.providers, &[], target, bytes)
}

/// Common closed-object policy. Required providers must actually be linked,
/// while optional intrinsics depend on instruction selection for this target.
pub(crate) fn check_object(
    entry_name: &str,
    required: &[&'static str],
    optional: &[&str],
    target: Target,
    bytes: &[u8],
) -> Result<(), Vec<Violation>> {
    let file =
        object::File::parse(bytes).map_err(|e| vec![Violation::Unreadable(e.to_string())])?;
    let arch = match target.arch() {
        Arch::X86_64 => object::Architecture::X86_64,
        Arch::Aarch64 => object::Architecture::Aarch64,
    };
    let format = match target.object_format() {
        ObjectFormat::Elf => object::BinaryFormat::Elf,
        ObjectFormat::MachO => object::BinaryFormat::MachO,
    };
    if file.architecture() != arch || file.format() != format || !file.is_64() {
        return Err(vec![Violation::Target]);
    }
    let mut found = Vec::new();
    let prefix = target.symbol_prefix();
    let mut entry = false;
    let mut imported = BTreeSet::new();
    for symbol in file.symbols() {
        let Ok(raw) = symbol.name() else {
            found.push(Violation::Unreadable("a symbol name".into()));
            continue;
        };
        if symbol.kind() == SymbolKind::Tls {
            found.push(Violation::ThreadLocal(raw.into()));
        }
        if raw.is_empty() || symbol.is_local() {
            continue;
        }
        let name = raw.strip_prefix(prefix);
        if symbol.is_undefined() {
            match name {
                Some(name)
                    if required.contains(&name)
                        || optional.contains(&name)
                        || INTRINSICS.contains(&name) =>
                {
                    imported.insert(name);
                }
                _ => found.push(Violation::Import(name.unwrap_or(raw).into())),
            }
        } else if name == Some(entry_name) {
            entry = true;
            if symbol.kind() != SymbolKind::Text {
                found.push(Violation::EntryNotCode);
            }
        } else {
            found.push(Violation::Export(name.unwrap_or(raw).into()));
        }
    }
    if !entry {
        found.push(Violation::NoEntry);
    }
    for provider in required {
        if !imported.contains(*provider) {
            found.push(Violation::MissingProvider(provider));
        }
    }
    for section in file.sections() {
        let name = section.name().unwrap_or_default();
        if matches!(
            section.kind(),
            SectionKind::Tls | SectionKind::UninitializedTls
        ) {
            found.push(Violation::ThreadLocal(name.into()));
        }
        if INITIALIZERS.iter().any(|init| name.starts_with(init)) && section.size() != 0 {
            found.push(Violation::Initializer(name.into()));
        }
    }
    if found.is_empty() { Ok(()) } else { Err(found) }
}

/// Join the row's root with everything it reaches and emit it as one closed
/// object, refused unless [`check`] admits it.
pub(crate) fn emit(
    product: &CheckProduct,
    row: &Row,
    options: &NativeOptions,
) -> Result<Vec<u8>, NativeStop> {
    let definition = DefPath::from_full(row.root).expect("a component root is a definition");
    let stop = |message: String| NativeStop::Emit {
        definition: definition.clone(),
        message,
    };
    let target = Target::from_triple(&options.target)
        .ok_or_else(|| stop(format!("{} is not a native target", options.target)))?;
    if !row.admits(options.backend, target) {
        return Err(stop(format!(
            "{} does not support {:?} on {}",
            row.abi, options.backend, options.target
        )));
    }
    let root = Identity::plain(definition.clone());
    let units = product
        .units_for([root.clone()], options.instances(), target)
        .map_err(NativeStop::Instances)?;
    let (module, function) = units.joined(&root).map_err(|e| stop(e.to_string()))?;
    drop(units);
    hirsel_core_ir::wf::module(&module).map_err(|e| stop(format!("not well formed: {e}")))?;
    let (mut module, function) = executable::project(module, function).map_err(&stop)?;
    close::close(&mut module);
    let object = match options.backend {
        Backend::Cranelift => {
            let layouts =
                hirsel_core_layout::compute(&module.types).map_err(|e| stop(format!("{e:?}")))?;
            hirsel_cranelift::core::emit_component(
                module,
                &layouts,
                &hirsel_cranelift::core::Options {
                    target: &options.target,
                    codegen: options.codegen,
                    debug_lines: false,
                },
                hirsel_cranelift::core::Component {
                    protected: false,
                    root: function,
                    entry: row.entry,
                },
            )
            .map_err(|e| stop(e.to_string()))?
        }
        Backend::Llvm => hirsel_llvm_lazy::core::emit_component(
            module,
            target,
            options.codegen,
            hirsel_llvm_lazy::core::Component {
                protected: false,
                root: function,
                entry: row.entry,
            },
        )
        .map_err(|e| stop(e.to_string()))?,
    };
    check(row, target, &object).map_err(|found| stop(format!("{found:?}")))?;
    Ok(object)
}

impl super::Plan<'_> {
    pub(super) fn embed_protected(
        &self,
        object: &mut cranelift_object::object::write::Object<'_>,
        members: &[crate::native::link_input::Member],
        target: Target,
    ) -> super::Result<()> {
        let protected = crate::native::protected::required(members, target)?;
        crate::native::protected::embed(
            object,
            &protected,
            self.backend,
            target,
            self.protected_profile,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{DATA_DECODE, Violation, check};
    use hirsel_core_layout::Target;
    use object::write::{Object, Symbol, SymbolSection};
    use object::{
        Architecture, BinaryFormat, Endianness, SectionKind, SymbolFlags, SymbolKind, SymbolScope,
    };

    enum Part {
        Entry,
        Import(&'static str),
        Global(&'static str, SymbolKind),
        Section(&'static [u8], &'static [u8], SectionKind),
    }

    fn image(format: BinaryFormat, arch: Architecture, parts: &[Part]) -> Vec<u8> {
        let mut object = Object::new(format, arch, Endianness::Little);
        let text = object.section_id(object::write::StandardSection::Text);
        object.append_section_data(text, &[0xc3; 16], 16);
        let define = |object: &mut Object, name: &str, kind, section, value| {
            object.add_symbol(Symbol {
                name: name.as_bytes().to_vec(),
                value,
                size: 0,
                kind,
                scope: SymbolScope::Dynamic,
                weak: false,
                section,
                flags: SymbolFlags::None,
            });
        };
        for part in parts {
            match part {
                Part::Entry => define(
                    &mut object,
                    DATA_DECODE.entry,
                    SymbolKind::Text,
                    SymbolSection::Section(text),
                    0,
                ),
                Part::Import(name) => define(
                    &mut object,
                    name,
                    SymbolKind::Text,
                    SymbolSection::Undefined,
                    0,
                ),
                Part::Global(name, kind) => {
                    define(&mut object, name, *kind, SymbolSection::Section(text), 8)
                }
                Part::Section(segment, name, kind) => {
                    let id = object.add_section(segment.to_vec(), name.to_vec(), *kind);
                    object.append_section_data(id, &[0; 8], 8);
                }
            }
        }
        object.write().unwrap()
    }

    fn whole(extra: impl IntoIterator<Item = Part>) -> Vec<Part> {
        let mut parts = vec![
            Part::Entry,
            Part::Import("hirsel_data_decode_admit"),
            Part::Import("hirsel_data_decode_alloc"),
            Part::Import("hirsel_data_decode_free"),
            Part::Import("hirsel_data_decode_block"),
            Part::Import("memcpy"),
        ];
        parts.extend(extra);
        parts
    }

    #[test]
    fn release_zstd_seals_the_host_entry_and_only_its_allocator() {
        let root =
            super::DefPath::from_full("hirsel.ai/release_zstd@1/component/component").unwrap();
        let row = super::row(&root).expect("release codec has no closed entry");
        for target in Target::ALL {
            assert!(!row.admits(super::Backend::Llvm, target));
            assert_eq!(
                row.admits(super::Backend::Cranelift, target),
                match target {
                    Target::X86_64Linux | Target::Aarch64Linux | Target::Aarch64Darwin => true,
                    Target::Aarch64Ios | Target::Aarch64IosSim => false,
                }
            );
        }
        for (format, arch, target) in [
            (BinaryFormat::Elf, Architecture::X86_64, Target::X86_64Linux),
            (
                BinaryFormat::Elf,
                Architecture::Aarch64,
                Target::Aarch64Linux,
            ),
            (
                BinaryFormat::MachO,
                Architecture::Aarch64,
                Target::Aarch64Darwin,
            ),
        ] {
            let mut parts = vec![
                Part::Global("hirsel_release_zstd_v1", SymbolKind::Text),
                Part::Import("hirsel_release_zstd_alloc"),
                Part::Import("hirsel_release_zstd_free"),
                Part::Import("memmove"),
            ];
            let seal = |parts: &[Part]| check(row, target, &image(format, arch, parts));
            assert_eq!(seal(&parts), Ok(()));
            parts.push(Part::Import("ZSTD_decompressStream"));
            assert_eq!(
                seal(&parts),
                Err(vec![Violation::Import("ZSTD_decompressStream".into())])
            );
            assert_eq!(
                seal(&parts[..2]),
                Err(vec![Violation::MissingProvider("hirsel_release_zstd_free")])
            );
        }
    }

    #[test]
    fn only_the_entry_and_the_providers_cross_the_boundary() {
        let elf = (BinaryFormat::Elf, Architecture::X86_64, Target::X86_64Linux);
        let macho = (
            BinaryFormat::MachO,
            Architecture::Aarch64,
            Target::Aarch64Darwin,
        );
        let cases: Vec<(_, Vec<Part>, Result<(), Vec<Violation>>)> = vec![
            (elf, whole([]), Ok(())),
            (macho, whole([]), Ok(())),
            (
                (
                    BinaryFormat::Elf,
                    Architecture::Aarch64,
                    Target::X86_64Linux,
                ),
                whole([]),
                Err(vec![Violation::Target]),
            ),
            (
                (
                    BinaryFormat::Elf,
                    Architecture::X86_64,
                    Target::Aarch64Darwin,
                ),
                whole([]),
                Err(vec![Violation::Target]),
            ),
            (
                elf,
                whole([Part::Import("hirsel_core_alloc")]),
                Err(vec![Violation::Import("hirsel_core_alloc".into())]),
            ),
            (
                macho,
                whole([Part::Import("hirsel_core_step_out")]),
                Err(vec![Violation::Import("hirsel_core_step_out".into())]),
            ),
            (
                elf,
                whole([Part::Global(
                    "hirsel_data_decode_component_2",
                    SymbolKind::Text,
                )]),
                Err(vec![Violation::Export(
                    "hirsel_data_decode_component_2".into(),
                )]),
            ),
            (
                elf,
                whole([])
                    .into_iter()
                    .filter(|p| !matches!(p, Part::Import("hirsel_data_decode_free")))
                    .collect(),
                Err(vec![Violation::MissingProvider("hirsel_data_decode_free")]),
            ),
            (
                elf,
                whole([])
                    .into_iter()
                    .filter(|p| !matches!(p, Part::Entry))
                    .collect(),
                Err(vec![Violation::NoEntry]),
            ),
            (
                elf,
                whole([Part::Section(b"", b".init_array", SectionKind::Data)]),
                Err(vec![Violation::Initializer(".init_array".into())]),
            ),
            (
                macho,
                whole([Part::Section(
                    b"__DATA",
                    b"__mod_init_func",
                    SectionKind::Data,
                )]),
                Err(vec![Violation::Initializer("__mod_init_func".into())]),
            ),
            (
                elf,
                whole([Part::Section(b"", b".tdata", SectionKind::Tls)]),
                Err(vec![Violation::ThreadLocal(".tdata".into())]),
            ),
        ];
        for (index, ((format, arch, target), parts, verdict)) in cases.into_iter().enumerate() {
            let bytes = image(format, arch, &parts);
            assert_eq!(check(&DATA_DECODE, target, &bytes), verdict, "case {index}");
        }
    }

    #[test]
    fn closed_component_ct_barrier_preserves_opaque_words() {
        check_component(
            r#"sig g4 = (u64) -> (u64)
inst n0 = samples@0/ops/root [] []
fn f0 = n0 g0 {
  addr a0 = v1 field 0 deref byte v10 : u8
  addr a1 = v1 field 0 deref byte v11 : u8
  addr a2 = v2 field 0 deref byte v10 : u8
  addr a3 = v0 field 0 : u8
  addr a4 = v0 field 1 : u64
b0(v0: ptr(place t4), v1: ptr p0, v2: ptr p0, v3: ptr p0, v4: ptr p0, v5: ptr p0, v6: bool, v7: ptr(place t1), v8: ptr(place t2), v9: ptr(place t3)):
  v10: u64 = const 0
  v11: u64 = const 1
  address a0
  v12: u8 = read a0
  v13: u64 = widen v12
  v14: u64 = const 72623859790382857
  v15: u64 = wrapping_mul v13, v14
  v16: u64 = const 3623842945788247009
  v17: u64 = wrapping_add v15, v16
  v18: u64 = call rt.ct_barrier g4 (v17)
  v19: u64 = wrapping_sub v18, v16
  address a1
  v20: u8 = read a1
  v21: u64 = widen v20
  v22: u64 = shr v19, v21
  v23: u8 = truncate v22
  address a2
  store a2, v23
  v24: u8 = const 0
  address a3
  store a3, v24
  address a4
  store a4, v10
  return
}
"#,
            r#"
    unsigned char in[2];
    call.plan = (struct Bytes){in, 2};
    for (unsigned x = 0; x < 256; ++x) {
        in[0] = x;
        for (unsigned shift = 0; shift < 64; shift += 8) {
            in[1] = shift;
            unsigned char expected = (x * 0x0102030405060709UL) >> shift;
            result = ~expected;
            if (kernel(&call) || result != expected) return 1;
        }
    }
    return 0;
"#,
            |bytes| {
                // In x86-64 code the add/sub pair needs a full-width constant.
                // Looking through the barrier would cancel it completely.
                let bias = 0x324a79f591837be1u64;
                assert!(
                    bytes.windows(8).any(|w| {
                        w == bias.to_le_bytes() || w == bias.wrapping_neg().to_le_bytes()
                    }),
                    "the optimizer lost the opaque dependency"
                );
            },
        );
    }

    #[test]
    fn closed_component_null_walk_stops_callers_before_the_output_store() {
        check_component(
            r#"sig g4 = (borrow view(place u8)) -> (u8)
inst n0 = samples@0/ops/root [] []
inst n1 = samples@0/ops/forward [] []
inst n2 = samples@0/ops/absolute [] []
fn f0 = n0 g0 {
  addr a0 = v1 field 0 deref byte v10 : u8
  addr a1 = v2 field 0 deref byte v10 : u8
  addr a2 = v0 field 0 : u8
  addr a3 = v0 field 1 : u64
b0(v0: ptr(place t4), v1: ptr p0, v2: ptr p0, v3: ptr p0, v4: ptr p0, v5: ptr p0, v6: bool, v7: ptr(place t1), v8: ptr(place t2), v9: ptr(place t3)):
  v10: u64 = const 0
  address a0
  v11: ptr(place u8) = pointer a0
  v12: u8 = call f1 g4 (v11)
  address a1
  store a1, v12
  v13: u8 = const 0
  address a2
  store a2, v13
  address a3
  store a3, v10
  return
}
fn f1 = n1 g4 {
b0(v0: ptr(place u8)):
  v1: u8 = call f2 g4 (v0)
  return v1
}
fn f2 = n2 g4 {
  addr a0 = v0 : u8
b0(v0: ptr(place u8)):
  address a0
  v1: u8 = read a0
  return v1
}
"#,
            r#"
    unsigned char input = 0x87;
    call.plan = (struct Bytes){&input, 1};
    if (kernel(&call) || result != input) return 1;
    call.plan = (struct Bytes){0, 0};
    result = 0x55;
    if (kernel(&call) != 4 || result != 0x55) return 2;
    input = 0x19;
    call.plan = (struct Bytes){&input, 1};
    return kernel(&call) || result != input;
"#,
            |_| {},
        );
    }

    fn check_component(body: &str, probe: &str, check_x86: impl Fn(&[u8])) {
        use super::Backend;
        use hirsel_core_ids::CodegenProfile;
        use hirsel_core_layout::{Arch, OutputKind};
        use object::{Object as _, ObjectSection as _};

        let header = r#"core v1
type t0 = own "core@1/core/List[u8]" { items: seq u8 }
type t1 = scoped "Admit" { f: scopedfn g1 }
type t2 = scoped "Emit" { f: scopedfn g2 }
type t3 = scoped "Mirror" { f: scopedfn g3 }
type t4 = own "Settled" { status: u8, validator_steps: u64 }
pointee p0 = place t0
sig g0 = (&view t0, &mut t0, &view t0, &view t0, &view t0, bool, &view t1, &view t2, &view t3) -> () dest t4
sig g1 = (borrow view(token env), u64) -> (bool)
sig g2 = (borrow view(token env), &view t0, u64, u64, u8, u64, u64) -> (bool)
sig g3 = (borrow view(token env), u64) -> ()
"#;
        let module = hirsel_core_ir::text::parse(&format!("{header}{body}")).unwrap();
        let layouts = hirsel_core_layout::compute(&module.types).unwrap();
        let root = hirsel_core_ir::FuncId(0);
        let entry = DATA_DECODE.entry;
        for target in Target::ALL {
            for backend in [Backend::Cranelift, Backend::Llvm] {
                for profile in [
                    CodegenProfile::Dev,
                    CodegenProfile::Speed,
                    CodegenProfile::Size,
                ] {
                    let bytes = match backend {
                        Backend::Cranelift => {
                            use hirsel_cranelift::core::{Component, Options, emit_component};
                            let options = Options {
                                target: target.triple(),
                                codegen: profile,
                                debug_lines: false,
                            };
                            emit_component(
                                module.clone(),
                                &layouts,
                                &options,
                                Component {
                                    root,
                                    entry,
                                    protected: false,
                                },
                            )
                            .unwrap()
                        }
                        Backend::Llvm => {
                            use hirsel_llvm_lazy::core::{Component, emit_component};
                            emit_component(
                                module.clone(),
                                target,
                                profile,
                                Component {
                                    root,
                                    entry,
                                    protected: false,
                                },
                            )
                            .unwrap()
                        }
                    };
                    // These roots do not allocate or call the provider thunks.
                    if let Err(found) = check(&DATA_DECODE, target, &bytes) {
                        assert!(
                            found
                                .iter()
                                .all(|v| matches!(v, Violation::MissingProvider(_))),
                            "{backend:?} {target:?} {profile:?}: {found:?}"
                        );
                    }
                    if profile == CodegenProfile::Speed {
                        match target.arch() {
                            Arch::X86_64 => {
                                let file = object::File::parse(&*bytes).unwrap();
                                let text: Vec<u8> = file
                                    .sections()
                                    .filter(|s| s.kind() == SectionKind::Text)
                                    .flat_map(|s| s.data().unwrap().iter().copied())
                                    .collect();
                                check_x86(&text);
                            }
                            Arch::Aarch64 => {}
                        }
                        if target.admits(OutputKind::Executable).is_ok() {
                            link_and_check(target, &bytes, probe);
                        }
                    }
                }
            }
        }
    }

    fn link_and_check(target: Target, unit: &[u8], probe: &str) {
        use object::{Object as _, ObjectSymbol as _};
        use std::{fs, os::unix::process::CommandExt, path::PathBuf, process::Command};
        let bin = PathBuf::from(std::env::var_os("LLVM_SYS_231_PREFIX").unwrap()).join("bin");
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let macho = target.apple().is_some();
        fs::write(root.join("unit.o"), unit).unwrap();
        let mut positions = Vec::new();
        for padding in [0, 8192] {
            let code = format!(
                r#"struct Bytes {{ unsigned char *data; unsigned long len; }};
struct Call {{
    void *state;
    struct Bytes plan, ops, input;
    unsigned long limits[9], key[4];
    unsigned char execute;
}};
struct Return {{ unsigned char status; unsigned long steps, requested, available; }};
extern void hirsel_data_decode_component(const struct Call *, struct Return *);
unsigned char hirsel_data_decode_admit(void *s, unsigned long n, void *cap) {{ __builtin_trap(); }}
unsigned char hirsel_data_decode_block(void *s, const void *b) {{ __builtin_trap(); }}
static unsigned char kernel(const struct Call *call) {{
    struct Return ret;
    ret.status = 0xff;
    hirsel_data_decode_component(call, &ret);
    return ret.status;
}}
__asm__(".text\n.space {padding}\n");
int probe(void) {{
    unsigned char result = 0xff;
    static struct Call call;
    call.ops = (struct Bytes){{&result, 1}};
    {probe}
}}
#ifdef __x86_64__
__asm__(".text\n.global _start\n_start:\ncall probe\nmov %eax,%edi\nmov $60,%eax\nsyscall\n");
#elif defined(__linux__) && defined(__aarch64__)
__asm__(".text\n.global _start\n_start:\nbl probe\nmov x8,#93\nsvc #0\n");
#endif
"#
            );
            fs::write(root.join("app.c"), code).unwrap();
            let compile = Command::new(bin.join("clang"))
                .current_dir(root)
                .arg(format!("--target={}", target.llvm_triple()))
                .args([
                    "-Os",
                    "-ffreestanding",
                    "-fno-stack-protector",
                    "-c",
                    "app.c",
                    "-o",
                    "app.o",
                ])
                .output()
                .unwrap();
            assert!(
                compile.status.success(),
                "{}",
                String::from_utf8_lossy(&compile.stderr)
            );
            let mut ld = Command::new(bin.join("ld.lld"));
            if let Some(apple) = target.apple() {
                ld.arg0("ld64.lld")
                    .args(["-arch", "arm64"])
                    .args(apple.platform_version_args())
                    .args(["-adhoc_codesign", "-S", "-e", "_probe"]);
            } else {
                ld.args(["-static", "-e", "_start"]);
            }
            let linked = ld
                .current_dir(root)
                .args(["app.o", "unit.o", "-o", "program"])
                .output()
                .unwrap();
            assert!(
                linked.status.success(),
                "{}",
                String::from_utf8_lossy(&linked.stderr)
            );
            let path = root.join("program");
            if !macho {
                let image = fs::read(&path).unwrap();
                let file = object::File::parse(&*image).unwrap();
                positions.push(file.symbol_by_name(DATA_DECODE.entry).unwrap().address());
                if target == crate::host::HOST_TARGET {
                    let status = Command::new(path).status().unwrap();
                    assert!(status.success(), "{status}");
                }
            }
        }
        if !macho {
            assert_ne!(positions[0], positions[1]);
        }
    }
}
