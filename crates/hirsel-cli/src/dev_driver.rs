//! The two inputs a dev driver release is admitted under, each from
//! its own operator source and never from the release: the installed
//! provider's record and the operator's approval of the release identity.
use crate::launcher::pack_host::{DevDriverAdmission, DevDriverRefusal, DevModule};
use hirsel_cli_launcher::driver_release::{
    AdmittedDriver, Approval, DriverAuthority, DriverRefusal, Installation, ReleaseRefusal,
};
use hirsel_core_driver::driver_inventory::Call;
use hirsel_core_layout::driver_abi::ExtendedDeclarations;
use hirsel_core_layout::driver_abi::inventory::ClosedType;
use hirsel_rt_host::driver_host::{AdmitError, HostTypes, InstalledInput, InstalledProvider};
use std::path::Path;

/// The leading bytes of an installed provider record.
pub(super) const PROVIDER_RECORD_MAGIC: &[u8] = b"hirsel.driver-provider.v3";

/// One installed provider as the host registered it, and the closed type of
/// each primitive grant kind the host supplies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProviderRecord {
    pub(super) provider: InstalledProvider,
    pub(super) host: HostTypes,
}

impl ProviderRecord {
    #[cfg(test)]
    /// The record of a provider's declarations, its inputs and operations in
    /// key order and the protocol names it serves and permits in order.
    /// Repeated keys and undeclared names are refused.
    pub(super) fn new(mut provider: InstalledProvider, host: HostTypes) -> Result<Self, String> {
        provider.inputs.sort_by(|a, b| a.decl.key.cmp(&b.decl.key));
        provider.operations.sort_by(|a, b| a.key.cmp(&b.key));
        provider.phases.sort();
        provider.resources.sort();
        let record = Self { provider, host };
        record.provider.validate()?;
        Ok(record)
    }

    #[cfg(test)]
    pub(super) fn encode(&self) -> Vec<u8> {
        let provider = &self.provider;
        let mut out = PROVIDER_RECORD_MAGIC.to_vec();
        let field = |out: &mut Vec<u8>, bytes: &[u8]| {
            out.extend((bytes.len() as u64).to_le_bytes());
            out.extend(bytes);
        };
        field(&mut out, provider.provider.as_bytes());
        out.extend(provider.root);
        field(&mut out, &provider.declarations().encode());
        for input in &provider.inputs {
            field(&mut out, &input.ty.0);
        }
        for names in [&provider.phases, &provider.resources] {
            out.extend((names.len() as u64).to_le_bytes());
            for name in names {
                field(&mut out, name.as_bytes());
            }
        }
        out.extend((self.host.core.len() as u64).to_le_bytes());
        for ty in &self.host.core {
            field(&mut out, &ty.0);
        }
        out
    }

    /// Read a record in its one canonical encoding; anything else is refused.
    pub(super) fn decode(bytes: &[u8]) -> Result<Self, String> {
        let malformed = || MALFORMED.to_owned();
        let input = bytes
            .strip_prefix(PROVIDER_RECORD_MAGIC)
            .ok_or("the file is not an installed provider record")?;
        let mut reader = Reader { input };
        let provider = String::from_utf8(reader.field()?.to_vec()).map_err(|_| malformed())?;
        let root: [u8; 32] = reader.take(32)?.try_into().expect("32 bytes");
        let declarations = ExtendedDeclarations::decode(reader.field()?)
            .map_err(|error| format!("the provider record's declarations: {error}"))?;
        if !declarations.bounds.is_empty() {
            return Err("a provider record declares no field bounds".into());
        }
        let protocol = declarations
            .provider
            .ok_or("the provider record declares no provider protocol")?;
        let mut inputs = Vec::with_capacity(declarations.provider_inputs.len());
        for decl in declarations.provider_inputs {
            let ty = ClosedType(reader.field()?.to_vec());
            inputs.push(InstalledInput { decl, ty });
        }
        let mut names = || {
            (0..reader.count()?)
                .map(|_| String::from_utf8(reader.field()?.to_vec()).map_err(|_| malformed()))
                .collect::<Result<Vec<_>, String>>()
        };
        let phases = names()?;
        let resources = names()?;
        let core = (0..reader.count()?)
            .map(|_| Ok(ClosedType(reader.field()?.to_vec())))
            .collect::<Result<_, String>>()?;
        if !reader.input.is_empty() {
            return Err(malformed());
        }
        let record = Self {
            provider: InstalledProvider {
                provider,
                root,
                protocol,
                operations: declarations.provider_operations,
                inputs,
                phases,
                resources,
            },
            host: HostTypes { core },
        };
        record.provider.validate()?;
        Ok(record)
    }
}

const MALFORMED: &str = "the provider record is malformed";

struct Reader<'a> {
    input: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (head, rest) = (self.input).split_at_checked(n).ok_or(MALFORMED)?;
        self.input = rest;
        Ok(head)
    }

    fn number(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    /// A count no larger than the bytes left could hold.
    fn count(&mut self) -> Result<usize, String> {
        let count = self.number()?;
        usize::try_from(count)
            .ok()
            .filter(|&n| n <= self.input.len())
            .ok_or_else(|| MALFORMED.to_owned())
    }

    fn field(&mut self) -> Result<&'a [u8], String> {
        let n = self.count()?;
        self.take(n)
    }
}

/// What dev holds beside a driver release: each input from its own flag, so
/// a missing input stays missing.
#[derive(Clone, Debug, Default)]
pub(super) struct DriverInputs {
    pub(super) provider: Option<ProviderRecord>,
    pub(super) approval: Option<Approval>,
}

impl DriverInputs {
    pub(super) fn read(provider: Option<&Path>, approval: Option<&str>) -> Result<Self, String> {
        let provider = provider
            .map(|path| {
                let bytes = std::fs::read(path)
                    .map_err(|error| format!("--driver-provider {}: {error}", path.display()))?;
                ProviderRecord::decode(&bytes)
                    .map_err(|error| format!("--driver-provider {}: {error}", path.display()))
            })
            .transpose()?;
        let approval = approval
            .map(|text| {
                hirsel_core_ids::hex::decode_lower_32(text)
                    .map(Approval)
                    .ok_or("--driver-approval takes the approved release identity as 64 lowercase hex digits")
            })
            .transpose()?;
        Ok(Self { provider, approval })
    }

    /// The authority a driver release is admitted under: the installation
    /// the record describes and the approval, each only from its own flag.
    pub(super) fn authority(&self) -> DriverAuthority {
        DriverAuthority {
            installation: (self.provider.clone())
                .map(|record| Installation::new(record.provider, record.host)),
            approval: self.approval,
        }
    }
}

/// The pool dev's pack host serves a driver release in.
const PACKED_POOL: u64 = 1;

/// Admit the module of a vouched driver release, serving every Host export.
pub(super) fn bind(
    module: DevModule,
    admission: DevDriverAdmission,
) -> Result<AdmittedDriver, String> {
    let roots: Vec<String> = (admission.recipe().inventory.exports.iter())
        .filter(|export| export.call == Call::Host)
        .map(|export| export.key.clone())
        .collect();
    module
        .bind_driver(admission, &roots, PACKED_POOL)
        .map_err(refusal)
}

/// Why a driver release was refused, naming the flag an operator supplies.
pub(super) fn refusal(refusal: DevDriverRefusal) -> String {
    match refusal {
        DevDriverRefusal::Driver(DriverRefusal::NoInstallation) => {
            "a driver release is admitted only with its installed provider's record (--driver-provider)".into()
        }
        DevDriverRefusal::Driver(DriverRefusal::NoApproval) => {
            "a driver release is admitted only with the operator's approval of its release (--driver-approval)".into()
        }
        DevDriverRefusal::Driver(DriverRefusal::Release(ReleaseRefusal::Admit(
            AdmitError::Release,
        ))) => "--driver-approval approves another release than this one under the --driver-provider record".into(),
        DevDriverRefusal::Driver(DriverRefusal::Release(ReleaseRefusal::Admit(
            AdmitError::ProviderRoot,
        ))) => "the driver release's provider alias resolved to another package content root than the --driver-provider record's".into(),
        DevDriverRefusal::Recipe(why) | DevDriverRefusal::Module(why) => why,
        DevDriverRefusal::Driver(refusal) => format!("{refusal:?}"),
    }
}
