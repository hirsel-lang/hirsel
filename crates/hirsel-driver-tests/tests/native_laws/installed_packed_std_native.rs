#[test]
fn installed_packed_std_owners_match_recipe() {
    use std::fs;

    const WORK: &str = "HIRSEL_TEST_INSTALLED_STD_WORK";
    if let Some(work) = std::env::var_os(WORK) {
        installed_packed_std_members(Path::new(&work));
        return;
    }
    let law = PackageLaw::new();
    let cli = installed_compiler(&law);
    let worker = cli.with_file_name("std-law");
    fs::copy(std::env::current_exe().unwrap(), &worker).unwrap();
    let run = Command::new(worker)
        .args([
            "--exact",
            "native::tests::installed_packed_std_owners_match_recipe",
            "--nocapture",
        ])
        .env(WORK, law.dir.path())
        .env("HIRSEL_JOBS", "2")
        .env("HIRSEL_NO_RESIDENT", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success() && String::from_utf8_lossy(&run.stdout).contains("1 passed"),
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr),
    );
}

fn installed_packed_std_members(work: &Path) {
    use super::std_release::{capture_installed, capture_std_only};
    use crate::installation::{Flavour, Installed};
    use hirsel_pack::packed_place::{PackedImage, PackedSlot};
    use hirsel_rt_kernel::run_stop::ContainedWorker;
    use std::fs;

    let compiler = hirsel_compiler_id::IDENTITY;
    let cli = work.join("install/hirsel");
    let installed = Installed::discover(&cli).unwrap().unwrap();
    let caller = Identity::plain(DefPath::from_full("std@1/float/shortest32").unwrap());
    let core = Identity::plain(DefPath::from_full("core@1/core_ryu/shortest32").unwrap());
    let runner = Identity::plain(DefPath::from_full("runner@1/room_client/tick_after").unwrap());
    let store = Identity::plain(DefPath::from_full("store@1/manifest/manifest_slot_name").unwrap());
    let source = include_str!("installed_packed_std/main.hirsel");
    let manifest = include_str!("installed_packed_std/hirsel.hcfg");
    let installer = hirsel_pack::start_serving(hirsel_pack::config(
        0,
        hirsel_mod::Mask::PROVIDER,
        1 << 30,
        1 << 30,
        256 << 20,
    ))
    .unwrap();
    let restricted = hirsel_pack::start_serving(hirsel_pack::config(
        0,
        hirsel_mod::Mask::of(&[]),
        1 << 30,
        1 << 30,
        256 << 20,
    ))
    .unwrap();
    let mut previous = None;
    let mut previous_parts = None;
    for (name, source) in [
        ("first", source.to_owned()),
        (
            "second",
            source.replace("answer", "other").replace("1u64", "2u64"),
        ),
    ] {
        let member = work.join(name);
        fs::create_dir(&member).unwrap();
        fs::write(member.join("main.hirsel"), source).unwrap();
        fs::write(member.join("hirsel.hcfg"), manifest).unwrap();
        let code_dir = member.join("code");
        let code = hirsel_code_admission::code_store::CodeStore::new(&code_dir);
        let command = || {
            let mut command = Command::new(&cli);
            command.current_dir(&member);
            command
        };
        let locked = command().args(["lock", ".", "--offline"]).output().unwrap();
        assert!(locked.status.success(), "{locked:?}");
        let built = command()
            .args([
                "build",
                ".",
                "--frozen",
                "--backend",
                "llvm",
                "--emit",
                "recipe",
                "--code-store",
            ])
            .arg(&code_dir)
            .arg("--store")
            .arg(work.join("compiler-store"))
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let root =
            hirsel_code_admission::parse_root(std::str::from_utf8(&built.stdout).unwrap().trim())
                .unwrap();
        let receiver =
            crate::code_admission::AdmissionStore::open(&member.join("host"), 1 << 30).unwrap();
        let admitted = admit_packed_std_member(&receiver, &code, root);
        let (release, lease) = admitted.into_parts();
        assert!(release.serves_place());
        assert!(!release.recipe().packs.is_empty());
        let target = &release.recipe().launch.target;
        let host = hirsel_code_admission::code_store::CodeStore::new(member.join("host"));
        let mut options = NativeOptions::development(
            compiler,
            target.clone(),
            installed.runtime(target, Flavour::PLAIN).unwrap(),
            Link::Installed(installed.link(target).unwrap()),
            member.join("place.mod"),
            work.join("compiler-store"),
        );
        // As in the packed writer, look up the checked publication in the
        // publisher's cache while keeping each assembly's objects cold.
        options.use_place_scratch(member.join("cas"));
        options.backend = Backend::Llvm;
        let tally = hirsel_meter::trace::tally();
        let (build, selection) = capture_installed(None, || {
            release.assemble_place_module(&host, &lease, &options)
        });
        let work = tally.work();
        drop(tally);
        let built = build
            .unwrap_or_else(|error| panic!("{error:?}, differing owner {:?}", selection.mismatch));
        assert_eq!(selection.mismatch, None);
        // An unchanged Place takes every recorded std root but those whose
        // parts link a member it enters. Its class helpers are private copies,
        // so the originals they project keep their recorded code.
        assert!(
            (selection.blocked.iter()).all(|(_, row)| row.contains("kind=entered")),
            "{:?}",
            selection.blocked,
        );
        assert!(selection.installed_reads > 0);
        assert_eq!(built.reach.std_lowered, 0);
        assert!(built.compiled > 0);
        // A launcher assembly reports this tally to the operator: every
        // installed std object it linked, the program objects it compiled
        // and no std of its own.
        assert_eq!(work.installed_object_reads, selection.installed_reads);
        assert_eq!(work.app_partitions_lowered, built.compiled as u64);
        assert_eq!(work.std_lowered, 0);
        assert!(selection.packed_roots.contains(&runner));
        assert!(selection.packed_roots.contains(&store));
        assert!(
            selection
                .packed_roots
                .is_disjoint(&selection.residual_roots)
        );
        // The program lowers only what it enters and what its own units call:
        // a unit only recorded parts call comes linked inside them.
        assert!(selection.uncalled.is_empty(), "{:?}", selection.uncalled);
        assert!(
            selection
                .residual_roots
                .iter()
                .any(|id| { id.definition.package_is("local/installed_packed_std", "1") })
        );
        let owners = (selection.matched[&caller], selection.matched[&core]);
        if let Some((previous_root, previous_owners)) = previous {
            assert_ne!(root, previous_root);
            assert_eq!(owners, previous_owners);
        }
        previous = Some((root, owners));
        if let Some(part_rows) = previous_parts.replace(selection.parts) {
            assert_eq!(previous_parts.as_ref(), Some(&part_rows));
        }

        let std_source = fs::read_to_string("../../core/std/float.hirsel").unwrap();
        let caller_line = std_source
            .lines()
            .position(|line| line.contains("core_ryu.shortest32(float.to_bits32(x))"))
            .unwrap()
            + 1;
        let observe = |build: &BuildProduct| {
            let bytes = fs::read(&build.executable).unwrap();
            let parsed = hirsel_mod::Module::parse(&bytes).unwrap();
            assert_eq!(parsed.header.backend, hirsel_mod::Backend::Llvm);
            let recipe = runtime_serving_recipe(&release);
            let digest = hirsel_mod::digest(&bytes);
            let denied = PackedImage::open(restricted, recipe, &bytes, digest)
                .err()
                .expect("registration requires runtime imports");
            let image = PackedImage::open(installer, recipe, &bytes, digest).unwrap();
            let (site, bytes) = ContainedWorker::scope(|worker| {
                let slot = PackedSlot::new(installer.loader());
                let staged = slot.stage(worker, 0, &image, 64 << 20, 1 << 20).unwrap();
                let [entry] = staged.entries() else {
                    panic!("application registration did not run");
                };
                let receipt = (entry.steps, entry.bytes);
                staged.abandon(worker).unwrap();
                receipt
            })
            .unwrap();
            assert_eq!(
                packed_std_site(parsed.sites(), site),
                ("@toolchain/std@1/float.hirsel", caller_line)
            );
            assert!(bytes > 65536, "the fixed calls must spend steps");
            (
                parsed.imports().collect::<BTreeSet<_>>(),
                denied,
                bytes - 65536,
            )
        };
        let (built_imports, built_denied, built_steps) = observe(&built);
        if name == "first" {
            let mut reference = options.clone();
            reference.use_place_scratch(member.join("core-ir-cas"));
            reference.output = member.join("core-ir.mod");
            let (reference, trace) =
                capture_std_only(|| release.assemble_place_module(&host, &lease, &reference));
            let reference = reference.unwrap();
            assert!(trace.residual_roots.contains(&runner));
            assert!(trace.residual_roots.contains(&store));
            assert!(reference.compiled > 0);
            let (ref_imports, ref_denied, ref_steps) = observe(&reference);
            assert_eq!(built_denied, ref_denied);
            assert_eq!(built_steps, ref_steps);
            let class_mask = |rows: &BTreeSet<u32>| {
                let classes: Vec<_> = rows
                    .iter()
                    .map(|&row| hirsel_mod::ROWS[row as usize].1)
                    .collect();
                hirsel_mod::Mask::of(&classes)
            };
            let is_authority_row = |row: u32| {
                !matches!(
                    hirsel_mod::ROWS[row as usize].1,
                    hirsel_mod::Class::Pure | hirsel_mod::Class::Metered
                ) || hirsel_mod::private_runner_row(row)
            };
            let authority_rows = |rows: &BTreeSet<u32>| {
                rows.iter()
                    .copied()
                    .filter(|&row| is_authority_row(row))
                    .collect::<BTreeSet<_>>()
            };
            assert_eq!(class_mask(&built_imports), class_mask(&ref_imports));
            assert_eq!(authority_rows(&built_imports), authority_rows(&ref_imports));
            assert!(
                ref_imports.is_subset(&built_imports),
                "prebuilt packed partitions dropped reference imports: {:?}",
                ref_imports.difference(&built_imports).collect::<Vec<_>>(),
            );
            for &extra in built_imports.difference(&ref_imports) {
                assert!(
                    !is_authority_row(extra),
                    "unexpected non-pure/metered extra import row {extra} ({:?})",
                    hirsel_mod::ROWS[extra as usize],
                );
            }
        }

        if name == "second" {
            let mut changed = options.clone();
            changed.use_place_scratch(member.join("changed-cas"));
            changed.output = member.join("changed.mod");
            let (partial, trace) = capture_installed(Some(caller.clone()), || {
                release.assemble_place_module(&host, &lease, &changed)
            });
            let partial = partial.unwrap();
            assert_eq!(trace.mismatch.as_ref(), Some(&caller));
            assert!(!trace.packed_roots.contains(&caller));
            assert!(trace.packed_roots.contains(&store));
            let witness = format!("{} kind=owner", caller.definition);
            assert!(
                trace.blocked.iter().any(|(_, row)| row.contains(&witness)),
                "{:?}",
                trace.blocked,
            );
            assert!(trace.installed_reads > 0);
            assert!(partial.compiled > 0);
        }
    }
}

fn admit_packed_std_member<'a>(
    receiver: &'a crate::code_admission::AdmissionStore,
    code: &hirsel_code_admission::code_store::CodeStore,
    root: ContentHash,
) -> crate::code_admission::AdmittedRelease<'a, crate::code_admission::RuntimeRelease> {
    use crate::{code_admission::NativeSemantics, code_admission::Verdicts};
    use hirsel_code_admission::{exchange::ControlConnection, exchange::send_release_until};
    use std::{
        os::unix::net::UnixStream,
        time::{Duration, Instant},
    };

    let limits = crate::code_admission::limits::control_limits();
    let deadline = Instant::now() + Duration::from_secs(120);
    let (client, peer) = UnixStream::pair().unwrap();
    std::thread::scope(|scope| {
        let sender = scope.spawn(|| {
            let mut client = client;
            send_release_until(&mut client, code, root, &limits, deadline)
        });
        let mut connection = ControlConnection::local(peer);
        let admitted = receiver
            .admit_for_runtime(
                &mut connection,
                &limits,
                deadline,
                &NativeSemantics,
                false,
                None,
                None,
                Some(root),
                None,
                &Verdicts::new(hirsel_compiler_id::IDENTITY),
            )
            .unwrap();
        connection.finished(deadline).unwrap();
        sender.join().unwrap().unwrap();
        admitted
    })
}

fn packed_std_site(table: &[u8], site: u64) -> (&str, usize) {
    use hirsel_core_layout::source_positions::{
        POINTS_TAG, SOURCE_ROW_BYTES, point_position, validate_source_table,
    };
    let (count, body) = validate_source_table(table).unwrap();
    let (rows, _) = body[..count * SOURCE_ROW_BYTES].as_chunks::<SOURCE_ROW_BYTES>();
    let word = |row: &[u8], at: usize| u64::from_le_bytes(row[at..at + 8].try_into().unwrap());
    let row = &rows[rows.partition_point(|row| word(row, 32) <= site) - 1];
    let view = |at| {
        let start = word(row, at) as usize;
        &body[start..start + word(row, at + 8) as usize]
    };
    let path = std::str::from_utf8(view(0)).unwrap();
    let (&tag, points) = view(16).split_first().unwrap();
    assert_eq!(tag, POINTS_TAG);
    let (line, _) = point_position(points, (site - word(row, 32)) as usize).unwrap();
    (path, line)
}

#[test]
fn executable_recipe_links_prepared_dependencies_and_launches() {
    use hirsel_code_admission::code_store::{CodeStore, ObjectKind};
    use hirsel_core_ir::{decode::DecodeBudget, release_recipe::Recipe};

    let law = PackageLaw::new();
    let cli = installed_prefix().join("hirsel");
    law.write(
        "app/hirsel.hcfg",
        include_str!("installed_packed_std/hirsel.hcfg"),
    );
    let source = include_str!("installed_packed_std/main.hirsel");
    // A standalone executable has no host-installed Seed.
    law.write(
        "app/main.hirsel",
        source
            .replace(", seed: places.Seed", "")
            .replace("_seed: places.Seed,", ""),
    );
    let report = law.path("build.jsonl");
    std::fs::File::create(&report).unwrap();
    let run = |args: &[&str]| {
        Command::new(&cli)
            .current_dir(law.dir.path())
            .env(hirsel_core_ids::law_report::OUTPUT_ENV, &report)
            .env("HIRSEL_CACHE_DIR", law.path("cache"))
            .env("HIRSEL_NO_RESIDENT", "1")
            .args(args)
            .output()
            .unwrap()
    };
    // Recipe emission publishes the checked cursor receipt, without
    // compiling or linking native objects. The first assembly is cold.
    assert!(!law.path("cold").exists());
    let emitted = run(&[
        "build",
        "app",
        "--store",
        "cold",
        "--release",
        "--set",
        "build.root_limit=67108864",
        "--emit",
        "recipe",
        "--code-store",
        "code",
        "--metrics",
        "recipe.json",
    ]);
    assert!(emitted.status.success(), "{emitted:?}");
    let metrics: serde_json::Value =
        serde_json::from_slice(&std::fs::read(law.path("recipe.json")).unwrap()).unwrap();
    assert_eq!(metrics["image_selection"], "image used: package images");
    assert!(!law.path("cold/images").exists());
    let root = std::str::from_utf8(&emitted.stdout).unwrap().trim();
    let hash = hirsel_code_admission::parse_root(root).unwrap();
    std::fs::remove_dir_all(law.path("app")).unwrap();
    let store = CodeStore::new(law.path("code"));
    let bytes = std::fs::read(store.path(ObjectKind::Recipe, hash)).unwrap();
    let recipe = Recipe::decode(&bytes, &DecodeBudget::fixture().debit()).unwrap();
    assert!(!recipe.prepared.is_empty());
    let refused = run(&[
        "build",
        "--recipe",
        root,
        "--code-store",
        "code",
        "--grant",
        "Random",
        "--manifest",
        "release.manifest",
        "-o",
        "program",
    ]);
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr)
            .contains("--recipe supplies source, target, limits and grants"),
        "{refused:?}"
    );
    assert!(!law.path("release.manifest").exists() && !law.path("program").exists());

    // Admission of the same recipe in an unrelated cache is insufficient.
    let unchecked = run(&[
        "build",
        "--recipe",
        root,
        "--code-store",
        "code",
        "--store",
        "unrelated",
        "-o",
        "program",
    ]);
    assert!(!unchecked.status.success());
    assert!(
        String::from_utf8_lossy(&unchecked.stderr).contains("untrusted core work cursor"),
        "{unchecked:?}"
    );
    assert!(!law.path("program").exists());

    let built = run(&[
        "build",
        "--recipe",
        root,
        "--code-store",
        "code",
        "--manifest",
        "release.manifest",
        "-o",
        "program",
        "--store",
        "cold",
        "--json",
    ]);
    assert!(built.status.success(), "{built:?}");
    let events: Vec<serde_json::Value> = std::fs::read_to_string(&report)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let mut previous_end = 0;
    for phase in [
        "images",
        "compile_check",
        "reach",
        "std_side",
        "unit_objects",
        "link",
    ] {
        let end = events.iter().find(|row| row["phase"] == phase).unwrap();
        let start = end["start_ns"].as_u64().unwrap();
        assert!(events.iter().any(|row| row["begin"] == phase
            && row["pid"] == end["pid"]
            && row["start_ns"] == start));
        assert!(previous_end <= start, "{phase}");
        previous_end = end["end_ns"].as_u64().unwrap();
        assert!(start <= previous_end, "{phase}");
    }
    let result: serde_json::Value = serde_json::from_slice(&built.stdout).unwrap();
    let native = &result["result"]["native"];
    assert_eq!(native["recipe"], serde_json::json!(hash));
    assert_eq!(native["reach"]["std_lowered"], 0);
    let compiled = native["compiled"].as_u64().unwrap() as usize;
    assert!(compiled > 0 && compiled < recipe.bodies.len(), "{native}");
    assert_eq!(native["assembly"]["recipe"], serde_json::json!(hash));
    assert_eq!(native["linked"], true);
    let shown = run(&["manifest", "show", "release.manifest"]);
    assert!(shown.status.success(), "{shown:?}");
    let manifest = std::str::from_utf8(&shown.stdout).unwrap();
    assert_eq!(
        manifest.lines().next(),
        Some(format!("recipe {root}").as_str())
    );
    assert!(manifest.lines().any(|line| line == "root_limit 67108864"));
    assert_eq!(
        manifest
            .lines()
            .filter(|l| l.starts_with("grant "))
            .collect::<Vec<_>>(),
        ["grant Clock"]
    );
    assert!(
        manifest
            .lines()
            .any(|line| line.starts_with("entry ") && line.contains("/answer(")),
        "{manifest}"
    );
    let described = Command::new(law.path("program"))
        .args(["--hirsel-n-place=16777216", "--hirsel-describe"])
        .current_dir(law.dir.path())
        .output()
        .unwrap();
    assert!(
        described.status.success() && !described.stdout.is_empty(),
        "{described:?}"
    );
    assert!(
        std::fs::read(law.path("release.manifest"))
            .unwrap()
            .starts_with(&described.stdout)
    );
    let launched = Command::new(law.path("program"))
        .current_dir(law.dir.path())
        .output()
        .unwrap();
    assert!(launched.status.success(), "{launched:?}");
}
