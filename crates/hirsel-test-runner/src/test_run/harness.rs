use super::{CheckedLaunch, NativeOptions, NativeStop, StagedBuild};
use hirsel_core_driver::{BuildProduct, CheckProduct, native_entry};
use hirsel_core_ids::{ContentHash, DefPath};
use std::sync::{Arc, Mutex, OnceLock};

pub(super) fn profile(
    product: &CheckProduct,
    test: &DefPath,
    configured: &NativeOptions,
    checked: &CheckedLaunch<'_>,
) -> Result<Option<ContentHash>, NativeStop> {
    let options = &checked.options;
    let instances = checked.reached.require()?;
    if options.recording
        || options.replay.is_some()
        || options.test_sweep.is_some()
        || options.logical_charge_report.is_some()
        || options.sim_providers.sim_world
        || !options.foreign_grants.is_empty()
        || checked.reached.foreign_functions().next().is_some()
        || !native_entry::can_share_test_image(product, instances)
    {
        return Ok(None);
    }
    let teardown = options.store_teardown
        && instances
            .iter()
            .any(|id| id.definition.to_string() == hirsel_core_ir::law::STORE_VERIFY_TEARDOWN);
    // Include the original directory paths before inherited slots replace them.
    let key = hirsel_core_ids::encoding::key(
        "hirsel.test-harness-profile.v1",
        &(
            &test.0.package,
            native_entry::policy(configured),
            native_entry::policy(options),
            &checked.decl.parameters,
            options.sim_providers,
            options.stack_reserve,
            options.instance_limit,
            options.workers,
            teardown,
        ),
    )?;
    Ok(Some(key))
}

pub(super) enum Build {
    Single(StagedBuild),
    Shared(Arc<Harness>, usize, NativeOptions),
}

#[derive(Default)]
pub(super) struct Harness {
    pending: Mutex<Vec<StagedBuild>>,
    image: OnceLock<Result<Arc<BuildProduct>, String>>,
}

impl Harness {
    pub(super) fn add(self: &Arc<Self>, build: &mut Build) {
        let options = match build {
            Build::Single(StagedBuild::Objects(objects)) => objects.options(),
            Build::Single(StagedBuild::Release(release)) => &release.options,
            Build::Shared(..) => unreachable!(),
        }
        .clone();
        let mut pending = self.pending.lock().unwrap();
        let shared = Build::Shared(self.clone(), pending.len(), options);
        let Build::Single(single) = std::mem::replace(build, shared) else {
            unreachable!()
        };
        pending.push(single);
    }

    fn link(&self) -> Result<BuildProduct, NativeStop> {
        let mut builds = std::mem::take(&mut *self.pending.lock().unwrap()).into_iter();
        let count = builds.len();
        eprintln!("hirsel test: compiling and linking shared harness for {count} tests");
        match builds.next().expect("a nonempty test group") {
            StagedBuild::Objects(first) => {
                let others = builds
                    .map(|build| match build {
                        StagedBuild::Objects(objects) => objects,
                        _ => unreachable!("one backend per test group"),
                    })
                    .collect();
                first.build_test_harness(others).map(|(built, _)| built)
            }
            StagedBuild::Release(first) => {
                let compiler = first.options.compiler;
                let others = builds.map(|build| match build {
                    StagedBuild::Release(release) => release.publication.open(compiler),
                    _ => unreachable!("one backend per test group"),
                });
                first.publication.open(compiler)?.assemble_test_harness(
                    &first.options,
                    first.counters,
                    first.library.as_deref(),
                    others,
                )
            }
        }
    }
}

impl Build {
    pub(super) fn assemble(
        self,
    ) -> Result<(Arc<BuildProduct>, NativeOptions, Option<String>), NativeStop> {
        match self {
            Self::Single(build) => {
                let (built, options) = build.assemble_with_options()?;
                Ok((Arc::new(built), options, None))
            }
            Self::Shared(harness, index, options) => {
                let image = harness.image.get_or_init(|| {
                    harness
                        .link()
                        .map(Arc::new)
                        .map_err(|error| error.to_string())
                });
                let image = image.clone().map_err(NativeStop::Link)?;
                let selector = native_entry::test_selector(index).map_err(NativeStop::Entry)?;
                Ok((image, options, Some(selector)))
            }
        }
    }
}

impl super::Published {
    pub(super) fn open(
        self,
        compiler: hirsel_core_ids::CompilerIdentity,
    ) -> Result<hirsel_core_driver::native::recipe_build::Publication, NativeStop> {
        Ok(match self {
            Self::Ready(publication) => publication,
            Self::Stored(root, store) => {
                hirsel_core_driver::native::recipe_build::Publication::open(
                    compiler,
                    &store,
                    root,
                    &hirsel_core_driver::code_admission::limits::local_admission_limits(),
                )
                .map_err(|error| NativeStop::Link(error.to_string()))?
            }
        })
    }
}

impl StagedBuild {
    pub(super) fn assemble_with_options(
        self,
    ) -> Result<(hirsel_core_driver::BuildProduct, NativeOptions), NativeStop> {
        match self {
            Self::Release(release) => release.assemble_with_options(),
            Self::Objects(objects) => objects.build_with_options(),
        }
    }
}
