use crate::operator_cli::config::SealedBinding;
use crate::sealed_store::{self, SecretMeta};
use hirsel_config_schema::host_v1::{Binding, DnsProviderSpec, FleetDnsSteering, Host};
use hirsel_core_net::SecretSource;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

type Error = Box<dyn std::error::Error>;

const DEFAULT_HOST_SETTINGS: &str = "/etc/hirsel/host.hcfg";

#[derive(Clone, Debug, PartialEq, Eq)]
struct BindingRow {
    name: String,
    status: &'static str,
    generation: Option<u64>,
    members: Vec<String>,
    policies: Vec<String>,
}

fn collect_dns_sealed(
    provider: &DnsProviderSpec,
    source: &str,
    out: &mut BTreeMap<String, BTreeSet<String>>,
) {
    let binding = match provider {
        DnsProviderSpec::Cloudflare { token, .. } => token,
        DnsProviderSpec::Route53 { secret_key, .. } => secret_key,
    };
    if let Binding::Sealed(name) = binding {
        out.entry(name.clone())
            .or_default()
            .insert(source.to_owned());
    }
}

fn collect_host_config_sealed(host: &Host, out: &mut BTreeMap<String, BTreeSet<String>>) {
    if let Some(certs) = &host.certs {
        for entry in certs.dns.as_deref().unwrap_or_default() {
            collect_dns_sealed(&entry.provider, "host.certs.dns", out);
        }
    }
    if let Some(cred) = host
        .telemetry
        .as_ref()
        .and_then(|telemetry| telemetry.credential.as_deref())
        && let Some(SecretSource::Sealed(name)) = SecretSource::parse(cred)
    {
        out.entry(name)
            .or_default()
            .insert("host.telemetry".to_owned());
    }
    if let Some(bucket) = &host.bucket
        && let Some(SecretSource::Sealed(name)) = SecretSource::parse(&bucket.cred)
    {
        out.entry(name)
            .or_default()
            .insert("host.bucket".to_owned());
    }
    if let Some(edge) = &host.edge {
        for generation in &edge.kek {
            out.entry(format!("edge.{generation}"))
                .or_default()
                .insert("host.edge".to_owned());
        }
    }
}

fn host_settings_path(state: &Path, explicit: Option<&Path>) -> io::Result<Option<PathBuf>> {
    if let Some(path) = explicit {
        return Ok(Some(path.to_path_buf()));
    }
    let in_state = state.join("host.hcfg");
    if in_state.try_exists()? {
        return Ok(Some(in_state));
    }
    let installed_state = Path::new(crate::launcher::up::STATE);
    let is_installed_state = state == installed_state
        || state
            .canonicalize()
            .ok()
            .is_some_and(|path| path == installed_state);
    let default = Path::new(DEFAULT_HOST_SETTINGS);
    if is_installed_state && default.try_exists()? {
        return Ok(Some(default.to_path_buf()));
    }
    Ok(None)
}

fn host_sealed_bindings(
    state: &Path,
    explicit_settings: Option<&Path>,
) -> Result<BTreeMap<String, Vec<String>>, Error> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    if let Some(path) = host_settings_path(state, explicit_settings)? {
        let host = hirsel_config_schema::read_file::<Host>(&path)?;
        collect_host_config_sealed(&host, &mut out);
    }
    let steering_path = state.join("identity").join("dns.hcfg");
    if steering_path.try_exists()? {
        let steering = hirsel_config_schema::read_file::<FleetDnsSteering>(&steering_path)?;
        collect_dns_sealed(&steering.provider, "host.identity.dns", &mut out);
    }
    Ok(out
        .into_iter()
        .map(|(name, sources)| (name, sources.into_iter().collect()))
        .collect())
}

fn reconcile(
    required: Vec<SealedBinding>,
    installed: &BTreeMap<String, SecretMeta>,
    host_bound: &BTreeMap<String, Vec<String>>,
) -> Vec<BindingRow> {
    let mut required_names = BTreeSet::new();
    let mut rows = Vec::with_capacity(required.len() + installed.len());
    for binding in required {
        required_names.insert(binding.name.clone());
        let (status, generation) = match installed.get(&binding.name) {
            Some(meta) => ("present", Some(meta.generation)),
            None => ("missing", None),
        };
        rows.push(BindingRow {
            name: binding.name,
            status,
            generation,
            members: binding.members,
            policies: binding.policies,
        });
    }
    for (name, meta) in installed {
        if required_names.contains(name.as_str()) || sealed_store::is_host_reserved(name) {
            continue;
        }
        if let Some(sources) = host_bound.get(name.as_str()) {
            rows.push(BindingRow {
                name: name.clone(),
                status: "host",
                generation: Some(meta.generation),
                members: sources.clone(),
                policies: Vec::new(),
            });
            continue;
        }
        rows.push(BindingRow {
            name: name.clone(),
            status: "stale",
            generation: Some(meta.generation),
            members: Vec::new(),
            policies: Vec::new(),
        });
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_sealed_bindings_collects_all_host_config_and_steering_sealed_refs() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir_all(state.join("identity")).unwrap();
        std::fs::write(
            state.join("host.hcfg"),
            r#"host_v1.Host(
                edge: Some(EdgeSettings(kek: [1, 3])),
                certs: Some(CertSettings(
                    dns: Some([
                        DnsEntry(
                            name: "cf",
                            provider: Cloudflare(
                                zone_id: "zone-cf",
                                token: Sealed("cloudflare_dns_token"),
                            ),
                        ),
                        DnsEntry(
                            name: "r53",
                            provider: Route53(
                                hosted_zone: "Z123",
                                access_key_id: "AKIA",
                                secret_key: Sealed("route53_dns_secret"),
                            ),
                        ),
                        DnsEntry(
                            name: "env-dns",
                            provider: Cloudflare(
                                zone_id: "zone-env",
                                token: Environment("CF_TOKEN"),
                            ),
                        ),
                    ]),
                )),
                telemetry: Some(TelemetrySettings(
                    endpoint: Some("https://otel.example"),
                    credential: Some("sealed:otel_token"),
                )),
                bucket: Some(BucketCredentials(cred: "sealed:host_bucket_cred")),
            )"#,
        )
        .unwrap();
        std::fs::write(
            state.join("identity/dns.hcfg"),
            r#"host_v1.FleetDnsSteering(
                record_name: "edge.example",
                address_zone: "example",
                provider: Cloudflare(
                    zone_id: "zone-steer",
                    token: Sealed("steering_dns_token"),
                ),
                edges: [],
            )"#,
        )
        .unwrap();

        let host_bound = host_sealed_bindings(&state, None).unwrap();
        assert_eq!(
            host_bound.get("cloudflare_dns_token"),
            Some(&vec!["host.certs.dns".to_owned()])
        );
        assert_eq!(
            host_bound.get("route53_dns_secret"),
            Some(&vec!["host.certs.dns".to_owned()])
        );
        assert_eq!(
            host_bound.get("otel_token"),
            Some(&vec!["host.telemetry".to_owned()])
        );
        assert_eq!(
            host_bound.get("host_bucket_cred"),
            Some(&vec!["host.bucket".to_owned()])
        );
        assert_eq!(
            host_bound.get("steering_dns_token"),
            Some(&vec!["host.identity.dns".to_owned()])
        );
        assert_eq!(
            host_bound.get("edge.1"),
            Some(&vec!["host.edge".to_owned()])
        );
        assert_eq!(
            host_bound.get("edge.3"),
            Some(&vec!["host.edge".to_owned()])
        );
        assert!(!host_bound.contains_key("CF_TOKEN"));

        let required = vec![SealedBinding {
            name: "app_key".into(),
            members: vec!["web".into()],
            policies: vec!["mac".into()],
        }];
        let installed = BTreeMap::from([
            ("app_key".into(), SecretMeta { generation: 2 }),
            ("cloudflare_dns_token".into(), SecretMeta { generation: 1 }),
            ("fleet_bucket".into(), SecretMeta { generation: 1 }),
            (
                "store_backup_checkpoint".into(),
                SecretMeta { generation: 1 },
            ),
            ("store_backup_opener_1".into(), SecretMeta { generation: 1 }),
            ("stale_leftover".into(), SecretMeta { generation: 1 }),
        ]);
        let rows = reconcile(required, &installed, &host_bound);
        assert_eq!(
            rows,
            vec![
                BindingRow {
                    name: "app_key".into(),
                    status: "present",
                    generation: Some(2),
                    members: vec!["web".into()],
                    policies: vec!["mac".into()],
                },
                BindingRow {
                    name: "cloudflare_dns_token".into(),
                    status: "host",
                    generation: Some(1),
                    members: vec!["host.certs.dns".into()],
                    policies: Vec::new(),
                },
                BindingRow {
                    name: "stale_leftover".into(),
                    status: "stale",
                    generation: Some(1),
                    members: Vec::new(),
                    policies: Vec::new(),
                },
            ]
        );
    }
}
