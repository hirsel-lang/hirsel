use super::{
    Artifact, BTreeMap, BTreeSet, Image, ImageFile, Images, Launcher, Lifecycle, admit, cgroup,
    cli, io, stores::Stores,
};
use hirsel_core_ids::CompilerIdentity;
use std::time::Duration;
use std::{fs::File, path::Path};

impl Image {
    /// Recover launch facts for a previously admitted dev module after the compiler
    /// matched its build inputs. The pack host verifies the blocks against this digest.
    pub fn dev_retained_module(
        compiler: CompilerIdentity,
        code: std::path::PathBuf,
        module: std::path::PathBuf,
        digest: hirsel_core_ids::ContentHash,
    ) -> Result<(Self, hirsel_mod::ServingRecipe, String), Box<dyn std::error::Error>> {
        use hirsel_code_admission::ObjectKind;
        use hirsel_code_admission::limits;
        use hirsel_core_driver::{
            code_admission::read_listed_recipe, code_store::CodeStore,
            native::recipe_build::read_packed_launch,
        };
        let (header, actual) = hirsel_mod::named(&File::open(&module)?)
            .map_err(|error| format!("module: {error:?}"))?;
        if actual != digest || header.compiler != compiler.0 {
            return Err("retained module or compiler mismatch".into());
        }
        let store = CodeStore::new(&code);
        let root = hirsel_core_ir::release_recipe::ObjectRef {
            hash: header.coreir,
            len: store.open(ObjectKind::Recipe, header.coreir)?.len(),
        };
        let decoded_bytes = limits::control_limits().decoded_bytes as u64;
        let (serving, plan) = read_packed_launch(&store, root, decoded_bytes, compiler)?;
        let services = hirsel_core_driver::native_entry::launch_config::services(&plan);
        if let Some(why) = super::pack_host::dev_pack_service_refusal(&services) {
            return Err(why.into());
        }
        let recipe = read_listed_recipe(&store, root, decoded_bytes)?;
        let image = Self {
            sealed: super::sealed::Entry::packed_recipe(&recipe.launch.grants)?,
            artifact: Artifact::Packed(super::PackedRelease {
                code,
                root,
                decoded_bytes,
                module,
            }),
            services,
            digest: digest.0,
            assembly: digest.0,
            recipe: Some(root.hash.0),
            n_place: recipe.launch.n_place,
            place: true,
            recording: false,
            prefix: Vec::new(),
            edge: None,
            env: None,
        };
        Ok((image, serving, plan.target))
    }

    pub fn dev_executable(path: &Path, n_place: u64, prefix: Vec<String>) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let mut hash = hirsel_core_ids::sha256::Sha256Writer::default();
        io::copy(&mut file, &mut hash)?;
        let digest = hash.finish();
        let mut services = hirsel_launch::read_services(&file)?;
        Ok(Self {
            sealed: crate::launcher::sealed::Entry::executable(std::mem::take(
                &mut services.sealed,
            ))?,
            artifact: Artifact::Executable {
                path: path.to_owned(),
                file: ImageFile::Verified(file),
            },
            services,
            digest,
            assembly: digest,
            recipe: None,
            n_place,
            place: true,
            recording: false,
            prefix,
            edge: None,
            env: None,
        })
    }
}

#[derive(Clone)]
#[cfg_attr(test, derive(Default))]
pub struct DevPolicy {
    pub host: crate::launch_settings::HostPolicy,
    pub compiler_args: Vec<String>,
}

pub(super) struct DevImages {
    compiler_args: Vec<String>,
    members: BTreeMap<String, BTreeMap<[u8; 32], Image>>,
    published: Stores,
}

impl Launcher<DevImages> {
    pub(super) fn package_dev(
        compiler: CompilerIdentity,
        state: &Path,
        DevPolicy {
            host: policy,
            compiler_args,
        }: DevPolicy,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut settings = crate::launch_settings::Assignments::default();
        let limits = admit::launcher_envelope(&mut settings, None)?;
        let mut launcher = Self::new_with(
            state,
            None,
            Lifecycle::Leader,
            || {
                Ok(DevImages {
                    compiler_args,
                    members: BTreeMap::new(),
                    published: Stores::open(
                        compiler,
                        state,
                        Duration::from_secs(policy.publication_grace),
                    )?,
                })
            },
            cgroup::delegated,
        )?;
        let records = launcher.objects.images.published.records();
        launcher.admit_with(cli::open_admission(
            compiler, state, records, limits, policy, true,
        )?)?;
        Ok(launcher)
    }
}

impl DevImages {
    fn apply_policy(&self, mut image: Image) -> Image {
        if image.services.compiler && matches!(image.artifact, Artifact::Executable { .. }) {
            image.prefix.extend_from_slice(&self.compiler_args);
        }
        image
    }

    pub(super) fn insert(&mut self, member: &str, image: Image) {
        self.members
            .entry(member.to_owned())
            .or_default()
            .insert(image.digest, image);
    }

    pub(super) fn remove(&mut self, member: &str, digest: [u8; 32]) {
        if let Some(images) = self.members.get_mut(member) {
            images.remove(&digest);
        }
    }

    pub(super) fn retain(&mut self, member: &str, digest: [u8; 32]) {
        if let Some(images) = self.members.get_mut(member) {
            images.retain(|key, _| *key == digest);
        }
    }
}

impl Images for DevImages {
    fn dev_image(&self, member: &str, digest: [u8; 32]) -> Result<Image, String> {
        self.members
            .get(member)
            .and_then(|images| images.get(&digest))
            .and_then(Image::copy)
            .map(|image| self.apply_policy(image))
            .ok_or_else(|| format!("dev member {member} holds no image with this digest"))
    }

    fn resolve(&self, assembly: [u8; 32]) -> Result<Image, String> {
        self.published
            .resolve(assembly)
            .map(|image| self.apply_policy(image))
    }

    fn for_image(&self, digest: [u8; 32]) -> Result<Image, String> {
        self.published
            .for_image(digest)
            .map(|image| self.apply_policy(image))
    }

    fn remember_description(
        &self,
        assembly: [u8; 32],
        ready: &super::PlaceReady,
    ) -> io::Result<()> {
        self.published.remember_description(assembly, ready)
    }

    fn collect(
        &self,
        keep: &BTreeSet<[u8; 32]>,
        reserved: &dyn Fn(hirsel_code_admission::ObjectKey) -> bool,
        checkpoint: &mut dyn FnMut(),
    ) -> io::Result<u64> {
        self.published.collect(keep, reserved, checkpoint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::{
        laws::{Rig, attempt, group},
        session::{
            Approvals, Event, Failure, Input, Launch, Mode, Refusal, Request, Seat, Wire,
            tests::serve_fixture,
        },
        stores::tests::publish_packed_fixture,
        supervision::{ChildProgram, DevDirs, StartCheck},
    };

    fn open(state: &Path) -> Launcher<DevImages> {
        let policy = DevPolicy {
            host: Default::default(),
            compiler_args: vec!["--hirsel-compiler-set=host.registry.check.wall_ms=1".into()],
        };
        let mut launcher =
            Launcher::package_dev(hirsel_compiler_id::IDENTITY, state, policy).unwrap();
        launcher
            .supervisor
            .supervise_dev_pack_host("/bin/false".into(), state.into());
        launcher
    }

    #[test]
    fn package_dev_admits_retained_code_and_checks_hub_sources() {
        let dir = tempfile::tempdir().unwrap();
        let launcher = open(dir.path());
        let mut rig = Rig { dir, launcher };
        rig.bind();
        let offer = |n, input| {
            Request::Admit(
                group(),
                attempt(n),
                input,
                Approvals::default(),
                admit::fixture_deadline_ms(),
            )
        };
        let tree = admit::Tree {
            package: ".".into(),
            files: vec![("hirsel.hcfg".into(), vec![])],
            ..Default::default()
        };
        assert_eq!(
            rig.ask(offer(1, Input::HubSource(tree.encode(), 1024, Vec::new()))),
            [Event::AdmissionFailed(
                attempt(1),
                Failure::Invalid("missing hirsel.lock".into())
            )]
        );
        assert!(
            std::fs::read_dir(rig.dir.path().join("objects/assemblies"))
                .unwrap()
                .next()
                .is_none()
        );
        let (record, _) = publish_packed_fixture(&rig.launcher.objects.images.published, 42);
        rig.launcher
            .handle(offer(2, Input::Publication(record.recipe.0.to_vec())));
        let events = rig.until(|events| !events.is_empty());
        assert!(
            matches!(events.as_slice(), [Event::Admitted(id, root, ..)] if *id == attempt(2) && *root == record.recipe.0),
            "{events:?}"
        );
    }

    fn child_launch(assembly: Vec<u8>, mode: Mode) -> Launch {
        Launch {
            group: group(),
            assembly,
            args: Vec::new(),
            mode,
            recording: None,
            generation: [0; 32],
            place: Some((7, 1)),
            seat: Some((
                Seat {
                    endpoint: "http://127.0.0.1:9000".into(),
                    region: "test".into(),
                    bucket: "pack".into(),
                    prefix: "fleet/place/7/".into(),
                },
                "tenant".into(),
            )),
            memory: None,
            net_allowances: None,
            core_allowances: None,
        }
    }

    fn sealed_place(work: &Path, name: &str) -> io::Result<Image> {
        use hirsel_core_driver::prelude::*;
        use hirsel_core_driver::test_fixtures::{native_options, source_request};
        use hirsel_core_driver::{Driver, native::Backend};
        use hirsel_core_ids::{DefPath, PackageId};
        use hirsel_meter::Meter;
        use std::fs;

        let mut inputs = hirsel_driver_fixtures::native_source_inputs(
            "pub fn main(k: Secret[Bytes]) -> Result[(), Exit] { runner.describe_launch() }",
            work,
        );
        let core = work.join("core.hirsel");
        let declarations = fs::read_to_string(&core).unwrap();
        fs::write(core, declarations + "pub opaque type List[T]\npub type Bytes = List[u8]\npub opaque resource type Secret[T]\n").unwrap();
        let runner = work.join("runner.hirsel");
        fs::write(
            &runner,
            "pub fn describe_launch() -> Result[(), Exit] { Ok(()) }",
        )
        .unwrap();
        let mut host = inputs.packages[0].clone();
        host.package = PackageId::v1("runner");
        host.toolchain = true;
        host.sources[0].file = runner;
        host.sources[0].modules = vec!["runner".into()];
        inputs.packages[0].dependencies.push(host.package.clone());
        inputs.packages.push(host);

        let compiler = hirsel_compiler_id::IDENTITY;
        let checked = Driver::new(compiler)
            .check(source_request(inputs, work), &mut Meter::new(false))
            .unwrap();
        assert!(checked.accepted(), "{:?}", checked.diagnostics);
        let mut options = native_options(compiler, Backend::Cranelift, work);
        options.root_limit = 64 << 20;
        options.secret_grants.push(
            hirsel_core_net::SecretGrant::new("k", &format!("sealed:{name}"), "mac").unwrap(),
        );
        let entry = DefPath::from_full("app@1/main/main").unwrap();
        let path = checked.build(&entry, &options).unwrap().executable;
        assert!(hirsel_launch::is_place(&File::open(&path).unwrap()));
        Image::dev_executable(&path, options.root_limit, vec![])
    }

    #[test]
    fn dev_executable_refuses_host_reserved_grants() {
        let dir = tempfile::tempdir().unwrap();
        let name = crate::sealed_store::FLEET_WORKER;
        let Err(error) = sealed_place(dir.path(), name) else {
            panic!("accepted a host-reserved secret");
        };
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(
            error.to_string(),
            format!("HostSealRefused: sealed secret `{name}` is host-reserved")
        );
    }

    #[test]
    fn dev_executable_serves_only_with_its_declared_sealed_right() {
        use crate::launcher::session::{ResolvedRoom, ServingRoom, Status};
        use crate::sealed_store::{self, Vault};

        if std::env::var_os("HIRSEL_TEST_SEALED_STATE").is_none() {
            let config = tempfile::tempdir().unwrap();
            let mut child = hirsel_test_platform::process::command();
            child
                .env("XDG_CONFIG_HOME", config.path())
                .env("HIRSEL_TEST_SEALED_STATE", config.path());
            hirsel_test_platform::process::run_exactly(
                child,
                "launcher::dev::images::tests::dev_executable_serves_only_with_its_declared_sealed_right",
            );
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path();
        let image = sealed_place(work, "root_k").unwrap();
        let digest = image.digest;
        let vault = Vault::at(work);
        vault
            .init(hirsel_core_net::host_envelope::public(&[7; 32]).unwrap())
            .unwrap();
        let install = |name, byte| {
            let sealed =
                sealed_store::encrypt(name, 1, &vault.recipient().unwrap(), &[byte; 32]).unwrap();
            vault.install(name, &sealed, false).unwrap();
        };
        install("other", 11);
        let mut launcher = open(work);
        launcher.supervisor.add_dev_member(
            "g",
            DevDirs {
                workdir: work.into(),
                store: work.into(),
                assets: None,
            },
        );
        launcher.supervisor.dev_trace = Some(
            crate::dev_telemetry::Session::start(work, "test".into(), "g".into(), false).unwrap(),
        );
        let inspect =
            r#"test -z "${HIRSEL_SECRET_RIGHTS+x}${XDG_CONFIG_HOME+x}" && ! ( : <&3 ) 2>/dev/null"#;
        let mut probe = Image::dev_executable(
            Path::new("/bin/sh"),
            image.n_place,
            vec!["-c".into(), inspect.into()],
        )
        .unwrap();
        probe.sealed = image.sealed.clone();
        let probe_digest = probe.digest;
        launcher.objects.images.insert("g", probe);
        launcher.objects.images.insert("g", image);
        let mut rig = Rig { dir, launcher };
        rig.bind();
        let launch = |digest: [u8; 32], mode| {
            let mut launch = child_launch(digest.to_vec(), mode);
            launch.seat = None;
            launch.place = None;
            launch
        };
        let mut serve = serve_fixture(0, None);
        serve.room = ServingRoom::Required(ResolvedRoom::Process);
        let missing = launch(digest, Mode::Serving(1, serve.clone()));
        let child = missing.child();
        assert_eq!(
            rig.ask(Request::Start(missing)),
            [Event::Refused(
                child,
                Refusal::Spawn(io::Error::from_raw_os_error(libc::ENOENT).to_string())
            )]
        );
        let mut run = |digest, mode| {
            let request = launch(digest, mode);
            let child = request.child();
            rig.launcher.handle(Request::Start(request));
            let events = rig.until(|events| {
                events
                    .iter()
                    .any(|e| matches!(e, Event::Ended(c, _) | Event::Refused(c, _) if c == &child))
            });
            assert!(
                events.iter().any(|e| matches!(e, Event::Ended(c, end) if c == &child && end.status == Status::Code(0))),
                "{events:?}"
            );
        };
        run(digest, Mode::Describe(attempt(2)));
        run(digest, Mode::Preview(attempt(3), vec![]));
        install("root_k", 22);
        run(probe_digest, Mode::Describe(attempt(4)));
        run(probe_digest, Mode::Preview(attempt(5), vec![]));
        run(digest, Mode::Serving(2, serve));
    }

    #[test]
    fn dev_child_cannot_supply_compiler_policy_or_gain_a_designation() {
        use crate::launcher::objects::AssembledArtifact;
        use hirsel_code_admission::ObjectKind;
        use hirsel_core_driver::code_store::CodeStore;
        use hirsel_core_driver::test_fixtures::admission::Fixture;
        use hirsel_core_ids::ContentHash;

        let dir = tempfile::tempdir().unwrap();
        let launcher = open(dir.path());
        let recipe = CodeStore::new(dir.path().join("code"))
            .put(ObjectKind::Recipe, &Fixture::leaf().recipe.encode())
            .unwrap();
        let bytes = std::fs::read("/bin/sh").unwrap();
        let record = hirsel_core_driver::native::recipe_build::assembly_record(
            recipe,
            ContentHash::default(),
            ContentHash::default(),
            hirsel_code_admission::limits::control_limits().decoded_bytes as u64,
            &bytes,
            false,
        );
        launcher
            .objects
            .images
            .published
            .records()
            .put_assembly(&record, AssembledArtifact::Executable(&bytes))
            .unwrap();
        let mut rig = Rig { dir, launcher };
        rig.bind();
        let mut start = child_launch(
            record.identity.0.to_vec(),
            Mode::Serving(1, serve_fixture(0, None)),
        );
        for injection in [
            "--hirsel-compiler-set=host.registry.check.wall_ms=60000",
            "--hirsel-compiler-settings=/tmp/other",
        ] {
            start.args = vec![
                "--hirsel-set=host.foreign.wasm_stack=65536".into(),
                injection.into(),
            ];
            assert_eq!(
                rig.ask(Request::Start(start.clone())),
                [Event::Refused(
                    start.child(),
                    Refusal::Image(
                        "Compiler grant settings must come from operator --settings or --set"
                            .into()
                    )
                )]
            );
        }
        start.args.clear();
        let StartCheck::Ready(ChildProgram::Application(image, _)) = rig
            .launcher
            .supervisor
            .check_start(&start, &mut rig.launcher.objects.images)
        else {
            panic!("valid child refused")
        };
        assert!(!image.services.compiler);
        assert!(image.prefix.is_empty());
        rig.launcher.supervisor.release_claim(&start.child());
    }

    #[test]
    fn published_child_helpers_use_the_assigned_place_without_a_store_seat() {
        let dir = tempfile::tempdir().unwrap();
        let launcher = open(dir.path());
        let mut rig = Rig { dir, launcher };
        rig.bind();
        let images = &mut rig.launcher.objects.images;
        let supervisor = &mut rig.launcher.supervisor;
        let record = publish_packed_fixture(&images.published, 44).0;
        for mode in [
            Mode::Describe(attempt(1)),
            Mode::Preview(attempt(2), vec![]),
            Mode::Prepare(attempt(3), "export".into(), vec![]),
        ] {
            let mut start = child_launch(record.identity.0.to_vec(), mode);
            assert!(matches!(
                supervisor.check_start(&start, images),
                StartCheck::Refused(Refusal::Mismatch)
            ));
            start.seat = None;
            let child = start.child();
            assert!(
                matches!(
                    supervisor.check_start(&start, images),
                    StartCheck::Ready(ChildProgram::Application(image, _)) if image.assembly == record.identity.0
                ),
                "{child:?}"
            );
            supervisor.release_claim(&child);
            start.place = None;
            assert!(matches!(
                supervisor.check_start(&start, images),
                StartCheck::Refused(Refusal::Mismatch)
            ));
        }
        let mut start = child_launch(
            record.identity.0.to_vec(),
            Mode::Serving(1, serve_fixture(0, None)),
        );
        start.seat = None;
        assert!(matches!(
            supervisor.check_start(&start, images),
            StartCheck::Refused(Refusal::Mismatch)
        ));
    }

    #[test]
    fn a_published_child_reopens_by_assembly_and_checks_its_recipe() {
        let dir = tempfile::tempdir().unwrap();
        let record = {
            let launcher = open(dir.path());
            publish_packed_fixture(&launcher.objects.images.published, 43).0
        };
        let launcher = open(dir.path());
        let mut rig = Rig { dir, launcher };
        rig.bind();
        let launcher = &mut rig.launcher;
        let mut serve = serve_fixture(0, None);
        serve.recipe = Some([0xff; 32]);
        let mut start = child_launch(record.identity.0.to_vec(), Mode::Serving(1, serve));
        let child = start.child();
        assert_eq!(
            launcher.ask_request(Request::Start(start.clone())),
            [Event::Refused(
                child.clone(),
                Refusal::Image(format!(
                    "assembly {}: launch recipe does not match assembly record",
                    record.identity
                ))
            )]
        );
        assert!(launcher.pack_host_pid().is_none());
        let Mode::Serving(_, serve) = &mut start.mode else {
            unreachable!()
        };
        serve.recipe = Some(record.recipe.0);
        let images = &mut launcher.objects.images;
        let supervisor = &mut launcher.supervisor;
        let StartCheck::Ready(ChildProgram::Application(mut image, _)) =
            supervisor.check_start(&start, images)
        else {
            panic!("published child failed start checks")
        };
        assert_eq!(
            (image.assembly, image.digest, image.recipe),
            (record.identity.0, record.digest.0, Some(record.recipe.0))
        );
        assert!(supervisor.dev_dirs(&child.group.name).is_none());
        supervisor.release_claim(&child);

        image.assembly = image.digest;
        image.recipe = None;
        images.insert("hub", image);
        start.assembly = record.digest.0.to_vec();
        assert!(
            matches!(supervisor.check_start(&start, images), StartCheck::Refused(Refusal::Image(why)) if why.starts_with("assembly record:"))
        );
        supervisor.add_dev_member(
            "g",
            DevDirs {
                workdir: rig.dir.path().into(),
                store: rig.dir.path().into(),
                assets: None,
            },
        );
        assert!(
            matches!(supervisor.check_start(&start, images), StartCheck::Refused(Refusal::Image(why)) if why == "dev member g holds no image with this digest")
        );
        images.insert("g", images.dev_image("hub", record.digest.0).unwrap());
        assert!(matches!(
            supervisor.check_start(&start, images),
            StartCheck::Ready(ChildProgram::Application(_, _))
        ));
        supervisor.release_claim(&child);
        images.remove("g", record.digest.0);
        assert!(images.dev_image("g", record.digest.0).is_err());
        assert!(images.dev_image("hub", record.digest.0).is_ok());
        images
            .collect(&BTreeSet::new(), &|_| false, &mut || {})
            .unwrap();
        assert!(images.resolve(record.identity.0).is_err());
        assert!(images.dev_image("hub", record.digest.0).is_ok());
    }
}
