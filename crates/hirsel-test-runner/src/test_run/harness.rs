use super::{CheckedLaunch, NativeOptions, NativeStop, StagedBuild};
use hirsel_core_driver::prelude::*;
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

use hirsel_core_driver::test_inputs::test_selection as eval;

pub fn instances(
    tests: &[DefPath],
    sim: bool,
    seeds: u64,
    seed: Option<u64>,
    seed_base: u64,
) -> Vec<(DefPath, Option<u64>)> {
    let rows: Vec<(usize, Option<u64>)> =
        eval((0u8, tests.len(), sim, seeds, seed, seed_base)).expect("sealed test selection");
    rows.into_iter()
        .map(|(i, s)| (tests[i].clone(), s))
        .collect()
}

pub fn recorded_instances(
    tests: &[DefPath],
    rows: &[(String, Option<u64>)],
) -> Vec<(DefPath, Option<u64>)> {
    let names: Vec<String> = tests.iter().map(ToString::to_string).collect();
    let kept: Vec<(usize, Option<u64>)> = eval((1u8, names, rows)).expect("sealed test selection");
    kept.into_iter()
        .map(|(i, s)| (tests[i].clone(), s))
        .collect()
}

pub fn select_tests(
    product: &CheckProduct,
    runs: &hirsel_pkg::package_dir::TestRuns,
    owner: Option<&hirsel_core_ids::PackageId>,
    filters: &[String],
    exact: &[DefPath],
) -> Result<Vec<DefPath>, String> {
    let own: Vec<&DefPath> = product
        .tests()
        .filter(|p| owner.is_none_or(|o| &p.0.package == o))
        .collect();
    runs.check_names(&own.iter().copied().collect())?;
    let owner_label = owner.map(|o| format!("{}@{}", o.name, o.version));
    let own_names: Vec<String> = own.iter().map(|p| p.to_string()).collect();
    let other: Vec<(String, String)> = product
        .tests()
        .filter(|p| owner.is_some_and(|o| &p.0.package != o))
        .map(|p| {
            (
                p.to_string(),
                format!("{}@{}", p.0.package.name, p.0.package.version),
            )
        })
        .collect();
    let exact_names: Vec<String> = exact.iter().map(ToString::to_string).collect();
    let idx: Vec<usize> = eval((2u8, owner_label, own_names, other, filters, exact_names))?;
    Ok(idx.into_iter().map(|i| own[i].clone()).collect())
}

fn dir_slots(dirs: &[String]) -> Vec<(&str, Option<&str>)> {
    use hirsel_core_ids::launch::{installed_dir_path, read_only_dir_path};
    dirs.iter()
        .map(|s| {
            (
                s.as_str(),
                installed_dir_path(s).or_else(|| read_only_dir_path(s)),
            )
        })
        .collect()
}

pub(super) fn bind_fixtures(
    parameters: &[hirsel_core_ir::normal::EntryParameter],
    fixtures: &std::collections::BTreeMap<String, String>,
    directories: &mut Vec<String>,
    rebind: Option<&super::DirRequests>,
) -> Result<(), NativeStop> {
    let dir_kind = hirsel_pkg::grant::kind("Dir");
    let params: Vec<(&str, bool)> = parameters
        .iter()
        .filter(|p| hirsel_pkg::grant::kind_of_type(&p.ty) == dir_kind)
        .map(|p| (p.name.as_str(), rebind.is_some_and(|r| r.contains(&p.name))))
        .collect();
    let fix: Vec<(&str, &str)> = fixtures
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    *directories = eval((3u8, params, fix, dir_slots(directories))).map_err(NativeStop::Entry)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn configure(
    product: &CheckProduct,
    runs: &hirsel_pkg::package_dir::TestRuns,
    options: &NativeOptions,
    test: &DefPath,
    seeded: bool,
    corpus: bool,
    replay: bool,
    rebound: Option<&super::ReboundTestDirs>,
) -> Result<NativeOptions, NativeStop> {
    let mut opts = options.for_test(runs, test);
    let decl = product.test_entry(test).and_then(|r| r.as_ref().ok());
    let need_fix = decl.is_some() && rebound.is_none();
    let dir_kind = hirsel_pkg::grant::kind("Dir");
    let dir_params: Vec<&str> = decl
        .filter(|_| rebound.is_none())
        .into_iter()
        .flat_map(|d| &d.parameters)
        .filter(|p| hirsel_pkg::grant::kind_of_type(&p.ty) == dir_kind)
        .map(|p| p.name.as_str())
        .collect();
    let fix: Vec<(&str, &str)> = need_fix
        .then(|| {
            runs.fixtures
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect()
        })
        .unwrap_or_default();
    let slots = need_fix
        .then(|| dir_slots(&opts.directories))
        .unwrap_or_default();
    let exec = decl.map_or(0, |d| {
        d.parameters
            .iter()
            .filter(|p| p.ty == "core@1/core/Exec")
            .count()
    });
    let (test_exec, approved_exec, foreign): (Vec<_>, Vec<_>, Vec<_>) = match decl
        .filter(|_| !replay)
    {
        Some(d) => (
            opts.exec_grants()
                .iter()
                .take(exec)
                .map(|g| (g.request.text(), g.refusal()))
                .collect(),
            options
                .exec_grants()
                .iter()
                .map(|g| g.request.text())
                .collect(),
            d.parameters
                .iter()
                .filter_map(|p| p.foreign_interface())
                .map(|i| {
                    (
                        i,
                        opts.foreign_grants.contains(i),
                        options.foreign_grants.contains(i) || product.contains_foreign_module(i),
                    )
                })
                .collect(),
        ),
        None => Default::default(),
    };
    let (grant_seed, grant_corpus, bound_dirs, seal_exec): (
        bool,
        bool,
        Option<Vec<String>>,
        usize,
    ) = eval((
        4u8,
        seeded,
        corpus,
        replay,
        decl.is_some(),
        rebound.is_some(),
        dir_params,
        fix,
        slots,
        exec,
        test_exec,
        approved_exec,
        foreign,
    ))
    .map_err(NativeStop::Entry)?;
    for (needed, name) in [
        (grant_seed, super::SEED_ENV),
        (grant_corpus, crate::property_corpus::ENV),
    ] {
        if needed {
            let env = opts.env_patterns.get_or_insert_with(Default::default);
            if !env.covers(name) {
                env.extend(hirsel_core_net::EnvPatterns::parse(name).unwrap());
            }
            opts.grant_mask |= 1 << hirsel_pkg::grant::kind("Env").unwrap();
        }
    }
    if decl.is_some() {
        if let Some(rebound) = rebound {
            opts.directories.clone_from(&rebound.directories);
        } else if let Some(dirs) = bound_dirs {
            opts.directories = dirs;
        }
    }
    for grant in opts.exec_grants_mut().iter_mut().take(seal_exec) {
        if grant.base != hirsel_pkg::exec_binding::PolicyBase::Installed {
            grant.base = hirsel_pkg::exec_binding::PolicyBase::Workdir(std::env::current_dir()?);
        }
        grant.seal_policy().map_err(NativeStop::Entry)?;
    }
    opts.output = options
        .output
        .join(ContentHash::of_bytes(test.to_string().as_bytes()).to_string());
    Ok(opts)
}

pub(super) fn needs_exclusive_run(
    product: &CheckProduct,
    test: &DefPath,
    options: &NativeOptions,
) -> bool {
    let Some(Ok(entry)) = product.test_entry(test) else {
        return false;
    };
    let has = |k| options.grant_mask & (1 << hirsel_pkg::grant::kind(k).unwrap()) != 0;
    let params: Vec<&str> = entry.parameters.iter().map(|p| p.ty.as_str()).collect();
    eval((
        5u8,
        product.test_reaches_initial_foreign(test, options),
        options
            .directories
            .iter()
            .all(|d| hirsel_pkg::package_dir::private_directory(d)),
        has("Net"),
        has("Stdin"),
        !options.secret_grants.is_empty(),
        params,
    ))
    .expect("sealed test selection")
}
