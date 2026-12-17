use super::{Error, finite::Failure};
use crate::operator::{
    CeilingBinding, ClassCeiling, ClassLine, ClassRoom, Code, Disposal, Forward, Front,
    FrontChallenge, FrontName, Record, Registration, StackDependency,
};
use hirsel_config_schema::{
    Config,
    pkg_v1::{self as h, Grant as G, NetRule as N},
};
use hirsel_core_driver::app::{ClassOrigin, ClassPolicy, Retire, Room};
use hirsel_core_ids::hex;
use hirsel_pkg::package_store::PackageStore;
use std::path::{Path, PathBuf};

fn cores(grants: &[G]) -> Option<crate::operator::CoreAllowances> {
    grants.iter().find_map(|g| match g {
        G::Cores(dedicated) => Some(crate::operator::CoreAllowances {
            dedicated: *dedicated,
        }),
        _ => None,
    })
}

fn grant(g: G) -> String {
    match g {
        G::Hub { parameter, entry } => format!("Hub:{parameter}={entry}"),
        G::ChildCall {
            parameter,
            class,
            entry,
        } => format!("ChildCall:{parameter}={class}/{entry}"),
        G::Places { parameter, class } => format!("Places:{parameter}={class}"),
        G::Dir(p) => format!("Dir={p}"),
        G::ReadOnlyDir(p) => format!("ReadOnlyDir={p}"),
        G::InstalledDir(p) => format!("InstalledDir={p}"),
        G::Loader(pool) => format!("Loader={pool}"),
        G::Compiler => "Compiler".into(),
        G::Handover => "Handover".into(),
        G::ScopedDir { kind, app } => format!(
            "Dir=xdg-{}:{app}",
            match kind {
                h::DirectoryKind::ConfigDir => "config",
                h::DirectoryKind::DataDir => "data",
                h::DirectoryKind::StateDir => "state",
                h::DirectoryKind::CacheDir => "cache",
            }
        ),
        G::Clock => "Clock".into(),
        G::Cores(n) => format!("Cores={n}"),
        G::Telemetry => "Telemetry".into(),
        G::Random => "Random".into(),
        G::Tasks => "Tasks".into(),
        G::Stdin => "Stdin".into(),
        G::Stdout => "Stdout".into(),
        G::Stderr => "Stderr".into(),
        G::Process => "Process".into(),
        G::Foreign(n) => format!("Foreign={n}"),
        G::Exec { policy, profiles } => format!("Exec={policy} {}", profiles.join(",")),
        G::InstalledExec { policy, profiles } => {
            format!("InstalledExec={policy} {}", profiles.join(","))
        }
        G::Env(names) => format!("Env={}", names.join(",")),
        G::Secret {
            parameter,
            source,
            policy,
        } => {
            let source = match source {
                h::Binding::Environment(p) => format!("env:{p}"),
                h::Binding::File(p) => format!("file:{p}"),
                h::Binding::Sealed(p) => format!("sealed:{p}"),
            };
            format!("Secret:{parameter}={source} {policy}")
        }
        G::Cred {
            parameter,
            source,
            policy,
        } => format!("Cred:{parameter}={source} {policy}"),
        G::Net(rule) => format!(
            "Net={}",
            match rule {
                N::Loopback => hirsel_pkg::package_dir::grants::LOOPBACK_RULES.join(";"),
                N::Listen {
                    cidr,
                    first_port,
                    last_port,
                } => format!("Listen {cidr} {first_port}-{last_port}"),
                N::Connect {
                    cidr,
                    first_port,
                    last_port,
                    public_only,
                } => format!(
                    "Connect {cidr} {first_port}-{last_port}{}",
                    if public_only.unwrap_or(false) {
                        " public"
                    } else {
                        ""
                    }
                ),
                N::UdpBind {
                    cidr,
                    first_port,
                    last_port,
                } => format!("UdpBind {cidr} {first_port}-{last_port}"),
                N::UdpSend {
                    cidr,
                    first_port,
                    last_port,
                } => format!("UdpSend {cidr} {first_port}-{last_port}"),
                N::UnixBind { label, path } => format!("UnixBind {label} {path}"),
                N::UnixSend { label, path } => format!("UnixSend {label} {path}"),
                N::UnixRoot { label, path } => format!("UnixRoot {label} {path}"),
                N::UnixListen { label, path } => format!("UnixListen {label} {path}"),
                N::UnixConnect { label, path } => format!("UnixConnect {label} {path}"),
                N::Resolve(names) => format!("Resolve {names}"),
                N::Tls(policy) => format!("Tls {policy}"),
            }
        ),
    }
}

fn lines(grants: Vec<G>) -> Vec<String> {
    let (network, mut lines): (Vec<_>, Vec<_>) = grants
        .into_iter()
        .map(grant)
        .partition(|line| line.starts_with("Net="));
    if !network.is_empty() {
        let rules = network
            .iter()
            .map(|s| &s[4..])
            .collect::<Vec<_>>()
            .join(";");
        lines.push(format!("Net={rules}"));
    }
    lines
}

fn ceiling(grants: Vec<G>) -> Result<ClassCeiling, Error> {
    use hirsel_core_driver::native::recipe_grants::net_rule;
    use hirsel_core_ids::launch::GrantKind as Kind;
    use hirsel_pkg::grant::GRANT_NAMES;

    use hirsel_core_driver::app::class_grants;
    use hirsel_pkg::package_dir::grants::decode;
    decode(grants.iter().cloned())?;
    let grants = decode(class_grants(&grants).cloned())?;
    let mut other = Vec::new();
    let mut push = |kind, parameter, values| {
        other.push(CeilingBinding {
            kind,
            parameter,
            values,
        });
    };
    for kind in Kind::MASKED {
        if grants.mask() & kind.bit() != 0 && !matches!(kind, Kind::Net | Kind::Env | Kind::Cores) {
            push(kind, None, vec![GRANT_NAMES[kind as usize].into()]);
        }
    }
    for (kind, values) in [
        (Kind::Dir, grants.directories),
        (Kind::Loader, grants.loader_pools),
        (Kind::Foreign, grants.foreign.into_iter().collect()),
    ] {
        for value in values {
            push(kind, None, vec![value]);
        }
    }
    for (label, path) in grants.unix_roots {
        push(Kind::Net, None, vec![format!("UnixRoot {label} {path}")]);
    }
    for rule in grants.net_rules {
        push(Kind::Net, None, vec![net_rule(&rule)]);
    }
    if let Some(env) = grants.env {
        push(Kind::Env, None, vec![env.text()]);
    }
    for exec in grants.exec {
        let request = exec.request;
        push(
            Kind::Exec,
            None,
            [request.file].into_iter().chain(request.names).collect(),
        );
    }
    for (parameter, (class, entry)) in grants.child_calls {
        push(Kind::ChildCall, Some(parameter), vec![class, entry]);
    }
    for (parameter, entry) in grants.hub_entries {
        push(Kind::Hub, Some(parameter), vec![entry]);
    }
    for (parameter, class) in grants.delegated_places {
        push(Kind::Places, Some(parameter), vec![class]);
    }
    for secret in grants.secrets {
        push(
            Kind::Secret,
            Some(secret.parameter().into()),
            vec![secret.source().text(), secret.policy().text()],
        );
    }
    for cred in grants.creds {
        push(
            Kind::Cred,
            Some(cred.parameter().into()),
            vec![cred.source().text(), cred.policy().text()],
        );
    }
    Ok(ClassCeiling {
        other,
        front: None,
        cores: grants
            .cores
            .map(|dedicated| crate::operator::CoreAllowances { dedicated }),
    })
}

pub struct GroupPlan {
    pub registration: Registration,
    pub desired_digest: [u8; 32],
    pub approvals: Vec<String>,
    pub sealed: Vec<(String, String)>,
    pub dependencies: Vec<StackDependency>,
    pub job: bool,
    pub recipe: Option<String>,
    pub manifest_digest: [u8; 32],
    pub spread: Option<Vec<String>>,
    pub assets: Vec<h::Asset>,
    /// Where `assets` directories resolve: the workspace or the package directory.
    pub base: PathBuf,
    pub package_store: Option<PackageStore>,
    /// Pinned class templates with no bound recipe. Their lines are checked but left out of
    /// `registration`; only [`Declaration::plan_group`] returns a plan with any.
    pub unbound: Vec<String>,
}

fn pins(package: &h::Package) -> Result<Vec<[u8; 32]>, Error> {
    let explicit = package.dependencies.iter().filter_map(|(_, d)| match d {
        h::Dependency::Published { root, .. } => Some(root),
        _ => None,
    });
    let selected = package
        .selections
        .iter()
        .flatten()
        .map(|(_, selection)| &selection.root);
    explicit
        .chain(selected)
        .map(|s| {
            hirsel_pkg::package_content::Root::parse(s)
                .map(|r| r.0)
                .ok_or_else(|| "invalid pinned package root".into())
        })
        .collect::<Result<std::collections::BTreeSet<_>, _>>()
        .map(|roots| roots.into_iter().collect())
}

fn published(class: &Class) -> Result<Code, Error> {
    Ok(Code::Published(
        pins(&class.package)?,
        u32::try_from(class.publications)?,
    ))
}

/// A Hub's `Places` parameter for a class it manages is the one its Catalog installs; a
/// program grant delegating that parameter would make it another class's child-side handle.
fn refuse_managed_delegation(hub: &[G], param: &str) -> Result<(), Error> {
    if hub
        .iter()
        .any(|g| matches!(g, G::Places { parameter, .. } if parameter == param))
    {
        return Err(format!(
            "Places `{param}`: the Hub manages this class, so its program grants no `Places` for `{param}`"
        )
        .into());
    }
    Ok(())
}

/// The hosted line of `class` running `code`.
fn class_line(class: &Class, code: Code) -> Result<ClassLine, Error> {
    let grants = class
        .package
        .program
        .as_ref()
        .and_then(|p| p.grants.clone())
        .ok_or_else(|| format!("Places `{}`: template declares no ceiling", class.param))?;
    let line = ClassLine {
        param: class.param.clone(),
        code,
        ceiling: ClassCeiling {
            front: class.front.clone(),
            ..ceiling(grants)?
        },
        delegation: class.policy.delegation.as_ref().map(|grant| {
            use crate::operator::{Delegation, PlaceRight};
            use hirsel_core_driver::app::PlaceRight as Right;
            Delegation {
                rights: grant
                    .rights
                    .iter()
                    .map(|right| match right {
                        Right::Ensure => PlaceRight::Ensure,
                        Right::List => PlaceRight::List,
                        Right::Fork => PlaceRight::Fork,
                        Right::Remove => PlaceRight::Remove,
                        Right::Stage => PlaceRight::Stage,
                        Right::Publish => PlaceRight::Publish,
                        Right::Upgrade => PlaceRight::Upgrade,
                        Right::Delegate => PlaceRight::Delegate,
                    })
                    .collect(),
                depth: grant.depth,
                births: grant.births,
                retained_bytes: grant.retained_bytes,
                templates: grant.templates,
                builds: grant.builds,
            }
        }),
        children: class.policy.children,
        memory: Some(class.policy.memory),
        retire: match class.policy.retire {
            Retire::Delete => Disposal::Delete,
            Retire::Keep => Disposal::Keep,
        },
        room: (class.policy.room == Room::Process).then_some(ClassRoom::Process),
        fork: class.policy.fork.then_some(true),
        origin: class
            .policy
            .origin
            .as_ref()
            .map(|ClassOrigin::Suffix(name)| crate::operator::ClassOrigin::Suffix(name.clone())),
        asset_bytes: class.policy.asset_bytes,
        net_allowances: class.policy.net_allowances.as_ref().map(|net| {
            crate::operator::NetAllowances {
                tcp_kernel_bytes: net.tcp_kernel_bytes,
                udp_kernel_bytes: net.udp_kernel_bytes,
                busy_poll_us: net.busy_poll_us,
                hw_timestamps: net.hw_timestamps,
            }
        }),
    };
    line.check_room()?;
    Ok(line)
}

mod lower;
#[cfg(test)]
mod lower_law;
pub use lower::{DevRecipes, dev_class_lines, open_release, settle};

/// One site a hosted root serves through the host's front.
#[derive(Clone, Debug)]
enum Publication {
    Http {
        host: String,
        prefix: Option<String>,
        private: bool,
    },
    Stream(String),
    Turn(String, u32),
}

impl Publication {
    fn host(&self) -> &str {
        match self {
            Self::Http { host, .. } | Self::Stream(host) | Self::Turn(host, _) => host,
        }
    }
}

/// One Place class: its declaration and the template package that bounds it.
struct Class {
    param: String,
    template: String,
    pinned: bool,
    publications: u64,
    policy: ClassPolicy,
    front: Option<crate::operator::ClassFront>,
    package: h::Package,
}

/// One hosted root of a release before operator settings apply.
struct Root {
    name: String,
    job: bool,
    grants: Vec<G>,
    pins: Vec<[u8; 32]>,
    recipe: Option<String>,
    memory: Option<u64>,
    record: Option<Record>,
    spread: Option<Vec<String>>,
    publications: Vec<Publication>,
    classes: Vec<Class>,
    dependencies: Vec<StackDependency>,
    assets: Vec<h::Asset>,
    manifest_digest: [u8; 32],
}

#[derive(Default)]
struct MemberSettings {
    listen: Option<String>,
    stream_listen: Option<String>,
    arguments: Option<String>,
    trusted: Option<bool>,
    tenant: Option<String>,
    memory: Option<u64>,
}

/// A checked release, or one standalone package, with the operator's settings.
pub struct Declaration {
    roots: Vec<Root>,
    recipes: std::collections::BTreeMap<String, Option<String>>,
    desired: Vec<u8>,
    desired_digest: [u8; 32],
    settings: hirsel_config_schema::launch::Assignments,
    member_settings: std::collections::BTreeMap<String, MemberSettings>,
    trusted: bool,
    challenges: std::collections::BTreeMap<String, FrontChallenge>,
    /// The App key. A release of an `app.hirsel` saves one host revision under it.
    pub revision: Option<String>,
    pub previous: Option<Vec<u8>>,
    pub installation: Option<crate::operator::InstallPlan>,
    /// Where `LocalAssets` directories resolve.
    pub base: PathBuf,
    package_store: Option<PackageStore>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SealedBinding {
    pub name: String,
    pub members: Vec<String>,
    pub policies: Vec<String>,
}

pub fn group(
    compiler: hirsel_core_ids::CompilerIdentity,
    path: &Path,
    selected: Option<&str>,
    assignments: &[String],
    recipes: &std::collections::BTreeMap<String, String>,
    package_store: Option<&Path>,
) -> Result<GroupPlan, Failure> {
    let declaration = Declaration::open(compiler, path, assignments, recipes, package_store)?;
    let names = declaration.members();
    let name = match (selected, names.as_slice()) {
        (Some(name), _) => name,
        (None, [only]) => only,
        _ => {
            return Err(Failure::input(
                "group",
                "select a single root of the release",
            ));
        }
    };
    declaration
        .group(name)
        .map_err(|why| Failure::input("manifest", why))
}

impl Declaration {
    /// Apply operator settings to the lowered roots. A member-scoped setting must name a root.
    fn new(
        roots: Vec<Root>,
        recipes: std::collections::BTreeMap<String, Option<String>>,
        (desired, desired_digest): (Vec<u8>, [u8; 32]),
        revision: Option<String>,
        base: PathBuf,
        package_store: Option<PackageStore>,
        assignments: &[String],
    ) -> Result<Self, Error> {
        use hirsel_config_schema::launch::Assignments;
        let mut settings = Assignments::default();
        for assignment in assignments {
            settings.insert(assignment)?;
        }
        if let Some(target) = settings.take("deploy.target")
            && target != hirsel_core_driver::host::HOST_TARGET.triple()
        {
            return Err(format!("{target}: target is incompatible with the selected host").into());
        }
        let trusted = settings
            .take("deploy.trusted")
            .map(|v| v.parse::<bool>())
            .transpose()?
            .unwrap_or(false);
        let previous = settings
            .take("deploy.stack.previous")
            .map(|raw| {
                hex::decode(&raw)
                    .filter(|b| b.len() == 32)
                    .ok_or("invalid previous stack revision digest")
            })
            .transpose()?;
        let mut challenges = std::collections::BTreeMap::new();
        let mut member_settings: std::collections::BTreeMap<String, MemberSettings> =
            std::collections::BTreeMap::new();
        let stream_default = settings.take("deploy.stream_listen");
        for root in &roots {
            if root
                .publications
                .iter()
                .any(|p| matches!(p, Publication::Stream(_) | Publication::Turn(..)))
            {
                let address = stream_default.as_deref().unwrap_or("127.0.0.1:0");
                member_settings
                    .entry(root.name.clone())
                    .or_default()
                    .stream_listen = Some(address.into());
            }
        }
        if member_settings.is_empty() && stream_default.is_some() {
            return Err("deploy.stream_listen requires a Stream or Turn front".into());
        }
        let keys: Vec<String> = settings.keys().map(str::to_owned).collect();
        for key in keys {
            if let Some(name) = key.strip_prefix("deploy.challenge.") {
                let value = settings.take(&key).expect("present assignment");
                let challenge = match value.as_str() {
                    "dns-01" => FrontChallenge::Dns01,
                    "http-01" if !name.starts_with("*.") => FrontChallenge::Http01,
                    "tls-alpn-01" if !name.starts_with("*.") => FrontChallenge::TlsAlpn01,
                    _ => {
                        return Err(
                            format!("{name}: invalid certificate challenge for this name").into(),
                        );
                    }
                };
                let served = roots
                    .iter()
                    .flat_map(|r| &r.publications)
                    .any(|p| p.host() == name);
                if !served {
                    return Err(format!(
                        "{name}: certificate challenge names an undeclared listener"
                    )
                    .into());
                }
                challenges.insert(name.to_owned(), challenge);
                continue;
            }
            let scoped = [
                "deploy.listen.",
                "deploy.stream_listen.",
                "deploy.arguments.",
                "deploy.trusted.",
                "deploy.tenant.",
                "deploy.memory_bytes.",
            ]
            .into_iter()
            .find_map(|prefix| key.strip_prefix(prefix).map(|member| (prefix, member)));
            let Some((prefix, member)) = scoped else {
                continue;
            };
            if !roots.iter().any(|r| r.name == member) {
                return Err(format!("{key}: unknown Place {member}").into());
            }
            let value = settings.take(&key).expect("present assignment");
            let entry = member_settings.entry(member.to_owned()).or_default();
            match prefix {
                "deploy.listen." => entry.listen = Some(value),
                "deploy.stream_listen." if entry.stream_listen.is_some() => {
                    entry.stream_listen = Some(value)
                }
                "deploy.stream_listen." => {
                    return Err(format!("{key} requires a Stream or Turn front").into());
                }
                "deploy.arguments." => entry.arguments = Some(value),
                "deploy.trusted." => entry.trusted = Some(value.parse::<bool>()?),
                "deploy.tenant." => entry.tenant = Some(value),
                "deploy.memory_bytes." => entry.memory = Some(value.parse()?),
                _ => unreachable!(),
            }
        }
        Ok(Self {
            roots,
            recipes,
            desired,
            desired_digest,
            settings,
            member_settings,
            trusted,
            challenges,
            revision,
            previous,
            installation: None,
            base,
            package_store,
        })
    }

    pub fn is_stack(&self) -> bool {
        self.revision.is_some()
    }

    pub fn members(&self) -> Vec<&str> {
        self.roots.iter().map(|r| r.name.as_str()).collect()
    }

    pub fn front_names(&self) -> Vec<String> {
        let mut seen = std::collections::BTreeSet::new();
        let mut names = Vec::new();
        for publication in self.roots.iter().flat_map(|r| &r.publications) {
            let name = publication.host();
            if name.parse::<std::net::IpAddr>().is_ok() {
                continue;
            }
            let canonical = name.trim_end_matches('.').to_ascii_lowercase();
            if seen.insert(canonical.clone()) {
                names.push(canonical);
            }
        }
        names
    }

    pub(crate) fn sealed_bindings(&self) -> Result<Vec<SealedBinding>, Error> {
        type Uses = (
            std::collections::BTreeSet<String>,
            std::collections::BTreeSet<String>,
        );
        let mut required: std::collections::BTreeMap<String, Uses> =
            std::collections::BTreeMap::new();
        let mut record = |name: &str, member: &str, policy: &str| {
            let entry = required.entry(name.to_owned()).or_default();
            entry.0.insert(member.to_owned());
            entry.1.insert(policy.to_owned());
        };
        let mut visit = |member: &str, grants: &[G]| {
            for grant in grants {
                match grant {
                    G::Secret {
                        source: h::Binding::Sealed(name),
                        policy,
                        ..
                    } => record(name, member, policy),
                    G::Cred { source, policy, .. } => {
                        if let Some(hirsel_core_net::SecretSource::Sealed(name)) =
                            hirsel_core_net::SecretSource::parse(source)
                        {
                            record(&name, member, policy);
                        }
                    }
                    _ => {}
                }
            }
        };
        for root in &self.roots {
            visit(&root.name, &root.grants);
            for class in &root.classes {
                let grants = class
                    .package
                    .program
                    .as_ref()
                    .and_then(|p| p.grants.clone())
                    .unwrap_or_default();
                visit(&class.template, &grants);
            }
        }
        Ok(required
            .into_iter()
            .map(|(name, (members, policies))| SealedBinding {
                name,
                members: members.into_iter().collect(),
                policies: policies.into_iter().collect(),
            })
            .collect())
    }

    /// Lower one class. `false` marks a Pinned template whose recipe is still unbound; its
    /// line carries a placeholder code and must not reach a registration.
    fn class(&self, class: &Class) -> Result<(ClassLine, bool), Error> {
        let mut bound = true;
        let code = if class.pinned {
            match self.recipes.get(&class.template).cloned().flatten() {
                Some(recipe) => Code::Pinned(
                    hex::decode(&recipe)
                        .and_then(|b| b.try_into().ok())
                        .ok_or("invalid class template recipe")?,
                ),
                None => {
                    bound = false;
                    Code::Pinned([0; 32])
                }
            }
        } else {
            published(class)?
        };
        Ok((class_line(class, code)?, bound))
    }

    /// Lower one root for delivery. Every Pinned class template must have its recipe bound.
    pub fn group(&self, selected: &str) -> Result<GroupPlan, Error> {
        let plan = self.plan_group(selected)?;
        if let Some(template) = plan.unbound.first() {
            let param = self
                .roots
                .iter()
                .flat_map(|r| &r.classes)
                .find(|c| &c.template == template)
                .map_or("", |c| c.param.as_str());
            return Err(format!("Places `{param}`: missing required recipe {template}").into());
        }
        Ok(plan)
    }

    /// Lower one root for a plan. A Pinned class template with no bound recipe is checked
    /// like any other class, then listed in `unbound` instead of the registration.
    pub fn plan_group(&self, selected: &str) -> Result<GroupPlan, Error> {
        let root = self
            .roots
            .iter()
            .find(|r| r.name == selected)
            .ok_or("selected group is absent from the deployment")?;
        let name = root.name.as_str();
        if name.is_empty()
            || name == "."
            || name == ".."
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b))
        {
            return Err("invalid group name".into());
        }
        let mut settings = self.settings.clone();
        let grants = root.grants.clone();
        let core_allowances = cores(&grants);
        let sealed = grants
            .iter()
            .filter_map(|g| match g {
                G::Secret {
                    source: h::Binding::Sealed(name),
                    policy,
                    ..
                } => Some((format!("sealed:{name}"), policy.clone())),
                _ => None,
            })
            .collect();
        let approvals = lines(grants)
            .into_iter()
            .filter(|s| s.starts_with("Foreign=") || s.starts_with("Exec="))
            .collect();
        let mut classes = Vec::new();
        let mut unbound = Vec::new();
        for class in &root.classes {
            match self.class(class)? {
                (line, true) => classes.push(line),
                (_, false) => unbound.push(class.template.clone()),
            }
        }
        let member = self.member_settings.get(name);
        let global_listen = settings.take("deploy.listen");
        let listen = member
            .and_then(|m| m.listen.clone())
            .or(global_listen)
            .unwrap_or_else(|| "127.0.0.1:0".into())
            .parse::<std::net::SocketAddr>()?;
        let stream_listen = if let Some(raw) = member.and_then(|m| m.stream_listen.as_deref()) {
            let stream = raw.parse::<std::net::SocketAddr>()?;
            if !stream.ip().is_loopback()
                || matches!(stream, std::net::SocketAddr::V6(v6) if v6.scope_id() != 0)
            {
                return Err("deploy.stream_listen requires a literal loopback address".into());
            }
            if stream == listen && stream.port() != 0 {
                return Err("deploy.stream_listen must be separate from deploy.listen".into());
            }
            stream.to_string()
        } else {
            String::new()
        };
        let front_name = |name: &str| FrontName {
            challenge: self.challenges.get(name).cloned(),
            name: name.to_owned(),
        };
        let mut fronts: Vec<Front> = Vec::new();
        let mut args = Vec::new();
        for publication in &root.publications {
            match publication {
                Publication::Http {
                    host,
                    prefix,
                    private,
                } => {
                    let policy = h::EdgePolicy {
                        prefix: prefix.clone(),
                        exposure: if *private {
                            h::Exposure::Private
                        } else {
                            h::Exposure::Public
                        },
                        ..default_route()
                    };
                    let existing = fronts.iter_mut().find(|f| {
                        f.names.first().is_some_and(|n| &n.name == host)
                            && matches!(f.forward, Forward::Http(_))
                    });
                    if let Some(Front {
                        forward: Forward::Http(policies),
                        ..
                    }) = existing
                    {
                        policies.push(policy);
                        policies.sort_by(|a, b| a.prefix.cmp(&b.prefix));
                        continue;
                    }
                    if !host.starts_with("*.") {
                        args.extend(["--origin".into(), format!("https://{host}")]);
                    }
                    fronts.push(Front {
                        names: vec![front_name(host)],
                        forward: Forward::Http(vec![policy]),
                    });
                }
                Publication::Stream(host) => fronts.push(Front {
                    names: vec![front_name(host)],
                    forward: Forward::Stream,
                }),
                Publication::Turn(host, ttl) => {
                    fronts.push(Front {
                        names: vec![front_name(host)],
                        forward: Forward::Turn(*ttl),
                    });
                }
            }
        }
        if !fronts.is_empty() && listen.ip().is_unspecified() {
            return Err("serving a front requires a reachable deploy.listen binding".into());
        }
        args.extend(["--origin".into(), "{origin}".into()]);
        let global_args = settings.take("deploy.arguments");
        if let Some(raw) = member
            .and_then(|m| m.arguments.as_deref())
            .or(global_args.as_deref())
        {
            args.extend(serde_json::from_str::<Vec<String>>(raw)?);
        }
        settings.finish()?;
        if let Some(regions) = root.spread.as_ref().filter(|r| r.len() > 1) {
            return Err(format!(
                "root `{name}`: declares spread over {} regions; the host cannot apply multi-region spread; declare one region or deploy through a multi-region Fleet",
                regions.len()
            )
            .into());
        }
        let mut dependencies = root.dependencies.clone();
        let physical = match &self.installation {
            Some(install) => {
                for edge in &mut dependencies {
                    edge.group = install.group_name(&edge.group)?;
                }
                install.group_name(name)?
            }
            None => name.to_owned(),
        };
        Ok(GroupPlan {
            dependencies,
            job: root.job,
            registration: Registration {
                desired: self.desired.clone(),
                name: physical,
                tenant: member
                    .and_then(|m| m.tenant.clone())
                    .or_else(|| {
                        self.installation
                            .as_ref()
                            .map(|install| install.tenant.clone())
                    })
                    .unwrap_or_else(|| name.into()),
                listen: listen.to_string(),
                stream_listen,
                trusted: member.and_then(|m| m.trusted).unwrap_or(self.trusted),
                memory: member.and_then(|m| m.memory).or(root.memory),
                args,
                packages: root.pins.clone(),
                classes,
                record: root.record.clone(),
                fronts,
                assets: None,
                pitr_days: None,
                affinity: None,
                net_allowances: None,
                core_allowances,
            },
            desired_digest: self.desired_digest,
            approvals,
            sealed,
            recipe: root.recipe.clone(),
            manifest_digest: root.manifest_digest,
            spread: root.spread.clone(),
            assets: root.assets.clone(),
            base: self.base.clone(),
            package_store: self.package_store.clone(),
            unbound,
        })
    }
}

fn default_route() -> h::EdgePolicy {
    h::EdgePolicy {
        prefix: None,
        exposure: h::Exposure::Public,
        methods: vec![],
        allow_query: true,
        trusted_peer: None,
        rate: None,
        concurrent_max: None,
        body_max: None,
        body_timeout_ms: None,
        headers: vec![],
        strip_cookie: false,
    }
}

#[test]
fn a_document_refusal_names_the_line_and_column_not_the_report() {
    hirsel_core_eval::validate::install();
    let failure = hirsel_cli_output::input::decode::<hirsel_config_schema::pkg_v1::Package>(
        "pkg_v1.Package(\n  nmae: \"x\",\n)\n".as_bytes(),
    )
    .unwrap_err();
    let message = &failure.refusal.message;
    assert!(
        message.starts_with("line 2, column 3: unknown field `nmae`"),
        "{message}"
    );
    assert!(message.contains("did you mean `name`?"), "{message}");
    assert!(!message.contains("Report {"), "{message}");
}

#[test]
fn class_cores_preserve_presence_and_reject_duplicate_grants() {
    use crate::launcher::session::Wire;
    for count in [None, Some(0), Some(2), Some(u32::MAX)] {
        let grants = std::iter::once(G::Clock)
            .chain(count.map(G::Cores))
            .collect();
        let approved = ceiling(grants).unwrap();
        let read = ClassCeiling::decode(&approved.encode()).unwrap();
        assert_eq!(read.cores.map(|c| c.dedicated), count);
        let mut lines = vec!["Clock".to_owned()];
        if let Some(n) = count {
            lines.push(format!("Cores={n}"));
        }
        assert_eq!(approved.lines().collect::<Vec<_>>(), lines);
    }
    for second in [0, 2, 3] {
        assert_eq!(
            ceiling(vec![G::Cores(2), G::Cores(second)])
                .unwrap_err()
                .to_string(),
            "duplicate Cores grant"
        );
    }
}

#[test]
fn handover_ceiling_refuses_both_shared_rooms() {
    let mut line = ClassLine {
        delegation: None,
        param: "workers".into(),
        code: Code::Pinned([0; 32]),
        ceiling: ceiling(vec![G::Handover]).unwrap(),
        children: 8,
        memory: None,
        retire: Disposal::Keep,
        room: None,
        fork: None,
        origin: None,
        asset_bytes: 0,
        net_allowances: None,
    };
    assert_eq!(line.check_room(), Ok(()));
    for room in [ClassRoom::Pool("shared".into()), ClassRoom::ScopedPool(2)] {
        line.room = Some(room);
        assert_eq!(
            line.check_room().unwrap_err(),
            "Places `workers`: Handover requires room: Process"
        );
    }
    line.room = Some(ClassRoom::Process);
    assert_eq!(line.check_room(), Ok(()));
}
