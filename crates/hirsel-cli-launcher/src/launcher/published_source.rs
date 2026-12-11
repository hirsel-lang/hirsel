//! A Hub's Published source (launch.md "Published source"): the sealed package view its
//! build and law gate read, and the compiler's receipt for every lock pin. A pin is read
//! from the launcher's package store when held by the class or approved by its registration.
use super::super::session::{Approvals, Failure};
use super::{Admission, HubSource, Tree, open_publish::Hub};
use hirsel_core_driver::code_store::{
    PUBLISH_APPROVALS, PUBLISH_BODY, PUBLISH_EVIDENCE, PUBLISH_RECEIPT, PUBLISH_SUPPLIED,
};
use hirsel_core_ids::ContentHash;
use hirsel_pkg::package_content::Root;
use hirsel_pkg::package_lock::{self, LockSource, RowKind};
use hirsel_pkg::package_store::{Entry, PackageStore};
use hirsel_pkg::root_evidence::{Inputs, MAX_BYTES, PinUse, RootEvidence, Submission};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// The package store a publish's build and law gate read: an operator group's tree reads
/// the launcher's shared store `STATE/packages`, a Hub's only its sealed view.
pub(super) enum View {
    Shared(PathBuf),
    /// A Hub's image limit and its sealed view.
    Sealed(u64, Sealed),
}

impl View {
    /// A Hub (`image_bytes`) seals its view in `scratch` before anything compiles.
    pub(super) fn open(
        hub: Option<&HubSource>,
        tree: &Tree,
        ad: &Admission,
        approvals: &Approvals,
        scratch: &Path,
    ) -> Result<Self, Failure> {
        let shared = ad.state.join("packages");
        Ok(match hub {
            None => Self::Shared(shared),
            Some(hub) => {
                let sealed = seal(tree, &approvals.packages, &hub.supplied, &shared, scratch)?;
                reject_child_call(tree)?;
                Self::Sealed(hub.image_bytes, sealed)
            }
        })
    }

    pub(super) fn packages(&self) -> &Path {
        match self {
            Self::Shared(packages) | Self::Sealed(_, Sealed { packages, .. }) => packages,
        }
    }

    /// Ask the compiler for its receipt, beside the public body it checks it against.
    pub(super) fn receipt(&self, command: &mut Command) {
        if let Self::Sealed(_, sealed) = self {
            command.env(PUBLISH_EVIDENCE, &sealed.receipt);
        }
    }

    /// A Hub's admission, holding the checked receipt of the build that printed `recipe`.
    pub(super) fn hub<'a>(
        &self,
        recipe: ContentHash,
        ad: &Admission,
        approvals: &Approvals,
        cancel: &'a AtomicBool,
        deadline: Instant,
    ) -> Result<Option<Hub<'a>>, Failure> {
        let Self::Sealed(image_bytes, sealed) = self else {
            return Ok(None);
        };
        Ok(Some(Hub {
            evidence: sealed.evidence(recipe, &ad.identity.0.0)?,
            image_bytes: *image_bytes,
            limits: approvals.publish.unwrap_or(ad.publish_limits),
            cancel,
            deadline,
        }))
    }
}

/// The admission's own package store and receipt directory, inside its publish scratch.
pub(super) struct Sealed {
    packages: PathBuf,
    receipt: PathBuf,
    body: Vec<u8>,
    approved: Vec<[u8; 32]>,
    supplied: BTreeSet<(String, Root)>,
}

/// The public `places.publish` body `tree` was decoded from: package, grants, then each
/// path and its content, every count and length a u64le.
fn body(tree: &Tree) -> Vec<u8> {
    fn field(out: &mut Vec<u8>, data: &[u8]) {
        out.extend((data.len() as u64).to_le_bytes());
        out.extend(data);
    }
    let mut out = Vec::new();
    field(&mut out, tree.package.as_bytes());
    out.extend((tree.grants.len() as u64).to_le_bytes());
    for grant in &tree.grants {
        field(&mut out, grant.as_bytes());
    }
    out.extend((tree.files.len() as u64).to_le_bytes());
    for (path, bytes) in &tree.files {
        field(&mut out, path.as_bytes());
        field(&mut out, bytes);
    }
    out
}

/// Fill `scratch/packages` with exactly the pins of `tree`'s root lock that this admission
/// may read. For each external pin the class must hold a staged library root or approve
/// the pin. Toolchain rows come from the compiler's installation and members from the tree.
fn seal(
    tree: &Tree,
    approved: &[[u8; 32]],
    held: &[[u8; 32]],
    host: &Path,
    scratch: &Path,
) -> Result<Sealed, Failure> {
    let invalid = |e: &dyn std::fmt::Display| Failure::Invalid(format!("publish source: {e}"));
    let body = body(tree);
    let submission = Submission::parse(&body).map_err(|e| invalid(&e))?;
    let rows = package_lock::parse_rows(submission.lock()).map_err(Failure::Invalid)?;
    let packages = scratch.join("packages");
    let receipt = scratch.join("receipt");
    fs::create_dir(&receipt).map_err(|e| invalid(&e))?;
    let sealed = PackageStore::new(Some(packages.clone())).map_err(|e| invalid(&e))?;
    let host = PackageStore::new(Some(host.to_path_buf())).map_err(|e| invalid(&e))?;
    let mut supplied = BTreeSet::new();
    for (id, row) in &rows {
        let Some(root) = row.root() else { continue };
        let source = row.source_display();
        let git = match &row.kind {
            RowKind::Toolchain => continue,
            RowKind::Member { .. } => {
                supplied.insert((id.to_string(), root));
                continue;
            }
            RowKind::Published {
                source: LockSource::Git { .. },
                ..
            } => {
                if !approved.contains(&root.0) {
                    return Err(Failure::Invalid(format!(
                        "SuppliedPure GitSource for {id} {root} ({source}): Git pins require a verified fetch and class approval"
                    )));
                }
                true
            }
            RowKind::Published { version, .. } => {
                if held.contains(&root.0) {
                    let entry = host.read(root).map_err(|e| invalid(&e))?;
                    let Entry::Present(library) = entry else {
                        return Err(Failure::Invalid(format!(
                            "SuppliedPure InvalidPackageBytes for {id} {root}: held package root unavailable"
                        )));
                    };
                    if library.content.id != *id || library.content.version != *version {
                        return Err(Failure::Invalid(format!(
                            "SuppliedPure InvalidPackageBytes for {id} {root}: wrong staged package"
                        )));
                    }
                    sealed
                        .install_entry(root, &library.encoded)
                        .map_err(|e| invalid(&e))?;
                    supplied.insert((id.to_string(), root));
                    continue;
                }
                false
            }
        };
        if !git && !approved.contains(&root.0) {
            return Err(Failure::Invalid(format!(
                "SuppliedPure MissingPackageBytes for {id} {root} ({source}): stage its root or obtain class approval"
            )));
        }
        if !sealed
            .admit_pin(&host, root, &source)
            .map_err(|e| invalid(&e))?
            && !hirsel_pkg::package_content::is_vendored(root)
        {
            return Err(Failure::Invalid(format!(
                "{id} {root} ({source}) is approved but not in the launcher's package store"
            )));
        }
    }
    fs::write(receipt.join(PUBLISH_BODY), &body).map_err(|e| invalid(&e))?;
    fs::write(receipt.join(PUBLISH_APPROVALS), approved.as_flattened()).map_err(|e| invalid(&e))?;
    let staged: Vec<_> = supplied.iter().map(|(_, root)| root.0).collect();
    fs::write(receipt.join(PUBLISH_SUPPLIED), staged.as_flattened()).map_err(|e| invalid(&e))?;
    Ok(Sealed {
        packages,
        receipt,
        body,
        approved: approved.to_vec(),
        supplied,
    })
}

fn reject_child_call(tree: &Tree) -> Result<(), Failure> {
    let manifest = tree
        .source_package()
        .and_then(|p| p.program)
        .and_then(|p| p.grants)
        .is_some_and(|grants| {
            grants
                .iter()
                .any(|g| matches!(g, hirsel_config_schema::pkg_v1::Grant::ChildCall { .. }))
        });
    let cli = tree
        .grants
        .iter()
        .any(|g| g == "ChildCall" || g.starts_with("ChildCall:"));
    if manifest || cli {
        return Err(Failure::Denied(
            "a child template cannot request ChildCall".into(),
        ));
    }
    Ok(())
}

impl Sealed {
    /// The compiler's receipt for this build, bound to the body and lock the launcher staged,
    /// the recipe it printed and the toolchain that built it. A `SuppliedPure` row must be a
    /// pin this view took from the workspace or class-held roots, and every other row an approved root.
    fn evidence(&self, recipe: ContentHash, toolchain: &[u8]) -> Result<RootEvidence, Failure> {
        let invalid = |e: &dyn std::fmt::Display| {
            Failure::Invalid(format!("publish source: the compiler's receipt: {e}"))
        };
        let mut bytes = Vec::new();
        fs::File::open(self.receipt.join(PUBLISH_RECEIPT))
            .and_then(|file| file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| invalid(&e))?;
        if bytes.len() > MAX_BYTES {
            return Err(invalid(&"over its byte limit"));
        }
        let evidence = RootEvidence::decode(&bytes).map_err(|e| invalid(&e))?;
        let submission = Submission::parse(&self.body).map_err(|e| invalid(&e))?;
        let expected = Inputs {
            tree: Sha256::digest(&self.body).into(),
            lock: Sha256::digest(submission.lock()).into(),
            // Only the compiler holds the build graphs; the recipe and lock it binds are
            // checked here.
            graph: evidence.inputs.graph,
            recipe: recipe.0,
            toolchain: Sha256::digest(toolchain).into(),
        };
        evidence
            .check_inputs(&expected, submission.lock())
            .map_err(|e| invalid(&e))?;
        for row in &evidence.rows {
            let reason = match row.usage {
                PinUse::SuppliedPure if !self.supplied.contains(&(row.id.clone(), row.root)) => {
                    Some((
                        "ReceiptSource",
                        "the sealed view did not take this pin from the workspace or class-held roots",
                    ))
                }
                PinUse::NeedsApproval if !self.approved.contains(&row.root.0) => {
                    Some(("ReceiptApproval", "this pin has no class approval"))
                }
                _ => None,
            };
            if let Some((condition, detail)) = reason {
                return Err(Failure::Invalid(format!(
                    "SuppliedPure {condition} for {} {}: {detail}",
                    row.id, row.root
                )));
            }
        }
        Ok(evidence)
    }
}

#[cfg(test)]
#[path = "published_source_law.rs"]
mod law;
