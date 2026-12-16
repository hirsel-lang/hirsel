//! The driver inventory of one bound release, built from the checked driver
//! (DRV-3 "Function inventory", "Resolve host references once").
//!
//! The inputs are what the check already holds: the driver's package content
//! (its entry choice, its host protocol and its Public and Host exports), each
//! protocol reference resolved to one checked function, the checked headers of the
//! launch phases, and the PROG-9 identity and code address of every function
//! the release names. Each function is recorded by the identity bytes its
//! descriptor carries and the revision of its code address; machine addresses
//! never enter the inventory.
//!
//! Every export keeps the `Call` its package content declares, and a reference
//! is recorded only under the protocol, so neither a Host entry nor a
//! reference can become a public callable here.

use super::launch::{grant_binding_plan, produce_pair};
use super::{
    Call, ClosedType, DriverAbiError, DriverInventory, Entry, ExportEntry, FunctionHeader,
    FunctionIdentity, GrantBindingPlan, HeaderParam, InternalReference, LaunchError, LaunchPlan,
    ProjectionDigest, Protocol, ProviderImport, ResultLayout, RootAbi, SlotAbi,
};
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_ir::Identity;
use hirsel_pkg::package_content::DriverContent;
use hirsel_pkg::package_manifest::DriverEntry;
use std::collections::{BTreeMap, BTreeSet};

/// The checked header of one function: its ordered parameters and the arms of
/// its PROG-3 `Result`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedHeader {
    pub params: Vec<HeaderParam>,
    pub ok: ClosedType,
    pub error: ClosedType,
}

/// What the check holds for one bound driver release.
pub struct CheckedDriver<'a> {
    pub content: &'a DriverContent,
    /// The client function `produce` resolved to, when the entry names one.
    pub producer: Option<&'a DefPath>,
    /// The compiled launch thunk of the primary and its producer.
    pub launch: Option<&'a DefPath>,
    /// The function each protocol reference of the content resolved to, by
    /// reference key: one public, non-generic function of the client.
    pub references: &'a BTreeMap<String, DefPath>,
    /// The Host exports other than the primary that are launch phases; each
    /// is projected onto the primary's own inputs. Other Host exports are
    /// grant-free.
    pub phases: &'a BTreeSet<String>,
    /// The checked headers of the primary, its producer and every phase.
    pub headers: &'a BTreeMap<DefPath, CheckedHeader>,
    /// The closed identity of `()`.
    pub unit: &'a ClosedType,
    /// The content root the protocol's provider alias resolved to.
    pub provider_root: Option<[u8; 32]>,
    /// The PROG-9 identity bytes of a checked concrete function
    /// (`Program::function_code_identity`).
    pub identity: &'a dyn Fn(&DefPath) -> Option<Vec<u8>>,
    /// The code address of every function the release names.
    pub addresses: &'a BTreeMap<Identity, ContentHash>,
    /// The result place of the hosted root at a path as linked, when its
    /// PACK-15 adapter takes one word per given slot and writes a plain
    /// `Result` with a one-byte direct tag.
    pub roots: &'a dyn Fn(&DefPath, &[SlotAbi]) -> Option<ResultLayout>,
    pub imports: &'a [ProviderImport],
    pub projections: &'a [ProjectionDigest],
}

/// Why a checked driver has no inventory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckedDriverError {
    /// A named function is not a checked concrete function.
    Unidentified(DefPath),
    /// A named function has no code address in the release.
    Unaddressed(DefPath),
    /// The content declares a protocol whose provider alias resolved to no
    /// package content root.
    ProviderRoot,
    /// A launch phase or the producer has no checked header.
    Header(DefPath),
    /// The entry's `produce` and the resolved producer disagree.
    Producer,
    /// A protocol reference key the content declares and the check did not
    /// resolve, or one the check resolved that the content does not declare.
    Reference(String),
    /// A phase is not a Host export other than the primary, or the driver has
    /// no hosted entry.
    Phase(String),
    /// A hosted root, by key, is not callable with one `u64` word per slot
    /// and a plain one-byte-tagged result place.
    Root(String),
    Launch(LaunchError),
    Abi(DriverAbiError),
}

impl From<LaunchError> for CheckedDriverError {
    fn from(error: LaunchError) -> Self {
        Self::Launch(error)
    }
}

impl From<DriverAbiError> for CheckedDriverError {
    fn from(error: DriverAbiError) -> Self {
        Self::Abi(error)
    }
}

/// The PROG-9 identity bytes of the concrete function at `path` and the
/// revision of its code address.
fn function_identity(
    driver: &CheckedDriver<'_>,
    path: &DefPath,
) -> Result<FunctionIdentity, CheckedDriverError> {
    let identity =
        (driver.identity)(path).ok_or_else(|| CheckedDriverError::Unidentified(path.clone()))?;
    let address = driver
        .addresses
        .get(&Identity::plain(path.clone()))
        .ok_or_else(|| CheckedDriverError::Unaddressed(path.clone()))?;
    Ok(FunctionIdentity {
        identity,
        revision: hirsel_core_ir::code_revision(*address).0,
    })
}

/// The canonical inventory of a checked driver.
pub fn build_inventory(driver: &CheckedDriver<'_>) -> Result<DriverInventory, CheckedDriverError> {
    let identity = |path: &DefPath| function_identity(driver, path);
    let callables = &driver.content.callables;
    let exports = callables
        .iter()
        .map(|(key, callable)| {
            Ok(ExportEntry {
                key: key.clone(),
                call: callable.call,
                function: identity(&callable.path)?,
            })
        })
        .collect::<Result<Vec<_>, CheckedDriverError>>()?;
    let declared = driver.content.protocol.as_ref();
    let declared_keys: BTreeSet<_> = declared.iter().flat_map(|p| p.references.keys()).collect();
    let resolved_keys: BTreeSet<_> = driver.references.keys().collect();
    if let Some(key) = declared_keys.symmetric_difference(&resolved_keys).next() {
        return Err(CheckedDriverError::Reference((*key).clone()));
    }
    let open_alias = &driver.content.open_alias;
    let protocol = declared
        .map(|protocol| {
            Ok::<_, CheckedDriverError>(Protocol {
                provider: protocol.provider.clone(),
                root: driver
                    .provider_root
                    .ok_or(CheckedDriverError::ProviderRoot)?,
                version: protocol.version,
                references: (protocol.references.iter())
                    .map(|(key, parts)| {
                        Ok(InternalReference {
                            key: key.clone(),
                            selector: format!("{open_alias}.{}", parts.join(".")),
                            function: identity(&driver.references[key])?,
                        })
                    })
                    .collect::<Result<_, CheckedDriverError>>()?,
            })
        })
        .transpose()?;
    let (entry, launch) = match &driver.content.entry {
        DriverEntry::Process | DriverEntry::ExportsOnly if driver.producer.is_some() => {
            return Err(CheckedDriverError::Producer);
        }
        DriverEntry::Process | DriverEntry::ExportsOnly if !driver.phases.is_empty() => {
            let phase = driver.phases.first().expect("nonempty");
            return Err(CheckedDriverError::Phase(phase.clone()));
        }
        DriverEntry::Process => (Entry::Process, None),
        DriverEntry::ExportsOnly => (Entry::ExportsOnly, None),
        DriverEntry::Hosted { key, produce } => {
            let header = |path: &DefPath| {
                let checked = driver
                    .headers
                    .get(path)
                    .ok_or_else(|| CheckedDriverError::Header(path.clone()))?;
                Ok::<_, CheckedDriverError>(FunctionHeader {
                    function: identity(path)?,
                    params: checked.params.clone(),
                    ok: checked.ok.clone(),
                    error: checked.error.clone(),
                })
            };
            let host = |key: &str| {
                callables
                    .get(key)
                    .filter(|callable| callable.call == Call::Host)
                    .ok_or_else(|| CheckedDriverError::Phase(key.to_owned()))
            };
            let primary = header(&host(key)?.path)?;
            let producer = match (produce, driver.producer) {
                (Some(_), Some(path)) => Some(header(path)?),
                (None, None) => None,
                _ => return Err(CheckedDriverError::Producer),
            };
            let mut phases = Vec::with_capacity(driver.phases.len());
            for phase in driver.phases {
                if phase == key {
                    return Err(CheckedDriverError::Phase(phase.clone()));
                }
                phases.push((phase.as_str(), header(&host(phase)?.path)?));
            }
            let pair = match (&producer, driver.launch) {
                (Some(producer), Some(launch)) => Some(produce_pair(
                    &primary,
                    producer,
                    identity(launch)?,
                    driver.unit,
                )?),
                (None, None) => None,
                _ => return Err(CheckedDriverError::Producer),
            };
            let phases: Vec<_> = phases.iter().map(|(key, h)| (*key, h)).collect();
            let grants = grant_binding_plan(&primary, producer.as_ref(), &phases)?;
            let root = driver.launch.unwrap_or(&host(key)?.path);
            let roots = root_abis(driver, (key, root), &grants, pair.as_ref(), callables)?;
            (
                Entry::Hosted {
                    key: key.clone(),
                    produce: producer.map(|producer| producer.function),
                },
                Some(LaunchPlan {
                    pair,
                    grants,
                    roots,
                }),
            )
        }
    };
    Ok(DriverInventory {
        entry,
        protocol,
        exports,
        launch,
        imports: driver.imports.to_vec(),
        projections: driver.projections.to_vec(),
    }
    .canonical()?)
}

/// The call shape of each hosted root: `primary` under the hosted key, whose
/// words are the plan's slots, and each projected export, whose words are the
/// primary's at its projected ordinals. A slot of a core grant type is that
/// kind's next grant; every other slot takes a provider word.
fn root_abis(
    driver: &CheckedDriver<'_>,
    (key, primary): (&str, &DefPath),
    grants: &GrantBindingPlan,
    pair: Option<&super::ProducePair>,
    callables: &BTreeMap<String, hirsel_pkg::package_manifest::Callable>,
) -> Result<Vec<RootAbi>, CheckedDriverError> {
    let mut next = BTreeMap::<u8, u32>::new();
    let slots: Vec<SlotAbi> = (grants.slots.iter())
        .enumerate()
        .map(|(i, slot)| {
            if pair.is_some_and(|p| i < p.driver_inputs as usize)
                && let Some(input) = super::ExecutionInput::of(&slot.ty)
            {
                return SlotAbi::Execution(input);
            }
            match std::str::from_utf8(&slot.ty.0)
                .ok()
                .and_then(hirsel_pkg::grant::kind_of_type)
            {
                Some(kind) => {
                    let count = next.entry(kind).or_default();
                    *count += 1;
                    SlotAbi::Grant {
                        kind,
                        index: *count - 1,
                    }
                }
                None => SlotAbi::Provider,
            }
        })
        .collect();
    let root = |key: &str, path: &DefPath, slots: Vec<SlotAbi>| {
        let result =
            (driver.roots)(path, &slots).ok_or_else(|| CheckedDriverError::Root(key.to_owned()))?;
        Ok::<_, CheckedDriverError>(RootAbi {
            key: key.to_owned(),
            result,
            slots,
        })
    };
    let mut roots = Vec::with_capacity(grants.projections.len() + 1);
    for projection in &grants.projections {
        let path = &callables[&projection.key].path;
        let ordinals = projection.primary_ordinals.iter();
        roots.push(root(
            &projection.key,
            path,
            ordinals.map(|&o| slots[o as usize]).collect(),
        )?);
    }
    roots.push(root(key, primary, slots)?);
    Ok(roots)
}
