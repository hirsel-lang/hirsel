use hirsel_pkg::{
    origin::Origin,
    package_content::{Id, Library, Root},
    package_workspace::Workspace,
};
use hirsel_pkg_registry::{
    package_resolve::Resolution,
    registry_select::{Finding, Registry, require_active},
};
use std::collections::{BTreeMap, BTreeSet};

type Failure = Box<dyn std::error::Error>;

pub(crate) fn unbound(
    compiler: hirsel_core_ids::CompilerIdentity,
    registry: &mut Registry,
    id: &Id,
    (root, trial): (Root, Option<Library>),
    origin: &Origin,
    ceiling: u32,
    libraries: Option<&std::path::Path>,
) -> Result<(BTreeMap<Id, Finding>, crate::package_audit::Checked), Failure> {
    let dir = tempfile::tempdir()?;
    let kinds = hirsel_core_driver::reachability::authority::card::names(ceiling);
    let manifest = format!(
        "pkg_v1.Package(name: \"local/consumer\", version: \"1.0.0\", min_hirsel: \"{}\", charge: ChargeV1, sources: [(\"main.hirsel\", \"main\")], dependencies: [(\"subject\", Published(package: {}, major: {}, root: \"{root}\", locator: Registry(\"{origin}\"), authority: [{}]))])",
        hirsel_pkg::package_content::encoding_first_reader(),
        hirsel_config_schema::quote(&id.name),
        id.major,
        kinds.join(", ")
    );
    std::fs::write(dir.path().join(hirsel_pkg::package_dir::MANIFEST), manifest)?;
    std::fs::write(
        dir.path().join("main.hirsel"),
        "pub fn main() -> Result[(), Exit] { Ok(()) }\n",
    )?;
    let workspace = Workspace::discover_for(dir.path(), true)?
        .ok_or("missing declaration check workspace")?
        .with_library_root(libraries);
    let cached = trial.into_iter().map(|lib| (root, lib)).collect();
    let res = Resolution::resolve_cached(
        workspace,
        registry.store().clone(),
        false,
        cached,
        &mut BTreeSet::new(),
    )?;
    let findings = registry.graph(&res, None)?;
    require_active(&findings)?;
    let checked = crate::package_audit::check(compiler, &res, None)?;
    Ok((findings, checked))
}

pub(crate) fn fields(f: &Finding) -> impl serde::Serialize + '_ {
    let advisories = f
        .advisories
        .iter()
        .map(|(osv, doc)| {
            (
                osv,
                doc["severity"].to_string(),
                doc["aliases"].to_string(),
                doc["modified"].to_string(),
            )
        })
        .collect::<Vec<_>>();
    (
        f.status,
        f.reason.as_ref().zip(f.message.as_ref()),
        f.trust,
        advisories,
    )
}
