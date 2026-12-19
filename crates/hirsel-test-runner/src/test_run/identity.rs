use super::snapshot::Leaves;
use super::{CheckedLaunch, Runner, SEED_ENV};
use hirsel_core_driver::entry_binding::EntryDecl;
use hirsel_core_driver::native::EntryProvider;
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::remote::verdict::Domain;
use hirsel_core_driver::test_inputs::{
    TestLeaf, retained_test_closure, test_launch_inputs, test_launch_inputs_without_reach,
    test_options,
};
use hirsel_core_driver::{CheckProduct, NativeStop, Reachable, native::NativeOptions};
use hirsel_core_ids::{ContentHash, DefPath};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Bindings {
    parameters: Vec<(String, String)>,
    mask: u64,
    root_limit: u64,
    directories: Vec<String>,
    env: Option<String>,
    foreign: std::collections::BTreeSet<String>,
}

pub(super) fn bindings(decl: &EntryDecl, options: &NativeOptions) -> Bindings {
    Bindings {
        parameters: decl
            .parameters
            .iter()
            .map(|parameter| (parameter.name.clone(), parameter.ty.clone()))
            .collect(),
        mask: options.grant_mask,
        root_limit: options.root_limit,
        directories: options
            .directories
            .iter()
            .map(|directory| {
                let read_only = hirsel_core_ids::launch::read_only_dir_path(directory);
                if std::path::Path::new(read_only.unwrap_or(directory)).is_absolute() {
                    if read_only.is_some() {
                        return "<inherited read-only directory>".into();
                    }
                    "<inherited directory>".into()
                } else {
                    directory.clone()
                }
            })
            .collect(),
        env: options
            .env_patterns
            .as_ref()
            .map(|patterns| patterns.text()),
        foreign: options.foreign_grants.clone(),
    }
}

pub(super) fn live_reason_without_reach(
    product: &CheckProduct,
    decl: &EntryDecl,
    options: &NativeOptions,
    runner: &Runner,
    recorded: bool,
) -> Option<&'static str> {
    if !matches!(runner, Runner::Native) {
        return Some("external runner");
    }
    if options.test_sweep.is_some() {
        return Some("refusal sweep");
    }
    if options
        .sim_config
        .as_ref()
        .is_some_and(|cfg| cfg.replay.is_some())
    {
        return Some("sim replay");
    }
    if options.replay.is_some()
        || options.logical_charge_report.is_some()
        || options.recording && !recorded
    {
        return Some("requested execution evidence");
    }
    for (i, parameter) in decl.parameters.iter().enumerate() {
        match parameter.foreign_interface() {
            Some(interface) if product.contains_foreign_module(interface) => {
                continue;
            }
            Some(_) => return Some("native foreign grant"),
            None => (),
        }
        let kind = parameter.ty.strip_prefix("core@1/core/").unwrap_or("");
        let provider = options.entry_providers.get(i);
        match kind {
            "Args" => (),
            "Tasks" if granted(options, kind) => (),
            "Clock" if provider.and_then(EntryProvider::as_sim_clock).is_some() => (),
            "Random" if provider.is_some_and(EntryProvider::is_sim_random) => (),
            "Telemetry" if provider.is_some_and(EntryProvider::is_sim_telemetry) => (),
            "Net" if provider.is_some_and(EntryProvider::is_sim_net) => (),
            "Dir"
                if provider.is_some_and(EntryProvider::is_sim_dir)
                    || provider.is_some_and(EntryProvider::is_sim_fs) => {}
            "Stdout" | "Stderr" if granted(options, kind) => {
                return Some("host output stream");
            }
            "Env" if granted(options, kind) => {
                if !options.env_patterns.as_ref().is_some_and(|patterns| {
                    patterns
                        .text()
                        .split(',')
                        .all(|pattern| pattern == SEED_ENV)
                }) {
                    return Some("caller environment grant");
                }
            }
            "Tasks" | "Stdout" | "Stderr" | "Env" => return Some("unbound entry provider"),
            _ => return Some("live entry provider"),
        }
    }
    if std::env::vars_os().any(|(name, _)| {
        let name = name.to_string_lossy();
        name.starts_with("LD_")
            || name.starts_with("DYLD_")
            || matches!(
                name.as_ref(),
                "HIRSEL_OPERATOR_FD"
                    | "HIRSEL_LAUNCH_IMAGE"
                    | "HIRSEL_PROFILE"
                    | "HIRSEL_PROFILE_MEM"
                    | "HIRSEL_UNIT_OBSERVE"
                    | "HIRSEL_TAPE_ORDER_ONLY"
                    | "HIRSEL_CAPTURE_OUTPUTS_V1"
                    | "HIRSEL_RT_RANDOM_TEST"
                    | "HIRSEL_ALLOC"
                    | "HIRSEL_UDP_MEASURE_CLOCK"
                    | "HIRSEL_TEST_METER_OUT"
                    | "HIRSEL_COVERAGE_WARM"
            )
    }) {
        return Some("ambient runtime override");
    }
    None
}

pub(super) fn live_reason(
    product: &CheckProduct,
    decl: &EntryDecl,
    reached: &Reachable<'_>,
    options: &NativeOptions,
    runner: &Runner,
    recorded: bool,
) -> Option<&'static str> {
    if let Some(reason) = live_reason_without_reach(product, decl, options, runner, recorded) {
        return Some(reason);
    }
    if reached.native_foreign_functions(product).next().is_some() {
        return Some("native foreign reach");
    }
    None
}

fn granted(options: &NativeOptions, kind: &str) -> bool {
    hirsel_pkg::grant::kind(kind).is_some_and(|bit| options.grant_mask & (1 << bit) != 0)
}

pub(super) fn test_key(
    test: &DefPath,
    decl: &EntryDecl,
    address: ContentHash,
    leaves: &[TestLeaf],
    foreign: &[ContentHash],
    launch: ContentHash,
    options: &NativeOptions,
    laws: bool,
) -> Result<ContentHash, NativeStop> {
    // The guest cannot observe the runner's watchdog, and a timed-out run
    // records no pass, so no timeout enters.
    Ok(hirsel_core_ids::encoding::key(
        "hirsel.test-fixed-inputs.v3",
        &(
            test,
            decl,
            address,
            leaves,
            foreign,
            launch,
            test_options(options),
            hirsel_core_ids::launch::TEST_SCHEDULE_ENV,
            laws,
        ),
    )?)
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct InstancePlan {
    pub inputs: Option<ContentHash>,
    pub live: Option<String>,
    pub leaves: Vec<u32>,
    pub bindings: ContentHash,
    pub launch: ContentHash,
    pub epoch: u64,
}

pub(super) fn host_epoch(options: &NativeOptions) -> u64 {
    let domain = Domain::host(options.compiler);
    options
        .verdict_epochs
        .get(&domain.epoch_name())
        .copied()
        .unwrap_or(0)
        .max((options.remote.as_ref()).map_or(0, |remote| remote.epoch(&domain)))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn proxy_key(
    product: &CheckProduct,
    test: &DefPath,
    options: &NativeOptions,
    runner: &Runner,
    laws: bool,
    recorded: bool,
) -> Result<Option<ContentHash>, NativeStop> {
    if product.snapshot == ContentHash::default() || !options.foreign_grants.is_empty() {
        return Ok(None);
    }
    let Some(Ok(decl)) = product.test_entry(test) else {
        return Ok(None);
    };
    if live_reason_without_reach(product, decl, options, runner, recorded).is_some() {
        return Ok(None);
    }
    let isa = hirsel_core_layout::isa::standalone_level();
    if isa.is_none() {
        return Ok(None);
    }
    let (launch, hirsel_launcher) = test_launch_inputs_without_reach(options)?;
    if !hirsel_launcher {
        return Ok(None);
    }
    let dispatch = hirsel_core_ids::encoding::key("hirsel.test-dispatch.v1", &(launch, isa))?;
    Ok(Some(hirsel_core_ids::encoding::key(
        "hirsel.test-pass-proxy.v2",
        &(
            product.snapshot,
            test,
            decl,
            dispatch,
            test_options(options),
            hirsel_core_ids::launch::TEST_SCHEDULE_ENV,
            laws,
            options.store_teardown,
            recorded,
            options.coverage.is_some(),
        ),
    )?))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn proxy_lookup(
    product: &CheckProduct,
    test: &DefPath,
    options: &NativeOptions,
    runner: &Runner,
    cache: Option<&super::cache::TestCache>,
    rerun: bool,
    seed: Option<u64>,
    laws: bool,
    recorded: bool,
) -> Result<(Option<ContentHash>, Option<super::cache::Pass>), NativeStop> {
    let Some(cache) = cache else {
        return Ok((None, None));
    };
    let Some(pkey) = proxy_key(product, test, options, runner, laws, recorded)? else {
        return Ok((None, None));
    };
    if rerun {
        return Ok((Some(pkey), None));
    }
    let Some((inputs, portable)) = cache.proxy(pkey) else {
        return Ok((Some(pkey), None));
    };
    let epoch = host_epoch(options);
    let key = InstancePlan::key_for(inputs, seed, epoch);
    let claim = super::cache::Claim {
        config: inputs,
        domain: Domain::host(options.compiler),
        epoch,
    };
    let pass = cache.configured(options.remote.clone(), portable).get(
        key,
        &claim,
        laws,
        options.coverage.is_some(),
    );
    Ok((Some(pkey), pass))
}

impl InstancePlan {
    pub(super) fn key_for(inputs: ContentHash, seed: Option<u64>, epoch: u64) -> ContentHash {
        let seed = seed.map(u64::to_le_bytes);
        ContentHash::of_parts(
            "hirsel.test-pass.v4",
            [
                inputs.0.as_slice(),
                seed.as_ref().map_or(&[][..], |bytes| bytes.as_slice()),
                &epoch.to_le_bytes()[..],
            ],
        )
    }

    pub(super) fn key(&self, seed: Option<u64>) -> Option<ContentHash> {
        Some(Self::key_for(self.inputs?, seed, self.epoch))
    }

    pub(super) fn claim(&self, options: &NativeOptions) -> Option<super::cache::Claim> {
        Some(super::cache::Claim {
            config: self.inputs?,
            domain: Domain::host(options.compiler),
            epoch: self.epoch,
        })
    }
}

impl CheckedLaunch<'_> {
    pub(super) fn portable(&self, recorded: bool, laws: bool) -> bool {
        matches!(
            self.options.link,
            hirsel_core_driver::native::Link::Installed(_)
        ) && (!recorded || laws)
            && self.options.coverage.is_none()
            && self.options.test_sweep.is_none()
    }

    pub(super) fn plan(
        &self,
        product: &CheckProduct,
        test: &DefPath,
        runner: &Runner,
        laws: bool,
        recorded: bool,
        shared: Option<&mut Leaves>,
    ) -> Result<InstancePlan, NativeStop> {
        let explain = shared.is_some();
        let (decl, options, reached) = (self.decl, &self.options, &self.reached);
        let mut live =
            live_reason(product, decl, reached, options, runner, recorded).map(str::to_owned);
        let (leaves, mut outside) = if explain || live.is_none() {
            retained_test_closure(product, reached)?
        } else {
            (Vec::new(), None)
        };
        if options.sim_providers.sim_world && outside.as_deref() == Some("helper unit") {
            outside = None;
        }
        if !self.host_grants.is_empty() && live.is_none() {
            live = Some("host-nondeterministic".into());
        }
        live = live.or(outside);
        if live.is_none() && self.isa.is_none() {
            live = Some("unsupported native CPU".into());
        }
        let bindings = hirsel_core_ids::encoding::key(
            "hirsel.test-bindings.v1",
            &hirsel_core_driver::native_entry::policy(options),
        )?;
        let launch = if explain || live.is_none() {
            let (launch, hirsel_launcher) =
                test_launch_inputs(product, self.native.as_ref(), options)?;
            if !hirsel_launcher && live.is_none() {
                live = Some("unverified executable startup".into());
            }
            hirsel_core_ids::encoding::key("hirsel.test-dispatch.v1", &(launch, self.isa))?
        } else {
            ContentHash::default()
        };
        let foreign = if explain || live.is_none() {
            product.admit_test_foreign(reached, options)?
        } else {
            Vec::new()
        };
        let inputs = if live.is_none() {
            Some(test_key(
                test,
                decl,
                reached.address(test)?,
                &leaves,
                &foreign,
                launch,
                options,
                laws,
            )?)
        } else {
            None
        };
        let leaves = match shared {
            Some(shared) => leaves
                .into_iter()
                .map(|leaf| shared.intern(leaf))
                .collect::<Result<_, _>>()?,
            None => Vec::new(),
        };
        let epoch = host_epoch(options);
        Ok(InstancePlan {
            inputs,
            live,
            leaves,
            bindings,
            launch,
            epoch,
        })
    }
}
