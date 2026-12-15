use super::*;
unsafe extern "C" fn malformed_prepare_fields(
    _ctx: *const Context,
    out: *mut hirsel_rt_kernel::provider::Buffer,
) {
    static TRUNCATED: [u8; 9] = [0; 9];
    unsafe {
        out.write(hirsel_rt_kernel::provider::Buffer {
            data: TRUNCATED.as_ptr().cast_mut(),
            len: TRUNCATED.len(),
            capacity: 0,
        });
    }
}

fn resealed(module: &Module<'_>, mut bytes: Vec<u8>, at: usize) -> Vec<u8> {
    let (position, block) = module
        .blocks()
        .enumerate()
        .find(|(_, block)| {
            (block.offset as usize..block.offset as usize + block.len as usize).contains(&at)
        })
        .unwrap();
    let start = block.offset as usize;
    let digest = hirsel_core_ids::ContentHash::of_parts(
        "hirsel.mod.v2.block",
        [
            &(block.section as u32).to_le_bytes()[..],
            &block.index.to_le_bytes(),
            &block.offset.to_le_bytes(),
            &block.len.to_le_bytes(),
            &bytes[start..start + block.len as usize],
        ],
    );
    let entry = module.geometry().file().front + 32 * position;
    bytes[entry..entry + 32].copy_from_slice(&digest.0);
    bytes
}

#[test]
fn private_setup_cannot_supply_the_factory_argument() {
    let dir = tempfile::tempdir().unwrap();
    let package = fixture(dir.path());
    let source = package.join("main.hirsel");
    let text = std::fs::read_to_string(&source).unwrap();
    let attempted = text.replace(
        "let captured = 37u8",
        "if args.len(a) == 1u64 { return class_serve(a, clock, process, errors, tasks) }\n    let captured = 37u8",
    );
    assert_ne!(attempted, text);
    std::fs::write(source, attempted).unwrap();
    let image = dir.path().join("private.mod");
    let attempt = Command::new(dir.path().join("toolchain/hirsel"))
        .arg("build")
        .arg(package)
        .args(["--locked", "--backend", "cranelift", "--emit", "module"])
        .args([
            "--entry",
            "local/mixed@1/main/class_main",
            "--grant",
            "Clock",
            "-o",
        ])
        .arg(&image)
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .output()
        .unwrap();
    let message = String::from_utf8_lossy(&attempt.stderr);
    assert!(!attempt.status.success(), "{message}");
    assert!(
        message.contains("CAP-1") && message.contains("ServingEntry"),
        "{message}"
    );
    assert!(!image.exists());
}

pub(super) fn exercise(artifacts: &Path) {
    use hirsel_code::Refusal;
    use hirsel_rt_host::runner_bindings::{ClassInstall, ClassInstallInput};
    use hirsel_rt_kernel::process::Entry;
    let mut previous = None;
    for capture in [37u8, 53] {
        let name = format!("class-{capture}");
        let (bytes, recipe, release) = read_place(
            &artifacts.join(format!("{name}.mod")),
            &artifacts.join(format!("{name}-release")),
            &std::fs::read(artifacts.join(format!("{name}.json"))).unwrap(),
            &input("HIRSEL_PREPARED_INSTALL"),
        );
        let digest = hirsel_mod::digest(&bytes);
        if let Some((prior_digest, factory, install)) = previous {
            assert_ne!(digest, prior_digest);
            assert_eq!(recipe.factory.revision, factory);
            assert_ne!(recipe.install.descriptor.revision, install);
        }
        previous = Some((
            digest,
            recipe.factory.revision,
            recipe.install.descriptor.revision,
        ));
        let installer = place_installer();
        let admit = |recipe: &hirsel_mod::ServingRecipe, bytes: &[u8]| {
            installer.install_place(recipe, bytes, digest)
        };
        let prepare = release.prepare_recipe().unwrap().unwrap();
        let admit_prepare = |recipe: &hirsel_mod::PrepareRecipe, bytes: &[u8]| {
            installer.install_prepare(recipe, bytes, digest)
        };
        let prepared = admit_prepare(&prepare, &bytes).unwrap();
        assert_ne!(prepared.prepare(), prepared.bindings().activator());
        for (mutate, expected) in [
            (0, "release recipe"),
            (1, "serving factory"),
            (2, "Prepare entry"),
            (3, "Prepare entry"),
            (4, "Prepare entry"),
            (5, "Prepare descriptor"),
            (6, "Prepare descriptor"),
        ] {
            let mut wrong = prepare.clone();
            match mutate {
                0 => wrong.root.0[0] ^= 1,
                1 => wrong.factory.revision.0[0] ^= 1,
                2 => wrong.entry.member = recipe.install.member,
                3 => wrong.entry.signature.0[0] ^= 1,
                4 => wrong.entry.waits = !wrong.entry.waits,
                5 => wrong.entry.descriptor.revision.0[0] ^= 1,
                _ => wrong.entry.descriptor.identity.push(0),
            }
            assert_eq!(
                admit_prepare(&wrong, &bytes).err(),
                Some(Refusal::Mismatch(expected))
            );
        }
        let installed = admit(&recipe, &bytes).unwrap();
        assert_ne!(installed.class_install(), prepared.prepare());
        let mut wrong = recipe.clone();
        wrong.install.signature.0[0] ^= 1;
        assert_eq!(
            admit(&wrong, &bytes).err(),
            Some(Refusal::Mismatch("class Install entry"))
        );
        let mut altered = bytes.clone();
        let text = Module::parse(&bytes)
            .unwrap()
            .blocks()
            .find(|block| block.section == hirsel_mod::SectionId::Text)
            .unwrap();
        altered[text.offset as usize] ^= 1;
        assert_eq!(
            admit_prepare(&prepare, &altered).err(),
            Some(Refusal::NotAdmitted)
        );
        if Module::parse(&bytes).unwrap().header.density == hirsel_mod::Density::Edit {
            let again = admit(&recipe, &altered).unwrap();
            assert!(Arc::ptr_eq(again.bindings(), installed.bindings()));
        } else {
            assert_eq!(admit(&recipe, &altered).err(), Some(Refusal::NotAdmitted));
        }
        let module = Module::parse(&bytes).unwrap();
        let entries = module.geometry().file().sections[hirsel_mod::SectionId::Entries as usize].0;
        for (old, new) in [
            (
                hirsel_mod::EntryRole::Prepare,
                hirsel_mod::EntryRole::Callable,
            ),
            (
                hirsel_mod::EntryRole::ServingFactory,
                hirsel_mod::EntryRole::Prepare,
            ),
            (
                hirsel_mod::EntryRole::ClassInstall,
                hirsel_mod::EntryRole::Callable,
            ),
            (
                hirsel_mod::EntryRole::ServingFactory,
                hirsel_mod::EntryRole::ClassInstall,
            ),
        ] {
            let at = entries + module.entries().position(|row| row.role == old).unwrap() * 80 + 76;
            let mut changed = bytes.clone();
            changed[at..at + 4].copy_from_slice(&(new as u32).to_le_bytes());
            let changed = resealed(&module, changed, at);
            assert_eq!(
                installer
                    .install_place(&recipe, &changed, hirsel_mod::digest(&changed))
                    .err(),
                Some(Refusal::Malformed(hirsel_mod::Malformed::Entries))
            );
        }
        let installed_prepare = prepared.prepare();
        let prepare_owner = Arc::clone(prepared.bindings());
        let installed_class = installed.class_install();
        let factory_owner = Arc::clone(installed.bindings());
        let factory = factory_owner.serving_factory().unwrap();
        drop(prepared);
        drop(installed);
        let mut config = hirsel_pack::config(
            0,
            Mask::PROVIDER,
            256 << 20,
            256 << 20,
            hirsel_compiler::DEFAULT_RETIRED_BYTES,
        );
        let prepare_row = hirsel_mod::row("hirsel_core_prepare_fields").unwrap();
        let original = config.row;
        config.row = Box::new(move |row| {
            if row == prepare_row {
                Some(malformed_prepare_fields as *const () as usize)
            } else {
                original(row)
            }
        });
        let malformed_pool = hirsel_code::ServingInstaller::new(config).unwrap();
        let malformed = malformed_pool
            .install_prepare(&prepare, &bytes, digest)
            .unwrap();
        let valid = [0; 8];
        // Try the real factory adapter under each private execution. Neither
        // designation may enter authored serving code or write a main result.
        for (entry, argc, fates, expected_exit) in [
            (installed_class, 0, None, Some(capture)),
            (installed_class, 1, None, None),
            (installed_prepare, 0, Some(valid.as_slice()), Some(capture)),
            (installed_prepare, 1, Some(valid.as_slice()), None),
            (installed_prepare, 2, Some(valid.as_slice()), Some(89)),
            (installed_prepare, 2, None, Some(1)),
            (installed_prepare, 2, Some(&[0xff][..]), Some(1)),
            (malformed.prepare(), 2, None, Some(1)),
        ] {
            let execution = Execution::contained();
            let startup = (entry == installed_class).then(|| {
                ClassInstall::bind(
                    &execution,
                    ClassInstallInput {
                        digest,
                        factory_revision: recipe.factory.revision,
                        target: "x86_64-unknown-linux-gnu".into(),
                        allowance: 262144,
                        store_id: (1, 2),
                        claim: vec![],
                        retention: vec![],
                        predecessor_activation: 3,
                        predecessor_binding: ContentHash([4; 32]),
                        candidate_binding: ContentHash([5; 32]),
                    },
                    128,
                )
                .unwrap()
            });
            if let Some(fates) = fates {
                let metadata = hirsel_core_ids::launch::Metadata::embedded(
                    Some(digest.0),
                    "x86_64-unknown-linux-gnu",
                    262144,
                    false,
                )
                .with_launch_identity(Some(recipe.factory.revision.0), true)
                .with_prepare([7; 16], digest.0, fates.to_vec());
                hirsel_rt_host::runner_bindings::bind_prepare_fields(&execution, &metadata)
                    .unwrap();
            }
            let mut result = MainResult {
                kind: u8::MAX,
                exit: u8::MAX,
                ..MainResult::default()
            };
            let mut returned = None;
            let target = if expected_exit.is_none() {
                factory
            } else {
                entry
            };
            let status = configured_worker(
                64 << 20,
                &[],
                |ctx| {
                    // Both adapters use the process ABI and their images stay pinned.
                    let call: Entry = unsafe { std::mem::transmute(target) };
                    returned = Some(unsafe { call(ctx, (*ctx).run, &mut result) });
                    0
                },
                |cfg, trampoline| {
                    let grants = [0u64; 5];
                    let arg = hirsel_rt_kernel::provider::Buffer {
                        data: b"x".as_ptr().cast_mut(),
                        len: 1,
                        capacity: 0,
                    };
                    let args = [arg; 2];
                    let cfg = hirsel_rt_kernel::process::Config {
                        grants: grants.as_ptr(),
                        grants_len: grants.len(),
                        args: args.as_ptr(),
                        args_len: argc,
                        ..*cfg
                    };
                    unsafe { run_contained_worker(&execution, &cfg, trampoline) }
                },
            );
            assert_eq!(status, Ok(0));
            if let Some(exit) = expected_exit {
                assert_eq!(returned, Some(0));
                assert_eq!((result.kind, result.exit), (2, exit));
            } else {
                assert_eq!(returned, Some(1));
                assert_eq!((result.kind, result.exit), (u8::MAX, u8::MAX));
                assert!(result.text.is_null());
                assert_eq!(result.text_len, 0);
            }
            assert!(startup.is_none_or(|install| install.answer().is_none()));
        }
        drop(prepare_owner);
    }
}
