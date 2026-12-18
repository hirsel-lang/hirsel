//! A closed component's runtime. Each runtime name its code reaches is a
//! local service over the frame (`hirsel_core_layout::component`) and the
//! `data_decode/1` providers; its one global is the entry, which builds the
//! frame, calls the root and settles the `NativeReturn`.
use super::*;
mod protected;
use hirsel_core_ir::native_layout::CallLayouts;
use hirsel_core_layout::component as frame;
use std::collections::{BTreeMap, HashMap, HashSet};

mod services;

const SERVICE: &str = "hirsel.component.";
const RUNTIME: &str = "hirsel_core_";

const ADMIT: &str = "hirsel_data_decode_admit";
const ALLOC: &str = "hirsel_data_decode_alloc";
const FREE: &str = "hirsel_data_decode_free";
const BLOCK: &str = "hirsel_data_decode_block";

const HOST_MEMORY: i128 = 1;
const FAULT: i128 = 4;

/// `NativeCall`, `NativeReturn` and `NativeBlock` (`data_decode/1`).
const CALL_STATE: u64 = 0;
const CALL_BYTES: [u64; 3] = [8, 24, 40];
const CALL_LIMITS: u64 = 56;
const CALL_KEY: u64 = 128;
const CALL_EXECUTE: u64 = 160;
const RETURN_STATUS: u64 = 0;
const RETURN_STEPS: u64 = 8;
const RETURN_CAPACITY: u64 = 16;
const BLOCK_BYTES: u64 = 56;

/// A `List[u8]` carrier: data, length, capacity.
const LIST_BYTES: u64 = 24;
const THUNKS: usize = 3;

const U8: Ty = Ty::Scalar(Scalar::U8);

/// One closed component row: the joined module's root and the one global the
/// object defines.
pub struct Component<'a> {
    pub protected: bool,
    pub root: FuncId,
    pub entry: &'a str,
}

/// Emit `module`, already closed, as a closed component: one object whose only global is the
/// entry, with no task, no guest runtime and no shared cleanup.
pub fn emit_component(
    module: Module,
    target: Target,
    profile: hirsel_core_ids::CodegenProfile,
    component: Component<'_>,
) -> Result<Vec<u8>> {
    let context = std::rc::Rc::new(crate::construction::Context::new().map_err(Error::Llvm)?);
    let mut native = sink::native::NativeSink::new(context);
    let facts = facts_enabled();
    let source = SourceEmission {
        batch_steps: false,
        test_hooks: false,
        relocatable_sites: false,
        debug_lines: false,
        fixed_sites: &[],
    };
    let provided = EmissionFacts {
        component: true,
        ..EmissionFacts::default()
    };
    let recipes =
        hirsel_core_layout::compute(&module.types).map_err(|e| refusal(format!("{e:?}")))?;
    let module = prepare(Cow::Owned(module), &recipes, source, provided);
    let analyses = Analyses::new(&module, &recipes, source, provided, facts, false);
    let mut closing = Closing::new(&mut native, component.entry);
    emit_prepared(
        &module,
        &recipes,
        &analyses,
        target,
        false,
        facts,
        source,
        provided,
        None,
        Inputs::Inline(&module),
        &mut None,
        &mut closing,
    )?;
    closing.settle()?;
    let depth = drain_depth(&module, &recipes, &closing.buffers)?;
    let mut items = analyses.items();
    let runtime = Runtime {
        module: &module,
        recipes: &recipes,
        failures: &analyses.failures,
        layouts: &analyses.call_layouts,
        facts,
        target,
    };
    for (name, signature) in std::mem::take(&mut closing.services) {
        runtime.service(&name, &signature, depth, &mut *closing.inner, &mut items)?;
    }
    if component.protected {
        closing.inner.named_metadata("hirsel.protected", &[]);
        runtime.protected_entry(&component, &mut *closing.inner, &mut items)?;
    } else {
        runtime.entry(&component, &mut *closing.inner, &mut items)?;
    }
    items.emit(&mut closing);
    closing.settle()?;
    drop(closing);
    let unresolved = native.unresolved().map_err(Error::Llvm)?;
    if !unresolved.is_empty() {
        return Err(refusal(format!(
            "the closed component reaches {}, which it does not define",
            unresolved.join(", ")
        )));
    }
    let native = native.finish().map_err(Error::Llvm)?;
    crate::loader::compile_bounded(native, profile, target, frame::FRAME_CEILING)
        .map_err(Error::Llvm)
}

fn refusal(message: String) -> Error {
    Error::Llvm(message)
}

/// What a reached runtime name does in the component.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Alloc,
    Free,
    Release,
    Enqueue,
    Zero,
    Steps,
    Compare,
    CtBarrier,
    /// A stop the guest runtime would record: the component's fault, then
    /// the failure edge.
    Fault,
}

/// The service a reached name becomes: a runtime name, or the byte order
/// the comparisons lower to.
fn short(name: &str) -> Option<&str> {
    name.strip_prefix(RUNTIME)
        .or(matches!(name, "memcmp" | "hs_ct_barrier").then_some(name))
}

fn kind(name: &str) -> Option<Kind> {
    Some(match name {
        "alloc" => Kind::Alloc,
        "free_value" | "free_box" => Kind::Free,
        "release_buffer" => Kind::Release,
        "release_buffer_enqueue" => Kind::Enqueue,
        "zero_bytes" => Kind::Zero,
        "work_steps" => Kind::Steps,
        "memcmp" => Kind::Compare,
        "hs_ct_barrier" => Kind::CtBarrier,
        "stack_out" | "raise" | "raise_capacity" | "raise_string" | "raise_unwrap"
        | "null_walk" => Kind::Fault,
        _ => return None,
    })
}

/// The LLVM parameters and result each service is called with; `None` takes any.
fn row(kind: Kind) -> Option<(&'static [Type], &'static [Type])> {
    const P: Type = Type::Ptr;
    const W: Type = Type::I64;
    Some(match kind {
        Kind::Alloc => (&[P, P, P, W, W, W, Type::I1, Type::I8], &[Type::Void]),
        Kind::Free | Kind::Zero => (&[P, P, W], &[Type::Void]),
        Kind::Release => (&[P, P, W, P, P, W], &[Type::I8, Type::I1]),
        Kind::Enqueue => (&[P, P, W, P, P, W], &[Type::Void]),
        Kind::Compare => (&[P, P, W], &[Type::I32]),
        Kind::CtBarrier => (&[W], &[W]),
        Kind::Steps | Kind::Fault => return None,
    })
}

/// The sink the component's lowered module passes through: every definition
/// becomes local but the entry, each runtime call reaches its service, and a
/// body that addresses its context anywhere but the stack limit is refused.
struct Closing<'s> {
    inner: &'s mut dyn Sink,
    entry: &'s str,
    services: BTreeMap<String, FnSig>,
    buffers: BTreeSet<String>,
    declared: BTreeSet<String>,
    defined: BTreeSet<String>,
    forwarded: BTreeSet<String>,
    refusals: Vec<String>,
    function: String,
    context: HashMap<Local, u64>,
    bits: HashSet<Local>,
    stop: Option<String>,
}

impl<'s> Closing<'s> {
    fn new(inner: &'s mut dyn Sink, entry: &'s str) -> Self {
        Self {
            inner,
            entry,
            services: BTreeMap::new(),
            buffers: BTreeSet::new(),
            declared: BTreeSet::new(),
            defined: BTreeSet::new(),
            forwarded: BTreeSet::new(),
            refusals: Vec::new(),
            function: String::new(),
            context: HashMap::new(),
            bits: HashSet::new(),
            stop: None,
        }
    }

    fn refuse(&mut self, message: String) {
        if !self.refusals.contains(&message) {
            self.refusals.push(message);
        }
    }

    fn settle(&mut self) -> Result<()> {
        let missing: Vec<_> = self.declared.difference(&self.defined).cloned().collect();
        for name in missing {
            self.refuse(format!(
                "the closed component reaches {name}, which has no body"
            ));
        }
        if self.refusals.is_empty() {
            Ok(())
        } else {
            Err(refusal(self.refusals.join("\n")))
        }
    }

    /// Record the signature a service is reached with; one service has one.
    fn service(&mut self, name: &str, sig: &FnSig) {
        let Some(short) = short(name) else {
            return;
        };
        let Some(kind) = kind(short) else {
            self.refuse(format!(
                "the closed component reaches runtime service {name}, which it does not have"
            ));
            return;
        };
        if let Some((params, results)) = row(kind) {
            let shape: Vec<_> = sig.params.iter().map(|p| p.ty.clone()).collect();
            if shape != params || !results.contains(&sig.result) {
                self.refuse(format!("the closed component calls {name} as {sig:?}"));
                return;
            }
        }
        match self.services.get(short) {
            Some(known) if format!("{known:?}") != format!("{sig:?}") => self.refuse(format!(
                "the closed component calls {name} as both {known:?} and {sig:?}"
            )),
            Some(_) => {}
            None => {
                self.services.insert(short.to_owned(), sig.clone());
            }
        }
    }

    fn offset(&self, value: &Value) -> Option<u64> {
        match value {
            Value::Local(Local::CONTEXT) => Some(0),
            Value::Local(local) => self.context.get(local).copied(),
            _ => None,
        }
    }

    fn is_bits(&self, value: &Value) -> bool {
        matches!(value, Value::Local(local) if self.bits.contains(local))
    }

    fn addresses(&mut self, op: &Operation<'_>) {
        let message = format!(
            "the closed component's {} addresses its frame in a {}",
            self.function,
            describe(op)
        );
        self.refuse(message);
    }

    /// Follow the context through one instruction: it may be passed to a
    /// call, stored, pinned, or offset to the stack limit and loaded.
    fn scan(&mut self, result: Option<Local>, op: &Operation<'_>) {
        match op {
            Operation::Gep {
                ty: Type::Int(8),
                base,
                index: Value::Int(n),
                ..
            } if self.offset(base).is_some() => {
                let at = self.offset(base).unwrap() as i128 + n;
                match (result, u64::try_from(at)) {
                    (Some(result), Ok(at)) => {
                        self.context.insert(result, at);
                    }
                    _ => self.addresses(op),
                }
            }
            Operation::Load(_, address, _) if self.offset(address).is_some() => {
                if self.offset(address) != Some(frame::STACK_LIMIT) {
                    self.addresses(op);
                }
            }
            Operation::Store(_, value, address, _) => {
                if self.offset(address).is_some()
                    || self.offset(value).is_some_and(|at| at != 0)
                    || self.is_bits(value)
                {
                    self.addresses(op);
                }
            }
            Operation::Cast(Cast::PtrToInt, _, value, _) if self.offset(value) == Some(0) => {
                match result {
                    Some(result) => {
                        self.bits.insert(result);
                    }
                    None => self.addresses(op),
                }
            }
            Operation::Call(_, callee, args, _) => {
                let pins =
                    matches!(callee, Value::Global(name) if name == "llvm.write_register.i64");
                if self.offset(callee).is_some()
                    || self.is_bits(callee)
                    || args.iter().any(|a| {
                        self.offset(a).is_some_and(|at| at != 0) || (self.is_bits(a) && !pins)
                    })
                {
                    self.addresses(op);
                }
            }
            _ => {
                if operands(op)
                    .into_iter()
                    .any(|v| self.offset(v).is_some() || self.is_bits(v))
                {
                    self.addresses(op);
                }
            }
        }
    }
}

fn describe(op: &Operation<'_>) -> &'static str {
    match op {
        Operation::Binary(..) | Operation::FNeg(..) => "arithmetic",
        Operation::Cast(..) => "cast",
        Operation::Compare(..) => "comparison",
        Operation::Select(..) | Operation::VectorSelect(..) => "select",
        Operation::Load(..) => "load",
        Operation::Store(..) => "store",
        Operation::Gep { .. } => "pointer offset",
        Operation::Phi(..) => "phi",
        Operation::Call(..) => "call",
        Operation::Return(..) => "return",
        _ => "vector or aggregate operation",
    }
}

fn operands<'v>(op: &Operation<'v>) -> Vec<&'v Value> {
    match *op {
        Operation::Binary(_, _, a, b)
        | Operation::Compare(_, _, a, b)
        | Operation::Shuffle(_, a, b, _)
        | Operation::InsertElement(_, a, _, b, _)
        | Operation::Insert(_, a, _, b, _)
        | Operation::Store(_, a, b, _) => vec![a, b],
        Operation::Select(_, c, a, b) | Operation::VectorSelect(_, _, c, a, b) => vec![c, a, b],
        Operation::Cast(_, _, v, _)
        | Operation::ExtractElement(_, v, _)
        | Operation::FNeg(_, v)
        | Operation::Load(_, v, _)
        | Operation::Extract(_, v, _)
        | Operation::Conditional(v, ..)
        | Operation::Switch(_, v, ..)
        | Operation::Return(Some((_, v))) => vec![v],
        Operation::Gep { base, index, .. } => vec![base, index],
        Operation::Phi(_, pairs) => pairs.iter().map(|(v, _)| v).collect(),
        Operation::Call(_, callee, args, _) => std::iter::once(callee).chain(args).collect(),
        Operation::Branch(_) | Operation::Return(None) | Operation::Unreachable => vec![],
    }
}

fn provider(name: &str) -> bool {
    name.starts_with("llvm.")
        || matches!(
            name,
            "memcpy" | "memmove" | "memset" | ADMIT | ALLOC | FREE | BLOCK
        )
}

impl Sink for Closing<'_> {
    fn cleanup_plan(&mut self, name: &str, family: &str, layout: &[u8]) {
        if family == "buffer" {
            self.buffers.insert(name.to_owned());
        }
        self.inner.cleanup_plan(name, family, layout);
    }
    fn global(&mut self, global: &Global) {
        if global.init.is_none() {
            self.refuse(format!("the closed component reaches {}", global.name));
            return;
        }
        let mut global = global.clone();
        if global.linkage != Linkage::Private {
            global.linkage = Linkage::Internal;
        }
        self.inner.global(&global);
    }
    fn declare(&mut self, name: &str, sig: &FnSig, attrs: &FnAttrs) {
        if provider(name) {
            if self.forwarded.insert(name.to_owned()) {
                self.inner.declare(name, sig, attrs);
            }
        } else if short(name).is_some() {
            self.service(name, sig);
        } else if !self.defined.contains(name) {
            self.declared.insert(name.to_owned());
        }
    }
    fn metadata(&mut self, id: usize, node: &Metadata) {
        self.inner.metadata(id, node);
    }
    fn named_metadata(&mut self, name: &str, ids: &[usize]) {
        self.inner.named_metadata(name, ids);
    }
    fn used(&mut self, globals: &[sink::Name]) {
        self.inner.used(globals);
    }
    fn begin_function(&mut self, name: &str, sig: &FnSig, params: &[Local], attrs: &FnAttrs) {
        if name == self.entry || name.starts_with(SERVICE) {
            self.refuse(format!("the closed component defines {name} twice"));
        }
        self.function = name.to_owned();
        self.defined.insert(name.to_owned());
        self.context.clear();
        self.bits.clear();
        self.stop = None;
        let mut attrs = attrs.clone();
        if attrs.linkage != Linkage::Private {
            attrs.linkage = Linkage::Internal;
        }
        self.inner.begin_function(name, sig, params, &attrs);
    }
    fn end_function(&mut self) {
        self.stop = None;
        self.inner.end_function();
    }
    fn block(&mut self, label: Label) {
        self.stop = None;
        self.inner.block(label);
    }
    fn alloca(&mut self, name: Local, ty: &Type, align: u32) {
        self.inner.alloca(name, ty, align);
    }
    fn instruction(&mut self, result: Option<Local>, op: Operation<'_>, location: Option<usize>) {
        let stop = self.stop.take();
        if let (Operation::Unreachable, Some(name)) = (&op, stop) {
            let message = format!(
                "the closed component stops in {} on {name}, which cannot fail",
                self.function
            );
            self.refuse(message);
        }
        self.scan(result, &op);
        if let Operation::Call(sig, Value::Global(name), args, attrs) = op
            && let Some(short) = short(name)
        {
            self.service(name, sig);
            if kind(short) == Some(Kind::Fault) {
                self.stop = Some(name.to_string());
            }
            let callee = Value::global(format!("{SERVICE}{short}"));
            self.inner
                .instruction(result, Operation::Call(sig, &callee, args, attrs), location);
            return;
        }
        self.inner.instruction(result, op, location);
    }
    fn bind(&mut self, name: Local, ty: &Type, value: Local) {
        let value_ = Value::Local(value);
        if let Some(at) = self.offset(&value_) {
            self.context.insert(name, at);
        }
        if self.bits.contains(&value) {
            self.bits.insert(name);
        }
        self.inner.bind(name, ty, value);
    }
}

/// The most buffers a release suspends at once; a cycle or a counted edge
/// has no static bound and is refused.
fn drain_depth(
    module: &Module,
    recipes: &[hirsel_core_layout::RecipeRow],
    buffers: &BTreeSet<String>,
) -> Result<u64> {
    let mut fields = Vec::new();
    for recipe in recipes {
        if let Some(drop) = &recipe.drop {
            for field in drop.fields.iter().flatten() {
                collections::collect(&field.ty, &mut fields);
            }
        }
    }
    let mut depths = frame::Depths::new(&module.types, recipes);
    let mut depth = 0;
    for name in buffers {
        let field = fields
            .iter()
            .find(|f| collections::symbol(f) == *name)
            .ok_or_else(|| refusal(format!("the closed component's buffer {name} has no field")))?;
        depth = depth.max(depths.edge(field).map_err(|refused| {
            refusal(format!(
                "the closed component's cleanup has no static drain bound: {refused:?}"
            ))
        })?);
    }
    Ok(depth)
}

/// What the services, the thunks and the entry are lowered against.
struct Runtime<'a> {
    module: &'a Module,
    recipes: &'a [hirsel_core_layout::RecipeRow],
    failures: &'a failure::Failures,
    layouts: &'a CallLayouts,
    facts: bool,
    target: Target,
}

fn local() -> FnAttrs {
    FnAttrs {
        linkage: Linkage::Internal,
        ..FnAttrs::default()
    }
}

impl<'a> Runtime<'a> {
    fn emitter<'e>(
        &'e self,
        body: &'e Body,
        abi: abi::Return,
        has_status: bool,
        sink: &'e mut dyn Sink,
        items: &'e mut Items,
    ) -> FunctionEmitter<'e> {
        cleanup::glue_emitter(
            self.module,
            self.recipes,
            self.failures,
            self.facts,
            body,
            abi,
            has_status,
            int(0),
            sink,
            items,
        )
    }

    /// Define the service `name` reached as `sig`.
    fn service(
        &self,
        name: &str,
        sig: &FnSig,
        depth: u64,
        sink: &mut dyn Sink,
        items: &mut Items,
    ) -> Result<()> {
        let kind = kind(name).expect("a recorded service has a kind");
        if kind == Kind::Fault && sig.params.first().is_none_or(|p| p.ty != Type::Ptr) {
            return Err(refusal(format!(
                "the closed component calls {RUNTIME}{name} without its context: {sig:?}"
            )));
        }
        let params: Vec<_> = (0..sig.params.len()).map(Local::Param).collect();
        sink.begin_function(&format!("{SERVICE}{name}"), sig, &params, &local());
        let body = Body::default();
        let mut e = self.emitter(
            &body,
            abi::Return::on_target(self.target, &[]),
            false,
            sink,
            items,
        );
        let p = |i: usize| Value::Local(Local::Param(i));
        match kind {
            Kind::Alloc => e.alloc_service(),
            Kind::Free => {
                e.release_block(&p(0), &p(1), &p(2));
                e.ret_void();
            }
            Kind::Zero => {
                e.intrinsic_void(
                    "llvm.memset.p0.i64",
                    &[
                        ptr(p(1)),
                        (Parameter::plain(Type::I8), int(0)),
                        word(p(2)),
                        (Parameter::plain(Type::I1), FALSE),
                    ],
                );
                e.ret_void();
            }
            Kind::Enqueue => {
                let list = p(0);
                for (t, value, at) in [
                    (Type::Ptr, p(1), memory_layout::WORKLIST_NODE as u64),
                    (Type::I64, int(0), memory_layout::WORKLIST_DESCRIPTOR as u64),
                    (Type::I64, p(5), memory_layout::WORKLIST_POINT as u64),
                    (Type::I64, p(2), frame::WORKLIST_CHARGE),
                    (Type::Ptr, p(3), frame::WORKLIST_PAYLOAD),
                    (Type::Ptr, p(4), frame::WORKLIST_RECIPE),
                ] {
                    e.put(&t, &value, &list, at);
                }
                e.ret_void();
            }
            Kind::Release => e.release_service(depth, &sig.result)?,
            Kind::Steps => e.answer(&sig.result, 0),
            Kind::Compare => e.compare_service(),
            Kind::CtBarrier => {
                // The tied register keeps every bit, but its output remains
                // opaque even after LLVM inlines the service.
                let value = e.emit(Operation::Call(
                    sig,
                    &Value::InlineAsm("", "=r,0", true),
                    &[p(0)],
                    &CallAttrs::default(),
                ));
                e.ret(&Type::I64, &value);
            }
            Kind::Fault => {
                e.sticky(&p(0), FAULT);
                e.answer(&sig.result, 1);
            }
        }
        drop(e);
        sink.end_function();
        Ok(())
    }

    /// `hirsel_data_decode_component(call, ret)`: build the frame and the
    /// root's arguments on this stack, call the root, and settle `ret`. A call
    /// that stops without returning answers its recorded status, or a fault.
    fn entry(
        &self,
        component: &Component<'_>,
        sink: &mut dyn Sink,
        items: &mut Items,
    ) -> Result<()> {
        let module = self.module;
        let root = &module.functions[component.root.index()];
        let core = &module.signatures[root.signature.index()];
        let public = abi::Return::for_signature(self.target, core, self.layouts, true);
        let wrong = || {
            refusal(format!(
                "the closed component's root is not (plan, ops, input, limits, key, execute, admit, emit, mirror) -> Settled: {core:?}"
            ))
        };
        let execute = match core.params.get(5) {
            Some(&Param::Value(t)) if t == Ty::Scalar(Scalar::Bool) => t,
            _ => return Err(wrong()),
        };
        if root.body.is_none()
            || public.indirect
            || core.params.len() != 9
            || public.fields.len() != 3
            || public.fields[2] != U8
            || self.target.c_abi().context_argument(false).operand != 0
        {
            return Err(wrong());
        }
        let (status_at, steps_at) = match public.fields[..2] {
            [U8, Ty::Scalar(Scalar::U64)] => (0, 1),
            [Ty::Scalar(Scalar::U64), U8] => (1, 0),
            _ => return Err(wrong()),
        };
        let mut thunks = Vec::new();
        for k in 0..THUNKS {
            let callable = core.params[6 + k]
                .row()
                .and_then(|t| match &module.types[t.index()].body {
                    hirsel_core_layout::Body::Record(fields) => match fields[..] {
                        [
                            hirsel_core_layout::Field {
                                ty: FieldTy::ScopedFn(g),
                                ..
                            },
                        ] => Some(g.index()),
                        _ => None,
                    },
                    _ => None,
                })
                .ok_or_else(wrong)?;
            let name = format!("{SERVICE}thunk.{k}");
            self.thunk(k, &module.signatures[callable], &name, sink, items)?;
            thunks.push(name);
        }
        let (expected, _) = public.parameters(core, self.layouts, false, |_| 0);

        let params = [Local::Param(0), Local::Param(1)];
        let signature = FnSig::plain(Type::Void, [Type::Ptr, Type::Ptr]);
        sink.begin_function(component.entry, &signature, &params, &FnAttrs::default());
        let body = Body::default();
        let mut e = self.emitter(
            &body,
            abi::Return::on_target(self.target, &[]),
            false,
            sink,
            items,
        );
        let (call, ret) = (Value::Local(params[0]), Value::Local(params[1]));
        let f = e.temp(Type::bytes(frame::FRAME_BYTES));
        for at in (0..frame::FRAME_BYTES).step_by(8) {
            e.put(&Type::I64, &int(0), &f, at);
        }
        let state = e.word(&Type::Ptr, &call, CALL_STATE);
        e.put(&Type::Ptr, &state, &f, frame::STATE);
        e.put(&Type::Ptr, &ret, &f, frame::RETURN);
        let top = e.intrinsic("llvm.stacksave.p0", Type::Ptr, &[]);
        let sp = e.cast(Cast::PtrToInt, &Type::Ptr, &top, &Type::I64);
        let budget = int(frame::STACK_BUDGET);
        let low = e.cmp(Predicate::Ult, &Type::I64, &sp, &budget);
        let limit = e.bin(Binary::Sub, &Type::I64, &sp, &budget);
        let limit = e.select(&Type::I64, &low, &int(0), &limit);
        e.put(&Type::I64, &limit, &f, frame::STACK_LIMIT);

        let lists = e.temp(Type::bytes(LIST_BYTES * CALL_BYTES.len() as u64));
        let mut places = Vec::new();
        for (k, at) in CALL_BYTES.into_iter().enumerate() {
            let data = e.word(&Type::Ptr, &call, at);
            let len = e.word(&Type::I64, &call, at + 8);
            let list = e.offset(&lists, k as u64 * LIST_BYTES);
            e.put(&Type::Ptr, &data, &list, 0);
            e.put(&Type::I64, &len, &list, 8);
            e.put(&Type::I64, &len, &list, 16);
            places.push(list);
        }
        places.push(e.offset(&call, CALL_LIMITS));
        places.push(e.offset(&call, CALL_KEY));
        let closures = e.temp(Type::bytes(16 * THUNKS as u64));
        let mut closure_places = Vec::new();
        for (k, thunk) in thunks.into_iter().enumerate() {
            let closure = e.offset(&closures, 16 * k as u64);
            e.put(&Type::Ptr, &Value::global(thunk), &closure, 0);
            e.put(&Type::Ptr, &f, &closure, 8);
            closure_places.push(closure);
        }
        let mut args = vec![ptr(f.clone())];
        for (i, &p) in core.params.iter().enumerate() {
            if i == 5 {
                let byte = e.word(&Type::I8, &call, CALL_EXECUTE);
                let flag = e.cmp(Predicate::Ne, &Type::I8, &byte, &int(0));
                let parameter = public.value_parameter(execute);
                let flag = if parameter.ty == Type::I1 {
                    flag
                } else {
                    e.zext(&Type::I1, &flag, &parameter.ty)
                };
                args.push((parameter, flag));
                continue;
            }
            let place = if i < 5 {
                places[i].clone()
            } else {
                closure_places[i - 6].clone()
            };
            match self.layouts.parameter(p) {
                Some(record) => {
                    let values = e.load_record(record, &place);
                    args.extend(
                        record
                            .fields()
                            .iter()
                            .zip(values)
                            .map(|(&(_, t), v)| (public.value_parameter(t), v)),
                    );
                }
                None => args.push(ptr(place)),
            }
        }
        args.push(word(int(0)));
        let shape: Vec<_> = args.iter().map(|(p, _)| p.ty.clone()).collect();
        let want: Vec<_> = expected.iter().map(|p| p.ty.clone()).collect();
        if shape != want {
            return Err(wrong());
        }
        let callee = Value::global(e.items.function_symbol(component.root).to_owned());
        let results = e.invoke(&public, &callee, args, &CallAttrs::default());
        let sticky = e.word(&Type::I8, &f, frame::STATUS);
        let stopped = e.bin(Binary::Or, &Type::I8, &results[2], &sticky);
        let stopped = e.cmp(Predicate::Ne, &Type::I8, &stopped, &int(0));
        let recorded = e.cmp(Predicate::Ne, &Type::I8, &sticky, &int(0));
        let stop_status = e.select(&Type::I8, &recorded, &sticky, &int(FAULT));
        let stop_steps = e.word(&Type::I64, &f, frame::STEPS);
        let status = e.select(&Type::I8, &stopped, &stop_status, &results[status_at]);
        let steps = e.select(&Type::I64, &stopped, &stop_steps, &results[steps_at]);
        e.put(&Type::I8, &status, &ret, RETURN_STATUS);
        e.put(&Type::I64, &steps, &ret, RETURN_STEPS);
        e.ret_void();
        drop(e);
        sink.end_function();
        Ok(())
    }

    /// The `k`th closure the root calls back through, under the closure call
    /// ABI `(ctx, env, params.., site) -> (results.., status)`; its
    /// environment is the frame.
    fn thunk(
        &self,
        k: usize,
        sig: &Signature,
        name: &str,
        sink: &mut dyn Sink,
        items: &mut Items,
    ) -> Result<()> {
        let unexpected = || {
            refusal(format!(
                "a component closure has an unexpected signature: {sig:?}"
            ))
        };
        let abi = abi::Return::for_signature(self.target, sig, self.layouts, true);
        if abi.indirect || sig.dest.is_some() || sig.params.is_empty() {
            return Err(unexpected());
        }
        let (params, locals) = abi.parameters(sig, self.layouts, false, |_| 0);
        let types: Vec<Type> = sig.params[1..]
            .iter()
            .map(|p| match p.value() {
                Some(t) => ty(t),
                None => Type::Ptr,
            })
            .collect();
        sink.begin_function(name, &abi.signature(params), &locals, &local());
        let body = Body::default();
        let mut e = self.emitter(&body, abi.clone(), true, sink, items);
        let frame = Value::Local(Local::Param(0));
        let mut values = Vec::new();
        for (i, &p) in sig.params.iter().enumerate().skip(1) {
            if let Some(record) = self.layouts.parameter(p) {
                let fields: Vec<_> = (0..record.fields().len())
                    .map(|j| Value::Local(Local::ParamField(i, j)))
                    .collect();
                let at = e.temp(Type::bytes(record.size));
                e.store_record(record, &at, &fields);
                values.push(at);
            } else {
                values.push(Value::Local(Local::Param(i)));
            }
        }
        let i64 = Type::I64;
        let answer = match (k, &values[..], &types[..]) {
            (0, [n], [Type::I64]) => {
                let state = e.word(&Type::Ptr, &frame, frame::STATE);
                let ret = e.word(&Type::Ptr, &frame, frame::RETURN);
                let capacity = e.offset(&ret, RETURN_CAPACITY);
                let refused =
                    e.call_c_symbol(ADMIT, &[U8], &[ptr(state), word(n.clone()), ptr(capacity)]);
                Some(e.cmp(Predicate::Eq, &Type::I8, &refused[0], &int(0)))
            }
            (
                1,
                [bytes, align, charge, graph, parent, offset],
                [
                    Type::Ptr,
                    Type::I64,
                    Type::I64,
                    Type::I8,
                    Type::I64,
                    Type::I64,
                ],
            ) => {
                let block = e.temp(Type::bytes(BLOCK_BYTES));
                let data = e.word(&Type::Ptr, bytes, 0);
                let len = e.word(&i64, bytes, 8);
                e.put(&Type::Ptr, &data, &block, 0);
                for (value, at) in [(len, 8), (align.clone(), 16), (charge.clone(), 24)] {
                    e.put(&i64, &value, &block, at);
                }
                e.put(&Type::I8, graph, &block, 32);
                e.put(&i64, parent, &block, 40);
                e.put(&i64, offset, &block, 48);
                let state = e.word(&Type::Ptr, &frame, frame::STATE);
                let refused = e.call_c_symbol(BLOCK, &[U8], &[ptr(state), ptr(block)]);
                Some(e.cmp(Predicate::Eq, &Type::I8, &refused[0], &int(0)))
            }
            (2, [steps], [Type::I64]) => {
                e.put(&i64, steps, &frame, frame::STEPS);
                None
            }
            _ => return Err(unexpected()),
        };
        if abi.fields.len() != usize::from(answer.is_some()) + 1 {
            return Err(unexpected());
        }
        let values: Vec<_> = answer
            .map(|ok| {
                let t = ty(abi.fields[0]);
                e.zext(&Type::I1, &ok, &t)
            })
            .into_iter()
            .collect();
        e.return_values(&values);
        drop(e);
        sink.end_function();
        Ok(())
    }
}
