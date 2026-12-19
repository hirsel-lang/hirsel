use super::*;
use std::{
    fs,
    io::{Seek, Write},
    os::unix::fs::symlink,
};

const N_PLACE: u64 = 1 << 20;

#[test]
fn packed_describe_uses_the_grant_free_entry_and_reaps_early_exit() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let install = repo
        .join(std::env::var_os("HIRSEL_PLACE_TEST_INSTALL").unwrap())
        .canonicalize()
        .unwrap();
    let helper = repo.join(std::env::var_os("HIRSEL_PACK_HOST_TEST_HELPER").unwrap());
    let work = tempfile::tempdir().unwrap();
    let home = work.path().join("install");
    let libexec = home.join("libexec/hirsel");
    fs::create_dir_all(&libexec).unwrap();
    for item in [
        "hirsel-core-toolchain.json",
        "core-packages",
        "libexec/hirsel/hirsel-packed-place",
        "libexec/hirsel/hirsel-packed-place.pin",
    ] {
        symlink(install.join(item), home.join(item)).unwrap();
    }
    const CHILD: &str = "HIRSEL_PACKED_DESCRIBE_LAW_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let harness = home.join("hirsel");
        fs::copy(std::env::current_exe().unwrap(), &harness).unwrap();
        let output = Command::new(harness)
            .args([
                "--exact",
                "describe::packed_law::packed_describe_uses_the_grant_free_entry_and_reaps_early_exit",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let pack_host = libexec.join("pack_host");
    fs::copy(helper, &pack_host).unwrap();
    let source = work.path().join("source");
    fs::create_dir(&source).unwrap();
    let manifest = include_str!("testdata/hosted_open_place/hirsel.hcfg")
        .replace("Dir(\".\"), Clock, Random, Tasks", "Clock");
    fs::write(source.join("hirsel.hcfg"), manifest).unwrap();
    for entry in ["main", "early"] {
        let program = include_str!("testdata/packed_describe.hirsel");
        let text = if entry == "early" {
            program.replace("args.len(a) == 1024u64", "args.len(a) == 0u64")
        } else {
            program.to_owned()
        };
        fs::write(source.join("main.hirsel"), text).unwrap();
        let code = work.path().join(format!("{entry}-code"));
        let module = work.path().join(format!("{entry}.mod"));
        let built = Command::new(install.join("hirsel"))
            .arg("build")
            .arg(&source)
            .args(["--emit", "module", "--backend", "cranelift", "--entry"])
            .arg("local/hosted_open_place@1/main/main")
            .args(["--set", &format!("place.n_place={N_PLACE}")])
            .arg("--code-store")
            .arg(&code)
            .arg("-o")
            .arg(&module)
            .env("HIRSEL_JOBS", "1")
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let recipe = packed_module_recipe(&module).expect("a Packed Place");
        let recipe_len = hirsel_code_admission::code_store::CodeStore::new(&code)
            .open(hirsel_code_admission::ObjectKind::Recipe, recipe)
            .unwrap()
            .len();
        let decoded_limit = hirsel_code_admission::limits::control_limits().decoded_bytes as u64;
        let describe = |len: u64, decoded: u64| {
            let mut command = Command::new(&pack_host);
            command
                .env_clear()
                .arg("--describe")
                .arg(&code)
                .arg(recipe.to_string())
                .arg(len.to_string())
                .arg(decoded.to_string())
                .arg(&module)
                .arg(N_PLACE.to_string())
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            run_bounded(command, N_PLACE, Duration::from_secs(10))
        };
        let result = describe(recipe_len, decoded_limit);
        if entry == "main" {
            let error = describe(recipe_len - 1, decoded_limit).unwrap_err();
            assert!(
                matches!(error, DescribeError::FailedExit { .. })
                    && error.to_string().contains("Limit(RecipeBytes")
                    && error
                        .to_string()
                        .contains(&format!("limit={}", recipe_len - 1)),
                "{error}"
            );
            let over_decode = describe(recipe_len, 1).unwrap_err();
            assert!(
                matches!(over_decode, DescribeError::FailedExit { .. })
                    && over_decode.to_string().contains("Limit(DecodeBytes")
                    && over_decode.to_string().contains("limit=1"),
                "{over_decode}"
            );
            let describe_bytes = result.unwrap();
            let module_bytes = fs::read(&module).unwrap();
            let digest = hirsel_mod::digest(&module_bytes);
            let description = hirsel_sdk::Describe::read(&describe_bytes).unwrap();
            assert_eq!(description.digest, digest.0);
            assert_eq!(description.n_place, N_PLACE);
            assert_eq!(description.exported.len(), 1);
            assert!(
                description.exported[0]
                    .identity
                    .starts_with(b"\x03local%2Fhosted_open_place@1/main/answer(")
            );
            describe_held_release(
                work.path(),
                &pack_host,
                &code,
                &module,
                recipe,
                decoded_limit,
                &describe_bytes,
            );
            let mut preview = Command::new(&pack_host);
            preview
                .env_clear()
                .arg("--preview")
                .arg(&code)
                .arg(recipe.to_string())
                .arg(recipe_len.to_string())
                .arg(decoded_limit.to_string())
                .arg(&module)
                .arg(N_PLACE.to_string())
                .stdin(Stdio::from(empty_preview_catalog()))
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let preview = run_bounded(preview, N_PLACE, Duration::from_secs(10)).unwrap();
            let mut reader = hirsel_sdk::Reader::new(&preview);
            let tag = reader.byte().unwrap();
            assert_eq!(
                tag,
                0,
                "Preview refused: {:?}",
                hirsel_sdk::place_error(&preview)
            );
            let candidate = hirsel_sdk::Describe::read_from(&mut reader).unwrap();
            assert_eq!(candidate.digest, digest.0);
            assert_eq!(candidate.revision, description.revision);
            assert_eq!(candidate.n_place, N_PLACE);
            assert_eq!(
                candidate.exported[0].identity,
                description.exported[0].identity
            );
            assert_eq!(reader.bytes().unwrap().len(), 32);
            assert_eq!(reader.count().unwrap(), 0, "no old entries to answer");
            reader.done().unwrap();
            verify_packed_launch_and_cached_describe(
                work.path(),
                &code,
                recipe,
                &module_bytes,
                digest,
                &describe_bytes,
            );
        } else {
            let error = result.unwrap_err();
            assert!(matches!(error, DescribeError::FailedExit { .. }), "{error}");
            assert!(
                error.to_string().contains("Serve exited with status 63"),
                "{error}"
            );
        }
    }
}

fn describe_held_release(
    scratch: &Path,
    pack_host: &Path,
    code: &Path,
    module: &Path,
    root: hirsel_core_ids::ContentHash,
    decoded_limit: u64,
    standalone: &[u8],
) {
    use hirsel_code_admission::NativeSemantics;
    use hirsel_code_admission::code_store::CodeStore;
    use hirsel_code_admission::limits::control_limits;
    use hirsel_code_admission::{exchange::ControlConnection, exchange::send_release_until};
    use hirsel_core_driver::{code_admission::AdmissionStore, code_admission::Verdicts};
    use std::{os::unix::net::UnixStream, time::Instant};

    let staging = scratch.join("admitted");
    let verifier = AdmissionStore::open(&staging, 1 << 30).unwrap();
    let limits = control_limits();
    let deadline = Instant::now() + Duration::from_secs(30);
    let (mut client, server) = UnixStream::pair().unwrap();
    let published = CodeStore::new(code);
    let admitted = std::thread::scope(|scope| {
        let sent =
            scope.spawn(|| send_release_until(&mut client, &published, root, &limits, deadline));
        let admitted = verifier
            .admit_for_runtime(
                &mut ControlConnection::local(server),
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
        sent.join().unwrap().unwrap();
        admitted
    });
    let (release, lease) = admitted.into_parts();
    let n_place = release.recipe().launch.n_place;
    let module_bytes = fs::read(module).unwrap();
    let record = hirsel_code_admission::AssemblyRecord::new_packed(
        hirsel_core_ir::release_recipe::ObjectRef {
            hash: root,
            len: release.recipe_bytes().len() as u64,
        },
        hirsel_core_ids::ContentHash::default(),
        decoded_limit,
        &module_bytes,
    );
    let file = fs::File::open(module).unwrap();
    let mut refused =
        hirsel_code_admission::AssemblyRecord::decode(record.identity, &record.encode()).unwrap();
    refused.digest.0[0] ^= 1;
    let view = |record| release.describe_view(&lease, record, &file);
    let error = view(&refused).err().unwrap();
    assert!(
        error
            .to_string()
            .contains("does not match the admitted release"),
        "{error}"
    );
    let mut cancelled = view(&record).unwrap();
    let (reader, writer) = UnixStream::pair().unwrap();
    let error = cancelled
        .serve(writer, || Err(io::Error::other("cancelled Describe")))
        .unwrap_err();
    assert!(error.to_string().contains("cancelled Describe"), "{error}");
    assert_eq!(cancelled.reads().members, 0);
    drop((reader, cancelled));

    let mut trace = tempfile::tempfile().unwrap();
    let inspect = |digest, max_frame| {
        let mut command = Command::new(pack_host);
        command.env_clear();
        let mut view = view(&record).unwrap();
        assert_eq!(view.reads().members, 0);
        assert_eq!(view.reads().packs, 0);
        let inspection = Inspection::new(&mut command, root, digest, max_frame).unwrap();
        Inspection::trace(&mut command, trace.try_clone().unwrap().into());
        inspection
            .run(
                &mut view,
                || Ok(()),
                move |input| {
                    command
                        .stdin(Stdio::from(input))
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped());
                    run_bounded(command, n_place, Duration::from_secs(10))
                },
            )
            .unwrap()
    };
    let header = view(&record).unwrap().header().len() as u64;
    let error = inspect(record.digest, header - 1).0.unwrap_err();
    assert!(error.to_string().contains("File too large"), "{error}");
    let error = inspect(refused.digest, decoded_limit).0.unwrap_err();
    assert!(
        error.to_string().contains("different packed assembly"),
        "{error}"
    );
    let (bytes, reads) = inspect(record.digest, decoded_limit);
    let bytes = bytes.unwrap();
    assert_eq!(bytes, standalone);
    trace.rewind().unwrap();
    let mut phases = String::new();
    trace.read_to_string(&mut phases).unwrap();
    assert!(phases.contains("phase=header"));
    assert!(phases.contains("phase=evaluate"));
    assert!(phases.contains("phase=result"));
    assert!(!phases.contains(&record.digest.to_string()));
    assert!(!phases.contains("different packed assembly"));
    let reads = reads.unwrap();
    assert!(reads.members > 0);
    drop((release, lease));
    assert!(
        fs::read_dir(staging.join("staging"))
            .unwrap()
            .next()
            .is_none()
    );
    let actual = hirsel_sdk::Describe::read(&bytes).unwrap();
    let expected = hirsel_sdk::Describe::read(standalone).unwrap();
    assert_eq!(actual.digest, record.digest.0);
    assert_eq!(actual.n_place, n_place);
    assert_eq!(actual.revision, expected.revision);
    assert_eq!(actual.target, expected.target);
    assert_eq!(actual.exported.len(), 1);
    assert_eq!(actual.exported[0].identity, expected.exported[0].identity);
}

fn empty_preview_catalog() -> fs::File {
    let mut input = tempfile::tempfile().unwrap();
    input
        .write_all(&crate::describe::empty_preview_input())
        .unwrap();
    input.rewind().unwrap();
    input
}

fn verify_packed_launch_and_cached_describe(
    work: &Path,
    code: &Path,
    recipe: hirsel_core_ids::ContentHash,
    module_bytes: &[u8],
    digest: hirsel_core_ids::ContentHash,
    describe_bytes: &[u8],
) {
    use crate::launcher::objects::{AssembledArtifact, Records};
    use hirsel_code_admission::code_store::CodeStore;
    use hirsel_core_driver::native::recipe_build::read_packed_launch;
    use std::collections::BTreeSet;

    let listed = hirsel_core_ir::release_recipe::ObjectRef {
        hash: recipe,
        len: CodeStore::new(code)
            .open(hirsel_code_admission::ObjectKind::Recipe, recipe)
            .unwrap()
            .len(),
    };
    let decoded_limit = hirsel_code_admission::limits::control_limits().decoded_bytes as u64;
    let over_decode = read_packed_launch(
        &CodeStore::new(code),
        listed,
        1,
        hirsel_compiler_id::IDENTITY,
    )
    .unwrap_err();
    assert!(
        over_decode.to_string().contains("Bytes (used="),
        "{over_decode}"
    );
    let (serving, _plan) = read_packed_launch(
        &CodeStore::new(code),
        listed,
        decoded_limit,
        hirsel_compiler_id::IDENTITY,
    )
    .unwrap();
    assert_eq!(serving.root, recipe);

    let installer = hirsel_code::ServingInstaller::new(hirsel_pack::config(
        0,
        hirsel_mod::Mask::PROVIDER,
        1 << 30,
        256 << 20,
        hirsel_compiler::DEFAULT_RETIRED_BYTES,
    ))
    .unwrap();
    let mut wrong_digest = digest;
    wrong_digest.0[0] ^= 1;
    assert!(matches!(
        installer.install_place(&serving, module_bytes, wrong_digest),
        Err(hirsel_code::Refusal::NotAdmitted)
    ));
    let installed = installer
        .install_place(&serving, module_bytes, digest)
        .unwrap();
    assert_eq!(installed.release(), recipe);

    let objects_dir = work.join("objects");
    fs::create_dir(&objects_dir).unwrap();
    let records = Records::open(&objects_dir).unwrap();
    let record = hirsel_code_admission::AssemblyRecord::new_packed(
        listed,
        hirsel_core_ids::ContentHash::default(),
        decoded_limit,
        module_bytes,
    );
    let published = record.read_recipe(&CodeStore::new(code)).unwrap();
    assert!(!published.prepared.is_empty());
    assert!(published.bodies.iter().all(|pair| pair.pack.is_some()));
    assert!(published.inline_groups.len() > published.groups.len());
    let keys = 1 + crate::launcher::code_job::members(&published).len();
    let max_name_bytes = keys * ("archive/".len() + 64);
    assert!(keys < 4096 && max_name_bytes < 512 * 1024, "{keys} keys");
    records
        .put_assembly(&record, AssembledArtifact::Packed(module_bytes))
        .unwrap();
    records.put_description(&record, describe_bytes).unwrap();
    let retained = records.module_path(record.identity);
    let cached = Records::read_module_description(&retained, N_PLACE).unwrap();
    assert_eq!(cached.digest, digest.0);
    assert_eq!(cached.n_place, N_PLACE);
    assert_eq!(cached.exported.len(), 1);
    assert!(Records::read_module_description(&retained, N_PLACE + 1).is_none());

    fs::remove_file(&retained).unwrap();
    fs::write(&retained, &module_bytes[..module_bytes.len() - 1]).unwrap();
    assert!(Records::read_module_description(&retained, N_PLACE).is_none());

    let removed = records
        .collect(&BTreeSet::new(), &BTreeSet::new(), &mut || {})
        .unwrap();
    assert_eq!(removed, 3);
}

#[test]
fn private_writer_replays_only_authenticated_packs() {
    use hirsel_code_admission::AdmissionLimits;
    use hirsel_code_admission::ObjectKey;
    use hirsel_code_admission::ObjectKind;
    use hirsel_core_driver::{
        test_fixtures::admission::Fixture, test_fixtures::admission::limits,
        test_fixtures::admission::read_need,
    };
    use hirsel_core_layout::{Arch, Target};
    use std::{
        io::{BufRead, BufReader},
        os::{fd::OwnedFd, unix::net::UnixStream},
        sync::atomic::AtomicBool,
    };

    const CHILD: &str = "HIRSEL_PACK_ADMISSION_LAW_CHILD";
    if let Some(mode) = std::env::var_os(CHILD) {
        let args = if mode == "resident" {
            vec![mode]
        } else {
            vec![]
        };
        return crate::run_packed_writer(hirsel_compiler_id::IDENTITY, &args).unwrap();
    }

    // Use the writer's inherited control channel in both modes. A recognized
    // non-host target stops a successful admission just before code generation.
    // No failed control may reach that point or return a launchable product.
    let target = match hirsel_code::TARGET.arch() {
        Arch::X86_64 => Target::Aarch64Linux,
        Arch::Aarch64 => Target::X86_64Linux,
    };
    let run = |private| {
        let (mut control, inherited) = UnixStream::pair().unwrap();
        let (trace, output) = UnixStream::pair().unwrap();
        trace.set_read_timeout(limits().timeout).unwrap();
        let mut lines = BufReader::new(trace).lines();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "describe::packed_law::private_writer_replays_only_authenticated_packs",
                "--nocapture",
            ])
            .env(CHILD, if private { "private" } else { "resident" })
            .env(
                hirsel_core_ids::dev_diag::DevDiag::TraceRequestPhases
                    .key()
                    .unwrap(),
                "1",
            )
            .stdin(Stdio::from(OwnedFd::from(inherited)))
            .stdout(Stdio::null())
            .stderr(Stdio::from(OwnedFd::from(output)))
            .spawn()
            .unwrap();
        let mut submit = |fixture: &mut Fixture, limits: AdmissionLimits| {
            fixture.recipe.launch.target = target.triple().into();
            let (client, peer) = UnixStream::pair().unwrap();
            crate::fd_message::write_message(&mut control, &[], &[peer.as_raw_fd()]).unwrap();
            drop(peer);
            let (root, offer) = fixture.request();
            let result = crate::packed_writer::build(
                client,
                root,
                &limits,
                Instant::now() + limits.timeout.unwrap(),
                &AtomicBool::new(false),
                |stream| {
                    stream.write_all(&offer)?;
                    if let Some(keys) = read_need(stream) {
                        // A corrupt frame can close the socket before a separate end marker.
                        stream.write_all(&fixture.objects(&keys))?;
                    }
                    Ok(())
                },
            );
            assert!(result.is_err(), "unexpected packed product");
            let mut reason = None;
            let work = loop {
                let line = lines
                    .next()
                    .expect("writer exited before tracing admission")
                    .unwrap();
                if let Some(why) = line.strip_prefix("packed compiler request: ") {
                    reason = Some(why.to_owned());
                }
                if let Some(data) = line.strip_prefix("hirsel-request-phases ") {
                    let event: serde_json::Value = serde_json::from_str(data).unwrap();
                    assert_eq!(event["pid"], child.id());
                    break event["work"].clone();
                }
            };
            assert!(
                work.get("packed products built").is_none()
                    && work.get("packed products opened").is_none()
            );
            (
                reason.unwrap(),
                work["admission packs reused"].as_u64().unwrap_or(0),
            )
        };
        let mut a = Fixture::packed_call();
        let mut b = Fixture::packed_foreign();
        let (mut c, claim) = Fixture::constant(5, None);
        c.pack();
        let (mut wrong, _) = Fixture::constant(6, Some(claim));
        wrong.pack();
        const ACCEPTED: &str = "packed compiler requires a local target";
        assert_eq!(submit(&mut a, limits()), (ACCEPTED.into(), 0));
        assert_eq!(submit(&mut b, limits()), (ACCEPTED.into(), 0));
        assert_eq!(
            submit(&mut a, limits()),
            (ACCEPTED.into(), u64::from(private))
        );
        assert_eq!(submit(&mut c, limits()), (ACCEPTED.into(), 0));

        let mut failures = Vec::new();
        let mut refuse = |fixture: &mut Fixture, limits, expected: &str, replay: bool| {
            let (why, hits) = submit(fixture, limits);
            assert!(why.starts_with(expected), "{why}");
            assert_eq!(hits, u64::from(private && replay), "{why}");
            failures.push(why);
        };
        let pack = ObjectKey {
            kind: ObjectKind::Body,
            hash: a.recipe.packs[0].hash,
        };
        a.objects.get_mut(&pack).unwrap()[0] ^= 1;
        refuse(&mut a, limits(), "Hash(", false);
        a.objects.get_mut(&pack).unwrap()[0] ^= 1;
        a.recipe.bodies.reverse();
        refuse(
            &mut a,
            limits(),
            "Malformed(unordered body references)",
            false,
        );
        a.recipe.bodies.reverse();
        refuse(&mut wrong, limits(), "Binding(a value object differs", true);
        refuse(
            &mut a,
            AdmissionLimits {
                edges: 1,
                ..limits()
            },
            "Limit(Edges",
            false,
        );
        b.recipe.launch.grants.clear();
        refuse(
            &mut b,
            limits(),
            "Binding(launch grant ordinals differ",
            true,
        );
        assert_eq!(
            submit(&mut a, limits()),
            (ACCEPTED.into(), u64::from(private))
        );
        drop(control);
        assert!(child.wait().unwrap().success());
        failures
    };
    assert_eq!(run(true), run(false));
}
