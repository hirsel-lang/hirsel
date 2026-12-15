//! A selected driver's launch shape, checked with the program it drives
//! (DRV-3 "One driver entry", DRV-4 "Host operations", "Secondary
//! projections" and "The only variable input").
//!
//! The check resolves the producer and every protocol reference to one
//! function, reads the checked headers of the primary launch phase, its
//! producer and every other grant-bearing Host export, and refuses a pair or
//! projection the launch rules reject before any target is built. Every root
//! other than the primary is walked over the checked bodies' calls, and one
//! that reaches the producer is refused whatever the producer's arity.
//!
//! No code revisions exist here, so the identities the validation carries are
//! the PROG-9 identity bytes alone; the driver crate's `link_driver` records the
//! linked revisions.

use super::{
    CheckedHeader, ClosedType, FunctionHeader, FunctionIdentity, HeaderParam, LaunchError,
    ParamMode, grant_binding_plan, produce_pair,
};
use crate::CheckProduct;
use hirsel_core_front::{Mode, Program, TyKind, UNIT};
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::{DriverProgram, DriverProgramEntry};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// What a check resolved for its selected driver: what a
/// [`DriverLink`](super::DriverLink) takes beside the driver's content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedLaunch {
    /// The client function `produce` resolved to.
    pub producer: Option<DefPath>,
    /// The launch thunk of the primary and its producer, a module root of
    /// its own.
    pub launch: Option<DefPath>,
    /// The client function each protocol reference resolved to, by key.
    pub references: BTreeMap<String, DefPath>,
    /// The grant-bearing Host exports other than the primary.
    pub phases: BTreeSet<String>,
    /// The checked headers of the primary, its producer and every phase.
    pub headers: BTreeMap<DefPath, CheckedHeader>,
    /// The closed identity of `()`.
    pub unit: ClosedType,
    /// The content root the driver protocol's provider alias resolved to.
    pub provider_root: Option<[u8; 32]>,
}

fn resolve(p: &Program<'_>, paths: &[DefPath]) -> Option<DefPath> {
    paths
        .iter()
        .find(|path| p.function(path).is_some())
        .cloned()
}

fn closed(p: &Program<'_>, ty: hirsel_core_front::TyId) -> Result<ClosedType, String> {
    p.closed_type_text(ty)
        .map(|text| ClosedType(text.into_bytes()))
        .ok_or_else(|| "its header names an open type".to_owned())
}

/// The checked header of the function at `path`: its ordered parameters and
/// the arms of its PROG-3 `Result`.
fn header(p: &Program<'_>, path: &DefPath) -> Result<CheckedHeader, String> {
    let fd = p.function(path).ok_or("it is not a function")?;
    let params = (fd.params.iter())
        .map(|param| {
            Ok(HeaderParam {
                name: p.index.symbols.text(param.name).to_owned(),
                ty: closed(p, param.ty)?,
                mode: match param.mode {
                    Mode::Mut => ParamMode::Mut,
                    Mode::Take => ParamMode::Take,
                    Mode::View | Mode::Bytes | Mode::Steps => ParamMode::Plain,
                },
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let result = DefPath::from_full("core@1/core/Result").expect("core Result");
    match p.types.kind(fd.result) {
        TyKind::Adt(d, args) if p.decls[d.index()].path == result && args.len() == 2 => {
            Ok(CheckedHeader {
                params,
                ok: closed(p, args[0])?,
                error: closed(p, args[1])?,
            })
        }
        _ => Err("a launch call returns Result[T, E] (PROG-3)".into()),
    }
}

/// Whether any parameter of the function at `path` holds a grant.
/// Whether the Host export `path` takes a grant: a capability or `Args`
/// parameter. A payload that only holds a capability, such as a read-only
/// replay source, is a grant-free operation's private input.
fn grant_bearing(p: &Program<'_>, path: &DefPath) -> bool {
    (p.function(path)).is_some_and(|fd| fd.params.iter().any(|param| p.is_grant_input(param.ty)))
}

/// The calls from `root` to `target` over the checked bodies' calls, if any:
/// the least path in breadth-first order.
fn reach(product: &CheckProduct, root: &DefPath, target: &DefPath) -> Option<Vec<DefPath>> {
    let mut parent = BTreeMap::<&DefPath, Option<&DefPath>>::from([(root, None)]);
    let mut queue = VecDeque::from([root]);
    while let Some(path) = queue.pop_front() {
        if path == target {
            let mut chain = vec![path.clone()];
            let mut at = path;
            while let Some(Some(up)) = parent.get(at) {
                chain.push((*up).clone());
                at = up;
            }
            chain.reverse();
            return Some(chain);
        }
        let Some(body) = product.definitions.get(path) else {
            continue;
        };
        for call in &body.authority.calls {
            if !parent.contains_key(&call.definition) {
                parent.insert(&call.definition, Some(path));
                queue.push_back(&call.definition);
            }
        }
    }
    None
}

/// Check the launch shape of `driver` against the checked program `p`, whose
/// bodies `product` holds.
pub(crate) fn check(
    driver: &DriverProgram,
    p: &Program<'_>,
    product: &mut CheckProduct,
) -> Result<CheckedLaunch, String> {
    let label = &driver.label;
    let unresolved =
        |field: &str| format!("{label}: {field}: no client function of this name in the program");
    let references = (driver.references.iter())
        .map(|(key, paths)| {
            let path = resolve(p, paths)
                .ok_or_else(|| unresolved(&format!("program.protocol.references.{key}")))?;
            Ok((key.clone(), path))
        })
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    let unit = closed(p, UNIT)?;
    let (key, produce) = match &driver.entry {
        DriverProgramEntry::Process | DriverProgramEntry::ExportsOnly => {
            if let Some(key) =
                (driver.host.iter()).find_map(|(key, path)| grant_bearing(p, path).then_some(key))
            {
                return Err(format!(
                    "{label}: program.exports.{key}: a Process or ExportsOnly driver's Host export takes no grant; only a Hosted entry's launch phases receive grants"
                ));
            }
            return Ok(CheckedLaunch {
                producer: None,
                launch: None,
                references,
                phases: BTreeSet::new(),
                headers: BTreeMap::new(),
                unit,
                provider_root: driver.provider_root,
            });
        }
        DriverProgramEntry::Hosted { key, produce } => (key, produce),
    };
    let primary = driver
        .host
        .get(key)
        .ok_or_else(|| format!("{label}: program.entry: Hosted({key:?}) is not a Host export"))?;
    let producer = produce
        .as_ref()
        .map(|paths| resolve(p, paths).ok_or_else(|| unresolved("program.entry: produce")))
        .transpose()?;
    let phases: BTreeSet<String> = (driver.host.iter())
        .filter(|(phase, path)| *phase != key && grant_bearing(p, path))
        .map(|(phase, _)| phase.clone())
        .collect();
    let mut headers = BTreeMap::new();
    for path in std::iter::once(primary)
        .chain(&producer)
        .chain(phases.iter().map(|phase| &driver.host[phase]))
    {
        let checked = header(p, path).map_err(|why| format!("{label}: {path}: {why}"))?;
        headers.insert(path.clone(), checked);
    }
    let function = |path: &DefPath| {
        let checked = &headers[path];
        FunctionHeader {
            function: FunctionIdentity {
                identity: p.function_code_identity(path).unwrap_or_default(),
                revision: [0; 32],
            },
            params: checked.params.clone(),
            ok: checked.ok.clone(),
            error: checked.error.clone(),
        }
    };
    let refused = |error: LaunchError| format!("{label}: program.entry: {error}");
    let primary_header = function(primary);
    let producer_header = producer.as_ref().map(function);
    if let Some(producer) = &producer_header {
        let thunk = FunctionIdentity {
            identity: vec![],
            revision: [0; 32],
        };
        produce_pair(&primary_header, producer, thunk, &unit).map_err(refused)?;
    }
    let phase_headers: Vec<_> = (phases.iter())
        .map(|phase| (phase.as_str(), function(&driver.host[phase])))
        .collect();
    let phase_refs: Vec<_> = (phase_headers.iter())
        .map(|(phase, header)| (*phase, header))
        .collect();
    grant_binding_plan(&primary_header, producer_header.as_ref(), &phase_refs)
        .map_err(|error| format!("{label}: program.exports: {error}"))?;
    if let Some(producer) = &producer {
        let roots = (driver.host.iter())
            .chain(&driver.public)
            .filter(|(root, _)| *root != key);
        for (root, path) in roots {
            if let Some(chain) = reach(product, path, producer) {
                let error = LaunchError::ProducerReachable { root: root.clone() };
                let calls: Vec<_> = chain.iter().map(ToString::to_string).collect();
                return Err(format!(
                    "{label}: program.exports.{root}: {error}; offline roots never run client startup: {}",
                    calls.join(" -> ")
                ));
            }
        }
    }
    let launch = producer
        .as_ref()
        .map(|producer| crate::program_exports::bind_launch_thunk(product, p, primary, producer))
        .transpose()
        .map_err(|why| format!("{label}: program.entry: {why}"))?;
    Ok(CheckedLaunch {
        producer,
        launch,
        references,
        phases,
        headers,
        unit,
        provider_root: driver.provider_root,
    })
}
