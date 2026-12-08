//! Path construction, slot privacy, and type/layout helpers for `wf::facts`.

use super::*;

#[derive(Clone, Copy)]
pub(super) enum WriteKind {
    General,
    SeqWord(SeqWord),
}

pub(super) fn negate_cmp(op: CompareOp) -> CompareOp {
    match op {
        CompareOp::Eq => CompareOp::Ne,
        CompareOp::Ne => CompareOp::Eq,
        CompareOp::Lt => CompareOp::Ge,
        CompareOp::Le => CompareOp::Gt,
        CompareOp::Gt => CompareOp::Le,
        CompareOp::Ge => CompareOp::Lt,
    }
}

pub(super) fn build_pl(b: &Body, ats: &[Walked], roots: &Roots, a: AddressId) -> Pl {
    let Some((base, steps)) = roots.resolve(b, a) else {
        return Pl {
            root: usize::MAX,
            steps: Vec::new(),
            cut: true,
        };
    };
    let root = match base {
        AddressBase::Slot(s) => s.index(),
        AddressBase::Value(v) => b.slots.len() + v.index(),
        AddressBase::Address(x) => b.slots.len() + b.values.len() + x.index(),
    };
    let mut pl = Pl {
        root,
        steps: Vec::new(),
        cut: false,
    };
    let mut derefs = ats[a.index()].counted.iter().copied();
    for s in &steps {
        if *s == Step::Deref {
            let node = derefs.next().flatten().map_or(0, |t| t.0 + 1);
            enter(&mut pl, node);
        } else {
            step(&mut pl, s);
        }
    }
    pl
}

pub(super) fn base_value_pl(b: &Body, ats: &[Walked], v: ValueId, addr_pl: &[Pl]) -> Pl {
    for inst in &b.insts {
        match *inst {
            Inst::Pointer { result, address } if result == v => {
                return addr_pl[address.index()].clone();
            }
            Inst::Read {
                result,
                address,
                mode: ReadMode::Bits | ReadMode::Take,
            } if result == v => {
                let node = match &ats[address.index()].at {
                    At::Pointer(_) => Some(0u32),
                    At::Counted(FieldTy::Rc(t) | FieldTy::Arc(t) | FieldTy::Shared(t)) => {
                        Some(t.0 + 1)
                    }
                    _ => None,
                };
                if let Some(node) = node {
                    let mut p = addr_pl[address.index()].clone();
                    enter(&mut p, node);
                    return p;
                }
            }
            _ => {}
        }
    }
    Pl {
        root: b.slots.len() + v.index(),
        steps: Vec::new(),
        cut: false,
    }
}

pub(super) fn carrier_prefix(pl: &Pl) -> Pl {
    let mut c = pl.clone();
    if let Some(&(2, ..)) = c.steps.last() {
        c.steps.pop();
    }
    c
}

pub(super) fn is_strictly_below_variant(writer: &Pl, variant: &Pl) -> bool {
    !variant.cut
        && writer.steps.len() > variant.steps.len()
        && writer.steps.starts_with(&variant.steps)
        && writer.steps[variant.steps.len()].0 == 1
}

pub(super) fn is_strictly_below_carrier(writer: &Pl, carrier: &Pl, word: CarrierWord) -> bool {
    if carrier.cut
        || writer.steps.len() <= carrier.steps.len()
        || !writer.steps.starts_with(&carrier.steps)
    {
        return false;
    }
    let next = writer.steps[carrier.steps.len()];
    match next.0 {
        // Behind a deref (storage element) does not modify the carrier's len/cap word.
        6 | 7 => true,
        // Writing another SeqWord of the same carrier does not modify `word`.
        2 => {
            let want = match word {
                CarrierWord::Len => SeqWord::Len as u32,
                CarrierWord::Cap => SeqWord::Cap as u32,
            };
            next.1 != want
        }
        _ => false,
    }
}

pub(super) fn type_may_contain_row(m: &Module, outer: PlaceTy, target: TypeId) -> bool {
    let PlaceTy::Declared(root) = outer else {
        return false;
    };
    if root == target {
        return true;
    }
    let mut seen = vec![false; m.types.len()];
    let mut stack = vec![root];
    while let Some(t) = stack.pop() {
        if t == target {
            return true;
        }
        if t.index() >= m.types.len() || std::mem::replace(&mut seen[t.index()], true) {
            continue;
        }
        let shape = &m.types[t.index()];
        let push_field = |ft: &FieldTy, stack: &mut Vec<TypeId>| {
            fn walk(ft: &FieldTy, stack: &mut Vec<TypeId>) {
                match ft {
                    FieldTy::Inline(x) => stack.push(TypeId(x.0)),
                    FieldTy::Array(e, _) | FieldTy::View(e) => walk(e, stack),
                    _ => {}
                }
            }
            walk(ft, stack);
        };
        match &shape.body {
            RowBody::Record(fs) => {
                for f in fs {
                    push_field(&f.ty, &mut stack);
                }
            }
            RowBody::Variant(cs) => {
                for c in cs {
                    for f in &c.fields {
                        push_field(&f.ty, &mut stack);
                    }
                }
            }
        }
    }
    false
}

pub(super) fn type_may_contain_carrier(m: &Module, outer: PlaceTy) -> bool {
    let PlaceTy::Declared(root) = outer else {
        return false;
    };
    let mut seen = vec![false; m.types.len()];
    let mut stack = vec![root];
    while let Some(t) = stack.pop() {
        if t.index() >= m.types.len() || std::mem::replace(&mut seen[t.index()], true) {
            continue;
        }
        let shape = &m.types[t.index()];
        let check_field = |ft: &FieldTy, stack: &mut Vec<TypeId>| -> bool {
            fn walk(ft: &FieldTy, stack: &mut Vec<TypeId>) -> bool {
                match ft {
                    FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..) => true,
                    FieldTy::Inline(x) => {
                        stack.push(TypeId(x.0));
                        false
                    }
                    FieldTy::Array(e, _) | FieldTy::View(e) => walk(e, stack),
                    _ => false,
                }
            }
            walk(ft, stack)
        };
        match &shape.body {
            RowBody::Record(fs) => {
                for f in fs {
                    if check_field(&f.ty, &mut stack) {
                        return true;
                    }
                }
            }
            RowBody::Variant(cs) => {
                for c in cs {
                    for f in &c.fields {
                        if check_field(&f.ty, &mut stack) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

pub(super) fn compute_private_slots(
    m: &Module,
    b: &Body,
    addr_pl: &[Pl],
    scratch: &Debit<'_>,
) -> Result<Vec<bool>, Error> {
    let mut private = Vec::new();
    scratch.reserve(&mut private, b.slots.len())?;
    private.resize(b.slots.len(), true);

    // Track which pointer values come from each slot (through Pointer + block params).
    let mut val_slots: Vec<BTreeSet<usize>> = Vec::new();
    scratch.reserve(&mut val_slots, b.values.len())?;
    val_slots.resize_with(b.values.len(), BTreeSet::new);

    let mut changed = true;
    while changed {
        scratch.check()?;
        changed = false;
        for inst in &b.insts {
            if let Inst::Pointer { result, address } = *inst {
                let r = addr_pl[address.index()].root;
                if r < b.slots.len() && val_slots[result.index()].insert(r) {
                    changed = true;
                }
                if let AddressBase::Value(base_v) = b.addresses[address.index()].base {
                    let from: Vec<usize> = val_slots[base_v.index()].iter().copied().collect();
                    for s in from {
                        if val_slots[result.index()].insert(s) {
                            changed = true;
                        }
                    }
                }
            }
        }
        for e in &b.edges {
            let params = b.blocks[e.target.index()]
                .params
                .get(&b.pools.values)
                .unwrap_or_default();
            let args = e.args.get(&b.pools.values).unwrap_or_default();
            for (&a, &p) in args.iter().zip(params) {
                if !val_slots[a.index()].is_empty() {
                    let from: Vec<usize> = val_slots[a.index()].iter().copied().collect();
                    for s in from {
                        if val_slots[p.index()].insert(s) {
                            changed = true;
                        }
                    }
                }
            }
        }
    }

    let mark_val_escaped = |v: ValueId, private: &mut [bool]| {
        for &s in &val_slots[v.index()] {
            private[s] = false;
        }
    };

    for inst in &b.insts {
        scratch.check()?;
        match *inst {
            Inst::Store { value, .. } => mark_val_escaped(value, &mut private),
            Inst::Closure { env, .. } => mark_val_escaped(env, &mut private),
            Inst::Carrier { kind, .. } => match kind {
                CarrierKind::Block { block, .. } => mark_val_escaped(block, &mut private),
                CarrierKind::Frame { storage, .. } => {
                    let r = addr_pl[storage.index()].root;
                    if r < b.slots.len() {
                        private[r] = false;
                    }
                }
                _ => {}
            },
            Inst::Alloc {
                place: AllocPlace::LentFrame(storage),
                ..
            } => {
                let r = addr_pl[storage.index()].root;
                if r < b.slots.len() {
                    private[r] = false;
                }
            }
            Inst::Call { call } => {
                let site = &b.calls[call.index()];
                let sig = &m.signatures[site.signature.index()];
                let args = site.args.get(&b.pools.args).unwrap_or_default();
                let skip = usize::from(matches!(site.callee, Callee::Closure(_)));
                let params = sig
                    .dest
                    .map(|ty| Param::Address {
                        place: PlaceTy::Declared(ty),
                        loan: Loan::Mut,
                    })
                    .into_iter()
                    .chain(sig.params.iter().skip(skip).copied());
                for (a, p) in args.iter().zip(params) {
                    match (*a, p) {
                        (Arg::Value(v), _) => mark_val_escaped(v, &mut private),
                        (
                            Arg::Address(addr),
                            Param::Address {
                                loan: Loan::Mut | Loan::Take,
                                ..
                            },
                        ) => {
                            let r = addr_pl[addr.index()].root;
                            if r < b.slots.len() {
                                private[r] = false;
                            }
                            if let AddressBase::Value(v) = b.addresses[addr.index()].base {
                                mark_val_escaped(v, &mut private);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    for term in &b.terminators {
        if let Terminator::Return(vals) = term {
            for &v in vals.get(&b.pools.values).unwrap_or_default() {
                mark_val_escaped(v, &mut private);
            }
        }
    }
    Ok(private)
}

pub(super) fn pointee_at(m: &Module, pt: PtId) -> At {
    match &m.pointees[pt.index()] {
        Pointee::Place(p) => places::stated(m, *p),
        Pointee::Node(FieldTy::Inline(t)) => At::Declared(TypeId(t.0)),
        Pointee::Node(FieldTy::Box(t)) => places::stated(m, PlaceTy::Declared(TypeId(t.0))),
        Pointee::Node(f @ (FieldTy::Rc(_) | FieldTy::Arc(_) | FieldTy::Shared(_))) => {
            At::Node(f.clone())
        }
        Pointee::Env(t) => At::Env(*t),
        Pointee::Static(d) => match m.statics.get(d.index()) {
            Some(Static::Aggregate { ty, .. }) => places::stated(m, PlaceTy::Declared(*ty)),
            Some(Static::Computed {
                ty: FieldTy::Inline(t),
                ..
            }) => places::stated(m, PlaceTy::Declared(TypeId(t.0))),
            _ => At::Static(*d),
        },
        Pointee::Descriptor(g) => At::Descriptor(*g),
        Pointee::Pack(g) => At::Pack(*g),
        _ => At::Untyped,
    }
}

pub(super) fn deref_at(m: &Module, at: At) -> At {
    match at {
        At::Pointer(FieldTy::Inline(t)) => At::Declared(TypeId(t.0)),
        At::Pointer(FieldTy::Box(t))
        | At::Counted(FieldTy::Rc(t) | FieldTy::Arc(t) | FieldTy::Shared(t)) => {
            places::stated(m, PlaceTy::Declared(TypeId(t.0)))
        }
        At::Value(Ty::Ptr(pt)) => pointee_at(m, pt),
        _ => At::Untyped,
    }
}

pub(super) fn field_step_at(m: &Module, at: At, f: u32) -> At {
    match at {
        At::Declared(t) => {
            let field = &m.types[t.index()].fields(None).unwrap()[f as usize];
            places::field_at(m, &field.ty)
        }
        At::Node(FieldTy::Rc(t) | FieldTy::Arc(t) | FieldTy::Shared(t)) => match f {
            0 => At::Value(Ty::Scalar(Scalar::U64)),
            _ => places::stated(m, PlaceTy::Declared(TypeId(t.0))),
        },
        At::Env(t) => At::Declared(t),
        At::Field(
            FieldTy::Locator(_)
            | FieldTy::Text
            | FieldTy::FixedSpan(_)
            | FieldTy::SeqSpan(_)
            | FieldTy::IndexedSpan(_)
            | FieldTy::FrozenBytes,
        ) => match f {
            0 => places::byte_storage_pt(m).map_or(At::Untyped, |pt| At::Value(Ty::Ptr(pt))),
            _ => At::Value(Ty::Scalar(Scalar::U64)),
        },
        _ => At::Untyped,
    }
}

pub(super) fn place_fixed_size(m: &Module, recipes: &[RecipeRow], p: PlaceTy) -> Option<u64> {
    match p {
        PlaceTy::Value(Ty::Scalar(s)) => Some(s.size()),
        PlaceTy::Value(Ty::Ptr(_)) => Some(8),
        PlaceTy::Value(Ty::Vector(v)) => Some(v.size()),
        PlaceTy::Declared(t) => {
            if matches!(
                m.types.get(t.index()).map(|r| &r.repr),
                Some(Repr::Resource | Repr::Region)
            ) {
                Some(8)
            } else {
                match &recipes.get(t.index())?.layout {
                    Layout::Fixed(f) => Some(f.size),
                    Layout::Compact(_) => None,
                }
            }
        }
    }
}

pub(super) fn at_fixed_size(m: &Module, recipes: &[RecipeRow], at: &At) -> Option<u64> {
    match at {
        At::Value(v) => place_fixed_size(m, recipes, PlaceTy::Value(*v)),
        At::Declared(t) => place_fixed_size(m, recipes, PlaceTy::Declared(*t)),
        At::Array(e, n) => {
            let stride = hirsel_core_layout::field_size(&m.types, recipes, e).0;
            n.checked_mul(stride)
        }
        _ => None,
    }
}

/// Whether `[start, end)` inside fixed-size place `at` lies in bounds and covers
/// strictly plain bytes (no pointer, holder, carrier, handle, callable, or variant tag).
pub(super) fn plain_bytes_only(
    m: &Module,
    recipes: &[RecipeRow],
    at: &At,
    start: u64,
    end: u64,
) -> bool {
    if start > end {
        return false;
    }
    match at {
        At::Value(Ty::Scalar(s)) => end <= s.size(),
        At::Value(Ty::Vector(v)) => end <= v.size(),
        At::Value(Ty::Ptr(_))
        | At::Pointer(_)
        | At::Counted(_)
        | At::Node(_)
        | At::Env(_)
        | At::Field(_)
        | At::Static(_)
        | At::Descriptor(_)
        | At::Pack(_)
        | At::Untyped => false,
        At::Array(e, n) => {
            let stride = hirsel_core_layout::field_size(&m.types, recipes, e).0;
            let Some(total) = n.checked_mul(stride) else {
                return false;
            };
            if end > total {
                return false;
            }
            if start == end || stride == 0 {
                return true;
            }
            let elem_at = places::field_at(m, e);
            if plain_whole_no_tags(m, recipes, &elem_at) {
                return true;
            }
            let first = start / stride;
            let last = (end - 1) / stride;
            for idx in first..=last {
                let elem_start = idx * stride;
                let sub_s = start.saturating_sub(elem_start);
                let sub_e = (end - elem_start).min(stride);
                if !plain_bytes_only(m, recipes, &elem_at, sub_s, sub_e) {
                    return false;
                }
            }
            true
        }
        At::Declared(t) => {
            let Some(shape) = m.types.get(t.index()) else {
                return false;
            };
            if matches!(shape.repr, Repr::Resource | Repr::Region) {
                return false;
            }
            let Some(recipe) = recipes.get(t.index()) else {
                return false;
            };
            let Layout::Fixed(fixed) = &recipe.layout else {
                return false;
            };
            if end > fixed.size {
                return false;
            }
            if fixed.tag.is_some() {
                return false;
            }
            let RowBody::Record(fields) = &shape.body else {
                return false;
            };
            if recipe.plain && plain_whole_no_tags(m, recipes, at) {
                return true;
            }
            for (fi, f) in fields.iter().enumerate() {
                let f_off = fixed.offsets[0][fi];
                let f_size = hirsel_core_layout::field_size(&m.types, recipes, &f.ty).0;
                let f_end = f_off.saturating_add(f_size);
                if start < f_end && end > f_off {
                    let sub_s = start.saturating_sub(f_off);
                    let sub_e = (end - f_off).min(f_size);
                    let fat = places::field_at(m, &f.ty);
                    if !plain_bytes_only(m, recipes, &fat, sub_s, sub_e) {
                        return false;
                    }
                }
            }
            true
        }
    }
}

pub(super) fn plain_whole_no_tags(m: &Module, recipes: &[RecipeRow], at: &At) -> bool {
    match at {
        At::Value(Ty::Scalar(_) | Ty::Vector(_)) => true,
        At::Array(e, _) => plain_whole_no_tags(m, recipes, &places::field_at(m, e)),
        At::Declared(t) => {
            let Some(shape) = m.types.get(t.index()) else {
                return false;
            };
            if matches!(shape.repr, Repr::Resource | Repr::Region) {
                return false;
            }
            let Some(recipe) = recipes.get(t.index()) else {
                return false;
            };
            if !recipe.plain {
                return false;
            }
            let Layout::Fixed(fixed) = &recipe.layout else {
                return false;
            };
            if fixed.tag.is_some() {
                return false;
            }
            let RowBody::Record(fields) = &shape.body else {
                return false;
            };
            fields
                .iter()
                .all(|f| plain_whole_no_tags(m, recipes, &places::field_at(m, &f.ty)))
        }
        _ => false,
    }
}
