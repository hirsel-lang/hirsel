use super::objects::Records;
use super::session::{Approvals, Event, Input, MAX_FRAME, Request, Wire, write_frame};
use hirsel_code_admission::AssemblyRecord;
use hirsel_core_ids::ContentHash;
use std::fs;
use std::io::Read;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

fn count_entries(dir: &Path) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| !e.file_name().as_encoded_bytes().starts_with(b".tmp"))
        .count()
}

struct LauncherProcess(Child);

impl Drop for LauncherProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn exchange(session: &mut UnixStream, request: Request) -> Event {
    write_frame(session, &request).unwrap();
    let mut length = [0; 4];
    session
        .read_exact(&mut length)
        .unwrap_or_else(|error| panic!("launcher frame length for {request:?}: {error}"));
    let length = u32::from_le_bytes(length) as usize;
    assert!((1..=MAX_FRAME).contains(&length));
    let mut frame = vec![0; length];
    session.read_exact(&mut frame).expect("launcher frame body");
    Event::decode(&frame).unwrap()
}

fn assemble_release(
    session: &mut UnixStream,
    n: u64,
    root: ContentHash,
    records: &Records,
    root_hub: bool,
) -> (AssemblyRecord, u64) {
    let attempt = super::laws::attempt(n);
    let admitted = exchange(
        session,
        Request::Admit(
            super::laws::group(),
            attempt,
            Input::Publication(root.0.to_vec()),
            Approvals::default(),
            super::admit::fixture_deadline_ms(),
        ),
    );
    let Event::Admitted(owner, admitted_root, summary, _) = admitted else {
        panic!("publication admission failed: {admitted:?}");
    };
    if root_hub {
        use hirsel_core_ids::launch::GrantKind;
        let slot = summary
            .bindings
            .iter()
            .find(|b| b.kind == GrantKind::ChildCall)
            .unwrap();
        assert_eq!((slot.slot, slot.param.as_str()), (6, "stop"));
        assert_eq!(slot.values, ["runs", "cancel"]);
        assert_eq!(slot.policy, None);
        let schemas = slot.hub.as_ref().unwrap();
        assert_eq!(schemas.argument, [3, 0, 0, 0, 0, 4]);
        assert_eq!(schemas.result, [3, 0, 0, 0, 0, 5]);
        assert!(summary.bindings.iter().any(|b| b.slot == 5
            && b.param == "runs"
            && b.kind == GrantKind::Places
            && b.values.is_empty()));
    }
    assert_eq!(owner, attempt);
    assert_eq!(admitted_root, root.0);
    let assembled = exchange(session, Request::Assemble(attempt, None));
    let Event::Assembled(owner, key, digest, _, assembly_ns, _) = assembled else {
        panic!("release assembly failed: {assembled:?}");
    };
    assert_eq!(owner, attempt);
    let record = records
        .assembly(ContentHash(key.try_into().unwrap()))
        .unwrap();
    assert_eq!(record.recipe, root);
    assert_eq!(record.digest.0.as_slice(), digest);
    assert!(!record.recording);
    write_frame(session, &Request::Release(attempt)).unwrap();
    (record, assembly_ns)
}

#[test]
fn s1_launcher_single_executor_and_assembly_cache_law() {
    launcher_assembly(None);
}

#[test]
#[cfg(hirsel_fault_laws)]
fn hosted_assembly_keeps_the_hosts_runtime() {
    let runtime = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_DEV_FAULT_RUNTIME").unwrap())
        .canonicalize()
        .unwrap();
    launcher_assembly(Some(&runtime));
}

#[cfg(hirsel_fault_laws)]
fn check_release_boundary(
    install: &Path,
    app: &Path,
    records: &Records,
    record: &AssemblyRecord,
    law_runtime: &Path,
) {
    use crate::fixtures::check_static_pie;
    use hirsel_code_admission::installation::Installed;
    use hirsel_pack::TARGET as HOST_TARGET;
    use hirsel_pkg::installed::registration::Flavour;
    use hirsel_test_platform::fault::{
        Action, Controller, INSTALL_FLAG, InstallScope, Plan, Point,
    };
    use object::{Object, ObjectSymbol, elf};

    let target = HOST_TARGET.triple();
    let installed = Installed::at(install).unwrap().unwrap();
    let release_runtime =
        crate::toolchain::installed_runtime(&installed, target, Flavour::PLAIN).unwrap();
    let (_, _, mut inputs) = crate::toolchain::dedicated_toolchain(
        crate::fixtures::identity_for_test(),
        &installed,
        target,
        Flavour::PLAIN,
    )
    .unwrap();
    assert_eq!(
        record.link_closure,
        crate::toolchain::link_closure(&inputs).unwrap()
    );
    assert_ne!(release_runtime, law_runtime);
    inputs.linked_runtime_digest = crate::toolchain::runtime_identity(law_runtime)
        .unwrap()
        .into();
    assert_ne!(
        record.link_closure,
        crate::toolchain::link_closure(&inputs).unwrap()
    );

    let law = app.join("law-client");
    let release = records.image_path(record.digest);
    let machine = match HOST_TARGET.arch() {
        hirsel_core_layout::Arch::X86_64 => elf::EM_X86_64,
        hirsel_core_layout::Arch::Aarch64 => elf::EM_AARCH64,
    };
    for (image, expected) in [(law, true), (release.clone(), false)] {
        match HOST_TARGET.os() {
            hirsel_core_layout::Os::Linux => check_static_pie(&image, machine, false),
            hirsel_core_layout::Os::Macos | hirsel_core_layout::Os::Ios => {}
        }
        let bytes = fs::read(image).unwrap();
        let elf = object::File::parse(&*bytes).unwrap();
        assert_eq!(
            elf.symbols().any(|symbol| symbol
                .name()
                .is_ok_and(|name| name.contains("hirsel_test_platform") && name.contains("fault"))),
            expected
        );
    }

    let mut command = Command::new(release);
    command.arg(format!("{INSTALL_FLAG}1")).current_dir(app);
    let (controller, child) = Controller::probe_release_installer(
        Plan {
            invocation: 1,
            point: Point::InstallBeforeClaim,
            action: Action::Exit,
            occurrence: 1,
        },
        InstallScope {
            image: record.digest.0,
            store: (1, 2),
            attempt: 1,
        },
        Duration::from_secs(30),
        command,
    )
    .unwrap();
    let status = child.wait_with_output().unwrap().status;
    assert_eq!(status.code(), Some(42), "{status}");
    controller.refused().unwrap();
}

#[cfg(hirsel_fault_laws)]
fn check_registered_archive_substitution(
    install: &Path,
    app: &Path,
    code: &Path,
    root: ContentHash,
    replacement: &Path,
) {
    use hirsel_code_admission::ObjectKind;
    use hirsel_code_admission::code_store::CodeStore;
    use hirsel_code_admission::installation::Installed;
    use hirsel_pack::TARGET as HOST_TARGET;
    use hirsel_pkg::installed::registration::Flavour;
    use std::os::unix::fs::symlink;

    let prefix = app.join("substituted");
    fs::create_dir(&prefix).unwrap();
    let registration = hirsel_config_schema::install_layout::REGISTRATION;
    fs::copy(install.join(registration), prefix.join(registration)).unwrap();
    fs::copy(install.join("hirsel"), prefix.join("hirsel")).unwrap();
    for path in ["lib", "core-packages", "link", "libexec"] {
        if install.join(path).exists() {
            symlink(install.join(path), prefix.join(path)).unwrap();
        }
    }
    let target = HOST_TARGET.triple();
    let runtime_at = |prefix| {
        Installed::at(prefix)
            .unwrap()
            .unwrap()
            .runtime(target, Flavour::PLAIN)
            .unwrap()
    };
    let archive = runtime_at(&prefix);
    fs::create_dir_all(archive.parent().unwrap()).unwrap();
    fs::copy(runtime_at(install), &archive).unwrap();
    let registered = ContentHash::of_bytes(&fs::read(&archive).unwrap());
    let actual = ContentHash::of_bytes(&fs::read(replacement).unwrap());
    assert_ne!(registered, actual);
    let incoming = archive.with_extension("replacement");
    fs::copy(replacement, &incoming).unwrap();
    fs::rename(incoming, &archive).unwrap();

    let mut recipe = Vec::new();
    CodeStore::new(code.to_owned())
        .open(ObjectKind::Recipe, root)
        .unwrap()
        .read_to_end(&mut recipe)
        .unwrap();
    let state = super::private_dir(prefix.join("state")).unwrap();
    let (mut session, _launcher) =
        start_launcher(Command::new(prefix.join("hirsel")).current_dir(app), &state);
    let group = super::laws::group();
    let bound = exchange(
        &mut session,
        Request::Bind(group.clone(), String::new(), String::new()),
    );
    assert!(
        matches!(bound, Event::Bound(owner, address, _) if owner == group && address.is_empty())
    );
    let store_entries = || {
        let mut entries = std::collections::BTreeMap::new();
        let mut directories = vec![state.clone()];
        while let Some(directory) = directories.pop() {
            for entry in fs::read_dir(directory).unwrap() {
                let entry = entry.unwrap();
                let metadata = entry.metadata().unwrap();
                if metadata.is_dir() {
                    directories.push(entry.path());
                }
                entries.insert(entry.path(), (metadata.len(), metadata.modified().unwrap()));
            }
        }
        entries
    };
    let before = store_entries();
    let attempt = super::laws::attempt(1);
    let event = exchange(
        &mut session,
        Request::Admit(
            group,
            attempt,
            Input::Attested(root.0.to_vec(), recipe),
            Approvals::default(),
            super::admit::fixture_deadline_ms(),
        ),
    );
    let expected = format!(
        "installed runtime archive {} digest mismatch: registered {registered}, found {actual}",
        archive.display()
    );
    assert!(
        matches!(&event, Event::AdmissionFailed(owner, super::session::Failure::Denied(reason))
        if *owner == attempt && reason == &expected),
        "{event:?}"
    );
    assert_eq!(store_entries(), before);
}

fn start_launcher(command: &mut Command, state: &Path) -> (UnixStream, LauncherProcess) {
    let control = state.join("control.sock");
    let mut launcher = LauncherProcess(
        command
            .args(["dev", "launcher", "--state"])
            .arg(state)
            .arg("--control")
            .arg(&control)
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(30);
    let session = loop {
        match UnixStream::connect(&control) {
            Ok(stream) => break stream,
            Err(error) => {
                assert!(launcher.0.try_wait().unwrap().is_none(), "{error}");
                assert!(
                    Instant::now() < deadline,
                    "launcher control socket: {error}"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    };
    session
        .set_read_timeout(Some(Duration::from_secs(240)))
        .unwrap();
    (session, launcher)
}

fn launcher_assembly(fault_runtime: Option<&Path>) {
    use hirsel_code_admission::parse_root;
    use object::Object;

    let install = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(std::env::var_os("HIRSEL_PLACE_TEST_INSTALL").unwrap())
        .canonicalize()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    for (name, manifest, main, packed) in [
        (
            "packed",
            include_str!("../testdata/hosted_open_place/hirsel.hcfg"),
            include_str!("../testdata/hosted_open_place/main.hirsel"),
            true,
        ),
        (
            "dedicated",
            r#"pkg_v1.Package(name: "local/s1_dedicated", version: "1.0.0",
                min_hirsel: "0.4.4", charge: ChargeV1,
                sources: [("main.hirsel", "main")], dependencies: [])"#,
            "pub fn main() -> Result[(), Exit] { Ok(()) }\n",
            false,
        ),
    ] {
        if packed && fault_runtime.is_some() {
            continue;
        }
        let app = dir.path().join(name);
        fs::create_dir(&app).unwrap();
        let state = super::private_dir(app.join("state")).unwrap();
        let (manifest, main) = if packed {
            (manifest.replace("[Dir(\".\"), Clock, Random, Tasks]", r#"[Dir("."), Clock, Random, Tasks, ChildCall(parameter:"stop",class:"runs",entry:"cancel")]"#),
            main.replace("    args: Args,\n) -> Result[(), Exit]", "    args: Args,\n    runs: places.Places,\n    stop: places.ChildCall[u16, u32],\n) -> Result[(), Exit]"))
        } else {
            (manifest.to_owned(), main.to_owned())
        };
        fs::write(app.join("hirsel.hcfg"), &manifest).unwrap();
        let main = if fault_runtime.is_some() {
            "pub fn main() -> Result[(), Exit] { Error(Exit(status: 42u8)) }\n".to_owned()
        } else {
            main
        };
        fs::write(app.join("main.hirsel"), &main).unwrap();
        let command = || {
            let mut command = Command::new(install.join("hirsel"));
            command
                .current_dir(&app)
                .env("XDG_RUNTIME_DIR", app.join("run"))
                .env("HIRSEL_JOBS", "2")
                .env("HIRSEL_MEMORY_LIMIT", "2G");
            command
        };
        let locked = command()
            .args(["lock", ".", "--offline", "--package-store"])
            .arg(state.join("packages"))
            .output()
            .unwrap();
        assert!(locked.status.success(), "{locked:?}");
        if let Some(runtime) = fault_runtime {
            use hirsel_pkg::installed::registration::runtime_path;
            use sha2::{Digest, Sha256};
            let target = hirsel_pack::TARGET.triple();
            let override_path = app.join(runtime_path(target, ContentHash::default()));
            fs::create_dir_all(override_path.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(runtime, &override_path).unwrap();
            let component = "libhirsel_data_decode_component.a";
            let bytes = fs::read(runtime.with_file_name(component)).unwrap();
            let digest = hirsel_core_ids::hex::encode(&Sha256::digest(&bytes));
            let shared = app.join("runtime").join(target).join(digest);
            fs::create_dir_all(&shared).unwrap();
            fs::write(shared.join(component), bytes).unwrap();
            let built = command()
                .args(["build", ".", "--backend", "cranelift", "--runtime"])
                .arg(override_path)
                .args(["--debug-lines", "on", "--output", "law-client"])
                .output()
                .unwrap();
            assert!(built.status.success(), "{built:?}");
            let local = Command::new(app.join("law-client")).output().unwrap();
            assert_eq!(local.status.code(), Some(42), "{local:?}");
        }
        let built = command()
            .args([
                "build",
                ".",
                "--emit",
                "recipe",
                "--backend",
                "cranelift",
                "--frozen",
                "--package-store",
            ])
            .arg(state.join("packages"))
            .arg("--code-store")
            .arg(state.join("code"))
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let root = parse_root(std::str::from_utf8(&built.stdout).unwrap().trim()).unwrap();

        let (mut session, _launcher) = start_launcher(&mut command(), &state);
        let group = super::laws::group();
        let bound = exchange(
            &mut session,
            Request::Bind(group.clone(), String::new(), String::new()),
        );
        assert!(
            matches!(bound, Event::Bound(owner, address, _) if owner == group && address.is_empty())
        );

        let scoped_attempt = super::laws::attempt(3);
        let refused = exchange(
            &mut session,
            Request::Admit(
                group.clone(),
                scoped_attempt,
                Input::Publication(root.0.to_vec()),
                Approvals {
                    room: Some(crate::operator::ClassRoom::ScopedPool(2)),
                    recording: packed,
                    ..Default::default()
                },
                super::admit::fixture_deadline_ms(),
            ),
        );
        let reason = if packed { "recording" } else { "Program" };
        assert!(
            matches!(&refused, Event::AdmissionFailed(a, super::session::Failure::Denied(s))
            if *a == scoped_attempt && s == &format!("{reason} requires room: Process")),
            "{refused:?}"
        );
        write_frame(&mut session, &Request::Release(scoped_attempt)).unwrap();

        if packed {
            let lock = fs::read(app.join("hirsel.lock")).unwrap();
            let packages: Vec<_> = hirsel_pkg::package_lock::pinned_roots(&lock)
                .unwrap()
                .into_iter()
                .map(|(_, root, _)| root.0)
                .collect();
            let tree = super::admit::Tree {
                package: ".".into(),
                files: vec![
                    ("hirsel.hcfg".into(), manifest.into_bytes()),
                    ("hirsel.lock".into(), lock),
                    ("main.hirsel".into(), main.into_bytes()),
                ],
                ..Default::default()
            };
            for (n, input, room) in [
                (
                    4,
                    Input::Publication(root.0.to_vec()),
                    Some(crate::operator::ClassRoom::Process),
                ),
                (5, Input::HubSource(tree.encode(), 64 << 20, vec![]), None),
            ] {
                let attempt = super::laws::attempt(n);
                let response = exchange(
                    &mut session,
                    Request::Admit(
                        group.clone(),
                        attempt,
                        input,
                        Approvals {
                            room,
                            packages: packages.clone(),
                            ..Default::default()
                        },
                        super::admit::fixture_deadline_ms(),
                    ),
                );
                assert!(
                    matches!(&response, Event::AdmissionFailed(a, super::session::Failure::Denied(s)) if *a == attempt && s == "a child template cannot request ChildCall"),
                    "{response:?}"
                );
                write_frame(&mut session, &Request::Release(attempt)).unwrap();
            }
        }
        let objects = state.join("objects");
        let records = Records::read_only(&objects).unwrap();
        assert_eq!(count_entries(&objects.join("assemblies")), 0);
        let (cold, cold_ns) = assemble_release(&mut session, 1, root, &records, packed);
        assert_eq!(cold.packed, packed);
        assert_eq!(count_entries(&objects.join("assemblies")), 1);
        assert_eq!(count_entries(&objects.join("modules")), usize::from(packed));
        assert_eq!(count_entries(&objects.join("images")), usize::from(!packed));

        #[cfg(hirsel_fault_laws)]
        if let Some(runtime) = fault_runtime {
            check_release_boundary(&install, &app, &records, &cold, runtime);
            check_registered_archive_substitution(
                &install,
                &app,
                &state.join("code"),
                root,
                runtime,
            );
        }

        if packed {
            let module =
                fs::read(records.open_module(cold.identity, cold.digest).unwrap()).unwrap();
            let module = hirsel_mod::Module::parse(&module).unwrap();
            assert_eq!(module.header.coreir, cold.recipe);
            assert_eq!(module.header.backend, hirsel_mod::Backend::Cranelift);
            let (warm, warm_ns) = assemble_release(&mut session, 2, root, &records, packed);
            assert_eq!(warm.identity, cold.identity);
            assert_eq!(warm.digest, cold.digest);
            assert!(
                warm_ns < cold_ns / 4,
                "cached assembly took {warm_ns} ns after a {cold_ns} ns cold assembly"
            );
            assert_eq!(count_entries(&objects.join("assemblies")), 1);
            assert_eq!(count_entries(&objects.join("modules")), 1);
            assert_eq!(count_entries(&objects.join("images")), 0);
        } else {
            records.open_image(cold.digest).unwrap();
            let bytes = fs::read(records.image_path(cold.digest)).unwrap();
            let image = object::File::parse(bytes.as_slice()).unwrap();
            assert_ne!(
                image.entry(),
                0,
                "Dedicated image must have a native entry point"
            );
        }
    }
}
