//! Returnable waits: the waits a task parks at with its stack given back
//! (owned network waits, unit-connection sends and receives, task joins, and
//! the channel receives of represented functions).
//!
//! A wait is returnable when every frame from the task's entry down to it is a
//! body of this module represented in the task's frame record. Each such body
//! gets a private variant that keeps its slots, its result place and the
//! values it needs across the wait in its part of the record: a site word,
//! then the child area its callee uses, then the homes. A return copies the
//! result out to the caller's place. A parked callee leaves its site word
//! nonzero; its caller stores its own site number and returns, so the task's
//! entry returns to the dispatcher and the stack goes back to the pool. The runtime
//! resumes by entering the entry again with the same arguments on a pooled
//! stack: each variant reads its site word and jumps to that site's resume
//! block, which reloads what the call needs and makes it again. A wait's own
//! row continues the parked operation, so nothing before the wait runs twice.
//!
//! The rule is a function of the module alone. A function is represented when
//! it reaches a wait through direct calls of represented functions, has none
//! of the refused forms (frame storage, regions, limits, step scopes,
//! isolation, vectors, `never`, recursion), and every address it needs after a
//! wait is computed from parameters and constants alone. The variant is built
//! from the body with each join parameter that every reachable edge feeds one
//! value replaced by that value, which dominates the join, so an address based
//! on such a parameter is based on what it forwards. A task entry is
//! represented when its spawn names the entry adapter and a represented callee
//! that reaches an owned wait (a returnable row, [`Wait`]), whose code pointer
//! the spawning body stores; a task that reaches only channel receives keeps
//! its stack. Below such an entry, a channel receive, or a call of a function
//! that reaches one, is a site when the caller's shape allows it. Every other
//! wait keeps the stackful drive.
mod uses;
use uses::map_uses;

use crate::extent::{operands, terminator_uses};
use crate::liveness::{Set, cut, has, join, live_after, params, put, successors};
use homes::homed_slots;
mod homes;
mod projected;
mod shape;
use shape::shape;
mod build;
use build::{Calls, build};
mod job;
use job::transfer_job;
mod row;
use row::Row;
mod report;
mod sites;
mod spawns;
use crate::*;
use hirsel_core_ids::ContentHash;
pub use report::report;
use sites::{Calling, Site, sites_of};
use spawns::Spawn;
pub(crate) use spawns::spawns;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The record's area is only as aligned as its block and header make it,
/// eight bytes (`tasks::FrameRecord`), so each level is laid out at that
/// alignment: its word, then its child area, then its homes, and a home that
/// needs more alignment refuses the function.
const CHILD: u64 = 8;
const ALIGN: u64 = 8;

/// Why a function cannot be represented.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Never,
    Vectors,
    FrameAlloc,
    PromoteFrame,
    Region,
    Limit,
    StepScope,
    Isolate,
    Recursive,
    NoSite,
    LiveAddress,
    SlotLayout,
    ResultPlace,
}

/// Whether the call at instruction `k` of `body` is the last thing its
/// function does: it cannot fail, it writes its result into the caller's own
/// result place (directly, or into a slot then copied whole into it), and only
/// address arithmetic, that copy and a return of no values follow it. Its
/// caller then holds nothing live across it and passes its result through
/// unchanged.
fn tail_like(module: &Module, f: &Function, body: &Body, k: usize) -> bool {
    let Inst::Call { call } = body.insts[k] else {
        return false;
    };
    let c = &body.calls[call.index()];
    let own = &module.signatures[f.signature.index()];
    let sig = &module.signatures[c.signature.index()];
    let (Some(r), Some(mine)) = (sig.dest, own.dest) else {
        return false;
    };
    if c.fail.is_some() || r != mine || !sig.results.is_empty() || !own.results.is_empty() {
        return false;
    }
    let d = params(body, 0)[0];
    let bare = |a: AddressId| {
        let info = &body.addresses[a.index()];
        info.steps
            .get(&body.pools.steps)
            .unwrap_or_default()
            .is_empty()
            && info.ty == PlaceTy::Declared(r)
    };
    let Some(&Arg::Address(to)) = c.args.get(&body.pools.args).unwrap_or_default().first() else {
        return false;
    };
    if !bare(to) {
        return false;
    }
    // The slot the callee writes, when it is not the caller's own place.
    let relay = match body.addresses[to.index()].base {
        AddressBase::Value(v) if v == d => None,
        AddressBase::Slot(slot) => Some(slot),
        _ => return false,
    };
    let on_slot = |a: AddressId| {
        bare(a)
            && matches!(body.addresses[a.index()].base, AddressBase::Slot(x) if Some(x) == relay)
    };
    let pointer_of = |v: ValueId| {
        body.insts.iter().any(
            |i| matches!(*i, Inst::Pointer { result, address } if result == v && on_slot(address)),
        )
    };
    let mut copied = false;
    let Some(mut bi) = body.blocks.iter().position(|b| {
        (b.insts.start as usize..(b.insts.start + b.insts.len) as usize).contains(&k)
    }) else {
        return false;
    };
    let mut from = k + 1;
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(bi) {
            return false;
        }
        let range = body.blocks[bi].insts;
        for inst in &body.insts[from..(range.start + range.len) as usize] {
            match *inst {
                Inst::Pointer { .. }
                | Inst::Address { fail: None, .. }
                | Inst::LayoutConst { .. }
                | Inst::Const { .. }
                | Inst::StorageDead { .. } => {}
                Inst::Copy { to, from, .. } if relay.is_some() && !copied => {
                    let into_own = bare(to)
                        && matches!(body.addresses[to.index()].base, AddressBase::Value(v) if v == d);
                    let out_of_slot = on_slot(from)
                        || bare(from)
                            && matches!(body.addresses[from.index()].base, AddressBase::Value(v) if pointer_of(v));
                    if !into_own || !out_of_slot {
                        return false;
                    }
                    copied = true;
                }
                _ => return false,
            }
        }
        match &body.terminators[bi] {
            Terminator::Jump(e) => {
                let edge = &body.edges[e.index()];
                if !edge
                    .args
                    .get(&body.pools.values)
                    .unwrap_or_default()
                    .is_empty()
                {
                    return false;
                }
                bi = edge.target.index();
                from = body.blocks[bi].insts.start as usize;
            }
            Terminator::Return(values) => {
                return values
                    .get(&body.pools.values)
                    .unwrap_or_default()
                    .is_empty()
                    && copied == relay.is_some();
            }
            _ => return false,
        }
    }
}

/// Whether `f`'s own body makes an owned wait (a returnable row, [`Wait`]).
/// A separately lowered library holds no variant of its own, so a program
/// lowers each such function itself and the rule sees through it.
pub fn waits_owned(module: &Module, f: FuncId) -> bool {
    module.functions[f.index()]
        .body
        .as_ref()
        .is_some_and(|b| b.calls.iter().any(|c| leaf(c.callee).is_some()))
}

fn leaf(callee: Callee) -> Option<Wait> {
    match callee {
        Callee::Runtime(row) => Wait::of(row),
        _ => None,
    }
}

/// The returnable form of a channel receive. A receive is a site only in a
/// function that is represented through its owned waits, and only when its
/// shape allows: it makes no function represented on its own, and one that
/// cannot be represented keeps the stackful drive (`shaped`).
fn receive(callee: Callee) -> Option<RtOp> {
    match callee {
        Callee::Runtime(RtOp::Receive { item }) => Some(RtOp::ReceiveRec { item }),
        _ => None,
    }
}

fn refusal(module: &Module, f: &Function, body: &Body) -> Option<Refusal> {
    let sig = &module.signatures[f.signature.index()];
    if sig.never {
        return Some(Refusal::Never);
    }
    if f.versioned || sig.has_vectors() || body.values.iter().any(|t| matches!(t, Ty::Vector(_))) {
        return Some(Refusal::Vectors);
    }
    for inst in &body.insts {
        let r = match *inst {
            Inst::Alloc {
                place: AllocPlace::LentFrame(_),
                ..
            }
            | Inst::FrameAdmit { .. }
            | Inst::FrameActive { .. }
            | Inst::FrameRefund { .. } => Some(Refusal::FrameAlloc),
            Inst::PromoteFrame { .. } => Some(Refusal::PromoteFrame),
            Inst::RegionOpen { .. } | Inst::RegionClose { .. } | Inst::Trim { .. } => {
                Some(Refusal::Region)
            }
            Inst::Alloc {
                place: AllocPlace::Region(_),
                ..
            } => Some(Refusal::Region),
            Inst::LimitEnter { .. } | Inst::LimitExit => Some(Refusal::Limit),
            Inst::Call { call } => match body.calls[call.index()].callee {
                Callee::Runtime(
                    RtOp::StepEnter | RtOp::StepEnterClamped | RtOp::StepLeave | RtOp::StepCatch,
                ) => Some(Refusal::StepScope),
                Callee::Runtime(RtOp::IsolateEnter | RtOp::IsolateLeave | RtOp::IsolateCatch) => {
                    Some(Refusal::Isolate)
                }
                _ => None,
            },
            _ => None,
        };
        if r.is_some() {
            return r;
        }
    }
    None
}

/// `body` with each block parameter that can hold only one other value
/// replaced by that value. A parameter is such when its block is entered only
/// by edges, from reachable blocks, and every edge carries either that value or
/// the parameter itself. Each such edge uses the value at the end of its
/// block, so the value's definition dominates every predecessor and so the
/// block: it dominates every use of the parameter, and the two are equal
/// wherever the parameter is read. A resume then reaches what the parameter
/// named through its one definition, as the prologue or the record holds it.
fn forwarded(body: &Body) -> Body {
    let n = body.blocks.len();
    let mut reachable = vec![false; n];
    let mut work = vec![0];
    while let Some(bi) = work.pop() {
        if std::mem::replace(&mut reachable[bi], true) {
            continue;
        }
        work.extend(successors(body, bi));
        let range = body.blocks[bi].insts;
        for inst in range.get(&body.insts).unwrap_or_default() {
            work.extend(inst.fail(body).map(|f| f.index()));
        }
    }
    let mut entered = vec![false; n];
    for inst in &body.insts {
        if let Some(f) = inst.fail(body) {
            entered[f.index()] = true;
        }
    }
    for t in &body.terminators {
        if let Terminator::Raise {
            cleanup: Some(c), ..
        } = *t
        {
            entered[c.index()] = true;
        }
    }
    let mut incoming: Vec<Vec<EdgeId>> = vec![vec![]; n];
    for (bi, terminator) in body.terminators.iter().enumerate() {
        let mut out = vec![];
        match terminator {
            Terminator::Jump(e) => out.push(*e),
            Terminator::Branch { yes, no, .. } => out.extend([*yes, *no]),
            Terminator::Switch {
                arms, otherwise, ..
            } => {
                out.extend(
                    arms.get(&body.pools.arms)
                        .unwrap_or_default()
                        .iter()
                        .map(|a| a.edge),
                );
                out.push(*otherwise);
            }
            _ => {}
        }
        for e in out {
            let target = body.edges[e.index()].target.index();
            if !reachable[bi] {
                entered[target] = true;
            }
            incoming[target].push(e);
        }
    }
    let mut to: HashMap<ValueId, ValueId> = HashMap::new();
    let resolve = |to: &HashMap<ValueId, ValueId>, mut v: ValueId| {
        while let Some(&w) = to.get(&v) {
            v = w;
        }
        v
    };
    loop {
        let mut changed = false;
        for bi in 1..n {
            if entered[bi] || !reachable[bi] || incoming[bi].is_empty() {
                continue;
            }
            for (i, &p) in params(body, bi).iter().enumerate() {
                if to.contains_key(&p) {
                    continue;
                }
                let mut only = None;
                let mut one = true;
                for &e in &incoming[bi] {
                    let args = body.edges[e.index()]
                        .args
                        .get(&body.pools.values)
                        .unwrap_or_default();
                    let a = resolve(&to, args[i]);
                    if a == p {
                        continue;
                    }
                    match only {
                        None => only = Some(a),
                        Some(x) if x == a => {}
                        Some(_) => one = false,
                    }
                }
                if let (true, Some(v)) = (one, only) {
                    to.insert(p, v);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut b = body.clone();
    if to.is_empty() {
        return b;
    }
    let mut f = |v: ValueId| resolve(&to, v);
    for inst in &mut b.insts {
        *inst = map_uses(inst, &mut f);
    }
    for call in &mut b.calls {
        if let Callee::Indirect(v) | Callee::PackExport(v) = &mut call.callee {
            *v = f(*v);
        }
    }
    for arg in &mut b.pools.args {
        if let Arg::Value(v) = arg {
            *v = f(*v);
        }
    }
    for info in &mut b.addresses {
        if let AddressBase::Value(v) = &mut info.base {
            *v = f(*v);
        }
    }
    for step in &mut b.pools.steps {
        if let Step::Index(x) | Step::Element(x) | Step::Byte(x) = step {
            *x = f(*x);
        }
    }
    for t in &mut b.terminators {
        match t {
            Terminator::Branch { condition, .. } => *condition = f(*condition),
            Terminator::Switch { value, .. } => *value = f(*value),
            Terminator::Raise {
                cause:
                    RaiseCause::Capacity {
                        requested,
                        available,
                    },
                ..
            } => {
                *requested = f(*requested);
                *available = f(*available);
            }
            _ => {}
        }
    }
    // Edge arguments and returned values are uses; they get ranges of their
    // own, since results and block parameters share the value pool.
    for e in 0..b.edges.len() {
        let args: Vec<ValueId> = b.edges[e]
            .args
            .get(&b.pools.values)
            .unwrap_or_default()
            .iter()
            .map(|&v| f(v))
            .collect();
        b.edges[e].args = PoolRange::push(&mut b.pools.values, args);
    }
    for t in 0..b.terminators.len() {
        if let Terminator::Return(r) = b.terminators[t] {
            let values: Vec<ValueId> = r
                .get(&b.pools.values)
                .unwrap_or_default()
                .iter()
                .map(|&v| f(v))
                .collect();
            b.terminators[t] = Terminator::Return(PoolRange::push(&mut b.pools.values, values));
        }
    }
    b
}

/// The values a variant computes in its prologue, so that every resume has
/// them: parameters, constants, and pointers into its record or parameters
/// whose addresses cannot fail. Also the pointer instructions to compute
/// there, in an order that defines each operand first.
fn prologue_plan(body: &Body) -> (Vec<bool>, Vec<usize>) {
    let mut prologue = vec![false; body.values.len()];
    for p in params(body, 0) {
        prologue[p.index()] = true;
    }
    for inst in &body.insts {
        if let Some(v) = hoisted(inst) {
            prologue[v.index()] = true;
        }
    }
    let mut evaluations = vec![0u32; body.addresses.len()];
    for inst in &body.insts {
        if let Inst::Address { address, .. } = *inst {
            evaluations[address.index()] += 1;
        }
    }
    // A place is fixed when the prologue can name it before any check runs: a
    // `case_field` needs the case its body established, so it stays in place.
    let fixed = |prologue: &[bool], a: AddressId| -> bool {
        let mut x = Some(a);
        while let Some(y) = x {
            let info = &body.addresses[y.index()];
            let steps = info.steps.get(&body.pools.steps).unwrap_or_default();
            if steps
                .iter()
                .any(|s| matches!(s, Step::Deref | Step::Element(_) | Step::CaseField { .. }))
            {
                return false;
            }
            let (values, base) = address_values(body, y);
            if values.iter().any(|v| !prologue[v.index()]) {
                return false;
            }
            x = base;
        }
        true
    };
    let mut pointers = vec![];
    loop {
        let mut changed = false;
        for (k, inst) in body.insts.iter().enumerate() {
            if let Inst::Pointer { result, address } = *inst
                && !prologue[result.index()]
                && fixed(&prologue, address)
            {
                prologue[result.index()] = true;
                pointers.push(k);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    (prologue, pointers)
}

/// The address chain of `a`, bases first.
fn chain(body: &Body, a: AddressId) -> Vec<AddressId> {
    let mut out = vec![];
    let mut x = Some(a);
    while let Some(y) = x {
        out.push(y);
        x = address_values(body, y).1;
    }
    out.reverse();
    out
}

fn hoisted(inst: &Inst) -> Option<ValueId> {
    match *inst {
        Inst::Const { result, .. }
        | Inst::FunctionRef { result, .. }
        | Inst::ReadStatic { result, .. }
        | Inst::DescriptorRef { result, .. }
        | Inst::LayoutConst { result, .. } => Some(result),
        _ => None,
    }
}

fn map_fail(inst: &mut Inst, f: impl Fn(BlockId) -> BlockId) {
    match inst {
        Inst::Step { fail }
        | Inst::StackCheck { fail }
        | Inst::Unary { fail, .. }
        | Inst::Binary { fail, .. }
        | Inst::Simd { fail, .. }
        | Inst::Address { fail, .. }
        | Inst::Drop { fail, .. }
        | Inst::SeqTruncate { fail, .. } => {
            if let Some(b) = fail {
                *b = f(*b);
            }
        }
        _ => {}
    }
}

/// The value operands of an address, and its base address.
fn address_values(b: &Body, a: AddressId) -> (Vec<ValueId>, Option<AddressId>) {
    let info = &b.addresses[a.index()];
    let mut values = vec![];
    let mut base = None;
    match info.base {
        AddressBase::Slot(_) => {}
        AddressBase::Value(v) => values.push(v),
        AddressBase::Address(x) => base = Some(x),
    }
    for s in info.steps.get(&b.pools.steps).unwrap_or_default() {
        if let Step::Index(x) | Step::Element(x) | Step::Byte(x) = *s {
            values.push(x);
        }
    }
    (values, base)
}

fn derefs(b: &Body, a: AddressId) -> bool {
    b.addresses[a.index()]
        .steps
        .get(&b.pools.steps)
        .unwrap_or_default()
        .contains(&Step::Deref)
}

/// What a function's variant needs, computed before any body is built.
#[derive(Clone, Debug)]
struct Shape {
    required: BTreeSet<projected::Borrow>,
    sites: BTreeMap<usize, Site>,
    /// Values kept in the record across a site.
    demoted: Vec<ValueId>,
    /// The demoted values a resume at each site reads: what is live after it
    /// and what its call takes, less the call's own results. A park copies them
    /// into the record and the resume copies them back; between waits they
    /// live in frame slots, so a wait that does not park touches no record.
    kept: BTreeMap<usize, Vec<ValueId>>,
    /// Record offset of each site's kept values: sites share the cells of a
    /// value type, as only one site's values are in the record at a time.
    kept_at: BTreeMap<(usize, ValueId), u64>,
    /// Record offset of each callee's record in the child area.
    child_at: BTreeMap<FuncId, u64>,
    saved_addresses: BTreeMap<AddressId, u64>,
    /// Addresses evaluated again at each resume, bases first.
    reevaluated: BTreeMap<usize, Vec<AddressId>>,
    /// Addresses only the site's call takes, built afresh at each resume.
    cloned: BTreeMap<usize, Vec<AddressId>>,
    /// Record offset of each slot a resume may read; the others stay in the
    /// frame.
    slot_at: Vec<Option<u64>>,
    /// The result place's parameter, type, record offset and size. A backend may
    /// keep a result it returns in registers in a place of the frame, which a
    /// resume would find empty, so the variant builds it in the record and
    /// copies it out at each return.
    dest: Option<(ValueId, TypeId, u64, u64)>,
    /// The function's whole area, its own word first.
    area: u64,
    sizes: Sizes,
}

/// The parts of a function's record area, in bytes, for the report.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sizes {
    /// The child area: a record for each distinct callee, or a leaf's word.
    pub child: u64,
    /// Slots kept in the record, and all the body's slots.
    pub slots: u64,
    pub all_slots: u64,
    pub dest: u64,
    pub demoted: u64,
    pub area: u64,
    /// Channel receives that are sites, and those the shape left stackful.
    pub receives: u64,
    pub stackful_receives: u64,
    /// Nothing reads the job after a site: a transfer root's moved input may
    /// be freed at its first park ([`job::job_dead`]).
    pub job_dead: bool,
}

pub(crate) fn place_layout(
    module: &Module,
    recipes: &[hirsel_core_layout::RecipeRow],
    t: PlaceTy,
) -> Option<(u64, u64)> {
    match t {
        PlaceTy::Value(Ty::Scalar(s)) => Some((s.size(), s.size())),
        PlaceTy::Value(Ty::Ptr(_)) => Some((8, 8)),
        PlaceTy::Value(Ty::Vector(_)) => None,
        PlaceTy::Declared(t)
            if matches!(
                module.types[t.index()].repr,
                hirsel_core_layout::Repr::Resource | hirsel_core_layout::Repr::Region
            ) =>
        {
            Some((8, 8))
        }
        PlaceTy::Declared(t) => match &recipes.get(t.index())?.layout {
            hirsel_core_layout::Layout::Fixed(f) => Some((f.size, f.align.max(1))),
            _ => None,
        },
    }
}

fn round(x: u64, a: u64) -> u64 {
    x.div_ceil(a) * a
}

/// What [`apply`] did, for the driver's report.
#[derive(Clone, Debug, Default)]
pub struct Applied {
    /// Functions with a represented variant, and why the others that reach an
    /// owned wait were refused.
    pub represented: Vec<FuncId>,
    pub refused: Vec<(FuncId, Refusal)>,
    /// Spawns whose task entry was replaced by a root variant.
    pub roots: usize,
    /// Transfer targets given a root of their own, with that root's sizes.
    pub transfers: Vec<(FuncId, Sizes)>,
    /// Spawns of entries that reach an owned wait but stay stackful.
    pub stackful_roots: usize,
    /// Each such spawn's entry, stored callee and reason.
    pub stackful: Vec<(FuncId, FuncId, Stackful)>,
    /// The record area of each variant, roots by their entry adapter.
    pub sizes: Vec<(FuncId, Sizes)>,
}

/// Why a spawn whose callee reaches an owned wait keeps the stackful drive.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stackful {
    /// The stored callee is not represented.
    Callee,
    /// The entry adapter's step-free body has no single indirect call.
    StepFree,
    /// The entry adapter itself cannot be represented.
    Entry(Refusal),
}

/// A root variant's plan: the entry body it is built from, with its one
/// indirect call made a direct call of `callee`.
struct Form {
    entry: FuncId,
    callee: FuncId,
    body: Body,
    shape: Shape,
}

fn sig_id(module: &mut Module, s: Signature) -> SigId {
    if let Some(i) = module.signatures.iter().position(|x| *x == s) {
        return SigId(i as u32);
    }
    module.signatures.push(s);
    SigId(module.signatures.len() as u32 - 1)
}

/// The shape of `body` with its receives as sites, or, when that is refused,
/// without them.
fn shaped(
    module: &Module,
    recipes: &[hirsel_core_layout::RecipeRow],
    body: &Body,
    signature: &Signature,
    calling: Calling<'_>,
    callees: &BTreeMap<usize, Shape>,
) -> Result<Shape, Refusal> {
    let all = sites_of(body, calling, true);
    let owned = sites_of(body, calling, false);
    if all.len() == owned.len() {
        return shape(module, recipes, body, signature, owned, callees);
    }
    let receives = (all.len() - owned.len()) as u64;
    shape(module, recipes, body, signature, all, callees).or_else(|_| {
        let mut s = shape(module, recipes, body, signature, owned, callees)?;
        s.sizes.stackful_receives = receives;
        Ok(s)
    })
}

/// Give every represented task entry and the functions it reaches a variant
/// that parks at owned waits with its stack given back.
pub fn apply(module: &mut Module) -> Applied {
    let mut applied = Applied::default();
    let Ok(recipes) = hirsel_core_layout::compute(&module.types) else {
        return applied;
    };
    let n = module.functions.len();
    // Functions that reach an owned wait through direct calls, and those that
    // reach an owned wait or a channel receive.
    let reach = |seed: &dyn Fn(Callee) -> bool| {
        let mut reaches = vec![false; n];
        loop {
            let mut changed = false;
            for f in 0..n {
                if reaches[f] {
                    continue;
                }
                let Some(body) = &module.functions[f].body else {
                    continue;
                };
                if body.calls.iter().any(|c| {
                    seed(c.callee) || matches!(c.callee, Callee::Direct(g) if reaches[g.index()])
                }) {
                    reaches[f] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        reaches
    };
    let owns = reach(&|c| leaf(c).is_some());
    let reaches = reach(&|c| leaf(c).is_some() || receive(c).is_some());
    let forms: Vec<Option<Body>> = (0..n)
        .map(|f| {
            reaches[f]
                .then(|| module.functions[f].body.as_ref().map(forwarded))
                .flatten()
        })
        .collect();
    let mut ok = vec![false; n];
    let mut why: BTreeMap<usize, Refusal> = BTreeMap::new();
    for f in 0..n {
        if !reaches[f] {
            continue;
        }
        let function = &module.functions[f];
        let body = function.body.as_ref().expect("reaching bodies are defined");
        match refusal(module, function, body) {
            Some(r) => {
                why.insert(f, r);
            }
            None => ok[f] = true,
        }
    }
    // Shapes, callees first; a refusal changes its callers' sites, so start
    // over until none is refused. `transfers` names the transfer sites of
    // each function, by instruction.
    let compute = |ok: &mut Vec<bool>,
                   why: &mut BTreeMap<usize, Refusal>,
                   transfers: &BTreeMap<usize, BTreeSet<usize>>|
     -> BTreeMap<usize, Shape> {
        let none = BTreeSet::new();
        let mut shapes: BTreeMap<usize, Shape> = BTreeMap::new();
        'outer: loop {
            shapes.clear();
            loop {
                let mut progress = false;
                for f in 0..n {
                    if !ok[f] || shapes.contains_key(&f) {
                        continue;
                    }
                    let body = forms[f].as_ref().unwrap();
                    let calling = Calling {
                        ok,
                        owned: &owns,
                        transfers: transfers.get(&f).unwrap_or(&none),
                    };
                    if sites_of(body, calling, true).values().any(|s| {
                        matches!(*s, Site::Callee(g) | Site::Transfer(g) if !shapes.contains_key(&g.index()))
                    }) {
                        continue;
                    }
                    let sig = &module.signatures[module.functions[f].signature.index()];
                    match shaped(module, &recipes, body, sig, calling, &shapes) {
                        Ok(s) => {
                            shapes.insert(f, s);
                            progress = true;
                        }
                        Err(r) => {
                            ok[f] = false;
                            why.insert(f, r);
                            continue 'outer;
                        }
                    }
                }
                if !progress {
                    break;
                }
            }
            // What remains waits on itself through a cycle.
            let cyclic: Vec<usize> = (0..n)
                .filter(|&f| ok[f] && !shapes.contains_key(&f))
                .collect();
            if cyclic.is_empty() {
                break;
            }
            for f in cyclic {
                ok[f] = false;
                why.insert(f, Refusal::Recursive);
            }
        }
        shapes
    };
    // Roots. An entry whose symbol selects its body by the step window
    // (MEM-30) gets a root of each body, and the checked root's symbol selects
    // the same way. Represented frames open no step bound, so a resume selects
    // the root the task first entered.
    let free_of = |g: FuncId| module.step_free.get(&g).map_or(g, |s| s.body);
    let make_roots = |ok: &[bool], shapes: &BTreeMap<usize, Shape>| {
        let mut roots: Vec<(Spawn, Form, Option<Form>)> = vec![];
        let mut stackful = vec![];
        for spawn in spawns(module) {
            let selects = module.step_free.get(&spawn.entry).filter(|s| s.dispatch);
            let form = |entry: FuncId, callee: FuncId| -> Result<Form, Stackful> {
                // A task whose callee reaches only receives keeps its stack.
                if !ok[callee.index()] || !owns[callee.index()] {
                    return Err(Stackful::Callee);
                }
                let function = &module.functions[entry.index()];
                let old = function.body.as_ref().unwrap();
                if let Some(r) = refusal(module, function, old) {
                    return Err(Stackful::Entry(r));
                }
                let indirect = if entry == spawn.entry {
                    spawn.indirect
                } else {
                    let calls: Vec<CallId> = old
                        .insts
                        .iter()
                        .filter_map(|i| match *i {
                            Inst::Call { call }
                                if matches!(
                                    old.calls[call.index()].callee,
                                    Callee::Indirect(_)
                                ) =>
                            {
                                Some(call)
                            }
                            _ => None,
                        })
                        .collect();
                    let [call] = calls[..] else {
                        return Err(Stackful::StepFree);
                    };
                    call
                };
                let mut body = forwarded(old);
                body.calls[indirect.index()].callee = Callee::Direct(callee);
                body.calls[indirect.index()].signature = module.functions[callee.index()].signature;
                let sig = &module.signatures[function.signature.index()];
                let calling = Calling {
                    ok,
                    owned: &owns,
                    transfers: &BTreeSet::new(),
                };
                let s = shaped(module, &recipes, &body, sig, calling, shapes)
                    .map_err(Stackful::Entry)?;
                if !s.required.is_empty() {
                    return Err(Stackful::Entry(Refusal::LiveAddress));
                }
                Ok(Form {
                    entry,
                    callee,
                    body,
                    shape: s,
                })
            };
            let checked = form(spawn.entry, spawn.callee);
            let free = match selects {
                Some(free) => form(free.body, free_of(spawn.callee)).map(Some),
                None => Ok(None),
            };
            match (checked, free) {
                (Ok(checked), Ok(free)) => roots.push((spawn, checked, free)),
                (Err(why), _) | (_, Err(why)) => {
                    if owns[spawn.callee.index()] {
                        stackful.push((spawn.entry, spawn.callee, why));
                    }
                }
            }
        }
        (roots, stackful)
    };
    // The functions a root reaches as variants, and the transfer targets
    // whose own roots it reaches.
    let reached = |roots: &[(Spawn, Form, Option<Form>)], shapes: &BTreeMap<usize, Shape>| {
        let mut needed = vec![false; n];
        let mut targets = BTreeSet::new();
        let mut work: Vec<(usize, bool)> = roots
            .iter()
            .flat_map(|(_, checked, free)| [Some(checked), free.as_ref()])
            .flatten()
            .map(|form| (form.callee.index(), false))
            .collect();
        while let Some((f, target)) = work.pop() {
            let fresh = if target {
                targets.insert(f)
            } else {
                !std::mem::replace(&mut needed[f], true)
            };
            if !fresh {
                continue;
            }
            for site in shapes[&f].sites.values() {
                match *site {
                    Site::Callee(g) => work.push((g.index(), false)),
                    Site::Transfer(g) => work.push((g.index(), true)),
                    Site::Leaf(_) => {}
                }
            }
        }
        (needed, targets)
    };
    let mut shapes = compute(&mut ok, &mut why, &BTreeMap::new());
    let (mut roots, mut stackful) = make_roots(&ok, &shapes);
    // Transfer sites: a tail call of `g` whose callers are all tail calls up
    // to the root, so no frame above it holds anything live across it, made
    // only where the job is smaller than the record it gives back, and only
    // at the deepest such call on each path.
    let (needed, _) = reached(&roots, &shapes);
    let mut callers: BTreeMap<usize, Vec<(Option<usize>, bool)>> = BTreeMap::new();
    for f in (0..n).filter(|&f| needed[f]) {
        for (&k, site) in &shapes[&f].sites {
            if let Site::Callee(g) = *site {
                let tail = tail_like(module, &module.functions[f], forms[f].as_ref().unwrap(), k);
                callers.entry(g.index()).or_default().push((Some(f), tail));
            }
        }
    }
    for (_, checked, free) in &roots {
        for form in [Some(checked), free.as_ref()].into_iter().flatten() {
            let entry = &module.functions[form.entry.index()];
            for (&k, site) in &form.shape.sites {
                if let Site::Callee(g) = *site {
                    let tail = tail_like(module, entry, &form.body, k);
                    callers.entry(g.index()).or_default().push((None, tail));
                }
            }
        }
    }
    // `tails[f]`: every represented call of `f` is a tail call from a root or
    // from a function with the same property (callers come first: the calls
    // form no cycle).
    let mut tails = vec![false; n];
    loop {
        let mut changed = false;
        for f in 0..n {
            if !needed[f] || tails[f] {
                continue;
            }
            let all = callers.get(&f).is_some_and(|cs| {
                cs.iter()
                    .all(|&(c, tail)| tail && c.is_none_or(|c| tails[c]))
            });
            if all {
                tails[f] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut candidates: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for f in (0..n).filter(|&f| tails[f]) {
        let body = forms[f].as_ref().unwrap();
        for (&k, site) in &shapes[&f].sites {
            let Site::Callee(g) = *site else { continue };
            let Some((_, job)) = transfer_job(module, &recipes, g) else {
                continue;
            };
            if shapes[&g.index()].required.is_empty()
                && tail_like(module, &module.functions[f], body, k)
                && job < shapes[&f].area.saturating_sub(shapes[&g.index()].area)
            {
                candidates.entry(f).or_default().insert(k);
            }
        }
    }
    // `deeper[g]`: `g` or a function it calls makes a candidate transfer.
    let mut deeper = vec![false; n];
    loop {
        let mut changed = false;
        for (&f, s) in &shapes {
            if deeper[f] {
                continue;
            }
            if candidates.contains_key(&f)
                || s.sites
                    .values()
                    .any(|site| matches!(*site, Site::Callee(g) if deeper[g.index()]))
            {
                deeper[f] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut transfers = candidates;
    for (&f, ks) in transfers.iter_mut() {
        ks.retain(|k| !matches!(shapes[&f].sites[k], Site::Callee(g) if deeper[g.index()]));
    }
    transfers.retain(|_, ks| !ks.is_empty());
    if !transfers.is_empty() {
        shapes = compute(&mut ok, &mut why, &transfers);
        (roots, stackful) = make_roots(&ok, &shapes);
    }
    let (needed, targets) = reached(&roots, &shapes);
    applied.stackful_roots += stackful.len();
    applied.stackful.extend(stackful);
    for (&f, r) in &why {
        applied.refused.push((FuncId(f as u32), *r));
    }
    if roots.is_empty() {
        return applied;
    }
    let u64_place_ptr =
        Ty::Ptr(module.intern_pointee(Pointee::Place(PlaceTy::Value(Ty::Scalar(Scalar::U64)))));
    // In a fixed order, so the signature table is a function of the module.
    let leaves: Vec<(RtOp, SigId)> = shapes
        .iter()
        .filter(|(f, _)| needed[**f] || targets.contains(*f))
        .map(|(&f, s)| (forms[f].as_ref().expect("represented body"), s))
        .chain(
            roots
                .iter()
                .flat_map(|(_, checked, free)| [Some(checked), free.as_ref()])
                .flatten()
                .map(|form| (&form.body, &form.shape)),
        )
        .flat_map(|(body, s)| {
            s.sites.iter().filter_map(move |(&k, site)| match *site {
                Site::Leaf(op) => {
                    let Inst::Call { call } = body.insts[k] else {
                        unreachable!("the leaf site table contains only calls to runtime leaves")
                    };
                    Some((op, body.calls[call.index()].signature))
                }
                Site::Callee(_) | Site::Transfer(_) => None,
            })
        })
        .collect();
    let mut returnable: HashMap<(RtOp, SigId), SigId> = HashMap::new();
    for (op, old_sig) in leaves {
        if !returnable.contains_key(&(op, old_sig)) {
            let mut sig = module.signatures[old_sig.index()].clone();
            sig.params.insert(0, mut_borrow(u64_place_ptr));
            let sig = sig_id(module, sig);
            returnable.insert((op, old_sig), sig);
        }
    }
    // Each represented function's frame row, callees' first: a caller keeps
    // its callees' records in its own.
    let mut rows: BTreeMap<usize, Row> = BTreeMap::new();
    let mut stack: Vec<(usize, bool)> = (0..n)
        .filter(|&f| needed[f] || targets.contains(&f))
        .rev()
        .map(|f| (f, false))
        .collect();
    while let Some((f, callees_done)) = stack.pop() {
        if rows.contains_key(&f) {
            continue;
        }
        if !callees_done {
            stack.push((f, true));
            for site in shapes[&f].sites.values() {
                if let Site::Callee(g) = *site {
                    stack.push((g.index(), false));
                }
            }
            continue;
        }
        let callee = |g: FuncId| (rows[&g.index()].ty, shapes[&g.index()].area);
        let old = forms[f].as_ref().expect("represented body");
        let row = row::declare(
            module,
            &recipes,
            old,
            &shapes[&f],
            &callee,
            format!("$hirsel.returnable.frame.f{f}"),
        );
        rows.insert(f, row);
    }
    let mut variant: BTreeMap<usize, (FuncId, SigId)> = BTreeMap::new();
    for f in (0..n).filter(|&f| needed[f]) {
        let canonical = &module.functions[f];
        let mut sig = module.signatures[canonical.signature.index()].clone();
        sig.params.push(mut_borrow(rows[&f].ptr));
        let instance = canonical.instance;
        let versioned = canonical.versioned;
        let cold = canonical.cold;
        let identity = module.code_identity(FuncId(f as u32));
        let sig = sig_id(module, sig);
        let id = FuncId(module.functions.len() as u32);
        module.functions.push(Function {
            instance,
            signature: sig,
            body: None,
            versioned,
            cold,
            pack_export: false,
        });
        module.code_variants.insert(
            id,
            ContentHash::of_parts("hirsel.returnable.v1", [identity.0.as_slice()]),
        );
        variant.insert(f, (id, sig));
        applied.represented.push(FuncId(f as u32));
        applied.sizes.push((FuncId(f as u32), shapes[&f].sizes));
    }
    // A transfer target's root: `g`'s body as a root, with `g`'s signature,
    // entered through the transfer's glue with no step window of its own.
    let mut transfer_root: BTreeMap<usize, (FuncId, RtOp, SigId, Ty, bool)> = BTreeMap::new();
    for &g in &targets {
        let canonical = &module.functions[g];
        let sig = &module.signatures[canonical.signature.index()];
        let Param::Address {
            place: PlaceTy::Declared(x),
            ..
        } = sig.params[0]
        else {
            unreachable!("a transfer target takes one job")
        };
        let op = RtOp::Transfer {
            x,
            r: sig
                .dest
                .expect("a transfer target returns through its place"),
        };
        let (instance, signature, versioned, cold) = (
            canonical.instance,
            canonical.signature,
            canonical.versioned,
            canonical.cold,
        );
        let identity = module.code_identity(FuncId(g as u32));
        let id = FuncId(module.functions.len() as u32);
        module.functions.push(Function {
            instance,
            signature,
            body: None,
            versioned,
            cold,
            pack_export: false,
        });
        module.code_variants.insert(
            id,
            ContentHash::of_parts("hirsel.returnable.transfer.v1", [identity.0.as_slice()]),
        );
        let fn_pt = module.intern_pointee(Pointee::Function(signature));
        let fn_ty = Ty::Ptr(fn_pt);
        let transfer_sig = sig_id(
            module,
            Signature::new(
                vec![
                    Param::Address {
                        place: PlaceTy::Declared(x),
                        loan: Loan::Take,
                    },
                    Param::Borrow {
                        pt: fn_pt,
                        loan: Loan::View,
                    },
                    Param::Value(Ty::Scalar(Scalar::U8)),
                ],
                vec![Result_::Value(Ty::Scalar(Scalar::Bool))],
                None,
            ),
        );
        transfer_root.insert(g, (id, op, transfer_sig, fn_ty, shapes[&g].sizes.job_dead));
        applied.transfers.push((FuncId(g as u32), shapes[&g].sizes));
    }
    let lookup = |g: FuncId| variant[&g.index()];
    let ret = |op: RtOp, old_sig: SigId| returnable[&(op, old_sig)];
    let target = |g: FuncId| transfer_root[&g.index()];
    let calls = Calls {
        variant: &lookup,
        returnable: &ret,
        transfer: &target,
    };
    // Each rebuilt body's source block ends, for coverage (`coverage::Moved`).
    let mut moved = crate::coverage::Moved::new();
    let built = |moved: &mut crate::coverage::Moved, id: FuncId, (body, ends)| {
        moved.insert(id, ends);
        body
    };
    let mut bodies = vec![];
    for (&f, &(id, _)) in &variant {
        let old = forms[f].as_ref().unwrap();
        let results = module.signatures[module.functions[f].signature.index()]
            .results
            .iter()
            .map(|r| r.ty())
            .collect::<Vec<_>>();
        let body = built(
            &mut moved,
            id,
            build(
                &mut module.pointees,
                old,
                &shapes[&f],
                &rows[&f],
                false,
                &results,
                &calls,
            ),
        );
        bodies.push((id, body));
    }
    for (&g, &(id, ..)) in &transfer_root {
        let old = forms[g].as_ref().unwrap();
        let results = module.signatures[module.functions[g].signature.index()]
            .results
            .iter()
            .map(|r| r.ty())
            .collect::<Vec<_>>();
        let body = built(
            &mut moved,
            id,
            build(
                &mut module.pointees,
                old,
                &shapes[&g],
                &rows[&g],
                true,
                &results,
                &calls,
            ),
        );
        bodies.push((id, body));
    }
    let mut entries: BTreeMap<(FuncId, FuncId), FuncId> = BTreeMap::new();
    let mut root_bodies = vec![];
    let mut selecting = vec![];
    let mut rewrites = vec![];
    for (spawn, checked, free) in &roots {
        applied.sizes.push((spawn.entry, checked.shape.sizes));
        let key = (spawn.entry, spawn.callee);
        let id = match entries.get(&key) {
            Some(&id) => id,
            None => {
                let mut ids = vec![];
                for form in [Some(checked), free.as_ref()].into_iter().flatten() {
                    let canonical = &module.functions[form.entry.index()];
                    let (instance, signature, versioned, cold, pack_export) = (
                        canonical.instance,
                        canonical.signature,
                        canonical.versioned,
                        canonical.cold,
                        canonical.pack_export,
                    );
                    let id = FuncId((module.functions.len() + root_bodies.len()) as u32);
                    let identity = module.code_identity(form.entry);
                    let callee = module.code_identity(form.callee);
                    let results: Vec<Ty> = module.signatures[signature.index()]
                        .results
                        .iter()
                        .map(|r| r.ty())
                        .collect();
                    let child = |g: FuncId| (rows[&g.index()].ty, shapes[&g.index()].area);
                    let row = row::declare(
                        module,
                        &recipes,
                        &form.body,
                        &form.shape,
                        &child,
                        format!("$hirsel.returnable.frame.f{}", id.0),
                    );
                    root_bodies.push((
                        Function {
                            instance,
                            signature,
                            body: Some(built(
                                &mut moved,
                                id,
                                build(
                                    &mut module.pointees,
                                    &form.body,
                                    &form.shape,
                                    &row,
                                    true,
                                    &results,
                                    &calls,
                                ),
                            )),
                            versioned,
                            cold,
                            pack_export,
                        },
                        ContentHash::of_parts(
                            "hirsel.returnable.root.v1",
                            [identity.0.as_slice(), callee.0.as_slice()],
                        ),
                    ));
                    ids.push(id);
                }
                if let [checked, free] = ids[..] {
                    selecting.push((checked, free));
                }
                entries.insert(key, ids[0]);
                ids[0]
            }
        };
        rewrites.push((spawn.function, spawn.reference, id));
    }
    for (id, body) in bodies {
        module.functions[id.index()].body = Some(body);
    }
    if module.coverage.is_some() {
        module.coverage_moved.extend(moved);
    }
    for (function, hash) in root_bodies {
        let id = FuncId(module.functions.len() as u32);
        module.functions.push(function);
        module.code_variants.insert(id, hash);
    }
    for (checked, free) in selecting {
        module.step_free.insert(
            checked,
            crate::StepFree {
                body: free,
                dispatch: true,
            },
        );
    }
    // A spawning function that is itself represented runs as its variant, or
    // as its transfer root, so their references to the entry are rewritten
    // too. Both keep the original's value numbers.
    for (f, k, id) in rewrites {
        let body = module.functions[f].body.as_mut().unwrap();
        let Inst::FunctionRef { result, function } = &mut body.insts[k] else {
            unreachable!("the rewrite list retains indices of function-reference instructions")
        };
        *function = id;
        let result = *result;
        let copies = variant.get(&f).map(|&(v, _)| v);
        let moved = transfer_root.get(&f).map(|&(t, ..)| t);
        for v in copies.into_iter().chain(moved) {
            let body = module.functions[v.index()].body.as_mut().unwrap();
            for inst in &mut body.insts {
                if let Inst::FunctionRef {
                    result: r,
                    function,
                } = inst
                    && *r == result
                {
                    *function = id;
                }
            }
        }
        applied.roots += 1;
    }
    applied
}

/// A pointer parameter borrowed mutably for the call.
fn mut_borrow(t: Ty) -> Param {
    let Ty::Ptr(pt) = t else {
        unreachable!("a borrowed parameter is a pointer")
    };
    Param::Borrow {
        pt,
        loan: Loan::Mut,
    }
}
