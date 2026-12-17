//! An entry's launch plan: its parameters as grant requirements and the grant
//! bindings the build's options carry for them.
use crate::native::{NativeOptions, NativeStop};

/// The launch plan of an entry: its parameters as grant requirements and the
/// grant bindings `options` carries for them. The link step and a host that
/// serves the recipe in its own process both take their grants from this value.
pub fn launch_plan(
    identity: &str,
    parameters: &[hirsel_core_ir::normal::EntryParameter],
    options: &NativeOptions,
) -> std::result::Result<hirsel_core_net::LaunchPlan, NativeStop> {
    use hirsel_core_ids::launch::GrantKind;
    use hirsel_core_net::{LaunchBinding, LaunchParameter, MaskedGrant};
    if options
        .directories
        .iter()
        .any(|slot| slot.starts_with(hirsel_core_ids::launch::DIR_VIEW_PREFIX))
    {
        return Err(NativeStop::Entry(
            "this launch transport cannot carry a DirView".into(),
        ));
    }
    crate::native::recipe_grants::refuse_unmatched_grants(identity, parameters, options)?;
    if !options.require_entry_grants {
        crate::native::recipe_grants::refuse_ungranted_foreign(parameters, options)?;
    }
    let mut ordinals = [0u64; hirsel_pkg::grant::GRANT_NAMES.len()];
    let mut matched_secrets = 0usize;
    let mut matched_creds = 0usize;
    let mut grant_rows = Vec::with_capacity(parameters.len());
    let launch_parameters = parameters
        .iter()
        .enumerate()
        .map(|(slot, p)| {
            let foreign = p.foreign_interface();
            let kind = if foreign.is_some() {
                GrantKind::Foreign
            } else {
                let kind = hirsel_pkg::grant::kind_of_type(&p.ty)
                    .and_then(GrantKind::from_tag)
                    .ok_or_else(|| {
                        NativeStop::Entry(format!("unsupported provider parameter {}", p.ty))
                    })?;
                if kind == GrantKind::Foreign {
                    return Err(NativeStop::Entry(
                        "Foreign entry grant needs an interface".into(),
                    ));
                }
                kind
            };
            let provider = options.entry_providers.get(slot);
            let sim_net = kind == GrantKind::Net
                && (provider.is_some_and(|p| p.is_sim_net())
                    || options.entry_providers.is_empty() && options.sim_providers.net.is_some());
            let sim_fs = kind == GrantKind::Dir
                && (provider.is_some_and(|p| p.is_sim_fs())
                    || options.entry_providers.is_empty() && options.sim_providers.fs.is_some());
            let sim_bound = kind == GrantKind::Clock
                && (provider.and_then(|p| p.as_sim_clock()).is_some()
                    || options.entry_providers.is_empty() && options.sim_providers.clock.is_some())
                || kind == GrantKind::Random
                    && (provider.is_some_and(|p| p.is_sim_random())
                        || options.entry_providers.is_empty()
                            && options.sim_providers.random.is_some())
                || sim_net
                || sim_fs;
            let index = if sim_bound {
                0
            } else {
                let index = ordinals[kind as usize];
                ordinals[kind as usize] += 1;
                index
            };
            let binding = match kind {
                GrantKind::Dir => {
                    if sim_fs {
                        LaunchBinding::Dir(None)
                    } else {
                        LaunchBinding::Dir(options.directories.get(index as usize).cloned())
                    }
                }
                GrantKind::Secret => {
                    let grant = options
                        .secret_grants
                        .iter()
                        .find(|g| g.parameter() == p.name)
                        .cloned();
                    if grant.is_some() {
                        matched_secrets += 1;
                    }
                    LaunchBinding::Secret(grant)
                }
                GrantKind::Cred => {
                    let grant = options
                        .cred_grants
                        .iter()
                        .find(|g| g.parameter() == p.name)
                        .cloned();
                    if grant.is_some() {
                        matched_creds += 1;
                    }
                    LaunchBinding::Cred(grant)
                }
                GrantKind::Loader => {
                    LaunchBinding::Loader(options.loader_pools.get(index as usize).cloned())
                }
                GrantKind::Args => LaunchBinding::Args,
                GrantKind::Foreign => LaunchBinding::Foreign,
                GrantKind::Exec => LaunchBinding::Exec,
                GrantKind::Places => match options.delegated_places.get(&p.name) {
                    Some(target) => LaunchBinding::DelegatedPlaces(target.clone()),
                    None => LaunchBinding::Places,
                },
                GrantKind::Hub => LaunchBinding::Hub(options.hub_entries.get(&p.name).cloned()),
                GrantKind::ChildCall => {
                    LaunchBinding::ChildCall(options.child_calls.get(&p.name).cloned())
                }
                GrantKind::Seed => LaunchBinding::Seed,
                GrantKind::TelemetrySource => LaunchBinding::TelemetrySource,
                GrantKind::Cores => LaunchBinding::Cores(options.cores),
                other => LaunchBinding::Masked {
                    kind: MaskedGrant::from_kind(other).expect("all remaining kinds are masked"),
                    granted: sim_bound || options.grant_mask & other.bit() != 0,
                },
            };
            let empty = match kind {
                GrantKind::Foreign => {
                    foreign.is_none_or(|iface| !options.foreign_grants.contains(iface))
                }
                GrantKind::Exec => options.exec_grants.get(index as usize).is_none(),
                GrantKind::Loader => options.loader_pools.get(index as usize).is_none(),
                GrantKind::Dir => !sim_fs && options.directories.get(index as usize).is_none(),
                GrantKind::Net => {
                    !(sim_net
                        || (index == 0
                            && (!options.unix_roots.is_empty() || !options.net_rules.is_empty())))
                }
                GrantKind::Env => !(index == 0 && options.env_patterns.is_some()),
                GrantKind::ChildCall => options.child_calls.get(&p.name).is_none(),
                GrantKind::Hub => options.hub_entries.get(&p.name).is_none(),
                GrantKind::Places => options.delegated_places.get(&p.name).is_none(),
                GrantKind::Secret => matches!(binding, LaunchBinding::Secret(None)),
                GrantKind::Cred => matches!(binding, LaunchBinding::Cred(None)),
                GrantKind::Cores => options.cores.is_none(),
                GrantKind::Args | GrantKind::TelemetrySource => false,
                other => !(sim_bound || (index == 0 && options.grant_mask & other.bit() != 0)),
            };
            grant_rows.push((slot as u32, kind as u8, empty));
            Ok(LaunchParameter {
                index,
                name: p.name.clone(),
                binding,
            })
        })
        .collect::<std::result::Result<Vec<_>, NativeStop>>()?;
    if matched_secrets != options.secret_grants.len() {
        return Err(NativeStop::Entry(
            "Secret grants must name distinct Secret parameters".into(),
        ));
    }
    if matched_creds != options.cred_grants.len() {
        return Err(NativeStop::Entry(
            "Cred grants must name distinct Cred parameters".into(),
        ));
    }
    if options.require_entry_grants {
        crate::native::recipe_grants::refuse_ungranted_rows(&grant_rows, parameters)?;
    }
    Ok(hirsel_core_net::LaunchPlan {
        parameters: launch_parameters,
        net_rules: options.net_rules.clone(),
        unix_roots: options.unix_roots.clone(),
        env_patterns: options.env_patterns.clone(),
        root_limit: options.root_limit,
        place_allowance: options.place_allowance,
        accepts_place_links: options.accepts_place_links,
        target: options.target.clone(),
    })
}
