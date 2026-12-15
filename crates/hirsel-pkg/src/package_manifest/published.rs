//! APP-8: the manifest-only reader for a class template that only Published classes reference.
use super::name::Version;
use super::{Dependency, Manifest, dependencies, identity, package_document};
use crate::package_content::Id;
use hirsel_config_schema::{Config, pkg_v1 as cfg};
use hirsel_core_ids::hirsel_version::Core;
use std::collections::BTreeMap;
use std::path::Path;

/// APP-8: a class template that only Published classes reference. Its code
/// comes from a publication, so its manifest lists no sources; it supplies the
/// template's identity, exact package roots and grant ceiling. Every other
/// package keeps the ordinary reader, which refuses a source-free manifest.
pub struct PublishedTemplate {
    pub id: Id,
    pub version: Version,
    pub min_hirsel: Option<Core>,
    /// `program.grants`: the ceiling each published child is reviewed against.
    pub grants: Vec<cfg::Grant>,
    /// Each alias binds a published root or a toolchain package.
    pub dependencies: BTreeMap<String, Dependency>,
}

impl Manifest {
    /// Read `bytes` as a manifest-only [`PublishedTemplate`].
    pub fn published_template(bytes: &[u8], path: &Path) -> Result<PublishedTemplate, String> {
        let at = |e: String| format!("{}: {e}", path.display());
        let running = crate::installed::running_version().map_err(|e| at(e.to_string()))?;
        if let Some((_, refusal)) = Self::minimum_refusal(bytes, path, running) {
            return Err(refusal);
        }
        let mut workspace = false;
        let document =
            package_document(bytes, &mut workspace).map_err(|r| r.render(Some(path), bytes))?;
        if workspace {
            return Err(at("a Published-only template is a package manifest".into()));
        }
        let package = cfg::Package::from_value(&document.value).expect("package schema");
        published_template(package).map_err(at)
    }
}

fn published_template(package: cfg::Package) -> Result<PublishedTemplate, String> {
    let program = package.program.unwrap_or(cfg::Program {
        sizing: None,
        module: None,
        function: None,
        grants: None,
        exports: None,
        driver: None,
        entry: None,
        protocol: None,
    });
    for (field, present) in [
        ("sources", !package.sources.is_empty()),
        ("toolchain", package.toolchain.is_some()),
        ("selections", package.selections.is_some()),
        ("stated_loops", package.stated_loops.is_some()),
        ("comptime", package.comptime.is_some()),
        ("assets", package.assets.is_some()),
        ("compute_exports", package.compute_exports.is_some()),
        ("compute_state", package.compute_state.is_some()),
        ("compute", package.compute.is_some()),
        ("guest_archives", package.guest_archives.is_some()),
        ("build", package.build.is_some()),
        ("place", package.place.is_some()),
        ("tests", package.tests.is_some()),
        ("foreign", package.foreign.is_some()),
        ("schemas", package.schemas.is_some()),
        ("bounds", package.bounds.is_some()),
        ("provider_inputs", package.provider_inputs.is_some()),
        ("provider", package.provider.is_some()),
        ("provider_operations", package.provider_operations.is_some()),
        ("program.sizing", program.sizing.is_some()),
        ("program.module", program.module.is_some()),
        ("program.function", program.function.is_some()),
        ("program.exports", program.exports.is_some()),
        ("program.driver", program.driver.is_some()),
        ("program.entry", program.entry.is_some()),
        ("program.protocol", program.protocol.is_some()),
    ] {
        if present {
            return Err(format!(
                "{field}: a Published-only template is manifest-only; its code comes from the publication"
            ));
        }
    }
    let grants = program
        .grants
        .ok_or("program.grants: a Published-only template declares its grant ceiling")?;
    crate::package_dir::grants::decode(grants.iter().cloned())
        .map_err(|e| format!("program.grants: {e}"))?;
    let (id, version, min_hirsel) = identity(package.name, &package.version, &package.min_hirsel)?;
    let mut open = None;
    let dependencies = dependencies(
        package.dependencies,
        "dependencies",
        true,
        false,
        Some(&mut open),
    )?;
    let closed = dependencies
        .iter()
        .find(|(_, d)| !matches!(d, Dependency::Published(..) | Dependency::Toolchain(_)))
        .map(|(alias, _)| alias);
    if let Some(alias) = open.as_ref().or(closed) {
        return Err(format!(
            "dependencies.{alias}: a Published-only template binds only published roots and toolchain packages"
        ));
    }
    Ok(PublishedTemplate {
        id,
        version,
        min_hirsel,
        grants,
        dependencies,
    })
}
