use super::cfg;
use cfg::{Directory as D, Grant as G, NetRule as N, NonDirGrant as O};
use hirsel_core_ids::launch::GrantKind as Kind;
use hirsel_core_net::{
    self as net, AddressDirection as A, EnvPatterns, GrantRule, NetGrant, Reach, SecretGrant,
    UnixDirection as U,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
pub struct Grants {
    pub directories: Vec<String>,
    pub hub_entries: BTreeMap<String, String>,
    pub child_calls: BTreeMap<String, (String, String)>,
    pub delegated_places: BTreeMap<String, String>,
    plain: BTreeSet<Kind>,
    pub net_rules: Vec<GrantRule>,
    pub unix_roots: BTreeMap<String, String>,
    pub secrets: Vec<SecretGrant>,
    pub creds: Vec<hirsel_core_net::CredGrant>,
    pub foreign: BTreeSet<String>,
    pub loader_pools: Vec<String>,
    pub exec: Vec<crate::exec_binding::ExecBinding>,
    pub env: Option<EnvPatterns>,
    pub cores: Option<u32>,
}

impl Grants {
    fn unique_called(&self, parameter: &str) -> Result<(), String> {
        if self.hub_entries.contains_key(parameter)
            || self.delegated_places.contains_key(parameter)
            || self.child_calls.contains_key(parameter)
        {
            return Err(format!("duplicate called parameter {parameter}"));
        }
        Ok(())
    }

    pub fn child_call(
        &mut self,
        parameter: String,
        class: String,
        entry: String,
    ) -> Result<(), String> {
        if parameter.is_empty()
            || class.is_empty()
            || !hirsel_core_ids::launch::valid_hub_entry(&entry)
        {
            return Err(
                "a ChildCall grant requires a parameter, manager class and registered entry name"
                    .into(),
            );
        }
        self.unique_called(&parameter)?;
        self.child_calls.insert(parameter, (class, entry));
        Ok(())
    }

    pub fn hub(&mut self, parameter: String, entry: String) -> Result<(), String> {
        if parameter.is_empty() || !hirsel_core_ids::launch::valid_hub_entry(&entry) {
            return Err("a Hub grant requires a parameter and registered entry name".into());
        }
        self.unique_called(&parameter)?;
        self.hub_entries.insert(parameter, entry);
        Ok(())
    }

    pub fn delegate(&mut self, parameter: String, class: String) -> Result<(), String> {
        if parameter.is_empty() || class.is_empty() {
            return Err("a delegated Places grant requires a parameter and target class".into());
        }
        self.unique_called(&parameter)?;
        self.delegated_places.insert(parameter, class);
        Ok(())
    }

    fn loader(&mut self, pool: &str) -> Result<(), String> {
        if !hirsel_core_ids::launch::valid_pool_name(pool) {
            return Err(
                "Loader requires a pool name of letters, digits, dots, hyphens or underscores"
                    .into(),
            );
        }
        self.loader_pools.push(pool.to_owned());
        Ok(())
    }

    pub fn mask(&self) -> u64 {
        let mut mask = self.plain.iter().fold(0, |mask, kind| mask | kind.bit());
        for (kind, present) in [
            (
                Kind::Net,
                !self.net_rules.is_empty() || !self.unix_roots.is_empty(),
            ),
            (Kind::Env, self.env.is_some()),
            (Kind::Cores, self.cores.is_some()),
        ] {
            if present {
                mask |= kind.bit();
            }
        }
        mask
    }
}
pub fn dir_right_name(right: &cfg::DirRight) -> &'static str {
    match right {
        cfg::DirRight::ReadLinkData => "read_link_data",
        cfg::DirRight::ClassifyExecutable => "classify_executable",
        cfg::DirRight::CreateExecutable => "create_executable",
        cfg::DirRight::CreateLink => "create_link",
    }
}

pub(super) fn directory(dir: D) -> Result<String, String> {
    match dir {
        D::Dir(path) if !path.is_empty() && !path.contains('\0') => Ok(path),
        D::Dir(_) => Err("Dir requires a nonempty path without NUL".into()),
        D::ReadOnlyDir(path) => {
            hirsel_core_ids::launch::read_only_dir_slot(&path).map_err(str::to_owned)
        }
        D::DirView {
            path,
            read_only,
            rights,
        } => {
            let names = rights.iter().map(dir_right_name).collect::<Vec<_>>();
            hirsel_core_ids::launch::dir_view_slot(&path, read_only, &names).map_err(str::to_owned)
        }
        D::InstalledDir(path) => hirsel_core_ids::launch::installed_dir_slot(&path),
        D::ScopedDir { kind, app } => {
            let form = match kind {
                cfg::DirectoryKind::ConfigDir => 0,
                cfg::DirectoryKind::CacheDir => 1,
                cfg::DirectoryKind::DataDir => 2,
                cfg::DirectoryKind::StateDir => 3,
            };
            if !hirsel_core_ids::launch::valid_app(&app) {
                return Err("invalid application directory name".into());
            }
            Ok(hirsel_core_ids::launch::Xdg { form, app: &app }.slot())
        }
    }
}

pub fn non_dir(g: O) -> G {
    match g {
        O::Hub { parameter, entry } => G::Hub { parameter, entry },
        O::ChildCall {
            parameter,
            class,
            entry,
        } => G::ChildCall {
            parameter,
            class,
            entry,
        },
        O::Places { parameter, class } => G::Places { parameter, class },
        O::Loader(pool) => G::Loader(pool),
        O::Clock => G::Clock,
        O::Cores(count) => G::Cores(count),
        O::Handover => G::Handover,
        O::Telemetry => G::Telemetry,
        O::Random => G::Random,
        O::Tasks => G::Tasks,
        O::Stdin => G::Stdin,
        O::Stdout => G::Stdout,
        O::Stderr => G::Stderr,
        O::Process => G::Process,
        O::Compiler => G::Compiler,
        O::Net(n) => G::Net(n),
        O::Env(n) => G::Env(n),
        O::Foreign(n) => G::Foreign(n),
        O::Secret {
            parameter,
            source,
            policy,
        } => G::Secret {
            parameter,
            source,
            policy,
        },
        O::Cred {
            parameter,
            source,
            policy,
        } => G::Cred {
            parameter,
            source,
            policy,
        },
        O::Exec { policy, profiles } => G::Exec { policy, profiles },
        O::InstalledExec { policy, profiles } => G::InstalledExec { policy, profiles },
    }
}

pub const LOOPBACK_RULES: [&str; 2] = ["Listen 127.0.0.0/8 0-65535", "Connect 127.0.0.0/8 0-65535"];

fn network(net: &mut net::NetGrant, rule: N) -> Result<(), String> {
    let address = |dir, cidr: &str, first, last, reach| {
        net::Rule::from_cidr(dir, cidr, first, last, reach).map(GrantRule::Address)
    };
    let unix = |dir: U, label: &str, path: &str| {
        if label.contains('\0') {
            return Err(format!(
                "invalid Net({}(label: {label:?}, path: {path:?})) rule: label must not contain NUL",
                dir.word()
            ));
        }
        net::UnixRule::new(dir, label, path)
            .map(GrantRule::Unix)
            .ok_or_else(|| {
                format!(
                    "invalid Net({}(label: {label:?}, path: {path:?})) rule: expected a nonempty label and valid relative path",
                    dir.word()
                )
            })
    };
    let rule = match rule {
        N::Loopback => {
            net.rules.extend(NetGrant::parse(LOOPBACK_RULES)?.rules);
            return Ok(());
        }
        N::Listen {
            cidr,
            first_port,
            last_port,
        } => address(A::Listen, &cidr, first_port, last_port, Reach::Any),
        N::Connect {
            cidr,
            first_port,
            last_port,
            public_only,
        } => address(
            A::Connect,
            &cidr,
            first_port,
            last_port,
            if public_only.unwrap_or(false) {
                Reach::Public
            } else {
                Reach::Any
            },
        ),
        N::UdpBind {
            cidr,
            first_port,
            last_port,
        } => address(A::UdpBind, &cidr, first_port, last_port, Reach::Any),
        N::UdpSend {
            cidr,
            first_port,
            last_port,
        } => address(A::UdpSend, &cidr, first_port, last_port, Reach::Any),
        N::UnixRoot { label, path } => return net.add_root(&label, &path).map_err(str::to_owned),
        N::UnixListen { label, path } => unix(U::Listen, &label, &path),
        N::UnixConnect { label, path } => unix(U::Connect, &label, &path),
        N::UnixBind { label, path } => unix(U::Bind, &label, &path),
        N::UnixSend { label, path } => unix(U::Send, &label, &path),
        N::Resolve(patterns) => net::ResolveRule::new(&patterns)
            .map(GrantRule::Resolve)
            .ok_or_else(|| {
                format!(
                    "invalid Net(Resolve({patterns:?})) rule: expected comma-separated DNS names, wildcards (`*.example.com`), IP addresses, or `*`"
                )
            }),
        N::Tls(policy) => net::TlsRule::parse_checked(&format!("Tls {policy}")).map(GrantRule::Tls),
    }?;
    net.rules.push(rule);
    Ok(())
}

pub(crate) fn validate_exec(program: Option<&cfg::Program>) -> Result<(), String> {
    for grant in program
        .and_then(|p| p.grants.as_ref())
        .into_iter()
        .flatten()
    {
        if let G::Exec { policy, profiles } | G::InstalledExec { policy, profiles } = grant {
            net::exec::Request::new(policy.clone(), profiles.clone())?;
        }
    }
    Ok(())
}

pub fn decode(values: impl IntoIterator<Item = G>) -> Result<Grants, String> {
    let mut out = Grants::default();
    let mut net = net::NetGrant::default();
    for value in values {
        match value {
            G::Hub { parameter, entry } => out.hub(parameter, entry)?,
            G::ChildCall {
                parameter,
                class,
                entry,
            } => out.child_call(parameter, class, entry)?,
            G::Places { parameter, class } => out.delegate(parameter, class)?,
            G::Loader(pool) => out.loader(&pool)?,
            G::Clock => {
                out.plain.insert(Kind::Clock);
            }
            G::Cores(count) => {
                if out.cores.replace(count).is_some() {
                    return Err("duplicate Cores grant".into());
                }
            }
            G::Handover => {
                out.plain.insert(Kind::Handover);
            }
            G::Telemetry => {
                out.plain.insert(Kind::Telemetry);
            }
            G::Random => {
                out.plain.insert(Kind::Random);
            }
            G::Tasks => {
                out.plain.insert(Kind::Tasks);
            }
            G::Stdin => {
                out.plain.insert(Kind::Stdin);
            }
            G::Stdout => {
                out.plain.insert(Kind::Stdout);
            }
            G::Stderr => {
                out.plain.insert(Kind::Stderr);
            }
            G::Process => {
                out.plain.insert(Kind::Process);
            }
            G::Compiler => {
                out.plain.insert(Kind::Compiler);
            }
            G::DirView {
                path,
                read_only,
                rights,
            } => out.directories.push(directory(D::DirView {
                path,
                read_only,
                rights,
            })?),
            G::Dir(p) => out.directories.push(directory(D::Dir(p))?),
            G::ReadOnlyDir(p) => out.directories.push(directory(D::ReadOnlyDir(p))?),
            G::InstalledDir(p) => out.directories.push(directory(D::InstalledDir(p))?),
            G::ScopedDir { kind, app } => {
                out.directories.push(directory(D::ScopedDir { kind, app })?)
            }
            G::Net(rule) => {
                network(&mut net, rule)?;
            }
            G::Env(names) => {
                if names.is_empty() {
                    return Err("empty environment grant".into());
                }
                let patterns = net::EnvPatterns::from_patterns(names.iter().map(String::as_str))
                    .ok_or(net::EnvPatterns::SYNTAX)?;
                out.env
                    .get_or_insert_with(Default::default)
                    .extend(patterns);
            }
            G::Secret {
                parameter,
                source,
                policy,
            } => {
                let source = match source {
                    cfg::Binding::Environment(v) => format!("env:{v}"),
                    cfg::Binding::File(v) => format!("file:{v}"),
                    cfg::Binding::Sealed(v) => format!("sealed:{v}"),
                };
                if out.secrets.iter().any(|g| g.parameter() == parameter) {
                    return Err("a Secret parameter can be granted only once".into());
                }
                let policy = net::SecretPolicy::parse(&policy).ok_or(net::SecretGrant::SYNTAX)?;
                out.secrets.push(
                    net::SecretGrant::with_policy(&parameter, &source, policy)
                        .map_err(|_| net::SecretGrant::SYNTAX)?,
                );
            }
            G::Cred {
                parameter,
                source,
                policy,
            } => {
                if out.creds.iter().any(|g| g.parameter() == parameter) {
                    return Err("a Cred parameter can be granted only once".into());
                }
                let policy = net::SecretPolicy::parse(&policy).ok_or(net::CredGrant::SYNTAX)?;
                out.creds
                    .push(net::CredGrant::with_policy(&parameter, &source, policy)?);
            }
            G::Foreign(name) => {
                hirsel_core_ids::DefPath::from_full(&name)
                    .ok_or("expected a qualified Foreign interface")?;
                if !out.foreign.insert(name) {
                    return Err("a Foreign interface can be granted only once".into());
                }
            }
            G::Exec { policy, profiles } => out.exec.push(crate::exec_binding::ExecBinding {
                request: net::exec::Request::new(policy, profiles)?,
            }),
            G::InstalledExec { policy, profiles } => {
                out.exec.push(crate::exec_binding::ExecBinding::installed(
                    net::exec::Request::new(policy, profiles)?,
                )?)
            }
        }
    }
    net.check_roots()?;
    out.net_rules = net.rules;
    out.unix_roots = net.roots;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_cores_is_an_explicit_grant() {
        let grants = decode([G::Cores(0)]).unwrap();
        assert_eq!(grants.cores, Some(0));
        assert_eq!(grants.mask(), Kind::Cores.bit());
        assert_eq!(
            decode([G::Cores(0), G::Cores(1)]).err().as_deref(),
            Some("duplicate Cores grant")
        );
    }

    #[test]
    fn network_grant_errors_name_rule_and_system_casing() {
        let err = decode([G::Net(N::Tls("*.example.com 443-443 system".into()))])
            .err()
            .unwrap();
        assert!(err.contains("Net(Tls(...))"), "{err}");
        assert!(err.contains("`System`"), "{err}");
        assert!(!err.eq("invalid network rule"), "{err}");

        let err = decode([G::Net(N::Resolve("not a host!".into()))])
            .err()
            .unwrap();
        assert!(err.contains("Net(Resolve("), "{err}");

        let err = decode([G::Net(N::UnixConnect {
            label: "".into(),
            path: "sock".into(),
        })])
        .err()
        .unwrap();
        assert!(err.contains("Net(UnixConnect("), "{err}");
    }
}
