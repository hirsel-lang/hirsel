use super::{
    AppRoot, DeclarationDigest, Hash, Output, Requirements, Result, hash, manifest::Manifests,
};
use crate::app::{Capture, CheckedPlan, Evaluator, Kind, Selection, inventory::asset_path_rule};
use hirsel_core_ids::{
    hirsel_version::Core,
    launch::{ClassAdmission, ClassFront},
};
use hirsel_pkg::{
    package_content::{
        ARCHIVE_LIMIT, ForeignCode, Id, PACKAGE_LIMIT, PathTree, Root, toolchain_closure,
    },
    package_files::walk,
    package_manifest::name,
    package_store::Entry,
    package_workspace::Edge,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Default)]
pub(super) struct Files {
    pub entries: BTreeMap<String, Option<(Hash, usize)>>,
    pub blobs: BTreeMap<Hash, Vec<u8>>,
    paths: PathTree,
    size: usize,
}

impl Files {
    pub fn add(&mut self, path: &str, data: Option<&[u8]>) -> Result<()> {
        asset_path_rule(path)?;
        if self.entries.len() >= 65536 {
            return Err("App file count exceeds 65536".into());
        }
        let entry = if let Some(bytes) = data {
            self.paths.insert(path)?;
            self.size = self
                .size
                .checked_add(bytes.len())
                .filter(|&n| n <= ARCHIVE_LIMIT)
                .ok_or("App logical size exceeds 512 MiB")?;
            let digest: Hash = Sha256::digest(bytes).into();
            self.blobs.entry(digest).or_insert_with(|| bytes.to_vec());
            Some((digest, bytes.len()))
        } else {
            None
        };
        if self.entries.insert(path.to_owned(), entry).is_some() {
            return Err("duplicate App destination".into());
        }
        Ok(())
    }
    fn encode(&self, out: &mut Output) {
        out.sorted(self.entries.iter().map(|(path, item)| {
            let mut field = Output::default();
            field.text(path);
            field.number(item.is_some() as u64);
            if let Some((digest, n)) = item {
                field.number(*n as u64);
                field.fixed(digest)
            }
            field.0
        }))
    }
}

pub struct Portable {
    publications: Vec<super::Publication>,
    permissions: BTreeMap<String, Vec<super::PermissionOffer>>,
    pub(super) record: Vec<u8>,
    pub(super) files: Files,
    pub(super) libraries: BTreeMap<Root, Vec<u8>>,
    pub(super) members: BTreeMap<String, Option<Root>>,
    pub(super) requirements: Requirements,
    pub(super) declarations: DeclarationDigest,
}

impl Portable {
    pub fn root(&self) -> AppRoot {
        AppRoot(hash("hirsel.app-root.v1", &self.record))
    }
    pub fn declarations(&self) -> DeclarationDigest {
        self.declarations
    }
    pub fn requirements(&self) -> &Requirements {
        &self.requirements
    }
    /// One checked child per (manager, parameter), ordered by the encoded pair.
    /// Runtime template identities are assigned only when the manager publishes.
    pub fn publications(&self) -> &[super::Publication] {
        &self.publications
    }
    pub fn permissions(&self) -> &BTreeMap<String, Vec<super::PermissionOffer>> {
        &self.permissions
    }
    pub fn members(&self) -> &BTreeMap<String, Option<Root>> {
        &self.members
    }
    pub fn libraries(&self) -> impl Iterator<Item = (Root, &[u8])> {
        self.libraries.iter().map(|(root, b)| (*root, b.as_slice()))
    }
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.entries.keys().map(String::as_str)
    }
}

fn selector(path: &Path) -> Result<String> {
    Ok(match path.to_str().ok_or("invalid App path")? {
        "" => ".",
        p => p,
    }
    .to_owned())
}

pub(super) fn class_front<'a>(
    plan: &'a CheckedPlan,
    class: &crate::app::Fact,
) -> Option<&'a ClassFront> {
    plan.release
        .class_fronts
        .get(&class.key)
        .or_else(|| plan.own.class_fronts.get(&class.key))
        .and_then(|m| m.get(&class.slot))
        .map(|front| &front.ceiling)
}

fn declarations(
    plan: &CheckedPlan,
    manifests: &BTreeMap<String, Hash>,
    publications: &[super::Publication],
) -> DeclarationDigest {
    let mut out = Output::default();
    out.text(&plan.key);
    out.sorted(plan.release.sites.iter().map(|(key, s)| {
        let mut row = Output::default();
        row.text(key);
        row.number(s.kind as u64);
        row.sorted(s.consumers.iter().map(|k| Output::string(k)));
        row.0
    }));
    out.sorted(plan.provenance.iter().map(|(r, _)| {
        let mut row = Output::default();
        row.number(r.kind as u64);
        for s in [
            &r.key,
            &r.package,
            &r.slot,
            &r.value,
            &r.peer,
            &r.selector,
            &r.address,
        ] {
            row.text(s)
        }
        row.number(r.protocol as u64);
        row.number(r.required as u64);
        row.number(r.program as u64);
        row.number(r.amount);
        row.number(r.publications);
        row.number(r.class_policy.is_some() as u64);
        if let Some(c) = &r.class_policy {
            for n in [
                c.children,
                c.memory,
                c.retire as u64,
                c.room as u64,
                c.fork as u64,
                c.asset_bytes,
            ] {
                row.number(n)
            }
            row.number(c.origin.is_some() as u64);
            if let Some(crate::app::ClassOrigin::Suffix(s)) = &c.origin {
                row.text(s)
            }
            row.number(c.net_allowances.is_some() as u64);
            if let Some(a) = &c.net_allowances {
                for n in [
                    a.tcp_kernel_bytes,
                    a.udp_kernel_bytes,
                    a.busy_poll_us as u64,
                    a.hw_timestamps as u64,
                ] {
                    row.number(n)
                }
            }
            row.number(c.delegation.is_some() as u64);
            if let Some(d) = &c.delegation {
                row.sorted(d.rights.iter().map(|r| vec![*r as u8]));
                for n in [
                    d.depth as u64,
                    d.births as u64,
                    d.retained_bytes,
                    d.templates as u64,
                    d.builds as u64,
                ] {
                    row.number(n)
                }
            }
            if let Some(front) = class_front(plan, r) {
                let (tag, surface, path, origins, wake, admission) = match front {
                    ClassFront::WireOnly {
                        surface,
                        path,
                        origins,
                        wake,
                        admission,
                    } => (1, surface, path, origins, wake, admission),
                    ClassFront::BrowserAssets {
                        surface,
                        path,
                        origins,
                        wake,
                        admission,
                    } => (2, surface, path, origins, wake, admission),
                };
                row.number(tag);
                row.text(surface);
                row.text(path);
                row.sorted(origins.iter().map(|o| Output::string(o)));
                row.number(*wake as u64);
                match admission {
                    ClassAdmission::ByHub(h) => {
                        row.number(0);
                        row.text(h)
                    }
                    ClassAdmission::ChildManaged => row.number(1),
                }
            } else {
                row.number(0)
            }
        }
        row.0
    }));
    out.sorted(manifests.iter().map(|(key, digest)| {
        let mut row = Output::default();
        row.text(key);
        row.fixed(digest);
        row.0
    }));
    hirsel_code_admission::app::distribution::permissions::encode(
        &plan.release.permissions,
        &mut out,
    );
    hirsel_code_admission::app::distribution::publication::encode(publications, &mut out);
    DeclarationDigest(hash("hirsel.app-declaration.v1", &out.0))
}

fn checked_file(
    capture: &Capture,
    path: &str,
    expected: Option<&[u8]>,
    limit: usize,
) -> Result<Vec<u8>> {
    let file = walk(&capture.resolution.workspace.root, Path::new(path))
        .map_err(|e| e.explain("App", "a file"))?;
    if file.path != Path::new(path) {
        return Err("App file alias".into());
    }
    let bytes = file
        .read_vec(limit)
        .map_err(|e| e.explain("App", "a file"))?
        .0;
    if expected.is_some_and(|e| e != bytes) {
        return Err(format!("APP-STALE: {path} changed"));
    }
    Ok(bytes)
}

impl Evaluator {
    pub fn portable(
        &mut self,
        capture: &Capture,
        selection: &Selection,
    ) -> Result<(Portable, CheckedPlan)> {
        if capture.path != capture.root().join("app.hirsel") {
            return Err("expected root app.hirsel".into());
        }
        let plan = self.check(capture, selection).map_err(|e| e.to_string())?;
        let mut verified = self.revalidate(&plan).map_err(|e| e.to_string())?;
        let portable = collect(&mut verified, &plan)?;
        Ok((portable, plan))
    }
}

fn collect(capture: &mut Capture, plan: &CheckedPlan) -> Result<Portable> {
    let mut files = Files::default();
    let mut manifests = BTreeMap::new();
    let mut libraries = BTreeMap::new();
    let mut members = BTreeMap::new();
    let mut assets = BTreeSet::new();
    let mut sdks = BTreeSet::new();
    let ws = &capture.resolution.workspace;
    let mut normalized = Manifests::new(ws.root_manifest().map_err(|e| e.to_string())?)?;
    let mut selectors = BTreeSet::new();
    let mut needed = Vec::new();
    let mut minimum = Core::minimum_base();
    let mut tools = BTreeSet::new();
    let mut edges = BTreeSet::new();
    let mut pending = Vec::new();
    checked_file(capture, "app.hirsel", Some(&capture.bytes), 4 << 20)?;
    files.add("app.hirsel", Some(&capture.bytes))?;
    for (r, _) in &plan.provenance {
        if !r.package.is_empty() {
            selectors.insert(r.package.clone());
        }
        match r.kind {
            Kind::Assets | Kind::PlaceAssets => {
                assets.insert(r.value.clone());
            }
            Kind::Bundle => {
                selectors.insert(r.value.clone());
            }
            Kind::Tool | Kind::Class | Kind::RouteTool => {
                selectors.insert(r.selector.clone());
            }
            Kind::Sdk | Kind::TemplateSdk | Kind::ProtocolSdk => {
                if !r.selector.is_empty() {
                    selectors.insert(r.selector.clone());
                }
                sdks.insert(r.value.clone());
            }
            Kind::Workdir => {
                if !files.entries.contains_key(&r.value) {
                    files.add(&r.value, None)?
                }
            }
            _ => (),
        }
    }
    if !capture.helpers().map_err(|e| e.to_string())?.is_empty() {
        selectors.insert(".".into());
    }
    for (id, m) in &ws.members {
        if selectors.contains(&selector(&m.directory)?) {
            needed.push(id.clone())
        }
    }
    let mut reached = BTreeSet::new();
    while let Some(id) = needed.pop() {
        if !reached.insert(id.clone()) {
            continue;
        }
        let m = &ws.members[&id];
        let key = selector(&m.directory)?;
        normalized.members.insert(key.clone());
        minimum = minimum.max(m.content.min_hirsel);
        m.check_pins()?;
        for (dep, edge) in m.resolution_edges() {
            let mut row = Output::default();
            row.text(&key);
            row.text(&dep.to_string());
            match edge {
                Edge::Toolchain => {
                    row.number(0);
                    tools.insert(dep.clone());
                }
                Edge::Member => {
                    row.number(1);
                    needed.push(dep.clone());
                }
                Edge::Published(tested, _) => {
                    row.number(2);
                    row.fixed(&tested.0);
                    pending.push((dep.clone(), tested));
                    if ws.members.contains_key(dep) {
                        row.number(0);
                        needed.push(dep.clone());
                    } else {
                        let actual = *capture.resolution.published.get(dep).unwrap_or(&tested);
                        row.number(1);
                        row.fixed(&actual.0);
                        pending.push((dep.clone(), actual));
                        normalized.selections.insert(dep.to_string());
                    }
                }
            }
            edges.insert(row.0);
        }
    }
    if reached.len() + capture.ceilings.len() > PACKAGE_LIMIT {
        return Err("App package count exceeds 4096".into());
    }
    for (key, _) in &capture.ceilings {
        let bytes = capture.ceiling_manifest(key)?;
        let p = format!("{key}/hirsel.hcfg");
        checked_file(capture, &p, Some(&bytes), 4 << 20)?;
        let mut unresolved = Vec::new();
        let package = capture.ceiling(key, &mut unresolved)?;
        if !unresolved.is_empty() {
            return Err("missing ceiling dependency".into());
        }
        use hirsel_config_schema::{Config, Limits, pkg_v1 as cfg};
        let cfg =
            cfg::Package::read(&bytes, Limits::default()).map_err(|e| e.render(None, &bytes))?;
        for (_, dep) in cfg.dependencies {
            match dep {
                cfg::Dependency::Published {
                    package,
                    major,
                    root,
                    ..
                } => pending.push((
                    Id {
                        name: package,
                        major,
                    },
                    Root::parse(&root).ok_or("invalid ceiling root")?,
                )),
                cfg::Dependency::Toolchain { package, major, .. } => {
                    tools.insert(Id {
                        name: package,
                        major,
                    });
                }
                _ => return Err("invalid template dependency".into()),
            }
        }
        let bytes = normalized.manifest(&bytes)?;
        manifests.insert(key.clone(), Sha256::digest(&bytes).into());
        files.add(&p, Some(&bytes))?;
        let mut row = Output::default();
        row.text(key);
        row.text(&package.id);
        row.number(3);
        edges.insert(row.0);
    }
    while let Some((id, root)) = pending.pop() {
        if libraries.contains_key(&root) {
            continue;
        }
        if reached.len() + capture.ceilings.len() + libraries.len() >= PACKAGE_LIMIT {
            return Err("App package count exceeds 4096".into());
        }
        let library = if let Some(lib) = capture.resolution.libraries.get(&root) {
            lib.clone()
        } else {
            match capture
                .resolution
                .store
                .cache
                .read(root)
                .map_err(|e| e.to_string())?
            {
                Entry::Present(lib) => lib,
                _ => return Err(format!("missing App library {root}")),
            }
        };
        if library.content.id != id || Root::of(&library.encoded) != root {
            return Err("wrong App library identity".into());
        }
        for (dep, pin) in library.content.edges() {
            if let Some(pin) = pin {
                pending.push((dep.clone(), pin));
                if let Some(actual) = capture.resolution.published.get(&dep) {
                    normalized.selections.insert(dep.to_string());
                    pending.push((dep, *actual));
                }
            } else {
                tools.insert(dep);
            }
        }
        libraries.insert(root, library.encoded.to_vec());
    }
    let root_manifest = ws.root_manifest().map_err(|e| e.to_string())?;
    checked_file(capture, "hirsel.hcfg", Some(root_manifest), 4 << 20)?;
    let root_bytes = normalized.manifest(root_manifest)?;
    files.add("hirsel.hcfg", Some(&root_bytes))?;
    for id in &reached {
        let m = &ws.members[id];
        let key = selector(&m.directory)?;
        if key != "." {
            let p = format!("{key}/hirsel.hcfg");
            let bytes = ws
                .member_manifest(m)
                .ok_or("missing captured App manifest")?;
            checked_file(capture, &p, Some(bytes), 4 << 20)?;
            let bytes = normalized.manifest(bytes)?;
            manifests.insert(key, Sha256::digest(&bytes).into());
            files.add(&p, Some(&bytes))?;
        } else {
            manifests.insert(key, Sha256::digest(&root_bytes).into());
        }
        let mut add = |path: &str, bytes: &[u8]| -> Result<()> {
            let p = selector(&m.directory.join(path))?;
            checked_file(capture, &p, Some(bytes), bytes.len())?;
            files.add(&p, Some(bytes))
        };
        for (p, s) in &m.content.files {
            add(p, &s.bytes)?
        }
        for (p, s) in &m.content.assets {
            add(p, s)?
        }
        for f in m.content.foreign.values() {
            match &f.code {
                ForeignCode::Wasm { module, .. } => add(&module.path, &module.bytes)?,
                ForeignCode::Native { archives, .. } => {
                    for row in archives.values() {
                        add(&row.path, &row.bytes)?
                    }
                }
            }
        }
    }
    for path in assets {
        if sdks
            .iter()
            .any(|d| Path::new(&path).starts_with(d) || Path::new(d).starts_with(&path))
        {
            return Err("SDK output overlaps App assets".into());
        }
        if !files.entries.contains_key(&path) {
            files.add(&path, None)?;
        }
        for (p, s) in capture.assets(&path)? {
            let bytes = checked_file(capture, &p, None, 256 << 20)?;
            if crate::app::inventory::digest(&bytes) != s.digest {
                return Err("APP-STALE: asset changed".into());
            }
            files.add(&p, Some(&bytes))?;
        }
    }
    let mut packages = BTreeMap::new();
    for tool in toolchain_closure(&tools, |_| false) {
        let content = hirsel_pkg::installed::InstalledPackages::read(
            &tool,
            crate::installation::installed_packages,
        )
        .map_err(|e| e.to_string())?;
        packages.insert(tool.to_string(), content.inventory()?.encode()?.0.0);
    }
    let requirements = Requirements {
        language: minimum,
        compiler: minimum,
        std: crate::PackageProduct::bundled_std_digest().0,
        packages,
        protocols: BTreeSet::from(["app@1".into()]),
    };
    for id in reached {
        let key = selector(&capture.resolution.workspace.members[&id].directory)?;
        let root = if name::local(&id.name) {
            None
        } else {
            Some(capture.resolution.member_root(&id)?)
        };
        members.insert(key, root);
    }
    let publications = super::publication::collect(capture, plan, &files)?;
    let declarations = declarations(plan, &manifests, &publications);
    let mut out = Output::default();
    out.number(1);
    out.fixed(&requirements.encode());
    out.text("app.hirsel");
    out.sorted(members.iter().map(|(name, p)| {
        let mut row = Output::default();
        row.text(name);
        row.number(p.is_some() as u64);
        if let Some(p) = p {
            row.fixed(&p.0)
        }
        row.0
    }));
    out.sorted(edges.into_iter());
    files.encode(&mut out);
    out.fixed(&declarations.0);
    Ok(Portable {
        publications,
        permissions: plan.release.permissions.clone(),
        record: out.0,
        files,
        libraries,
        members,
        requirements,
        declarations,
    })
}
