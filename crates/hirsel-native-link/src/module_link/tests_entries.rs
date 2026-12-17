use super::*;

#[test]
fn explicit_local_callables_replace_suffix_recognition_and_reject_conflicts() {
    let make_obj = |explicit_desc: &str, unlisted_desc: &str| {
        let mut obj = x86();
        let entry_code = [
            0x48, 0x8d, 0x05, 0, 0, 0, 0, // lea rax, [rip + explicit_desc]
            0x48, 0x8d, 0x0d, 0, 0, 0, 0, // lea rcx, [rip + unlisted_desc]
            0xc3,
        ];
        let text_entry = section(&mut obj, ".text.entry", SectionKind::Text, &entry_code, 16);
        let text_local = section(&mut obj, ".text.local", SectionKind::Text, &[0xc3], 16);
        let text_unlisted = section(&mut obj, ".text.unlisted", SectionKind::Text, &[0xc3], 16);
        let desc_a = section(
            &mut obj,
            ".rodata.explicit",
            SectionKind::ReadOnlyData,
            &[0u8; hirsel_mod::DESCRIPTOR],
            8,
        );
        let desc_b = section(
            &mut obj,
            ".rodata.unlisted",
            SectionKind::ReadOnlyData,
            &[0u8; hirsel_mod::DESCRIPTOR],
            8,
        );
        symbol(
            &mut obj,
            ENTRY,
            Some((text_entry, entry_code.len() as u64)),
            true,
        );
        let local_fn = symbol(&mut obj, "local_fn", Some((text_local, 1)), true);
        let unlisted_fn = symbol(&mut obj, "unlisted_fn", Some((text_unlisted, 1)), true);
        let desc_a_sym = symbol(
            &mut obj,
            explicit_desc,
            Some((desc_a, hirsel_mod::DESCRIPTOR as u64)),
            true,
        );
        let desc_b_sym = symbol(
            &mut obj,
            unlisted_desc,
            Some((desc_b, hirsel_mod::DESCRIPTOR as u64)),
            true,
        );
        relocate(&mut obj, text_entry, 3, desc_a_sym, elf::R_X86_64_PC32, -4);
        relocate(&mut obj, text_entry, 10, desc_b_sym, elf::R_X86_64_PC32, -4);
        relocate(&mut obj, desc_a, 0, local_fn, elf::R_X86_64_PC64, 0);
        relocate(&mut obj, desc_b, 0, unlisted_fn, elf::R_X86_64_PC64, 0);
        obj.write().unwrap()
    };

    let bytes = make_obj(
        "explicit_local_descriptor",
        "hbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb$pack_callable",
    );
    let local_id = ContentHash([0x42; 32]);
    let designated = [LocalCallable {
        identity: local_id,
        descriptor: "explicit_local_descriptor",
    }];
    let image = link(header(), &[&bytes], &root(), &designated, vec![], None).unwrap();
    let locals: Vec<_> = image
        .entries
        .iter()
        .filter(|e| e.role == hirsel_mod::EntryRole::LocalCallable)
        .collect();
    assert_eq!(
        locals.len(),
        1,
        "only the explicitly designated callable is recorded"
    );
    assert_eq!(locals[0].identity, local_id);

    let without = link(header(), &[&bytes], &root(), &[], vec![], None).unwrap();
    assert!(
        without
            .entries
            .iter()
            .all(|e| e.role != hirsel_mod::EntryRole::LocalCallable),
        "suffix recognition must not synthesize local callables"
    );

    let conflict = [
        LocalCallable {
            identity: ContentHash([0x42; 32]),
            descriptor: "explicit_local_descriptor",
        },
        LocalCallable {
            identity: ContentHash([0x43; 32]),
            descriptor: "explicit_local_descriptor",
        },
    ];
    assert!(link(header(), &[&bytes], &root(), &conflict, vec![], None).is_err());

    let bad_root = [Root {
        role: hirsel_mod::EntryRole::LocalCallable,
        identity: local_id,
        symbol: "local_fn",
        descriptor: Some("explicit_local_descriptor"),
        signature: ContentHash([0; 32]),
        waits: false,
    }];
    assert!(link(header(), &[&bytes], &bad_root, &[], vec![], None).is_err());

    let members = [Arc::new(LinkMember::read(&bytes).unwrap())];
    let mut layout = Layout::default();
    link_members(
        header(),
        &members,
        &root(),
        &designated,
        vec![],
        None,
        Some(&mut layout),
    )
    .unwrap();
    assert!(layout.edit(header(), &members, &root(), &[]).is_err());
    assert!(
        layout
            .edit(header(), &members, &root(), &designated)
            .is_ok()
    );
}

#[test]
fn development_binding_retains_only_its_private_constructor() {
    use hirsel_mod::{DevBinding, EntryRole};

    let mut obj = x86();
    let code = [
        0x48, 0x8b, 0x05, 0, 0, 0, 0, 0x48, 0x8d, 0x0d, 0, 0, 0, 0, 0xc3,
    ];
    let entry = section(&mut obj, ".text.entry", SectionKind::Text, &code, 16);
    let registration = symbol(&mut obj, ENTRY, Some((entry, code.len() as u64)), true);
    let getter = symbol(&mut obj, "hirsel_core_installed_bindings", None, true);
    relocate(&mut obj, entry, 3, getter, elf::R_X86_64_REX_GOTPCRELX, -4);
    let descriptor = |obj: &mut Object<'_>, name: &str, target| {
        let data = section(
            obj,
            &format!(".rodata.{name}"),
            SectionKind::ReadOnlyData,
            &[0; hirsel_mod::DESCRIPTOR],
            8,
        );
        let id = symbol(obj, name, Some((data, hirsel_mod::DESCRIPTOR as u64)), true);
        relocate(obj, data, 0, target, elf::R_X86_64_PC64, 0);
        id
    };
    descriptor(&mut obj, "registration", registration);
    let handoff = descriptor(&mut obj, "handoff", registration);
    relocate(&mut obj, entry, 10, handoff, elf::R_X86_64_PC32, -4);
    for name in [hirsel_mod::SERVING_FACTORY, "private", "unused"] {
        let text = section(
            &mut obj,
            &format!(".text.{name}"),
            SectionKind::Text,
            &[0xc3],
            16,
        );
        let body = symbol(&mut obj, name, Some((text, 1)), true);
        descriptor(&mut obj, &format!("{name}_descriptor"), body);
    }
    let bytes = obj.write().unwrap();
    let hash = |i| ContentHash([i; 32]);
    let dev = DevBinding {
        config: hash(1),
        constructor: hash(2),
        table: hash(3),
        supply: hash(4),
        output: hash(5),
    };
    let [activation] = root();
    let roots = [
        Root {
            role: EntryRole::Activation,
            descriptor: Some("registration"),
            ..activation
        },
        Root {
            role: EntryRole::ServingFactory,
            identity: hash(8),
            symbol: hirsel_mod::SERVING_FACTORY,
            descriptor: None,
            signature: hash(9),
            waits: false,
        },
    ];
    let locals = [
        LocalCallable {
            identity: hash(6),
            descriptor: "handoff",
        },
        LocalCallable {
            identity: hash(7),
            descriptor: "unused_descriptor",
        },
        LocalCallable {
            identity: dev.constructor,
            descriptor: "private_descriptor",
        },
    ];
    let build = |roots: &[Root<'_>], locals: &[LocalCallable<'_>]| {
        let binding = Binding {
            table: (8, 8),
            table_type: Some(dev.table),
            handoff: Some((hash(6), dev.table, dev.output)),
            accessors: [Some(hash(6)); 3],
            dev: Some(dev),
            ..Binding::default()
        };
        link(header(), &[&bytes], roots, locals, vec![], Some(binding))
    };
    let image = build(&roots, &locals).unwrap();
    let mut constructors = image
        .entries
        .iter()
        .filter(|row| row.identity == dev.constructor);
    let kept = constructors.next().unwrap();
    assert_eq!(kept.role, EntryRole::LocalCallable);
    assert!(constructors.next().is_none());
    assert!(
        image
            .data_fixups
            .iter()
            .any(|fixup| fixup.site == kept.descriptor
                && fixup.kind == Kind::Rel64Text
                && fixup.addend == i64::from(kept.text))
    );
    assert!(!image.entries.iter().any(|row| row.identity == hash(7)));
    assert!(!image.names.iter().any(|name| name == "unused"));
    assert_eq!(
        build(&roots, &locals[..2]).err().as_deref(),
        Some("missing development constructor")
    );
    let mut ambiguous = locals;
    ambiguous[1].identity = dev.constructor;
    assert_eq!(
        build(&roots, &ambiguous).err().as_deref(),
        Some("conflicting development constructor descriptors")
    );
    let bad_root = Root {
        role: EntryRole::LocalCallable,
        identity: dev.constructor,
        symbol: "private",
        descriptor: Some("private_descriptor"),
        signature: ContentHash::default(),
        waits: false,
    };
    assert_eq!(
        build(&[bad_root], &locals).err().as_deref(),
        Some("local callables must be designated separately from roots")
    );
}
