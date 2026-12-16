//! Building the typed driver inventory from checked headers (DRV-3, DRV-4).
//!
//! The records and their canonical encoding live in
//! [`hirsel_core_layout::driver_abi`], where the package reader, runtime and
//! admission read them. This module pairs the hosted primary with its
//! producer, applies CAP-4 once to the primary's own inputs `D` followed by the
//! producer's inputs `P`, projects every other grant-bearing Host export onto
//! `D` alone, refuses producer reach from any other root, and frames the
//! inventory digest and durable release identity. [`build_inventory`] builds
//! the release inventory from the checked driver, and the driver crate's
//! `DriverLinkProduct::link_driver` links the module that serves it.

mod checked;
mod launch;
mod link;
mod program;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod two_client_fixtures;

pub use checked::{CheckedDriver, CheckedDriverError, CheckedHeader, build_inventory};
pub use hirsel_core_layout::driver_abi::inventory::{
    Call, ClosedType, DRIVER_INVENTORY_DIGEST_DOMAIN, DRIVER_RELEASE_DOMAIN, DriverInventory,
    Entry, ExecutionInput, ExportEntry, FunctionHeader, FunctionIdentity, GrantBindingPlan,
    GrantProjection, GrantSlot, HeaderParam, InternalReference, LaunchPlan, MAX_ROOT_WORDS,
    ProducePair, ProjectionDigest, Protocol, ProviderImport, ResultLayout, RootAbi, SlotAbi,
};
pub use hirsel_core_layout::driver_abi::release::{
    DRIVER_RELEASE_RECIPE_MAGIC, DRIVER_RELEASE_RECIPE_VERSION, DriverReleaseRecipe,
};
pub use hirsel_core_layout::driver_abi::{DriverAbiError, ParamMode};
pub use launch::{LaunchError, grant_binding_plan, produce_pair, refuse_offline_producer};
pub use link::{DriverLink, DriverLinkError, LinkedDriver};
pub use program::CheckedLaunch;
pub(crate) use program::check as check_program;

use hirsel_core_ids::ContentHash;

/// The digest of one canonical inventory encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InventoryDigest(pub ContentHash);

/// The operator's durable release identity: the inventory digest and the
/// provider evidence digest. The machine artifact digest is a separate fact
/// under the launch rules and never an input here, so rebuilding identical
/// semantics into new bytes keeps the identity, and new semantics never reuse it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DriverReleaseIdentity(pub ContentHash);

/// Hash the canonical encoding. The digest is never a field of the inventory.
pub fn inventory_digest(inventory: &DriverInventory) -> Result<InventoryDigest, DriverAbiError> {
    let bytes = inventory.encode()?;
    Ok(InventoryDigest(ContentHash::of_parts(
        DRIVER_INVENTORY_DIGEST_DOMAIN,
        [&bytes[..]],
    )))
}

/// The protocol reference whose body is the client's Store schema.
pub const SCHEMA_REFERENCE: &str = "schema";

/// The launch schema of a release: the canonical inventory with every
/// function revision and projection digest zeroed, except the revision of the
/// [`SCHEMA_REFERENCE`] reference. A body edit keeps it unless it edits the
/// schema; a changed export, header, grant plan, pairing or import changes it.
pub fn launch_schema(inventory: &DriverInventory) -> Result<ContentHash, DriverAbiError> {
    let mut shape = inventory.clone();
    let mut functions: Vec<&mut FunctionIdentity> = Vec::new();
    if let Entry::Hosted {
        produce: Some(producer),
        ..
    } = &mut shape.entry
    {
        functions.push(producer);
    }
    if let Some(protocol) = &mut shape.protocol {
        functions.extend(
            (protocol.references.iter_mut())
                .filter(|r| r.key != SCHEMA_REFERENCE)
                .map(|r| &mut r.function),
        );
    }
    functions.extend(shape.exports.iter_mut().map(|e| &mut e.function));
    if let Some(launch) = &mut shape.launch {
        if let Some(pair) = &mut launch.pair {
            functions.extend([&mut pair.primary, &mut pair.producer, &mut pair.launch]);
        }
        functions.extend(launch.grants.slots.iter_mut().map(|s| &mut s.function));
        functions.extend(
            launch
                .grants
                .projections
                .iter_mut()
                .map(|p| &mut p.function),
        );
    }
    for function in functions {
        function.revision = [0; 32];
    }
    for projection in &mut shape.projections {
        projection.digest = [0; 32];
    }
    let bytes = shape.encode()?;
    Ok(ContentHash::of_parts(
        "hirsel.driver-launch-schema.v1",
        [&bytes[..]],
    ))
}

/// Bind the inventory to the independently installed provider's evidence.
pub fn release_identity(
    inventory: InventoryDigest,
    provider_evidence: ContentHash,
) -> DriverReleaseIdentity {
    DriverReleaseIdentity(ContentHash::of_parts(
        DRIVER_RELEASE_DOMAIN,
        [&inventory.0.0[..], &provider_evidence.0[..]],
    ))
}
