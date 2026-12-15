use super::{Builder, Config, Remote, depot};
use hirsel_config_schema::launch::Assignments;
use hirsel_core_ids::CompilerIdentity;
use hirsel_pkg::package_store::Transport;
use hirsel_store::VERSION;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// What `hirsel cache info --json` reports: the depot's form and, for a
/// `file://` depot, its directory; what its catalogs are scoped by; the keys
/// this user lists and signs with; and the transfer limits.
#[derive(serde::Serialize)]
pub struct Capabilities {
    pub format: &'static str,
    pub store_version: u32,
    pub compiler: String,
    pub host: &'static str,
    location: Option<PathBuf>,
    depot: Option<String>,
    pub trusted_builders: BTreeSet<String>,
    pub trusted_checkers: BTreeSet<String>,
    /// Each tester's id and the tier it is listed at, `<id>:<tier>`.
    pub trusted_testers: BTreeSet<String>,
    pub signer: Option<String>,
    /// The namespace prefix the session writes: `m/` or `e/<namespace>/`.
    pub namespace: Option<String>,
    limits: Option<serde_json::Value>,
    packages: &'static str,
}

/// The capabilities under the current user's remote configuration `config`.
pub fn info(compiler: CompilerIdentity, config: Option<Config>) -> Result<Capabilities, String> {
    let depot = config.as_ref().map(|c| c.url.clone());
    if let Some(url) = depot.as_deref()
        && depot::directory(url).is_none()
    {
        depot::http_uri(url)?;
    }
    let location = (config.as_ref())
        .and_then(|c| depot::directory(c.url.trim_end_matches('/')))
        .map(Path::to_owned);
    let session = match config {
        Some(config) => {
            let online = Transport::online();
            Remote::new(
                config,
                &online,
                Assignments::default(),
                compiler,
                Path::new(""),
            )?
        }
        None => None,
    };
    let ids = |list: &[Builder]| list.iter().map(|b| b.id.to_string()).collect();
    Ok(Capabilities {
        format: "hpack",
        store_version: VERSION,
        compiler: compiler.0.to_string(),
        host: crate::host::HOST_TARGET.triple(),
        location,
        depot,
        trusted_builders: session
            .as_ref()
            .map_or_else(BTreeSet::new, |r| ids(&r.trusted)),
        trusted_checkers: session
            .as_ref()
            .map_or_else(BTreeSet::new, |r| ids(&r.checkers)),
        trusted_testers: session.as_ref().map_or_else(BTreeSet::new, |r| {
            (r.tiers.iter())
                .map(|(id, tier)| format!("{id}:{}", tier.name()))
                .collect()
        }),
        signer: (session.as_ref())
            .and_then(|r| r.signer.as_ref())
            .map(|s| s.builder.id.to_string()),
        namespace: session.as_ref().map(|r| r.root().prefix.clone()),
        limits: session.as_ref().map(|r| {
            serde_json::json!({
                "record_bytes": r.policy.record_bytes,
                "blob_bytes": r.policy.blob_bytes,
                "work_bytes": r.policy.work_bytes,
            })
        }),
        packages: "vendor",
    })
}
