//! Target shell image laws over the real x86-64 Linux shell that
//! `//tools/target-shell:shells` links from the startup object and the
//! base Core runtime archive. Run them with `//tools/target-shell:image-laws`,
//! which supplies the shell as `HIRSEL_TARGET_SHELL_X86_64`.
//!
//! The descriptor is derived from the shell's own bytes, bound into the
//! target kit inventory and admitted through `admit_edge`. Every missing,
//! substituted, already filled or misbound shell is refused before any
//! layout is accepted.

use crate::native_kit_laws::{EXECUTION, edge, kit};
use hirsel_core_layout::Target;
use hirsel_rt_host::native_kit::shell::image::{
    DIRECT_ENTRY, ShellImageRefusal, X86_64_ENTRY_STUB, read_shell_image, verify_shell_image,
};
use hirsel_rt_host::native_kit::shell::{
    LayoutGeometry, LoadSegment, Protection, ShellRefusal, TargetShellDescriptor,
    bind_target_shell, validate_target_shell,
};
use hirsel_rt_host::native_kit::{
    AdmittedKit, Engine, Kit, KitInput, KitRefusal, Role, Side, admit_edge, digest, operation_table,
};

const X86: Target = Target::X86_64Linux;
const STANDALONE: Role = Role::DirectLayout { standalone: true };
/// The runtime surface `tools/target-shell/x86_64-unknown-linux-gnu.s` exports.
const EXPORTS: [&str; 3] = [
    "hirsel_core_main_error",
    "hirsel_core_os_run_output_streams",
    "hirsel_core_os_run_without_digest",
];

pub(crate) fn shell_bytes() -> Vec<u8> {
    let path = std::env::var_os("HIRSEL_TARGET_SHELL_X86_64")
        .expect("run through //tools/target-shell:image-laws, which supplies the shell");
    // Buck names the shell from the project root; the laws run two levels below it.
    std::fs::read(std::path::Path::new("../..").join(path)).unwrap()
}

fn find(haystack: &[u8], needle: &[u8]) -> usize {
    let mut at = haystack.windows(needle.len()).enumerate();
    let (first, _) = at.find(|(_, window)| *window == needle).unwrap();
    assert!(at.all(|(_, window)| window != needle), "ambiguous needle");
    first
}

fn artifact(input: KitInput) -> std::io::Result<Vec<u8>> {
    let name = match input {
        KitInput::Kernel => "HIRSEL_KIT_KERNEL",
        KitInput::Provider => "HIRSEL_KIT_PROVIDER",
        KitInput::Supervisor => "HIRSEL_KIT_SUPERVISOR",
        KitInput::Loader => "HIRSEL_KIT_LOADER",
        KitInput::Engine(Engine::Cranelift) => "HIRSEL_KIT_CRANELIFT",
        KitInput::Engine(Engine::Llvm) => "HIRSEL_KIT_LLVM",
        KitInput::Engine(Engine::Wasm) => "HIRSEL_KIT_WASM",
        KitInput::TargetShell => "HIRSEL_TARGET_SHELL_X86_64",
        _ => panic!("unexpected input {input:?}"),
    };
    let path = std::env::var_os(name).unwrap_or_else(|| panic!("missing Buck input {name}"));
    let bytes = std::fs::read(std::path::Path::new("../..").join(path))?;
    let magic: &[u8] = match input {
        KitInput::Engine(Engine::Llvm) | KitInput::TargetShell => b"\x7fELF",
        _ => b"!<arch>\n",
    };
    assert!(
        bytes.starts_with(magic),
        "{input:?} must supply linkable code"
    );
    Ok(bytes)
}

fn inventory(role: Role, side: Side) -> Kit {
    Kit::from_artifacts(
        digest(&artifact(KitInput::Provider).unwrap()),
        X86,
        operation_table(&[role.operation()]),
        [(role, role.authority(side))].into(),
        side,
        artifact,
    )
    .unwrap()
}

/// Both sides of the layout use the real build artifacts. The shell
/// descriptor the writer uses must match the one derived by the inventory.
pub(crate) fn admitted(shell: &TargetShellDescriptor) -> AdmittedKit {
    let producer = inventory(STANDALONE, Side::Producer);
    let target = inventory(STANDALONE, Side::Target);
    assert_eq!(target.inputs[&KitInput::TargetShell], shell.digest());
    let edge = edge(STANDALONE, &producer, &target);
    admit_edge(STANDALONE, X86, X86, &edge, &producer, Some(&target))
        .unwrap()
        .target
        .unwrap()
}

#[test]
#[ignore = "reads the built kit; run //tools/target-shell:image-laws"]
fn native_kit_real_inputs_bind_each_side_and_only_the_requested_engine() {
    for role in [STANDALONE, Role::DirectEmit]
        .into_iter()
        .chain(Engine::ALL.map(|engine| Role::ModuleGen { engine }))
    {
        let producer = inventory(role, Side::Producer);
        let target = inventory(role, Side::Target);
        let pins = edge(role, &producer, &target);
        let admitted = admit_edge(role, X86, X86, &pins, &producer, Some(&target)).unwrap();
        assert_eq!(admitted.producer.inputs, producer.inputs);
        assert_eq!(admitted.target.unwrap().inputs, target.inputs);
        for (side, kit) in [(Side::Producer, &producer), (Side::Target, &target)] {
            for (&input, &pin) in &kit.inputs {
                if input != KitInput::TargetShell {
                    assert_eq!(pin, digest(&artifact(input).unwrap()));
                }
                let mut changed = kit.clone();
                changed.inputs.get_mut(&input).unwrap()[0] ^= 1;
                let (p, t) = match side {
                    Side::Producer => (&changed, &target),
                    Side::Target => (&producer, &changed),
                };
                assert_eq!(
                    admit_edge(role, X86, X86, &pins, p, Some(t)),
                    Err(KitRefusal::Inventory { side })
                );
            }
        }
    }
}

/// A plan appending code and read-only metadata at the start of the shell's
/// window, the shape a standalone layout appends.
fn plan(shell: &TargetShellDescriptor) -> LayoutGeometry {
    let page = shell.geometry.page_align;
    let start = shell.geometry.addresses.start;
    let segment = |address: u64, execute| LoadSegment {
        address,
        file_offset: address,
        file_size: page,
        memory_size: page,
        protection: Protection {
            read: true,
            write: false,
            execute,
        },
    };
    LayoutGeometry {
        target: X86,
        abi: shell.abi,
        segments: vec![segment(start, true), segment(start + page, false)],
        other_program_headers: 0,
        patches: shell
            .patchable
            .iter()
            .map(|field| hirsel_rt_host::native_kit::shell::Patch { field: *field })
            .collect(),
        unwind_anchor: shell.unwind_anchors.iter().next().copied(),
        relro_growth: 0,
        imports: EXPORTS.iter().map(|name| (*name).to_owned()).collect(),
        exports: [DIRECT_ENTRY.to_owned()].into(),
    }
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn native_kit_shell_image_real_shell_binds_admits_and_accepts_a_plan_at_its_window() {
    let bytes = shell_bytes();
    let shell = read_shell_image(X86, &bytes).unwrap();
    assert_eq!(shell.image, digest(&bytes));
    let exports: Vec<&str> = shell.exports.iter().map(String::as_str).collect();
    assert_eq!(exports, EXPORTS);
    assert_eq!(
        &bytes[usize::try_from(shell.patchable[0].start).unwrap()..][..16],
        X86_64_ENTRY_STUB
    );
    // Appended bytes start past the whole shell file and every shell page.
    assert!(shell.geometry.addresses.start >= shell.geometry.file_extent);
    assert!(
        shell
            .geometry
            .occupied
            .iter()
            .all(|range| range.end().unwrap() <= shell.geometry.addresses.start)
    );
    let kit = admitted(&shell);
    let verified = validate_target_shell(&shell, &kit, &plan(&shell)).unwrap();
    assert_eq!(verified.shell(), kit.inputs[&KitInput::TargetShell]);
    assert_eq!(verified.image(), digest(&bytes));
    verify_shell_image(&shell, &bytes).unwrap();
    eprintln!(
        "shell image {} bytes sha256 {}; descriptor {}; page {:#x}; window {:#x}+{:#x}; patchable {:?}; unwind {:?}",
        bytes.len(),
        hex(&shell.image),
        hex(&shell.digest()),
        shell.geometry.page_align,
        shell.geometry.addresses.start,
        shell.geometry.addresses.len,
        shell.patchable,
        shell.unwind_anchors,
    );
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn native_kit_shell_image_substituted_bytes_are_refused_against_the_bound_shell() {
    let bytes = shell_bytes();
    let shell = read_shell_image(X86, &bytes).unwrap();
    let kit = admitted(&shell);
    // One byte of runtime code changed, outside every declared field.
    let mut code = bytes.clone();
    code[usize::try_from(shell.patchable[0].start).unwrap() - 32] ^= 0x01;
    let substituted = read_shell_image(X86, &code).unwrap();
    assert_ne!(substituted.image, shell.image);
    assert_eq!(
        verify_shell_image(&shell, &code),
        Err(ShellImageRefusal::Substituted)
    );
    assert_eq!(
        validate_target_shell(&substituted, &kit, &plan(&substituted)),
        Err(ShellRefusal::Tampered)
    );
    // An extra byte past the shell.
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(
        verify_shell_image(&shell, &longer),
        Err(ShellImageRefusal::Substituted)
    );
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn native_kit_shell_image_filled_or_altered_shells_are_refused() {
    let bytes = shell_bytes();
    let shell = read_shell_image(X86, &bytes).unwrap();
    let entry = usize::try_from(shell.patchable[0].start).unwrap();
    let data = usize::try_from(shell.patchable[1].start).unwrap();
    let edited = |edit: &dyn Fn(&mut Vec<u8>)| {
        let mut copy = bytes.clone();
        edit(&mut copy);
        read_shell_image(X86, &copy)
    };
    // A prior program's entry jump left in the field.
    assert_eq!(
        edited(&|b| b[entry..entry + 5].copy_from_slice(&[0xe9, 0x10, 0, 0, 0])),
        Err(ShellImageRefusal::EntryNotInitial)
    );
    // A prior program's data left in the reservation.
    assert_eq!(
        edited(&|b| b[data + 4095] = 1),
        Err(ShellImageRefusal::DataNotZero)
    );
    // A renamed export no longer names the function its slot holds.
    let name = find(
        &bytes,
        b"hirsel_core_main_error\0hirsel_core_os_run_output_streams\0hirsel_core_os_run_without_digest",
    );
    assert_eq!(
        edited(&|b| b[name + 21] = b'x'),
        Err(ShellImageRefusal::Relocation { slot: 0 })
    );
    // Export names out of order.
    assert_eq!(
        edited(&|b| b[name..name + 6].copy_from_slice(b"zirsel")),
        Err(ShellImageRefusal::Names)
    );
    assert_eq!(
        edited(&|b| b[18] = 183),
        Err(ShellImageRefusal::Header("machine"))
    );
    assert!(matches!(
        read_shell_image(X86, &bytes[..bytes.len() - 1]),
        Err(ShellImageRefusal::Truncated(_))
    ));
    assert_eq!(
        read_shell_image(Target::Aarch64Linux, &bytes),
        Err(ShellImageRefusal::UnsupportedTarget(Target::Aarch64Linux))
    );
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn native_kit_shell_image_missing_or_misbound_shells_are_refused() {
    let bytes = shell_bytes();
    let shell = read_shell_image(X86, &bytes).unwrap();
    let producer = kit(1, X86, &EXECUTION);

    // Missing: a target kit with its provider but no shell.
    let unbound = kit(2, X86, &[KitInput::Provider]);
    let pinned = edge(STANDALONE, &producer, &unbound);
    assert_eq!(
        admit_edge(STANDALONE, X86, X86, &pinned, &producer, Some(&unbound)),
        Err(KitRefusal::MissingInput {
            side: Side::Target,
            input: KitInput::TargetShell,
        })
    );

    // A descriptor that differs from the bound one in a single export.
    let kit_bound = admitted(&shell);
    let mut widened = shell.clone();
    widened.exports.insert("hirsel_core_run".to_owned());
    assert_eq!(
        validate_target_shell(&widened, &kit_bound, &plan(&shell)),
        Err(ShellRefusal::Tampered)
    );

    // The wrong role: a packed-image layout's target kit holds no shell grant.
    let packed = Role::DirectLayout { standalone: false };
    let mut target = kit(2, X86, &[KitInput::Provider]);
    bind_target_shell(&mut target, &shell).unwrap();
    let pinned = edge(packed, &producer, &target);
    let packed_kit = admit_edge(packed, X86, X86, &pinned, &producer, Some(&target))
        .unwrap()
        .target
        .unwrap();
    assert_eq!(
        validate_target_shell(&shell, &packed_kit, &plan(&shell)),
        Err(ShellRefusal::Role {
            side: Side::Target,
            role: packed,
        })
    );

    // The wrong target kit.
    let mut arm = kit(2, Target::Aarch64Linux, &[KitInput::Provider]);
    let before = arm.inventory_digest();
    assert_eq!(
        bind_target_shell(&mut arm, &shell),
        Err(ShellRefusal::Target {
            shell: X86,
            required: Target::Aarch64Linux,
        })
    );
    assert_eq!(arm.inventory_digest(), before);
}
