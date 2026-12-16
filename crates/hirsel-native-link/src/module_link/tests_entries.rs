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
