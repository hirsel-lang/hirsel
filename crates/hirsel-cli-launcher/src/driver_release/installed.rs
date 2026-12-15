//! The installed provider and the operator's approval a driver release is
//! admitted under (DRV-4 "Before invocation").
//!
//! An [`Installation`] is the host's record of one installed provider. Its
//! evidence digest is computed from exactly the declarations admission checks
//! a release against, so the release identity an operator approves binds those
//! declarations: a provider record rebuilt from a release, or edited after
//! approval, yields another identity and is refused. The [`Approval`] travels
//! beside the installation and is never computed from the release.

use super::boundary::{Approval, DriverImage, Invocation, LinkedImage, Start};
use super::linked::{ImageRefusal, ServedRoots, image_inventory};
use super::{ReleaseRefusal, admit_release, release_of};
use hirsel_core_ids::ContentHash;
use hirsel_core_layout::driver_abi::PROVIDER_MASK_LOWERING;
use hirsel_core_layout::driver_abi::inventory::DriverInventory;
use hirsel_rt_host::driver_host::{AdmitError, HostTypes, InstalledProvider};

/// The domain of [`provider_evidence`]. Evidence under any other domain is
/// another provider's and never reinterpreted.
pub const PROVIDER_EVIDENCE_DOMAIN: &str = "hirsel.driver-provider-evidence.v3";

/// The evidence digest of an installed provider: its name, its package content
/// root, the revision of the
/// rule that lowers names to masks, its declarations (protocol version, phase
/// and resource class names, each operation's input and operation
/// declarations with the names it cites), input types, and the phases and
/// resource classes the host serves and permits.
pub fn provider_evidence(provider: &InstalledProvider) -> ContentHash {
    let names = |names: &[String]| {
        let mut out = (names.len() as u64).to_le_bytes().to_vec();
        for name in names {
            out.extend((name.len() as u64).to_le_bytes());
            out.extend(name.as_bytes());
        }
        out
    };
    let mut parts = vec![
        provider.provider.as_bytes().to_vec(),
        provider.root.to_vec(),
        PROVIDER_MASK_LOWERING.to_le_bytes().to_vec(),
        provider.declarations().encode(),
        (provider.inputs.len() as u64).to_le_bytes().to_vec(),
    ];
    parts.extend(provider.inputs.iter().map(|i| i.ty.0.clone()));
    parts.push(names(&provider.phases));
    parts.push(names(&provider.resources));
    ContentHash::of_parts(PROVIDER_EVIDENCE_DOMAIN, parts.iter().map(Vec::as_slice))
}

/// The host's record of one installed provider and the primitive grant types
/// the host supplies. The evidence is derived, never supplied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installation {
    provider: InstalledProvider,
    host: HostTypes,
    evidence: ContentHash,
}

impl Installation {
    pub fn new(provider: InstalledProvider, host: HostTypes) -> Self {
        let evidence = provider_evidence(&provider);
        Self {
            provider,
            host,
            evidence,
        }
    }

    pub fn evidence(&self) -> ContentHash {
        self.evidence
    }

    pub fn provider(&self) -> &InstalledProvider {
        &self.provider
    }

    pub fn host(&self) -> &HostTypes {
        &self.host
    }
}

/// What a launcher holds beside a driver release, each from its own source:
/// the installed provider's record and the operator's approval.
#[derive(Clone, Debug, Default)]
pub struct DriverAuthority {
    pub installation: Option<Installation>,
    pub approval: Option<Approval>,
}

/// Why a driver release was refused before any guest code ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriverRefusal {
    /// No installed provider record accompanies the release.
    NoInstallation,
    /// No operator approval accompanies the release.
    NoApproval,
    Image(ImageRefusal),
    Release(ReleaseRefusal),
}

impl DriverAuthority {
    /// The installation and approval under which `inventory` is admitted: the
    /// approval names the release identity of `inventory` under the
    /// installation's evidence, the protocol names the installed provider,
    /// its package content root and version, and every declared import is an installed operation at its ABI
    /// revision.
    pub fn vouch(
        &self,
        inventory: &DriverInventory,
    ) -> Result<(Installation, Approval), DriverRefusal> {
        let installation = (self.installation.clone()).ok_or(DriverRefusal::NoInstallation)?;
        let approval = self.approval.ok_or(DriverRefusal::NoApproval)?;
        let refuse = |error| DriverRefusal::Release(ReleaseRefusal::Admit(error));
        let release = release_of(inventory, installation.evidence)
            .map_err(|error| DriverRefusal::Release(error.into()))?;
        if release != approval.0 {
            return Err(refuse(AdmitError::Release));
        }
        let provider = &installation.provider;
        match &inventory.protocol {
            Some(p)
                if p.provider == provider.provider && p.version == provider.protocol.version =>
            {
                if p.root != provider.root {
                    return Err(refuse(AdmitError::ProviderRoot));
                }
            }
            None if inventory.imports.is_empty() => {}
            _ => return Err(refuse(AdmitError::Protocol)),
        }
        for import in &inventory.imports {
            let installed = provider.operations.iter().any(|operation| {
                operation.key == import.operation && operation.abi_revision == import.abi_revision
            });
            if import.provider != provider.provider || !installed {
                return Err(refuse(AdmitError::Import(format!(
                    "{}.{}",
                    import.provider, import.operation
                ))));
            }
        }
        Ok((installation, approval))
    }
}

/// A driver release with its linked module, admitted against its installed
/// provider under the operator's approval.
#[derive(Debug)]
pub struct AdmittedDriver {
    inventory: Vec<u8>,
    installation: Installation,
    approval: Approval,
    module: Vec<u8>,
    digest: ContentHash,
    served: ServedRoots,
    pool: u64,
}

impl AdmittedDriver {
    /// Admit the linked `module` of a vouched release, delivered under
    /// `digest`: the image facts come from the module's verified descriptors,
    /// the release identity from the inventory and the installation's evidence.
    pub fn admit(
        inventory: &DriverInventory,
        (installation, approval): (Installation, Approval),
        (module, digest): (Vec<u8>, ContentHash),
        served: ServedRoots,
        pool: u64,
    ) -> Result<Self, DriverRefusal> {
        let inventory =
            (inventory.encode()).map_err(|error| DriverRefusal::Release(error.into()))?;
        let facts =
            image_inventory(&module, digest, served.clone(), pool).map_err(DriverRefusal::Image)?;
        admit_release(
            &inventory,
            installation.evidence,
            approval.0,
            installation.provider.clone(),
            &installation.host,
            &facts,
        )
        .map_err(DriverRefusal::Release)?;
        Ok(Self {
            inventory,
            installation,
            approval,
            module,
            digest,
            served,
            pool,
        })
    }

    /// One start of this release at a [`super::DriverBoundary`].
    pub fn start<'a>(&'a self, execution: u64, invocation: Invocation<'a>) -> Start<'a> {
        Start {
            execution,
            image: DriverImage {
                inventory: &self.inventory,
                evidence: self.installation.evidence,
                provider: self.installation.provider.clone(),
                host: &self.installation.host,
                linked: LinkedImage {
                    module: &self.module,
                    digest: self.digest,
                    served: self.served.clone(),
                    pool: self.pool,
                },
            },
            approval: self.approval,
            invocation,
        }
    }
}
