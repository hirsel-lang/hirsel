//! Dependency bindings: closed aliases, the Open edge, published locators and
//! authority ceilings.
use super::*;

pub(super) fn published(
    pin: &str,
    locator: cfg::Locator,
    field: &str,
) -> Result<(Root, Option<SourceLocation>), String> {
    let root = Root::parse(pin)
        .ok_or_else(|| format!("{field}.root: expected sha256: and 64 lower-case hex digits"))?;
    let source = match locator {
        cfg::Locator::Store => None,
        cfg::Locator::Archive(path) => Some(SourceLocation::Archive(path)),
        cfg::Locator::Url(url) => {
            if !url.starts_with("https://") {
                return Err(format!("{field}.url: expected an HTTPS URL"));
            }
            Some(SourceLocation::Url(url))
        }
        cfg::Locator::Registry(url) => Some(SourceLocation::Registry(
            crate::origin::Origin::parse(&url).map_err(|e| format!("{field}.registry: {e}"))?,
        )),
        cfg::Locator::Git {
            url,
            rev,
            reference,
            dir,
        } => {
            git_url_rule(&url).map_err(|e| format!("{field}.git: {e}"))?;
            if !git_rev_rule(&rev) {
                return Err(format!(
                    "{field}.rev: {rev:?} is not a full commit id of 40 or 64 lower-case hex digits"
                ));
            }
            if reference.is_some() && url.starts_with("file://") {
                return Err(format!(
                    "{field}.ref: a file:// source names its commit, never a reference"
                ));
            }
            if let Some(reference) = &reference
                && !git_ref_rule(reference)
            {
                return Err(format!(
                    "{field}.ref: {reference:?} is not refs/heads/<name> or refs/tags/<name>"
                ));
            }
            if let Some(dir) = &dir {
                git_dir_rule(dir)
                    .map_err(|e| format!("{field}.dir: {dir:?} breaks the path rules: {e}"))?;
            }
            Some(SourceLocation::Git(GitSource {
                url,
                rev,
                reference,
                dir,
            }))
        }
    };
    Ok((root, source))
}

/// The ceiling mask of comma-separated kind names (`--allow K1,K2`). A name must be a
/// case of `pkg_v1.Capability`, the enum a manifest's `authority` list takes, so the two
/// spellings accept the same kinds.
pub fn capability_mask(names: &str) -> Result<u32, String> {
    let types = <cfg::Package as Config>::schema().types();
    let Some(hirsel_data::Body::Sum(cases)) = types
        .iter()
        .find(|nominal| nominal.name == "Capability")
        .map(|nominal| &nominal.body)
    else {
        unreachable!("pkg_v1 declares Capability as a sum")
    };
    let mut mask = 0;
    for name in names.split(',') {
        let bit = cases
            .iter()
            .any(|case| case.name == name)
            .then(|| crate::grant::kind(name))
            .flatten()
            .map(|kind| 1u32 << kind)
            .ok_or_else(|| format!("{name:?} is not a capability kind"))?;
        if mask & bit != 0 {
            return Err(format!("names {name} twice"));
        }
        mask |= bit;
    }
    Ok(mask)
}

pub(super) fn ceiling(kinds: &[cfg::Capability], field: &str) -> Result<u32, String> {
    use cfg::Capability as C;
    use hirsel_core_ids::launch::GrantKind as G;
    let mut mask = 0;
    for kind in kinds {
        let tag = match kind {
            C::Dir => G::Dir,
            C::Net => G::Net,
            C::Clock => G::Clock,
            C::Random => G::Random,
            C::Stdout => G::Stdout,
            C::Stderr => G::Stderr,
            C::Stdin => G::Stdin,
            C::Env => G::Env,
            C::Process => G::Process,
            C::Tasks => G::Tasks,
            C::Args => G::Args,
            C::Secret => G::Secret,
            C::Foreign => G::Foreign,
            C::Exec => G::Exec,
            C::Cred => G::Cred,
            C::Loader => G::Loader,
            C::Compiler => G::Compiler,
            C::Hub => G::Hub,
            C::ChildCall => G::ChildCall,
            C::Places => G::Places,
            C::Seed => G::Seed,
            C::Cores => G::Cores,
            C::Handover => G::Handover,
            C::Telemetry => G::Telemetry,
        };
        let bit = 1u32 << tag as u8;
        if mask & bit != 0 {
            return Err(format!("{field}.authority: names {kind:?} twice"));
        }
        mask |= bit;
    }
    Ok(mask)
}

/// Direct package aliases before workspace inheritance.
/// A driver's `Open` alias is not a closed binding and is not among them.
pub fn direct_dependencies(
    rows: Vec<(String, cfg::Dependency)>,
) -> Result<BTreeMap<String, Dependency>, String> {
    dependencies(rows, "dependencies", true, false, Some(&mut None))
}

/// The closed bindings of `rows`. `open` receives a package's one `Open`
/// alias; where it is `None` (workspace and test dependencies) `Open` is refused.
pub(super) fn dependencies(
    rows: Vec<(String, cfg::Dependency)>,
    container: &str,
    allow_inherited: bool,
    tolerant: bool,
    mut open: Option<&mut Option<String>>,
) -> Result<BTreeMap<String, Dependency>, String> {
    let mut closed = BTreeMap::new();
    for (alias, binding) in rows {
        let field = format!("{container}.{alias}");
        check_alias(&alias, &field)?;
        let binding = match (binding, open.as_deref_mut()) {
            (cfg::Dependency::Open, None) => {
                return Err(format!(
                    "{field}: Open is a driver's client and is declared only in a package's dependencies"
                ));
            }
            (cfg::Dependency::Open, Some(Some(earlier))) => {
                return Err(format!(
                    "{field}: a driver declares exactly one Open dependency; {earlier} is already Open"
                ));
            }
            (cfg::Dependency::Open, Some(slot)) => {
                *slot = Some(alias);
                continue;
            }
            (binding, _) => binding,
        };
        let (alias, dep) = closed_dependency(alias, binding, field, allow_inherited, tolerant)?;
        closed.insert(alias, dep);
    }
    Ok(closed)
}

fn check_alias(alias: &str, field: &str) -> Result<(), String> {
    if alias == "core" {
        return Err(format!(
            "{field}: core@1 is bound in every package and is not declared"
        ));
    }
    if !names::alias(alias) {
        let mut error =
            format!("{field}: {alias:?} is not an alias: [a-z][a-z0-9_]* with at most 64 bytes");
        if let Some(fixed) = names::underscore_spelling(alias, names::alias) {
            error.push_str(&format!(
                "; dependency aliases do not allow `-`; use `{fixed}`"
            ));
        }
        return Err(error);
    }
    Ok(())
}

fn closed_dependency(
    alias: String,
    binding: cfg::Dependency,
    field: String,
    allow_inherited: bool,
    tolerant: bool,
) -> Result<(String, Dependency), String> {
    let dep = match binding {
        cfg::Dependency::Open => return Err(format!("{field}: Open is not a closed binding")),
        cfg::Dependency::Inherit if allow_inherited => Dependency::Inherited,
        cfg::Dependency::Inherit => {
            return Err(format!("{field}: workspace dependencies cannot inherit"));
        }
        cfg::Dependency::Toolchain {
            package,
            major,
            authority,
        } => {
            if !authority.is_empty() {
                return Err(format!(
                    "{field}.authority: a toolchain binding takes no authority"
                ));
            }
            if package != alias {
                if let Some(fixed) = names::underscore_spelling(&package, |fixed| {
                    fixed == alias
                        && (tolerant || crate::package_content::toolchain_major(fixed).is_some())
                }) {
                    return Err(format!(
                        "{field}.package: {package:?} does not match its alias; {}",
                        dashed_package_name(&fixed)
                    ));
                }
                return Err(format!(
                    "{field}: toolchain package {package} is bound only as {package}"
                ));
            }
            match crate::package_content::toolchain_major(&alias) {
                Some(supplied) if major != supplied => {
                    return Err(format!(
                        "{field}: the toolchain has {alias}@{supplied}, not {alias}@{major}"
                    ));
                }
                None if !tolerant => {
                    return Err(format!("{field}: {alias:?} is not a toolchain package"));
                }
                _ => Dependency::Toolchain(Id {
                    name: package,
                    major,
                }),
            }
        }
        cfg::Dependency::Path {
            package,
            major,
            path,
            authority,
        } => {
            if !names::any(&package) {
                return Err(package_name_refusal(
                    &format!("{field}.package"),
                    &package,
                    "a scoped or local name",
                    |fixed| names::scoped(fixed) || names::local(fixed) || fixed == alias,
                ));
            }
            if names::identifier(&package) && package != alias {
                return Err(format!(
                    "{field}: {package} is a toolchain package's name, bound only as {package}"
                ));
            }
            Dependency::Member(
                Id {
                    name: package,
                    major,
                },
                path,
                ceiling(&authority, &field)?,
            )
        }
        cfg::Dependency::Published {
            package,
            major,
            root,
            locator,
            authority,
        } => {
            if !names::scoped(&package) {
                return Err(package_name_refusal(
                    &format!("{field}.package"),
                    &package,
                    "a scoped name",
                    names::scoped,
                ));
            }
            let (root, source) = published(&root, locator, &field)?;
            Dependency::Published(
                Id {
                    name: package,
                    major,
                },
                root,
                source,
                ceiling(&authority, &field)?,
            )
        }
    };
    Ok((alias, dep))
}
