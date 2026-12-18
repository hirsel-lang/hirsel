//! Image laws over the linked base, live and Exec shells for Linux x86-64
//! and AArch64. Run with `//tools/target-shell:image-laws`.

use crate::native_kit_laws::{EXECUTION, edge, kit};
use hirsel_core_layout::Target;
use hirsel_rt_host::native_kit::inventory::{InventoryError, KitFiles};
use hirsel_rt_host::native_kit::shell::image::{
    DIRECT_ENTRY, ShellImageRefusal, X86_64_ENTRY_STUB, read_shell_image, verify_shell_image,
};
use hirsel_rt_host::native_kit::shell::{
    LayoutGeometry, LoadSegment, Protection, ShellImage, ShellRefusal, bind_target_shell,
    validate_target_shell,
};
use hirsel_rt_host::native_kit::{
    AdmittedKit, Engine, Kit, KitInput, KitRefusal, Role, Side, admit_edge, digest, operation_table,
};
use object::Object;
use std::path::{Path, PathBuf};

const X86: Target = Target::X86_64Linux;
const ARM: Target = Target::Aarch64Linux;
const STANDALONE: Role = Role::DirectLayout { standalone: true };
/// The shared runtime surface exported by both Linux startup objects.
const EXPORTS: [&str; 57] = [
    "hirsel_core_alloc",
    "hirsel_core_cancel",
    "hirsel_core_cause_next",
    "hirsel_core_cause_value",
    "hirsel_core_causes_drop",
    "hirsel_core_causes_take",
    "hirsel_core_check_cancel",
    "hirsel_core_data_decode",
    "hirsel_core_exec_signal",
    "hirsel_core_exec_spawn",
    "hirsel_core_exec_wait",
    "hirsel_core_fail_causes",
    "hirsel_core_frame_admit",
    "hirsel_core_frame_refund",
    "hirsel_core_free",
    "hirsel_core_free_box",
    "hirsel_core_free_value",
    "hirsel_core_host_clock",
    "hirsel_core_host_dir_entry",
    "hirsel_core_host_dir_restrict",
    "hirsel_core_host_recv_bounded",
    "hirsel_core_join",
    "hirsel_core_limit_enter",
    "hirsel_core_limit_exit",
    "hirsel_core_main_error",
    "hirsel_core_os_run_output_streams",
    "hirsel_core_os_run_with_sources",
    "hirsel_core_os_run_without_digest",
    "hirsel_core_raise",
    "hirsel_core_raise_builtin",
    "hirsel_core_raise_capacity",
    "hirsel_core_raise_string",
    "hirsel_core_refund",
    "hirsel_core_refunds_drain",
    "hirsel_core_release",
    "hirsel_core_release_buffer",
    "hirsel_core_release_buffer_enqueue",
    "hirsel_core_resource_release",
    "hirsel_core_resource_stage",
    "hirsel_core_socket_drop",
    "hirsel_core_spawn",
    "hirsel_core_stack_out",
    "hirsel_core_step_catch",
    "hirsel_core_step_enter",
    "hirsel_core_step_enter_at",
    "hirsel_core_step_enter_clamped",
    "hirsel_core_step_leave",
    "hirsel_core_step_out",
    "hirsel_core_step_remaining",
    "hirsel_core_task_drop",
    "hirsel_core_task_release",
    "hirsel_core_try_join",
    "hirsel_core_work_begin",
    "hirsel_core_work_next",
    "hirsel_core_work_open",
    "hirsel_core_work_progress",
    "hirsel_core_work_steps",
];

pub(crate) fn shell_bytes(target: Target) -> Vec<u8> {
    std::fs::read(path(target, KitInput::TargetShell)).unwrap()
}

fn find(haystack: &[u8], needle: &[u8]) -> usize {
    let mut at = haystack.windows(needle.len()).enumerate();
    let (first, _) = at.find(|(_, window)| *window == needle).unwrap();
    assert!(at.all(|(_, window)| window != needle), "ambiguous needle");
    first
}

fn path(target: Target, input: KitInput) -> PathBuf {
    let name = match (target, input) {
        (X86, KitInput::Kernel) => "HIRSEL_KIT_KERNEL",
        (X86, KitInput::Provider) => "HIRSEL_KIT_PROVIDER",
        (X86, KitInput::Supervisor) => "HIRSEL_KIT_SUPERVISOR",
        (X86, KitInput::Loader) => "HIRSEL_KIT_LOADER",
        (X86, KitInput::Engine(Engine::Cranelift)) => "HIRSEL_KIT_CRANELIFT",
        (X86, KitInput::Engine(Engine::Llvm)) => "HIRSEL_KIT_LLVM",
        (X86, KitInput::Engine(Engine::Wasm)) => "HIRSEL_KIT_WASM",
        (X86, KitInput::TargetShell) => "HIRSEL_TARGET_SHELL_X86_64",
        (ARM, KitInput::Provider) => "HIRSEL_KIT_PROVIDER_AARCH64",
        (ARM, KitInput::TargetShell) => "HIRSEL_TARGET_SHELL_AARCH64",
        _ => panic!("unexpected input {input:?} for {target:?}"),
    };
    let path = std::env::var_os(name).unwrap_or_else(|| panic!("missing Buck input {name}"));
    Path::new("../..").join(path)
}

fn files(role: Role, side: Side, target: Target) -> KitFiles {
    KitFiles {
        target,
        inputs: role
            .consumes(side)
            .into_iter()
            .map(|input| (input, path(target, input)))
            .collect(),
    }
}

pub(crate) fn inventory(role: Role, side: Side, target: Target) -> Kit {
    let files = files(role, side, target);
    let origin = digest(&std::fs::read(&files.inputs[&KitInput::Provider]).unwrap());
    files
        .inventory(
            side,
            origin,
            operation_table(&[role.operation()]),
            [(role, role.authority(side))].into(),
        )
        .unwrap()
}

/// Inspect the object members independently of the kit builder. Rust metadata
/// may also be present, but it cannot stand in for a target code object.
fn check_archive(bytes: &[u8], target: Target) {
    let archive = object::read::archive::ArchiveFile::parse(bytes).unwrap();
    let mut code = false;
    for member in archive.members() {
        let member = member.unwrap();
        if !member.name().ends_with(b".o") {
            continue;
        }
        let object = object::File::parse(member.data(bytes).unwrap()).unwrap();
        let arch = match target.arch() {
            hirsel_core_layout::Arch::X86_64 => object::Architecture::X86_64,
            hirsel_core_layout::Arch::Aarch64 => object::Architecture::Aarch64,
        };
        assert_eq!(object.architecture(), arch);
        code = true;
    }
    assert!(code, "expected a linkable archive for {target:?}");
}

/// Both sides of the layout use the real build artifacts. The shell
/// descriptor the writer uses must match the one derived by the inventory.
fn admitted_bound(shell: &ShellImage) -> AdmittedKit {
    let producer = inventory(STANDALONE, Side::Producer, X86);
    let mut target = inventory(STANDALONE, Side::Target, shell.target);
    bind_target_shell(&mut target, shell).unwrap();
    let pins = edge(STANDALONE, &producer, &target);
    admit_edge(
        STANDALONE,
        X86,
        shell.target,
        &pins,
        &producer,
        Some(&target),
    )
    .unwrap()
    .target
    .unwrap()
}

pub(crate) fn admitted(shell: &ShellImage) -> AdmittedKit {
    let target = inventory(STANDALONE, Side::Target, shell.target);
    assert_eq!(target.inputs[&KitInput::TargetShell], shell.digest());
    admitted_bound(shell)
}

#[test]
#[ignore = "reads the built kit; run //tools/target-shell:image-laws"]
fn native_kit_real_inputs_bind_each_side_and_only_the_requested_engine() {
    for role in [STANDALONE, Role::DirectEmit]
        .into_iter()
        .chain(Engine::ALL.map(|engine| Role::ModuleGen { engine }))
    {
        let producer = inventory(role, Side::Producer, X86);
        let target = inventory(role, Side::Target, X86);
        let pins = edge(role, &producer, &target);
        let admitted = admit_edge(role, X86, X86, &pins, &producer, Some(&target)).unwrap();
        assert_eq!(admitted.producer.inputs, producer.inputs);
        assert_eq!(admitted.target.unwrap().inputs, target.inputs);
        for (side, kit) in [(Side::Producer, &producer), (Side::Target, &target)] {
            for (&input, &pin) in &kit.inputs {
                if input != KitInput::TargetShell {
                    let bytes = std::fs::read(path(kit.target, input)).unwrap();
                    if input == KitInput::Engine(Engine::Llvm) {
                        assert!(bytes.starts_with(b"\x7fELF"));
                    } else {
                        check_archive(&bytes, kit.target);
                    }
                    assert_eq!(pin, digest(&bytes));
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
fn plan(shell: &ShellImage) -> LayoutGeometry {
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
        target: shell.target,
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
    let bytes = shell_bytes(X86);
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
    for target in [X86, ARM] {
        let bytes = shell_bytes(target);
        let shell = read_shell_image(target, &bytes).unwrap();
        let kit = admitted(&shell);
        // One byte of runtime code changed, outside every declared field.
        let mut code = bytes.clone();
        code[usize::try_from(shell.patchable[0].start).unwrap() - 32] ^= 0x01;
        let substituted = read_shell_image(target, &code).unwrap();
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
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn native_kit_shell_image_filled_or_altered_shells_are_refused() {
    let bytes = shell_bytes(X86);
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
    let name = find(&bytes, EXPORTS.join("\0").as_bytes());
    assert_eq!(
        edited(&|b| b[name + EXPORTS[0].len() - 1] = b'x'),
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
        Err(ShellImageRefusal::Header("machine"))
    );
    assert_eq!(
        read_shell_image(Target::Aarch64Darwin, &bytes),
        Err(ShellImageRefusal::UnsupportedTarget(Target::Aarch64Darwin))
    );
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn native_kit_shell_image_missing_or_misbound_shells_are_refused() {
    let bytes = shell_bytes(X86);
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
    widened
        .descriptor
        .exports
        .insert("hirsel_core_run".to_owned());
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

#[test]
#[ignore = "reads the built kit; run //tools/target-shell:image-laws"]
fn native_kit_cross_target_uses_its_own_provider_and_shell() {
    let producer = inventory(STANDALONE, Side::Producer, X86);
    let target = inventory(STANDALONE, Side::Target, ARM);
    let pins = edge(STANDALONE, &producer, &target);
    let admit = |kit: &Kit| admit_edge(STANDALONE, X86, ARM, &pins, &producer, Some(kit));
    let admitted = admit(&target).unwrap();
    let provider = std::fs::read(path(ARM, KitInput::Provider)).unwrap();
    check_archive(&provider, ARM);
    assert_eq!(target.inputs[&KitInput::Provider], digest(&provider));
    assert_ne!(
        target.inputs[&KitInput::Provider],
        producer.inputs[&KitInput::Provider]
    );
    let bytes = shell_bytes(ARM);
    let shell = read_shell_image(ARM, &bytes).unwrap();
    assert_eq!(
        shell.exports.iter().map(String::as_str).collect::<Vec<_>>(),
        EXPORTS
    );
    let kit = admitted.target.unwrap();
    let verified = validate_target_shell(&shell, &kit, &plan(&shell)).unwrap();
    assert_eq!(verified.target(), ARM);
    assert_eq!(verified.image(), digest(&bytes));
    assert_eq!(verified.shell(), target.inputs[&KitInput::TargetShell]);
    assert_eq!(
        read_shell_image(X86, &bytes),
        Err(ShellImageRefusal::Header("machine"))
    );
    eprintln!(
        "AArch64 shell {} descriptor {} provider {}",
        hex(&shell.image),
        hex(&shell.digest()),
        hex(&digest(&provider))
    );

    let mut supplied = files(STANDALONE, Side::Target, ARM);
    let read = |files: &KitFiles| {
        files.inventory(
            Side::Target,
            target.origin,
            target.operation_table.clone(),
            target.approved.clone(),
        )
    };
    supplied
        .inputs
        .insert(KitInput::Provider, path(X86, KitInput::Provider));
    assert_eq!(
        admit(&read(&supplied).unwrap()),
        Err(KitRefusal::Inventory { side: Side::Target })
    );
    supplied.inputs.remove(&KitInput::Provider);
    assert!(
        matches!(read(&supplied), Err(InventoryError::Read(KitInput::Provider, error)) if error.kind() == std::io::ErrorKind::NotFound)
    );
    supplied
        .inputs
        .insert(KitInput::Provider, path(ARM, KitInput::Provider));
    supplied
        .inputs
        .insert(KitInput::TargetShell, path(X86, KitInput::TargetShell));
    assert!(matches!(
        read(&supplied),
        Err(InventoryError::Shell(ShellImageRefusal::Header("machine")))
    ));
}

#[test]
#[ignore = "reads the built kit; run //tools/target-shell:image-laws"]
fn native_kit_producer_rechecks_the_selected_engine_file() {
    let role = Role::ModuleGen {
        engine: Engine::Cranelift,
    };
    let producer = inventory(role, Side::Producer, X86);
    let target = inventory(role, Side::Target, ARM);
    let pins = edge(role, &producer, &target);
    let selected = KitInput::Engine(Engine::Cranelift);
    let mut supplied = files(role, Side::Producer, X86);
    let read = |files: &KitFiles| {
        files.inventory(
            Side::Producer,
            producer.origin,
            producer.operation_table.clone(),
            producer.approved.clone(),
        )
    };
    let empty = tempfile::NamedTempFile::new().unwrap();
    supplied
        .inputs
        .insert(KitInput::Engine(Engine::Llvm), empty.path().into());
    let actual = read(&supplied).unwrap();
    let admitted = admit_edge(role, X86, ARM, &pins, &actual, Some(&target)).unwrap();
    assert_eq!(
        admitted
            .producer
            .inputs
            .keys()
            .copied()
            .collect::<std::collections::BTreeSet<_>>(),
        role.consumes(Side::Producer)
    );
    supplied.inputs.insert(selected, empty.path().into());
    assert!(matches!(read(&supplied), Err(InventoryError::Empty(input)) if input == selected));
    supplied
        .inputs
        .insert(selected, path(X86, KitInput::Engine(Engine::Wasm)));
    assert_eq!(
        admit_edge(
            role,
            X86,
            ARM,
            &pins,
            &read(&supplied).unwrap(),
            Some(&target)
        ),
        Err(KitRefusal::Inventory {
            side: Side::Producer
        })
    );
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn native_kit_shell_reserves_space_for_the_moved_program_table() {
    for target in [X86, ARM] {
        let bytes = shell_bytes(target);
        let shell = read_shell_image(target, &bytes).unwrap();
        let kit = admitted(&shell);
        let mut layout = plan(&shell);
        assert_eq!(shell.geometry.reserved_program_headers, 2);
        layout.other_program_headers = 1;
        assert_eq!(
            validate_target_shell(&shell, &kit, &layout),
            Err(ShellRefusal::ProgramHeaders {
                needed: 3,
                reserved: 2
            })
        );
        let mut invalid = bytes.clone();
        let phoff = usize::try_from(u64::from_le_bytes(bytes[32..40].try_into().unwrap())).unwrap();
        assert_eq!(&bytes[phoff..phoff + 4], &6u32.to_le_bytes()); // PT_PHDR
        invalid[phoff + 32] ^= 1;
        assert_eq!(
            read_shell_image(target, &invalid),
            Err(ShellImageRefusal::Header("PT_PHDR"))
        );
        // The original count would fit the loader limit, the two extra rows would not.
        invalid = bytes.clone();
        let count = (65536u32 / 56 - 1) as u16;
        invalid[56..58].copy_from_slice(&count.to_le_bytes());
        assert_eq!(
            read_shell_image(target, &invalid),
            Err(ShellImageRefusal::HeaderReservation)
        );
        invalid = bytes.clone();
        let loader = invalid.windows(4).position(|w| w == b"/lib").unwrap();
        invalid[loader] ^= 1;
        assert_eq!(
            read_shell_image(target, &invalid),
            Err(ShellImageRefusal::Header("interpreter"))
        );
    }
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn arm_shell_checks_branch_window_entry_alignment_and_loader_pages() {
    use object::ObjectSection;
    let bytes = shell_bytes(ARM);
    let shell = read_shell_image(ARM, &bytes).unwrap();
    let kit = admitted(&shell);
    let file = object::File::parse(&*bytes).unwrap();
    let entry = file.section_by_name(".hirsel_host_entry").unwrap();
    let page = shell.geometry.page_align;
    assert_eq!(page, 65536);
    let end = entry.address() + (1 << 27);
    assert_eq!(shell.geometry.addresses.end(), Some(end));
    let mut near = plan(&shell);
    let code = &mut near.segments[0];
    code.address = end - end % page;
    code.memory_size = end - code.address;
    code.file_size = code.memory_size;
    validate_target_shell(&shell, &kit, &near).unwrap();
    near.segments[0].memory_size += 1;
    assert_eq!(
        validate_target_shell(&shell, &kit, &near),
        Err(ShellRefusal::OutOfRange { segment: 0 })
    );
    let word = |at| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    let entry_header = word(40) as usize + entry.index().0 * 64;
    let offset = word(entry_header + 24) as usize;
    let mut bad = bytes.clone();
    bad[offset] ^= 1;
    assert_eq!(
        read_shell_image(ARM, &bad),
        Err(ShellImageRefusal::EntryNotInitial)
    );
    bad = bytes.clone();
    bad[shell.patchable[1].start as usize] = 1;
    assert_eq!(
        read_shell_image(ARM, &bad),
        Err(ShellImageRefusal::DataNotZero)
    );
    // Keep both the mapping and the stub intact, shifting by half a word.
    bad = bytes.clone();
    bad.copy_within(offset..offset + 16, offset + 2);
    for at in [entry_header + 16, entry_header + 24] {
        bad[at..at + 8].copy_from_slice(&(word(at) + 2).to_le_bytes());
    }
    assert_eq!(
        read_shell_image(ARM, &bad),
        Err(ShellImageRefusal::Section(".hirsel_host_entry"))
    );
    let phoff = word(32) as usize;
    let header = |kind: u32| {
        (0..usize::from(u16::from_le_bytes(bytes[56..58].try_into().unwrap())))
            .map(|i| phoff + 56 * i)
            .find(|&at| bytes[at..at + 4] == kind.to_le_bytes())
            .unwrap()
    };
    bad = bytes.clone();
    let align = header(1) + 48;
    bad[align..align + 8].copy_from_slice(&4096u64.to_le_bytes());
    assert_eq!(
        read_shell_image(ARM, &bad),
        Err(ShellImageRefusal::Load { index: 0 })
    );
    bad = bytes.clone();
    let relro = header(0x6474_e552) + 40;
    bad[relro..relro + 8].copy_from_slice(&(word(relro) - 4096).to_le_bytes());
    assert_eq!(read_shell_image(ARM, &bad), Err(ShellImageRefusal::Relro));
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn task_shell_requires_the_live_abi_before_placement() {
    use hirsel_rt_host::native_kit::{Grant, GrantSet};
    let bases = Path::new("../..").join(std::env::var_os("HIRSEL_BASE_SHELLS").unwrap());
    for (target, triple) in [
        (X86, "x86_64-unknown-linux-gnu"),
        (ARM, "aarch64-unknown-linux-gnu"),
    ] {
        let bytes = shell_bytes(target);
        let shell = read_shell_image(target, &bytes).unwrap();
        let kit = admitted(&shell);
        let layout = plan(&shell);
        let base = std::fs::read(bases.join(triple).join("hirsel-target-shell")).unwrap();
        let base = read_shell_image(target, &base).unwrap();
        assert_ne!(base.abi, shell.abi);
        assert_ne!(base.digest(), shell.digest());
        let base_kit = admitted_bound(&base);
        for suffix in "spawn data_decode host_dir_entry host_dir_restrict".split(' ') {
            let unauthorized = format!("hirsel_core_{suffix}");
            let mut task = plan(&base);
            task.imports = [unauthorized.clone()].into();
            let err = Err(ShellRefusal::UnauthorizedImport(unauthorized));
            assert_eq!(validate_target_shell(&base, &base_kit, &task), err);
        }
        validate_target_shell(&shell, &kit, &layout).unwrap();
        assert_eq!(shell.exports, layout.imports);
        // Neither the opaque Exec object nor a recording or channel entry
        // is an authorized callable import.
        for name in [
            "hirsel_core_os_exec_ops",
            "hirsel_core_os_run_recording",
            "hirsel_core_channel_new",
        ] {
            let mut missing = layout.clone();
            missing.imports.insert(name.into());
            assert_eq!(
                validate_target_shell(&shell, &kit, &missing),
                Err(ShellRefusal::UnauthorizedImport(name.into()))
            );
        }
        let mut stale = layout.clone();
        stale.abi = base.abi;
        assert_eq!(
            validate_target_shell(&shell, &kit, &stale),
            Err(ShellRefusal::Abi)
        );
        let mut ungranted = kit.clone();
        ungranted.pin.grants = GrantSet::of(&[Grant::ExecutableOutput]);
        assert_eq!(
            validate_target_shell(&shell, &ungranted, &layout),
            Err(ShellRefusal::ProviderBindings)
        );
        let wrong = if target == X86 { ARM } else { X86 };
        let other = read_shell_image(wrong, &shell_bytes(wrong)).unwrap();
        assert_eq!(
            validate_target_shell(&shell, &admitted(&other), &layout),
            Err(ShellRefusal::Tampered)
        );
        verify_shell_image(&shell, &bytes).unwrap();
        let reused = read_shell_image(target, &bytes).unwrap();
        assert_eq!(
            validate_target_shell(&reused, &kit, &layout),
            validate_target_shell(&shell, &kit, &layout)
        );
    }
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn task_shell_rejects_stale_signatures_and_context_offsets_at_inventory() {
    for target in [X86, ARM] {
        let bytes = shell_bytes(target);
        let mut absent = bytes.clone();
        absent[find(&bytes, b".hirsel_task_abi\0") + 1] = b'x';
        assert_eq!(
            read_shell_image(target, &absent),
            Err(ShellImageRefusal::Missing(".hirsel_task_abi"))
        );
        for field in [
            "hirsel-direct-tasks-v2",
            "steps@16",
            "map_strong_key@96",
            "Body,Layout,u64)",
            "data_decode u8(ctx,ptr,ptr,u64,u64,u64,u64,u64,u64,u64,u64,u64,ptr,u64)",
            "host_dir_entry Outcome(ctx,u8,u64,ptr,ptr,u64)",
            "host_dir_restrict Outcome(ctx,u64,u8,u64)",
        ] {
            let mut stale = bytes.clone();
            stale[find(&bytes, field.as_bytes()) + field.len() - 1] ^= 1;
            let err = Err(ShellImageRefusal::Section(".hirsel_task_abi"));
            assert_eq!(read_shell_image(target, &stale), err);
        }
    }
}

fn exec_bytes(target: Target) -> Vec<u8> {
    let dir = Path::new("../..").join(std::env::var_os("HIRSEL_EXEC_SHELLS").unwrap());
    let triple = if target == X86 {
        "x86_64-unknown-linux-gnu"
    } else {
        "aarch64-unknown-linux-gnu"
    };
    std::fs::read(dir.join(triple).join("hirsel-target-shell")).unwrap()
}

const OBJECT: &str = "hirsel_core_os_exec_ops";
const SLOT: &str = "__hirsel_atom_exec_binding";
const MARKER: &str = ".hirsel_exec_binding";

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn exec_shell_requires_the_exact_relro_pair_and_loader_writes() {
    use object::{ObjectSection, ObjectSymbol};
    let mut failures = Vec::new();
    for target in [X86, ARM] {
        let bytes = exec_bytes(target);
        let image = read_shell_image(target, &bytes).unwrap();
        let elf = object::File::parse(&*bytes).unwrap();
        let section = |name| elf.section_by_name(name).unwrap();
        let offset = |name| section(name).file_range().unwrap().0 as usize;
        let address = |name| elf.symbol_by_name(name).unwrap().address();
        let word = |at| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let index = |name| offset(".symtab") + elf.symbol_by_name(name).unwrap().index().0 * 24;
        let slot = address(SLOT);
        let object = address(OBJECT);
        let binding = image.exec_binding.unwrap();
        assert_eq!((binding.slot, binding.object), (slot, object));
        assert_eq!(binding.relative, if target == X86 { 8 } else { 1027 });
        let table = address("__hirsel_atom_host_imports");
        let rela = offset(".rela.dyn");
        let rows = (rela..rela + section(".rela.dyn").size() as usize).step_by(24);
        let row = |site| rows.clone().find(|&at| word(at) == site).unwrap();
        let other = rows
            .clone()
            .find(|&at| {
                word(at) != object
                    && word(at) != slot
                    && !(table..table + 8 * 57).contains(&word(at))
            })
            .unwrap();
        let ph = |kind: u32| {
            (0..usize::from(u16::from_le_bytes(bytes[56..58].try_into().unwrap())))
                .map(|i| word(32) as usize + 56 * i)
                .find(|&at| bytes[at..at + 4] == kind.to_le_bytes())
                .unwrap()
        };
        let dynent = |tag| {
            (offset(".dynamic")..)
                .step_by(16)
                .find(|&at| word(at) == tag)
                .unwrap()
        };
        let mut check = |label: &str, at: usize, value: &[u8], expected| {
            let mut bad = bytes.clone();
            assert_ne!(&bad[at..at + value.len()], value);
            bad[at..at + value.len()].copy_from_slice(value);
            let result = read_shell_image(target, &bad).map(|_| ());
            eprintln!("{target:?} {label}: {result:?}, expected {expected:?}");
            if result != Err(expected) {
                failures.push((target, label.to_owned()));
            }
        };
        use ShellImageRefusal::{Missing, Section};
        let mut reject = |label, at, value: &[u8]| check(label, at, value, Section(MARKER));
        reject(
            "marker absent",
            find(&bytes, b".hirsel_exec_binding\0") + 1,
            b"x",
        );
        reject("slot absent", index(SLOT), &[0; 4]);
        for name in [SLOT, OBJECT] {
            let at = index(name);
            reject("duplicate", index("main"), &bytes[at..at + 4]);
        }
        reject("stale marker", offset(MARKER), b"x");
        reject("function", index(OBJECT) + 4, &[0x12]);
        let mut wrong = |label, at, value: u64| reject(label, at, &value.to_le_bytes());
        wrong("arbitrary RELRO", row(slot) + 16, table);
        wrong("slot points to function", row(slot) + 16, address("main"));
        wrong("object instead of slot", index(SLOT) + 8, object);
        wrong("slot outside image", index(SLOT) + 8, u64::MAX - 7);
        wrong("slot aliases function", index(SLOT) + 8, table);
        wrong("swapped slot", row(slot), object);
        wrong("PLT overlap", offset(".rela.plt"), object - 3);
        for site in [slot, object] {
            wrong("wrong type", row(site) + 8, 0);
            wrong("wrong symbol", row(site) + 8, word(row(site) + 8) | 1 << 32);
            wrong("wrong addend", row(site) + 16, object + 1);
            wrong("missing relocation", row(site), 0);
            for place in [site - 1, site + 1] {
                wrong("partial overlap", other, place);
            }
        }
        for site in [slot, object] {
            reject(
                "duplicate relocation",
                other,
                &bytes[row(site)..row(site) + 24],
            );
        }
        check(
            "missing tasks",
            find(&bytes, b".hirsel_task_abi\0") + 1,
            b"x",
            Missing(".hirsel_task_abi"),
        );
        check(
            "no DT_NULL",
            dynent(0),
            &1u64.to_le_bytes(),
            Section(".dynamic"),
        );
        check("wrong PT_DYNAMIC", ph(2) + 8, &[0; 8], Section(".dynamic"));
        check(
            "wrong DT_RELAENT",
            dynent(9) + 8,
            &16u64.to_le_bytes(),
            Section(".dynamic"),
        );
        check(
            "wrong DT_RELA",
            dynent(7) + 8,
            &[0; 8],
            Section(".rela.dyn"),
        );
        check(
            "wrong DT_RELASZ",
            dynent(8) + 8,
            &[0; 8],
            Section(".rela.dyn"),
        );
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
#[ignore = "reads the built shell; run //tools/target-shell:image-laws"]
fn exec_shell_pins_the_variant_but_refuses_placement() {
    for target in [X86, ARM] {
        let bytes = exec_bytes(target);
        let shell = read_shell_image(target, &bytes).unwrap();
        let live = read_shell_image(target, &shell_bytes(target)).unwrap();
        let producer = inventory(STANDALONE, Side::Producer, X86);
        let mut supplied = inventory(STANDALONE, Side::Target, target);
        bind_target_shell(&mut supplied, &shell).unwrap();
        let pins = edge(STANDALONE, &producer, &supplied);
        let kit = admit_edge(STANDALONE, X86, target, &pins, &producer, Some(&supplied))
            .unwrap()
            .target
            .unwrap();
        let mut layout = plan(&shell);
        let mut old = shell.descriptor.clone();
        old.abi = live.abi;
        let mut prior = supplied.clone();
        prior.inputs.insert(KitInput::TargetShell, old.digest());
        let old_pins = edge(STANDALONE, &producer, &prior);
        assert_eq!(
            admit_edge(
                STANDALONE,
                X86,
                target,
                &old_pins,
                &producer,
                Some(&supplied)
            ),
            Err(KitRefusal::Inventory { side: Side::Target })
        );
        let stale = admit_edge(STANDALONE, X86, target, &old_pins, &producer, Some(&prior))
            .unwrap()
            .target
            .unwrap();
        let expected = match target {
            X86 => "32a1653e759a266d63b6d9c179a6ecf1d50fb880c2f5bb1c4b909f419d07ffcb",
            _ => "3738fd842c474c45d1caa88160c9f40966aed91068918c3e4683482bf344c2b2",
        };
        assert_eq!(hex(&shell.abi), expected);
        assert_eq!(shell.exports, live.exports);
        eprintln!(
            "{target:?} old {} current {} ABI {}",
            hex(&old.digest()),
            hex(&shell.digest()),
            hex(&shell.abi)
        );
        assert_eq!(
            validate_target_shell(&shell, &stale, &layout),
            Err(ShellRefusal::Tampered)
        );
        assert_eq!(
            validate_target_shell(&live, &kit, &layout),
            Err(ShellRefusal::Tampered)
        );
        assert_eq!(
            validate_target_shell(&shell, &kit, &plan(&live)),
            Err(ShellRefusal::Abi)
        );
        assert_eq!(
            verify_shell_image(&shell, &shell_bytes(target)),
            Err(ShellImageRefusal::Substituted)
        );
        layout.relro_growth = shell.geometry.page_align;
        assert_eq!(
            validate_target_shell(&shell, &kit, &layout),
            Err(ShellRefusal::ExecClosed)
        );
        verify_shell_image(&shell, &bytes).unwrap();
        let reused = read_shell_image(target, &bytes).unwrap();
        assert_eq!(
            validate_target_shell(&reused, &kit, &layout),
            Err(ShellRefusal::ExecClosed)
        );
        layout.relro_growth = 0;
        assert_eq!(
            validate_target_shell(&reused, &kit, &layout),
            Err(ShellRefusal::RelroGrowth(0))
        );
        layout.imports.insert(OBJECT.into());
        assert_eq!(
            validate_target_shell(&reused, &kit, &layout),
            Err(ShellRefusal::UnauthorizedImport(OBJECT.into()))
        );
    }
}
