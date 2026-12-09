//! Path construction, slot privacy, and type/layout helpers for `wf::facts`.

use super::*;

#[derive(Clone, Copy)]
pub(super) enum WriteKind {
    General,
    SeqWord(SeqWord),
}

#[derive(Clone, Debug)]
pub(super) enum StorageAccess {
    /// `Step::Index(idx)` on `Seq`, `Columns`, or `Map` region 0 (bound: `carrier.len` or
    /// `carrier.cap`). An `owning` carrier's elements (§2.7) are live only below its
    /// length (§3.5), so its bound is `carrier.len` alone.
    Index {
        carrier: Pl,
        idx: ValueId,
        owning: bool,
    },
    /// `Step::Index(idx)` on `Map` region 1 (4 `u64` words; requires `idx < 4` and `cap > 0`).
    MapHeader { carrier: Pl, idx: ValueId },
    /// `Step::Byte(off)` on `u8` storage of `Seq(u8)` (bound: `carrier.len` or
    /// `carrier.cap`). `width` is the owning address's fixed size: a derived
    /// address still accesses that many bytes from `off`.
    Byte {
        carrier: Pl,
        off: ValueId,
        width: Option<u64>,
    },
    /// Direct `Map` region 2 access (must use `CarrierKind::MapGroups` instead).
    DirectMapGroups,
}

#[derive(Clone, Debug, Default)]
pub(super) struct AddrStorage {
    pub(super) prefix: Vec<StorageAccess>,
    pub(super) trailing: Option<StorageAccess>,
    pub(super) last_carrier: Option<Pl>,
    /// The address is a `seq` word of an owning carrier (§2.7).
    pub(super) word: bool,
    /// The address lies in an element of an owning carrier's storage, not under a
    /// `deref` past it (§3.5).
    pub(super) elem: bool,
    /// The address lies under a `deref` past an element of an owning carrier: reaching
    /// it reads that element's pointer (§3.5).
    pub(super) under: bool,
    /// The address is an owning carrier that a carrier install, `grow` or closed
    /// instruction writes.
    pub(super) owner: bool,
}

/// Whether the carrier `form` (`seq E`) owns its elements: cleaning its storage drops
/// them (§2.7). Map storage keeps the core kernels' own discipline (G1). An owning
/// `columns R` keeps the `len..cap` bounds until it has per-column closed length
/// instructions (C6): its push still writes each column at `len` before raising it.
pub(super) fn owning_carrier(m: &Module, recipes: &[RecipeRow], form: &FieldTy) -> bool {
    matches!(form, FieldTy::Seq(_))
        && hirsel_core_layout::cleanup_class(&m.types, recipes, form)
            == Some(hirsel_core_layout::Cleanup::Dynamic)
}

pub(super) fn compute_addr_storage(
    m: &Module,
    b: &Body,
    ats: &[Walked],
    exact_pl: &[Pl],
    init_consts: &[Option<u64>],
    recipes: &[RecipeRow],
    kernel: bool,
    scratch: &Debit<'_>,
) -> Result<Vec<AddrStorage>, Error> {
    let mut addr_storage: Vec<AddrStorage> = Vec::new();
    scratch.reserve(&mut addr_storage, b.addresses.len())?;
    let mut pointed: BTreeMap<u32, usize> = BTreeMap::new();
    let mut installed: BTreeSet<usize> = BTreeSet::new();
    for inst in b.insts.iter() {
        match *inst {
            Inst::Pointer { result, address } => {
                pointed.insert(result.0, address.index());
            }
            Inst::Carrier { to: c, .. }
            | Inst::Grow { carrier: c, .. }
            | Inst::SeqPush { carrier: c, .. }
            | Inst::SeqPop { carrier: c, .. }
            | Inst::SeqTruncate { carrier: c, .. } => {
                installed.insert(c.index());
            }
            _ => {}
        }
    }
    let mut owning_rows: std::collections::HashMap<FieldTy, bool> = Default::default();
    // A core@1 slot kernel keeps live elements outside `0..len` (`Slots`, G1): it is
    // held to the plain-carrier rules until slice 7 deletes the `core_fn` privileges.
    let mut owning = |form: &FieldTy| {
        !kernel
            && *owning_rows
                .entry(form.clone())
                .or_insert_with(|| owning_carrier(m, recipes, form))
    };
    for i in 0..b.addresses.len() {
        scratch.check()?;
        let info = &b.addresses[i];
        let steps = info.steps.get(&b.pools.steps).unwrap_or_default();
        let mut st_acc = match info.base {
            AddressBase::Address(x) => {
                let mut inherited = addr_storage[x.index()].clone();
                if !steps.is_empty()
                    && let Some(t) = inherited.trailing.take()
                {
                    inherited.prefix.push(t);
                }
                inherited.word &= steps.is_empty();
                inherited
            }
            // A `pointer` to a place carries what the place is, not its proofs.
            AddressBase::Value(v) => match pointed.get(&v.0) {
                Some(&x) if x < i => AddrStorage {
                    word: addr_storage[x].word && steps.is_empty(),
                    elem: addr_storage[x].elem,
                    under: addr_storage[x].under,
                    ..AddrStorage::default()
                },
                _ => AddrStorage::default(),
            },
            AddressBase::Slot(_) => AddrStorage::default(),
        };
        let mut at = match info.base {
            AddressBase::Slot(s) => Some(places::stated(m, b.slots[s.index()])),
            AddressBase::Address(x) => Some(ats[x.index()].at.clone()),
            AddressBase::Value(v) => match b.values[v.index()] {
                Ty::Ptr(pt) => pointee_at(m, pt),
                _ => None,
            },
        };
        let mut pl = match info.base {
            AddressBase::Slot(s) => Pl {
                root: s.index(),
                steps: Vec::new(),
                cut: false,
            },
            AddressBase::Address(x) => exact_pl[x.index()].clone(),
            AddressBase::Value(v) => base_value_pl(b, ats, v, exact_pl),
        };
        let counted_start = match info.base {
            AddressBase::Address(x) => ats[x.index()].counted.len(),
            _ => 0,
        };
        let mut deref_i = counted_start;
        let mut cur_carrier = st_acc.last_carrier.clone();
        for (si, s) in steps.iter().enumerate() {
            let is_last = si + 1 == steps.len();
            let Some(cur_at) = at.take() else { break };
            match *s {
                Step::Deref => {
                    st_acc.under |= st_acc.elem;
                    st_acc.elem = false;
                    let uw = places::unwrap(m, cur_at.clone());
                    if matches!(
                        uw,
                        At::Field(FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..))
                    ) {
                        cur_carrier = Some(pl.clone());
                    } else {
                        cur_carrier = None;
                    }
                    let node = ats[i]
                        .counted
                        .get(deref_i)
                        .copied()
                        .flatten()
                        .map_or(0, |t| t.0 + 1);
                    deref_i += 1;
                    at = deref_at(m, cur_at);
                    enter(&mut pl, node);
                }
                Step::Field(f) => {
                    let transparent = f == 0
                        && matches!(
                            cur_at,
                            At::Declared(t) if is_sole_carrier_wrapper(m, t)
                        )
                        || (f == 0
                            && matches!(
                                cur_at,
                                At::Field(FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..))
                            ));
                    at = field_step_at(m, cur_at, f);
                    if !transparent {
                        exact_step(&mut pl, s, Some(init_consts));
                    }
                }
                Step::CaseField { case, field: f } => {
                    if let At::Declared(t) = cur_at
                        && let Some(fs) = m.types[t.index()].fields(Some(case))
                        && let Some(field) = fs.get(f as usize)
                    {
                        at = Some(places::field_at(m, &field.ty));
                    }
                    cur_carrier = None;
                    exact_step(&mut pl, s, Some(init_consts));
                }
                Step::Element(_) => {
                    if let At::Array(e, _) = cur_at {
                        at = Some(places::field_at(m, &e));
                    }
                    cur_carrier = None;
                    exact_step(&mut pl, s, Some(init_consts));
                }
                Step::Seq(_) => {
                    if is_last && let At::Field(form) = places::unwrap(m, cur_at) {
                        st_acc.word = owning(&form);
                    }
                    at = Some(places::stated(m, info.ty));
                    cur_carrier = None;
                    exact_step(&mut pl, s, Some(init_consts));
                }
                Step::Index(idx) => {
                    let push_acc = |acc: StorageAccess, st_acc: &mut AddrStorage| {
                        if is_last {
                            st_acc.trailing = Some(acc);
                        } else {
                            st_acc.prefix.push(acc);
                        }
                    };
                    match cur_at {
                        At::Storage(ref form @ FieldTy::Seq(ref e)) => {
                            let owning = owning(form);
                            st_acc.elem |= owning;
                            if let Some(c) = cur_carrier.clone() {
                                push_acc(
                                    StorageAccess::Index {
                                        carrier: c,
                                        idx,
                                        owning,
                                    },
                                    &mut st_acc,
                                );
                            }
                            at = Some(places::field_at(m, e));
                        }
                        At::StorageRegion {
                            form: ref form @ FieldTy::Columns(ref row),
                            region,
                        } => {
                            let owning = owning(form);
                            st_acc.elem |= owning;
                            if let Some(c) = cur_carrier.clone() {
                                push_acc(
                                    StorageAccess::Index {
                                        carrier: c,
                                        idx,
                                        owning,
                                    },
                                    &mut st_acc,
                                );
                            }
                            let cols = hirsel_core_layout::columns(&m.types, row);
                            at = cols
                                .get(region as usize)
                                .map(|col| places::field_at(m, col));
                        }
                        At::StorageRegion {
                            form: FieldTy::Map(k, v),
                            region: 0,
                        } => {
                            if let Some(c) = cur_carrier.clone() {
                                let acc = StorageAccess::Index {
                                    carrier: c,
                                    idx,
                                    owning: false,
                                };
                                push_acc(acc, &mut st_acc);
                            }
                            at = Some(At::MapEntry(*k, *v));
                        }
                        At::StorageRegion {
                            form: FieldTy::Map(..),
                            region: 1,
                        } => {
                            if let Some(c) = cur_carrier.clone() {
                                push_acc(StorageAccess::MapHeader { carrier: c, idx }, &mut st_acc);
                            }
                            at = Some(At::Value(Ty::Scalar(Scalar::U64)));
                        }
                        At::StorageRegion {
                            form: FieldTy::Map(..),
                            region: 2,
                        } => {
                            push_acc(StorageAccess::DirectMapGroups, &mut st_acc);
                            at = Some(At::Value(Ty::Scalar(Scalar::U8)));
                        }
                        other => {
                            if let At::Array(e, _) = places::unwrap(m, other) {
                                at = Some(places::field_at(m, &e));
                            }
                        }
                    }
                    cur_carrier = None;
                    exact_step(&mut pl, s, Some(init_consts));
                }
                Step::Byte(off) => {
                    let push_acc = |acc: StorageAccess, st_acc: &mut AddrStorage| {
                        if is_last {
                            st_acc.trailing = Some(acc);
                        } else {
                            st_acc.prefix.push(acc);
                        }
                    };
                    match cur_at {
                        At::Storage(FieldTy::Seq(ref e)) if **e == FieldTy::Scalar(Scalar::U8) => {
                            if let Some(c) = cur_carrier.clone() {
                                let width = place_fixed_size(m, recipes, info.ty);
                                let acc = StorageAccess::Byte {
                                    carrier: c,
                                    off,
                                    width,
                                };
                                push_acc(acc, &mut st_acc);
                            }
                        }
                        At::StorageRegion {
                            form: FieldTy::Map(..),
                            region: 2,
                        } => {
                            push_acc(StorageAccess::DirectMapGroups, &mut st_acc);
                        }
                        _ => {}
                    }
                    at = Some(places::stated(m, info.ty));
                    cur_carrier = None;
                    exact_step(&mut pl, s, Some(init_consts));
                }
            }
        }
        st_acc.last_carrier = cur_carrier;
        if installed.contains(&i)
            && let At::Field(form) = places::unwrap(m, places::stated(m, info.ty))
        {
            st_acc.owner = owning(&form);
        }
        addr_storage.push(st_acc);
    }
    Ok(addr_storage)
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

pub(super) fn is_sole_carrier_wrapper(m: &Module, t: TypeId) -> bool {
    let mut cur = t;
    for _ in 0..8 {
        let Some(row) = m.types.get(cur.index()) else {
            return false;
        };
        if !matches!(row.repr, Repr::Own | Repr::Scoped) {
            return false;
        }
        let hirsel_core_layout::Body::Record(fs) = &row.body else {
            return false;
        };
        if fs.len() != 1 {
            return false;
        }
        match fs[0].ty.projection_type(&m.types) {
            FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..) => return true,
            FieldTy::Inline(inner) => cur = TypeId(inner.0),
            _ => return false,
        }
    }
    false
}

/// The place `a` names ([`step`]). With `consts`, an `index` or `element` step
/// keeps the element it reaches ([`exact_step`]): the place a variant's case is
/// known at.
pub(super) fn build_pl(
    m: &Module,
    b: &Body,
    ats: &[Walked],
    roots: &Roots,
    a: AddressId,
    consts: Option<&[Option<u64>]>,
) -> Pl {
    let mut chunks: Vec<(bool, AddressId)> = Vec::new();
    let mut cur = a;
    let base = loop {
        let Some(info) = b.addresses.get(cur.index()) else {
            return Pl {
                root: usize::MAX,
                steps: Vec::new(),
                cut: true,
            };
        };
        match roots.up(b, cur) {
            Some((x, hop)) => {
                let loaded = matches!(hop, Some(super::super::roots::Hop::Loaded));
                chunks.push((loaded, cur));
                cur = x;
            }
            None => {
                chunks.push((false, cur));
                break info.base;
            }
        }
    };
    chunks.reverse();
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
    // An address not behind a loaded word starts at its base's walked place, as
    // `places::address` types it: a pointer's place is its pointee's, not the
    // place it was taken from, which can name the same storage as another row.
    let base_at = |base: AddressBase| match base {
        AddressBase::Slot(s) => Some(places::stated(m, b.slots[s.index()])),
        AddressBase::Address(x) => Some(ats[x.index()].at.clone()),
        AddressBase::Value(v) => match b.values[v.index()] {
            Ty::Ptr(pt) => pointee_at(m, pt),
            _ => None,
        },
    };
    let mut at = None;
    for (loaded, chunk) in chunks {
        let info = &b.addresses[chunk.index()];
        let steps = info.steps.get(&b.pools.steps).unwrap_or_default();
        if loaded {
            let cur_at = at.take();
            let node = match &cur_at {
                Some(At::Counted(FieldTy::Rc(t) | FieldTy::Arc(t) | FieldTy::Shared(t))) => t.0 + 1,
                _ => 0,
            };
            enter(&mut pl, node);
            at = cur_at.and_then(|c| match places::unwrap(m, c) {
                At::Counted(f @ (FieldTy::Rc(_) | FieldTy::Arc(_) | FieldTy::Shared(_))) => {
                    Some(At::Node(f))
                }
                other => deref_at(m, other),
            });
        } else {
            at = base_at(info.base);
        }
        let cstart = match info.base {
            AddressBase::Address(x) => ats[x.index()].counted.len(),
            _ => 0,
        };
        let mut derefs = ats[chunk.index()]
            .counted
            .get(cstart..)
            .unwrap_or_default()
            .iter()
            .copied();
        for s in steps {
            let cur_at = at.take();
            if *s == Step::Deref {
                let node = derefs.next().flatten().map_or(0, |t| t.0 + 1);
                enter(&mut pl, node);
                at = cur_at.and_then(|c| deref_at(m, c));
            } else {
                let transparent = matches!(s, Step::Field(0))
                    && (matches!(cur_at, Some(At::Declared(t)) if is_sole_carrier_wrapper(m, t))
                        || matches!(
                            cur_at,
                            Some(At::Field(
                                FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..)
                            ))
                        ));
                if !transparent {
                    exact_step(&mut pl, s, consts);
                }
                at = cur_at.and_then(|c| match *s {
                    Step::Field(f) => field_step_at(m, c, f),
                    Step::CaseField { case, field: f } => {
                        if let At::Declared(t) = c
                            && let Some(fs) = m.types[t.index()].fields(Some(case))
                            && let Some(field) = fs.get(f as usize)
                        {
                            Some(places::field_at(m, &field.ty))
                        } else {
                            None
                        }
                    }
                    Step::Element(_) => match c {
                        At::Array(e, _) => Some(places::field_at(m, &e)),
                        _ => None,
                    },
                    Step::Index(_) => match c {
                        At::Storage(FieldTy::Seq(e)) => Some(places::field_at(m, &e)),
                        At::StorageRegion {
                            form: FieldTy::Columns(ref row),
                            region,
                        } => {
                            let cols = hirsel_core_layout::columns(&m.types, row);
                            cols.get(region as usize)
                                .map(|col| places::field_at(m, col))
                        }
                        At::StorageRegion {
                            form: FieldTy::Map(k, v),
                            region: 0,
                        } => Some(At::MapEntry(*k, *v)),
                        At::StorageRegion {
                            form: FieldTy::Map(..),
                            region: 1,
                        } => Some(At::Value(Ty::Scalar(Scalar::U64))),
                        other => match places::unwrap(m, other) {
                            At::Array(e, _) => Some(places::field_at(m, &e)),
                            _ => None,
                        },
                    },
                    Step::Seq(_) | Step::Byte(_) | Step::Deref => None,
                });
            }
        }
    }
    pl
}

/// As [`step`], but with `consts` an `index` or `element` step by value `v` is
/// `(8, v, 0)`, or `(9, lo, hi)` when `v` is the constant `hi << 32 | lo`, where
/// [`step`] cuts the place. Each value is defined once and only where it is
/// available, so a must-fact keyed on `v` holds of the element `v` names: no path
/// reaches `v`'s definition holding it. A may-fact cannot use these keys: one from
/// an earlier pass of a loop names another element.
pub(super) fn exact_step(p: &mut Pl, s: &Step, consts: Option<&[Option<u64>]>) {
    match (consts, *s) {
        (Some(consts), Step::Index(v) | Step::Element(v)) if !p.cut && p.steps.len() < DEEP => {
            p.steps
                .push(match consts.get(v.index()).copied().flatten() {
                    Some(k) => (9, k as u32, (k >> 32) as u32),
                    None => (8, v.0, 0),
                });
        }
        _ => {
            step(p, s);
        }
    }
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

pub(super) fn pointee_at(m: &Module, pt: PtId) -> Option<At> {
    Some(match &m.pointees[pt.index()] {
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
        _ => return None,
    })
}

pub(super) fn deref_at(m: &Module, at: At) -> Option<At> {
    Some(match places::unwrap(m, at) {
        At::Pointer(FieldTy::Inline(t)) => At::Declared(TypeId(t.0)),
        At::Pointer(FieldTy::Box(t))
        | At::Counted(FieldTy::Rc(t) | FieldTy::Arc(t) | FieldTy::Shared(t)) => {
            places::stated(m, PlaceTy::Declared(TypeId(t.0)))
        }
        At::Field(ft @ (FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..))) => {
            At::Storage(ft)
        }
        At::Value(Ty::Ptr(pt)) => return pointee_at(m, pt),
        _ => return None,
    })
}

pub(super) fn field_step_at(m: &Module, at: At, f: u32) -> Option<At> {
    Some(match at {
        At::Declared(t) => {
            let field = m.types[t.index()].fields(None)?.get(f as usize)?;
            places::field_at(m, &field.ty)
        }
        At::Storage(ft @ FieldTy::Columns(_)) => At::StorageRegion {
            form: ft,
            region: f,
        },
        At::Storage(ft @ FieldTy::Map(..)) => At::StorageRegion {
            form: ft,
            region: f,
        },
        At::MapEntry(k, v) => match f {
            0 => At::Value(Ty::Scalar(Scalar::U64)),
            1 => places::field_at(m, &k),
            2 => places::field_at(m, &v),
            _ => return None,
        },
        At::Node(FieldTy::Rc(t) | FieldTy::Arc(t) | FieldTy::Shared(t)) => match f {
            0 => At::Value(Ty::Scalar(Scalar::U64)),
            _ => places::stated(m, PlaceTy::Declared(TypeId(t.0))),
        },
        At::Env(t) => At::Declared(t),
        At::Field(ft @ (FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..))) if f == 0 => {
            At::Field(ft)
        }
        At::Field(
            FieldTy::Locator(_)
            | FieldTy::Text
            | FieldTy::FixedSpan(_)
            | FieldTy::SeqSpan(_)
            | FieldTy::IndexedSpan(_),
        ) => match f {
            0 => At::Field(FieldTy::Seq(Box::new(FieldTy::Scalar(Scalar::U8)))),
            _ => At::Value(Ty::Scalar(Scalar::U64)),
        },
        At::Field(FieldTy::FrozenBytes) => match f {
            0 => At::Value(Ty::Ptr(places::byte_storage_pt(m)?)),
            _ => At::Value(Ty::Scalar(Scalar::U64)),
        },
        _ => return None,
    })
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
        | At::Storage(_)
        | At::StorageRegion { .. }
        | At::MapEntry(..) => false,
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
