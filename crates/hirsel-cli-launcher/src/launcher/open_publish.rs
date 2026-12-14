use super::{Failure, PublishLimits, RuntimeRelease, Source, Tree, TreeLimits, submitted};
use hirsel_core_driver::native::recipe_grants::EntryBinding;
use hirsel_core_ids::launch::GrantKind;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

pub(super) fn check_tree(tree: &Tree) -> Result<(), Failure> {
    if !tree.dirs.is_empty() || !tree.required_entries.is_empty() {
        return Err(Failure::Invalid(
            "Hub source cannot name directory bindings or required entries".into(),
        ));
    }
    for required in ["hirsel.hcfg", "hirsel.lock"] {
        if !tree.files.iter().any(|(path, _)| path == required) {
            return Err(Failure::Invalid(format!("missing {required}")));
        }
    }
    Ok(())
}

pub(super) struct Hub<'a> {
    pub(super) evidence: hirsel_pkg::root_evidence::RootEvidence,
    pub(super) image_bytes: u64,
    pub(super) limits: PublishLimits,
    pub(super) cancel: &'a AtomicBool,
    pub(super) deadline: Instant,
}

pub(in crate::launcher) type Image = (u64, u64, Vec<u8>);

impl Hub<'_> {
    pub(super) fn check(
        release: &RuntimeRelease,
        bindings: &[EntryBinding],
    ) -> Result<(), Failure> {
        use hirsel_core_ir::release_recipe::{Role, Serve};
        if !matches!(
            release.recipe().serve().map(|export| &export.role),
            Some(Role::Serve(Serve::Place(_)))
        ) {
            return Err(Failure::Denied(
                "a published template must serve a Place".into(),
            ));
        }
        if let Some(binding) = bindings
            .iter()
            .find(|binding| binding.kind == GrantKind::Places && binding.values.len() != 1)
        {
            return Err(Failure::Denied(format!(
                "the template declares Places parameter `{}`",
                binding.param
            )));
        }
        Ok(())
    }
}

pub(in crate::launcher) fn source(
    bytes: &[u8],
    gated: bool,
    hub: Option<super::HubSource>,
    limits: TreeLimits,
) -> Result<Source, Failure> {
    use sha2::Digest as _;
    let tree = submitted::tree(bytes, limits)?;
    if hub.is_some() {
        check_tree(&tree)?;
    }
    let digest = gated.then(|| sha2::Sha256::digest(tree.manifest()).into());
    Ok(Source::Tree(tree, digest, hub))
}
