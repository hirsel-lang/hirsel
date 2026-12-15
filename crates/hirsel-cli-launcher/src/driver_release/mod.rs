//! The exact-release check of a driver image (DRV-4 "Before invocation").
//!
//! The launcher holds the canonical inventory bytes and the installed
//! provider's evidence digest. It computes the durable release identity from
//! exactly those two inputs, never from the machine artifact, and has the
//! runtime host admit the linked image only when that identity is the one the
//! operator approved.

use hirsel_core_ids::ContentHash;
use hirsel_core_layout::driver_abi::DriverAbiError;
use hirsel_core_layout::driver_abi::inventory::{
    DRIVER_INVENTORY_DIGEST_DOMAIN, DRIVER_RELEASE_DOMAIN, DriverInventory,
};
use hirsel_rt_host::driver_host::{
    AdmitError, Admitted, HostTypes, ImageInventory, InstalledProvider, ReleaseId, admit,
};

/// Why a driver image was not admitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReleaseRefusal {
    /// The inventory bytes are malformed or not canonical.
    Inventory(String),
    Admit(AdmitError),
}

impl From<DriverAbiError> for ReleaseRefusal {
    fn from(error: DriverAbiError) -> Self {
        Self::Inventory(error.to_string())
    }
}

/// The durable release identity of a canonical inventory under `evidence`.
pub fn release_of(
    inventory: &DriverInventory,
    evidence: ContentHash,
) -> Result<ReleaseId, DriverAbiError> {
    let digest = ContentHash::of_parts(
        DRIVER_INVENTORY_DIGEST_DOMAIN,
        [inventory.encode()?.as_slice()],
    );
    Ok(ContentHash::of_parts(DRIVER_RELEASE_DOMAIN, [&digest.0[..], &evidence.0[..]]).0)
}

/// Decode `inventory`, bind it to the provider `evidence` and admit `image`
/// against the `approved` release.
fn admit_release(
    inventory: &[u8],
    evidence: ContentHash,
    approved: ReleaseId,
    provider: InstalledProvider,
    host: &HostTypes,
    image: &ImageInventory,
) -> Result<Admitted, ReleaseRefusal> {
    let inventory = DriverInventory::decode(inventory)?;
    let release = release_of(&inventory, evidence)?;
    admit(inventory, release, approved, provider, host, image).map_err(ReleaseRefusal::Admit)
}

mod boundary;
mod installed;
mod linked;
// Dispatch needs the loader to hold the admitted image and its grants until retirement.
#[cfg(test)]
mod pooled;
pub use boundary::{
    Approval, DriverBoundary, DriverGuest, Invocation, LaunchRefusal, Launched, Session, Start,
    Supply, Target,
};
pub use installed::{
    AdmittedDriver, DriverAuthority, DriverRefusal, Installation, PROVIDER_EVIDENCE_DOMAIN,
    provider_evidence,
};
pub use linked::{ImageRefusal, ServedRoots, image_inventory};

#[cfg(test)]
mod boundary_laws;
#[cfg(test)]
mod compiled_laws;
#[cfg(test)]
mod dev_module_laws;
#[cfg(test)]
mod host_laws;
#[cfg(test)]
mod installed_laws;
#[cfg(test)]
mod lifetime_laws;
#[cfg(test)]
mod linked_laws;
#[cfg(test)]
mod pooled_laws;
#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_core_layout::driver_abi::inventory::{
        Call, Entry, ExportEntry, FunctionIdentity, Protocol,
    };
    use hirsel_rt_host::driver_host::ImageFunction;

    fn inventory(revision: u8) -> DriverInventory {
        DriverInventory {
            entry: Entry::ExportsOnly,
            protocol: Some(Protocol {
                provider: "lanterns".into(),
                root: [7; 32],
                version: 1,
                references: vec![],
            }),
            exports: vec![ExportEntry {
                key: "look".into(),
                call: Call::Host,
                function: FunctionIdentity {
                    identity: vec![1; 4],
                    revision: [revision; 32],
                },
            }],
            launch: None,
            imports: vec![],
            projections: vec![],
        }
    }

    fn admit_bytes(
        inventory: &DriverInventory,
        evidence: ContentHash,
        approved: ReleaseId,
    ) -> Result<Admitted, ReleaseRefusal> {
        let provider = InstalledProvider {
            provider: "lanterns".into(),
            root: [7; 32],
            protocol: hirsel_core_layout::driver_abi::ProviderProtocolDecl {
                version: 1,
                phases: vec!["look".into()],
                resources: vec![],
            },
            operations: vec![],
            inputs: vec![],
            phases: vec!["look".into()],
            resources: vec![],
        };
        let image = ImageInventory {
            code: 0..0x100,
            functions: vec![ImageFunction {
                function: inventory.exports[0].function.clone(),
                address: 0x10,
            }],
            roots: vec![],
            projections: vec![],
            imports: vec![],
            pool: 1,
        };
        admit_release(
            &inventory.encode().unwrap(),
            evidence,
            approved,
            provider,
            &HostTypes::default(),
            &image,
        )
    }

    #[test]
    fn only_the_approved_inventory_and_provider_evidence_admit() {
        let evidence = ContentHash([5; 32]);
        let approved = release_of(&inventory(1), evidence).unwrap();
        assert_eq!(
            hirsel_core_ids::hex::encode(&approved),
            "7b7c675d616736fac2b3d0a1de471160bac22d17207cd804f12796fa6c3cfacc"
        );
        assert!(admit_bytes(&inventory(1), evidence, approved).is_ok());
        // Another provider installation under the same inventory.
        assert_eq!(
            admit_bytes(&inventory(1), ContentHash([6; 32]), approved).unwrap_err(),
            ReleaseRefusal::Admit(AdmitError::Release)
        );
        // A driver-only change is a new release even when the image is built for it.
        assert_eq!(
            admit_bytes(&inventory(2), evidence, approved).unwrap_err(),
            ReleaseRefusal::Admit(AdmitError::Release)
        );
        assert!(matches!(
            admit_release(
                &[0; 4],
                evidence,
                approved,
                provider_stub(),
                &HostTypes::default(),
                &empty()
            ),
            Err(ReleaseRefusal::Inventory(_))
        ));
    }

    fn provider_stub() -> InstalledProvider {
        InstalledProvider {
            provider: "lanterns".into(),
            root: [7; 32],
            protocol: hirsel_core_layout::driver_abi::ProviderProtocolDecl {
                version: 1,
                ..Default::default()
            },
            operations: vec![],
            inputs: vec![],
            phases: vec![],
            resources: vec![],
        }
    }

    fn empty() -> ImageInventory {
        ImageInventory {
            code: 0..0,
            functions: vec![],
            roots: vec![],
            projections: vec![],
            imports: vec![],
            pool: 0,
        }
    }
}
