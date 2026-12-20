use super::*;

#[test]
fn serving_pool_refuses_a_mask_that_admits_exec() {
    let refused = ServingInstaller::new(Config {
        mask: Mask::of(&[
            Class::Pure,
            Class::Metered,
            Class::Task,
            Class::Provider,
            Class::Exec,
        ]),
        ..config()
    });
    assert_eq!(refused.err(), Some(Refusal::Unsupported));
}

#[test]
fn serving_mask_applies_before_interning() {
    let installer = ServingInstaller::new(Config {
        mask: Mask::of(&[Class::Launch]),
        ..config()
    });
    if !host::slab() {
        assert_eq!(installer.err(), Some(Refusal::Unsupported));
        return;
    }
    let installer = installer.unwrap();
    let row = hirsel_mod::row("hirsel_core_launch_word").unwrap();
    let mut module = image(1);
    module.imports[0] = row;
    let bytes = module.encode();
    let digest = hirsel_mod::digest(&bytes);
    assert_eq!(
        installer.install(&bytes, digest).err(),
        Some(Refusal::Import(row))
    );
    let loader = installer.loader();
    loader.admit_module(&bytes).unwrap();
    let _ordinary = loader.image(&bytes, true).unwrap();
    assert_eq!(
        installer.install(&bytes, digest).err(),
        Some(Refusal::Import(row))
    );
}

#[test]
fn guest_loaders_refuse_private_runner_rows() {
    let installer = ServingInstaller::new(Config {
        mask: Mask::of(&[Class::Pure, Class::Metered, Class::Task, Class::Provider]),
        ..config()
    });
    if !host::slab() {
        assert_eq!(installer.err(), Some(Refusal::Unsupported));
        return;
    }
    let installer = installer.unwrap();
    let loader = installer.loader();
    let rows = hirsel_mod::ROWS
        .iter()
        .enumerate()
        .filter(|(i, _)| hirsel_mod::private_runner_row(*i as u32));
    let mut checked = Vec::new();
    for (index, &(symbol, _)) in rows {
        checked.push(symbol);
        let row = index as u32;
        let mut program = image(u64::from(row));
        program.imports[0] = row;
        let key = program.header.key();
        let bytes = program.encode();
        let before = loader.installed();
        let direct = loader.load_entry_raw(&bytes, &IDENTITY, &LEAF, false, true);
        let admission = loader.admit_module(&bytes);
        assert_eq!(
            (direct.err(), admission.err()),
            (Some(Refusal::Import(row)), Some(Refusal::Import(row))),
            "{symbol}"
        );
        assert_eq!(loader.installed(), before);
        let digest = hirsel_mod::digest(&bytes);
        assert_eq!(
            installer.install(&bytes, ContentHash([0; 32])).err(),
            Some(Refusal::NotAdmitted)
        );
        assert_eq!(loader.installed(), before);
        let _installed = installer.install(&bytes, digest).unwrap();
        loader.admit(key, digest);
        assert_eq!(
            loader
                .load_by_key(&key, &IDENTITY, &LEAF, false, true)
                .err(),
            Some(Refusal::Import(row))
        );
    }
    let mut expected = vec![
        "hirsel_core_adopt_bindings",
        "hirsel_core_class_install_fields",
        "hirsel_core_prepare_fields",
        "hirsel_core_prepare_session",
        "hirsel_core_class_install_reply",
        "hirsel_core_front_session",
        "hirsel_core_installed_bindings",
        "hirsel_core_lifecycle_session",
        "hirsel_core_release_bindings",
        "hirsel_core_seat_right",
        "hirsel_core_serving_entry",
        "hirsel_core_serving_fields",
        "hirsel_core_staged_bindings",
        "hirsel_core_startup_scratch",
    ];
    for kind in hirsel_mod::RegistrationKind::ALL {
        expected.extend(kind.operations().iter().map(|op| op.symbol().name()));
    }
    expected.sort_unstable();
    assert_eq!(checked, expected);
}
