use super::*;
use hirsel_pkg::package_lock::{NAME, TEST_NAME, encode_named};
use hirsel_pkg::package_manifest::{Dependency, SourceLocation, name};
use hirsel_pkg::package_store::Transport;
use hirsel_pkg::package_workspace::Workspace;
use hirsel_pkg_registry::package_lock::make_rows;
use hirsel_pkg_registry::package_resolve::Resolution;
use hirsel_pkg_registry::package_sources::PackageSources;

pub(super) fn prepare(
    state: &Tree,
    source: &Tree,
    stock: bool,
    scratch: &Path,
) -> Result<(Tree, Value)> {
    let consumer = state.sub("consumer");
    let checks = package(&consumer)?;
    let subject = package(source)?;
    if source.0.contains_key(ORIGIN) || consumer.0.contains_key(ORIGIN) {
        return Err("Select only the supplier package and a separate consumer.".into());
    }
    for path in subject
        .sources
        .keys()
        .chain(subject.test_sources.keys())
        .chain(&subject.assets)
    {
        source.bytes(path)?;
    }
    if checks.id == subject.id || !checks.foreign.is_empty() || !subject.foreign.is_empty() {
        return Err("Use a distinct consumer and pure packages without foreign modules.".into());
    }
    for p in [&subject, &checks] {
        if p.tests.as_ref().is_some_and(|t| {
            !t.grants.is_empty() || t.runs.iter().any(|(_, run)| run.grant_change.is_some())
        }) {
            return Err("Source review requires tests without additional grants.".into());
        }
    }
    if !checks.dependencies.contains_key("subject")
        || checks.test_dependencies.contains_key("subject")
    {
        return Err("The consumer must keep its subject dependency.".into());
    }
    for (alias, dep) in checks.dependencies.iter().chain(&checks.test_dependencies) {
        if alias == "subject" {
            if !matches!(dep,Dependency::Member(id,_,0)|Dependency::Published(id,_,_,0) if *id==subject.id)
            {
                return Err("The consumer must bind subject with its recorded identity and empty authority.".into());
            }
        } else if !matches!(
            dep,
            Dependency::Toolchain(_) | Dependency::Published(_, _, _, 0)
        ) {
            return Err("Use a pinned observer dependency with empty authority.".into());
        }
    }
    if subject
        .dependencies
        .values()
        .chain(subject.test_dependencies.values())
        .any(|d| {
            !matches!(
                d,
                Dependency::Toolchain(_) | Dependency::Published(_, _, _, 0)
            )
        })
    {
        return Err("The source requests additional authority or another workspace member.".into());
    }
    let store =
        PackageSources::with_transport(Some(scratch.join("packages")), Transport::offline())?;
    let mut next = workspace(state.clone(), source, &consumer)?;
    let mut binding = json!({"kind":"member","id":subject.id.to_string()});
    next.0.remove("stock.hpkg");
    next.replace("packages", &Tree::default());
    next.0.remove(NAME);
    next.0.remove(TEST_NAME);
    if stock
        && name::scoped(&subject.id.name)
        && subject
            .min_hirsel
            .is_some_and(|v| v >= hirsel_pkg::package_content::encoding_first_reader())
    {
        let path = scratch.join("release");
        source.write(&path)?;
        let ws = Workspace::discover_pack(&path)?.ok_or("Missing supplier manifest.")?;
        let mut resolution = Resolution::resolve_pack(ws, store.clone(), true, &subject.id)?;
        let (bytes, archive) = resolution.make_archive(&subject.id)?;
        store.cache.install(&archive)?;
        let locator = SourceLocation::Archive("../stock.hpkg".into());
        let form = edit::Form::Published(archive.head, Some(&locator));
        next.put(
            "consumer/hirsel.hcfg",
            edit::binding(
                consumer.bytes(MANIFEST)?,
                edit::Table::Package,
                "subject",
                &subject.id,
                &form,
                Some(0),
                false,
            )?,
        );
        next.put(MANIFEST, "pkg_v1.Workspace(members: [\"consumer\"])\n");
        next.put("stock.hpkg", bytes.to_vec());
        binding =
            json!({"kind":"published","id":subject.id.to_string(),"root":archive.head.to_string()});
    }
    let dir = scratch.join("work");
    next.write(&dir)?;
    let discover =
        || Workspace::discover_for(&dir, false)?.ok_or_else(|| Failure::from("Missing workspace."));
    let prod = Resolution::resolve(discover()?, store.clone(), true)?;
    let production = encode_named(&make_rows(&prod), NAME);
    next.put(NAME, production.clone());
    let tests = if prod.workspace.declares_test_dependencies() {
        let test = Resolution::resolve_tests(discover()?, store, true)?;
        let lock = encode_named(&make_rows(&test), TEST_NAME);
        next.put(TEST_NAME, lock.clone());
        lock
    } else {
        production.clone()
    };
    Ok((
        next,
        json!({"binding":binding,"production":production,"tests":tests,"subject_authority":[]}),
    ))
}
