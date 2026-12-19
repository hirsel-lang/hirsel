use hirsel_core_driver::reachability::authority::card::Cards;
use hirsel_core_driver::{CheckRequest, Driver};
use hirsel_pkg::package_content::{Id, Root};
use hirsel_pkg_registry::package_resolve::Resolution;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

type Failure = Box<dyn std::error::Error>;

#[derive(Default)]
pub(crate) struct Checked {
    pub(crate) cards: Cards,
    pub(crate) authority: Vec<String>,
    pub(crate) authority_violations:
        Vec<hirsel_core_driver::reachability::authority::AuthorityViolation>,
}

#[derive(Debug)]
pub struct PackageCheckError {
    pub id: Id,
    pub diagnostics: Vec<hirsel_envelope::Diagnostic>,
}

impl std::fmt::Display for PackageCheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} does not check", self.id)
    }
}

impl std::error::Error for PackageCheckError {}

pub(crate) fn surface(error: Failure, out: &mut dyn std::io::Write) -> Failure {
    if let Some(failure) = error.downcast_ref::<PackageCheckError>() {
        for rendered in failure
            .diagnostics
            .iter()
            .filter_map(|d| d.rendered.as_ref())
        {
            let _ = out.write_all(rendered.as_bytes());
        }
    }
    error
}

fn check_key(
    compiler: hirsel_core_ids::CompilerIdentity,
    request: &CheckRequest,
    verified: &BTreeMap<hirsel_core_ids::PackageId, Root>,
) -> std::io::Result<Option<hirsel_core_ids::ContentHash>> {
    let mut packages = Vec::new();
    for package in &request.inputs.packages {
        let published = verified.get(&package.package).is_some_and(|root| {
            package.namespace.as_ref().and_then(|ns| ns.root)
                == Some(hirsel_core_ids::ContentHash(root.0))
        });
        let mut sources = Vec::new();
        for source in &package.sources {
            let Some(captured) = &source.captured else {
                return Ok(None);
            };
            sources.push((
                source,
                source.name(request.manifest.as_deref())?,
                captured.test,
                (!published || captured.test)
                    .then(|| hirsel_core_ids::ContentHash::of_bytes(&captured.bytes)),
            ));
        }
        packages.push((
            &package.package,
            &package.dependencies,
            &package.namespace,
            package.toolchain,
            sources,
        ));
    }
    let inputs = hirsel_core_driver::encode(&(
        compiler.0,
        &request.inputs.core,
        &request.entry,
        packages,
        hirsel_core_driver::request_record::Limits::current(),
    ))?;
    Ok(Some(hirsel_core_ids::ContentHash::of_parts(
        "hirsel.package-authority.v3",
        [&inputs[..]],
    )))
}

#[derive(Serialize, Deserialize)]
struct Authority {
    cards: Cards,
    facts: hirsel_core_driver::reachability::authority::Facts,
}

pub(crate) fn check(
    compiler: hirsel_core_ids::CompilerIdentity,
    resolved: &Resolution,
    selected: Option<&Id>,
) -> Result<Checked, Failure> {
    check_with_libraries(
        compiler,
        resolved,
        selected,
        resolved.workspace.library_root(),
        true,
    )
}

pub(crate) fn check_with_libraries(
    compiler: hirsel_core_ids::CompilerIdentity,
    resolved: &Resolution,
    selected: Option<&Id>,
    libraries: Option<&Path>,
    include_tests: bool,
) -> Result<Checked, Failure> {
    let mut checked = Checked::default();
    let mut driver = Driver::for_package_check(compiler);
    let cache = if resolved.store.content().is_none() {
        driver = driver.with_diagnostic_paths(
            hirsel_core_driver::diagnostics::DiagnosticPaths::from_env(false)?,
        );
        let store = hirsel_config_schema::user_config::compiler_store()?;
        Some((hirsel_core_driver::Store::cas(&store)?, store))
    } else {
        None
    };
    let verified = resolved
        .published
        .iter()
        .filter(|(id, root)| {
            !resolved.workspace.members.contains_key(*id) && resolved.libraries.contains_key(*root)
        })
        .map(|(id, root)| (id.compiler_id(), *root))
        .collect();
    for (id, member) in &resolved.workspace.members {
        if member.supplied() || selected.is_some_and(|selected| selected != id) {
            continue;
        }
        let app = resolved.package_dir(id, include_tests, || {
            if cache.is_some() {
                hirsel_core_driver::installation::installed_packages()
            } else {
                Ok(None)
            }
        })?;
        let mut request = CheckRequest::from_app(
            app,
            libraries,
            cache
                .as_ref()
                .map_or(Path::new(""), |(_, path)| path.as_path()),
        )?;
        request.inputs.normalise(request.manifest.as_deref());
        let key = if let Some((cache, _)) = &cache {
            check_key(compiler, &request, &verified)?.map(|key| (cache, key))
        } else {
            None
        };
        if let Some((cache, key)) = key
            && let Some(bytes) = cache.get(key)?
            && let Some(authority) = hirsel_core_driver::decode::<Authority>(&bytes)
        {
            let result = hirsel_core_driver::reachability::authority::enforce(
                &authority.facts,
                &request.inputs,
            );
            if !matches!(result, Ok(false)) {
                if let Err(error) = result {
                    if let Some(violations) = error
                        .get_ref()
                        .and_then(|e| {
                            e.downcast_ref::<hirsel_core_driver::reachability::authority::AuthorityViolations>()
                        })
                    {
                        checked.authority_violations.extend(violations.0.clone());
                    }
                    let error = error.to_string();
                    if !checked.authority.contains(&error) {
                        checked.authority.push(error);
                    }
                }
                hirsel_pkg::package_store::trace_work(
                    || serde_json::json!({"authority_cache_hits": 1}),
                );
                for (id, card) in authority.cards {
                    checked.cards.entry(id).or_default().merge(&card);
                }
                continue;
            }
        }
        hirsel_pkg::package_store::trace_work(|| serde_json::json!({"authority_checks": 1}));
        let product = driver.check_for_authority(request)?;
        if !product.accepted() {
            let diagnostics = product.all_machine_diagnostics()?;
            return Err(Box::new(PackageCheckError {
                id: id.clone(),
                diagnostics,
            }));
        }
        if let Some((cache, key)) = key {
            cache.put_keyed(
                key,
                &hirsel_core_driver::encode(&(
                    product.authority_cards(),
                    product.authority_facts(),
                ))?,
            )?;
        }
        if let Some(error) = product.authority_refusal()
            && !checked.authority.iter().any(|existing| existing == error)
        {
            checked.authority.push(error.to_owned());
        }
        checked
            .authority_violations
            .extend(product.authority_violations().iter().cloned());
        for (id, card) in product.authority_cards() {
            checked.cards.entry(id.clone()).or_default().merge(card);
        }
    }
    Ok(checked)
}

pub(crate) mod registry;
