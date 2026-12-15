use crate::package_content::{Id, PathTree, Root, symbol_prefix, target_name};
use crate::package_dir::{module_path, path_rule};
use hirsel_config_schema::{Config, pkg_v1 as cfg};
use hirsel_core_ids::Sha256Digest;
mod bindings;
mod driver;
mod foreign;
mod git;
pub mod name;
pub use bindings::{capability_mask, direct_dependencies};
use bindings::{ceiling, dependencies, published};
pub use driver::{Callable, DriverEntry, DriverProtocol, DriverSelection, DriverTarget};
pub(crate) use driver::{
    check_entry as check_driver_entry, check_protocol as check_driver_protocol,
    check_served as check_driver_served,
};
use git::git_ref_rule;
pub use git::{GitSource, git_dir_rule, git_rev_rule, git_url_rule};
use hirsel_core_ids::DefPath;
use hirsel_core_ids::hirsel_version::{Core, HirselVersion};
use hirsel_core_layout::driver_abi::inventory::Call;
use hirsel_core_layout::driver_abi::{
    ExtendedDeclarations, PackageEncoding, PackageExtensionFacts,
};
use name::{self as names, Version, dashed_package_name, package_name_refusal};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum SourceLocation {
    Archive(String),
    Url(String),
    Registry(crate::origin::Origin),
    Git(GitSource),
}

impl std::fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Archive(path) => write!(f, "archive:{path}"),
            Self::Url(url) => write!(f, "url:{url}"),
            Self::Registry(origin) => write!(f, "registry:{origin}"),
            Self::Git(git) => {
                write!(f, "{}", git.commit())?;
                match &git.dir {
                    Some(dir) => write!(f, "/{dir}"),
                    None => Ok(()),
                }
            }
        }
    }
}

#[derive(Clone)]
pub enum Dependency {
    Toolchain(Id),
    Member(Id, String, u32),
    Published(Id, Root, Option<SourceLocation>, u32),
    Inherited,
}

#[derive(Clone)]
pub struct Archive {
    pub file: String,
    pub pin: Sha256Digest,
    pub system: Vec<String>,
}

#[derive(Clone)]
pub enum Code {
    Native {
        thread: hirsel_core_ids::ForeignThread,
        archives: BTreeMap<String, Archive>,
    },
    Wasm {
        binding: hirsel_core_ids::WasmBinding,
        module: Archive,
        imports: BTreeMap<String, Vec<String>>,
    },
}

#[derive(Clone)]
pub struct Foreign {
    pub symbols: String,
    pub code: Code,
}

#[derive(Clone)]
pub struct Package {
    pub id: Id,
    pub version: Version,
    pub min_hirsel: Option<Core>,
    pub description: Option<String>,
    pub topics: Option<Vec<String>>,
    pub stated_loops: bool,
    pub comptime: hirsel_core_ids::ComptimeEnvelope,
    pub inherit_charge: bool,
    pub assets: Vec<String>,
    pub sources: BTreeMap<String, Vec<String>>,
    pub test_sources: BTreeMap<String, Vec<String>>,
    pub refusal_cases: Vec<String>,
    pub dependencies: BTreeMap<String, Dependency>,
    pub test_dependencies: BTreeMap<String, Dependency>,
    pub entry: DefPath,
    pub compute_exports: Vec<DefPath>,
    pub compute_state: Option<DefPath>,
    pub guest_archives: BTreeMap<String, String>,
    pub exports: BTreeMap<String, hirsel_core_resolve::ProgramExport>,
    /// The `Public` and `Host` exports by key: a driver's exports, or an
    /// application's own Public callables.
    pub callables: BTreeMap<String, Callable>,
    pub tests: Option<cfg::Tests>,
    pub program: Option<cfg::Program>,
    pub launch: ManifestLaunch,
    pub foreign: BTreeMap<Vec<String>, Foreign>,
    pub schemas: BTreeMap<String, DefPath>,
    /// A driver's one `Open` dependency alias: its client, bound per selecting
    /// application and never in `dependencies`.
    pub open_alias: Option<String>,
    /// `program.driver`: the driver this application selects. Program
    /// settings, outside canonical library content and its encoding.
    pub driver: Option<DriverSelection>,
    /// A driver's one entry choice, `Process` when `program.entry` is absent.
    /// `None` exactly when the package is not a driver.
    pub driver_entry: Option<DriverEntry>,
    /// A driver's host protocol, when it serves one.
    pub driver_protocol: Option<DriverProtocol>,
    /// Field bounds and provider inputs and operations, in canonical order.
    pub declarations: ExtendedDeclarations,
    /// What the package declares that decides its encoding.
    pub extension_facts: PackageExtensionFacts,
    /// The one content encoding the package's declarations require.
    pub encoding: PackageEncoding,
}

impl Package {
    pub fn source_mode(&self, file: &str) -> hirsel_core_syntax::ParseMode {
        match self.sources.get(file) {
            Some(module) if self.foreign.contains_key(module) => {
                hirsel_core_syntax::ParseMode::Foreign
            }
            _ => hirsel_core_syntax::ParseMode::Source,
        }
    }

    /// What this package's canonical library content carries beyond encoding 7:
    /// a driver's Open alias, entry and exports, and the header declarations.
    /// The driver selection is program settings and stays out, as are an
    /// application's own Public callables.
    pub fn content_extension(&self) -> crate::package_content::ContentExtension {
        crate::package_content::ContentExtension {
            driver: self.open_alias.as_ref().map(|open_alias| {
                crate::package_content::DriverContent {
                    open_alias: open_alias.clone(),
                    entry: (self.driver_entry.clone()).expect("a driver chooses an entry"),
                    protocol: self.driver_protocol.clone(),
                    callables: self.callables.clone(),
                }
            }),
            declarations: self.declarations.clone(),
        }
    }

    /// Admit a declared content encoding version for this package: version 7
    /// with a driver, bounds or provider declarations, and version 8 without
    /// any, are both refused.
    pub fn admit_encoding(&self, version: u64) -> Result<PackageEncoding, String> {
        self.extension_facts
            .admit(version)
            .map_err(|error| format!("{}: {error}", self.id))
    }
}

pub struct Workspace {
    pub members: Vec<String>,
    pub charge: Option<String>,
    pub dependencies: BTreeMap<String, Dependency>,
}

pub type Selections = BTreeMap<Id, (Root, Option<SourceLocation>)>;

pub struct Manifest {
    pub toolchain: Option<cfg::ToolchainPin>,
    pub selections: Option<Selections>,
    pub package: Option<Package>,
    pub workspace: Option<Workspace>,
}

/// Settings declared by the selected package, outside its content identity.
mod launch;
mod published;
pub use launch::ManifestLaunch;
pub use published::PublishedTemplate;

/// Decode a package manifest, a `pkg_v1.Package` or `pkg_v1.Workspace` root,
/// with its validation rules; `is_workspace` reports which root it is. Every
/// manifest read goes through here, so this installs the rules' engine.
pub fn package_document(
    bytes: &[u8],
    is_workspace: &mut bool,
) -> Result<hirsel_config_schema::Document<'static>, hirsel_config_schema::Report> {
    hirsel_core_eval::validate::install();
    hirsel_data::decode_with_root(
        bytes,
        &[cfg::Package::schema(), cfg::Workspace::schema()],
        hirsel_config_schema::Limits {
            diagnostics: hirsel_config_schema::Limits::default().collection,
            ..hirsel_config_schema::Limits::default()
        },
        &mut |s| *is_workspace = s.root() == "Workspace",
    )
}

impl Manifest {
    pub fn parse(bytes: &[u8], path: &Path) -> Result<Self, String> {
        Self::classify(bytes, path).1
    }

    pub fn parse_tolerant(bytes: &[u8], path: &Path) -> Result<Self, String> {
        Self::classify_tolerant(bytes, path).1
    }

    pub fn classify(bytes: &[u8], path: &Path) -> (bool, Result<Self, String>) {
        match crate::installed::running_version() {
            Ok(running) => Self::classify_with(bytes, path, running, false),
            Err(error) => (false, Err(format!("{}: {error}", path.display()))),
        }
    }

    pub fn classify_tolerant(bytes: &[u8], path: &Path) -> (bool, Result<Self, String>) {
        match crate::installed::running_version() {
            Ok(running) => Self::classify_with(bytes, path, running, true),
            Err(error) => (false, Err(format!("{}: {error}", path.display()))),
        }
    }

    pub(crate) fn classify_as(
        bytes: &[u8],
        path: &Path,
        running: &HirselVersion,
    ) -> (bool, Result<Self, String>) {
        Self::classify_with(bytes, path, running, false)
    }

    pub(crate) fn minimum_refusal(
        bytes: &[u8],
        path: &Path,
        running: &HirselVersion,
    ) -> Option<(bool, String)> {
        let (workspace, [minimum, name, version]) =
            hirsel_config_schema::pre_read_min_hirsel(bytes)?;
        let minimum = Core::parse(minimum.as_deref()?)?;
        if running.satisfies(minimum) {
            return None;
        }
        let id = match (name, version.as_deref().and_then(Version::parse)) {
            (Some(name), Some(version)) => format!("{name}@{}", version.major),
            (Some(name), None) => name,
            (None, _) => "this package".into(),
        };
        Some((
            workspace,
            format!(
                "{}: min_hirsel: {id} requires Hirsel {minimum} or later; this is Hirsel {running}\n  {}",
                path.display(),
                hirsel_core_ids::hirsel_version::minimum_remedy(),
            ),
        ))
    }

    fn classify_with(
        bytes: &[u8],
        path: &Path,
        running: &HirselVersion,
        tolerant: bool,
    ) -> (bool, Result<Self, String>) {
        if let Some((workspace, refusal)) = Self::minimum_refusal(bytes, path, running) {
            return (workspace, Err(refusal));
        }
        let mut workspace = false;
        let document = match package_document(bytes, &mut workspace) {
            Ok(document) => document,
            Err(report) => return (workspace, Err(report.render(Some(path), bytes))),
        };
        let result = (|| {
            if workspace {
                let root = cfg::Workspace::from_value(&document.value).expect("workspace schema");
                if root
                    .root_package
                    .as_ref()
                    .is_some_and(|p| p.toolchain.is_some())
                {
                    return Err("root_package.toolchain: declare toolchain on the workspace".into());
                }
                if root
                    .root_package
                    .as_ref()
                    .is_some_and(|p| p.selections.is_some())
                {
                    return Err(
                        "root_package.selections: declare selections on the workspace".into(),
                    );
                }
                let mut dirs = BTreeSet::new();
                for member in &root.members {
                    path_rule(member, "").map_err(|e| {
                        format!("workspace.members: {member:?} breaks the path rules: {e}")
                    })?;
                    if !dirs.insert(member) {
                        return Err(format!("workspace.members: {member:?} is listed twice"));
                    }
                }
                let charge = match root.charge {
                    Some(cfg::Charge::WorkspaceCharge) => {
                        return Err("a workspace cannot inherit its own charge policy".into());
                    }
                    Some(cfg::Charge::ChargeV1) => Some("charge-v1".into()),
                    None => None,
                };
                Ok(Self {
                    toolchain: root.toolchain,
                    workspace: Some(Workspace {
                        members: root.members,
                        charge,
                        dependencies: dependencies(
                            root.dependencies.unwrap_or_default(),
                            "workspace.dependencies",
                            false,
                            tolerant,
                            None,
                        )?,
                    }),
                    selections: root.selections.map(selections).transpose()?,
                    package: root
                        .root_package
                        .map(|pkg| Self::package(pkg, tolerant))
                        .transpose()?,
                })
            } else {
                let mut pkg = cfg::Package::from_value(&document.value).expect("package schema");
                Ok(Self {
                    toolchain: pkg.toolchain.take(),
                    selections: pkg.selections.take().map(selections).transpose()?,
                    package: Some(Self::package(pkg, tolerant)?),
                    workspace: None,
                })
            }
        })();
        (
            workspace,
            result.map_err(|e| format!("{}: {e}", path.display())),
        )
    }

    fn package(mut package: cfg::Package, tolerant: bool) -> Result<Package, String> {
        let comptime = package.comptime_envelope();
        let (id, version, min_hirsel) =
            identity(package.name, &package.version, &package.min_hirsel)?;
        let inherit_charge = package.charge == cfg::Charge::WorkspaceCharge;
        let mut open_alias = None;
        let dependencies = dependencies(
            package.dependencies,
            "dependencies",
            true,
            tolerant,
            Some(&mut open_alias),
        )?;
        let mut launch = ManifestLaunch::read(package.build, package.place, package.compute)?;
        let mut program = package.program;
        let driver = program
            .as_mut()
            .and_then(|program| program.driver.take())
            .map(|binding| driver::selection(binding, tolerant))
            .transpose()?;
        if open_alias.is_some() {
            // A driver is selected by its client and never selects a driver or
            // requests grants itself.
            if driver.is_some() {
                return Err("program.driver: an open package cannot select a driver".into());
            }
            if program.as_ref().is_some_and(|p| p.grants.is_some()) {
                return Err("program.grants: a driver declares no grants; the selecting application's program.grants is the only request".into());
            }
        }
        if let Some(sizing) = program.as_ref().and_then(|p| p.sizing.as_deref()) {
            let parts = module_path(sizing)
                .filter(|parts| parts.len() >= 2)
                .ok_or_else(|| {
                    format!(
                        "program.sizing: {sizing:?} must name a package-local module and function"
                    )
                })?;
            launch.sizing = DefPath::from_full(&format!("{id}/{}", parts.join("/")));
        }
        let module = program
            .as_ref()
            .and_then(|p| p.module.as_deref())
            .unwrap_or("main");
        let function = program
            .as_ref()
            .and_then(|p| p.function.as_deref())
            .unwrap_or("main");
        let modules = module_path(module)
            .ok_or_else(|| format!("program.module: {module:?} is not a module path"))?;
        if module_path(function).is_none_or(|parts| parts.len() != 1) {
            return Err(format!(
                "program.function: {function:?} is not an identifier"
            ));
        }
        let entry = DefPath::from_full(&format!("{id}/{}/{function}", modules.join("/"))).unwrap();
        let compute_exports = package
            .compute_exports
            .unwrap_or_default()
            .into_iter()
            .map(|entry| {
                let parts = module_path(&entry).filter(|parts| parts.len() >= 2).ok_or_else(|| {
                    format!("compute_exports: {entry:?} must name a package-local module and function")
                })?;
                Ok(DefPath::from_full(&format!("{id}/{}", parts.join("/"))).unwrap())
            })
            .collect::<Result<_, String>>()?;
        let compute_state = package
            .compute_state
            .map(|state| {
                let parts = module_path(&state)
                    .filter(|parts| parts.len() >= 2)
                    .ok_or_else(|| {
                        format!(
                            "compute_state: {state:?} must name a package-local module and type"
                        )
                    })?;
                Ok::<_, String>(DefPath::from_full(&format!("{id}/{}", parts.join("/"))).unwrap())
            })
            .transpose()?;
        let mut exports = BTreeMap::new();
        let mut callables = BTreeMap::new();
        for (name, export) in program
            .iter()
            .flat_map(|program| program.exports.iter().flatten())
        {
            let field = format!("program.exports.{name}");
            if name.is_empty() || name == "main" {
                return Err(format!("{field}: invalid export name {name:?}"));
            }
            let module = export.module.as_deref().unwrap_or("main");
            let modules = module_path(module)
                .ok_or_else(|| format!("{field}.module: {module:?} is not a module path"))?;
            let function = &export.function;
            if module_path(function).is_none_or(|parts| parts.len() != 1) {
                return Err(format!(
                    "{field}.function: {function:?} is not an identifier"
                ));
            }
            let path =
                DefPath::from_full(&format!("{id}/{}/{function}", modules.join("/"))).unwrap();
            let role = match export.role {
                cfg::Role::Replay => hirsel_core_resolve::ProgramExportRole::Replay,
                cfg::Role::Publish => hirsel_core_resolve::ProgramExportRole::Publish,
                cfg::Role::Public => {
                    callables.insert(
                        name.clone(),
                        driver::callable(Call::Public, path, open_alias.as_deref(), &field)?,
                    );
                    continue;
                }
                cfg::Role::Host => {
                    callables.insert(
                        name.clone(),
                        driver::callable(Call::Host, path, open_alias.as_deref(), &field)?,
                    );
                    continue;
                }
            };
            exports.insert(
                name.clone(),
                hirsel_core_resolve::ProgramExport { path, role },
            );
        }
        let driver_entry = driver::entry(program.as_ref(), open_alias.as_deref(), &callables)?;
        let driver_protocol =
            driver::protocol(program.as_ref(), open_alias.as_deref(), &|alias| {
                dependencies.contains_key(alias)
            })?;
        if package.sources.is_empty() {
            return Err("sources: a package lists at least one source".into());
        }
        let sources = source_paths(package.sources, "sources")?;
        let mut tests = package.tests.take();
        let test_dependencies = crate::package_manifest::dependencies(
            tests
                .as_mut()
                .and_then(|tests| tests.dependencies.take())
                .unwrap_or_default(),
            "tests.dependencies",
            true,
            true,
            None,
        )?;
        if let Some(alias) = test_dependencies
            .keys()
            .find(|alias| dependencies.contains_key(*alias))
        {
            return Err(format!(
                "tests.dependencies.{alias}: alias already declared in dependencies"
            ));
        }
        let test_sources = tests
            .as_mut()
            .map(|t| source_paths(std::mem::take(&mut t.sources), "tests.sources"))
            .transpose()?
            .unwrap_or_default();
        let refusal_cases = tests
            .as_mut()
            .and_then(|t| t.refusals.take())
            .unwrap_or_default();
        for path in &refusal_cases {
            path_rule(path, ".hirsel").map_err(|rule| {
                format!("tests.refusals: {path:?} breaks the path rules: {rule}")
            })?;
        }
        let mut listed = Vec::new();
        listed.extend(sources.keys().map(|p| (p.as_str(), "sources".to_owned())));
        listed.extend(
            test_sources
                .keys()
                .map(|p| (p.as_str(), "tests.sources".to_owned())),
        );
        listed.extend(
            refusal_cases
                .iter()
                .map(|p| (p.as_str(), "tests.refusals".to_owned())),
        );
        let mut schemas = BTreeMap::new();
        for (root, binding) in package.schemas.unwrap_or_default() {
            let parts = module_path(&root);
            let Some([alias, _]) = parts.as_deref() else {
                return Err(format!(
                    "schemas: {root:?} is not a qualified document root `alias.Type`"
                ));
            };
            if hirsel_config_schema::catalog()
                .iter()
                .any(|schema| schema.module() == alias.as_str())
            {
                return Err(format!(
                    "schemas.{root}: {alias} is a built-in schema module"
                ));
            }
            let parts = module_path(&binding)
                .filter(|parts| parts.len() >= 2)
                .ok_or_else(|| {
                    format!("schemas.{root}: {binding:?} must name a module and function")
                })?;
            let module = &parts[..parts.len() - 1];
            if !sources.values().any(|path| path.as_slice() == module) {
                return Err(format!(
                    "schemas.{root}: module {} is not a source module of this package",
                    module.join(".")
                ));
            }
            schemas.insert(
                root,
                DefPath::from_full(&format!("{id}/{}", parts.join("/"))).unwrap(),
            );
        }
        let mut guest_archives = BTreeMap::new();
        for (module, alias) in package.guest_archives.unwrap_or_default() {
            if !names::identifier(&module)
                || module_path(&module).is_none_or(|path| path.len() != 1)
                || !dependencies.contains_key(&alias)
            {
                return Err(format!(
                    "guest_archives: expected a module identifier and a declared dependency, found {module:?}, {alias:?}"
                ));
            }
            if sources
                .values()
                .chain(test_sources.values())
                .any(|path| path.first() == Some(&module))
                || guest_archives.insert(module.clone(), alias).is_some()
            {
                return Err(format!(
                    "guest_archives: module {module:?} is already declared"
                ));
            }
        }
        let guest_paths: Vec<_> = guest_archives
            .keys()
            .map(|module| format!("{module}.hirsel"))
            .collect();
        listed.extend(
            guest_paths
                .iter()
                .map(|path| (path.as_str(), "guest_archives".to_owned())),
        );
        let foreign_modules: BTreeMap<_, _> =
            package.foreign.unwrap_or_default().into_iter().collect();
        let foreign = foreign::modules(
            &foreign_modules,
            &sources,
            &test_sources,
            min_hirsel,
            &mut listed,
        )?;
        let declarations = driver::declarations(
            package.bounds,
            package.provider_inputs,
            package.provider,
            package.provider_operations,
            &sources,
        )?;
        let extension_facts = driver::facts(
            open_alias.as_deref(),
            open_alias.is_some() && program.is_some(),
            &declarations,
        );
        let encoding = driver::encoding(extension_facts, open_alias.as_deref())?;
        let assets = package.assets.unwrap_or_default();
        crate::package_content::asset_count(assets.len())?;
        for path in &assets {
            let suffix =
                crate::package_content::asset_path(path, min_hirsel.unwrap_or(Core::LOCAL))?;
            path_rule(path, suffix).map_err(|error| format!("bad path {path:?}: {error}"))?;
            listed.push((path, "assets".to_owned()));
        }
        listed.sort_by_cached_key(|(path, _)| (path.to_ascii_lowercase(), *path));
        let mut tree = PathTree::default();
        for (path, field) in listed {
            tree.insert(path)
                .map_err(|error| format!("{field}: {error}"))?;
        }
        Ok(Package {
            id,
            version,
            min_hirsel,
            description: package.description,
            topics: package.topics,
            comptime,
            stated_loops: package.stated_loops.unwrap_or(false),
            inherit_charge,
            sources,
            assets,
            test_sources,
            refusal_cases,
            dependencies,
            test_dependencies,
            entry,
            compute_exports,
            compute_state,
            guest_archives,
            tests,
            program: program.filter(|p| p.grants.is_some()),
            launch,
            exports,
            callables,
            foreign,
            schemas,
            open_alias,
            driver,
            driver_entry,
            driver_protocol,
            declarations,
            extension_facts,
            encoding,
        })
    }
}

/// A package record's identity, version and minimum (MIN-1).
fn identity(
    name: String,
    version: &str,
    declared: &str,
) -> Result<(Id, Version, Option<Core>), String> {
    if name == "std" {
        return Err(
            "package.name: std@1 is reserved for the toolchain and binds no published package"
                .into(),
        );
    }
    let toolchain = crate::package_content::toolchain_major(&name).is_some();
    if !(names::scoped(&name) || names::local(&name) || toolchain) {
        return Err(package_name_refusal(
            "package.name",
            &name,
            "a scoped or local name",
            |name| names::scoped(name) || names::local(name),
        ));
    }
    let version = Version::parse(version)
        .ok_or_else(|| format!("package.version: {version:?} is not MAJOR.MINOR.PATCH[-PRE]"))?;
    let min_hirsel = min_hirsel(Some(declared).filter(|text| !text.is_empty()), toolchain)?;
    let id = Id {
        name,
        major: version.major,
    };
    Ok((id, version, min_hirsel))
}

fn min_hirsel(declared: Option<&str>, toolchain: bool) -> Result<Option<Core>, String> {
    let base = Core::minimum_base();
    match (declared, toolchain) {
        (None, true) => Ok(None),
        (Some(_), true) => Err("min_hirsel: a toolchain package declares no minimum".into()),
        (None, false) => {
            let example = crate::installed::running_version()
                .map_or(base, HirselVersion::new_package_minimum);
            Err(format!(
                "min_hirsel: a package declares its minimum Hirsel, for example min_hirsel: \"{example}\""
            ))
        }
        (Some(text), false) => match Core::parse(text) {
            None => Err(format!("min_hirsel: {text:?} is not MAJOR.MINOR.PATCH")),
            Some(core) if core < base => Err(format!(
                "min_hirsel: {text:?} is below {base}, the first Hirsel that reads min_hirsel"
            )),
            Some(core) => Ok(Some(core)),
        },
    }
}

fn source_paths(
    sources: Vec<(String, String)>,
    field: &str,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    sources
        .into_iter()
        .map(|(path, module)| {
            path_rule(&path, ".hirsel")
                .map_err(|rule| format!("{field}: {path:?} breaks the path rules: {rule}"))?;
            let parts = module_path(&module)
                .ok_or_else(|| format!("{field}: {module:?} is not a module path"))?;
            Ok((path, parts))
        })
        .collect()
}

fn selected_identity(key: &str) -> Option<Id> {
    let (name, major) = key.split_once('@')?;
    let id = Id {
        name: name.into(),
        major: major.parse().ok()?,
    };
    (names::scoped(name) && id.to_string() == key).then_some(id)
}

pub fn selections(rows: Vec<(String, cfg::Selection)>) -> Result<Selections, String> {
    rows.into_iter()
        .map(|(key, selection)| {
            let id = selected_identity(&key).ok_or_else(|| {
                let mut error = format!("selections: {key:?} is not a scoped identity");
                if let Some((name, major)) = key.split_once('@')
                    && let Some(fixed) = names::underscore_spelling(name, names::scoped)
                    && let Some(id) = selected_identity(&format!("{fixed}@{major}"))
                {
                    error.push_str("; ");
                    error.push_str(&dashed_package_name(&id.to_string()));
                }
                error
            })?;
            let (root, mut source) = published(&selection.root, selection.locator, "selections")?;
            if let Some(SourceLocation::Archive(path)) = &mut source {
                *path = crate::package_workspace::archive_path(Path::new(""), path).ok_or_else(
                    || format!("selections: archive {path:?} is not inside the workspace root"),
                )?;
            }
            Ok((id, (root, source)))
        })
        .collect()
}

#[cfg(test)]
mod minimum_laws;

#[cfg(test)]
mod parse_error_tests;

#[cfg(test)]
mod driver_tests;
