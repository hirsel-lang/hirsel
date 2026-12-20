//! Package encoding 8 (DRV-2): a driver's `Open` alias, entry, host protocol and exports, and
//! the header declarations (field bounds, provider inputs and operations)
//! follow the encoding 7 items. A package with neither a driver nor a
//! declaration keeps encoding 7 byte for byte, so each package has exactly one
//! canonical encoding.
use super::*;
use crate::package_manifest::{Callable, DriverEntry, DriverProtocol};
use hirsel_core_ids::{DefPath, ItemPath};
use hirsel_core_layout::driver_abi::ExtendedDeclarations;
use hirsel_core_layout::driver_abi::inventory::Call;

/// The encoding that carries a [`ContentExtension`].
pub const EXTENDED_CONTENT_VERSION: u64 = 8;

/// What encoding 8 adds to canonical library content.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContentExtension {
    /// The package's driver half, when it is a driver.
    pub driver: Option<DriverContent>,
    /// Field bounds and provider inputs and operations, in canonical order.
    pub declarations: ExtendedDeclarations,
}

/// What an installed driver's host needs from its content: the client alias,
/// the entry choice, the host protocol it serves and the Public and Host
/// exports it may call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriverContent {
    /// The driver's one `Open` alias: its client, bound per selecting
    /// application and never among the closed bindings.
    pub open_alias: String,
    pub entry: DriverEntry,
    /// The provider, version and client references of its host protocol.
    pub protocol: Option<DriverProtocol>,
    /// The Public and Host exports by key, each a function of the driver.
    pub callables: BTreeMap<String, Callable>,
}

impl ContentExtension {
    pub(super) fn is_empty(&self) -> bool {
        self.driver.is_none() && self.declarations.is_empty()
    }

    fn open_alias(&self) -> Option<&str> {
        self.driver
            .as_ref()
            .map(|driver| driver.open_alias.as_str())
    }

    /// The one encoding version content with this extension is written in.
    pub(super) fn version(&self) -> u64 {
        if self.is_empty() {
            CONTENT_VERSION
        } else {
            EXTENDED_CONTENT_VERSION
        }
    }

    pub(super) fn encode(&self, out: &mut Writer) {
        if self.is_empty() {
            return;
        }
        out.text(self.open_alias().unwrap_or(""));
        out.frame(&self.declarations.encode());
        let Some(driver) = &self.driver else {
            return;
        };
        match &driver.entry {
            DriverEntry::Process => out.number(0),
            DriverEntry::Hosted { key, produce } => {
                out.number(1);
                out.text(key);
                match produce {
                    None => out.number(0),
                    Some(parts) => {
                        out.number(1);
                        out.module(parts);
                    }
                }
            }
            DriverEntry::ExportsOnly => out.number(2),
        }
        match &driver.protocol {
            None => out.number(0),
            Some(protocol) => {
                out.number(1);
                out.text(&protocol.provider);
                out.number(protocol.version as usize);
                out.number(protocol.references.len());
                for (key, parts) in &protocol.references {
                    out.text(key);
                    out.module(parts);
                }
            }
        }
        out.number(driver.callables.len());
        for (key, callable) in &driver.callables {
            out.text(key);
            out.number(match callable.call {
                Call::Public => 0,
                Call::Host => 1,
            });
            out.module(&callable.path.0.modules);
            out.text(&callable.path.0.name);
        }
    }

    /// Read the encoding 8 items. Encoding 8 with neither a driver nor a
    /// declaration is refused, as are an alias a closed binding already holds
    /// and a driver entry its exports do not satisfy.
    pub(super) fn decode(
        input: &mut Reader<'_>,
        version: u64,
        id: &Id,
        bindings: &BTreeMap<String, (Id, Binding)>,
    ) -> Result<Self, String> {
        if version == CONTENT_VERSION {
            return Ok(Self::default());
        }
        let alias = input.text()?;
        let open_alias = match alias {
            "" => None,
            alias if alias == "core" || !names::alias(alias) => {
                return Err(format!("bad Open alias {alias:?}"));
            }
            alias if bindings.contains_key(alias) => {
                return Err(format!("Open alias {alias} is also a closed binding"));
            }
            alias => Some(alias.to_owned()),
        };
        let declarations = ExtendedDeclarations::decode(input.frame()?)
            .map_err(|e| format!("bad header declarations: {e}"))?;
        let driver = open_alias
            .map(|open_alias| DriverContent::decode(input, open_alias, id))
            .transpose()?;
        let extension = Self {
            driver,
            declarations,
        };
        if extension.is_empty() {
            return Err(format!(
                "encoding {EXTENDED_CONTENT_VERSION} carries no Open alias or header declarations"
            ));
        }
        Ok(extension)
    }
}

impl DriverContent {
    fn decode(input: &mut Reader<'_>, open_alias: String, id: &Id) -> Result<Self, String> {
        let entry = match input.number(2)? {
            0 => DriverEntry::Process,
            1 => {
                let key = input.text()?.to_owned();
                let produce = match input.number(1)? {
                    0 => None,
                    _ => Some(input.module()?),
                };
                DriverEntry::Hosted { key, produce }
            }
            _ => DriverEntry::ExportsOnly,
        };
        let protocol = match input.number(1)? {
            0 => None,
            _ => {
                let provider = input.text()?.to_owned();
                let version = input.number(u32::MAX.into())? as u32;
                let mut references = BTreeMap::new();
                for _ in 0..input.count()? {
                    let key = input.text()?.to_owned();
                    ordered(
                        references.last_key_value().map(|(k, _)| k),
                        &key,
                        "protocol references",
                        &key,
                    )?;
                    references.insert(key, input.module()?);
                }
                let protocol = DriverProtocol {
                    provider,
                    version,
                    references,
                };
                // Member content carries its closed bindings only once packed,
                // so the provider is held to a closed alias spelling here.
                crate::package_manifest::check_driver_protocol(&protocol, &|alias| {
                    alias != open_alias && names::alias(alias)
                })?;
                Some(protocol)
            }
        };
        let mut callables = BTreeMap::new();
        for _ in 0..input.count()? {
            let key = input.text()?.to_owned();
            ordered(
                callables.last_key_value().map(|(k, _)| k),
                &key,
                "driver exports",
                &key,
            )?;
            if key.is_empty() || key == "main" {
                return Err(format!("bad driver export key {key:?}"));
            }
            let call = match input.number(1)? {
                0 => Call::Public,
                _ => Call::Host,
            };
            let modules = input.module()?;
            let name = input.text()?.to_owned();
            if modules.is_empty() || module_path(&name).is_none_or(|parts| parts.len() != 1) {
                return Err(format!("bad function of driver export {key}"));
            }
            let path = DefPath::from(ItemPath {
                package: PackageId {
                    name: id.name.clone(),
                    version: id.major.to_string(),
                },
                modules,
                name,
            });
            callables.insert(key, Callable { call, path });
        }
        crate::package_manifest::check_driver_entry(&entry, &callables)?;
        Ok(Self {
            open_alias,
            entry,
            protocol,
            callables,
        })
    }
}
