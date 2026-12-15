use super::{
    Artifact, BTreeMap, BTreeSet, Image, ImageFile, Images, Launcher, Lifecycle, admit, cgroup,
    cli, io, stores::Stores,
};
use hirsel_core_ids::CompilerIdentity;
use std::time::Duration;
use std::{fs::File, path::Path};

impl Image {
    pub fn dev_executable(path: &Path, n_place: u64, prefix: Vec<String>) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let mut hash = hirsel_core_ids::sha256::Sha256Writer::default();
        io::copy(&mut file, &mut hash)?;
        let digest = hash.finish();
        let services = hirsel_launch::read_services(&file)?;
        Ok(Self {
            sealed: Vec::new(),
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

pub(super) struct DevImages {
    members: BTreeMap<String, BTreeMap<[u8; 32], Image>>,
    published: Stores,
}

impl Launcher<DevImages> {
    pub(super) fn package_dev(
        compiler: CompilerIdentity,
        state: &Path,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut settings = crate::launch_settings::Assignments::default();
        let policy = crate::launch_settings::HostPolicy::resolve(&mut settings, None)?;
        let limits = admit::launcher_envelope(&mut settings, None)?;
        let mut launcher = Self::new_with(
            state,
            None,
            Lifecycle::Leader,
            || {
                Ok(DevImages {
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
            .ok_or_else(|| format!("dev member {member} holds no image with this digest"))
    }

    fn resolve(&self, assembly: [u8; 32]) -> Result<Image, String> {
        self.published.resolve(assembly)
    }

    fn for_image(&self, digest: [u8; 32]) -> Result<Image, String> {
        self.published.for_image(digest)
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
        reserved: &dyn Fn(hirsel_core_driver::code_admission::ObjectKey) -> bool,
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
        let mut launcher = Launcher::package_dev(hirsel_compiler_id::IDENTITY, state).unwrap();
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
