//! Validation artifacts (HCFG-VALIDATE-1): each `@validate` hook's closed call
//! graph is admitted when its declaration is checked, and the artifact's
//! identity follows the code the hook reaches, the report ABI and the cost
//! schedule. The schema source map is a separate product with its own digest:
//! a change that moves or documents a declaration changes only the map.
use std::collections::{HashMap, VecDeque};

use hirsel_core_eval::Revisions;
use hirsel_core_front::{SourceMapRow, ValidationHook};
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_ir::{Callee, FuncId, Identity, Inst, Module, RtOp};
use hirsel_core_layout::BuildTarget as Target;

use crate::CheckProduct;
use crate::comptime::Value;
use hirsel_core_ir::DataWitness;
use std::sync::Arc;
mod closed_ops;
use crate::instances::{InstanceSet, Units};

pub use hirsel_data::guest::component_digest;

/// The layout of `data.Check`'s findings and of `data.Report`.
pub const REPORT_ABI: u32 = 1;
/// HCFG-VALIDATE-1's price schedule.
pub const COST_SCHEDULE: u32 = 1;
pub const SOURCE_MAP_VERSION: u32 = 1;
const ARTIFACT_DOMAIN: &str = "hirsel validation artifact";
const SOURCE_MAP_DOMAIN: &str = "hirsel validation source map";

/// One hook's validation artifact identity on each target, and its source map.
#[derive(Clone, Debug)]
pub struct Artifact {
    pub ty: DefPath,
    pub hook: DefPath,
    /// By [`Target::ALL`]: the artifact's identity, absent where the hook is refused.
    pub digests: Vec<Option<ContentHash>>,
    pub source_map: SourceMap,
}

/// Where a schema's declarations, fields and rules are written. Editors and
/// `ValidatorFault` rule sites read it. It is no part of the artifact identity.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SourceMap {
    pub version: u32,
    pub rows: Vec<SourceMapRow>,
    pub digest: ContentHash,
}

impl SourceMap {
    fn new(rows: Vec<SourceMapRow>) -> Self {
        let bytes = serde_json::to_vec(&(SOURCE_MAP_VERSION, &rows)).unwrap();
        Self {
            version: SOURCE_MAP_VERSION,
            digest: ContentHash::of_parts(SOURCE_MAP_DOMAIN, [bytes.as_slice()]),
            rows,
        }
    }
}

impl CheckProduct {
    pub(crate) fn admit_checked_code(
        &mut self,
        constants: &[(DefPath, hirsel_core_resolve::Site)],
        hooks: &[ValidationHook],
    ) -> std::io::Result<()> {
        let refusals = self.constant_refusals(constants)?;
        self.diagnostics.extend(refusals);
        if hooks.is_empty() {
            return Ok(());
        }
        let (artifacts, refusals) = self.validation(hooks);
        self.validation = artifacts;
        self.diagnostics.extend(refusals);
        Ok(())
    }

    fn validation(
        &self,
        hooks: &[ValidationHook],
    ) -> (Vec<Artifact>, Vec<hirsel_core_resolve::Refusal>) {
        let mut artifacts = Vec::new();
        let mut refusals = Vec::new();
        for hook in hooks {
            let runs: Vec<_> = Target::ALL
                .iter()
                .map(|&target| {
                    self.validation_code(&hook.function, target)
                        .map(|(address, ..)| address)
                })
                .collect();
            let refused = runs.iter().find_map(|run| match run {
                Err(Refused::Code(cause)) => Some(cause),
                _ => None,
            });
            if let Some(cause) = refused {
                refusals.push(hirsel_core_resolve::Refusal {
                    rule: "HCFG-VALIDATE-1".into(),
                    primary: hook.site,
                    causal: vec![],
                    declared: None,
                    required: None,
                    message: format!("validation hook {} is refused: {cause}", hook.function),
                    unresolved: None,
                    detail: None,
                    callee: None,
                    comparison: None,
                });
            }
            let ty = hook.ty.to_string();
            artifacts.push(Artifact {
                ty: hook.ty.clone(),
                hook: hook.function.clone(),
                digests: runs
                    .into_iter()
                    .map(|code| Some(artifact_digest(&ty, code.ok()?)))
                    .collect(),
                source_map: SourceMap::new(hook.sites.clone()),
            });
        }
        (artifacts, refusals)
    }

    /// The compiler witness and rule image that `function`, a function of no
    /// arguments returning `data.Witness[T]`, builds on `target`: what a host
    /// reader validates `T` with (`hirsel_data::Descriptor::validated`).
    pub fn witness_artifact(&self, function: &DefPath, target: Target) -> Result<Vec<u8>, String> {
        let (_, mut module, entry) = self
            .joined(function, target)
            .map_err(|_| format!("{function} is not built"))?;
        module
            .bind_constants(|p| self.computed(p, target).value.ok().map(|v| v.value.clone()))
            .map_err(|constant| format!("{function} reads {constant}, which has no value"))?;
        hirsel_core_eval::validate::witness_artifact(module, entry)
    }

    /// PACK-3 `evaluate`: the closed module of `adapter` on `target` with its
    /// constants bound, once its call graph is admitted under the hook rule.
    pub fn evaluate_code(
        &self,
        adapter: &DefPath,
        target: Target,
    ) -> Result<(Module, FuncId), EvaluateRefused> {
        let (module, func, _) = self.admitted(adapter, target, &[], false, false)?;
        Ok((module, func))
    }

    /// `hirsel eval`: the closed module of `entry` on `target` with its
    /// constants bound, once its call graph is admitted with only the named
    /// host functions allowed (`&[]` for pure eval, `compiler.evaluate` and
    /// `@validate` hooks).
    pub fn eval_code(
        &self,
        entry: &DefPath,
        target: Target,
        allowed: &[&str],
    ) -> Result<(Module, FuncId, Revisions), EvaluateRefused> {
        self.eval_code_with_scopes(entry, target, allowed, false)
    }

    /// Like [`eval_code`], optionally admitting local `isolate` and sub-budget
    /// (`bound bytes`/`bound steps`/`byte_grant`) scopes for `hirsel dev replay`
    /// executing package `store` schemas/transactions against `DeskHost`.
    /// `Stop::Run(PureStop::*)` (all root/host caps) remains uncatchable.
    pub fn eval_code_with_scopes(
        &self,
        entry: &DefPath,
        target: Target,
        allowed: &[&str],
        allow_scopes: bool,
    ) -> Result<(Module, FuncId, Revisions), EvaluateRefused> {
        let (module, func, revisions) =
            self.admitted(entry, target, allowed, allow_scopes, true)?;
        Ok((module, func, revisions.unwrap_or_default()))
    }

    fn admitted(
        &self,
        entry: &DefPath,
        target: Target,
        allowed: &[&str],
        allow_scopes: bool,
        revised: bool,
    ) -> Result<(Module, FuncId, Option<Revisions>), EvaluateRefused> {
        let refused = |refused| match refused {
            Refused::Code(cause) => EvaluateRefused::Code(cause),
            Refused::Elsewhere(why) => {
                EvaluateRefused::Unbuilt(format!("{entry} is not built: {why}"))
            }
        };
        let (root, _, units) = self.units_of(entry, target).map_err(refused)?;
        let revisions = revised
            .then(|| Self::revisions(entry, &units, &root))
            .transpose()?;
        let (mut module, func) = Self::join_units(&units, &root).map_err(refused)?;
        drop(units);
        admit_with_scopes(&module, func, allowed, allow_scopes).map_err(EvaluateRefused::Code)?;
        module
            .bind_constants(|p| self.computed(p, target).value.ok().map(|v| v.value.clone()))
            .map_err(|constant| {
                EvaluateRefused::Unbuilt(format!("{entry} reads {constant}, which has no value"))
            })?;
        Ok((module, func, revisions))
    }

    /// Run the package's closed sizing adapter under the pure evaluator. The
    /// successful payload is Runner's sizing evidence codec, shared with Describe.
    pub fn sizing_evidence(
        &self,
        entry: &DefPath,
        triple: &str,
        root: Option<u64>,
    ) -> Result<Vec<u8>, String> {
        use hirsel_core_eval::validate::{Evaluated, evaluate};
        use hirsel_core_ids::launch::MAX_SIZING_EVIDENCE;
        let target = hirsel_core_layout::Target::from_triple(triple)
            .ok_or("sizing requires a native target")?;
        let (module, function) = self.evaluate_code(entry, target.into()).map_err(|why| {
            format!("program.sizing {entry} must be a closed, pure fn(Bytes) -> Bytes: {why:?}")
        })?;
        let mut input = (triple.len() as u32).to_le_bytes().to_vec();
        input.extend_from_slice(triple.as_bytes());
        input.extend_from_slice(&u32::from(root.is_some()).to_le_bytes());
        if let Some(root) = root {
            input.extend_from_slice(&root.to_le_bytes());
        }
        let (outcome, _) = evaluate(module, function, input, 120_000_000, 32 << 20);
        let Evaluated::Returned(raw) = outcome else {
            return Err(format!(
                "program.sizing {entry} exceeded its evaluation limits or failed"
            ));
        };
        let mut reader = hirsel_sdk::Reader::new(&raw);
        match reader.count().map_err(|error| error.to_string())? {
            0 if raw.len() - reader.position() <= MAX_SIZING_EVIDENCE => {
                Ok(raw[reader.position()..].to_vec())
            }
            1 => {
                let reason = reader.name().map_err(|e| e.to_string())?;
                reader.done().map_err(|e| e.to_string())?;
                Err(reason)
            }
            _ => Err("invalid program.sizing result".into()),
        }
    }

    fn validation_code(
        &self,
        hook: &DefPath,
        target: Target,
    ) -> Result<(ContentHash, closed_ops::Code), Refused> {
        let (address, module, entry) = self.closed_entry(hook, target)?;
        let code = closed_ops::lower(&module, entry).map_err(Refused::Code)?;
        Ok((address, code))
    }

    /// The exact request for the confined sizing worker, bound to this product.
    pub fn sizing_request(
        &self,
        entry: &DefPath,
        triple: &str,
        root: Option<u64>,
    ) -> Result<Vec<u8>, EvaluateRefused> {
        let target = hirsel_core_layout::Target::from_triple(triple)
            .ok_or_else(|| EvaluateRefused::Unbuilt("sizing requires a native target".into()))?;
        let (address, module, function) =
            self.closed_entry(entry, target.into())
                .map_err(|why| match why {
                    Refused::Code(reason) => EvaluateRefused::Code(reason),
                    Refused::Elsewhere(reason) => {
                        EvaluateRefused::Unbuilt(format!("{entry} is not built: {reason}"))
                    }
                })?;
        let code = closed_ops::guest(module, function).map_err(EvaluateRefused::Code)?;
        code.sizing(address, &entry.to_string(), triple, root)
            .map_err(EvaluateRefused::Code)
    }

    fn closed_entry(
        &self,
        hook: &DefPath,
        target: Target,
    ) -> Result<(ContentHash, Module, FuncId), Refused> {
        let (address, mut module, entry) = self.joined(hook, target)?;
        admit(&module, entry).map_err(Refused::Code)?;
        let address = address.ok_or_else(|| Refused::Elsewhere("it has no code address".into()))?;
        module
            .bind_constants(|p| self.computed(p, target).value.ok().map(|v| v.value.clone()))
            .map_err(|constant| {
                Refused::Elsewhere(format!("{hook} reads {constant}, which has no value"))
            })?;
        Ok((address, module, entry))
    }

    fn joined(
        &self,
        function: &DefPath,
        target: Target,
    ) -> Result<(Option<ContentHash>, Module, FuncId), Refused> {
        let (root, address, units) = self.units_of(function, target)?;
        let (module, entry) = Self::join_units(&units, &root)?;
        Ok((address, module, entry))
    }

    fn units_of(
        &self,
        function: &DefPath,
        target: Target,
    ) -> Result<(Identity, Option<ContentHash>, Units), Refused> {
        let root = Identity::plain(function.clone());
        let mut set = InstanceSet::for_reach().for_target(Some(target));
        let reached = self
            .instances_into(
                [root.clone()],
                crate::InstanceLimit::fixed(crate::instance_walk::DEFAULT_INSTANCE_LIMIT),
                &mut set,
            )
            .map_err(|stop| Refused::Elsewhere(format!("{stop:?}")))?;
        if !set.foreign.is_empty()
            && self
                .bind_foreign_addresses(
                    &mut set,
                    crate::InstanceLimit::fixed(crate::instance_walk::DEFAULT_INSTANCE_LIMIT),
                )
                .is_err()
        {
            set.foreign_addresses.clear();
        }
        let address = set
            .addresses(&reached, None)
            .and_then(|addresses| addresses.get(&root).copied());
        Ok((root, address, Units::new(reached, set)))
    }

    fn revisions(
        entry: &DefPath,
        units: &Units,
        root: &Identity,
    ) -> Result<Revisions, EvaluateRefused> {
        let mut revisions: Revisions = units
            .revisions()
            .ok_or_else(|| {
                EvaluateRefused::Unbuilt(format!("{entry} reaches a unit without its revision"))
            })?
            .into_iter()
            .map(|(identity, revision)| (identity.digest(), revision))
            .collect();
        if let Some(revision) = units.revision(root) {
            revisions.insert(root.digest(), revision);
        }
        Ok(revisions)
    }

    fn join_units(units: &Units, root: &Identity) -> Result<(Module, FuncId), Refused> {
        let modules = units
            .modules()
            .map_err(|e| Refused::Elsewhere(e.to_string()))?;
        hirsel_core_materialize::join(&modules, root).map_err(Refused::Elsewhere)
    }

    pub fn bind_data_witnesses(
        &self,
        module: &mut std::borrow::Cow<'_, Module>,
        target: Target,
    ) -> Result<(), String> {
        bind_witnesses(module, |request| self.witness_value(request, target))
    }

    pub(crate) fn witness_value(
        &self,
        request: &Arc<DataWitness>,
        target: Target,
    ) -> Result<Arc<Value>, String> {
        let key = (request.clone(), target);
        let cache = &self.constant_values.witnesses;
        if let Some(value) = cache.lock().unwrap().get(&key) {
            return Ok(value.clone());
        }
        if !BUILDING.with_borrow_mut(|stack| stack.insert(key.clone())) {
            return Err("cyclic data witness".into());
        }
        let result = self.envelope(request, target);
        BUILDING.with_borrow_mut(|stack| stack.remove(&key));
        let bytes = result?;
        let hash = ContentHash::of_parts("hirsel.data-witness.v1", [bytes.as_slice()]);
        let value = Arc::new(Value {
            hash,
            value: hirsel_core_ir::StaticValue::Bytes(bytes),
            steps: 0,
        });
        Ok(cache.lock().unwrap().entry(key).or_insert(value).clone())
    }

    fn envelope(&self, request: &DataWitness, target: Target) -> Result<Vec<u8>, String> {
        let (schema, plan) = hirsel_data::guest::Plan::from_compiler(&request.plan)
            .map_err(|_| "invalid compiler data plan")?;
        if plan.hooks.len() != request.entries.len()
            || plan.nodes.get(plan.result).map(|row| (row.size, row.align))
                != Some(request.result_slot)
        {
            return Err("inconsistent compiler data plan".into());
        }
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"HDW\x01");
        bytes.extend_from_slice(&1u32.to_le_bytes());
        let digest = if plan.hooks.is_empty() {
            [0; 32]
        } else {
            component_digest()
        };
        bytes.extend_from_slice(&digest);
        for word in [
            request.result_slot.0,
            request.result_slot.1,
            request.plan.len() as u64,
        ] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(&request.plan);
        if !plan.hooks.is_empty() {
            bytes.extend_from_slice(&4u32.to_le_bytes());
            bytes.extend_from_slice(
                &u32::try_from(plan.hooks.len())
                    .map_err(|_| "too many hooks")?
                    .to_le_bytes(),
            );
            for (row, (ty, hook)) in plan.hooks.iter().zip(&request.entries) {
                let nominal = schema
                    .types()
                    .get(row.nominal)
                    .ok_or("missing hook nominal")?;
                if nominal.name != ty.0.name || nominal.validate.as_ref() != Some(&hook.0.name) {
                    return Err("inconsistent compiler validation hook".into());
                }
                let (address, code) =
                    self.validation_code(hook, target)
                        .map_err(|cause| match cause {
                            Refused::Code(cause) => {
                                format!("validation hook {hook} is refused: {cause}")
                            }
                            Refused::Elsewhere(why) => why,
                        })?;
                let artifact = artifact_digest(&ty.to_string(), address);
                let source = format!("{}.{}", nominal.module, hook.0.name);
                code.append(&mut bytes, row.nominal, artifact, &source)?;
            }
        }
        Ok(bytes)
    }
}

type Request = (Arc<DataWitness>, Target);
pub(crate) type Witnesses = std::sync::Mutex<HashMap<Request, Arc<Value>>>;

thread_local! {
    static BUILDING: std::cell::RefCell<std::collections::HashSet<Request>> = Default::default();
}

pub(crate) fn bind_witnesses(
    module: &mut std::borrow::Cow<'_, Module>,
    mut resolve: impl FnMut(&Arc<DataWitness>) -> Result<Arc<Value>, String>,
) -> Result<(), String> {
    use hirsel_core_ir::Static;
    if module
        .statics
        .iter()
        .any(|s| matches!(s, Static::DataWitness { .. }))
    {
        for data in &mut module.to_mut().statics {
            if let Static::DataWitness { string, request } = data {
                let ty = hirsel_core_layout::FieldTy::Inline(hirsel_core_layout::TypeRef(string.0));
                *data =
                    hirsel_core_ir::static_data::bound_static(&ty, resolve(request)?.value.clone());
            }
        }
    }
    Ok(())
}

fn artifact_digest(ty: &str, code: ContentHash) -> ContentHash {
    ContentHash::of_parts(
        ARTIFACT_DOMAIN,
        [
            REPORT_ABI.to_le_bytes().as_slice(),
            COST_SCHEDULE.to_le_bytes().as_slice(),
            ty.as_bytes(),
            code.0.as_slice(),
        ],
    )
}

/// Why an evaluated guest has no code.
#[derive(Debug)]
pub enum EvaluateRefused {
    /// The closed call graph reaches something it may not: the cause, naming
    /// the function and the calls that reach it.
    Code(String),
    /// The code was not built.
    Unbuilt(String),
}

enum Refused {
    Code(String),
    Elsewhere(String),
}

/// The closed call graph of a hook or an evaluated guest: `entry` and every
/// function a member calls directly or names as a value (a function or closure
/// reference, or a `code.describe` descriptor). Each member has a body here and
/// reaches no closed-list function other than `code.revision`, host operation,
/// granted authority, wait, or
/// scope that catches a failure or rebinds a budget. A call through a function
/// value is admitted because nothing outside the graph can produce one: a
/// function value is made only by a reference in a member's body, statics hold
/// no function word, and the run's inputs are data. The cause names the nearest
/// offending function and the calls and references that reach it.
pub(crate) fn admit(m: &Module, entry: FuncId) -> Result<(), String> {
    admit_allowing(m, entry, &[])
}

/// Like [`admit`], admitting bodiless functions whose exact full definition path
/// appears in `allowed` (never closed-list functions). `compiler.evaluate`,
/// `@validate` hooks and pure `hirsel eval` always pass `&[]`.
pub fn admit_allowing(m: &Module, entry: FuncId, allowed: &[&str]) -> Result<(), String> {
    admit_with_scopes(m, entry, allowed, false)
}

fn admit_with_scopes(
    m: &Module,
    entry: FuncId,
    allowed: &[&str],
    allow_scopes: bool,
) -> Result<(), String> {
    let name = |f: FuncId| {
        m.instances[m.functions[f.index()].instance.index()]
            .definition
            .to_string()
    };
    let mut parent: HashMap<FuncId, FuncId> = HashMap::new();
    let mut queue = VecDeque::from([entry]);
    while let Some(f) = queue.pop_front() {
        let refuse = |parent: &HashMap<FuncId, FuncId>, what: String| {
            let mut text = what;
            let mut at = f;
            text.push_str(", in ");
            text.push_str(&name(at));
            while let Some(&caller) = parent.get(&at) {
                text.push_str(" called by ");
                text.push_str(&name(caller));
                at = caller;
            }
            text
        };
        let function = &m.functions[f.index()];
        let Some(body) = &function.body else {
            let definition = &m.instances[function.instance.index()].definition;
            let closed = hirsel_core_ir::CLOSED
                .iter()
                .find(|entry| definition.is_core(entry));
            if closed.is_none() {
                let full = definition.to_string();
                if allowed.contains(&full.as_str()) {
                    continue;
                }
            }
            let mut text = match closed {
                Some(entry) => format!("it reaches {entry}, on the closed list"),
                None => format!("it reaches foreign function {definition}"),
            };
            let mut at = f;
            let mut joint = ", in ";
            while let Some(&caller) = parent.get(&at) {
                text.push_str(joint);
                text.push_str(&name(caller));
                joint = " called by ";
                at = caller;
            }
            return Err(text);
        };
        let mut members = Vec::new();
        for inst in &body.insts {
            match *inst {
                Inst::FunctionRef { function, .. } | Inst::DescriptorRef { function, .. } => {
                    members.push(function);
                }
                Inst::LimitEnter { .. } if !allow_scopes => {
                    return Err(refuse(&parent, "it opens a byte limit scope".into()));
                }
                _ => {}
            }
        }
        for call in &body.calls {
            match call.callee {
                Callee::Direct(g) => members.push(g),
                Callee::Indirect(_) | Callee::Closure(_) => {}
                Callee::PackExport(_) => {
                    return Err(refuse(&parent, "it calls a pack export".into()));
                }
                Callee::Runtime(RtOp::Closed(i)) => {
                    let entry = hirsel_core_ir::CLOSED
                        .get(usize::from(i))
                        .copied()
                        .unwrap_or("a closed function");
                    // HCFG-VALIDATE-1: a hook's code is assembled without
                    // revisions (PROG-9), so the read is fixed by its code
                    // address, which the artifact identity covers.
                    if entry == "code.revision" {
                        continue;
                    }
                    return Err(refuse(
                        &parent,
                        format!("it reaches {entry}, on the closed list"),
                    ));
                }
                Callee::Runtime(op) => {
                    if let Some(what) = refused_operation(op, allow_scopes) {
                        return Err(refuse(&parent, format!("it reaches {what} ({op:?})")));
                    }
                }
            }
        }
        for g in members {
            if g != entry && !parent.contains_key(&g) {
                parent.insert(g, f);
                queue.push_back(g);
            }
        }
    }
    Ok(())
}

fn refused_operation(op: RtOp, allow_scopes: bool) -> Option<&'static str> {
    Some(match op {
        RtOp::Host(_) => "a host operation",
        RtOp::ArgsLen
        | RtOp::ArgsGet
        | RtOp::Spawn { .. }
        | RtOp::SpawnUnit { .. }
        | RtOp::SpawnUnitOn { .. }
        | RtOp::CoresAvailable
        | RtOp::CoresSplit
        | RtOp::Join { .. }
        | RtOp::TryJoin { .. }
        | RtOp::Cancel
        | RtOp::Widen
        | RtOp::CodeLoad
        | RtOp::CodeSlotNew
        | RtOp::SecretShare
        | RtOp::ProtectedInvoke { .. } => "a granted authority",
        RtOp::CheckCancel
        | RtOp::ChannelNew { .. }
        | RtOp::ChannelDepth
        | RtOp::ChannelSender
        | RtOp::Send { .. }
        | RtOp::TrySend { .. }
        | RtOp::Receive { .. }
        | RtOp::ReceiveUntil { .. }
        | RtOp::TryReceive { .. }
        | RtOp::LatestNew { .. }
        | RtOp::LatestHandle
        | RtOp::LatestPublish { .. }
        | RtOp::LatestRead { .. }
        | RtOp::PostedNew { .. }
        | RtOp::PostedReader
        | RtOp::PostedPublish { .. }
        | RtOp::PostedRead { .. }
        | RtOp::PostedReadIfNewer { .. }
        | RtOp::ConnNew { .. }
        | RtOp::ConnClient
        | RtOp::ConnSend { .. }
        | RtOp::ConnTrySend { .. }
        | RtOp::ConnReceive { .. }
        | RtOp::ConnTryReceive { .. }
        | RtOp::ConnReceiveUntil { .. }
        | RtOp::Returnable(_)
        | RtOp::ReceiveRec { .. }
        | RtOp::Transfer { .. } => "a wait or a task channel",
        RtOp::IsolateEnter { .. }
        | RtOp::IsolateLeave { .. }
        | RtOp::IsolateCatch { .. }
        | RtOp::ReserveNew
        | RtOp::ReserveRefill
        | RtOp::GuestMemory(_)
        | RtOp::InstanceDrop
        | RtOp::ReserveDrop
        | RtOp::StepEnter
        | RtOp::StepRemaining
        | RtOp::StepEnterClamped
        | RtOp::StepLeave
        | RtOp::StepCatch
        | RtOp::ByteGrant { .. }
            if !allow_scopes =>
        {
            "a scope that catches a failure or rebinds a budget"
        }
        RtOp::GiveBack => "a scope that catches a failure or rebinds a budget",
        RtOp::LaunchWord
        | RtOp::LaunchTarget { .. }
        | RtOp::StagedBindings { .. }
        | RtOp::InstalledBindings { .. }
        | RtOp::PrepareFields { .. }
        | RtOp::ClassInstallFields { .. }
        | RtOp::ClassInstallReply
        | RtOp::ServingFields { .. }
        | RtOp::DescribeEmit
        | RtOp::Flow(_)
        | RtOp::FrontSession
        | RtOp::SeatRight
        | RtOp::PrepareSession
        | RtOp::LifecycleSession
        | RtOp::StartupScratch
        | RtOp::DataDecode { .. } => "a launch, serving or decoding operation",
        _ => return None,
    })
}

pub mod builtin;
#[cfg(test)]
mod tests;
