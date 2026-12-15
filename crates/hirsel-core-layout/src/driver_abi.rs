//! Driver and provider ABI records shared by the compiler, the package reader,
//! the runtime and admission (DRV-2 to DRV-6).
//!
//! This module holds the signed package header extensions (field bounds,
//! provider inputs and provider operations), the canonical package encoding
//! rule that decides between v7 and v8, the opaque `HandleV1` designation and
//! its issuing table, and, in [`inventory`], the typed driver inventory with
//! its launch pair and grant binding plan. Every record has one canonical
//! encoding; a reader refuses unsorted or duplicate keys, non-minimal numbers
//! and trailing bytes. No record names a framework: provider, module and type
//! spellings are package data.

mod codec;
pub mod inventory;
pub mod release;
mod root_abi;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod two_client_fixtures;

use codec::{Reader, Writer};
use std::num::NonZeroU32;

/// Why a driver or provider record was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriverAbiError {
    /// The bytes are not a canonical encoding.
    Malformed(String),
    /// Two rows share a key that must be unique.
    Duplicate(String),
    /// Rows are not in canonical key order.
    Unsorted(String),
    /// A row is well formed but breaks a declaration rule.
    Invalid(String),
    /// The package encoding version does not match its declarations.
    Encoding(String),
}

impl std::fmt::Display for DriverAbiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed(what) => write!(f, "malformed driver record: {what}"),
            Self::Duplicate(what) => write!(f, "duplicate {what}"),
            Self::Unsorted(what) => write!(f, "{what} are not in canonical order"),
            Self::Invalid(what) | Self::Encoding(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for DriverAbiError {}

fn invalid(what: impl Into<String>) -> DriverAbiError {
    DriverAbiError::Invalid(what.into())
}

fn nonempty(text: &str, what: &str) -> Result<(), DriverAbiError> {
    if text.is_empty() {
        Err(invalid(format!("{what} is empty")))
    } else {
        Ok(())
    }
}

/// Refuse keys that are not strictly increasing: equal neighbours are
/// duplicates, decreasing ones are out of canonical order.
pub(crate) fn sorted_unique<K: Ord + std::fmt::Debug>(
    keys: impl IntoIterator<Item = K>,
    what: &str,
) -> Result<(), DriverAbiError> {
    let mut previous: Option<K> = None;
    for key in keys {
        if let Some(before) = &previous {
            match before.cmp(&key) {
                std::cmp::Ordering::Less => {}
                std::cmp::Ordering::Equal => {
                    return Err(DriverAbiError::Duplicate(format!("{what} {key:?}")));
                }
                std::cmp::Ordering::Greater => {
                    return Err(DriverAbiError::Unsorted(what.to_owned()));
                }
            }
        }
        previous = Some(key);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// HandleV1

/// Bytes of a `HandleV1` word in guest memory and registers.
pub const HANDLE_V1_SIZE: usize = 8;
/// Alignment of a `HandleV1` word.
pub const HANDLE_V1_ALIGN: usize = 8;
/// Low bits of the word: the slot index in the issuing execution's table.
pub const HANDLE_V1_INDEX_BITS: u32 = 32;
/// High bits of the word: the slot generation. Generation 0 is never issued, so
/// a zeroed word never designates a live slot.
pub const HANDLE_V1_GENERATION_BITS: u32 = 32;

/// An opaque provider designation: a slot index and generation scoped to the
/// issuing execution's provider table (DRV-6).
///
/// Only [`HandleTable::issue`] creates one. It has no public constructor, no
/// conversion from bits and no serialization; copying copies the designation
/// only. The guest sees [`HandleV1::abi_word`] and every use goes back through
/// [`HandleTable::get`], which checks the live generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C, align(8))]
pub struct HandleV1 {
    index: u32,
    generation: NonZeroU32,
}

const _: () = assert!(std::mem::size_of::<HandleV1>() == HANDLE_V1_SIZE);
const _: () = assert!(std::mem::align_of::<HandleV1>() == HANDLE_V1_ALIGN);
const _: () = assert!(HANDLE_V1_INDEX_BITS + HANDLE_V1_GENERATION_BITS == 64);

impl HandleV1 {
    /// The word passed to guest code: generation in the high half, index in the low.
    pub fn abi_word(self) -> u64 {
        (u64::from(self.generation.get()) << HANDLE_V1_INDEX_BITS) | u64::from(self.index)
    }

    fn from_word(word: u64) -> Option<Self> {
        let generation = NonZeroU32::new((word >> HANDLE_V1_INDEX_BITS) as u32)?;
        Some(Self {
            index: word as u32,
            generation,
        })
    }
}

/// Why a handle was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleError {
    /// The word has generation 0 or an index this table never issued.
    Unknown,
    /// The slot was retired after this designation was issued.
    Stale,
    /// Every index is in use or permanently retired.
    Exhausted,
}

struct Slot<T> {
    /// The generation of the live value, or of the next issue when vacant.
    generation: NonZeroU32,
    value: Option<T>,
}

/// One execution's provider table. Retiring a slot advances its generation
/// before the index can be reused, so a stale designation never aliases a new
/// value. A slot whose generation space is spent is retired for good.
pub struct HandleTable<T> {
    slots: Vec<Slot<T>>,
    vacant: Vec<u32>,
}

impl<T> Default for HandleTable<T> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            vacant: Vec::new(),
        }
    }
}

impl<T> HandleTable<T> {
    pub fn issue(&mut self, value: T) -> Result<HandleV1, HandleError> {
        if let Some(index) = self.vacant.pop() {
            let slot = &mut self.slots[index as usize];
            slot.value = Some(value);
            return Ok(HandleV1 {
                index,
                generation: slot.generation,
            });
        }
        let index = u32::try_from(self.slots.len()).map_err(|_| HandleError::Exhausted)?;
        let generation = NonZeroU32::MIN;
        self.slots.push(Slot {
            generation,
            value: Some(value),
        });
        Ok(HandleV1 { index, generation })
    }

    fn slot(&self, handle: HandleV1) -> Result<&Slot<T>, HandleError> {
        let slot = self
            .slots
            .get(handle.index as usize)
            .ok_or(HandleError::Unknown)?;
        if slot.generation != handle.generation || slot.value.is_none() {
            return Err(HandleError::Stale);
        }
        Ok(slot)
    }

    pub fn get(&self, handle: HandleV1) -> Result<&T, HandleError> {
        Ok(self.slot(handle)?.value.as_ref().expect("live slot"))
    }

    /// Resolve a word returned by guest code.
    pub fn get_word(&self, word: u64) -> Result<&T, HandleError> {
        self.get(HandleV1::from_word(word).ok_or(HandleError::Unknown)?)
    }

    /// Take the value and retire the designation.
    pub fn retire(&mut self, handle: HandleV1) -> Result<T, HandleError> {
        self.slot(handle)?;
        let slot = &mut self.slots[handle.index as usize];
        let value = slot.value.take().expect("live slot");
        match slot.generation.checked_add(1) {
            Some(next) => {
                slot.generation = next;
                self.vacant.push(handle.index);
            }
            // The generation space is spent: never reissue this index.
            None => {}
        }
        Ok(value)
    }

    #[cfg(test)]
    fn set_generation(&mut self, index: u32, generation: NonZeroU32) {
        self.slots[index as usize].generation = generation;
    }
}

// ---------------------------------------------------------------------------
// Provider inputs, grant requests and operations

/// How an entry parameter of a provider input type is supplied (DRV-6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProviderBinding {
    /// One approved binding per parameter.
    Named,
    /// At most one parameter and one matching request.
    Singleton,
    /// At most one parameter, supplied by an authorized host role, never a user grant.
    HostOnly,
}

impl ProviderBinding {
    fn tag(self) -> u64 {
        match self {
            Self::Named => 0,
            Self::Singleton => 1,
            Self::HostOnly => 2,
        }
    }

    fn from_tag(tag: u64) -> Result<Self, DriverAbiError> {
        Ok(match tag {
            0 => Self::Named,
            1 => Self::Singleton,
            2 => Self::HostOnly,
            _ => return Err(DriverAbiError::Malformed("provider binding tag".into())),
        })
    }
}

/// The value ABI of a provider input. Only `HandleV1` exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProviderAbi {
    HandleV1,
}

impl ProviderAbi {
    fn from_tag(tag: u64) -> Result<Self, DriverAbiError> {
        match tag {
            0 => Ok(Self::HandleV1),
            _ => Err(DriverAbiError::Malformed("provider ABI tag".into())),
        }
    }
}

/// `provider_inputs` row: an opaque, representation-free nominal type owned by
/// the declaring provider package.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProviderInputDecl {
    pub key: String,
    pub module: String,
    pub name: String,
    pub binding: ProviderBinding,
    pub abi: ProviderAbi,
}

impl ProviderInputDecl {
    fn validate(&self) -> Result<(), DriverAbiError> {
        nonempty(&self.key, "provider input key")?;
        nonempty(&self.module, "provider input module")?;
        nonempty(&self.name, "provider input type name")
    }

    fn encode(&self, out: &mut Writer) {
        out.text(&self.key);
        out.text(&self.module);
        out.text(&self.name);
        out.number(self.binding.tag());
        out.number(0);
    }

    fn decode(input: &mut Reader<'_>) -> Result<Self, DriverAbiError> {
        Ok(Self {
            key: input.text()?,
            module: input.text()?,
            name: input.text()?,
            binding: ProviderBinding::from_tag(input.number()?)?,
            abi: ProviderAbi::from_tag(input.number()?)?,
        })
    }
}

/// The largest canonical policy payload a grant request carries.
pub const PROVIDER_POLICY_MAX: usize = 64 * 1024;

/// `Provider(provider, input, parameter, policy)` in `Program.grants`. The
/// provider is a closed dependency alias; the policy is validated against the
/// provider's pinned schema by the provider, and bounded here.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProviderGrantRequest {
    pub provider: String,
    pub input: String,
    pub parameter: String,
    pub policy: Vec<u8>,
}

impl ProviderGrantRequest {
    pub fn validate(&self) -> Result<(), DriverAbiError> {
        nonempty(&self.provider, "grant provider")?;
        nonempty(&self.input, "grant provider input")?;
        nonempty(&self.parameter, "grant parameter")?;
        if self.policy.len() > PROVIDER_POLICY_MAX {
            return Err(invalid(format!(
                "grant policy for {} is {} bytes, over {PROVIDER_POLICY_MAX}",
                self.parameter,
                self.policy.len()
            )));
        }
        Ok(())
    }
}

/// How a parameter is passed: plainly, as `mut`, or as a final owned `take`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ParamMode {
    Plain,
    Mut,
    Take,
}

impl ParamMode {
    pub(crate) fn tag(self) -> u64 {
        match self {
            Self::Plain => 0,
            Self::Mut => 1,
            Self::Take => 2,
        }
    }

    pub(crate) fn from_tag(tag: u64) -> Result<Self, DriverAbiError> {
        Ok(match tag {
            0 => Self::Plain,
            1 => Self::Mut,
            2 => Self::Take,
            _ => return Err(DriverAbiError::Malformed("parameter mode tag".into())),
        })
    }
}

/// One operand of a provider operation. `ty` is the type as declared in the
/// provider module; generic operations name their type parameters there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperationParam {
    pub name: String,
    pub ty: String,
    pub mode: ParamMode,
}

/// A closed signature (no `generics`) or a checked generic one instantiated at
/// each reached use.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperationSignature {
    pub generics: Vec<String>,
    pub params: Vec<OperationParam>,
    pub result: String,
}

impl OperationSignature {
    pub fn is_closed(&self) -> bool {
        self.generics.is_empty()
    }
}

/// `provider_operations` row: a typed import bound to a declaration in the
/// provider's own module. The installed provider inventory must match it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProviderOperationDecl {
    pub key: String,
    pub module: String,
    pub function: String,
    pub signature: OperationSignature,
    /// Ordinals of the operands that must carry the authority to use the
    /// operation, strictly increasing.
    pub authority: Vec<u32>,
    /// The private module of the provider that alone may originate the import.
    pub origin: String,
    /// The provider's resource classes the operation may acquire or transfer,
    /// by name, sorted and unique.
    pub resources: Vec<String>,
    /// The provider's phases the operation may run in, by name, sorted and unique.
    pub phases: Vec<String>,
    /// Pools (packed, dedicated, offline) the operation may be loaded into.
    pub pools: u64,
    pub effects: u64,
    /// Stable ABI revision, at least 1.
    pub abi_revision: u32,
}

impl ProviderOperationDecl {
    fn validate(&self) -> Result<(), DriverAbiError> {
        nonempty(&self.key, "provider operation key")?;
        nonempty(&self.module, "provider operation module")?;
        nonempty(&self.function, "provider operation function")?;
        nonempty(&self.origin, "provider operation origin")?;
        nonempty(&self.signature.result, "provider operation result")?;
        if self.abi_revision == 0 {
            return Err(invalid(format!(
                "provider operation {} has ABI revision 0",
                self.key
            )));
        }
        let mut generics: Vec<&String> = self.signature.generics.iter().collect();
        generics.sort();
        sorted_unique(generics, "operation type parameter")?;
        let mut names: Vec<&String> = self.signature.params.iter().map(|p| &p.name).collect();
        names.sort();
        sorted_unique(names, "operation parameter")?;
        sorted_unique(self.authority.iter(), "authority operand")?;
        sorted_unique(&self.phases, "operation phase")?;
        sorted_unique(&self.resources, "operation resource class")?;
        if let Some(&last) = self.authority.last()
            && last as usize >= self.signature.params.len()
        {
            return Err(invalid(format!(
                "provider operation {} names authority operand {last} of {}",
                self.key,
                self.signature.params.len()
            )));
        }
        Ok(())
    }

    fn encode(&self, out: &mut Writer) {
        out.text(&self.key);
        out.text(&self.module);
        out.text(&self.function);
        out.number(self.signature.generics.len() as u64);
        for generic in &self.signature.generics {
            out.text(generic);
        }
        out.number(self.signature.params.len() as u64);
        for param in &self.signature.params {
            out.text(&param.name);
            out.text(&param.ty);
            out.number(param.mode.tag());
        }
        out.text(&self.signature.result);
        out.number(self.authority.len() as u64);
        for &operand in &self.authority {
            out.number(operand.into());
        }
        out.text(&self.origin);
        names_encode(out, &self.resources);
        names_encode(out, &self.phases);
        out.number(self.pools);
        out.number(self.effects);
        out.number(self.abi_revision.into());
    }

    fn decode(input: &mut Reader<'_>) -> Result<Self, DriverAbiError> {
        let key = input.text()?;
        let module = input.text()?;
        let function = input.text()?;
        let generics = (0..input.count()?)
            .map(|_| input.text())
            .collect::<Result<_, _>>()?;
        let params = (0..input.count()?)
            .map(|_| {
                Ok(OperationParam {
                    name: input.text()?,
                    ty: input.text()?,
                    mode: ParamMode::from_tag(input.number()?)?,
                })
            })
            .collect::<Result<_, DriverAbiError>>()?;
        let result = input.text()?;
        let authority = (0..input.count()?)
            .map(|_| input.u32())
            .collect::<Result<_, _>>()?;
        Ok(Self {
            key,
            module,
            function,
            signature: OperationSignature {
                generics,
                params,
                result,
            },
            authority,
            origin: input.text()?,
            resources: names_decode(input)?,
            phases: names_decode(input)?,
            pools: input.number()?,
            effects: input.number()?,
            abi_revision: input.u32()?,
        })
    }
}

fn names_encode(out: &mut Writer, names: &[String]) {
    out.number(names.len() as u64);
    for name in names {
        out.text(name);
    }
}

fn names_decode(input: &mut Reader<'_>) -> Result<Vec<String>, DriverAbiError> {
    (0..input.count()?).map(|_| input.text()).collect()
}

/// The most phases or resource classes a provider declares: admission lowers a
/// set of them to a 64-bit mask.
pub const PROVIDER_NAMES_MAX: usize = 64;

/// The revision of the rule that lowers a set of declared names to a mask: bit
/// `i` is the `i`th name in canonical order. Provider evidence binds it.
pub const PROVIDER_MASK_LOWERING: u32 = 1;

/// A provider package's host protocol: its version and the names of its host
/// phases and resource classes, each sorted and unique. Its operations cite
/// these names; no author states a bit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ProviderProtocolDecl {
    pub version: u32,
    pub phases: Vec<String>,
    pub resources: Vec<String>,
}

impl ProviderProtocolDecl {
    fn validate(&self) -> Result<(), DriverAbiError> {
        if self.version == 0 {
            return Err(invalid("provider protocol version 0"));
        }
        for (names, what) in [
            (&self.phases, "provider phase"),
            (&self.resources, "provider resource class"),
        ] {
            if names.len() > PROVIDER_NAMES_MAX {
                return Err(invalid(format!(
                    "{} {what}s; at most {PROVIDER_NAMES_MAX}",
                    names.len()
                )));
            }
            for name in names {
                nonempty(name, what)?;
            }
            sorted_unique(names, what)?;
        }
        Ok(())
    }

    /// The mask of the phases `names`; `None` when one is undeclared.
    pub fn phase_mask(&self, names: &[String]) -> Option<u64> {
        lower(&self.phases, names)
    }

    /// The bit of the phase `name`; `None` when it is undeclared.
    pub fn phase_bit(&self, name: &str) -> Option<u64> {
        bit(&self.phases, name)
    }

    /// The mask of the resource classes `names`; `None` when one is undeclared.
    pub fn resource_mask(&self, names: &[String]) -> Option<u64> {
        lower(&self.resources, names)
    }

    fn encode(&self, out: &mut Writer) {
        out.number(self.version.into());
        names_encode(out, &self.phases);
        names_encode(out, &self.resources);
    }

    fn decode(input: &mut Reader<'_>) -> Result<Self, DriverAbiError> {
        Ok(Self {
            version: input.u32()?,
            phases: names_decode(input)?,
            resources: names_decode(input)?,
        })
    }
}

fn bit(declared: &[String], name: &str) -> Option<u64> {
    let index = declared.binary_search_by(|d| d.as_str().cmp(name)).ok()?;
    Some(1u64 << index)
}

fn lower(declared: &[String], names: &[String]) -> Option<u64> {
    names
        .iter()
        .try_fold(0, |mask, name| Some(mask | bit(declared, name)?))
}

// ---------------------------------------------------------------------------
// Field bounds (LANG-22)

/// One end of an inclusive unsigned interval.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum BoundEndpoint {
    Literal(u64),
    /// A same-package typed constant of the field's type.
    Constant {
        module: String,
        name: String,
    },
}

impl BoundEndpoint {
    fn encode(&self, out: &mut Writer) {
        match self {
            Self::Literal(value) => {
                out.number(0);
                out.number(*value);
            }
            Self::Constant { module, name } => {
                out.number(1);
                out.text(module);
                out.text(name);
            }
        }
    }

    fn decode(input: &mut Reader<'_>) -> Result<Self, DriverAbiError> {
        Ok(match input.number()? {
            0 => Self::Literal(input.number()?),
            1 => Self::Constant {
                module: input.text()?,
                name: input.text()?,
            },
            _ => return Err(DriverAbiError::Malformed("bound endpoint tag".into())),
        })
    }

    fn validate(&self) -> Result<(), DriverAbiError> {
        match self {
            Self::Literal(_) => Ok(()),
            Self::Constant { module, name } => {
                nonempty(module, "bound constant module")?;
                nonempty(name, "bound constant name")
            }
        }
    }
}

/// `bounds` row: a checked inclusive interval on an unsigned record field of
/// the declaring package. Checking resolves the path, field ordinal and
/// constants; this record refuses what is wrong without resolution.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum FieldBoundDecl {
    Unsigned {
        module: String,
        record: String,
        field: String,
        min: BoundEndpoint,
        max: BoundEndpoint,
    },
}

impl FieldBoundDecl {
    /// The field the bound applies to: its canonical key.
    pub fn field_key(&self) -> (&str, &str, &str) {
        match self {
            Self::Unsigned {
                module,
                record,
                field,
                ..
            } => (module, record, field),
        }
    }

    fn validate(&self) -> Result<(), DriverAbiError> {
        let Self::Unsigned {
            module,
            record,
            field,
            min,
            max,
        } = self;
        nonempty(module, "bound module")?;
        nonempty(record, "bound record")?;
        nonempty(field, "bound field")?;
        min.validate()?;
        max.validate()?;
        if let (BoundEndpoint::Literal(low), BoundEndpoint::Literal(high)) = (min, max)
            && low > high
        {
            return Err(invalid(format!(
                "bound on {module}.{record}.{field} is reversed: {low}..={high}"
            )));
        }
        Ok(())
    }

    fn encode(&self, out: &mut Writer) {
        let Self::Unsigned {
            module,
            record,
            field,
            min,
            max,
        } = self;
        out.number(0);
        out.text(module);
        out.text(record);
        out.text(field);
        min.encode(out);
        max.encode(out);
    }

    fn decode(input: &mut Reader<'_>) -> Result<Self, DriverAbiError> {
        match input.number()? {
            0 => Ok(Self::Unsigned {
                module: input.text()?,
                record: input.text()?,
                field: input.text()?,
                min: BoundEndpoint::decode(input)?,
                max: BoundEndpoint::decode(input)?,
            }),
            _ => Err(DriverAbiError::Malformed("field bound tag".into())),
        }
    }
}

// ---------------------------------------------------------------------------
// The v8 header extensions

/// The signed package header tables that v8 adds beside the driver program.
/// Each table is in canonical key order with unique keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtendedDeclarations {
    pub bounds: Vec<FieldBoundDecl>,
    pub provider_inputs: Vec<ProviderInputDecl>,
    pub provider_operations: Vec<ProviderOperationDecl>,
    /// The protocol a provider package serves; every operation cites its names.
    pub provider: Option<ProviderProtocolDecl>,
}

impl ExtendedDeclarations {
    /// Sort the tables into canonical order and check them.
    pub fn canonical(mut self) -> Result<Self, DriverAbiError> {
        self.bounds
            .sort_by(|a, b| a.field_key().cmp(&b.field_key()));
        self.provider_inputs.sort_by(|a, b| a.key.cmp(&b.key));
        self.provider_operations.sort_by(|a, b| a.key.cmp(&b.key));
        for operation in &mut self.provider_operations {
            operation.phases.sort();
            operation.resources.sort();
        }
        if let Some(provider) = &mut self.provider {
            provider.phases.sort();
            provider.resources.sort();
        }
        self.validate()?;
        Ok(self)
    }

    pub fn is_empty(&self) -> bool {
        self.bounds.is_empty()
            && self.provider_inputs.is_empty()
            && self.provider_operations.is_empty()
            && self.provider.is_none()
    }

    pub fn validate(&self) -> Result<(), DriverAbiError> {
        sorted_unique(
            self.bounds.iter().map(FieldBoundDecl::field_key),
            "field bound",
        )?;
        sorted_unique(
            self.provider_inputs.iter().map(|i| &i.key),
            "provider input",
        )?;
        sorted_unique(
            self.provider_operations.iter().map(|o| &o.key),
            "provider operation",
        )?;
        for bound in &self.bounds {
            bound.validate()?;
        }
        let mut types = Vec::with_capacity(self.provider_inputs.len());
        for input in &self.provider_inputs {
            input.validate()?;
            types.push((&input.module, &input.name));
        }
        types.sort();
        sorted_unique(types, "provider input type")?;
        if let Some(provider) = &self.provider {
            provider.validate()?;
        }
        for operation in &self.provider_operations {
            operation.validate()?;
            let Some(provider) = &self.provider else {
                return Err(invalid(format!(
                    "provider operation {} belongs to no provider protocol",
                    operation.key
                )));
            };
            for (names, declared, what) in [
                (&operation.phases, &provider.phases, "phase"),
                (&operation.resources, &provider.resources, "resource class"),
            ] {
                if let Some(name) = names.iter().find(|n| declared.binary_search(n).is_err()) {
                    return Err(invalid(format!(
                        "provider operation {} names {what} {name:?}, which the provider does not declare",
                        operation.key
                    )));
                }
            }
        }
        Ok(())
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Writer::default();
        out.number(self.bounds.len() as u64);
        for bound in &self.bounds {
            bound.encode(&mut out);
        }
        out.number(self.provider_inputs.len() as u64);
        for input in &self.provider_inputs {
            input.encode(&mut out);
        }
        out.number(self.provider_operations.len() as u64);
        for operation in &self.provider_operations {
            operation.encode(&mut out);
        }
        match &self.provider {
            None => out.number(0),
            Some(provider) => {
                out.number(1);
                provider.encode(&mut out);
            }
        }
        out.finish()
    }

    /// Read a canonical encoding; anything else is refused.
    pub fn decode(bytes: &[u8]) -> Result<Self, DriverAbiError> {
        let mut input = Reader::new(bytes);
        let bounds = (0..input.count()?)
            .map(|_| FieldBoundDecl::decode(&mut input))
            .collect::<Result<_, _>>()?;
        let provider_inputs = (0..input.count()?)
            .map(|_| ProviderInputDecl::decode(&mut input))
            .collect::<Result<_, _>>()?;
        let provider_operations = (0..input.count()?)
            .map(|_| ProviderOperationDecl::decode(&mut input))
            .collect::<Result<_, _>>()?;
        let provider = match input.number()? {
            0 => None,
            1 => Some(ProviderProtocolDecl::decode(&mut input)?),
            _ => {
                return Err(DriverAbiError::Malformed(
                    "provider protocol presence".into(),
                ));
            }
        };
        input.end()?;
        let declarations = Self {
            bounds,
            provider_inputs,
            provider_operations,
            provider,
        };
        declarations.validate()?;
        Ok(declarations)
    }
}

// ---------------------------------------------------------------------------
// Package encoding eligibility (DRV-2)

/// The two package content encodings. A package has exactly one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PackageEncoding {
    /// Closed libraries and programs with no extended declarations.
    V7,
    /// Drivers and packages with bounds, provider inputs or operations, or a
    /// provider authority edge.
    V8,
}

impl PackageEncoding {
    pub const fn version(self) -> u64 {
        match self {
            Self::V7 => 7,
            Self::V8 => 8,
        }
    }
}

/// What a package declares that bears on its encoding. An application that
/// only selects a driver has none of these: the selection lives in its program
/// settings, outside its library content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackageExtensionFacts {
    /// The package declares an `Open` dependency edge.
    pub open_edge: bool,
    /// The package declares a driver program (exports or protocol over its client).
    pub driver_program: bool,
    pub bounds: bool,
    pub provider_inputs: bool,
    pub provider_operations: bool,
    /// The package declares the host protocol it provides.
    pub provider_protocol: bool,
    /// A dependency edge carries authority over a provider input.
    pub provider_authority_edge: bool,
}

impl PackageExtensionFacts {
    /// The one encoding the package must use.
    pub fn required_encoding(self) -> Result<PackageEncoding, DriverAbiError> {
        if self.open_edge != self.driver_program {
            return Err(DriverAbiError::Encoding(
                if self.open_edge {
                    "an Open dependency requires a driver program"
                } else {
                    "a driver program requires exactly one Open dependency"
                }
                .into(),
            ));
        }
        let extended = self.driver_program
            || self.bounds
            || self.provider_inputs
            || self.provider_operations
            || self.provider_protocol
            || self.provider_authority_edge;
        Ok(if extended {
            PackageEncoding::V8
        } else {
            PackageEncoding::V7
        })
    }

    /// Admit a declared encoding version: v7 with extended declarations and v8
    /// without any are both refused.
    pub fn admit(self, version: u64) -> Result<PackageEncoding, DriverAbiError> {
        let required = self.required_encoding()?;
        if version == required.version() {
            return Ok(required);
        }
        Err(DriverAbiError::Encoding(match version {
            7 => "package encoding 7 cannot carry driver, bounds or provider declarations; use 8"
                .into(),
            8 => "package encoding 8 requires a driver, bounds or provider declarations; use 7"
                .into(),
            other => format!("unsupported package encoding {other}"),
        }))
    }
}
