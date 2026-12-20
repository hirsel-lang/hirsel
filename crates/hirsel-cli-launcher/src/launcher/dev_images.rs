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
        use hirsel_code_admission::{code_store::CodeStore, read_listed_recipe};
        use hirsel_core_driver::native::recipe_build::read_packed_launch;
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

    #[test]
    fn dev_child_cannot_supply_compiler_policy_or_gain_a_designation() {
        use crate::launcher::objects::AssembledArtifact;
        use hirsel_code_admission::ObjectKind;
        use hirsel_code_admission::code_store::CodeStore;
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
