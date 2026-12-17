use super::{Capture, Fact, File, Kind, Protocol};
use hirsel_config_schema::{
    Config, Limits,
    pkg_v1::{self as cfg, Grant},
};
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_net::{AddressDirection, GrantRule};
use hirsel_core_resolve::DriverProgramEntry;
use hirsel_pkg::{
    package_content::{Id, Root},
    package_dir::{grants, path_rule},
    package_files::walk,
    package_workspace::Edge,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(super) fn digest(bytes: &[u8]) -> String {
    ContentHash::of_bytes(bytes).to_string()
}

pub(super) fn identity(domain: &str, value: &impl serde::Serialize) -> String {
    ContentHash::of_parts(
        domain,
        [serde_json::to_vec(value)
            .expect("serializable app facts")
            .as_slice()],
    )
    .to_string()
}

/// A manifest grant as `requested_grants` and an `app.grants` ceiling spell it.
pub fn grant_text(g: &Grant) -> String {
    match g {
        Grant::Secret {
            parameter,
            source,
            policy,
        } => {
            let name = match source {
                cfg::Binding::Sealed(name) => name.as_str(),
                _ => "[redacted]",
            };
            format!("Secret {parameter} {name} {policy}")
        }
        Grant::Cred {
            parameter, policy, ..
        } => format!("Cred {parameter} {policy}"),
        other => format!("{other:?}"),
    }
}

/// The first writable Dir is bound to the Store identity. Select it before decoding
/// merges directory variants into one list of slots.
pub fn class_grants(grants: &[Grant]) -> impl Iterator<Item = &Grant> {
    let store = grants.iter().position(|g| matches!(g, Grant::Dir(_)));
    grants
        .iter()
        .enumerate()
        .filter_map(move |(i, grant)| (Some(i) != store).then_some(grant))
}

#[derive(serde::Serialize)]
pub(super) struct CapturedFile {
    pub(super) digest: String,
    len: u64,
}

impl CapturedFile {
    fn new(bytes: &[u8]) -> Self {
        Self {
            digest: digest(bytes),
            len: bytes.len() as u64,
        }
    }
}

pub(super) type Inventory = BTreeMap<String, CapturedFile>;

type Parameters = Vec<(String, String)>;
// A private function stops driver selector resolution before any later candidate.
type Entries = BTreeMap<String, Option<Parameters>>;

pub(super) struct Package {
    pub id: String,
    entries: Entries,
    default_entry: Option<String>,
    hosted: Option<(String, Parameters)>,
    pub grants: Vec<Grant>,
    pub files: Inventory,
    pub pins: Vec<String>,
}

impl Package {
    pub fn requested(&self) -> Vec<String> {
        self.grants.iter().map(grant_text).collect()
    }

    pub fn class_ceiling(&self) -> Vec<String> {
        class_grants(&self.grants).map(grant_text).collect()
    }

    pub(super) fn check_browser_root(&self, surface: &str) -> Result<(), String> {
        let mut allowed = false;
        for grant in class_grants(&self.grants) {
            match grant {
                Grant::ReadOnlyDir(path) if path == surface => allowed = true,
                Grant::Dir(path) | Grant::ReadOnlyDir(path) | Grant::DirView { path, .. }
                    if path.split('/').next() == Some(surface) =>
                {
                    return Err(format!(
                        "BrowserAssets requires ReadOnlyDir({surface:?}) without overlapping directory grants"
                    ));
                }
                _ => {}
            }
        }
        if !allowed {
            return Err(format!(
                "BrowserAssets requires ReadOnlyDir({surface:?}) in the template ceiling"
            ));
        }
        Ok(())
    }

    pub fn check(&self, r: &Fact, function: &str, dev: bool) -> Result<(), String> {
        if matches!(
            r.kind,
            Kind::Entry
                | Kind::LocalProgram
                | Kind::Host
                | Kind::Publication
                | Kind::Local
                | Kind::Job
                | Kind::Assets
                | Kind::PlaceAssets
                | Kind::Link
                | Kind::PrivateEnv
                | Kind::ProgramInput
                | Kind::Bundle
        ) {
            let (entry, parameters) = if function.is_empty()
                && matches!(
                    r.kind,
                    Kind::Host | Kind::Local | Kind::Job | Kind::PlaceAssets | Kind::Publication
                )
                && let Some((name, params)) = &self.hosted
            {
                (name.as_str(), params)
            } else {
                let name = if function.is_empty() {
                    self.default_entry
                        .as_deref()
                        .ok_or("missing public entry")?
                } else {
                    function
                };
                (
                    name,
                    self.entries
                        .get(name)
                        .and_then(Option::as_ref)
                        .ok_or("missing public entry")?,
                )
            };
            if r.kind == Kind::Publication
                && (!parameters
                    .iter()
                    .any(|(param, ty)| param == &r.slot && ty == "places.Places")
                    || self
                        .grants
                        .iter()
                        .any(|g| matches!(g,Grant::Places{parameter,..} if parameter == &r.slot)))
            {
                return Err(
                    "publication requires a matching Places parameter on the manager".into(),
                );
            }
            if matches!(r.kind, Kind::Assets | Kind::PlaceAssets) {
                let index = parameters
                    .iter()
                    .filter(|(_, ty)| ty == "Dir")
                    .position(|(name, _)| name == &r.slot)
                    .ok_or_else(|| {
                        if r.kind == Kind::PlaceAssets {
                            format!(
                                "missing Dir parameter on `{entry}`: app.place_assets slot `{0}` requires a matching `{0}: Dir` parameter with a read-only grant",
                                r.slot
                            )
                        } else {
                            "missing Dir parameter".into()
                        }
                    })?;
                let dirs = self.grants.iter().filter(|g| {
                    matches!(
                        g,
                        Grant::Dir(_)
                            | Grant::ReadOnlyDir(_)
                            | Grant::InstalledDir(_)
                            | Grant::DirView { .. }
                            | Grant::ScopedDir { .. }
                    )
                });
                let grant = dirs.into_iter().nth(index);
                // The hosted runtime resolves staged roots by grant path. A different
                // path would silently fall back to the workdir, or bind another slot.
                if dev
                    && r.kind == Kind::PlaceAssets
                    && !matches!(grant, Some(Grant::ReadOnlyDir(path)) if path == &r.slot)
                {
                    return Err(format!(
                        "app.place_assets needs ReadOnlyDir({:?}) on its named Dir parameter",
                        r.slot
                    ));
                }
                if !matches!(grant, Some(Grant::ReadOnlyDir(_) | Grant::InstalledDir(_))) {
                    return Err("asset needs a read-only Dir grant".into());
                }
            }
            if matches!(r.kind, Kind::Link | Kind::PrivateEnv | Kind::ProgramInput)
                && !parameters.iter().any(|(_, ty)| ty == "Env")
            {
                return Err("missing Env parameter".into());
            }
            if r.kind == Kind::Bundle && !parameters.iter().any(|(_, ty)| ty == "Exec") {
                return Err("missing Exec parameter".into());
            }
        }

        if r.kind == Kind::Bundle
            && !self
                .grants
                .iter()
                .any(|g| matches!(g,Grant::Exec{profiles,..}|Grant::InstalledExec{profiles,..} if profiles.contains(&r.slot)))
        {
            return Err("missing Exec profile".into());
        }
        if matches!(r.kind, Kind::Link | Kind::PrivateEnv | Kind::ProgramInput) {
            let decoded = grants::decode(self.grants.clone())?;
            if !decoded.env.is_some_and(|env| env.covers(&r.slot)) {
                return Err("input outside requested Env grant".into());
            }
            if r.kind == Kind::PrivateEnv {
                let address: std::net::SocketAddr = r
                    .address
                    .parse()
                    .map_err(|_| "private delivery requires a fixed address and port")?;
                let record = hirsel_core_net::ip_record(address.ip());
                let hi = u64::from_be_bytes(record[1..9].try_into().unwrap());
                let lo = u64::from_be_bytes(record[9..].try_into().unwrap());
                let direction = match r.protocol {
                    Protocol::Stream | Protocol::Http => AddressDirection::Connect,
                    Protocol::Datagram => AddressDirection::UdpSend,
                    _ => return Err("unsupported private delivery".into()),
                };
                if address.port() == 0
                    || hirsel_core_net::address_denial(
                        decoded.net_rules.iter().filter_map(GrantRule::as_address),
                        direction,
                        record[0],
                        hi,
                        lo,
                        address.port(),
                    )
                    .is_some()
                {
                    return Err("private endpoint outside requested Net grant".into());
                }
            }
        }
        Ok(())
    }
}

impl Capture {
    pub(super) fn packages(&self) -> Result<BTreeMap<String, Package>, String> {
        let workspace = &self.resolution.workspace;
        let mut packages = BTreeMap::new();
        for (id, member) in &workspace.members {
            let mut files = BTreeMap::new();
            let mut pins = BTreeSet::new();
            let mut seen = BTreeSet::new();
            let mut pending = vec![id];
            while let Some(next) = pending.pop() {
                if !seen.insert(next) {
                    continue;
                }
                let other = &workspace.members[next];
                let prefix = other.directory.clone();
                let mut file = |path: &str, bytes: &[u8]| {
                    files.insert(
                        prefix.join(path).to_string_lossy().into_owned(),
                        CapturedFile::new(bytes),
                    );
                };
                file(
                    "hirsel.hcfg",
                    workspace
                        .member_manifest(other)
                        .ok_or("missing captured manifest")?,
                );
                for (path, source) in &other.content.files {
                    file(path, &source.bytes)
                }
                for (path, bytes) in &other.content.assets {
                    file(path, bytes)
                }
                if !other.content.foreign.is_empty() {
                    pins.insert(other.content.foreign_stamp().to_string());
                }
                for (dependency, edge) in other.resolution_edges() {
                    match edge {
                        Edge::Member => pending.push(dependency),
                        Edge::Published(root, _) => {
                            if workspace.members.contains_key(dependency) {
                                pending.push(dependency)
                            } else {
                                pins.insert(
                                    self.resolution
                                        .published
                                        .get(dependency)
                                        .unwrap_or(&root)
                                        .to_string(),
                                );
                            }
                        }
                        Edge::Toolchain => {
                            pins.insert(dependency.to_string());
                        }
                    }
                }
            }
            let selector = member
                .directory
                .to_str()
                .ok_or("invalid package directory")?;
            let selector = if selector.is_empty() { "." } else { selector };
            let grants = member
                .package
                .program
                .as_ref()
                .and_then(|p| p.grants.clone())
                .unwrap_or_default();
            let mut entries = Entries::new();
            for source in member.content.files.values() {
                collect_entries(&source.module, &source.bytes, false, &mut entries);
            }
            let (default_entry, hosted) = if member.package.driver.is_some() {
                let directory = self
                    .resolution
                    .package_dir(id, false, crate::installation::installed_packages)
                    .map_err(|e| e.to_string())?;
                (None, hosted_parameters(&directory, &entries))
            } else {
                (Some(entry_name(&member.package.entry)), None)
            };
            packages.insert(
                selector.into(),
                Package {
                    id: id.to_string(),
                    entries,
                    default_entry,
                    hosted,
                    grants,
                    files,
                    pins: pins.into_iter().collect(),
                },
            );
        }
        Ok(packages)
    }

    /// Manifest-only templates live outside the workspace snapshot. Bind each read
    /// for lowering to the exact bytes that passed revalidation, without keeping a
    /// second copy of every template manifest resident.
    pub fn ceiling_manifest(&self, selector: &str) -> Result<std::sync::Arc<[u8]>, String> {
        let expected = self
            .ceilings
            .get(selector)
            .ok_or("missing captured class ceiling")?;
        let bytes = self.read_ceiling(&Path::new(selector).join("hirsel.hcfg"))?;
        if digest(&bytes) != *expected {
            return Err(format!("APP-STALE: class ceiling changed for {selector}"));
        }
        Ok(bytes)
    }

    fn read_ceiling(&self, path: &Path) -> Result<std::sync::Arc<[u8]>, String> {
        Ok(walk(&self.resolution.workspace.root, path)
            .and_then(|f| f.read(4 << 20))
            .map_err(|e| e.explain("workspace", "a template manifest"))?
            .bytes)
    }

    /// A source-free class ceiling never enters the executable package reader.
    pub(super) fn ceiling(
        &self,
        selector: &str,
        unresolved: &mut Vec<String>,
    ) -> Result<Package, String> {
        path_rule(selector, "")?;
        let path = Path::new(selector).join("hirsel.hcfg");
        let bytes = self.read_ceiling(&path)?;
        let manifest = cfg::Package::read(&bytes, Limits::default())
            .map_err(|e| e.render(Some(&path), &bytes))?;
        if !manifest.sources.is_empty() || manifest.foreign.is_some() {
            return Err("expected a manifest-only template".into());
        }
        let grants = manifest
            .program
            .and_then(|p| p.grants)
            .ok_or("missing explicit template ceiling")?;
        grants::decode(grants.clone())?;
        let mut pins = Vec::new();
        for (_, dependency) in manifest.dependencies {
            match dependency {
                cfg::Dependency::Published {
                    package,
                    major,
                    root,
                    ..
                } => {
                    let root = Root::parse(&root).ok_or("invalid published root")?;
                    let id = Id {
                        name: package,
                        major,
                    };
                    if let Some(library) = self.resolution.libraries.get(&root) {
                        if library.content.id != id {
                            return Err("template root identity mismatch".into());
                        }
                    } else {
                        match self
                            .resolution
                            .store
                            .cache
                            .read(root)
                            .map_err(|e| e.to_string())?
                        {
                            hirsel_pkg::package_store::Entry::Present(l) if l.content.id == id => {
                                ()
                            }
                            hirsel_pkg::package_store::Entry::Missing => {
                                unresolved.push(format!("package {id} {root}"))
                            }
                            _ => return Err("invalid template package root".into()),
                        }
                    }
                    pins.push(root.to_string());
                }
                cfg::Dependency::Toolchain { package, major, .. }
                    if hirsel_pkg::package_content::toolchain_major(&package) == Some(major) =>
                {
                    pins.push(format!("{package}@{major}"));
                }
                _ => return Err("template dependency needs an exact root".into()),
            }
        }
        pins.sort();
        Ok(Package {
            entries: BTreeMap::new(),
            default_entry: None,
            hosted: None,
            id: format!("{}@{}", manifest.name, manifest.version),
            grants,
            pins,
            files: BTreeMap::from([(
                path.to_string_lossy().into_owned(),
                CapturedFile::new(&bytes),
            )]),
        })
    }

    pub(super) fn assets(&self, directory: &str) -> Result<Inventory, String> {
        path_rule(directory, "")?;
        let mut files = BTreeMap::new();
        let mut todo = vec![Path::new(directory).to_owned()];
        let mut left = 256 << 20;
        while let Some(path) = todo.pop() {
            let full = self.root().join(&path);
            let dir = walk(&self.resolution.workspace.root, &path)
                .map_err(|e| e.explain("workspace", "an asset directory"))?;
            if dir.path != path {
                return Err("asset directory alias".into());
            }
            dir.directory()
                .map_err(|e| e.explain("workspace", "an asset directory"))?;
            for entry in std::fs::read_dir(full).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let next = path.join(entry.file_name());
                let name = next.to_str().ok_or("invalid asset path")?;
                asset_path_rule(name)?;
                let kind = entry.file_type().map_err(|e| e.to_string())?;
                if kind.is_dir() {
                    todo.push(next)
                } else if kind.is_file() {
                    let bytes = walk(&self.resolution.workspace.root, &next)
                        .and_then(|f| f.read(left))
                        .map_err(|e| e.explain("workspace", "an asset file"))?
                        .bytes;
                    left -= bytes.len();
                    files.insert(name.to_owned(), CapturedFile::new(&bytes));
                } else {
                    return Err("unexpected file in asset tree".into());
                }
            }
        }
        Ok(files)
    }
}

pub(super) fn asset_path_rule(path: &str) -> Result<(), String> {
    if path.is_empty() || path.len() > 1024 {
        return Err("path over 1024 bytes".into());
    }
    if path.starts_with('/') || path.ends_with('/') || path.contains('\0') || path.contains('\\') {
        return Err(format!("bad asset path {path:?}"));
    }
    for component in path.split('/') {
        if component.is_empty() || component.len() > 255 {
            return Err("component over 255 bytes".into());
        }
        // A served tree keeps dotfiles such as `.well-known`; only `.` and `..` are refused.
        let name = component.strip_prefix('.').unwrap_or(component);
        let mut bytes = name.bytes();
        let first = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'+';
        if !bytes.next().is_some_and(first) || !bytes.all(|b| first(b) || b".-".contains(&b)) {
            return Err(format!("bad component {component:?}"));
        }
    }
    Ok(())
}

pub(super) fn ship(files: &mut Vec<File>, r: &Fact, inventory: &Inventory) {
    let directory = match r.kind {
        Kind::Bundle => format!("bundle/{}", r.slot),
        Kind::Assets | Kind::PlaceAssets => format!("assets/{}", r.slot),
        _ => "package".into(),
    };
    for (source, file) in inventory {
        let relative = if matches!(r.kind, Kind::Assets | Kind::PlaceAssets) {
            source
                .strip_prefix(&r.value)
                .unwrap()
                .trim_start_matches('/')
        } else {
            source
        };
        files.push(File {
            owner: r.key.clone(),
            destination: format!("{directory}/{relative}"),
            source: source.clone(),
            digest: file.digest.clone(),
            len: file.len,
            reason: r.kind,
        });
    }
}

fn entry_name(path: &DefPath) -> String {
    format!("{}.{}", path.0.modules.join("."), path.0.name)
}

fn hosted_parameters(
    directory: &hirsel_pkg::package_dir::PackageDir,
    client: &Entries,
) -> Option<(String, Parameters)> {
    let driver = directory.package.namespace.as_ref()?.driver.as_ref()?;
    let DriverProgramEntry::Hosted { key, produce } = &driver.entry else {
        return None;
    };
    let primary = driver.host.get(key)?;
    let package = directory
        .dependencies
        .iter()
        .find(|p| p.package == primary.0.package)?;
    let mut entries = Entries::new();
    for source in &package.sources {
        if source.modules == primary.0.modules {
            collect_entries(
                &source.modules,
                &source.captured.as_ref()?.bytes,
                produce.is_some(),
                &mut entries,
            );
        }
    }
    let mut name = entry_name(primary);
    let mut params = entries.remove(&name)??;
    if let Some(paths) = produce {
        // The final take is supplied by the producer. Caller grants bind in
        // primary then producer order, including the Store Dir before assets.
        let (producer, inputs) = paths
            .iter()
            .find_map(|path| client.get_key_value(&entry_name(path)))?;
        name = producer.clone();
        params.extend_from_slice(inputs.as_ref()?);
    }
    Some((name, params))
}

fn collect_entries(module: &[String], bytes: &[u8], paired_primary: bool, entries: &mut Entries) {
    use hirsel_core_syntax::{NodeKind, ParseMode, Symbols, parse_bytes};
    let parsed = parse_bytes(bytes, ParseMode::Source, &mut Symbols::default());
    let syntax = &parsed.syntax;
    let tree = &syntax.tree;
    'items: for item in syntax.items() {
        let node = tree.node(item.root);
        if node.kind != NodeKind::Function {
            continue;
        }
        let Some(token) = node.token else { continue };
        let name = format!("{}.{}", module.join("."), tree.token_text(item.text, token));
        if !tree
            .children(item.root)
            .iter()
            .any(|&id| tree.node(id).kind == NodeKind::Public)
        {
            entries.insert(name, None);
            continue;
        }
        let mut params = Vec::new();
        for &id in tree.children(item.root) {
            if tree.node(id).kind != NodeKind::Parameters {
                continue;
            }
            let mut parameters = tree.children(id);
            if paired_primary {
                let Some((&last, inputs)) = parameters.split_last() else {
                    continue 'items;
                };
                if tree.node(last).kind != NodeKind::TakeParameter {
                    continue 'items;
                }
                parameters = inputs;
            }
            for &param in parameters {
                let Some(token) = tree.node(param).token else {
                    continue;
                };
                let Some(&ty) = tree.children(param).first() else {
                    continue;
                };
                let span = tree.node(ty).origin.span;
                let kind = &item.text[(item.file_offset + span.start) as usize
                    ..(item.file_offset + span.end) as usize];
                params.push((
                    tree.token_text(item.text, token).to_owned(),
                    kind.to_owned(),
                ));
            }
        }
        entries.insert(name, Some(params));
    }
}
