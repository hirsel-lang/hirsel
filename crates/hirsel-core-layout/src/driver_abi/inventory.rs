//! The typed driver inventory (DRV-3, DRV-4, DRV-5): the entry choice, host
//! protocol, sorted exports and internal references, the launch pair with its
//! ordered grant binding plan and per-export grant projections, provider
//! imports and per-root reachability digests.
//!
//! The driver has one explicit entry: a process entry, one hosted primary Host
//! export (optionally paired with the client producer), or exports only. Every
//! other Host export carries a grant projection onto the primary's own inputs
//! `D`, never onto the producer's inputs `P`; an export without one receives no
//! grants.
//!
//! Functions are named by their PROG-9 identity bytes and revision. Machine
//! addresses are meaningful only inside one linked image and never appear here,
//! so two projections of one release compare equal. The digest of an inventory
//! is computed over [`DriverInventory::encode`] under
//! [`DRIVER_INVENTORY_DIGEST_DOMAIN`] and is never a field of the record it hashes.

use super::codec::{Reader, Writer};
pub use super::root_abi::{ExecutionInput, MAX_ROOT_WORDS, ResultLayout, RootAbi, SlotAbi};
use super::{DriverAbiError, ParamMode, invalid, nonempty, root_abi, sorted_unique};

/// Leading text of an encoded inventory.
pub const DRIVER_INVENTORY_MAGIC: &str = "hirsel.driver-inventory";
/// Version of the inventory encoding.
pub const DRIVER_INVENTORY_VERSION: u64 = 5;
/// Content-hash domain of the inventory digest.
pub const DRIVER_INVENTORY_DIGEST_DOMAIN: &str = "hirsel.driver-inventory.v5";
/// Content-hash domain of the durable release identity: the inventory digest
/// and the provider evidence digest, never the machine artifact digest.
pub const DRIVER_RELEASE_DOMAIN: &str = "hirsel.driver-release.v1";

/// A concrete, non-generic function: its PROG-9 identity bytes and revision.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FunctionIdentity {
    pub identity: Vec<u8>,
    pub revision: [u8; 32],
}

impl FunctionIdentity {
    fn encode(&self, out: &mut Writer) {
        out.frame(&self.identity);
        out.raw(&self.revision);
    }

    fn decode(input: &mut Reader<'_>) -> Result<Self, DriverAbiError> {
        let identity = input.frame()?.to_vec();
        if identity.is_empty() {
            return Err(invalid("function identity is empty"));
        }
        Ok(Self {
            identity,
            revision: input.raw()?,
        })
    }
}

/// The canonical identity of a closed type after alias expansion, including its
/// nominal origin, arguments and lifetime restrictions. Spellings never compare.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClosedType(pub Vec<u8>);

/// One parameter of a checked header.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeaderParam {
    pub name: String,
    pub ty: ClosedType,
    pub mode: ParamMode,
}

impl HeaderParam {
    fn encode(&self, out: &mut Writer) {
        out.text(&self.name);
        out.frame(&self.ty.0);
        out.number(self.mode.tag());
    }

    fn decode(input: &mut Reader<'_>) -> Result<Self, DriverAbiError> {
        Ok(Self {
            name: input.text()?,
            ty: ClosedType(input.frame()?.to_vec()),
            mode: ParamMode::from_tag(input.number()?)?,
        })
    }
}

/// The checked header of a PROG-3 function returning `Result[ok, error]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionHeader {
    pub function: FunctionIdentity,
    pub params: Vec<HeaderParam>,
    pub ok: ClosedType,
    pub error: ClosedType,
}

/// Who may invoke an export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Call {
    /// A published callable under the public-call restrictions. No grant injection.
    Public,
    /// A private entry invoked only by the selected admitted host.
    Host,
}

/// One `exports` row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportEntry {
    pub key: String,
    pub call: Call,
    pub function: FunctionIdentity,
}

/// The driver's one entry choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A process entry under the ordinary module and function defaults.
    Process,
    /// The primary Host export `key`, optionally paired with the client producer.
    Hosted {
        key: String,
        produce: Option<FunctionIdentity>,
    },
    /// No process or grant-bearing entry; Host and Public exports only.
    ExportsOnly,
}

/// A host protocol reference: the identity of a function the host requires,
/// which is not callable by appearing here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternalReference {
    pub key: String,
    /// The source selector, e.g. `client.module_function`.
    pub selector: String,
    pub function: FunctionIdentity,
}

/// The driver's host protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Protocol {
    /// The closed dependency alias of the provider.
    pub provider: String,
    /// The content root of the package `provider` resolved to.
    pub root: [u8; 32],
    /// Positive protocol version.
    pub version: u32,
    pub references: Vec<InternalReference>,
}

/// The typed launch thunk for a primary phase and its producer. The host calls
/// `launch` as `(driver inputs..., producer inputs...) -> Result[(), error]`;
/// the compiled thunk calls the producer and moves its success value into the
/// primary, so the moved value never leaves the image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProducePair {
    pub primary: FunctionIdentity,
    pub producer: FunctionIdentity,
    /// The compiled thunk: the one host-callable root of the pair.
    pub launch: FunctionIdentity,
    /// `T`: the producer's success type and the primary's final `take`.
    pub moved: ClosedType,
    /// `E`: the single error type of both calls and of the thunk.
    pub error: ClosedType,
    /// Number of leading thunk parameters that are primary driver inputs.
    pub driver_inputs: u32,
    /// The thunk parameters: primary driver inputs, then producer inputs.
    pub thunk: Vec<HeaderParam>,
}

/// One CAP-4 slot of the launch signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantSlot {
    pub function: FunctionIdentity,
    /// The parameter ordinal within `function`.
    pub ordinal: u32,
    pub name: String,
    pub ty: ClosedType,
}

/// The proven projection of another Host export's grant inputs onto the
/// primary's own inputs `D`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantProjection {
    pub key: String,
    pub function: FunctionIdentity,
    /// `primary_ordinals[i]` is the primary ordinal of this export's parameter
    /// `i`, strictly increasing and below the number of driver inputs.
    pub primary_ordinals: Vec<u32>,
}

/// CAP-4 applied once to the primary driver inputs `D` followed by the
/// producer inputs `P`, excluding the moved value; and the projection of every
/// other grant-bearing Host export onto `D`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantBindingPlan {
    pub slots: Vec<GrantSlot>,
    /// Sorted by export key. An export without a projection receives no grants.
    pub projections: Vec<GrantProjection>,
}

/// The launch facts of a hosted entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchPlan {
    pub pair: Option<ProducePair>,
    pub grants: GrantBindingPlan,
    /// The call shape of each hosted root, sorted by key.
    pub roots: Vec<RootAbi>,
}

/// A typed provider import the driver's reached code uses.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProviderImport {
    pub provider: String,
    pub operation: String,
    pub abi_revision: u32,
}

/// The reachability projection digest of one root.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProjectionDigest {
    pub root: String,
    pub digest: [u8; 32],
}

/// The closed driver inventory of one bound release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriverInventory {
    pub entry: Entry,
    pub protocol: Option<Protocol>,
    /// Sorted by key.
    pub exports: Vec<ExportEntry>,
    pub launch: Option<LaunchPlan>,
    /// Sorted, unique.
    pub imports: Vec<ProviderImport>,
    /// Sorted by root, unique.
    pub projections: Vec<ProjectionDigest>,
}

impl DriverInventory {
    /// Sort every keyed table into canonical order and check the inventory.
    pub fn canonical(mut self) -> Result<Self, DriverAbiError> {
        self.exports.sort_by(|a, b| a.key.cmp(&b.key));
        if let Some(protocol) = &mut self.protocol {
            protocol.references.sort_by(|a, b| a.key.cmp(&b.key));
        }
        if let Some(launch) = &mut self.launch {
            launch.grants.projections.sort_by(|a, b| a.key.cmp(&b.key));
            launch.roots.sort_by(|a, b| a.key.cmp(&b.key));
        }
        self.imports.sort();
        self.projections.sort();
        self.validate()?;
        Ok(self)
    }

    /// The export with this key.
    pub fn export(&self, key: &str) -> Option<&ExportEntry> {
        self.exports
            .binary_search_by(|e| e.key.as_str().cmp(key))
            .ok()
            .map(|i| &self.exports[i])
    }

    /// Check canonical order and the DRV-3/DRV-4 declaration rules.
    pub fn validate(&self) -> Result<(), DriverAbiError> {
        sorted_unique(self.exports.iter().map(|e| &e.key), "export key")?;
        sorted_unique(self.imports.iter(), "provider import")?;
        sorted_unique(self.projections.iter().map(|p| &p.root), "projection root")?;
        for export in &self.exports {
            nonempty(&export.key, "export key")?;
        }
        let hosts = self.exports.iter().filter(|e| e.call == Call::Host).count();
        match &self.protocol {
            None if hosts > 0 => return Err(invalid("a Host export requires a protocol")),
            None if self.entry != Entry::Process => {
                return Err(invalid(
                    "a driver without a process entry requires a protocol",
                ));
            }
            None => {}
            Some(protocol) => {
                nonempty(&protocol.provider, "protocol provider")?;
                if protocol.version == 0 {
                    return Err(invalid("protocol version must be positive"));
                }
                sorted_unique(protocol.references.iter().map(|r| &r.key), "reference key")?;
                for reference in &protocol.references {
                    nonempty(&reference.key, "reference key")?;
                    nonempty(&reference.selector, "reference selector")?;
                }
                if self.entry == Entry::ExportsOnly && hosts == 0 {
                    return Err(invalid("an exports-only driver requires a Host export"));
                }
            }
        }
        match (&self.entry, &self.launch) {
            (Entry::Hosted { key, produce }, Some(launch)) => {
                self.validate_launch(key, produce.as_ref(), launch)
            }
            (Entry::Hosted { key, .. }, None) => {
                Err(invalid(format!("hosted entry {key} has no launch facts")))
            }
            (_, Some(_)) => Err(invalid("launch facts without a hosted entry")),
            (_, None) => Ok(()),
        }
    }

    fn validate_launch(
        &self,
        key: &str,
        produce: Option<&FunctionIdentity>,
        launch: &LaunchPlan,
    ) -> Result<(), DriverAbiError> {
        let primary = self
            .export(key)
            .filter(|e| e.call == Call::Host)
            .ok_or_else(|| invalid(format!("hosted entry {key} does not name a Host export")))?;
        match (produce, &launch.pair) {
            (None, None) => {}
            (Some(producer), Some(pair))
                if pair.primary == primary.function && &pair.producer == producer =>
            {
                if pair.driver_inputs as usize > pair.thunk.len() {
                    return Err(invalid("launch thunk is shorter than its driver inputs"));
                }
                // The producer runs only inside the primary's launch thunk.
                if self.exports.iter().any(|e| &e.function == producer) {
                    return Err(invalid("the producer cannot also be an export"));
                }
                if pair.launch.identity == pair.primary.identity
                    || pair.launch.identity == producer.identity
                    || self
                        .exports
                        .iter()
                        .any(|e| e.function.identity == pair.launch.identity)
                {
                    return Err(invalid(
                        "the launch thunk is a function of its own, never an export or either phase",
                    ));
                }
            }
            _ => {
                return Err(invalid(format!(
                    "hosted entry {key} and its produce pair disagree"
                )));
            }
        }
        let grants = &launch.grants;
        let mut names: Vec<&String> = grants.slots.iter().map(|s| &s.name).collect();
        names.sort();
        sorted_unique(names, "grant parameter name")?;
        let driver_inputs = grants
            .slots
            .iter()
            .take_while(|s| s.function == primary.function)
            .count();
        if let Some(pair) = &launch.pair {
            if driver_inputs != pair.driver_inputs as usize
                || grants.slots.len() != pair.thunk.len()
            {
                return Err(invalid(
                    "launch slots disagree with the driver and producer split",
                ));
            }
            for (i, slot) in grants.slots.iter().enumerate() {
                let (owner, ordinal) = if i < driver_inputs {
                    (&pair.primary, i)
                } else {
                    (&pair.producer, i - driver_inputs)
                };
                if &slot.function != owner || slot.ordinal as usize != ordinal {
                    return Err(invalid("launch slot has the wrong function or ordinal"));
                }
            }
        }
        sorted_unique(
            grants.projections.iter().map(|p| &p.key),
            "grant projection",
        )?;
        for projection in &grants.projections {
            let export = self
                .export(&projection.key)
                .filter(|e| e.call == Call::Host && e.key != key)
                .ok_or_else(|| {
                    invalid(format!(
                        "grant projection {} does not name another Host export",
                        projection.key
                    ))
                })?;
            if projection.function != export.function {
                return Err(invalid(format!(
                    "grant projection {} does not match its export",
                    projection.key
                )));
            }
            sorted_unique(projection.primary_ordinals.iter(), "projected ordinal")?;
            if let Some(&last) = projection.primary_ordinals.last()
                && last as usize >= driver_inputs
            {
                return Err(invalid(format!(
                    "grant projection {} reaches past the primary's own inputs",
                    projection.key
                )));
            }
        }
        root_abi::validate(key, grants, launch.pair.as_ref(), &launch.roots)
    }

    /// The canonical encoding. Refuses a record that is not canonical.
    pub fn encode(&self) -> Result<Vec<u8>, DriverAbiError> {
        self.validate()?;
        let mut out = Writer::default();
        out.text(DRIVER_INVENTORY_MAGIC);
        out.number(DRIVER_INVENTORY_VERSION);
        match &self.entry {
            Entry::Process => out.number(0),
            Entry::Hosted { key, produce } => {
                out.number(1);
                out.text(key);
                match produce {
                    None => out.flag(false),
                    Some(producer) => {
                        out.flag(true);
                        producer.encode(&mut out);
                    }
                }
            }
            Entry::ExportsOnly => out.number(2),
        }
        match &self.protocol {
            None => out.flag(false),
            Some(protocol) => {
                out.flag(true);
                out.text(&protocol.provider);
                out.raw(&protocol.root);
                out.number(protocol.version.into());
                out.number(protocol.references.len() as u64);
                for reference in &protocol.references {
                    out.text(&reference.key);
                    out.text(&reference.selector);
                    reference.function.encode(&mut out);
                }
            }
        }
        out.number(self.exports.len() as u64);
        for export in &self.exports {
            out.text(&export.key);
            out.number(match export.call {
                Call::Public => 0,
                Call::Host => 1,
            });
            export.function.encode(&mut out);
        }
        match &self.launch {
            None => out.flag(false),
            Some(launch) => {
                out.flag(true);
                encode_launch(&mut out, launch);
            }
        }
        out.number(self.imports.len() as u64);
        for import in &self.imports {
            out.text(&import.provider);
            out.text(&import.operation);
            out.number(import.abi_revision.into());
        }
        out.number(self.projections.len() as u64);
        for projection in &self.projections {
            out.text(&projection.root);
            out.raw(&projection.digest);
        }
        Ok(out.finish())
    }

    /// Read a canonical encoding; anything else is refused.
    pub fn decode(bytes: &[u8]) -> Result<Self, DriverAbiError> {
        let mut input = Reader::new(bytes);
        if input.text()? != DRIVER_INVENTORY_MAGIC {
            return Err(DriverAbiError::Malformed("not a driver inventory".into()));
        }
        let version = input.number()?;
        if version != DRIVER_INVENTORY_VERSION {
            return Err(DriverAbiError::Malformed(format!(
                "unsupported driver inventory version {version}"
            )));
        }
        let entry = match input.number()? {
            0 => Entry::Process,
            1 => Entry::Hosted {
                key: input.text()?,
                produce: optional(&mut input, FunctionIdentity::decode)?,
            },
            2 => Entry::ExportsOnly,
            _ => return Err(DriverAbiError::Malformed("entry tag".into())),
        };
        let protocol = if input.flag()? {
            let provider = input.text()?;
            let root = input.raw()?;
            let version = input.u32()?;
            let references = (0..input.count()?)
                .map(|_| {
                    Ok(InternalReference {
                        key: input.text()?,
                        selector: input.text()?,
                        function: FunctionIdentity::decode(&mut input)?,
                    })
                })
                .collect::<Result<_, DriverAbiError>>()?;
            Some(Protocol {
                provider,
                root,
                version,
                references,
            })
        } else {
            None
        };
        let exports = (0..input.count()?)
            .map(|_| {
                let key = input.text()?;
                let call = match input.number()? {
                    0 => Call::Public,
                    1 => Call::Host,
                    _ => return Err(DriverAbiError::Malformed("export call tag".into())),
                };
                Ok(ExportEntry {
                    key,
                    call,
                    function: FunctionIdentity::decode(&mut input)?,
                })
            })
            .collect::<Result<_, DriverAbiError>>()?;
        let launch = optional(&mut input, decode_launch)?;
        let imports = (0..input.count()?)
            .map(|_| {
                Ok(ProviderImport {
                    provider: input.text()?,
                    operation: input.text()?,
                    abi_revision: input.u32()?,
                })
            })
            .collect::<Result<_, DriverAbiError>>()?;
        let projections = (0..input.count()?)
            .map(|_| {
                Ok(ProjectionDigest {
                    root: input.text()?,
                    digest: input.raw()?,
                })
            })
            .collect::<Result<_, DriverAbiError>>()?;
        input.end()?;
        let inventory = Self {
            entry,
            protocol,
            exports,
            launch,
            imports,
            projections,
        };
        inventory.validate()?;
        Ok(inventory)
    }
}

fn optional<'a, T>(
    input: &mut Reader<'a>,
    read: impl FnOnce(&mut Reader<'a>) -> Result<T, DriverAbiError>,
) -> Result<Option<T>, DriverAbiError> {
    if input.flag()? {
        read(input).map(Some)
    } else {
        Ok(None)
    }
}

fn encode_launch(out: &mut Writer, launch: &LaunchPlan) {
    match &launch.pair {
        None => out.flag(false),
        Some(pair) => {
            out.flag(true);
            pair.primary.encode(out);
            pair.producer.encode(out);
            pair.launch.encode(out);
            out.frame(&pair.moved.0);
            out.frame(&pair.error.0);
            out.number(pair.driver_inputs.into());
            out.number(pair.thunk.len() as u64);
            for param in &pair.thunk {
                param.encode(out);
            }
        }
    }
    out.number(launch.grants.slots.len() as u64);
    for slot in &launch.grants.slots {
        slot.function.encode(out);
        out.number(slot.ordinal.into());
        out.text(&slot.name);
        out.frame(&slot.ty.0);
    }
    out.number(launch.grants.projections.len() as u64);
    for projection in &launch.grants.projections {
        out.text(&projection.key);
        projection.function.encode(out);
        out.number(projection.primary_ordinals.len() as u64);
        for &ordinal in &projection.primary_ordinals {
            out.number(ordinal.into());
        }
    }
    root_abi::encode(out, &launch.roots);
}

fn decode_launch(input: &mut Reader<'_>) -> Result<LaunchPlan, DriverAbiError> {
    let pair = optional(input, |input| {
        Ok(ProducePair {
            primary: FunctionIdentity::decode(input)?,
            producer: FunctionIdentity::decode(input)?,
            launch: FunctionIdentity::decode(input)?,
            moved: ClosedType(input.frame()?.to_vec()),
            error: ClosedType(input.frame()?.to_vec()),
            driver_inputs: input.u32()?,
            thunk: (0..input.count()?)
                .map(|_| HeaderParam::decode(input))
                .collect::<Result<_, _>>()?,
        })
    })?;
    let slots = (0..input.count()?)
        .map(|_| {
            Ok(GrantSlot {
                function: FunctionIdentity::decode(input)?,
                ordinal: input.u32()?,
                name: input.text()?,
                ty: ClosedType(input.frame()?.to_vec()),
            })
        })
        .collect::<Result<_, DriverAbiError>>()?;
    let projections = (0..input.count()?)
        .map(|_| {
            Ok(GrantProjection {
                key: input.text()?,
                function: FunctionIdentity::decode(input)?,
                primary_ordinals: (0..input.count()?)
                    .map(|_| input.u32())
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect::<Result<_, DriverAbiError>>()?;
    Ok(LaunchPlan {
        pair,
        grants: GrantBindingPlan { slots, projections },
        roots: root_abi::decode(input)?,
    })
}
