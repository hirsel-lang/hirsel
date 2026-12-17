use super::cfg;
use cfg::{Directory as D, Grant as G, NetRule as N, NonDirGrant as O};
use hirsel_core_ids::{DefPath, launch::GrantKind as Kind};
use hirsel_core_net::{
    self as net, AddressDirection as A, EnvPatterns, GrantRule, NetGrant, RULE_SYNTAX, Reach,
    SecretGrant, UnixDirection as U,
};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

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
    pub sim_providers: crate::grant::SimProviders,
}

impl Grants {
    pub fn clock_only() -> Self {
        Self {
            plain: [Kind::Clock].into(),
            ..Self::default()
        }
    }

    /// Bind the invocation's Exec grants over these: a profile an invocation binding names
    /// leaves the binding that named it here, and a binding left naming no profile is dropped,
    /// so every profile has exactly one binding and the invocation's wins.
    pub fn bind_exec(&mut self, invocation: Vec<crate::exec_binding::ExecBinding>) {
        let taken: BTreeSet<String> = invocation
            .iter()
            .flat_map(|b| b.request.names.iter().cloned())
            .collect();
        for binding in &mut self.exec {
            binding.request.names.retain(|name| !taken.contains(name));
        }
        self.exec
            .retain(|binding| !binding.request.names.is_empty());
        self.exec.extend(invocation);
    }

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

    pub fn grant(&mut self, value: &str) -> Result<(), Box<dyn Error>> {
        if let Some(binding) = value.strip_prefix("Hub:") {
            let (parameter, entry) = binding.split_once('=').ok_or("expected Hub:PARAM=ENTRY")?;
            self.hub(parameter.into(), entry.into())?;
        } else if let Some(binding) = value.strip_prefix("ChildCall:") {
            let (parameter, target) = binding
                .split_once('=')
                .ok_or("expected ChildCall:PARAM=CLASS/ENTRY")?;
            let (class, entry) = target
                .split_once('/')
                .ok_or("expected ChildCall:PARAM=CLASS/ENTRY")?;
            self.child_call(parameter.into(), class.into(), entry.into())?;
        } else if let Some(binding) = value.strip_prefix("Places:") {
            let (parameter, class) = binding
                .split_once('=')
                .ok_or("expected Places:PARAM=CLASS")?;
            self.delegate(parameter.into(), class.into())?;
        } else if let Some(path) = value.strip_prefix("ReadOnlyDir=") {
            self.directories
                .push(hirsel_core_ids::launch::read_only_dir_slot(path)?);
        } else if value == "ReadOnlyDir" {
            return Err("ReadOnlyDir requires --grant ReadOnlyDir=PATH".into());
        } else if let Some(path) = value.strip_prefix("InstalledDir=") {
            self.directories
                .push(hirsel_core_ids::launch::installed_dir_slot(path)?);
        } else if value == "InstalledDir" {
            return Err("InstalledDir requires --grant InstalledDir=PATH".into());
        } else if let Some(pool) = value.strip_prefix("Loader=") {
            self.loader(pool)?;
        } else if value == "Loader" {
            return Err("Loader requires --grant Loader=POOL".into());
        } else if let Some(request) = value.strip_prefix("Exec=") {
            let request = hirsel_core_net::exec::Request::parse(request)?;
            self.exec.push(crate::exec_binding::ExecBinding {
                request,
                policy: None,
                base: crate::exec_binding::PolicyBase::Cwd,
            });
        } else if value == "Exec" {
            return Err(hirsel_core_net::exec::GRANT_SYNTAX.into());
        } else if let Some(request) = value.strip_prefix("InstalledExec=") {
            let request = hirsel_core_net::exec::Request::parse(request)
                .map_err(|_| INSTALLED_EXEC_SYNTAX)?;
            self.exec
                .push(crate::exec_binding::ExecBinding::installed(request)?);
        } else if value == "InstalledExec" {
            return Err(INSTALLED_EXEC_SYNTAX.into());
        } else if let Some(interface) = value.strip_prefix("Foreign=") {
            DefPath::from_full(interface)
                .ok_or("expected Foreign=package@major/module/interface")?;
            if !self.foreign.insert(interface.to_owned()) {
                return Err("a Foreign interface can be granted only once".into());
            }
        } else if value == "Secret" || value.starts_with("Secret:") {
            let grant = SecretGrant::parse(value)?;
            if self
                .secrets
                .iter()
                .any(|old| old.parameter() == grant.parameter())
            {
                return Err("a Secret parameter can be granted only once".into());
            }
            self.secrets.push(grant);
        } else if value == "Cred" || value.starts_with("Cred:") {
            let grant = hirsel_core_net::CredGrant::parse(value)?;
            if self
                .creds
                .iter()
                .any(|old| old.parameter() == grant.parameter())
            {
                return Err("a Cred parameter can be granted only once".into());
            }
            self.creds.push(grant);
        } else if value == "Net" {
            return Err(format!("Net requires --grant {RULE_SYNTAX}").into());
        } else if let Some(rules) = value.strip_prefix("Net=") {
            let grant = NetGrant::parse(rules.split(';'))?;
            if grant
                .roots
                .keys()
                .any(|label| self.unix_roots.contains_key(label))
            {
                return Err(format!("expected --grant {RULE_SYNTAX}: duplicate UnixRoot").into());
            }
            self.net_rules.extend(grant.rules);
            self.unix_roots.extend(grant.roots);
        } else if value == "SimClock" {
            self.sim_providers.clock = Some(crate::grant::SimClock::default());
        } else if let Some(spec) = value.strip_prefix("SimClock=") {
            let Some((mono, wall)) = spec.split_once(',') else {
                return Err(
                    "SimClock requires --grant SimClock or --grant SimClock=MONO_NS,WALL_MS".into(),
                );
            };
            let start_mono_ns = mono
                .parse::<u64>()
                .map_err(|_| "SimClock start_mono_ns must be a u64")?;
            let start_wall_ms = wall
                .parse::<u64>()
                .map_err(|_| "SimClock start_wall_ms must be a u64")?;
            self.sim_providers.clock = Some(crate::grant::SimClock {
                start_mono_ns,
                start_wall_ms,
            });
        } else if value == "SimRandom" {
            self.sim_providers.random = Some(crate::grant::SimRandom);
        } else if value == "SimDir" {
            self.directories
                .push(hirsel_core_ids::launch::SIM_DIR_SLOT.to_owned());
        } else if value == "SimFs" {
            self.sim_providers.fs = Some(crate::grant::SimFs);
            self.directories
                .push(hirsel_core_ids::launch::SIM_FS_SLOT.to_owned());
        } else if value == "SimNet" {
            self.sim_providers.net = Some(crate::grant::SimNet);
        } else if value == "SimTelemetry" {
            self.sim_providers.telemetry = Some(crate::grant::SimTelemetry);
        } else if value == "Cores" {
            return Err("Cores requires --grant Cores=N (non-negative integer)".into());
        } else if let Some(count) = value.strip_prefix("Cores=") {
            let n = count
                .parse::<u32>()
                .map_err(|_| "Cores requires a non-negative 32-bit integer count")?;
            self.cores = Some(n);
        } else if value == "Env" {
            return Err(EnvPatterns::SYNTAX.into());
        } else if let Some(patterns) = value.strip_prefix("Env=") {
            let patterns = EnvPatterns::parse(patterns).ok_or(EnvPatterns::SYNTAX)?;
            match &mut self.env {
                Some(granted) => granted.extend(patterns),
                None => self.env = Some(patterns),
            }
        } else {
            let kind = crate::grant::kind(value)
                .and_then(Kind::from_tag)
                .filter(|kind| Kind::MASKED.contains(kind))
                .ok_or("expected Net, Clock, Random, Stdout, Stderr, Stdin, Env, Process, Tasks, Compiler, Handover or Telemetry; use --dir for Dir; Args is always present")?;
            self.plain.insert(kind);
        }
        Ok(())
    }

    pub fn mask(&self) -> u64 {
        let mut mask = self.plain.iter().fold(0, |mask, kind| mask | kind.bit());
        for (kind, present) in [
            (
                Kind::Net,
                !self.net_rules.is_empty()
                    || !self.unix_roots.is_empty()
                    || self.sim_providers.net.is_some(),
            ),
            (Kind::Env, self.env.is_some()),
            (Kind::Cores, self.cores.is_some()),
            (Kind::Clock, self.sim_providers.clock.is_some()),
            (Kind::Random, self.sim_providers.random.is_some()),
            (Kind::Telemetry, self.sim_providers.telemetry.is_some()),
        ] {
            if present {
                mask |= kind.bit();
            }
        }
        mask
    }

    pub fn is_empty(&self) -> bool {
        self.hub_entries.is_empty()
            && self.child_calls.is_empty()
            && self.delegated_places.is_empty()
            && self.directories.is_empty()
            && self.mask() == 0
            && self.secrets.is_empty()
            && self.creds.is_empty()
            && self.foreign.is_empty()
            && self.exec.is_empty()
            && self.loader_pools.is_empty()
            && self.cores.is_none()
    }

    pub fn dev_dedicated_reason(&self) -> Option<&'static str> {
        if self.plain.contains(&Kind::Handover) {
            return Some("Handover requires a dedicated process");
        }
        if self.cores.is_some_and(|n| Kind::Cores.process_parameter(n)) {
            return Some("positive Cores requires a dedicated process");
        }
        let process_grant = self.plain.iter().any(|kind| kind.process_parameter(0))
            || (self.env.is_some() && Kind::Env.process_parameter(0))
            || (!self.foreign.is_empty() && Kind::Foreign.process_parameter(0))
            || (!self.exec.is_empty() && Kind::Exec.process_parameter(0))
            || (!self.loader_pools.is_empty() && Kind::Loader.process_parameter(0));
        let process_socket = (!self.unix_roots.is_empty() && Kind::Net.process_socket("UnixRoot"))
            || self.net_rules.iter().any(|rule| {
                let word = match rule {
                    GrantRule::Address(rule) => rule.direction().word(),
                    GrantRule::Unix(rule) => rule.direction.word(),
                    GrantRule::Tls(_) | GrantRule::TlsClient(_) | GrantRule::Resolve(_) => {
                        return false;
                    }
                };
                Kind::Net.process_socket(word)
            });
        if process_grant || process_socket {
            return Some("the release serves in a dedicated process");
        }
        if !self.delegated_places.is_empty()
            || !self.hub_entries.is_empty()
            || !self.child_calls.is_empty()
        {
            return Some("the Place has places grants");
        }
        None
    }
}

impl serde::Serialize for Grants {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct as _;

        // Test run identities hash these fields, in this order.
        let mut row = serializer.serialize_struct("Grants", 15)?;
        row.serialize_field("directories", &self.directories)?;
        row.serialize_field("mask", &self.mask())?;
        row.serialize_field("net_rules", &self.net_rules)?;
        row.serialize_field("unix_roots", &self.unix_roots)?;
        row.serialize_field("secrets", &self.secrets)?;
        row.serialize_field("creds", &self.creds)?;
        row.serialize_field("foreign", &self.foreign)?;
        row.serialize_field("loader_pools", &self.loader_pools)?;
        row.serialize_field("exec", &self.exec)?;
        row.serialize_field("env", &self.env)?;
        row.serialize_field("sim_providers", &self.sim_providers)?;
        row.serialize_field("hub_entries", &self.hub_entries)?;
        row.serialize_field("child_calls", &self.child_calls)?;
        row.serialize_field("delegated_places", &self.delegated_places)?;
        row.serialize_field("cores", &self.cores)?;
        row.end()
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

const INSTALLED_EXEC_SYNTAX: &str =
    "InstalledExec requires --grant 'InstalledExec=PATH NAME[,NAME]'";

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

pub fn exec_arguments(program: Option<&cfg::Program>) -> Result<Vec<String>, String> {
    let Some(grants) = program.and_then(|program| program.grants.as_ref()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for grant in grants {
        if let G::Exec { policy, profiles } | G::InstalledExec { policy, profiles } = grant {
            let request = net::exec::Request::new(policy.clone(), profiles.clone())?;
            out.push(format!("--hirsel-exec={}", request.text()));
        }
    }
    Ok(out)
}

pub fn program_dev_dedicated_reason(program: Option<&cfg::Program>) -> Option<&'static str> {
    let grants = program.and_then(|program| program.grants.as_ref())?;
    decode(grants.iter().cloned()).ok()?.dev_dedicated_reason()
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
                policy: None,
                base: crate::exec_binding::PolicyBase::Cwd,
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
    fn payloads_derive_launch_mask_and_run_identity() {
        let empty = Grants::default();
        assert!(empty.is_empty());
        assert_eq!(empty.mask(), 0);
        assert_eq!(
            serde_json::to_string(&Grants::clock_only()).unwrap(),
            concat!(
                r#"{"directories":[],"mask":4,"net_rules":[],"unix_roots":{},"secrets":[],"creds":[],"#,
                r#""foreign":[],"loader_pools":[],"exec":[],"env":null,"sim_providers":{"clock":null,"random":null,"telemetry":null},"#,
                r#""hub_entries":{},"child_calls":{},"delegated_places":{},"cores":null}"#,
            ),
        );

        use hirsel_core_ids::launch::{DirViewAudit, dir_view_slot_parts};
        let parse = |names: &str, ro: bool, path: &str| -> Result<Grants, String> {
            let text = format!(
                r#"pkg_v1.Package(name: "local/test", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program(grants: Some([Dir("same"), DirView(path: "{path}", read_only: {ro}, rights: [{names}])]))))"#
            );
            let manifest = crate::package_manifest::Manifest::parse(
                text.as_bytes(),
                std::path::Path::new("hirsel.hcfg"),
            )?;
            decode(manifest.package.unwrap().program.unwrap().grants.unwrap())
        };
        let choices = [
            ("ReadLinkData", "read_link_data"),
            ("ClassifyExecutable", "classify_executable"),
            ("CreateExecutable", "create_executable"),
            ("CreateLink", "create_link"),
        ];
        let mut identities = BTreeSet::new();
        for mask in 0u8..16 {
            let selected: Vec<_> = choices
                .iter()
                .enumerate()
                .filter_map(|(i, item)| (mask & (1 << i) != 0).then_some(*item))
                .collect();
            let names = selected
                .iter()
                .map(|item| item.0)
                .collect::<Vec<_>>()
                .join(", ");
            let ordered = selected
                .iter()
                .map(|item| item.1)
                .collect::<Vec<_>>()
                .join(",");
            for ro in [false, true] {
                let parsed = parse(&names, ro, "same");
                if ro && mask & 12 != 0 {
                    assert_eq!(
                        parsed.err().unwrap(),
                        "read-only DirView cannot grant creation"
                    );
                    continue;
                }
                let grants = parsed.unwrap();
                assert_eq!(dir_view_slot_parts(&grants.directories[0]), Ok(None));
                let slot = &grants.directories[1];
                let (root, read_only, rights) = dir_view_slot_parts(slot).unwrap().unwrap();
                assert_eq!((root, read_only, rights.bits()), ("same", ro, mask));
                assert_eq!(
                    DirViewAudit::from_slot(1, slot).unwrap().to_string(),
                    format!(
                        r#"Dir[1] DirView(path: "same", read_only: {ro}, rights: [{ordered}])"#
                    )
                );
                for subset in 0u8..16 {
                    let request =
                        hirsel_core_ids::dir_rights::DirRights::from_bits(subset).unwrap();
                    assert_eq!(
                        rights.restrict(request).map(|r| r.bits()),
                        (subset & !mask == 0).then_some(subset)
                    );
                    assert_eq!(
                        rights.read_only().restrict(request).map(|r| r.bits()),
                        (subset & !(mask & 3) == 0).then_some(subset)
                    );
                }
                assert!(identities.insert(serde_json::to_vec(&grants).unwrap()));
            }
        }
        let mut reversed = parse("ClassifyExecutable, ReadLinkData", false, "same").unwrap();
        assert!(identities.insert(serde_json::to_vec(&reversed).unwrap()));
        reversed.directories.swap(0, 1);
        assert!(identities.insert(serde_json::to_vec(&reversed).unwrap()));
        assert!(
            identities.insert(
                serde_json::to_vec(
                    &parse("ReadLinkData, ClassifyExecutable", false, "other:root").unwrap()
                )
                .unwrap()
            )
        );
        for (name, _) in choices {
            assert_eq!(
                parse(&format!("{name}, {name}"), false, "same")
                    .err()
                    .unwrap(),
                "duplicate DirView right"
            );
        }
        assert!(parse("Execute", false, "same").is_err());
        let mut roots = Grants::default();
        roots.unix_roots.insert("ctl".into(), ".".into());
        let mut env = Grants::default();
        env.env = EnvPatterns::parse("PATH");
        let mut simulated = Grants::default();
        simulated.sim_providers.clock = Some(crate::grant::SimClock::default());
        simulated.sim_providers.random = Some(crate::grant::SimRandom);
        simulated.sim_providers.telemetry = Some(crate::grant::SimTelemetry);
        let mut rules = Grants::default();
        rules.net_rules = NetGrant::parse(["Resolve example.com"]).unwrap().rules;
        for (grants, expected) in [
            (roots, Kind::Net.bit()),
            (rules, Kind::Net.bit()),
            (env, Kind::Env.bit()),
            (
                simulated,
                Kind::Clock.bit() | Kind::Random.bit() | Kind::Telemetry.bit(),
            ),
        ] {
            assert!(!grants.is_empty());
            assert_eq!(grants.mask(), expected);
            let row = serde_json::to_value(grants).unwrap();
            assert_eq!(row["mask"], expected);
            assert!(row.get("plain").is_none());
        }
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

    #[test]
    fn cores_grant_parsing_and_identity() {
        let mut g = Grants::default();
        let err = g.grant("Cores").unwrap_err().to_string();
        assert!(err.contains("Cores=N"), "{err}");
        assert!(g.grant("Cores=-1").is_err());
        assert!(g.grant("Cores=abc").is_err());

        g.grant("Cores=0").unwrap();
        assert_eq!(g.cores, Some(0));
        assert!(!g.is_empty());
        assert_eq!(g.mask(), Kind::Cores.bit());

        g.grant("Cores=4").unwrap();
        assert_eq!(g.cores, Some(4));
        let row = serde_json::to_value(&g).unwrap();
        assert_eq!(row["cores"], 4);
        assert_eq!(row["mask"], Kind::Cores.bit());
    }

    #[test]
    fn dev_dedicated_reason_matches_isolation_and_places_rules() {
        let mut shareable = Grants::default();
        for flag in [
            "Clock",
            "Random",
            "Stdout",
            "Stderr",
            "Process",
            "Tasks",
            "Telemetry",
            "Cores=0",
            "Net=Listen 127.0.0.1/32 0-65535",
        ] {
            shareable.grant(flag).unwrap();
        }
        assert_eq!(shareable.dev_dedicated_reason(), None);

        for (flag, expected) in [
            ("Handover", "Handover requires a dedicated process"),
            ("Cores=2", "positive Cores requires a dedicated process"),
            ("Stdin", "the release serves in a dedicated process"),
            ("Compiler", "the release serves in a dedicated process"),
            ("Env=HOME", "the release serves in a dedicated process"),
            (
                "Exec=profiles.hcfg probe",
                "the release serves in a dedicated process",
            ),
            ("Loader=pool", "the release serves in a dedicated process"),
            (
                "Foreign=local/demo@1/mod/api",
                "the release serves in a dedicated process",
            ),
            (
                "Net=UdpBind 127.0.0.1/32 0-65535",
                "the release serves in a dedicated process",
            ),
            (
                "Net=UnixRoot ctl /tmp;UnixListen ctl s.sock",
                "the release serves in a dedicated process",
            ),
            ("Places:items=workers", "the Place has places grants"),
            ("Hub:api=serve", "the Place has places grants"),
            ("ChildCall:child=workers/run", "the Place has places grants"),
        ] {
            let mut grants = Grants::default();
            grants.grant(flag).unwrap();
            assert_eq!(grants.dev_dedicated_reason(), Some(expected), "{flag}");
        }
    }
}
