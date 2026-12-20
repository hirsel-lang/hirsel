use hirsel_config_schema::pkg_v1::{self as h, Grant as G, NetRule as N};

/// The first writable Dir is bound to the Store identity. Select it before decoding
/// merges directory variants into one list of slots.
pub fn class_grants(grants: &[G]) -> impl Iterator<Item = &G> {
    let store = grants.iter().position(|g| matches!(g, G::Dir(_)));
    grants
        .iter()
        .enumerate()
        .filter_map(move |(i, grant)| (Some(i) != store).then_some(grant))
}

fn grant(g: G, ordinal: usize) -> String {
    match g {
        G::Hub { parameter, entry } => format!("Hub:{parameter}={entry}"),
        G::ChildCall {
            parameter,
            class,
            entry,
        } => format!("ChildCall:{parameter}={class}/{entry}"),
        G::Places { parameter, class } => format!("Places:{parameter}={class}"),
        G::DirView {
            path,
            read_only,
            rights,
        } => {
            let names = rights
                .iter()
                .map(hirsel_pkg::package_dir::grants::dir_right_name)
                .collect::<Vec<_>>()
                .join(",");
            hirsel_core_ids::launch::DirViewAudit {
                ordinal,
                path: &path,
                read_only,
                names: &names,
            }
            .to_string()
        }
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

pub fn publication_grants(grants: Vec<G>) -> Vec<String> {
    let mut ordinal = 0;
    let (network, mut lines): (Vec<_>, Vec<_>) = grants
        .into_iter()
        .map(|g| {
            let index = ordinal;
            if matches!(
                g,
                G::Dir(_)
                    | G::ReadOnlyDir(_)
                    | G::ScopedDir { .. }
                    | G::InstalledDir(_)
                    | G::DirView { .. }
            ) {
                ordinal += 1;
            }
            grant(g, index)
        })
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
