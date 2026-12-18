use super::*;
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_core_layout::{Fixed, Layout, Recipe};
use object::{Object as _, ObjectSection as _, ObjectSymbol as _};

fn emitted_reloc_names(bytes: &[u8]) -> std::collections::BTreeSet<String> {
    let file = object::File::parse(bytes).unwrap();
    let mut names = std::collections::BTreeSet::new();
    for section in file.sections() {
        for (_, reloc) in section.relocations() {
            if let object::RelocationTarget::Symbol(idx) = reloc.target()
                && let Ok(sym) = file.symbol_by_index(idx)
                && let Ok(name) = sym.name()
            {
                names.insert(name.trim_start_matches('_').to_owned());
            }
        }
    }
    names
}

#[test]
fn only_the_packed_factory_imports_serving_authority() {
    let dir = tempfile::tempdir().unwrap();
    let target = crate::host::HOST_TARGET;
    let options = NativeOptions::development(
        CompilerIdentity::new(ContentHash([0; 32])),
        target.triple().to_owned(),
        std::path::PathBuf::new(),
        crate::native::Link::Driver(std::path::PathBuf::new()),
        dir.path().join("entry.o"),
        dir.path().join("cas"),
    );
    let entry = hirsel_core_ir::normal::EntryParameter {
        ty: "core@1/places/ServingEntry".into(),
        name: "entry".into(),
        hub: None,
    };
    for name in ["main", "test", "describe", "install", "prepare", "factory"] {
        assert!(
            matches!(launch_plan(name, std::slice::from_ref(&entry), &options),
            Err(NativeStop::Entry(message)) if message.contains("unsupported provider"))
        );
    }
    let binding = EntryAbi {
        parameters: vec![],
        recipe: Recipe {
            layout: Layout::Fixed(Fixed {
                size: 0,
                align: 1,
                tag: None,
                offsets: vec![vec![]],
                niche: None,
            }),
            logical_size: Some(0),
            plain: true,
            has_buffer: false,
            drop: None,
        },
        exit_offset: None,
        error_text: None,
    };
    let launch = launch_plan("main", &[], &options).unwrap();
    let plan = |name: &str| {
        Plan::new(
            name.into(),
            format!("app@1/main/{name}"),
            &binding,
            None,
            true,
            &launch,
            &options,
        )
        .unwrap()
    };
    let bytes = plan("factory")
        .emit_place_entries(target, &plan("install"), &plan("prepare"), "preflight")
        .unwrap();
    let file = object::File::parse(bytes.as_slice()).unwrap();
    let mut imports = Vec::new();
    for section in file.sections() {
        for (offset, relocation) in section.relocations() {
            if let object::RelocationTarget::Symbol(idx) = relocation.target()
                && file
                    .symbol_by_index(idx)
                    .unwrap()
                    .name()
                    .unwrap()
                    .trim_start_matches('_')
                    == "hirsel_core_serving_entry"
            {
                let owner = file
                    .symbols()
                    .filter(|symbol| {
                        symbol.section_index() == Some(section.index())
                            && symbol.kind() == object::SymbolKind::Text
                            && symbol.address() <= section.address() + offset
                    })
                    .max_by_key(|symbol| symbol.address())
                    .unwrap();
                imports.push(owner.name().unwrap().trim_start_matches('_'));
            }
        }
    }
    assert_eq!(
        imports,
        [hirsel_mod::SERVING_FACTORY.trim_start_matches('_')]
    );
}

#[test]
fn omit_digest_entry_selection_for_standalone_and_digest_readers() {
    let dir = tempfile::tempdir().unwrap();
    let target = crate::host::HOST_TARGET.triple();
    let options = NativeOptions::development(
        CompilerIdentity::new(ContentHash([0; 32])),
        target.to_owned(),
        std::path::PathBuf::new(),
        crate::native::Link::Driver(std::path::PathBuf::new()),
        dir.path().join("entry.o"),
        dir.path().join("cas"),
    );
    let binding = empty_binding();
    let launch = launch_plan("main", &[], &options).unwrap();
    let sources = SourceMap::default();
    let emit_relocs = |plan: &Plan<'_>, uses: RuntimeUses| {
        let bytes = plan
            .emit(
                target,
                &sources,
                ContentHash([0; 32]),
                &[0; 32],
                &[0; 32],
                &[],
                (false, uses, (&[], &[])),
            )
            .unwrap();
        emitted_reloc_names(&bytes)
    };

    let no_digest_uses = RuntimeUses {
        no_launch_digest: true,
        ..RuntimeUses::default()
    };
    let digest_reader_uses = RuntimeUses {
        no_launch_digest: false,
        ..RuntimeUses::default()
    };
    let units_no_digest = RuntimeUses {
        spawns_units: true,
        no_launch_digest: true,
        ..RuntimeUses::default()
    };
    let units_digest_reader = RuntimeUses {
        spawns_units: true,
        no_launch_digest: false,
        ..RuntimeUses::default()
    };

    let static_unused = Plan::new(
        "h_entry".into(),
        "app@1/main/main".into(),
        &binding,
        None,
        true,
        &launch,
        &options,
    )
    .unwrap()
    .with_closed_image(true);
    assert!(static_unused.omit_digest(digest_reader_uses));
    assert!(static_unused.omit_digest(units_digest_reader));
    let relocs = emit_relocs(&static_unused, digest_reader_uses);
    assert!(relocs.contains("hirsel_core_os_run_output_streams"));
    assert!(!relocs.contains("hirsel_core_os_run_with_sources"));

    let post_llvm_dead = Plan::new(
        "h_entry".into(),
        "app@1/main/main".into(),
        &binding,
        None,
        false,
        &launch,
        &options,
    )
    .unwrap()
    .with_closed_image(true);
    assert!(post_llvm_dead.omit_digest(no_digest_uses));
    assert!(post_llvm_dead.omit_digest(units_no_digest));
    let relocs = emit_relocs(&post_llvm_dead, no_digest_uses);
    assert!(relocs.contains("hirsel_core_os_run_output_streams"));
    assert!(!relocs.contains("hirsel_core_os_run_with_sources"));

    assert!(!post_llvm_dead.omit_digest(digest_reader_uses));
    assert!(!post_llvm_dead.omit_digest(units_digest_reader));
    let relocs = emit_relocs(&post_llvm_dead, digest_reader_uses);
    assert!(relocs.contains("hirsel_core_os_run_with_sources"));
    assert!(!relocs.contains("hirsel_core_os_run_without_digest"));
    assert!(!relocs.contains("hirsel_core_os_run_output_streams"));

    let place_plan = Plan::new(
        "h_entry".into(),
        "app@1/main/main".into(),
        &binding,
        None,
        true,
        &launch,
        &options,
    )
    .unwrap()
    .with_closed_image(true)
    .with_place((true, None), &options)
    .unwrap();
    assert!(!place_plan.omit_digest(no_digest_uses));
    let relocs = emit_relocs(&place_plan, no_digest_uses);
    assert!(relocs.contains("hirsel_core_os_run_with_sources"));

    let open_plan = Plan::new(
        "h_entry".into(),
        "app@1/main/main".into(),
        &binding,
        None,
        false,
        &launch,
        &options,
    )
    .unwrap();
    assert!(!open_plan.omit_digest(no_digest_uses));

    let cleanup_plan = Plan::new(
        "h_entry".into(),
        "app@1/main/main".into(),
        &binding,
        Some("h_cleanup".into()),
        true,
        &launch,
        &options,
    )
    .unwrap()
    .with_closed_image(true);
    assert!(!cleanup_plan.omit_digest(no_digest_uses));
}

fn empty_binding() -> EntryAbi {
    EntryAbi {
        parameters: vec![],
        recipe: Recipe {
            layout: Layout::Fixed(Fixed {
                size: 0,
                align: 1,
                tag: None,
                offsets: vec![vec![]],
                niche: None,
            }),
            logical_size: Some(0),
            plain: true,
            has_buffer: false,
            drop: None,
        },
        exit_offset: None,
        error_text: None,
    }
}

#[test]
fn only_store_control_links_the_journal_opening_entry() {
    let dir = tempfile::tempdir().unwrap();
    let target = crate::host::HOST_TARGET.triple();
    let options = NativeOptions::development(
        CompilerIdentity::new(ContentHash([0; 32])),
        target.to_owned(),
        std::path::PathBuf::new(),
        crate::native::Link::Driver(std::path::PathBuf::new()),
        dir.path().join("entry.o"),
        dir.path().join("cas"),
    );
    let binding = empty_binding();
    let launch = launch_plan("main", &[], &options).unwrap();
    for (identity, control) in [
        ("platform@1/platform_main/store_control", true),
        ("app@1/platform_main/store_control", false),
        ("platform@1/platform_main/main", false),
    ] {
        let plan = Plan::new(
            "h_entry".into(),
            identity.into(),
            &binding,
            None,
            false,
            &launch,
            &options,
        )
        .unwrap();
        let uses = RuntimeUses {
            reads_seat: true,
            ..RuntimeUses::default()
        };
        let bytes = plan
            .emit(
                target,
                &SourceMap::default(),
                ContentHash([0; 32]),
                &[0; 32],
                &[0; 32],
                &[],
                (false, uses, (&[], &[])),
            )
            .unwrap();
        let names = emitted_reloc_names(&bytes);
        assert_eq!(
            names.contains("hirsel_core_os_store_control_activation"),
            control
        );
        assert_eq!(names.contains("hirsel_core_os_socket_activation"), !control);
    }
}

#[test]
fn only_live_compiler_grants_key_and_link_the_registered_reader() {
    use hirsel_core_ids::launch::GrantKind;
    let target = crate::host::HOST_TARGET.triple();
    let mut binding = empty_binding();
    binding
        .parameters
        .push(hirsel_core_ir::normal::EntryParameter {
            ty: "core@1/core/Compiler".into(),
            name: "compiler".into(),
            hub: None,
        });
    let build = |worker: &[u8], granted: bool, replay: bool| {
        let mut options = NativeOptions::development(
            CompilerIdentity::new(ContentHash([0; 32])),
            target.to_owned(),
            "/runtime.a".into(),
            crate::native::Link::Driver("/cc".into()),
            "/out".into(),
            "/cas".into(),
        );
        let digest = ContentHash::of_parts(hirsel_compiler::WORKER_DIGEST_DOMAIN, [worker]);
        options.source_worker = std::sync::Arc::new(std::sync::OnceLock::from(
            crate::native::options::SourceRegistration {
                target: target.into(),
                digest: Ok(Some(digest)),
            },
        ));
        if granted {
            options.grant_mask = GrantKind::Compiler.bit();
        }
        options.replay = replay.then(|| crate::native::ReplayPlan {
            path: "tape".into(),
            diagnose: false,
        });
        let launch = launch_plan("main", &binding.parameters, &options).unwrap();
        let plan = Plan::new(
            "h_entry".into(),
            "app@1/main/main".into(),
            &binding,
            None,
            false,
            &launch,
            &options,
        )
        .unwrap();
        let bytes = plan
            .emit(
                target,
                &SourceMap::default(),
                ContentHash([0; 32]),
                &[0; 32],
                &[0; 32],
                &[],
                (false, RuntimeUses::default(), (&[], &[])),
            )
            .unwrap();
        let designated = granted && !replay;
        assert_eq!(
            emitted_reloc_names(&bytes).contains("hirsel_core_os_compiler_table"),
            designated
        );
        assert_eq!(
            bytes.windows(32).any(|window| window == digest.0),
            designated
        );
        (
            crate::encode(&policy(&options)).unwrap(),
            crate::encode(&plan).unwrap(),
            bytes,
        )
    };
    for (granted, replay) in [(false, false), (true, false), (true, true)] {
        let a = build(b"reader a", granted, replay);
        let b = build(b"reader b", granted, replay);
        let stable = !granted || replay;
        assert_eq!(a.0 == b.0, stable);
        assert_eq!(a.1 == b.1, stable);
        assert_eq!(a.2 == b.2, stable);
    }
}

#[test]
fn only_live_loader_grants_reference_the_pool_opener() {
    use hirsel_core_net::{LaunchBinding, LaunchParameter};
    let dir = tempfile::tempdir().unwrap();
    let target = crate::host::HOST_TARGET.triple();
    let options = NativeOptions::development(
        CompilerIdentity::new(ContentHash([0; 32])),
        target.to_owned(),
        std::path::PathBuf::new(),
        crate::native::Link::Driver(std::path::PathBuf::new()),
        dir.path().join("entry.o"),
        dir.path().join("cas"),
    );
    let binding = empty_binding();
    let launch = launch_plan("main", &[], &options).unwrap();
    let replay = crate::native::ReplayPlan {
        path: "replay".into(),
        diagnose: false,
    };
    for (granted, replaying) in [(false, false), (true, false), (true, true)] {
        let parameters = [LaunchParameter {
            index: 0,
            name: "loader".into(),
            binding: LaunchBinding::Loader(granted.then(|| "metered".into())),
        }];
        let mut plan = Plan::new(
            "h_entry".into(),
            "app@1/main/main".into(),
            &binding,
            None,
            false,
            &launch,
            &options,
        )
        .unwrap();
        plan.parameters = &parameters;
        plan.replay = replaying.then_some(&replay);
        let bytes = plan
            .emit(
                target,
                &SourceMap::default(),
                ContentHash([0; 32]),
                &[0; 32],
                &[0; 32],
                &[],
                (false, RuntimeUses::default(), (&[], &[])),
            )
            .unwrap();
        let names = emitted_reloc_names(&bytes);
        assert_eq!(
            names.contains("hirsel_pack_open_pool"),
            granted && !replaying,
            "{names:?}"
        );
    }
}

/// The Place launch word is 1 with no linked allowance and allowance + 1 with one
/// (launch.md, a standalone image uses its linked allowance if present), so an
/// omitted `place.n_place` must not link the default as if it were supplied.
#[test]
fn place_launch_word_links_only_a_supplied_allowance() {
    use hirsel_config_schema::launch::PLACE_DEFAULT_BYTES;
    let dir = tempfile::tempdir().unwrap();
    let target = crate::host::HOST_TARGET.triple();
    let binding = empty_binding();
    let sources = SourceMap::default();
    let linked = |allowance: Option<u64>, place_root: Option<u64>| {
        let mut options = NativeOptions::development(
            CompilerIdentity::new(ContentHash([0; 32])),
            target.to_owned(),
            std::path::PathBuf::new(),
            crate::native::Link::Driver(std::path::PathBuf::new()),
            dir.path().join("entry.o"),
            dir.path().join("cas"),
        );
        options.place_allowance = allowance;
        options.default_place_root = place_root;
        let launch = launch_plan("main", &[], &options).unwrap();
        let plan = Plan::new(
            "h_entry".into(),
            "app@1/main/main".into(),
            &binding,
            None,
            true,
            &launch,
            &options,
        )
        .unwrap()
        .with_place((true, None), &options)?;
        let bytes = plan
            .emit(
                target,
                &sources,
                ContentHash([0; 32]),
                &[0; 32],
                &[0; 32],
                &[],
                (false, RuntimeUses::default(), (&[], &[])),
            )
            .unwrap();
        let file = object::File::parse(bytes.as_slice()).unwrap();
        let section = file
            .sections()
            .find(|s| s.name().is_ok_and(|n| n.ends_with("hirsel_launch")))
            .unwrap();
        let word = section.data().unwrap()[..8].try_into().unwrap();
        Ok::<u64, NativeStop>(u64::from_le_bytes(word))
    };
    assert_eq!(linked(None, None).unwrap(), 1);
    assert_eq!(
        linked(Some(PLACE_DEFAULT_BYTES), None).unwrap(),
        16 * 1024 * 1024 + 1
    );
    assert_eq!(linked(Some(4096), None).unwrap(), 4097);
    for (allowance, root) in [
        (None, Some(16 * 1024 * 1024 - 1)),
        (Some(4097), Some(4096)),
        (Some(0), None),
    ] {
        assert!(
            matches!(linked(allowance, root), Err(NativeStop::Entry(m)) if m.contains("place.n_place")),
            "{allowance:?} within {root:?} was linked"
        );
    }
}
