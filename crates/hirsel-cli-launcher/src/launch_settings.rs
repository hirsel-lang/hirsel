use std::time::{Duration, Instant};

pub use hirsel_config_schema::launch::*;

const REGISTRY_HOST_SETTINGS: &str = "--hirsel-registry-host-settings=";

pub fn require_loopback_cache_off(
    settings: &mut Assignments,
) -> Result<(), Box<dyn std::error::Error>> {
    fn size(settings: &mut Assignments, key: &str) -> Result<u64, Box<dyn std::error::Error>> {
        settings.take(key).map_or(Ok(0), |value| {
            value
                .parse()
                .map_err(|_| format!("{key}: expects bytes").into())
        })
    }
    if size(settings, "host.objects_cache_bytes")? != 0
        || size(settings, "host.warmup_budget_bytes")? != 0
    {
        return Err(
            "objects-cache=0 invariant violated: objects_cache_bytes and warmup_budget_bytes must be 0 against loopback local_bucket"
                .into(),
        );
    }
    Ok(())
}

pub fn registry_readiness_arguments(
    mut arguments: Vec<String>,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut paths = arguments
        .iter()
        .enumerate()
        .filter_map(|(index, argument)| {
            argument
                .strip_prefix(REGISTRY_HOST_SETTINGS)
                .map(|path| (index, path))
        });
    let Some((index, path)) = paths.next() else {
        return Ok(arguments);
    };
    if paths.next().is_some() {
        return Err("registry host settings assigned twice".into());
    }
    let host =
        hirsel_config_schema::read_file::<hirsel_config_schema::host_v1::Host>(path.as_ref())?;
    if let Some(settings) = host.registry_readiness {
        let threshold = settings.threshold_ms.unwrap_or(1000);
        let memory = settings.memory_bytes.unwrap_or(65536);
        let interval = settings.interval_ms.unwrap_or(60000);
        if threshold == 0 || threshold.checked_mul(1_000_000).is_none() {
            return Err(
                "registry_readiness.threshold_ms must fit positive monotonic nanoseconds".into(),
            );
        }
        if memory < 8192 {
            return Err("registry_readiness.memory_bytes must be at least 8192".into());
        }
        if interval < 60000 || interval.checked_mul(1_000_000).is_none() {
            return Err("registry_readiness.interval_ms must be at least 60000 and fit monotonic nanoseconds".into());
        }
        if settings.enabled == Some(true) {
            arguments[index] =
                format!("--registry-readiness-flight={threshold},{memory},{interval}");
            return Ok(arguments);
        }
    }
    arguments.remove(index);
    Ok(arguments)
}

pub fn duration(field: Number, value: u64) -> Result<Duration, String> {
    let value = Duration::from_millis(field.check(value)?);
    Instant::now()
        .checked_add(value)
        .map(|_| value)
        .ok_or_else(|| format!("{}: deadline does not fit this host's clock", field.key))
}

pub fn forward_approved(
    package: &std::path::Path,
    approved: &hirsel_core_ir::release_recipe::Launch,
    args: &mut Vec<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let declared = hirsel_pkg::package_workspace::launch_settings(package)?;
    for (key, explicit, current) in [
        (BUILD_ROOT.key, declared.root_limit, approved.root_limit),
        (PLACE_BYTES.key, declared.n_place, approved.n_place),
    ] {
        match explicit {
            None => args.extend(["--set".into(), format!("{key}={current}")]),
            Some(value) if value == current => {}
            Some(value) => {
                return Err(format!(
                    "{key}: {value} differs from the approved allowance {current}"
                )
                .into());
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub struct HostPolicy {
    pub handover: HandoverLimits,
    pub admission_ms: u64,
    pub cutover_pause_ms: u64,
    pub evolve_pause_rows: u64,
    pub evolve_rounds: u64,
    pub source_bytes: u64,
    pub manifest_bytes: u64,
    pub diagnostics_bytes: u64,
    pub reply_bytes: u64,
    pub workload_page: u64,
    pub event_retention: u64,
    pub event_page: u64,
    pub backoff_first: u64,
    pub max: u64,
    pub healthy_reset: u64,
    pub interval: u64,
    pub publication_grace: u64,
    pub place_key_bytes: u64,
    pub place_seed_bytes: u64,
    pub edge_keks: u64,
    pub place_publish_cpu_seconds: u64,
    pub place_publish_memory_bytes: u64,
    pub place_publish_wall_ms: u64,
    pub place_publish_slots: u64,
    pub place_image_bytes: u64,
    pub place_pack_processes: u64,
    pub place_workspace: crate::launcher::pack_host::WorkspaceSettings,
    pub fleet_background: u64,
    pub dedicated_total: u32,
    pub retired_code_bytes: u64,
}

pub type Edge = hirsel_config_schema::host_v1::EdgeSettings;
pub type CertSettings = hirsel_config_schema::host_v1::CertSettings;

pub(crate) fn edge_kek_rights(
    generations: &[u32],
    state: &std::path::Path,
) -> std::io::Result<Vec<hirsel_core_net::secret_rights::SecretRight>> {
    use hirsel_core_net::secret_rights::{EDGE_KEK, SecretRight, label};
    let vault = crate::sealed_store::Vault::at(state);
    generations
        .iter()
        .map(|&generation| {
            Ok(SecretRight {
                label: label(EDGE_KEK, generation),
                policy: "wrap".into(),
                material: vault.resolve(&format!("edge.{generation}"))?,
            })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DnsCredentialFailure {
    MissingEnv(String),
    UnreadableFile { path: String, detail: String },
    InvalidSealedName(String),
    MissingSealedState(String),
    UnreadableSealed { name: String, detail: String },
    Empty,
    Malformed(String),
}

impl std::fmt::Display for DnsCredentialFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use DnsCredentialFailure::*;
        match self {
            MissingEnv(name) => write!(f, "DNS credential env:{name} is not set"),
            UnreadableFile { path, detail } => {
                write!(f, "DNS credential file:{path} could not be read: {detail}")
            }
            InvalidSealedName(name) => {
                write!(
                    f,
                    "DNS credential sealed:{name:?} is not a valid sealed secret name"
                )
            }
            MissingSealedState(name) => {
                write!(
                    f,
                    "sealed DNS credential {name:?} requires --state DIR or a local --context"
                )
            }
            UnreadableSealed { name, detail } => {
                write!(
                    f,
                    "DNS credential sealed:{name} could not be resolved: {detail}"
                )
            }
            Empty => f.write_str("DNS credential is empty"),
            Malformed(reason) => write!(f, "DNS credential is malformed: {reason}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DnsCredentialError {
    pub scope: &'static str,
    pub entry: String,
    pub provider: &'static str,
    pub failure: DnsCredentialFailure,
}

impl std::fmt::Display for DnsCredentialError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} entry {:?} ({}): {}",
            self.scope, self.entry, self.provider, self.failure
        )
    }
}

impl std::error::Error for DnsCredentialError {}

pub(crate) fn edge_start(
    edge: &Edge,
    certs: Option<&CertSettings>,
    state: &std::path::Path,
) -> std::io::Result<(
    Vec<hirsel_core_net::secret_rights::SecretRight>,
    Vec<String>,
)> {
    let mut rights = edge_kek_rights(&edge.kek, state)?;
    let mut grants = Vec::new();
    let dns = certs.and_then(|c| c.dns.as_deref()).unwrap_or_default();
    for (number, entry) in dns.iter().enumerate() {
        let number = u32::try_from(number).map_err(std::io::Error::other)?;
        let right = dns_right(
            state,
            "host.certs.dns",
            &entry.name,
            &entry.provider,
            number,
            None,
        )?;
        grants.push(dns_grant_fields(right.label, &entry.name, &entry.provider));
        rights.push(right);
    }
    let encoded = hirsel_core_ids::hex::encode(&dns_wire_call(0, &grants)?);
    let mut words = vec![format!("--certs-dns-grants={encoded}")];
    if let Some(certs) = certs {
        if let Some(directory) = &certs.directory {
            words.push(format!("--certs-directory={directory}"));
        }
        if let Some(contact) = &certs.contact {
            words.push(format!("--certs-contact={contact}"));
        }
        if certs.terms_agreed == Some(true) {
            words.push("--certs-terms-agreed".into());
        }
    }
    Ok((rights, words))
}

fn resolve_dns_credential_inner(
    state: Option<&std::path::Path>,
    provider: &hirsel_config_schema::host_v1::DnsProviderSpec,
    relative_to: Option<&std::path::Path>,
) -> Result<hirsel_core_net::host_envelope::PrivateBytes, (std::io::ErrorKind, DnsCredentialFailure)>
{
    use DnsCredentialFailure as F;
    use hirsel_config_schema::host_v1::{Binding, DnsProviderSpec};
    use std::io::ErrorKind;
    let source = match provider {
        DnsProviderSpec::Cloudflare { token, .. } => token,
        DnsProviderSpec::Route53 { secret_key, .. } => secret_key,
    };
    let mut material: hirsel_core_net::host_envelope::PrivateBytes = match source {
        Binding::Environment(name) if name.is_empty() => {
            return Err((
                ErrorKind::InvalidInput,
                F::Malformed("empty environment variable name".into()),
            ));
        }
        Binding::Environment(name) => std::env::var_os(name)
            .map(|v| v.into_encoded_bytes().into())
            .ok_or_else(|| (ErrorKind::NotFound, F::MissingEnv(name.clone())))?,
        Binding::File(path) if path.is_empty() => {
            return Err((
                ErrorKind::InvalidInput,
                F::Malformed("empty file path".into()),
            ));
        }
        Binding::File(path) => {
            let p = std::path::Path::new(path);
            let resolved = relative_to.map_or_else(|| p.to_owned(), |base| base.join(p));
            std::fs::read(&resolved).map(Into::into).map_err(|error| {
                let path = resolved.display().to_string();
                (
                    error.kind(),
                    F::UnreadableFile {
                        path,
                        detail: error.to_string(),
                    },
                )
            })?
        }
        Binding::Sealed(name)
            if hirsel_core_net::SecretSource::valid_sealed_name(name)
                && !crate::sealed_store::is_host_reserved(name) =>
        {
            let state =
                state.ok_or_else(|| (ErrorKind::NotFound, F::MissingSealedState(name.clone())))?;
            crate::sealed_store::Vault::at(state)
                .resolve(name)
                .map_err(|e| {
                    (
                        e.kind(),
                        F::UnreadableSealed {
                            name: name.clone(),
                            detail: e.to_string(),
                        },
                    )
                })?
        }
        Binding::Sealed(name) => {
            return Err((ErrorKind::InvalidInput, F::InvalidSealedName(name.clone())));
        }
    };
    while matches!(material.last(), Some(b'\r' | b'\n')) {
        material.pop();
    }
    if material.is_empty() {
        return Err((ErrorKind::InvalidData, F::Empty));
    }
    let fault = if material.iter().any(|&b| b == b'\r' || b == b'\n') {
        Some("contains embedded newline")
    } else if material.iter().any(|&b| b < 0x20 || b == 0x7f) {
        Some("contains control byte")
    } else if material.iter().any(|&b| b.is_ascii_whitespace()) {
        Some("contains whitespace")
    } else if !material.is_ascii() {
        Some("contains non-ASCII bytes")
    } else if matches!(provider, DnsProviderSpec::Route53 { .. })
        && material.iter().any(|&b| b == b'"' || b == b'\\')
    {
        Some("contains a quote or backslash")
    } else {
        None
    };
    if let Some(reason) = fault {
        return Err((ErrorKind::InvalidData, F::Malformed(reason.into())));
    }
    Ok(material)
}

pub fn resolve_dns_credential(
    state: Option<&std::path::Path>,
    provider: &hirsel_config_schema::host_v1::DnsProviderSpec,
    relative_to: Option<&std::path::Path>,
) -> std::io::Result<hirsel_core_net::host_envelope::PrivateBytes> {
    resolve_dns_credential_inner(state, provider, relative_to)
        .map_err(|(kind, failure)| std::io::Error::new(kind, failure.to_string()))
}

fn dns_right(
    state: &std::path::Path,
    scope: &'static str,
    entry_name: &str,
    provider: &hirsel_config_schema::host_v1::DnsProviderSpec,
    number: u32,
    relative_to: Option<&std::path::Path>,
) -> std::io::Result<hirsel_core_net::secret_rights::SecretRight> {
    use DnsCredentialFailure::Malformed;
    use hirsel_config_schema::host_v1::DnsProviderSpec;
    use hirsel_core_net::secret_rights::{
        EDGE_DNS, EDGE_DNS_CRED, SecretRight, credential_document, label,
    };
    use std::io::ErrorKind;
    let provider_name = match provider {
        DnsProviderSpec::Cloudflare { .. } => "cloudflare",
        DnsProviderSpec::Route53 { .. } => "route53",
    };
    let refused = |kind, failure| {
        std::io::Error::new(
            kind,
            DnsCredentialError {
                scope,
                entry: entry_name.to_owned(),
                provider: provider_name,
                failure,
            },
        )
    };
    if let DnsProviderSpec::Route53 { access_key_id, .. } = provider
        && let Err(fault) = dns_wire_call(4, access_key_id)
    {
        return Err(refused(
            ErrorKind::InvalidData,
            Malformed(fault.to_string()),
        ));
    }
    let material = resolve_dns_credential_inner(Some(state), provider, relative_to)
        .map_err(|(kind, failure)| refused(kind, failure))?;
    Ok(match provider {
        DnsProviderSpec::Cloudflare { .. } => SecretRight {
            label: label(EDGE_DNS, number),
            policy: "tls_send(api.cloudflare.com)".into(),
            material,
        },
        DnsProviderSpec::Route53 { access_key_id, .. } => SecretRight {
            label: label(EDGE_DNS_CRED, number),
            policy: "kdf".into(),
            material: credential_document(access_key_id.as_bytes(), &material, b"", b"never")
                .ok_or_else(|| {
                    refused(
                        ErrorKind::InvalidData,
                        Malformed("secret key contains a control byte".into()),
                    )
                })?,
        },
    })
}

fn dns_grant_fields(
    label: u64,
    name: &str,
    provider: &hirsel_config_schema::host_v1::DnsProviderSpec,
) -> (u64, String, Result<String, String>) {
    use hirsel_config_schema::host_v1::DnsProviderSpec::*;
    match provider {
        Cloudflare { zone_id, .. } => (label, name.into(), Ok(zone_id.clone())),
        Route53 { hosted_zone, .. } => (label, name.into(), Err(hosted_zone.clone())),
    }
}

fn dns_provider_wire(
    provider: &hirsel_config_schema::host_v1::DnsProviderSpec,
) -> (Result<String, (String, String)>, u8, String, bool) {
    use hirsel_config_schema::host_v1::{Binding::*, DnsProviderSpec::*};
    let (spec, source) = match provider {
        Cloudflare { zone_id, token } => (Ok(zone_id.clone()), token),
        Route53 {
            hosted_zone,
            access_key_id,
            secret_key,
        } => (
            Err((hosted_zone.clone(), access_key_id.clone())),
            secret_key,
        ),
    };
    let (bind, name, sealed_ok) = match source {
        Environment(n) => (0, n, true),
        File(p) => (1, p, true),
        Sealed(n) => (
            2,
            n,
            hirsel_core_net::SecretSource::valid_sealed_name(n)
                && !crate::sealed_store::is_host_reserved(n),
        ),
    };
    (spec, bind, name.clone(), sealed_ok)
}

fn dns_wire_call(kind: u8, payload: &impl hirsel_client::codec::Wire) -> std::io::Result<Vec<u8>> {
    type Encoder = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
    static ENCODE: std::sync::LazyLock<Box<Encoder>> = std::sync::LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.dns-grant.v1",
                include_bytes!(concat!("../dns-grant.", "ir")),
                include_bytes!(concat!("../dns-grant.", "digest")),
            )
            .expect("sealed dns grant encoder"),
        )
    });
    let mut writer = hirsel_client::codec::Writer::into(vec![kind], false);
    payload.write(&mut writer).map_err(std::io::Error::other)?;
    match ENCODE(writer.finish())
        .map_err(std::io::Error::other)?
        .split_first()
    {
        Some((0, payload)) => Ok(payload.to_vec()),
        Some((1, msg)) => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            String::from_utf8_lossy(msg).into_owned(),
        )),
        _ => Err(std::io::Error::other("invalid dns wire result")),
    }
}

pub(crate) fn fleet_dns(
    state: &std::path::Path,
    command: &mut std::process::Command,
) -> Result<Option<hirsel_core_net::secret_rights::SecretRight>, Box<dyn std::error::Error>> {
    use hirsel_config_schema::{Config, host_v1::FleetDnsSteering};
    use hirsel_core_net::secret_rights;
    use std::fs::File;

    command.env_remove(secret_rights::SECRET_RIGHTS_ENV);
    let directory = state.join("identity");
    let path = directory.join("dns.hcfg");
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            command.arg("");
            return Ok(None);
        }
        Err(e) => return Err(format!("{}: {e}", path.display()).into()),
    };
    let bytes = hirsel_config_schema::read_bounded(file)?;
    let config = FleetDnsSteering::read(&bytes, Default::default())
        .map_err(|report| report.render(Some(&path), &bytes))?;
    dns_wire_call(2, &dns_provider_wire(&config.provider))
        .map_err(|why| format!("{}: {why}", path.display()))?;
    let right = dns_right(
        state,
        "identity/dns.hcfg",
        &config.record_name,
        &config.provider,
        0,
        Some(&directory),
    )
    .map_err(|e| format!("{} DNS credential: {e}", path.display()))?;
    let edges: Vec<_> = config
        .edges
        .into_iter()
        .map(|e| (e.node, e.addresses))
        .collect();
    let grant = dns_grant_fields(right.label, &config.record_name, &config.provider);
    let wire = dns_wire_call(1, &(config.address_zone, grant, edges))?;
    command.arg(hirsel_core_ids::hex::encode(&wire));
    Ok(Some(right))
}

fn check_edge(edge: &Edge) -> Result<(), String> {
    let mut generations = std::collections::BTreeSet::new();
    if !edge.kek.iter().all(|kek| generations.insert(*kek)) {
        return Err("host.edge.kek: a generation is listed twice".into());
    }
    Ok(())
}

pub fn check_certs(certs: &CertSettings) -> Result<(), String> {
    let dns = certs.dns.as_deref().unwrap_or_default();
    if certs.directory.is_none() && certs.contact.is_none() && dns.is_empty() {
        return Ok(());
    }
    let entries: Vec<_> = dns
        .iter()
        .map(|e| (e.name.clone(), dns_provider_wire(&e.provider)))
        .collect();
    let req = (certs.directory.clone(), certs.contact.clone(), entries);
    dns_wire_call(3, &req)
        .map(|_| ())
        .map_err(|e| e.to_string())
}
impl HostPolicy {
    pub fn resolve(
        cli: &mut Assignments,
        file: Option<&hirsel_config_schema::host_v1::Host>,
    ) -> Result<Self, String> {
        Self::bind(cli, file, file.and_then(|host| host.places.as_ref()))
    }

    pub fn development(
        cli: &mut Assignments,
        file: Option<&hirsel_config_schema::host_v1::DevHost>,
    ) -> Result<Self, String> {
        Self::bind(cli, None, file.and_then(|host| host.places.as_ref()))
    }

    fn bind(
        cli: &mut Assignments,
        file: Option<&hirsel_config_schema::host_v1::Host>,
        places: Option<&hirsel_config_schema::host_v1::PlacesSettings>,
    ) -> Result<Self, String> {
        let handover = HandoverLimits::resolve(cli, file.and_then(|h| h.handover.as_ref()))?;
        let mut number = |field: Number, from_file: Option<u64>| -> Result<u64, String> {
            let value = merge(field.key, cli.number(field)?, from_file)?
                .or(field.default)
                .unwrap();
            field.check(value)
        };
        let operator = file.and_then(|f| f.operator.as_ref());
        let evolve = file.and_then(|f| f.evolve.as_ref());
        let restart = file.and_then(|f| f.restart.as_ref());
        let gc = file.and_then(|f| f.gc.as_ref());
        let fleet = file.and_then(|f| f.fleet.as_ref());
        let edge = file.and_then(|f| f.edge.as_ref());
        if let Some(edge) = edge {
            check_edge(edge)?;
        }
        if let Some(certs) = file.and_then(|f| f.certs.as_ref()) {
            check_certs(certs)?;
        }
        let publish = places.and_then(|p| p.publish.as_ref());
        let workspace = places.and_then(|p| p.workspace.as_ref());
        let policy = Self {
            handover,
            admission_ms: number(ADMISSION_MS, operator.and_then(|s| s.admission_ms))?,
            cutover_pause_ms: number(CUTOVER_PAUSE_MS, operator.and_then(|s| s.cutover_pause_ms))?,
            evolve_pause_rows: number(EVOLVE_PAUSE_ROWS, evolve.and_then(|s| s.pause_rows))?,
            evolve_rounds: number(EVOLVE_ROUNDS, evolve.and_then(|s| s.rounds))?,
            source_bytes: number(SOURCE_BYTES, operator.and_then(|s| s.source_bytes))?,
            manifest_bytes: number(MANIFEST_BYTES, operator.and_then(|s| s.manifest_bytes))?,
            diagnostics_bytes: number(
                DIAGNOSTICS_BYTES,
                operator.and_then(|s| s.diagnostics_bytes),
            )?,
            reply_bytes: number(REPLY_BYTES, operator.and_then(|s| s.reply_bytes))?,
            workload_page: number(WORKLOAD_PAGE, operator.and_then(|s| s.workload_page))?,
            event_retention: number(EVENT_RETENTION, operator.and_then(|s| s.event_retention))?,
            event_page: number(EVENT_PAGE, operator.and_then(|s| s.event_page))?,
            backoff_first: number(BACKOFF_FIRST, restart.and_then(|s| s.backoff_first))?,
            max: number(MAX, restart.and_then(|s| s.max))?,
            healthy_reset: number(HEALTHY_RESET, restart.and_then(|s| s.healthy_reset))?,
            interval: number(INTERVAL, gc.and_then(|s| s.interval))?,
            publication_grace: number(PUBLICATION_GRACE, gc.and_then(|s| s.publication_grace))?,
            place_key_bytes: number(PLACE_KEY_BYTES, places.and_then(|s| s.key_bytes))?,
            place_seed_bytes: number(PLACE_SEED_BYTES, places.and_then(|s| s.seed_bytes))?,
            edge_keks: edge.map_or(0, |edge| edge.kek.len() as u64),
            place_publish_cpu_seconds: number(
                PLACE_PUBLISH_CPU,
                publish.and_then(|s| s.cpu_seconds),
            )?,
            place_publish_memory_bytes: number(
                PLACE_PUBLISH_MEMORY,
                publish.and_then(|s| s.memory_bytes),
            )?,
            place_publish_wall_ms: number(PLACE_PUBLISH_WALL, publish.and_then(|s| s.wall_ms))?,
            place_publish_slots: number(PLACE_PUBLISH_SLOTS, publish.and_then(|s| s.slots))?,
            place_image_bytes: number(PLACE_IMAGE_BYTES, places.and_then(|s| s.image_bytes))?,
            place_pack_processes: number(
                PLACE_PACK_PROCESSES,
                places.and_then(|s| s.pack_processes),
            )?,
            place_workspace: crate::launcher::pack_host::WorkspaceSettings {
                bytes: number(PLACE_WORKSPACE_BYTES, workspace.and_then(|s| s.bytes))?,
                reserve: number(PLACE_WORKSPACE_RESERVE, workspace.and_then(|s| s.reserve))?,
                hold_ms: number(PLACE_WORKSPACE_HOLD, workspace.and_then(|s| s.hold_ms))?,
            },
            fleet_background: number(FLEET_BACKGROUND, fleet.and_then(|s| s.background))?,
            dedicated_total: file
                .and_then(|h| h.cores.as_ref())
                .map_or(0, |c| c.dedicated),
            retired_code_bytes: number(MODULE_RETIRED, None)?,
        };
        hirsel_config_schema::launch::check_bounds(&[
            (BACKOFF_FIRST, policy.backoff_first),
            (MAX, policy.max),
            (SOURCE_BYTES, policy.source_bytes),
            (MANIFEST_BYTES, policy.manifest_bytes),
        ])?;
        if policy.place_workspace.reserve >= policy.place_workspace.bytes {
            return Err(format!(
                "{} must be less than {}",
                PLACE_WORKSPACE_RESERVE.key, PLACE_WORKSPACE_BYTES.key
            ));
        }
        Ok(policy)
    }

    pub fn bootstrap_arguments(self) -> [u64; 20] {
        [
            self.admission_ms,
            self.cutover_pause_ms,
            self.source_bytes,
            self.manifest_bytes,
            self.diagnostics_bytes,
            self.reply_bytes,
            self.backoff_first,
            self.max,
            self.healthy_reset,
            self.interval,
            self.publication_grace,
            self.workload_page,
            self.event_retention,
            self.event_page,
            self.place_key_bytes,
            self.place_seed_bytes,
            self.edge_keks,
            self.place_publish_cpu_seconds,
            self.place_publish_memory_bytes,
            self.place_publish_wall_ms,
        ]
    }
}
#[cfg(any(test, feature = "host-test-fixtures"))]
impl Default for HostPolicy {
    fn default() -> Self {
        Self::resolve(&mut Assignments::default(), None).unwrap()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DevTiming {
    pub rescan: Duration,
    pub poll: Duration,
    pub stop_grace: Duration,
    pub ready: Duration,
    pub desk_timeline_bytes: u64,
}

impl DevTiming {
    pub fn resolve(
        assignments: &mut Assignments,
        file: Option<&hirsel_config_schema::host_v1::DevSettings>,
    ) -> Result<Self, String> {
        let timeline = merge(
            DEV_DESK_TIMELINE_BYTES.key,
            assignments.number(DEV_DESK_TIMELINE_BYTES)?,
            file.and_then(|dev| dev.desk.as_ref())
                .and_then(|desk| desk.timeline_bytes),
        )?;
        let desk_timeline_bytes =
            DEV_DESK_TIMELINE_BYTES.check(timeline.or(DEV_DESK_TIMELINE_BYTES.default).unwrap())?;
        let mut time = |field: Number, value| {
            let explicit = merge(field.key, assignments.number(field)?, value)?;
            duration(field, explicit.or(field.default).unwrap())
        };
        Ok(Self {
            rescan: time(DEV_RESCAN, file.and_then(|dev| dev.rescan))?,
            poll: time(DEV_POLL, file.and_then(|dev| dev.poll))?,
            stop_grace: time(DEV_STOP_GRACE, file.and_then(|dev| dev.stop_grace))?,
            ready: time(DEV_READY, file.and_then(|dev| dev.ready))?,
            desk_timeline_bytes,
        })
    }
}

#[cfg(test)]
#[path = "launch_settings_laws.rs"]
mod tests;
