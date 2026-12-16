//! Package inspection over the check product and the native reach walk.
pub(crate) mod driver;

use hirsel_cli_args::{CompilerOption as Opt, Request};
use hirsel_core_driver::CheckProduct;
use hirsel_core_driver::diagnostics::interface::{Interface, unfiltered_interface};
use hirsel_core_driver::prelude::*;
use hirsel_core_ids::{DefPath, PackageId};
use hirsel_core_resolve::{DefinitionId, DefinitionKind};
use std::collections::{BTreeMap, BTreeSet};
use std::io;

enum Query {
    Interface,
    Driver,
    Foreign(DefPath, hirsel_core_driver::foreign_header::Print),
    Dependents(String),
    Unused,
}

pub(crate) struct Inspection {
    query: Query,
    scope: Vec<hirsel_pkg::package_dir::PackageDir>,
    transitive: bool,
    library: bool,
    module: Option<String>,
    filter: Option<String>,
    pub(crate) source_library: Option<&'static str>,
    /// The driver `--driver` reads, captured from the request (driver::select).
    selection: std::cell::OnceCell<driver::Selection>,
}

impl Inspection {
    pub(crate) fn read(invocation: &mut Request<Opt>) -> Result<Self, String> {
        use Opt::*;
        let mut queries = Vec::new();
        let mut transitive = false;
        let mut library = false;
        let mut module = None;
        let mut filter = None;
        let mut source_library = None;
        for option in invocation.options.extract_if(.., |option| {
            matches!(
                option,
                Interface
                    | InspectDriver
                    | ForeignHeader(..)
                    | ForeignAbi(..)
                    | Dependents(..)
                    | Unused
                    | Transitive
                    | InspectLibrary
                    | InspectStd
                    | InspectCore
                    | InspectModule(..)
                    | InspectFilter(..)
            )
        }) {
            match option {
                Interface => queries.push(Query::Interface),
                InspectDriver => queries.push(Query::Driver),
                ForeignHeader(ref value) | ForeignAbi(ref value) => {
                    let path = DefPath::from_full(value)
                        .ok_or_else(|| format!("invalid foreign module path {value:?}"))?;
                    let print = if matches!(option, ForeignAbi(_)) {
                        hirsel_core_driver::foreign_header::Print::Abi
                    } else {
                        hirsel_core_driver::foreign_header::Print::Header
                    };
                    queries.push(Query::Foreign(path, print));
                }
                Dependents(value) => queries.push(Query::Dependents(value)),
                Unused => queries.push(Query::Unused),
                Transitive => transitive = true,
                InspectLibrary => library = true,
                InspectStd | InspectCore => {
                    let name = if option == InspectStd { "std" } else { "core" };
                    if source_library.replace(name).is_some() {
                        return Err("inspect takes one library selector: --core or --std".into());
                    }
                }
                InspectModule(value) => {
                    if module.replace(value).is_some() {
                        return Err("inspect takes at most one --module".into());
                    }
                }
                InspectFilter(value) => {
                    if filter.replace(value).is_some() {
                        return Err("inspect takes at most one --filter".into());
                    }
                }
                _ => unreachable!("only inspect options are extracted"),
            }
        }
        let query = match queries.len() {
            0 => Query::Interface,
            1 => queries.pop().unwrap(),
            _ => return Err("inspect takes at most one of --interface, --driver, --foreign-header, --foreign-abi, --dependents or --unused".into()),
        };
        let json = invocation.options.iter().any(|id| *id == Json);
        if json && !matches!(query, Query::Interface | Query::Driver) {
            return Err("inspect --json requires --interface or --driver".into());
        }
        if module.is_some() && !matches!(query, Query::Interface) {
            return Err("inspect --module requires --interface".into());
        }
        if filter.is_some() && !matches!(query, Query::Interface) {
            return Err("inspect --filter requires --interface".into());
        }
        if transitive && !matches!(query, Query::Dependents(_)) {
            return Err("--transitive requires --dependents".into());
        }
        if library && !matches!(query, Query::Unused) {
            return Err("--library requires --unused".into());
        }
        if let Some(name) = source_library
            && invocation.positional.is_some()
        {
            return Err(format!(
                "inspect --{name} selects its sources through --libraries"
            ));
        }
        if let Some(name) = source_library
            && matches!(query, Query::Driver)
        {
            return Err(format!(
                "inspect --driver requires a program package; --{name} selects a library"
            ));
        }
        if source_library.is_some() && matches!(query, Query::Foreign(..)) {
            return Err(
                "inspect --foreign-header and --foreign-abi require a package with a foreign manifest".into(),
            );
        }
        if source_library.is_none()
            && !matches!(query, Query::Foreign(..))
            && invocation.positional.is_none()
        {
            if matches!(query, Query::Interface | Query::Driver)
                && std::path::Path::new(hirsel_pkg::package_dir::MANIFEST).is_file()
            {
                invocation.positional = Some(".".into());
            } else {
                return Err(
                    "inspect requires a package directory, archive, dependency name, --core or --std"
                        .into(),
                );
            }
        }
        Ok(Self {
            query,
            scope: Vec::new(),
            transitive,
            library,
            module,
            filter,
            source_library,
            selection: std::cell::OnceCell::new(),
        })
    }

    pub(crate) fn capture(
        &mut self,
        resolved: &hirsel_pkg_registry::package_resolve::Resolution,
        selected: &hirsel_pkg::package_content::Id,
    ) -> io::Result<()> {
        if matches!(self.query, Query::Dependents(_)) {
            for id in resolved
                .workspace
                .members
                .keys()
                .filter(|id| *id != selected)
            {
                self.scope.push(resolved.package_dir(
                    id,
                    true,
                    hirsel_core_driver::installation::installed_packages,
                )?);
            }
        }
        Ok(())
    }

    pub(crate) fn includes_tests(&self) -> bool {
        !matches!(
            self.query,
            Query::Interface | Query::Driver | Query::Foreign(..)
        )
    }

    /// Whether this is `inspect --driver`, which reads the selected driver
    /// instead of the package's declarations.
    pub(crate) fn driver(&self) -> bool {
        matches!(self.query, Query::Driver)
    }

    pub(crate) fn foreign_module(
        &self,
    ) -> Option<(&DefPath, hirsel_core_driver::foreign_header::Print)> {
        match &self.query {
            Query::Foreign(path, print) => Some((path, *print)),
            _ => None,
        }
    }

    pub(crate) fn write(
        self,
        product: &CheckProduct,
        store: &std::path::Path,
        libraries: Option<&std::path::Path>,
        owner: Option<&PackageId>,
        entry: Option<&DefPath>,
        minimum: Option<hirsel_core_ids::hirsel_version::Core>,
        json: bool,
    ) -> io::Result<()> {
        if let Some(selection) = self.selection.get() {
            return driver::answer(selection, product, json);
        }
        hirsel_core_ids::published::catch_io(|| {
            let package = entry.map_or_else(
                || hirsel_core_driver::package(self.source_library.unwrap_or("std")),
                |path| path.0.package.clone(),
            );
            let package = owner.cloned().unwrap_or(package);
            if matches!(self.query, Query::Interface) {
                return write_interface(
                    unfiltered_interface(product, package)?,
                    self.module.as_deref(),
                    self.filter.as_deref(),
                    minimum,
                    json,
                );
            }
            let graph = Definitions::new(product, package);
            let paths = match self.query {
                Query::Dependents(name) => {
                    let definition = graph.resolve(&name)?;
                    let mut users = hirsel_compiler::workspace::Dependents::<String>::default();
                    let mut driver = hirsel_core_driver::Driver::new(product.compiler);
                    let mut meter = hirsel_core_driver::Meter::new(false);
                    for app in self.scope {
                        let id = app.package.package.clone();
                        let name = format!("{}@{}", id.name, id.version);
                        let request =
                            hirsel_core_driver::CheckRequest::from_app(app, libraries, store)?;
                        let checked = driver.check(request, &mut meter).map_err(|error| {
                            io::Error::other(format!(
                                "Incomplete dependents scope at {name}: {error}"
                            ))
                        })?;
                        if !checked.accepted() {
                            let reason = checked
                                .machine_diagnostics()?
                                .into_iter()
                                .next()
                                .map(|d| d.message)
                                .unwrap_or_else(|| "check incomplete".into());
                            return Err(io::Error::other(format!(
                                "Incomplete dependents scope at {name}: {reason}"
                            )));
                        }
                        for (caller, callee) in hirsel_core_driver::analysis::reads(&checked, &id) {
                            users.record(caller.to_string(), callee.to_string());
                        }
                    }
                    for (caller, callee) in
                        hirsel_core_driver::analysis::reads(product, &graph.package)
                    {
                        users.record(caller.to_string(), callee.to_string());
                    }
                    let name = product.index.definition_path(definition).to_string();
                    for path in users.search(name, self.transitive, || Ok::<_, io::Error>(()))? {
                        println!("{path}");
                    }
                    return Ok(());
                }
                Query::Unused => graph.unused(entry, self.library),
                Query::Interface | Query::Driver | Query::Foreign(..) => unreachable!(),
            };
            for path in paths {
                println!("{path}");
            }
            Ok(())
        })
    }
}

struct Definitions<'a> {
    product: &'a CheckProduct,
    package: PackageId,
    names: BTreeMap<DefPath, DefinitionId>,
}

impl<'a> Definitions<'a> {
    fn new(product: &'a CheckProduct, package: PackageId) -> Self {
        let names = product
            .index
            .definitions()
            .map(|(id, _)| (product.index.definition_path(id), id))
            .collect();
        Self {
            product,
            package,
            names,
        }
    }

    fn resolve(&self, name: &str) -> io::Result<DefinitionId> {
        use crate::definition_path;
        let refused = || definition_path::refusal(name, self.names.keys().cloned());
        if name.contains('@') {
            return definition_path::parse(name)
                .and_then(|path| self.names.get(&path).copied())
                .ok_or_else(refused);
        }
        let matches = |path: &&DefPath| {
            path.0.package == self.package
                && (!name.contains('/') && path.0.name == name
                    || path
                        .0
                        .modules
                        .iter()
                        .chain([&path.0.name])
                        .map(String::as_str)
                        .eq(name.split('/')))
        };
        let mut found = self.names.keys().filter(matches);
        let path = found.next().ok_or_else(refused)?;
        if found.next().is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("ambiguous definition: {name}; use its full path"),
            ));
        }
        Ok(self.names[path])
    }

    fn reads(&self, id: DefinitionId) -> impl Iterator<Item = DefinitionId> + '_ {
        self.product.definition_reads(id)
    }

    fn own_paths(&self, mut selected: impl FnMut(DefinitionId) -> bool) -> Vec<DefPath> {
        self.names
            .iter()
            .filter(|(path, id)| path.0.package == self.package && selected(**id))
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn unused(&self, entry: Option<&DefPath>, library: bool) -> Vec<DefPath> {
        let main = entry
            .and_then(|path| self.names.get(path))
            .copied()
            .filter(|&id| self.product.index.get(id).kind == DefinitionKind::Function);
        let mut roots = Vec::new();
        if library || main.is_none() {
            roots.extend(self.names.iter().filter_map(|(path, &id)| {
                (path.0.package == self.package
                    && self.product.index.get(id).visibility.is_public())
                .then_some(id)
            }));
        } else {
            roots.extend(main);
            roots.extend(
                self.product
                    .tests()
                    .filter(|path| path.0.package == self.package)
                    .filter_map(|path| self.names.get(path).copied()),
            );
        }
        let used = walk(roots, |id| self.reads(id));
        self.own_paths(|id| !used.contains(&id))
    }
}

fn walk<I: IntoIterator<Item = DefinitionId>>(
    roots: impl IntoIterator<Item = DefinitionId>,
    mut edges: impl FnMut(DefinitionId) -> I,
) -> BTreeSet<DefinitionId> {
    let mut pending: Vec<_> = roots.into_iter().collect();
    let mut visited = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if visited.insert(id) {
            pending.extend(edges(id));
        }
    }
    visited
}

fn write_interface(
    mut interface: Interface<'_>,
    module: Option<&str>,
    filter: Option<&str>,
    minimum: Option<hirsel_core_ids::hirsel_version::Core>,
    json: bool,
) -> io::Result<()> {
    use hirsel_core_ids::encoding::{encode_fixed, write_fixed_vec};
    let minimum = minimum.map(|v| v.to_string());
    let mut facts = encode_fixed(&(
        json,
        &interface.package.name,
        &interface.package.version,
        module,
        filter,
        &minimum,
        interface.modules.len(),
    ))?;
    for m in &interface.modules {
        write_fixed_vec(&mut facts, &(&m.path, &m.doc, m.items.len()))?;
        for item in &m.items {
            write_fixed_vec(
                &mut facts,
                &(&item.definition, &item.name, item.signature, &item.doc),
            )?;
        }
    }
    let bytes = hirsel_core_eval::validate::run_program(
        "hirsel.interface-view.v1",
        include_bytes!(concat!("../interface-view.", "ir")),
        include_bytes!(concat!("../interface-view.", "digest")),
        facts,
    )
    .map_err(io::Error::other)?;
    let (status, data) = bytes.split_first().expect("interface view status");
    if *status != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            std::str::from_utf8(data)
                .map_err(io::Error::other)?
                .to_owned(),
        ));
    }
    if json {
        let mut mask = data.iter();
        interface.modules.retain_mut(|m| {
            let selected = mask.next().unwrap();
            m.items.retain(|_| *mask.next().unwrap() != 0);
            *selected != 0
        });
        let mut env = hirsel_cli_output::Envelope::read("inspect");
        let mut result = serde_json::to_value(&interface)?;
        if let Some(minimum) = minimum {
            result["min_hirsel"] = minimum.into();
        }
        env.set_result(result);
        env.render(true);
    } else {
        print!("{}", std::str::from_utf8(data).map_err(io::Error::other)?);
    }
    Ok(())
}
