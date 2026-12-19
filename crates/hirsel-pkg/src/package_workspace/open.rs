//! Open target resolution (DRV-2): bind each selecting application to its
//! driver's one `Open` alias, separately per application.
//!
//! The resolver reads only the parsed manifests and the closed alias graph,
//! so the result is the same whatever order the packages were discovered in.
//! It refuses before checking: a selection of a package that is not a driver,
//! a driver that is missing, a driver that selects, self-binding, a driver
//! named by an ordinary dependency anywhere in the graph, and a driver whose
//! closed edges already bind its client.
//!
//! A toolchain or published driver need not be a package of the resolution:
//! the installed drivers supply it, and a resolved package of the same
//! identity, such as a toolchain package built from source, is preferred.
use super::*;
use crate::package_content::Content;
use crate::package_content::DriverContent;
use crate::package_manifest::{Callable, DriverEntry, DriverSelection, DriverTarget};
use hirsel_core_ids::DefPath;
use hirsel_core_layout::driver_abi::inventory::Call;

/// One selecting application's resolved driver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenTarget {
    /// The selecting application, bound as the driver's client.
    pub client: Id,
    pub driver: Id,
    /// The driver's `Open` alias that names the client in its sources.
    pub alias: String,
    /// The authority ceiling of the driver's code: the selection's row in
    /// the dependency authority check of the driver's package.
    pub ceiling: u32,
}

/// One package as the resolver reads it: its identity, its Open alias, its
/// driver selection and its closed aliases after inherited declarations are
/// expanded.
#[derive(Clone)]
pub struct OpenInput<'a> {
    pub id: &'a Id,
    pub open_alias: Option<&'a str>,
    pub driver: Option<&'a DriverSelection>,
    pub aliases: Vec<(&'a str, &'a Id)>,
}

impl<'a> OpenInput<'a> {
    /// A package read from its manifest, such as a workspace member.
    pub fn manifest(package: &'a Package, aliases: &'a BTreeMap<String, Id>) -> Self {
        Self {
            id: &package.id,
            open_alias: package.open_alias.as_deref(),
            driver: package.driver.as_ref(),
            aliases: aliases.iter().map(|(a, id)| (a.as_str(), id)).collect(),
        }
    }

    /// An installed release read from its canonical content. A driver
    /// selection is a program setting outside content, so it selects none.
    pub fn content(content: &'a Content) -> Self {
        Self {
            id: &content.id,
            open_alias: content.extension.open_alias(),
            driver: None,
            aliases: (content.bindings.iter())
                .map(|(a, (id, _))| (a.as_str(), id))
                .collect(),
        }
    }
}

/// Resolve every driver selection among `packages`. A toolchain or published
/// selection that no package of `packages` holds resolves among `installed`.
/// The map is keyed by the selecting application; packages that select no
/// driver are absent.
pub fn resolve_open_targets<'a>(
    packages: impl IntoIterator<Item = OpenInput<'a>>,
    installed: impl IntoIterator<Item = OpenInput<'a>>,
) -> Result<BTreeMap<Id, OpenTarget>, String> {
    // Key by identity first, so every check below runs in one canonical order.
    let mut by_id: BTreeMap<&Id, OpenInput<'a>> = BTreeMap::new();
    for input in packages {
        let id = input.id;
        if by_id.insert(id, input).is_some() {
            return Err(format!("{id}: two packages of this identity are resolved"));
        }
    }
    let mut supplied: BTreeMap<&Id, OpenInput<'a>> = BTreeMap::new();
    for input in installed {
        let id = input.id;
        if by_id.contains_key(id) {
            continue;
        }
        if input.open_alias.is_none() {
            return Err(format!(
                "{id}: installed as a driver, but declares no Open dependency"
            ));
        }
        if supplied.insert(id, input).is_some() {
            return Err(format!("{id}: two installed drivers of this identity"));
        }
    }
    let driver_of = |id: &Id| {
        by_id
            .get(id)
            .or_else(|| supplied.get(id))
            .filter(|input| input.open_alias.is_some())
    };
    for (id, input) in &by_id {
        for &(alias, bound) in &input.aliases {
            if let Some(driver) = driver_of(bound) {
                return Err(format!(
                    "{id}: dependencies.{alias}: {bound} is a driver (its client is {}); select it with program.driver",
                    driver.open_alias.unwrap_or_default()
                ));
            }
        }
    }
    let mut targets = BTreeMap::new();
    for (id, input) in &by_id {
        let Some(selection) = input.driver else {
            continue;
        };
        let selected = selection.target.id();
        if selected == *id {
            return Err(format!(
                "{id}: program.driver: a package cannot select itself"
            ));
        }
        // A workspace path selection names a package of this resolution.
        let found = match &selection.target {
            DriverTarget::Member(..) => by_id.get(selected),
            DriverTarget::Toolchain(_) | DriverTarget::Published(..) => {
                by_id.get(selected).or_else(|| supplied.get(selected))
            }
        };
        let driver = found.ok_or_else(|| match &selection.target {
            DriverTarget::Member(..) => {
                format!("{id}: program.driver: {selected} is not among the resolved packages")
            }
            _ => format!(
                "{id}: program.driver: {selected} is neither resolved nor an installed driver"
            ),
        })?;
        let alias = driver.open_alias.map(str::to_owned).ok_or_else(|| {
            format!(
                "{id}: program.driver: {selected} declares no Open dependency and is not a driver"
            )
        })?;
        if let Some((closed, _)) = driver.aliases.iter().find(|(_, bound)| *bound == *id) {
            return Err(format!(
                "{id}: program.driver: {selected} already binds {id} as {closed}; its Open alias {alias} would bind it twice"
            ));
        }
        targets.insert(
            (*id).clone(),
            OpenTarget {
                client: (*id).clone(),
                driver: selected.clone(),
                alias,
                ceiling: selection.ceiling,
            },
        );
    }
    Ok(targets)
}

impl Workspace {
    /// Resolve the driver every member selects, with `installed` supplying
    /// toolchain and published drivers that are not members. A workspace path
    /// selection must reach the selected member's directory.
    pub fn open_targets<'a>(
        &'a self,
        installed: impl IntoIterator<Item = OpenInput<'a>>,
    ) -> Result<BTreeMap<Id, OpenTarget>, String> {
        self.resolve_selections(None, installed)
    }

    /// The driver `client` selects, if any. Only that member's selection is
    /// resolved, so `installed` need hold only its driver; every member still
    /// counts for the refusals that read the whole graph.
    pub fn open_target<'a>(
        &'a self,
        client: &Id,
        installed: impl IntoIterator<Item = OpenInput<'a>>,
    ) -> Result<Option<OpenTarget>, String> {
        Ok(self
            .resolve_selections(Some(client), installed)?
            .remove(client))
    }

    /// What the selected `client` gives a driver's host to call, each a
    /// manifest label and the paths its name may resolve to (DRV-2): the
    /// client's own Public and Host exports, and, for the driver bound to it by
    /// `open`, that driver's exports and the producer and protocol references
    /// it names under its Open alias. The driver is read from its content, so a workspace member and an
    /// installed or published driver are held to the same functions. A
    /// client selector `alias.f` is `f` of the client's root module; `alias.m.f` is
    /// `f` of module `m`, or of the root module's `m`.
    pub fn host_functions(
        &self,
        client: &Member,
        open: Option<(&OpenTarget, &Content)>,
    ) -> Vec<(String, Vec<DefPath>)> {
        fn exports<'a>(
            label: String,
            callables: &'a BTreeMap<String, Callable>,
        ) -> impl Iterator<Item = (String, Vec<DefPath>)> + 'a {
            (callables.iter()).map(move |(key, callable)| {
                (
                    format!("{label}: program.exports.{key}"),
                    vec![callable.path.clone()],
                )
            })
        }
        let label = |member: &Member| member.manifest_path.display().to_string();
        let mut rows: Vec<_> = exports(label(client), &client.package.callables).collect();
        let Some((open, driver)) =
            open.and_then(|(open, content)| Some((open, content.extension.driver.as_ref()?)))
        else {
            return rows;
        };
        let driver_label = self.driver_label(open);
        rows.extend(exports(driver_label.clone(), &driver.callables));
        let selector = |field: String, parts: &[String]| {
            format!("{driver_label}: {field} {}.{}", open.alias, parts.join("."))
        };
        if let DriverEntry::Hosted {
            produce: Some(parts),
            ..
        } = &driver.entry
        {
            rows.push((
                selector("program.entry: produce".into(), parts),
                client_function(open, parts),
            ));
        }
        for (key, parts) in driver.protocol.iter().flat_map(|p| &p.references) {
            rows.push((
                selector(format!("program.protocol.references.{key}"), parts),
                client_function(open, parts),
            ));
        }
        rows
    }

    fn driver_label(&self, open: &OpenTarget) -> String {
        (self.members.get(&open.driver)).map_or_else(
            || open.driver.to_string(),
            |m| m.manifest_path.display().to_string(),
        )
    }

    /// The driver `open` binds, as the selected client's check reads it
    /// (DRV-3, DRV-4): its entry choice, its exports and the client functions
    /// its producer and protocol references may resolve to, under the same
    /// resolution as [`Self::host_functions`].
    pub fn driver_program(
        &self,
        open: &OpenTarget,
        driver: &DriverContent,
    ) -> hirsel_core_ids::package_input::DriverProgram {
        use hirsel_core_ids::package_input::DriverProgramEntry;
        let role = |call| {
            (driver.callables.iter())
                .filter(move |(_, c)| c.call == call)
                .map(|(key, c)| (key.clone(), c.path.clone()))
                .collect()
        };
        hirsel_core_ids::package_input::DriverProgram {
            label: self.driver_label(open),
            entry: match &driver.entry {
                DriverEntry::Process => DriverProgramEntry::Process,
                DriverEntry::ExportsOnly => DriverProgramEntry::ExportsOnly,
                DriverEntry::Hosted { key, produce } => DriverProgramEntry::Hosted {
                    key: key.clone(),
                    produce: produce.as_deref().map(|parts| client_function(open, parts)),
                },
            },
            host: role(Call::Host),
            public: role(Call::Public),
            references: (driver.protocol.iter().flat_map(|p| &p.references))
                .map(|(key, parts)| (key.clone(), client_function(open, parts)))
                .collect(),
            provider_root: None,
        }
    }

    /// Add the author's closed example client of the member `driver` for this
    /// check only (DRV-2): the standalone package at `example` must select
    /// `driver` with a toolchain or path `program.driver`, so the check binds
    /// the driver's Open alias to it. The caller checks the returned example
    /// and never locks, packs or grants it; the driver's own content is unchanged.
    pub fn add_closed_example(&mut self, example: &Path, driver: &Id) -> Result<Id, String> {
        let shown = example.display();
        let Some(driver_member) = self
            .members
            .get(driver)
            .filter(|m| m.package.open_alias.is_some())
        else {
            return Err(format!(
                "--closed-example {shown}: {driver} declares no Open dependency and is not a driver"
            ));
        };
        let driver_dir_id = driver_member.directory_id;
        let driver_dir = self.directory.join(&driver_member.directory);
        let mut found = Self::discover_for(example, true)
            .map_err(|error| format!("--closed-example {shown}: {error}"))?
            .ok_or_else(|| format!("--closed-example {shown}: no package manifest"))?;
        let held = identity(&open_directory(example).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let standalone = found.members.len() == 1
            && found
                .handle()
                .and_then(identity)
                .is_ok_and(|root| root == held);
        let Some((id, mut member)) = found.members.pop_first().filter(|_| standalone) else {
            return Err(format!(
                "--closed-example {shown}: the example is one standalone package, outside a workspace"
            ));
        };
        if member.package.open_alias.is_some() {
            return Err(format!("--closed-example {shown}: {id} is itself a driver"));
        }
        let example_dir = std::path::absolute(found.directory.join(&member.directory))
            .map_err(|e| e.to_string())?;
        match member
            .package
            .driver
            .as_ref()
            .map(|selection| &selection.target)
        {
            Some(DriverTarget::Toolchain(selected)) if selected == driver => {}
            Some(DriverTarget::Member(selected, path)) if selected == driver => {
                if !closed_example_reaches_driver(&example_dir, path, &driver_dir, driver_dir_id) {
                    return Err(format!(
                        "--closed-example {shown}: {id}: program.driver: {path} does not point to {driver}"
                    ));
                }
            }
            _ => {
                return Err(format!(
                    "--closed-example {shown}: {id} must select {driver} with program.driver: Toolchain(...) or Path(...)"
                ));
            }
        }
        if self.members.contains_key(&id) {
            return Err(format!(
                "--closed-example {shown}: {id} is already resolved"
            ));
        }
        member.directory = example_dir;
        member.closed_example = true;
        self.members.insert(id.clone(), member);
        Ok(id)
    }

    fn resolve_selections<'a>(
        &'a self,
        only: Option<&Id>,
        installed: impl IntoIterator<Item = OpenInput<'a>>,
    ) -> Result<BTreeMap<Id, OpenTarget>, String> {
        let considered = |id: &Id| only.is_none_or(|client| client == id);
        for (id, member) in &self.members {
            let Some(selection) = member.package.driver.as_ref().filter(|_| considered(id)) else {
                continue;
            };
            let DriverTarget::Member(selected, path) = &selection.target else {
                continue;
            };
            let target = self.members.get(selected).ok_or_else(|| {
                format!(
                    "{}: program.driver: {selected} is not a member of the workspace",
                    member.manifest_path.display()
                )
            })?;
            let matches = if member.closed_example {
                let driver_dir = self.directory.join(&target.directory);
                closed_example_reaches_driver(
                    &member.directory,
                    path,
                    &driver_dir,
                    target.directory_id,
                )
            } else if self.root.is_none() {
                supplied::relative(&member.directory, path).as_ref() == Some(&target.directory)
            } else {
                let from = member
                    .directory
                    .strip_prefix(&self.directory)
                    .unwrap_or(&member.directory);
                let reached = walk(&self.root, &from.join(path))
                    .ok()
                    .and_then(|entry| identity(&entry.directory().ok()?).ok());
                reached.is_some() && reached == target.directory_id
            };
            if !matches {
                return Err(format!(
                    "{}: program.driver: {path} is not {selected} ({id} selects it)",
                    member.manifest_path.display()
                ));
            }
        }
        resolve_open_targets(
            self.members.iter().map(|(id, member)| {
                let mut input = OpenInput::manifest(&member.package, &member.aliases);
                if !considered(id) {
                    input.driver = None;
                }
                input
            }),
            installed,
        )
    }
}

/// The client functions a driver selector `alias.f` or `alias.m.f` may
/// resolve to, in resolution order: `f` of the client's root module; `f` of
/// module `m`, or of the root module's `m`.
fn client_function(open: &OpenTarget, parts: &[String]) -> Vec<DefPath> {
    let id = &open.client;
    let root = id.name.rsplit('/').next().unwrap_or(&id.name);
    let (function, modules) = parts.split_last().expect("a selector names a function");
    let path = |module: String| DefPath::from_full(&format!("{id}/{module}/{function}"));
    let candidates = if modules.is_empty() {
        vec![path(root.to_owned())]
    } else {
        let modules = modules.join("/");
        vec![path(modules.clone()), path(format!("{root}/{modules}"))]
    };
    candidates.into_iter().flatten().collect()
}

fn closed_example_reaches_driver(
    example_dir: &Path,
    path: &str,
    driver_dir: &Path,
    driver_dir_id: Option<FileId>,
) -> bool {
    if Path::new(path).is_absolute() {
        return false;
    }
    let Ok(example_canonical) = std::fs::canonicalize(example_dir) else {
        return false;
    };
    let Ok(driver_canonical) = std::fs::canonicalize(driver_dir) else {
        return false;
    };
    let Ok(target_canonical) = std::fs::canonicalize(example_canonical.join(path)) else {
        return false;
    };
    let target_id = open_directory(&target_canonical)
        .ok()
        .and_then(|dir| identity(&dir).ok());
    target_canonical == driver_canonical && target_id.is_some() && target_id == driver_dir_id
}
