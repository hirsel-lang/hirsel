use hirsel_core_ids::{encoding, launch::GrantKind};
use hirsel_core_net::{GrantRule, LaunchBinding, LaunchParameter, LaunchPlan};
use hirsel_host_tools::launch::{PlacesService, SealedGrant, SealedSlot, Services};
use serde::Serialize;

#[derive(Serialize)]
enum SealedBinding<'a> {
    Other,
    Cores(u32),
    ClassChild,
    OwningHub(&'a str),
    Places,
}

#[derive(Serialize)]
struct SealedParam<'a> {
    kind: u8,
    name: &'a str,
    granted: bool,
    binding: SealedBinding<'a>,
}

#[derive(Default, Serialize)]
struct EvalReq<'a> {
    op: u8,
    has_replay: bool,
    has_net_rules: bool,
    has_unix_roots: bool,
    uses_places_stream: bool,
    has_exec: bool,
    resolver_needed: bool,
    place: bool,
    place_allowance: Option<u64>,
    params: Vec<SealedParam<'a>>,
}

fn kind_tag(kind: GrantKind) -> u8 {
    match kind {
        GrantKind::Args => 1,
        GrantKind::Stdout => 2,
        GrantKind::Stderr => 3,
        GrantKind::Stdin => 4,
        GrantKind::Process => 5,
        GrantKind::Net => 6,
        GrantKind::Handover => 7,
        GrantKind::Foreign => 8,
        GrantKind::Compiler => 9,
        GrantKind::Seed => 10,
        _ => 0,
    }
}

fn seal_params(parameters: &[LaunchParameter]) -> Vec<SealedParam<'_>> {
    parameters
        .iter()
        .map(|p| SealedParam {
            kind: kind_tag(p.kind()),
            name: &p.name,
            granted: p.is_granted(),
            binding: match &p.binding {
                LaunchBinding::Cores(Some(c)) => SealedBinding::Cores(*c),
                LaunchBinding::DelegatedPlaces(_) | LaunchBinding::Hub(Some(_)) => {
                    SealedBinding::ClassChild
                }
                LaunchBinding::ChildCall(Some((m, _))) => SealedBinding::OwningHub(m),
                LaunchBinding::Places => SealedBinding::Places,
                _ => SealedBinding::Other,
            },
        })
        .collect()
}

fn sealed_grants(parameters: &[LaunchParameter]) -> Vec<SealedGrant> {
    use hirsel_core_net::{CredSource, SecretSource, bound_cred_grants, bound_secret_grants};
    let secrets = bound_secret_grants(parameters)
        .enumerate()
        .filter_map(|(i, grant)| {
            let grant = grant?;
            let SecretSource::Sealed(name) = grant.source() else {
                return None;
            };
            Some(SealedGrant {
                slot: SealedSlot::Secret(i as u32),
                name: name.clone(),
                policy: grant.policy().text(),
            })
        });
    let creds = bound_cred_grants(parameters)
        .enumerate()
        .filter_map(|(i, grant)| {
            let grant = grant?;
            let CredSource::Sealed(name) = grant.source() else {
                return None;
            };
            Some(SealedGrant {
                slot: SealedSlot::Cred(i as u32),
                name: name.clone(),
                policy: grant.policy().text(),
            })
        });
    secrets.chain(creds).collect()
}

/// What a launch of `plan` needs from its launcher, as a linked image's launch section
/// records it.
pub fn services(plan: &LaunchPlan) -> Result<Services, String> {
    let input = encoding::encode_fixed(&EvalReq {
        uses_places_stream: plan.uses_places_stream(),
        params: seal_params(&plan.parameters),
        ..Default::default()
    })
    .map_err(|e| e.to_string())?;
    type Reply = (
        bool,
        bool,
        Option<u32>,
        Option<(u16, u16, bool)>,
        Option<PlacesService>,
        u64,
        bool,
    );
    let reply: Result<Reply, String> =
        encoding::read_fixed(&crate::plan("launch-config", input)?).map_err(|e| e.to_string())?;
    let (_, compiler, cores, handover, places, _, _) = reply?;
    let mut resolver = hirsel_host_tools::launch::resolver::Ceiling::default();
    for rule in &plan.net_rules {
        if let GrantRule::Resolve(r) = rule {
            resolver.resolve(r.pattern_text())
        }
    }
    for grant in plan.cred_grants().flatten() {
        resolver.credential(&grant.source().text())
    }
    Ok(Services {
        sealed: sealed_grants(&plan.parameters),
        handover,
        cores,
        resolver,
        compiler,
        places,
        exec: false,
    })
}

#[cfg(test)]
pub fn net_rule(rule: &hirsel_core_net::GrantRule) -> Result<String, String> {
    fn eval(r: &impl Serialize) -> Result<String, String> {
        let input = encoding::encode_fixed(r).map_err(|e| e.to_string())?;
        encoding::read_fixed(&crate::plan("recipe-grants", input)?).map_err(|e| e.to_string())
    }
    use hirsel_core_net::{AddressFamily, GrantRule, Reach, RuleRow, TlsTrust};
    let tls_fields = |r: &hirsel_core_net::TlsRule| {
        let (first, last) = r.ports();
        let (trust_kind, trust_hash) = match r.trust() {
            TlsTrust::System => (0u8, String::new()),
            TlsTrust::Roots(hash) => (1u8, hirsel_core_ids::ContentHash(hash).to_string()),
            TlsTrust::Any => (2u8, String::new()),
        };
        (r.pattern_text(), first, last, trust_kind, trust_hash)
    };
    match rule {
        GrantRule::Address(rule) => {
            let direction = rule.direction().word();
            let row = RuleRow::from(*rule);
            let ip = if row.family == AddressFamily::V4 as u8 {
                std::net::IpAddr::V4(std::net::Ipv4Addr::from(row.lo as u32))
            } else {
                std::net::IpAddr::V6(std::net::Ipv6Addr::from(
                    (u128::from(row.hi) << 64) | u128::from(row.lo),
                ))
            };
            eval(&(
                6u8,
                0u8,
                direction,
                ip.to_string(),
                row.bits,
                row.first,
                row.last,
                row.reach == Reach::Public as u8,
                0u8,
                "",
                "",
            ))
        }
        GrantRule::Tls(r) => {
            let (pattern, first, last, trust_kind, trust_hash) = tls_fields(r);
            eval(&(
                6u8, 1u8, "", pattern, 0u8, first, last, false, trust_kind, trust_hash, "",
            ))
        }
        GrantRule::TlsClient(r) => {
            let (pattern, first, last, trust_kind, trust_hash) = tls_fields(r);
            eval(&(
                6u8, 2u8, "", pattern, 0u8, first, last, false, trust_kind, trust_hash, "",
            ))
        }
        GrantRule::Resolve(r) => eval(&(
            6u8,
            3u8,
            "",
            r.pattern_text(),
            0u8,
            0u16,
            0u16,
            false,
            0u8,
            "",
            "",
        )),
        GrantRule::Unix(r) => {
            let (root, path) = r.endpoint().expect("launch rule has a concrete endpoint");
            eval(&(
                6u8,
                4u8,
                r.direction.word(),
                root,
                0u8,
                0u16,
                0u16,
                false,
                0u8,
                "",
                path,
            ))
        }
    }
}
