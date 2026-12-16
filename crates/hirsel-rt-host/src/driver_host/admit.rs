//! Admission of one linked image of a driver release against the independently
//! installed provider (DRV-4 "Before invocation", DRV-6 provider operations).

use hirsel_core_layout::driver_abi::inventory::{
    Call, ClosedType, DriverInventory, Entry, ExecutionInput, FunctionIdentity, GrantSlot,
    ProjectionDigest, ProviderImport, SlotAbi,
};
use hirsel_core_layout::driver_abi::{
    ExtendedDeclarations, ProviderBinding, ProviderInputDecl, ProviderOperationDecl,
    ProviderProtocolDecl,
};
use std::ops::Range;

/// The operator's durable release identity (`DRIVER_RELEASE_DOMAIN`), computed
/// from the canonical inventory and the provider evidence by the caller that
/// holds both. The machine artifact digest is never part of it.
pub type ReleaseId = [u8; 32];

/// A provider input type as installed: its declaration and the closed type the
/// compiler records for it in grant slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledInput {
    pub decl: ProviderInputDecl,
    pub ty: ClosedType,
}

/// The independently installed provider's verified evidence. Nothing here comes
/// from the release being admitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledProvider {
    /// The provider name a driver protocol and its imports must carry.
    pub provider: String,
    /// The content root of the installed provider package. A driver protocol
    /// whose alias resolved to another root names another provider.
    pub root: [u8; 32],
    /// The protocol the provider package declares: the version a driver must
    /// state and the names its operations cite.
    pub protocol: ProviderProtocolDecl,
    /// Sorted by key.
    pub operations: Vec<ProviderOperationDecl>,
    pub inputs: Vec<InstalledInput>,
    /// The protocol phases this host serves, sorted. A Host export whose key is
    /// not among them cannot be selected.
    pub phases: Vec<String>,
    /// The protocol resource classes this host lets the provider's operations
    /// acquire, sorted.
    pub resources: Vec<String>,
}

impl InstalledProvider {
    /// The provider package's declarations as installed.
    pub fn declarations(&self) -> ExtendedDeclarations {
        ExtendedDeclarations {
            bounds: Vec::new(),
            provider_inputs: self.inputs.iter().map(|i| i.decl.clone()).collect(),
            provider_operations: self.operations.clone(),
            provider: Some(self.protocol.clone()),
        }
    }

    /// The declarations hold their rules, and the host serves and permits only
    /// names the protocol declares, each once and in order.
    pub fn validate(&self) -> Result<(), String> {
        if self.provider.is_empty() {
            return Err("the installed provider has no name".into());
        }
        self.declarations()
            .validate()
            .map_err(|error| format!("the installed provider's declarations: {error}"))?;
        for (names, declared, what) in [
            (&self.phases, &self.protocol.phases, "served phase"),
            (
                &self.resources,
                &self.protocol.resources,
                "permitted resource class",
            ),
        ] {
            if names.windows(2).any(|w| w[0] >= w[1]) {
                return Err(format!(
                    "the installed provider's {what}s are not unique and in order"
                ));
            }
            if let Some(name) = names.iter().find(|n| declared.binary_search(n).is_err()) {
                return Err(format!(
                    "the installed provider's {what} {name:?} is not declared by its protocol"
                ));
            }
        }
        Ok(())
    }

    fn operation(&self, key: &str) -> Option<&ProviderOperationDecl> {
        self.operations
            .binary_search_by(|o| o.key.as_str().cmp(key))
            .ok()
            .map(|i| &self.operations[i])
    }

    /// The bit of a phase this host serves.
    pub(super) fn phase_bit(&self, key: &str) -> Option<u64> {
        self.phases.binary_search_by(|p| p.as_str().cmp(key)).ok()?;
        self.protocol.phase_bit(key)
    }

    fn permitted_resources(&self) -> Option<u64> {
        self.protocol.resource_mask(&self.resources)
    }
}

/// The primitive grant types this host can supply (CAP-4). Spellings never
/// compare: each is the compiler's closed type for that kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostTypes {
    pub core: Vec<ClosedType>,
}

/// One function the linked image exposes at an image-local address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageFunction {
    pub function: FunctionIdentity,
    pub address: u64,
}

/// The verified facts of one linked image. Addresses compare only inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageInventory {
    /// The image's executable code range.
    pub code: Range<u64>,
    pub functions: Vec<ImageFunction>,
    /// The roots (export keys) this image serves.
    pub roots: Vec<String>,
    /// Each served root's reachability projection digest.
    pub projections: Vec<ProjectionDigest>,
    /// The provider imports the image actually links.
    pub imports: Vec<ProviderImport>,
    /// The pool bit this image is loaded into (packed, dedicated, offline).
    pub pool: u64,
}

impl ImageInventory {
    fn address(&self, wanted: &FunctionIdentity) -> Result<u64, AdmitError> {
        let found = self
            .functions
            .iter()
            .find(|f| f.function.identity == wanted.identity)
            .ok_or_else(|| AdmitError::MissingFunction(wanted.identity.clone()))?;
        if found.function.revision != wanted.revision {
            return Err(AdmitError::Revision(wanted.identity.clone()));
        }
        if !self.code.contains(&found.address) {
            return Err(AdmitError::Address(wanted.identity.clone()));
        }
        Ok(found.address)
    }
}

/// How a grant slot is supplied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputClass {
    /// A primitive CAP-4 grant.
    Core,
    /// A private stop or diagnostic stream of this execution.
    Execution(ExecutionInput),
    /// A provider input of the installed provider.
    Provider {
        key: String,
        binding: ProviderBinding,
    },
}

/// Why an image of a release was refused before any guest code ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdmitError {
    /// The release is not the one the operator approved.
    Release,
    /// The inventory is not canonical or breaks a declaration rule.
    Inventory(String),
    /// The protocol names another provider or version, or is absent.
    Protocol,
    /// The protocol's provider alias resolved to another package content root
    /// than the installed provider's.
    ProviderRoot,
    /// The image lacks a function the inventory names.
    MissingFunction(Vec<u8>),
    /// The image holds a different revision of a named function.
    Revision(Vec<u8>),
    /// The address lies outside the image's code.
    Address(Vec<u8>),
    /// A grant slot type belongs to neither the host nor the installed provider.
    InputOrigin(String),
    /// A Singleton or HostOnly input appears in more than one slot.
    InputBinding(String),
    /// The launch thunk's parameters disagree with the grant slots.
    ThunkAbi,
    /// An image root is not a Host export or differs from the release's projection.
    Projection(String),
    /// An import is undeclared by the release, unknown to the provider, owned by
    /// another provider or at another ABI revision.
    Import(String),
    /// An import cannot run in a served phase or in this pool, or acquires a
    /// resource the host does not permit.
    Mask(String),
}

/// A release image the installed provider admitted.
#[derive(Debug)]
pub struct Admitted {
    pub(super) release: ReleaseId,
    pub(super) inventory: DriverInventory,
    pub(super) provider: InstalledProvider,
    pub(super) roots: Vec<String>,
    /// Image-local addresses by export key, sorted by key.
    pub(super) addresses: Vec<(String, u64)>,
    /// The image-local address of the launch thunk, when the entry pairs a
    /// producer: the paired primary's only host-callable root.
    pub(super) thunk: Option<u64>,
    /// The class of each launch slot, in slot order.
    pub(super) classes: Vec<InputClass>,
}

impl Admitted {
    pub fn release_id(&self) -> ReleaseId {
        self.release
    }

    pub fn inventory(&self) -> &DriverInventory {
        &self.inventory
    }
}

/// Admit one linked image of a release. `release` is the identity computed for
/// `inventory`; `approved` is the identity the operator approved.
pub fn admit(
    inventory: DriverInventory,
    release: ReleaseId,
    approved: ReleaseId,
    provider: InstalledProvider,
    host: &HostTypes,
    image: &ImageInventory,
) -> Result<Admitted, AdmitError> {
    if release != approved {
        return Err(AdmitError::Release);
    }
    inventory
        .validate()
        .map_err(|e| AdmitError::Inventory(e.to_string()))?;
    if let Some(protocol) = &inventory.protocol {
        if protocol.provider != provider.provider || protocol.version != provider.protocol.version {
            return Err(AdmitError::Protocol);
        }
        if protocol.root != provider.root {
            return Err(AdmitError::ProviderRoot);
        }
        for reference in &protocol.references {
            image.address(&reference.function)?;
        }
    } else if !inventory.imports.is_empty() {
        return Err(AdmitError::Protocol);
    }
    let mut addresses = Vec::with_capacity(inventory.exports.len());
    for export in &inventory.exports {
        addresses.push((export.key.clone(), image.address(&export.function)?));
    }
    let thunk = match inventory.launch.as_ref().and_then(|l| l.pair.as_ref()) {
        Some(pair) => Some(image.address(&pair.launch)?),
        None => None,
    };
    let classes = match &inventory.launch {
        Some(launch) => {
            let Entry::Hosted { key, .. } = &inventory.entry else {
                return Err(AdmitError::ThunkAbi);
            };
            let root = launch
                .roots
                .iter()
                .find(|r| r.key == *key)
                .ok_or(AdmitError::ThunkAbi)?;
            classify(&launch.grants.slots, &root.slots, &provider, host)?
        }
        None => Vec::new(),
    };
    if let Some(pair) = inventory.launch.as_ref().and_then(|l| l.pair.as_ref()) {
        let slots = &inventory
            .launch
            .as_ref()
            .expect("pair has launch")
            .grants
            .slots;
        let agrees = pair.thunk.len() == slots.len()
            && pair
                .thunk
                .iter()
                .zip(slots)
                .all(|(param, slot)| param.name == slot.name && param.ty == slot.ty);
        if !agrees {
            return Err(AdmitError::ThunkAbi);
        }
    }
    let phase_mask = check_roots(&inventory, &provider, image)?;
    check_imports(&inventory, &provider, image, phase_mask)?;
    Ok(Admitted {
        release,
        inventory,
        provider,
        roots: image.roots.clone(),
        addresses,
        thunk,
        classes,
    })
}

fn classify(
    slots: &[GrantSlot],
    abi: &[SlotAbi],
    provider: &InstalledProvider,
    host: &HostTypes,
) -> Result<Vec<InputClass>, AdmitError> {
    let mut classes = Vec::with_capacity(slots.len());
    for (slot, word) in slots.iter().zip(abi) {
        let class = if let SlotAbi::Execution(input) = word {
            if !host.core.contains(&slot.ty) {
                return Err(AdmitError::InputOrigin(slot.name.clone()));
            }
            InputClass::Execution(*input)
        } else if host.core.contains(&slot.ty) {
            InputClass::Core
        } else if let Some(input) = provider.inputs.iter().find(|i| i.ty == slot.ty) {
            InputClass::Provider {
                key: input.decl.key.clone(),
                binding: input.decl.binding,
            }
        } else {
            return Err(AdmitError::InputOrigin(slot.name.clone()));
        };
        if let InputClass::Provider { key, binding } = &class
            && *binding != ProviderBinding::Named
            && classes.contains(&class)
        {
            return Err(AdmitError::InputBinding(key.clone()));
        }
        classes.push(class);
    }
    Ok(classes)
}

/// Check the served roots and return the union of their phase bits.
fn check_roots(
    inventory: &DriverInventory,
    provider: &InstalledProvider,
    image: &ImageInventory,
) -> Result<u64, AdmitError> {
    let mut mask = 0;
    for root in &image.roots {
        let export = inventory
            .export(root)
            .filter(|e| e.call == Call::Host)
            .ok_or_else(|| AdmitError::Projection(root.clone()))?;
        let expected = inventory.projections.iter().find(|p| &p.root == root);
        let actual = image.projections.iter().find(|p| &p.root == root);
        if expected.is_none() || expected != actual {
            return Err(AdmitError::Projection(export.key.clone()));
        }
        mask |= provider
            .phase_bit(root)
            .ok_or_else(|| AdmitError::Mask(root.clone()))?;
    }
    Ok(mask)
}

fn check_imports(
    inventory: &DriverInventory,
    provider: &InstalledProvider,
    image: &ImageInventory,
    phase_mask: u64,
) -> Result<(), AdmitError> {
    for import in &image.imports {
        let label = || format!("{}.{}", import.provider, import.operation);
        if !inventory.imports.contains(import) || import.provider != provider.provider {
            return Err(AdmitError::Import(label()));
        }
        let operation = provider
            .operation(&import.operation)
            .filter(|o| o.abi_revision == import.abi_revision)
            .ok_or_else(|| AdmitError::Import(label()))?;
        // Every served root's phase must permit the operation: a combined image
        // never widens an offline root to a serving import (PACK-7).
        let phases = provider.protocol.phase_mask(&operation.phases);
        let resources = provider.protocol.resource_mask(&operation.resources);
        let permitted = match (phases, resources, provider.permitted_resources()) {
            (Some(phases), Some(resources), Some(permitted)) => {
                phases & phase_mask == phase_mask
                    && operation.pools & image.pool != 0
                    && resources & !permitted == 0
            }
            _ => false,
        };
        if !permitted {
            return Err(AdmitError::Mask(label()));
        }
    }
    Ok(())
}
