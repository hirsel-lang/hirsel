//! Value facts (inequalities, non-null, range proofs) and the closed lemma closure
//! (COREIR-POINTER-PROVENANCE §4.1).

use super::sorted::{Map, Set};
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Term {
    Val(u32),
    Const(u64),
}

impl Term {
    /// One integer ordered as the derived order would be: every `Val` before
    /// every `Const`, each by its number. The closure compares terms in every
    /// probe, and one integer compares in a step.
    fn key(self) -> u128 {
        match self {
            Term::Val(v) => u128::from(v),
            Term::Const(k) => 1 << 64 | u128::from(k),
        }
    }
}

impl Ord for Term {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

impl PartialOrd for Term {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// A relation over terms, held in both directions so the pairs with a given
/// left or right term are one range of a set.
#[derive(Clone, Debug, Default)]
pub(super) struct Rel {
    pairs: Set<(Term, Term)>,
    /// Each pair, right term first.
    flipped: Set<(Term, Term)>,
}

impl PartialEq for Rel {
    fn eq(&self, other: &Self) -> bool {
        self.pairs == other.pairs
    }
}

impl Eq for Rel {}

impl Rel {
    pub(super) fn insert(&mut self, (a, b): (Term, Term)) -> bool {
        let new = self.pairs.insert((a, b));
        if new {
            self.flipped.insert((b, a));
        }
        new
    }

    pub(super) fn contains(&self, pair: &(Term, Term)) -> bool {
        self.pairs.contains(pair)
    }

    pub(super) fn len(&self) -> usize {
        self.pairs.len()
    }

    pub(super) fn iter(&self) -> std::slice::Iter<'_, (Term, Term)> {
        self.pairs.iter()
    }

    pub(super) fn retain(&mut self, keep: impl FnMut(&(Term, Term)) -> bool) {
        let before = self.pairs.len();
        self.pairs.retain(keep);
        if self.pairs.len() != before {
            let pairs = &self.pairs;
            self.flipped.retain(|&(b, a)| pairs.contains(&(a, b)));
        }
    }

    /// `insert((a, c))`, searching only the pairs leaving `a`. `row` remembers
    /// where they lie while this relation is unchanged but for its own inserts
    /// into that row, so a run of inserts from one `a` finds the row once.
    fn insert_from(&mut self, row: &mut Option<Row>, a: Term, c: Term) -> bool {
        let r = match row {
            Some(r) if r.from == a && r.stamp == self.pairs.stamp() => r,
            _ => row.insert(Row {
                from: a,
                span: self.pairs.span(&a, |(x, _)| x),
                stamp: self.pairs.stamp(),
            }),
        };
        let pairs = &self.pairs.as_slice()[r.span.clone()];
        match pairs.binary_search_by(|&(_, x)| x.cmp(&c)) {
            Ok(_) => false,
            Err(j) => {
                self.pairs.insert_at(r.span.start + j, (a, c));
                self.flipped.insert((c, a));
                r.span.end += 1;
                r.stamp = self.pairs.stamp();
                true
            }
        }
    }

    /// Each `b` with `(a, b)` held, in order.
    pub(super) fn right_of(&self, a: Term) -> impl Iterator<Item = Term> + '_ {
        self.pairs.run(&a, |(x, _)| x).iter().map(|&(_, b)| b)
    }

    /// Each `a` with `(a, b)` held, in order.
    pub(super) fn left_of(&self, b: Term) -> impl Iterator<Item = Term> + '_ {
        self.flipped.run(&b, |(x, _)| x).iter().map(|&(_, a)| a)
    }
}

/// Where the pairs leaving `from` lie in a `Rel`, as of its stamp `stamp`.
struct Row {
    from: Term,
    span: std::ops::Range<usize>,
    stamp: u64,
}

impl<'a> IntoIterator for &'a Rel {
    type Item = &'a (Term, Term);
    type IntoIter = std::slice::Iter<'a, (Term, Term)>;

    fn into_iter(self) -> Self::IntoIter {
        self.pairs.iter()
    }
}

/// `a` and, when it differs, `ca`: the two spellings of a term a fact may hold.
fn spellings(a: Term, ca: Term) -> impl Iterator<Item = Term> {
    std::iter::once(a).chain((ca != a).then_some(ca))
}

/// The distinct pairs among `(a, b)`, `(ca, cb)`, `(a, cb)` and `(ca, b)`: each
/// spelling of `a` against each spelling of `b`, without probing one pair twice.
fn probes(a: Term, b: Term, ca: Term, cb: Term) -> impl Iterator<Item = (Term, Term)> {
    let both = ca != a && cb != b;
    std::iter::once((a, b))
        .chain(((ca, cb) != (a, b)).then_some((ca, cb)))
        .chain(both.then_some((a, cb)))
        .chain(both.then_some((ca, b)))
}

#[derive(Clone, Copy, Debug)]
pub(super) enum BoolExpr {
    Cmp {
        op: CompareOp,
        left: ValueId,
        right: ValueId,
    },
    Not(ValueId),
    And(ValueId, ValueId),
    Or(ValueId, ValueId),
    CheckedOverflow {
        op: ArithOp,
        left: ValueId,
        right: ValueId,
        result: ValueId,
    },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct AddDef {
    pub(super) result: u32,
    pub(super) left: Term,
    pub(super) right: Term,
    /// True when defined by `BinaryOp::Add` (which fails on overflow).
    pub(super) always_no_wrap: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SubDef {
    pub(super) result: u32,
    pub(super) left: Term,
    pub(super) right: Term,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ValueFacts {
    pub(super) contradiction: bool,
    pub(super) consts: Map<u32, u64>,
    pub(super) lt: Rel,
    pub(super) le: Rel,
    pub(super) eq: Set<(Term, Term)>,
    pub(super) ne: Set<(Term, Term)>,
    pub(super) non_null: BTreeSet<u32>,
    /// Allocated capacity/byte bound of a storage pointer value (`Inst::Alloc` / `StaticString`).
    pub(super) alloc_bound: BTreeMap<u32, Term>,
    /// `(result, left, right)` where `result = left + right` did not wrap in `u64`.
    pub(super) no_wrap_add: Set<(u32, Term, Term)>,
    /// `(start, len, bound)` meaning `start + len <= bound` without `u64` wrap.
    pub(super) range_in: Set<(Term, Term, Term)>,
    /// Where `close_lemmas` last stopped at a fixpoint.
    closed: Closed,
}

/// The stamps of the facts `close_lemmas` reads, and the lemmas it closed
/// under, when it last stopped because a round added nothing. While they are
/// unchanged another round would add nothing again, so the closure returns at
/// once. It is a cache of work, not a fact: it never makes two fact sets
/// unequal.
#[derive(Clone, Debug, Default)]
struct Closed(Option<[u64; 11]>);

impl PartialEq for Closed {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Closed {}

impl ValueFacts {
    /// What a closure of these facts under `adds` and `subs` depends on.
    fn closure_key(&self, adds: &[AddDef], subs: &[SubDef]) -> [u64; 11] {
        [
            self.consts.stamp(),
            self.lt.pairs.stamp(),
            self.le.pairs.stamp(),
            self.eq.stamp(),
            self.ne.stamp(),
            self.no_wrap_add.stamp(),
            self.range_in.stamp(),
            adds.as_ptr() as u64,
            adds.len() as u64,
            subs.as_ptr() as u64,
            subs.len() as u64,
        ]
    }

    pub(super) fn canon(&self, t: Term) -> Term {
        match t {
            Term::Val(v) => self.consts.get(&v).map_or(t, |&k| Term::Const(k)),
            Term::Const(_) => t,
        }
    }

    pub(super) fn const_u64(&self, v: ValueId) -> Option<u64> {
        self.consts.get(&v.0).copied()
    }

    pub(super) fn add_const(&mut self, v: u32, k: u64) {
        if let Some(&old) = self.consts.get(&v)
            && old != k
        {
            self.contradiction = true;
        }
        self.consts.insert(v, k);
    }

    pub(super) fn add_le(&mut self, a: Term, b: Term) {
        if let (Term::Const(x), Term::Const(y)) = (self.canon(a), self.canon(b))
            && x > y
        {
            self.contradiction = true;
        }
        if a != b && !(matches!(a, Term::Const(_)) && matches!(b, Term::Const(_))) {
            self.le.insert((a, b));
        }
    }

    pub(super) fn add_lt(&mut self, a: Term, b: Term) {
        if a == b {
            self.contradiction = true;
            return;
        }
        let (ca, cb) = (self.canon(a), self.canon(b));
        if let (Term::Const(x), Term::Const(y)) = (ca, cb)
            && x >= y
        {
            self.contradiction = true;
        }
        if !(matches!(a, Term::Const(_)) && matches!(b, Term::Const(_))) {
            self.lt.insert((a, b));
            self.le.insert((a, b));
            self.add_ne(a, b);
            if !matches!(b, Term::Const(_)) {
                self.lt.insert((Term::Const(0), b));
                self.le.insert((Term::Const(1), b));
            }
            if let Term::Const(x) = ca
                && x < u64::MAX
                && !matches!(b, Term::Const(_))
            {
                self.le.insert((Term::Const(x + 1), b));
            }
            if let Term::Const(y) = cb
                && y > 0
                && !matches!(a, Term::Const(_))
            {
                self.le.insert((a, Term::Const(y - 1)));
            }
        }
    }

    pub(super) fn add_ne(&mut self, a: Term, b: Term) {
        if a == b || self.canon(a) == self.canon(b) {
            self.contradiction = true;
        }
        if a != b && !(matches!(a, Term::Const(_)) && matches!(b, Term::Const(_))) {
            let pair = if a < b { (a, b) } else { (b, a) };
            self.ne.insert(pair);
        }
    }

    pub(super) fn add_eq(&mut self, a: Term, b: Term) {
        if a == b {
            return;
        }
        if let (Term::Const(x), Term::Const(y)) = (self.canon(a), self.canon(b))
            && x != y
        {
            self.contradiction = true;
        }
        match (a, b) {
            (Term::Val(v), Term::Const(k)) | (Term::Const(k), Term::Val(v)) => {
                self.add_const(v, k);
            }
            (Term::Const(_), Term::Const(_)) => {}
            _ => {
                let pair = if a < b { (a, b) } else { (b, a) };
                self.eq.insert(pair);
                self.le.insert((a, b));
                self.le.insert((b, a));
            }
        }
    }

    pub(super) fn is_contradictory(&self) -> bool {
        if self.contradiction {
            return true;
        }
        for &(a, b) in &self.ne {
            if self.canon(a) == self.canon(b) {
                return true;
            }
        }
        for &(a, b) in &self.lt {
            let (ca, cb) = (self.canon(a), self.canon(b));
            if ca == cb {
                return true;
            }
            if let (Term::Const(x), Term::Const(y)) = (ca, cb)
                && x >= y
            {
                return true;
            }
        }
        for &(a, b) in &self.le {
            if let (Term::Const(x), Term::Const(y)) = (self.canon(a), self.canon(b))
                && x > y
            {
                return true;
            }
        }
        for &(a, b) in &self.eq {
            if let (Term::Const(x), Term::Const(y)) = (self.canon(a), self.canon(b))
                && x != y
            {
                return true;
            }
        }
        false
    }

    pub(super) fn has_ne(&self, a: Term, b: Term) -> bool {
        self.has_ne_canon(a, b, self.canon(a), self.canon(b))
    }

    /// `has_ne` with `ca` and `cb` the canonical spellings of `a` and `b`.
    fn has_ne_canon(&self, a: Term, b: Term, ca: Term, cb: Term) -> bool {
        if let (Term::Const(x), Term::Const(y)) = (ca, cb) {
            return x != y;
        }
        probes(a, b, ca, cb).any(|(x, y)| {
            let pair = if x < y { (x, y) } else { (y, x) };
            self.ne.contains(&pair)
        })
    }

    pub(super) fn proves_le(&self, a: Term, b: Term) -> bool {
        self.proves_le_canon(a, b, self.canon(a), self.canon(b))
    }

    /// `proves_le` with `ca` and `cb` the canonical spellings of `a` and `b`.
    fn proves_le_canon(&self, a: Term, b: Term, ca: Term, cb: Term) -> bool {
        if ca == cb || a == b {
            return true;
        }
        if ca == Term::Const(0) {
            return true;
        }
        if let (Term::Const(x), Term::Const(y)) = (ca, cb) {
            return x <= y;
        }
        if probes(a, b, ca, cb)
            .any(|(x, y)| x == y || self.le.contains(&(x, y)) || self.lt.contains(&(x, y)))
        {
            return true;
        }
        if let Term::Const(c) = cb {
            for x in spellings(a, ca) {
                if self
                    .le
                    .right_of(x)
                    .any(|y| matches!(self.canon(y), Term::Const(k) if k <= c))
                    || self
                        .lt
                        .right_of(x)
                        .any(|y| matches!(self.canon(y), Term::Const(k) if k > 0 && k - 1 <= c))
                {
                    return true;
                }
            }
        }
        if let Term::Const(c) = ca {
            for y in spellings(b, cb) {
                if self
                    .le
                    .left_of(y)
                    .any(|x| matches!(self.canon(x), Term::Const(k) if c <= k))
                    || self.lt.left_of(y).any(
                        |x| matches!(self.canon(x), Term::Const(k) if k < u64::MAX && c <= k + 1),
                    )
                {
                    return true;
                }
            }
        }
        false
    }

    pub(super) fn proves_lt(&self, a: Term, b: Term) -> bool {
        let (ca, cb) = (self.canon(a), self.canon(b));
        if let (Term::Const(x), Term::Const(y)) = (ca, cb) {
            return x < y;
        }
        if probes(a, b, ca, cb)
            .any(|(x, y)| self.lt.contains(&(x, y)) || (self.proves_le(x, y) && self.has_ne(x, y)))
        {
            return true;
        }
        if let Term::Const(c) = cb
            && c > 0
            && self.proves_le(a, Term::Const(c - 1))
        {
            return true;
        }
        if let Term::Const(c) = ca
            && c < u64::MAX
            && self.proves_le(Term::Const(c + 1), b)
        {
            return true;
        }
        false
    }

    pub(super) fn proves_range_in(&self, start: Term, len: Term, bound: Term) -> bool {
        let (cs, cl, cb) = (self.canon(start), self.canon(len), self.canon(bound));
        if cl == Term::Const(0) && self.proves_le(start, bound) {
            return true;
        }
        if cl == Term::Const(1) && self.proves_lt(start, bound) {
            return true;
        }
        if cs == Term::Const(0) && self.proves_le(len, bound) {
            return true;
        }
        if let (Term::Const(s), Term::Const(l), Term::Const(b)) = (cs, cl, cb) {
            return s.checked_add(l).is_some_and(|e| e <= b);
        }
        if let (Term::Const(s), Term::Const(b)) = (cs, cb)
            && s <= b
            && self.proves_le(len, Term::Const(b - s))
        {
            return true;
        }
        for &(s, l, b) in &self.range_in {
            if (s == start || self.canon(s) == cs)
                && self.proves_le(len, l)
                && self.proves_le(b, bound)
            {
                return true;
            }
        }
        if let (Term::Const(s), Term::Const(l)) = (cs, cl)
            && let Some(end) = s.checked_add(l)
            && self.proves_le(Term::Const(end), bound)
        {
            return true;
        }
        false
    }

    pub(super) fn intersect(&mut self, other: &Self) -> bool {
        let mut changed = false;
        if self.contradiction && !other.contradiction {
            self.contradiction = false;
            changed = true;
        }
        // Before dropping differing constants, retain any inequalities implied by
        // constant values on one side and relational facts or another constant on the other.
        let mut extra_le: Vec<(Term, Term)> = Vec::new();
        let mut extra_lt: Vec<(Term, Term)> = Vec::new();
        for (&v, &k1) in &self.consts {
            if let Some(&k2) = other.consts.get(&v) {
                if k1 != k2 {
                    extra_le.push((Term::Val(v), Term::Const(k1.max(k2))));
                    let lo = k1.min(k2);
                    if lo > 0 {
                        extra_le.push((Term::Const(lo), Term::Val(v)));
                    }
                }
            } else {
                let tv = Term::Val(v);
                extra_le.extend(keep_bounds(&other.le, tv, |a, b| {
                    self.proves_le(a.unwrap_or(Term::Const(k1)), b.unwrap_or(Term::Const(k1)))
                }));
                extra_lt.extend(keep_bounds(&other.lt, tv, |a, b| {
                    self.proves_lt(a.unwrap_or(Term::Const(k1)), b.unwrap_or(Term::Const(k1)))
                }));
            }
        }
        for (&v, &k2) in &other.consts {
            if !self.consts.contains_key(&v) {
                let tv = Term::Val(v);
                extra_le.extend(keep_bounds(&self.le, tv, |a, b| {
                    other.proves_le(a.unwrap_or(Term::Const(k2)), b.unwrap_or(Term::Const(k2)))
                }));
                extra_lt.extend(keep_bounds(&self.lt, tv, |a, b| {
                    other.proves_lt(a.unwrap_or(Term::Const(k2)), b.unwrap_or(Term::Const(k2)))
                }));
            }
        }
        self.consts.retain(|k, v| {
            let keep = other.consts.get(k) == Some(v);
            changed |= !keep;
            keep
        });
        let before_lt = self.lt.clone();
        let before_le = self.le.clone();
        self.lt.retain(|x| other.lt.contains(x));
        self.le.retain(|x| other.le.contains(x));
        for pair in extra_le {
            self.le.insert(pair);
        }
        for pair in extra_lt {
            self.lt.insert(pair);
            self.le.insert(pair);
        }
        changed |= self.lt != before_lt || self.le != before_le;
        for (a, b) in [(&mut self.eq, &other.eq), (&mut self.ne, &other.ne)] {
            let before = a.len();
            a.retain(|x| b.contains(x));
            changed |= a.len() != before;
        }
        let before = self.non_null.len();
        self.non_null.retain(|x| other.non_null.contains(x));
        changed |= self.non_null.len() != before;
        let before = self.alloc_bound.len();
        self.alloc_bound
            .retain(|k, v| other.alloc_bound.get(k) == Some(v));
        changed |= self.alloc_bound.len() != before;
        let before = self.no_wrap_add.len();
        self.no_wrap_add.retain(|x| other.no_wrap_add.contains(x));
        changed |= self.no_wrap_add.len() != before;
        let before = self.range_in.len();
        self.range_in.retain(|x| other.range_in.contains(x));
        changed |= self.range_in.len() != before;
        changed
    }

    pub(super) fn forget_val(&mut self, v: u32) {
        let t = Term::Val(v);
        self.consts.remove(&v);
        self.lt.retain(|&(a, b)| a != t && b != t);
        self.le.retain(|&(a, b)| a != t && b != t);
        self.eq.retain(|&(a, b)| a != t && b != t);
        self.ne.retain(|&(a, b)| a != t && b != t);
        self.non_null.remove(&v);
        self.alloc_bound.remove(&v);
        self.alloc_bound.retain(|_, b| *b != t);
        self.no_wrap_add
            .retain(|&(r, a, b)| r != v && a != t && b != t);
        self.range_in
            .retain(|&(s, l, b)| s != t && l != t && b != t);
    }

    pub(super) fn project_params(&mut self, pairs: &[(u32, u32)]) {
        if pairs.is_empty() {
            return;
        }
        let map_term = |t: Term, old_p: &BTreeSet<u32>| -> Option<Term> {
            match t {
                Term::Const(_) => Some(t),
                Term::Val(v) => {
                    if let Some(&(_, p)) = pairs.iter().find(|&&(a, _)| a == v) {
                        Some(Term::Val(p))
                    } else if old_p.contains(&v) {
                        None
                    } else {
                        Some(t)
                    }
                }
            }
        };
        let old_p: BTreeSet<u32> = pairs
            .iter()
            .filter(|&&(a, p)| a != p)
            .map(|&(_, p)| p)
            .collect();
        let snap = self.clone();
        for &p in &old_p {
            self.forget_val(p);
        }
        for &(a, p) in pairs {
            if a == p {
                continue;
            }
            if let Some(&k) = snap.consts.get(&a) {
                self.consts.insert(p, k);
            }
            if snap.non_null.contains(&a) {
                self.non_null.insert(p);
            }
            if let Some(&bound) = snap.alloc_bound.get(&a)
                && let Some(nb) = map_term(bound, &old_p)
            {
                self.alloc_bound.insert(p, nb);
            }
        }
        for &(x, y) in &snap.lt {
            if let (Some(nx), Some(ny)) = (map_term(x, &old_p), map_term(y, &old_p))
                && (nx != x || ny != y)
            {
                self.add_lt(nx, ny);
            }
        }
        for &(x, y) in &snap.le {
            if let (Some(nx), Some(ny)) = (map_term(x, &old_p), map_term(y, &old_p))
                && (nx != x || ny != y)
            {
                self.add_le(nx, ny);
            }
        }
        for &(x, y) in &snap.eq {
            if let (Some(nx), Some(ny)) = (map_term(x, &old_p), map_term(y, &old_p))
                && (nx != x || ny != y)
            {
                self.add_eq(nx, ny);
            }
        }
        for &(x, y) in &snap.ne {
            if let (Some(nx), Some(ny)) = (map_term(x, &old_p), map_term(y, &old_p))
                && (nx != x || ny != y)
            {
                self.add_ne(nx, ny);
            }
        }
        for &(s, l, b) in &snap.range_in {
            if let (Some(ns), Some(nl), Some(nb)) = (
                map_term(s, &old_p),
                map_term(l, &old_p),
                map_term(b, &old_p),
            ) && (ns != s || nl != l || nb != b)
            {
                self.range_in.insert((ns, nl, nb));
            }
        }
    }
}

/// Closed lemma closure over `u64` arithmetic identities (COREIR-POINTER-PROVENANCE §4.1).
/// Every lemma here is verified independently by `tests::lemma_oracle_all_u8_triples`.
pub(super) fn close_lemmas(facts: &mut ValueFacts, adds: &[AddDef], subs: &[SubDef]) {
    let key = facts.closure_key(adds, subs);
    if facts.closed.0 == Some(key) {
        return;
    }
    // Fixed depth (3 iterations) keeps closure bounded and deterministic.
    for _ in 0..3 {
        let mut changed = false;

        // 1. Mirror constant-known values into relations and infer Lt/Eq from Le+Ne/Le+Le.
        let eq_snap: Vec<(Term, Term)> = facts.eq.iter().copied().collect();
        for (a, b) in eq_snap {
            match (facts.canon(a), facts.canon(b)) {
                (Term::Val(v), Term::Const(k)) | (Term::Const(k), Term::Val(v)) => {
                    changed |= facts.consts.insert(v, k) != Some(k);
                }
                _ => {}
            }
            if facts.le.insert((a, b)) {
                changed = true;
            }
            if facts.le.insert((b, a)) {
                changed = true;
            }
        }

        let le_snap: Vec<(Term, Term)> = facts.le.iter().copied().collect();
        for &(a, b) in &le_snap {
            let (mut ca, mut cb) = (facts.canon(a), facts.canon(b));
            // Antisymmetry: Le(a, b) && Le(b, a) => Eq(a, b)
            if facts.proves_le_canon(b, a, cb, ca) {
                match (ca, cb) {
                    (Term::Val(v), Term::Const(k)) | (Term::Const(k), Term::Val(v)) => {
                        if facts.consts.insert(v, k) != Some(k) {
                            changed = true;
                            (ca, cb) = (facts.canon(a), facts.canon(b));
                        }
                    }
                    _ if a != b => {
                        let pair = if a < b { (a, b) } else { (b, a) };
                        changed |= facts.eq.insert(pair);
                    }
                    _ => {}
                }
            }
            // Le(a, b) && Ne(a, b) => Lt(a, b)
            if facts.has_ne_canon(a, b, ca, cb) && facts.lt.insert((a, b)) {
                changed = true;
            }
            // Mirror against known constants for direct comparisons.
            if (ca, cb) != (a, b) && !(matches!(ca, Term::Const(_)) && matches!(cb, Term::Const(_)))
            {
                changed |= facts.le.insert((ca, cb));
            }
        }

        let lt_snap: Vec<(Term, Term)> = facts.lt.iter().copied().collect();
        for &(a, b) in &lt_snap {
            let (ca, cb) = (facts.canon(a), facts.canon(b));
            if (ca, cb) != (a, b) && !(matches!(ca, Term::Const(_)) && matches!(cb, Term::Const(_)))
            {
                changed |= facts.lt.insert((ca, cb));
                changed |= facts.le.insert((ca, cb));
            }
            if facts.le.insert((a, b)) {
                changed = true;
            }
        }

        // 2. Transitivity over Le / Lt (capped to avoid blowup on large bodies).
        if facts.le.len() <= 256 {
            // Both snapshots are sorted, so the pairs leaving `b` are one run.
            let le_all: Vec<(Term, Term)> = facts.le.iter().copied().collect();
            let lt_all: Vec<(Term, Term)> = facts.lt.iter().copied().collect();
            // Every pair derived from `(a, b)` leaves `a`, and the snapshots
            // visit each `a` in one run, so each insert searches `a`'s row.
            let (mut le_row, mut lt_row) = (None, None);
            for &(a, b) in &le_all {
                for &(_, c) in leaving(&le_all, b) {
                    if a != c && !(matches!(a, Term::Const(_)) && matches!(c, Term::Const(_))) {
                        changed |= facts.le.insert_from(&mut le_row, a, c);
                    }
                }
                for &(_, c) in leaving(&lt_all, b) {
                    if a != c && !(matches!(a, Term::Const(_)) && matches!(c, Term::Const(_))) {
                        changed |= facts.lt.insert_from(&mut lt_row, a, c);
                        changed |= facts.le.insert_from(&mut le_row, a, c);
                    }
                }
            }
            for &(a, b) in &lt_all {
                for &(_, c) in leaving(&le_all, b) {
                    if a != c && !(matches!(a, Term::Const(_)) && matches!(c, Term::Const(_))) {
                        changed |= facts.lt.insert_from(&mut lt_row, a, c);
                        changed |= facts.le.insert_from(&mut le_row, a, c);
                    }
                }
            }
        }

        // 3. Addition lemmas (successor and non-wrapping sum range).
        for add in adds {
            let r = Term::Val(add.result);
            let l = facts.canon(add.left);
            let k = facts.canon(add.right);
            // Constant folding when both operands are known.
            if let (Term::Const(x), Term::Const(y)) = (l, k)
                && let Some(sum) = x.checked_add(y)
            {
                changed |= facts.consts.insert(add.result, sum) != Some(sum);
            }
            // Successor: b = a + 1 && Lt(a, c) => Le(b, c) && Lt(a, b)
            for (base, one) in [(add.left, k), (add.right, l)] {
                if one == Term::Const(1) {
                    // A term without a constant is canonical only as itself.
                    let lt_from_base: Vec<Term> = match facts.canon(base) {
                        Term::Val(_) => facts.lt.right_of(base).collect(),
                        canon => facts
                            .lt
                            .iter()
                            .filter_map(|&(x, c)| {
                                (x == base || facts.canon(x) == canon).then_some(c)
                            })
                            .collect(),
                    };
                    for c in lt_from_base {
                        changed |= facts.le.insert((r, c));
                        changed |= facts.lt.insert((base, r));
                        changed |= facts.le.insert((base, r));
                    }
                }
            }
            // Non-wrapping sum: e = a + k without overflow => RangeIn(a, k, e) and if Le(e, n) => RangeIn(a, k, n)
            let const_sum_upper = upper_const(facts, add.left)
                .zip(upper_const(facts, add.right))
                .and_then(|(x, y)| x.checked_add(y));
            if let Some(sum) = const_sum_upper {
                changed |= facts.le.insert((r, Term::Const(sum)));
            }
            let no_wrap = add.always_no_wrap
                || facts
                    .no_wrap_add
                    .contains(&(add.result, add.left, add.right))
                || l == Term::Const(0)
                || k == Term::Const(0)
                || const_sum_upper.is_some();
            if no_wrap {
                changed |= facts.range_in.insert((add.left, add.right, r));
                changed |= facts.le.insert((add.left, r));
                changed |= facts.le.insert((add.right, r));
                let bounds: Vec<Term> = facts.le.right_of(r).collect();
                for n in bounds {
                    changed |= facts.range_in.insert((add.left, add.right, n));
                }
            }
        }

        // 4. Subtraction lemmas: d = hi - lo with Le(lo, hi) or Lt(lo, hi).
        for sub in subs {
            let d = Term::Val(sub.result);
            let hi = sub.left;
            let lo = sub.right;
            let chi = facts.canon(hi);
            let clo = facts.canon(lo);
            if let (Term::Const(x), Term::Const(y)) = (chi, clo)
                && let Some(diff) = x.checked_sub(y)
            {
                changed |= facts.consts.insert(sub.result, diff) != Some(diff);
            }
            if facts.proves_le(lo, hi) {
                changed |= facts.le.insert((d, hi));
                changed |= facts.range_in.insert((lo, d, hi));
                if facts.has_ne(d, Term::Const(0)) || facts.proves_lt(Term::Const(0), d) {
                    changed |= facts.lt.insert((lo, hi));
                    changed |= facts.le.insert((lo, hi));
                }
                if facts.has_ne(lo, Term::Const(0))
                    || facts.proves_lt(Term::Const(0), lo)
                    || facts.proves_le(Term::Const(1), lo)
                {
                    changed |= facts.lt.insert((d, hi));
                    changed |= facts.le.insert((d, hi));
                }
            }
            if facts.proves_lt(lo, hi) {
                changed |= facts.le.insert((Term::Const(1), d));
                changed |= facts.le.insert((d, hi));
                changed |= facts.range_in.insert((lo, d, hi));
            }
        }

        // 5. RangeIn consequences: RangeIn(a, k, n) => Le(a, n), Le(k, n), and k >= 1 => Lt(a, n).
        let ranges: Vec<(Term, Term, Term)> = facts.range_in.iter().copied().collect();
        // Whether each length `k` is positive, while the facts it reads hold.
        let mut positive: Vec<(Term, bool)> = Vec::new();
        let mut positive_at = None;
        for (a, k, n) in ranges {
            if a != n && !(matches!(a, Term::Const(_)) && matches!(n, Term::Const(_))) {
                changed |= facts.le.insert((a, n));
            }
            if k != n && !(matches!(k, Term::Const(_)) && matches!(n, Term::Const(_))) {
                changed |= facts.le.insert((k, n));
            }
            let at = [
                facts.consts.stamp(),
                facts.le.pairs.stamp(),
                facts.lt.pairs.stamp(),
                facts.ne.stamp(),
            ];
            if positive_at != Some(at) {
                positive.clear();
                positive_at = Some(at);
            }
            let pos = match positive.iter().find(|&&(x, _)| x == k) {
                Some(&(_, pos)) => pos,
                None => {
                    let pos = facts.has_ne(k, Term::Const(0))
                        || facts.proves_lt(Term::Const(0), k)
                        || facts.proves_le(Term::Const(1), k);
                    positive.push((k, pos));
                    pos
                }
            };
            if pos && a != n && !(matches!(a, Term::Const(_)) && matches!(n, Term::Const(_))) {
                changed |= facts.lt.insert((a, n));
                changed |= facts.le.insert((a, n));
            }
            // Monotonicity in bound: RangeIn(a, k, n) && Le(n, m) => RangeIn(a, k, m)
            for m in facts.le.right_of(n).filter(|&m| m != n) {
                if facts.range_in.len() <= 256 {
                    changed |= facts.range_in.insert((a, k, m));
                }
            }
            // Monotonicity in length: RangeIn(a, k, n) && Le(k2, k) => RangeIn(a, k2, n)
            for k2 in facts.le.left_of(k).filter(|&k2| k2 != k) {
                if facts.range_in.len() <= 256 {
                    changed |= facts.range_in.insert((a, k2, n));
                }
            }
        }

        if !changed {
            facts.closed = Closed(Some(facts.closure_key(adds, subs)));
            break;
        }
    }
}

/// The pairs of the sorted `pairs` whose left term is `b`.
fn leaving(pairs: &[(Term, Term)], b: Term) -> &[(Term, Term)] {
    let start = pairs.partition_point(|&(x, _)| x < b);
    let end = start + pairs[start..].partition_point(|&(x, _)| x == b);
    &pairs[start..end]
}

pub(super) fn upper_const(facts: &ValueFacts, t: Term) -> Option<u64> {
    if let Term::Const(k) = facts.canon(t) {
        return Some(k);
    }
    facts
        .le
        .right_of(t)
        .filter_map(|b| match facts.canon(b) {
            Term::Const(k) => Some(k),
            _ => None,
        })
        .min()
}

/// The pairs of `rel` that bound `tv` and that `proves` keeps once `tv` is
/// replaced by `None` (its constant): `(tv, b)` checked as `proves(None,
/// Some(b))`, and otherwise `(a, tv)` as `proves(Some(a), None)`.
fn keep_bounds(
    rel: &Rel,
    tv: Term,
    proves: impl Fn(Option<Term>, Option<Term>) -> bool,
) -> Vec<(Term, Term)> {
    let mut kept: Vec<(Term, Term)> = rel
        .right_of(tv)
        .filter(|&b| proves(None, Some(b)))
        .map(|b| (tv, b))
        .collect();
    kept.extend(
        rel.left_of(tv)
            .filter(|&a| a != tv && proves(Some(a), None))
            .map(|a| (a, tv)),
    );
    kept
}
