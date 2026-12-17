//! Driver selection, the Open edge and the package header extensions (DRV-2).
//!
//! An application selects its driver in `program.driver`, outside its library
//! content, so the selection never bears on its encoding. A driver declares
//! exactly one `Open` dependency, its client. Field bounds and provider inputs
//! and operations are signed header tables; any of them, or a driver, makes
//! the package encoding 8.
use super::{SourceLocation, ceiling, names, package_name_refusal, published};
use crate::package_content::{Id, Root, toolchain_major};
use crate::package_dir::module_path;
use hirsel_config_schema::pkg_v1 as cfg;
use hirsel_core_ids::DefPath;
use hirsel_core_ids::field_bounds::{BoundEndpoint, FieldBoundDecl};
use hirsel_core_layout::driver_abi::inventory::Call;
use hirsel_core_layout::driver_abi::{
    ExtendedDeclarations, OperationParam, OperationSignature, PackageEncoding,
    PackageExtensionFacts, ParamMode, ProviderAbi, ProviderBinding, ProviderInputDecl,
    ProviderOperationDecl, ProviderProtocolDecl,
};
use std::collections::BTreeMap;

/// The package a driver selection names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriverTarget {
    /// A package the toolchain supplies.
    Toolchain(Id),
    /// A workspace member at a path relative to the selecting manifest.
    Member(Id, String),
    /// Exactly this published root.
    Published(Id, Root, Option<SourceLocation>),
}

impl DriverTarget {
    pub fn id(&self) -> &Id {
        match self {
            Self::Toolchain(id) | Self::Member(id, _) | Self::Published(id, ..) => id,
        }
    }
}

/// `program.driver`: the selected driver and the authority ceiling its code and
/// its closed dependencies run under. Every target kind, the toolchain's
/// included, carries a ceiling read by the same rule as a published binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriverSelection {
    pub target: DriverTarget,
    pub ceiling: u32,
}

/// Read `program.driver`. Only a closed, named package can be selected.
pub(super) fn selection(
    binding: cfg::Dependency,
    tolerant: bool,
) -> Result<DriverSelection, String> {
    let field = "program.driver";
    let (target, authority) = match binding {
        cfg::Dependency::Toolchain {
            package,
            major,
            authority,
        } => {
            match toolchain_major(&package) {
                Some(supplied) if supplied != major => {
                    return Err(format!(
                        "{field}: the toolchain has {package}@{supplied}, not {package}@{major}"
                    ));
                }
                None if !tolerant => {
                    return Err(format!("{field}: {package:?} is not a toolchain package"));
                }
                _ => {}
            }
            (
                DriverTarget::Toolchain(Id {
                    name: package,
                    major,
                }),
                authority,
            )
        }
        cfg::Dependency::Path {
            package,
            major,
            path,
            authority,
        } => {
            if !(names::scoped(&package) || names::local(&package)) {
                return Err(package_name_refusal(
                    &format!("{field}.package"),
                    &package,
                    "a scoped or local name",
                    |fixed| names::scoped(fixed) || names::local(fixed),
                ));
            }
            (
                DriverTarget::Member(
                    Id {
                        name: package,
                        major,
                    },
                    path,
                ),
                authority,
            )
        }
        cfg::Dependency::Published {
            package,
            major,
            root,
            locator,
            authority,
        } => {
            if !names::scoped(&package) {
                return Err(package_name_refusal(
                    &format!("{field}.package"),
                    &package,
                    "a scoped name",
                    names::scoped,
                ));
            }
            let (root, source) = published(&root, locator, field)?;
            (
                DriverTarget::Published(
                    Id {
                        name: package,
                        major,
                    },
                    root,
                    source,
                ),
                authority,
            )
        }
        cfg::Dependency::Inherit => {
            return Err(format!(
                "{field}: a driver selection names its package; Inherit has no alias to expand"
            ));
        }
        cfg::Dependency::Open => {
            return Err(format!(
                "{field}: Open designates a driver's client, not a driver"
            ));
        }
    };
    Ok(DriverSelection {
        target,
        ceiling: ceiling(&authority, field)?,
    })
}

/// A driver's one entry choice (`program.entry`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriverEntry {
    /// The driver's own process entry, under the module and function defaults.
    Process,
    /// The primary Host export `key`, optionally paired with the client
    /// producer: a function of the client, as a module path after the Open
    /// alias (`configure` for `client.configure`).
    Hosted {
        key: String,
        produce: Option<Vec<String>>,
    },
    /// No process or grant-bearing entry: Host and Public exports only.
    ExportsOnly,
}

/// A `Public` or `Host` export: who may invoke it and the function it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Callable {
    pub call: Call,
    pub path: DefPath,
}

/// A `Public` or `Host` export. Only a driver has private entries; an
/// application may still name its own Public callables.
pub(super) fn callable(
    call: Call,
    path: DefPath,
    open_alias: Option<&str>,
    field: &str,
) -> Result<Callable, String> {
    if call == Call::Host && open_alias.is_none() {
        return Err(format!(
            "{field}.role: a Host export belongs to a driver, which declares an Open dependency"
        ));
    }
    Ok(Callable { call, path })
}

/// Read a driver's `program.entry` against its exports: the rules of the
/// driver inventory that the manifest alone decides. `None` for a package
/// that is not a driver, which declares no entry.
pub(super) fn entry(
    program: Option<&cfg::Program>,
    open_alias: Option<&str>,
    callables: &BTreeMap<String, Callable>,
) -> Result<Option<DriverEntry>, String> {
    let declared = program.and_then(|p| p.entry.as_ref());
    let Some(alias) = open_alias else {
        return match declared {
            Some(_) => Err(
                "program.entry: only a driver, which declares an Open dependency, chooses an entry"
                    .into(),
            ),
            None => Ok(None),
        };
    };
    let entry = match declared {
        None | Some(cfg::Entry::Process) => return Ok(Some(DriverEntry::Process)),
        Some(cfg::Entry::ExportsOnly) => DriverEntry::ExportsOnly,
        Some(cfg::Entry::Hosted { key, produce }) => {
            let produce = produce
                .as_deref()
                .map(|selector| {
                    module_path(selector)
                        .filter(|parts| parts.len() >= 2 && parts[0] == alias)
                        .map(|parts| parts[1..].to_vec())
                        .ok_or_else(|| {
                            format!(
                                "program.entry: produce {selector:?} is not a function of the client, {alias}.<function>"
                            )
                        })
                })
                .transpose()?;
            DriverEntry::Hosted {
                key: key.clone(),
                produce,
            }
        }
    };
    check_entry(&entry, callables)?;
    // Without a process entry, the process defaults name nothing.
    let program = program.expect("an entry is declared on a program");
    for (field, value) in [("module", &program.module), ("function", &program.function)] {
        if value.is_some() {
            return Err(format!(
                "program.{field}: a driver without a process entry names no process target"
            ));
        }
    }
    Ok(Some(entry))
}

/// The rules a driver's entry holds against its exports, whether read from its
/// manifest or from its installed content: a Hosted entry names a Host export,
/// and an ExportsOnly driver declares at least one.
pub(crate) fn check_entry(
    entry: &DriverEntry,
    callables: &BTreeMap<String, Callable>,
) -> Result<(), String> {
    let host = |c: &Callable| c.call == Call::Host;
    match entry {
        DriverEntry::Process => Ok(()),
        DriverEntry::ExportsOnly if !callables.values().any(host) => {
            Err("program.entry: an ExportsOnly driver declares at least one Host export".into())
        }
        DriverEntry::ExportsOnly => Ok(()),
        DriverEntry::Hosted { key, produce } => {
            if !callables.get(key).is_some_and(host) {
                return Err(format!(
                    "program.entry: Hosted({key:?}) does not name a Host export of program.exports"
                ));
            }
            if produce.as_ref().is_some_and(Vec::is_empty) {
                return Err("program.entry: produce names no function of the client".into());
            }
            Ok(())
        }
    }
}

/// A driver's host protocol (`program.protocol`): the provider it serves, the
/// protocol version, and each private reference key bound to a client
/// function, as a module path after the Open alias (`register` for
/// `client.register`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriverProtocol {
    pub provider: String,
    pub version: u32,
    pub references: BTreeMap<String, Vec<String>>,
}

/// A client function selector `<open alias>.<function>`, as the module path
/// after the alias.
fn client_function(selector: &str, alias: &str, field: &str) -> Result<Vec<String>, String> {
    module_path(selector)
        .filter(|parts| parts.len() >= 2 && parts[0] == alias)
        .map(|parts| parts[1..].to_vec())
        .ok_or_else(|| {
            format!("{field}: {selector:?} is not a function of the client, {alias}.<function>")
        })
}

/// Read `program.protocol`. Only a driver declares one; its provider is one of
/// the driver's closed dependency aliases.
pub(super) fn protocol(
    program: Option<&cfg::Program>,
    open_alias: Option<&str>,
    closed: &dyn Fn(&str) -> bool,
) -> Result<Option<DriverProtocol>, String> {
    let Some(declared) = program.and_then(|p| p.protocol.as_ref()) else {
        return Ok(None);
    };
    let Some(alias) = open_alias else {
        return Err(
            "program.protocol: only a driver, which declares an Open dependency, serves a host protocol"
                .into(),
        );
    };
    let mut references = BTreeMap::new();
    for (key, selector) in &declared.references {
        let field = format!("program.protocol.references.{key}");
        if references
            .insert(key.clone(), client_function(selector, alias, &field)?)
            .is_some()
        {
            return Err(format!("{field}: the key is declared twice"));
        }
    }
    let protocol = DriverProtocol {
        provider: declared.provider.clone(),
        version: declared.version,
        references,
    };
    check_protocol(&protocol, closed)?;
    Ok(Some(protocol))
}

/// The rules a driver's protocol holds, whether read from its manifest or from
/// its installed content: a closed provider alias, a positive version, and
/// references that each name a client function under a nonempty key.
pub(crate) fn check_protocol(
    protocol: &DriverProtocol,
    closed: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    let provider = &protocol.provider;
    if !closed(provider) {
        return Err(format!(
            "program.protocol.provider: {provider:?} is not a closed dependency alias"
        ));
    }
    if protocol.version == 0 {
        return Err("program.protocol.version: a protocol version is at least 1".into());
    }
    for (key, path) in &protocol.references {
        if key.is_empty() || path.is_empty() {
            return Err(format!(
                "program.protocol.references.{key}: names no function of the client"
            ));
        }
    }
    Ok(())
}

/// A driver's protocol against the protocol its provider package `provider`
/// declares: the version is the provider's exactly, and every Host export
/// `host` names is one of the provider's phases.
pub(crate) fn check_served<'a>(
    protocol: &DriverProtocol,
    host: impl IntoIterator<Item = &'a str>,
    provider: Option<&ProviderProtocolDecl>,
) -> Result<(), String> {
    let alias = &protocol.provider;
    let provider = provider.ok_or_else(|| {
        format!("program.protocol.provider: {alias} declares no provider protocol")
    })?;
    if protocol.version != provider.version {
        return Err(format!(
            "program.protocol.version: {alias} provides protocol version {}, not {}",
            provider.version, protocol.version
        ));
    }
    for key in host {
        if provider.phase_bit(key).is_none() {
            return Err(format!(
                "program.exports.{key}: a Host export is a phase of {alias}, which declares no phase {key:?}"
            ));
        }
    }
    Ok(())
}

/// The header tables a package manifest declares, in canonical order. Every
/// module a row names is a source module of the package.
pub(super) fn declarations(
    bounds: Option<Vec<cfg::FieldBound>>,
    inputs: Option<Vec<(String, cfg::Input)>>,
    provider: Option<cfg::Provider>,
    operations: Option<Vec<(String, cfg::Operation)>>,
    sources: &BTreeMap<String, Vec<String>>,
) -> Result<ExtendedDeclarations, String> {
    let own = |field: String, module: &str| -> Result<String, String> {
        let parts = module_path(module)
            .ok_or_else(|| format!("{field}: {module:?} is not a module path"))?;
        if !sources.values().any(|path| *path == parts) {
            return Err(format!(
                "{field}: module {module} is not a source module of this package"
            ));
        }
        Ok(module.to_owned())
    };
    let endpoint = |end: cfg::BoundEnd, field: String| -> Result<BoundEndpoint, String> {
        Ok(match end {
            cfg::BoundEnd::Literal(value) => BoundEndpoint::Literal(value),
            cfg::BoundEnd::Constant { module, name } => BoundEndpoint::Constant {
                module: own(field, &module)?,
                name,
            },
        })
    };
    let bounds = bounds
        .unwrap_or_default()
        .into_iter()
        .map(|bound| {
            let cfg::FieldBound::Unsigned {
                module,
                record,
                field,
                min,
                max,
            } = bound;
            let at = format!("bounds.{module}.{record}.{field}");
            Ok(FieldBoundDecl::Unsigned {
                module: own(format!("{at}.module"), &module)?,
                min: endpoint(min, format!("{at}.min"))?,
                max: endpoint(max, format!("{at}.max"))?,
                record,
                field,
            })
        })
        .collect::<Result<_, String>>()?;
    let provider_inputs = inputs
        .unwrap_or_default()
        .into_iter()
        .map(|(key, input)| {
            Ok(ProviderInputDecl {
                module: own(format!("provider_inputs.{key}.module"), &input.module)?,
                name: input.name,
                binding: match input.binding {
                    cfg::InputBinding::Named => ProviderBinding::Named,
                    cfg::InputBinding::Singleton => ProviderBinding::Singleton,
                    cfg::InputBinding::HostOnly => ProviderBinding::HostOnly,
                },
                abi: ProviderAbi::HandleV1,
                key,
            })
        })
        .collect::<Result<_, String>>()?;
    let provider_operations = operations
        .unwrap_or_default()
        .into_iter()
        .map(|(key, operation)| {
            let at = format!("provider_operations.{key}");
            Ok(ProviderOperationDecl {
                module: own(format!("{at}.module"), &operation.module)?,
                origin: own(format!("{at}.origin"), &operation.origin)?,
                function: operation.function,
                signature: OperationSignature {
                    generics: operation.generics.unwrap_or_default(),
                    params: operation
                        .params
                        .into_iter()
                        .map(|param| OperationParam {
                            name: param.name,
                            ty: param.ty,
                            mode: match param.mode {
                                None | Some(cfg::ParamMode::Plain) => ParamMode::Plain,
                                Some(cfg::ParamMode::Mut) => ParamMode::Mut,
                                Some(cfg::ParamMode::Take) => ParamMode::Take,
                            },
                        })
                        .collect(),
                    result: operation.result,
                },
                authority: operation.authority.unwrap_or_default(),
                resources: operation.resources,
                phases: operation.phases,
                pools: operation.pools,
                effects: operation.effects,
                abi_revision: operation.abi_revision,
                key,
            })
        })
        .collect::<Result<_, String>>()?;
    ExtendedDeclarations {
        bounds,
        provider_inputs,
        provider_operations,
        provider: provider.map(|provider| ProviderProtocolDecl {
            version: provider.version,
            phases: provider.phases,
            resources: provider.resources,
        }),
    }
    .canonical()
    .map_err(|error| error.to_string())
}

/// What a parsed package declares that bears on its encoding. The driver
/// selection is program settings and is deliberately absent.
pub(super) fn facts(
    open_alias: Option<&str>,
    driver_program: bool,
    declarations: &ExtendedDeclarations,
) -> PackageExtensionFacts {
    PackageExtensionFacts {
        open_edge: open_alias.is_some(),
        driver_program,
        bounds: !declarations.bounds.is_empty(),
        provider_inputs: !declarations.provider_inputs.is_empty(),
        provider_operations: !declarations.provider_operations.is_empty(),
        provider_protocol: declarations.provider.is_some(),
        // No manifest form grants a dependency edge authority over a provider input yet.
        provider_authority_edge: false,
    }
}

/// The one encoding the package must use.
pub(super) fn encoding(
    facts: PackageExtensionFacts,
    open_alias: Option<&str>,
) -> Result<PackageEncoding, String> {
    facts.required_encoding().map_err(|error| match open_alias {
        Some(alias) => format!("dependencies.{alias}: {error}; declare program"),
        None => error.to_string(),
    })
}
