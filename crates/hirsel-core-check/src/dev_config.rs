//! Full transitive purity verification and bounded pure evaluation of an
//! explicit shared development configuration function.
use hirsel_core_eval::{Outcome, PureInput, PureModule, PureStop, run_pure};
use hirsel_core_ids::{ComptimeEnvelope, ContentHash};
use hirsel_core_ir::release_recipe::guest_import;
use hirsel_core_ir::{
    Callee, CarrierKind, FuncId, Inst, Module, PlaceTy, RtOp, Signature, Ty, TypeId,
};
use hirsel_core_layout::{Body as LayoutBody, FieldTy, RecipeRow, Repr, Scalar, TypeRef};
use std::collections::{BTreeSet, VecDeque};
use std::fmt;

#[path = "dev_config/plan.rs"]
mod plan;
pub use plan::*;
#[path = "dev_config/supply.rs"]
mod supply;
pub use supply::{Supply, SupplyInput};
#[cfg(test)]
#[path = "dev_config/tests.rs"]
mod tests;

const DEV_CONFIG_DIGEST_DOMAIN: &str = "hirsel.dev-config.v1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DevConfigBudget {
    pub steps: u64,
    pub bytes: u64,
    pub activations: usize,
    pub instructions: u64,
    pub max_output_bytes: usize,
}

impl Default for DevConfigBudget {
    fn default() -> Self {
        let envelope = ComptimeEnvelope::default();
        Self {
            steps: envelope.steps,
            bytes: envelope.bytes,
            activations: envelope.activations as usize,
            instructions: 10_000_000,
            max_output_bytes: 1 << 20,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BudgetKind {
    Steps,
    Bytes,
    Activations,
    Instructions,
    HostMemory,
    OutputBytes,
}

impl fmt::Display for BudgetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Steps => "steps",
            Self::Bytes => "bytes",
            Self::Activations => "activations",
            Self::Instructions => "instructions",
            Self::HostMemory => "host memory",
            Self::OutputBytes => "output bytes",
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DevConfigRefusal {
    MissingEntry,
    MissingBody(String),
    Waits(String),
    ParametersUnsupported(usize),
    NonClosedReturnType(String),
    ClosedOperation { name: &'static str, caller: String },
    ForeignImport { callee: String, caller: String },
    EffectfulOperation { op: String, caller: String },
    IndirectCall { caller: String },
    BudgetExhausted(BudgetKind),
    EvaluationFailed(Vec<String>),
    InvalidEvaluation(String),
    NoService,
    MalformedPlan(String),
}

impl fmt::Display for DevConfigRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEntry => f.write_str("missing explicit configuration function"),
            Self::MissingBody(name) => {
                write!(f, "configuration function `{name}` has no body")
            }
            Self::Waits(name) => write!(f, "configuration function `{name}` may wait"),
            Self::ParametersUnsupported(count) => write!(
                f,
                "configuration function takes {count} runtime parameters; expected 0"
            ),
            Self::NonClosedReturnType(why) => {
                write!(f, "configuration return type is not closed: {why}")
            }
            Self::ClosedOperation { name, caller } => {
                write!(
                    f,
                    "configuration reaches closed operation `{name}` in `{caller}`"
                )
            }
            Self::ForeignImport { callee, caller } => {
                write!(
                    f,
                    "configuration reaches foreign import `{callee}` in `{caller}`"
                )
            }
            Self::EffectfulOperation { op, caller } => {
                write!(
                    f,
                    "configuration reaches effectful operation `{op}` in `{caller}`"
                )
            }
            Self::IndirectCall { caller } => {
                write!(f, "configuration performs an indirect call in `{caller}`")
            }
            Self::BudgetExhausted(kind) => {
                write!(f, "configuration evaluation exhausted its {kind} budget")
            }
            Self::EvaluationFailed(chain) => write!(
                f,
                "configuration evaluation failed: {}",
                chain.first().map_or("failure", String::as_str)
            ),
            Self::InvalidEvaluation(why) => {
                write!(f, "configuration evaluation stopped: {why}")
            }
            Self::NoService => {
                f.write_str("configuration declared NoService and cannot serve or stage")
            }
            Self::MalformedPlan(why) => {
                write!(f, "malformed startup configuration plan: {why}")
            }
        }
    }
}

impl std::error::Error for DevConfigRefusal {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckedDevConfig {
    pub digest: ContentHash,
    pub bytes: Vec<u8>,
    pub steps: u64,
    pub used_bytes: u64,
}

pub fn is_pure_config_rt_op(op: RtOp) -> bool {
    (guest_import::admitted(op) && !matches!(op, RtOp::GuestMemory(_)))
        || matches!(op, RtOp::CodeIdentity)
}

fn function_name(module: &Module, f: FuncId) -> String {
    module
        .functions
        .get(f.index())
        .map(|function| {
            module.instances[function.instance.index()]
                .definition
                .to_string()
        })
        .unwrap_or_else(|| format!("f{}", f.0))
}

fn closed_builtin_name(module: &Module, f: FuncId) -> Option<&'static str> {
    let function = module.functions.get(f.index())?;
    let definition = &module.instances[function.instance.index()].definition;
    hirsel_core_ir::CLOSED
        .iter()
        .copied()
        .find(|entry| definition.is_core(entry))
}

fn check_field_closed(
    module: &Module,
    recipes: &[RecipeRow],
    field: &FieldTy,
    visited: &mut BTreeSet<TypeId>,
) -> Result<(), DevConfigRefusal> {
    match field {
        FieldTy::Scalar(_) | FieldTy::Vector(_) => Ok(()),
        FieldTy::Inline(TypeRef(row)) => check_plain_type(module, recipes, TypeId(*row), visited),
        FieldTy::Array(inner, _) => check_field_closed(module, recipes, inner, visited),
        FieldTy::Handle(_) => Err(DevConfigRefusal::NonClosedReturnType(
            "contains a runtime handle".into(),
        )),
        FieldTy::Fn(_)
        | FieldTy::OwnFn(_)
        | FieldTy::ScopedFn(_)
        | FieldTy::Code(_)
        | FieldTy::Descriptor(_)
        | FieldTy::CodeSlot(_) => Err(DevConfigRefusal::NonClosedReturnType(
            "contains a function or code descriptor".into(),
        )),
        other => Err(DevConfigRefusal::NonClosedReturnType(format!(
            "contains non-closed field `{other:?}`"
        ))),
    }
}

fn check_plain_type(
    module: &Module,
    recipes: &[RecipeRow],
    ty: TypeId,
    visited: &mut BTreeSet<TypeId>,
) -> Result<(), DevConfigRefusal> {
    if !visited.insert(ty) {
        return Ok(());
    }
    let Some(shape) = module.types.get(ty.index()) else {
        return Err(DevConfigRefusal::NonClosedReturnType(format!(
            "unknown type t{}",
            ty.0
        )));
    };
    if matches!(shape.repr, Repr::Resource | Repr::Region) || shape.grant != 0 {
        return Err(DevConfigRefusal::NonClosedReturnType(format!(
            "type `{}` carries capability or resource authority",
            shape.name
        )));
    }
    if !recipes[ty.index()].plain {
        return Err(DevConfigRefusal::NonClosedReturnType(format!(
            "type `{}` is not plain closed data",
            shape.name
        )));
    }
    if let Some(held) = &shape.held {
        check_field_closed(module, recipes, held, visited)?;
    }
    match &shape.body {
        LayoutBody::Record(fields) => {
            for field in fields {
                check_field_closed(module, recipes, &field.ty, visited)?;
            }
        }
        LayoutBody::Variant(cases) => {
            for case in cases {
                for field in &case.fields {
                    check_field_closed(module, recipes, &field.ty, visited)?;
                }
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReturnShape {
    Unit,
    ScalarOrVector,
    HeldBytes(TypeId),
    PlainDeclared(TypeId),
}

fn check_closed_return_type(
    module: &Module,
    recipes: &[RecipeRow],
    signature: &Signature,
) -> Result<ReturnShape, DevConfigRefusal> {
    match (signature.dest, signature.results.as_slice()) {
        (None, []) => Ok(ReturnShape::Unit),
        (None, [result]) => match result.ty() {
            Ty::Scalar(_) | Ty::Vector(_) => Ok(ReturnShape::ScalarOrVector),
            other => Err(DevConfigRefusal::NonClosedReturnType(format!(
                "non-closed scalar result `{other:?}`"
            ))),
        },
        (Some(ty), []) => {
            let Some(shape) = module.types.get(ty.index()) else {
                return Err(DevConfigRefusal::NonClosedReturnType(format!(
                    "unknown return type t{}",
                    ty.0
                )));
            };
            if matches!(shape.repr, Repr::Resource | Repr::Region) || shape.grant != 0 {
                return Err(DevConfigRefusal::NonClosedReturnType(format!(
                    "return type `{}` carries capability or resource authority",
                    shape.name
                )));
            }
            let is_held_bytes = match &shape.held {
                Some(FieldTy::Seq(item)) if **item == FieldTy::Scalar(Scalar::U8) => true,
                Some(FieldTy::FrozenBytes) => true,
                _ => false,
            };
            if is_held_bytes {
                return Ok(ReturnShape::HeldBytes(ty));
            }
            let mut visited = BTreeSet::new();
            check_plain_type(module, recipes, ty, &mut visited)?;
            Ok(ReturnShape::PlainDeclared(ty))
        }
        _ => Err(DevConfigRefusal::NonClosedReturnType(
            "configuration return signature must have a single closed result".into(),
        )),
    }
}

fn collect_type_hooks(
    module: &Module,
    ty: TypeId,
    seen_types: &mut BTreeSet<TypeId>,
    enqueue: &mut impl FnMut(FuncId),
) {
    if !seen_types.insert(ty) {
        return;
    }
    let Some(shape) = module.types.get(ty.index()) else {
        return;
    };
    if let Some(fin) = shape.finalizer {
        enqueue(FuncId(fin.0));
    }
    if let Some(clone) = shape.clone {
        enqueue(FuncId(clone.0));
    }
    fn walk_field(
        module: &Module,
        field: &FieldTy,
        seen_types: &mut BTreeSet<TypeId>,
        enqueue: &mut impl FnMut(FuncId),
    ) {
        match field {
            FieldTy::Inline(TypeRef(r))
            | FieldTy::Box(TypeRef(r))
            | FieldTy::Rc(TypeRef(r))
            | FieldTy::Arc(TypeRef(r))
            | FieldTy::Shared(TypeRef(r))
            | FieldTy::RegionRef(TypeRef(r))
            | FieldTy::Link(TypeRef(r)) => {
                collect_type_hooks(module, TypeId(*r), seen_types, enqueue);
            }
            FieldTy::Seq(inner)
            | FieldTy::Columns(inner)
            | FieldTy::Array(inner, _)
            | FieldTy::View(inner)
            | FieldTy::Mut(inner)
            | FieldTy::SealedBuilder(inner)
            | FieldTy::Locator(inner)
            | FieldTy::FixedSpan(inner)
            | FieldTy::SeqSpan(inner)
            | FieldTy::IndexedSpan(inner) => walk_field(module, inner, seen_types, enqueue),
            FieldTy::Map(k, v) => {
                walk_field(module, k, seen_types, enqueue);
                walk_field(module, v, seen_types, enqueue);
            }
            _ => {}
        }
    }
    if let Some(held) = &shape.held {
        walk_field(module, held, seen_types, enqueue);
    }
    match &shape.body {
        LayoutBody::Record(fields) => {
            for field in fields {
                walk_field(module, &field.ty, seen_types, enqueue);
            }
        }
        LayoutBody::Variant(cases) => {
            for case in cases {
                for field in &case.fields {
                    walk_field(module, &field.ty, seen_types, enqueue);
                }
            }
        }
    }
}

/// Statically check full transitive purity of `entry` across all reachable
/// functions, closures, control-dependent branches, and type hooks.
pub fn verify_transitive_purity(module: &Module, entry: FuncId) -> Result<(), DevConfigRefusal> {
    let recipes = hirsel_core_layout::compute(&module.types)
        .map_err(|e| DevConfigRefusal::InvalidEvaluation(format!("layout: {e:?}")))?;
    verify_with_recipes(module, &recipes, entry).map(|_| ())
}

fn verify_with_recipes(
    module: &Module,
    recipes: &[RecipeRow],
    entry: FuncId,
) -> Result<ReturnShape, DevConfigRefusal> {
    let Some(root) = module.functions.get(entry.index()) else {
        return Err(DevConfigRefusal::MissingEntry);
    };
    let root_name = function_name(module, entry);
    if root.body.is_none() {
        return Err(DevConfigRefusal::MissingBody(root_name));
    }
    let signature = &module.signatures[root.signature.index()];
    if !signature.params.is_empty() {
        return Err(DevConfigRefusal::ParametersUnsupported(
            signature.params.len(),
        ));
    }
    let return_shape = check_closed_return_type(module, recipes, signature)?;

    let mut visited = BTreeSet::new();
    let mut seen_types = BTreeSet::new();
    let mut queue = VecDeque::new();
    // A closed root has no descriptor inputs. Follow every reachable producer
    // of an invoked descriptor type, including those discovered in its callees.
    let mut described = std::collections::HashMap::<&Signature, BTreeSet<FuncId>>::new();
    let mut invoked = std::collections::HashMap::<&Signature, FuncId>::new();
    queue.push_back((entry, None::<FuncId>));

    while let Some((func_id, caller)) = queue.pop_front() {
        let Some(function) = module.functions.get(func_id.index()) else {
            return Err(DevConfigRefusal::MissingEntry);
        };
        let caller_name = caller
            .map(|c| function_name(module, c))
            .unwrap_or_else(|| function_name(module, func_id));
        if let Some(closed) = closed_builtin_name(module, func_id) {
            return Err(DevConfigRefusal::ClosedOperation {
                name: closed,
                caller: caller_name,
            });
        }
        if !visited.insert(func_id) {
            continue;
        }
        let name = function_name(module, func_id);
        let Some(body) = &function.body else {
            return Err(DevConfigRefusal::ForeignImport {
                callee: name,
                caller: caller_name,
            });
        };
        if !body.parked_returns.is_empty() {
            return Err(DevConfigRefusal::Waits(name));
        }

        let mut fnref_values = BTreeSet::new();
        for inst in &body.insts {
            match inst {
                Inst::FunctionRef { result, function } => {
                    fnref_values.insert(*result);
                    queue.push_back((*function, Some(func_id)));
                }
                Inst::DescriptorRef { function, .. } => {
                    let target = module
                        .functions
                        .get(function.index())
                        .ok_or(DevConfigRefusal::MissingEntry)?;
                    let sig = &module.signatures[target.signature.index()];
                    if described.entry(sig).or_default().insert(*function)
                        && invoked.contains_key(sig)
                    {
                        queue.push_back((*function, Some(func_id)));
                    }
                }
                Inst::Closure { code, .. } => {
                    if !fnref_values.contains(code) {
                        return Err(DevConfigRefusal::IndirectCall { caller: name });
                    }
                }
                Inst::Carrier {
                    kind: CarrierKind::DescriptorRevision { .. },
                    ..
                } => {
                    return Err(DevConfigRefusal::ClosedOperation {
                        name: "code.revision",
                        caller: name,
                    });
                }
                Inst::BuiltinUse { definition } => {
                    if let Some(closed) = hirsel_core_ir::CLOSED
                        .iter()
                        .copied()
                        .find(|entry| definition.is_core(entry))
                    {
                        return Err(DevConfigRefusal::ClosedOperation {
                            name: closed,
                            caller: name,
                        });
                    }
                }
                Inst::Drop { ty, .. } | Inst::Release { ty, .. } => {
                    collect_type_hooks(module, *ty, &mut seen_types, &mut |hook| {
                        queue.push_back((hook, Some(func_id)));
                    });
                }
                _ => {}
            }
        }
        for slot in &body.slots {
            if let PlaceTy::Declared(ty) = *slot {
                collect_type_hooks(module, ty, &mut seen_types, &mut |hook| {
                    queue.push_back((hook, Some(func_id)));
                });
            }
        }
        for address in &body.addresses {
            if let PlaceTy::Declared(ty) = address.ty {
                collect_type_hooks(module, ty, &mut seen_types, &mut |hook| {
                    queue.push_back((hook, Some(func_id)));
                });
            }
        }
        for call in &body.calls {
            match call.callee {
                Callee::Direct(target) => queue.push_back((target, Some(func_id))),
                Callee::Closure(_) => {}
                Callee::Indirect(code) => {
                    if !body.insts.iter().any(|i|matches!(i, Inst::Read {result,mode:hirsel_core_ir::ReadMode::DescriptorCode,..} if *result==code)) {
                        return Err(DevConfigRefusal::IndirectCall{caller:name});
                    }
                    let sig = &module.signatures[call.signature.index()];
                    if invoked.insert(sig, func_id).is_none()
                        && let Some(targets) = described.get(sig)
                    {
                        queue.extend(targets.iter().map(|&f| (f, Some(func_id))));
                    }
                }
                Callee::PackExport(_) => {
                    return Err(DevConfigRefusal::IndirectCall { caller: name });
                }
                Callee::Runtime(RtOp::Closed(index)) => {
                    let closed = hirsel_core_ir::CLOSED
                        .get(usize::from(index))
                        .copied()
                        .unwrap_or("?");
                    return Err(DevConfigRefusal::ClosedOperation {
                        name: closed,
                        caller: name,
                    });
                }
                Callee::Runtime(RtOp::Returnable(_)) => {
                    return Err(DevConfigRefusal::Waits(name));
                }
                Callee::Runtime(op) if is_pure_config_rt_op(op) => {}
                Callee::Runtime(op) => {
                    let op_name = hirsel_core_ir::text::rt(op);
                    let short = op_name.split(['[', ' ', '(']).next().unwrap_or(&op_name);
                    return Err(DevConfigRefusal::EffectfulOperation {
                        op: short.to_owned(),
                        caller: name,
                    });
                }
            }
        }
    }

    for (sig, caller) in invoked {
        if !described.contains_key(sig) {
            return Err(DevConfigRefusal::IndirectCall {
                caller: function_name(module, caller),
            });
        }
    }
    Ok(return_shape)
}

/// Verify full transitive purity and evaluate a `configure: StaticFn[fn() -> FrozenBytes]`
/// entry under strict finite budgets.
pub fn evaluate_startup_frozen_bytes(
    module: &Module,
    entry: FuncId,
    budget: DevConfigBudget,
) -> Result<CheckedDevConfig, DevConfigRefusal> {
    let Some(root) = module.functions.get(entry.index()) else {
        return Err(DevConfigRefusal::MissingEntry);
    };
    let signature = &module.signatures[root.signature.index()];
    let Some(ty) = signature.dest else {
        return Err(DevConfigRefusal::NonClosedReturnType(
            "startup configuration must return FrozenBytes".into(),
        ));
    };
    let is_frozen = module
        .types
        .get(ty.index())
        .is_some_and(|shape| matches!(shape.held, Some(FieldTy::FrozenBytes)));
    if !is_frozen || !signature.results.is_empty() {
        return Err(DevConfigRefusal::NonClosedReturnType(
            "startup configuration must return FrozenBytes".into(),
        ));
    }
    evaluate_dev_config(module, entry, budget)
}

pub fn config_digest(ty: ContentHash, bytes: &[u8]) -> ContentHash {
    ContentHash::of_parts(DEV_CONFIG_DIGEST_DOMAIN, [ty.0.as_slice(), bytes])
}

/// Verify canonical startup bytes against their pinned configuration digest before decoding.
pub fn verify_config_digest(
    type_hash: ContentHash,
    expected: ContentHash,
    bytes: &[u8],
) -> Result<(), DevConfigRefusal> {
    let actual = config_digest(type_hash, bytes);
    if actual != expected {
        return Err(DevConfigRefusal::InvalidEvaluation(
            "startup configuration bytes do not match pinned digest".into(),
        ));
    }
    Ok(())
}

/// Verify full transitive purity and execute `entry` under strict finite
/// budgets, producing a canonical closed digest for image binding.
pub fn evaluate_dev_config(
    module: &Module,
    entry: FuncId,
    budget: DevConfigBudget,
) -> Result<CheckedDevConfig, DevConfigRefusal> {
    let recipes = hirsel_core_layout::compute(&module.types)
        .map_err(|e| DevConfigRefusal::InvalidEvaluation(format!("layout: {e:?}")))?;
    let return_shape = verify_with_recipes(module, &recipes, entry)?;

    let pure = PureModule::new(module);
    let input = PureInput {
        limit: budget.bytes,
        activations: budget.activations,
        steps: Some(budget.steps),
        instructions: budget.instructions,
        ..PureInput::default()
    };
    let mut run = run_pure(&pure, entry, &[], input);

    let returned = match &run.outcome {
        Outcome::Returned(bits) => bits,
        Outcome::Failed(chain) => {
            return Err(DevConfigRefusal::EvaluationFailed(chain.clone()));
        }
        Outcome::Stopped(stop) => {
            let caller = run
                .calls
                .first()
                .map(|&f| function_name(module, f))
                .unwrap_or_else(|| function_name(module, entry));
            return Err(match stop {
                PureStop::OutOfTime => DevConfigRefusal::BudgetExhausted(BudgetKind::Steps),
                PureStop::Capacity => DevConfigRefusal::BudgetExhausted(BudgetKind::Bytes),
                PureStop::Activations => DevConfigRefusal::BudgetExhausted(BudgetKind::Activations),
                PureStop::Instructions => {
                    DevConfigRefusal::BudgetExhausted(BudgetKind::Instructions)
                }
                PureStop::HostMemory => DevConfigRefusal::BudgetExhausted(BudgetKind::HostMemory),
                PureStop::Closed => DevConfigRefusal::ClosedOperation {
                    name: run.reached.unwrap_or("?"),
                    caller,
                },
                PureStop::Foreign => DevConfigRefusal::ForeignImport {
                    callee: run
                        .foreign
                        .map(|f| function_name(module, f))
                        .unwrap_or_else(|| "?".into()),
                    caller,
                },
                PureStop::WorldOperation => DevConfigRefusal::EffectfulOperation {
                    op: "world_operation".into(),
                    caller,
                },
                PureStop::WorldHandle => DevConfigRefusal::EffectfulOperation {
                    op: "world_handle".into(),
                    caller,
                },
                PureStop::Code | PureStop::Null | PureStop::Enclosing => {
                    DevConfigRefusal::InvalidEvaluation(format!("{stop:?}"))
                }
            });
        }
    };

    let (type_hash, bytes) = match return_shape {
        ReturnShape::Unit => (
            ContentHash::of_parts("hirsel.dev-config-unit.v1", []),
            Vec::new(),
        ),
        ReturnShape::ScalarOrVector => {
            let signature = &module.signatures[module.functions[entry.index()].signature.index()];
            let ty = signature.results[0].ty();
            let mut out = Vec::with_capacity(returned.len() * 8);
            for word in returned {
                out.extend_from_slice(&word.to_le_bytes());
            }
            let ty_label = format!("{ty:?}");
            let type_hash =
                ContentHash::of_parts("hirsel.dev-config-scalar.v1", [ty_label.as_bytes()]);
            (type_hash, out)
        }
        ReturnShape::HeldBytes(ty) => {
            let bytes = run.held_bytes.take().ok_or_else(|| {
                DevConfigRefusal::InvalidEvaluation("missing closed byte output".into())
            })?;
            let type_hash = module.closure(ty).hash;
            (type_hash, bytes)
        }
        ReturnShape::PlainDeclared(ty) => {
            let bytes = run.destination.take().ok_or_else(|| {
                DevConfigRefusal::InvalidEvaluation("missing plain destination output".into())
            })?;
            let field = FieldTy::Inline(TypeRef(ty.0));
            let value =
                hirsel_core_ir::static_data::read_value(&field, &bytes, &module.types, &recipes);
            let closure = module.closure(ty).hash;
            let value_hash = hirsel_core_ir::static_data::value_hash(
                closure,
                &field,
                &value,
                &module.types,
                &recipes,
            );
            (closure, value_hash.0.to_vec())
        }
    };

    if bytes.len() > budget.max_output_bytes {
        return Err(DevConfigRefusal::BudgetExhausted(BudgetKind::OutputBytes));
    }

    let digest = config_digest(type_hash, &bytes);

    Ok(CheckedDevConfig {
        digest,
        bytes,
        steps: run.steps,
        used_bytes: run.used,
    })
}

#[path = "dev_config/frozen.rs"]
pub mod frozen;
