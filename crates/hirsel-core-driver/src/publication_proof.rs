//! Compiler receipts for an open class publication. Resolution and both compiler
//! variants must use the launcher's sealed admission view; no store is searched here.
use crate::native::{NativeOptions, recipe_build::Publication};
use crate::{CheckProduct, CheckRequest, DefPath, Driver, Meter};
use hirsel_core_ids::PackageId;
use hirsel_pkg::package_content::{Id, Root};
use hirsel_pkg::package_lock::{self, LockSource, RowKind};
use hirsel_pkg::root_evidence::{Graph, Hash, Inputs, PinRow, PinUse, RootEvidence, Submission};
use hirsel_pkg_registry::package_resolve::Resolution;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::{io, path::Path, sync::Arc};

mod boundary;
mod capture;
#[cfg(test)]
mod tests;
pub(super) use boundary::proven as boundaries;

/// The same product that may now be published or tested, with the evidence from its
/// declarations and bodies. A cached top-level verdict cannot construct this type.
pub struct Variant {
    product: Arc<CheckProduct>,
    entry: DefPath,
    tree: Hash,
    tests: bool,
    graph: Graph,
    pins: BTreeMap<(String, Root), PinUse>,
}

impl Driver {
    /// Compare the frozen resolution's *derived* lock, then compile the exact captures
    /// whose graph is hashed. For the gate, also check its separately selected test lock.
    pub fn check_publication_variant(
        &mut self,
        tree: &Submission<'_>,
        resolution: &Resolution,
        selected: &Id,
        tests: bool,
        store: &Path,
        meter: &mut Meter,
    ) -> io::Result<Variant> {
        let workspace = &resolution.workspace;
        let member = workspace
            .members
            .get(selected)
            .ok_or_else(|| io::Error::other("publication selects no program member"))?;
        // An open publication uses the executing compiler's installed packages. A
        // build-tree --libraries override must never turn workspace source into runner.
        if workspace.library_root().is_some()
            || workspace
                .members
                .values()
                .any(|m| m.is_toolchain() || m.supplied())
            || workspace.incomplete
            || Path::new(tree.package)
                != (if member.directory.as_os_str().is_empty() {
                    Path::new(".")
                } else {
                    member.directory.as_path()
                })
        {
            return Err(io::Error::other(
                "publication selection differs from frozen program",
            ));
        }
        let test_edges = tests && workspace.declares_test_dependencies();
        if workspace.includes_test_dependencies() != test_edges {
            return Err(io::Error::other(
                "publication checked wrong dependency variant",
            ));
        }
        let lock_name = hirsel_pkg_registry::package_lock::Lock::workspace_name(workspace, tests);
        let lock = tree
            .file(lock_name)
            .ok_or_else(|| io::Error::other("missing frozen publication lock"))?;
        let rows = hirsel_pkg_registry::package_lock::make_rows(resolution);
        if package_lock::encode_named(&rows, lock_name).as_bytes() != lock {
            return Err(io::Error::other(
                "publication lock differs from frozen resolution",
            ));
        }
        let mut installed = hirsel_pkg::installed::PackageCache::default();
        let app = resolution.package_dir_cached(
            selected,
            tests,
            crate::installation::installed_packages,
            Some(&mut installed),
        )?;
        let entry = app.entry.clone();
        let mut request = CheckRequest::from_app(app, None, store)?;
        request.capture_sources()?;
        request.inputs.normalise(request.manifest.as_deref());
        let graph = capture::graph(tree, resolution, &request.inputs, &installed, tests)?;
        let inputs = request.inputs.clone();
        let mut proven = BTreeSet::new();
        let product = self
            .check_inner::<false>(
                request,
                meter,
                None,
                true,
                &[],
                None,
                crate::checked::CheckReuse::Publication(&mut proven),
            )?
            .product()?;
        if let Some(why) = product.authority_refusal() {
            return Err(io::Error::other(why.to_owned()));
        }
        let manifest = workspace
            .member_manifest(member)
            .ok_or_else(|| io::Error::other("program has no captured manifest"))?;
        if !product.accepted() {
            return Err(io::Error::other(format!(
                "publication check refused: {:?} {:?} {:?}",
                product.diagnostics, product.incomplete, product.resources
            )));
        }
        if product
            .manifest_file
            .as_ref()
            .map(|(_, bytes)| bytes.as_ref())
            != Some(manifest)
        {
            return Err(io::Error::other(
                "checked program manifest differs from frozen capture",
            ));
        }
        if !crate::reachability::authority::enforce(product.authority_facts(), &inputs)? {
            return Err(io::Error::other(
                "publication lacks dependency authority facts",
            ));
        }
        let checked: BTreeMap<_, _> = inputs
            .packages
            .iter()
            .map(|pkg| (&pkg.package, pkg))
            .collect();
        let executable: BTreeSet<_> = workspace
            .members
            .values()
            .filter(|m| {
                m.package.program.is_some()
                    || !m.package.guest_archives.is_empty()
                    || !m.package.compute_exports.is_empty()
                    || !m.package.exports.is_empty()
                    || !m.package.schemas.is_empty()
            })
            .map(|m| m.package.id.compiler_id())
            .collect();
        let closure_checked = |root: &PackageId| {
            let mut seen = BTreeSet::new();
            let mut todo = vec![root.clone()];
            while let Some(id) = todo.pop() {
                if !seen.insert(id.clone()) {
                    continue;
                }
                let Some(pkg) = checked.get(&id) else {
                    return false;
                };
                // The bundled core/std have no dependency authority card. The
                // graph binds their compiler-fixed identities, and any body
                // actually reached across this boundary still needs proof.
                if pkg.namespace.is_some()
                    && (executable.contains(&id)
                        || product
                            .authority_facts()
                            .get(&id)
                            .is_none_or(Result::is_err))
                {
                    return false;
                }
                todo.extend(pkg.dependencies.iter().cloned());
            }
            true
        };
        let mut pins = BTreeMap::new();
        for (id, row) in rows {
            let Some(root) = row.root() else { continue };
            let p = id.compiler_id();
            let clean = product.authority_cards().get(&p).is_some_and(|c| {
                c.reached.kinds == 0
                    && c.reached.provided == 0
                    && c.reached.unresolved.is_none()
                    && c.reached.contained.is_empty()
                    && c.reached.operations.is_empty()
                    && c.exports.values().all(|e| {
                        e.carried.takes | e.carried.returns == 0 && e.reached.unresolved.is_none()
                    })
            });
            let supplied = match &row.kind {
                RowKind::Published {
                    source: LockSource::Git { .. },
                    ..
                } => false,
                RowKind::Published { version, .. } => tree
                    .supplies(&id, root, version)
                    .map_err(io::Error::other)?,
                RowKind::Member { .. } => resolution.checked_member_root(&id) == Some(root),
                RowKind::Toolchain => false,
            };
            let pure = supplied
                && proven.contains(&p)
                && closure_checked(&p)
                && clean
                && product
                    .authority_facts()
                    .get(&p)
                    .is_some_and(|f| f.as_ref().is_ok_and(|w| w.is_empty()));
            pins.insert(
                (id.to_string(), root),
                if pure {
                    PinUse::SuppliedPure
                } else {
                    PinUse::NeedsApproval
                },
            );
        }
        Ok(Variant {
            product,
            entry,
            tree: tree.tree(),
            tests,
            graph,
            pins,
        })
    }
}

impl Variant {
    pub fn product(&self) -> &CheckProduct {
        &self.product
    }

    /// Publish *this* product: neither a customer recipe nor a receipt from another
    /// source of the same recipe may supply the template hash.
    pub fn publish(
        &self,
        gate: &Self,
        tree: &Submission<'_>,
        options: &NativeOptions,
        code: &crate::code_store::CodeStore,
        n_place: u64,
    ) -> io::Result<(Publication, RootEvidence)> {
        if self.tests
            || !gate.tests
            || self.tree != tree.tree()
            || self.tree != gate.tree
            || self.entry != gate.entry
            || self.product.compiler != gate.product.compiler
            || self.product.compiler != options.compiler
            || options.observed.is_none()
        {
            return Err(io::Error::other(
                "publication build and gate identities disagree",
            ));
        }
        // This producer issues receipts for child templates only. A root Hub may
        // publish a ChildCall binding through ordinary release publication, never here.
        if !options.child_calls.is_empty() {
            return Err(io::Error::other(
                "a child template cannot request ChildCall",
            ));
        }
        if gate.pins.keys().any(|key| !self.pins.contains_key(key)) {
            return Err(io::Error::other(
                "gate has an exact pin absent from root lock",
            ));
        }
        let reached = self.product.reachable_recipe(&self.entry, options)?;
        let publication = self
            .product
            .publish_release(&self.entry, &reached, options, code, n_place)
            .map_err(io::Error::other)?;
        if !publication.recipe().serve().is_some_and(|export| {
            matches!(
                export.role,
                hirsel_core_ir::release_recipe::Role::Serve(
                    hirsel_core_ir::release_recipe::Serve::Place(_)
                )
            )
        }) {
            return Err(io::Error::other("publication is not a serving Place"));
        }
        let options_hash = Sha256::digest(crate::request_record::native_tuple(options)?).into();
        let inputs = Inputs::from_build(
            self.tree,
            tree.lock(),
            &self.graph,
            &gate.graph,
            &options.target,
            options_hash,
            publication.root().0,
            &self.product.compiler.0.0,
        )
        .map_err(io::Error::other)?;
        let rows = self
            .pins
            .iter()
            .map(|(key, usage)| PinRow {
                id: key.0.clone(),
                root: key.1,
                usage: if *usage == PinUse::SuppliedPure && gate.pins.get(key) == Some(usage) {
                    PinUse::SuppliedPure
                } else {
                    PinUse::NeedsApproval
                },
            })
            .collect();
        let evidence = RootEvidence { inputs, rows };
        evidence
            .check_inputs(&evidence.inputs, tree.lock())
            .map_err(io::Error::other)?;
        evidence.encode().map_err(io::Error::other)?;
        Ok((publication, evidence))
    }
}
