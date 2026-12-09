//! `proofs/core-ir/OwnSoundness/ProgFixture.lean`: each body of `tests/own*.rs` as
//! `wf::own` sees it, with the verdict the model must reach.
//!
//! A body is a `Prog` of the tables and acts [`own::prepare`] builds, with the block
//! start states `solve` reaches. Its verdict is the checker's own:
//!
//! * accepted: those start states pass `validate`, so the body is `Accepted`;
//! * refused for a drop or use where a place may be dropped, or a drop of a view
//!   parameter's place: those start states fail the model's checks at the block the
//!   checker names, and the machine runs the body to that kind of fault, so it is not
//!   `Accepted`;
//! * refused for a drop of a view-derived place: those start states fail the model's
//!   checks at the block the checker names (the machine has no fault for it);
//! * refused for giving up a block twice or through a pointer that owns none, or for a
//!   walk of a `pointer` result that may be stale: as for a drop, the machine runs the
//!   body to that fault.
//!
//! A body the model cannot express, or one the checker refuses before or beside the
//! analysis, is listed with the reason.

use crate::decode::DecodeBudget;
use crate::wf::facts::Ledger;
use crate::wf::ledger::{self, Event};
use crate::wf::own::modes::Mode;
use crate::wf::own::{self, Act, Own};
use crate::wf::own_names::{Layouts, Pl, covers, ptr_args, step};
use crate::wf::{Error, Refusal, RefusalKind};
use crate::{AddressBase, AddressId, Arg, Body, EdgeId, Inst, Module, Terminator, ValueId};
use std::collections::HashMap;
use std::fmt::Write;

/// The longest run the Lean search tries before it gives up on a fault.
const FUEL: usize = 40;

const HEADER: &str = "import OwnSoundness.Fixture

/-!
# Every body of `crates/hirsel-core-ir/src/tests/own*.rs`, as `wf::own` sees it

Written by `crates/hirsel-core-ir/src/wf/own_proof.rs`; the test
`own_proof_fixture_matches_every_own_body` checks this file is what it writes. Each `Prog`
holds the tables and acts `prepare` builds and each table of rows the block start
states `solve` reaches. `Fixture.lean` says what each verdict states.
-/

namespace Hirsel.CoreIR.Own.Fixture

open Hirsel.CoreIR.Own

";

/// What the checker says of a body that has tables.
enum Verdict {
    Accepted,
    /// Refused at the block, for a fault the machine has: one of these.
    Faults(usize, &'static [Fault]),
    /// Refused at the block for a drop of a view-derived place.
    Derived(usize),
}

/// Lean's `Fault`, the machine's faults.
#[derive(Clone, Copy, PartialEq)]
enum Fault {
    DoubleDrop,
    UseAfterDrop,
    ViewDrop,
    DanglingView,
    DoubleConsume,
    ForgedOwner,
    StaleBorrow,
    DeadElement,
}

impl Fault {
    const ALL: [Self; 8] = [
        Self::DoubleDrop,
        Self::UseAfterDrop,
        Self::ViewDrop,
        Self::DanglingView,
        Self::DoubleConsume,
        Self::ForgedOwner,
        Self::StaleBorrow,
        Self::DeadElement,
    ];

    fn lean(self) -> &'static str {
        match self {
            Self::DoubleDrop => "doubleDrop",
            Self::UseAfterDrop => "useAfterDrop",
            Self::ViewDrop => "viewDrop",
            Self::DanglingView => "danglingView",
            Self::DoubleConsume => "doubleConsume",
            Self::ForgedOwner => "forgedOwner",
            Self::StaleBorrow => "staleBorrow",
            Self::DeadElement => "deadElement",
        }
    }

    /// The body the machine runs to this fault alone: its canary.
    fn canary(self) -> &'static str {
        match self {
            Self::DoubleDrop => "ownership_rejects_a_drop_repeated_on_its_failure_edge/twice",
            Self::UseAfterDrop => "ownership_follows_a_joined_pointer_along_its_edge/after",
            Self::ViewDrop => "ownership_refuses_to_drop_a_view_parameters_place/dropped",
            Self::DanglingView => "rewriting_an_anchor_ends_the_view_at_the_write/after",
            Self::DoubleConsume => "a_loop_freeing_its_owner_each_trip_is_consumed_twice/loop_free",
            Self::ForgedOwner => {
                "releasing_a_borrowed_counted_holder_is_a_forged_owner/release_borrowed"
            }
            Self::StaleBorrow => "a_pointer_into_a_freed_block_is_stale/freed_block",
            Self::DeadElement => "a_sub_field_hole_hides_every_element/read_in_hole",
        }
    }
}

/// The faults the machine may reach in a body the checker refuses for `refusal`, or
/// why the model does not decide it. `refs` are the borrows the model has as pointers.
fn verdict(refusal: &Refusal, refs: &[Ref]) -> Result<Verdict, String> {
    use Fault::*;
    use RefusalKind as K;
    let faults: &'static [Fault] = match refusal.kind {
        K::DoubleDrop => &[DoubleDrop, DanglingView],
        K::UseDropped => &[UseAfterDrop, DanglingView],
        K::DropViewParam => &[ViewDrop],
        K::DropDerived => &[],
        K::DoubleConsume => &[DoubleConsume],
        K::ForgedOwner => &[ForgedOwner],
        K::LenWord | K::ElementHole => &[DeadElement],
        K::StaleBorrow
            if refs.iter().any(|r| {
                let text = refusal.to_string();
                text.contains(&format!(": v{}: a borrow used where", r.v))
            }) =>
        {
            &[StaleBorrow]
        }
        K::PacketReadDropped
        | K::SlotAfterEnd
        | K::SliceIntoDropping
        | K::ReturnsSlotPointer
        | K::ReturnsLocalAnchor
        | K::ReturnsDroppedAnchor
        | K::EntryEdgePointer
        | K::MutOverlapsArgument
        | K::MutOverlapsCallee
        | K::MoveNotPlain
        | K::AnchorsNoDest
        | K::AnchorsNotAscending
        | K::AnchorNotAddress
        | K::OwningCopy
        | K::ScopedEscape
        | K::UseAfterConsume
        | K::ModeJoin
        | K::BorrowEscape
        | K::StaleBorrow
        | K::UseDroppedThrough
        | K::WriteThroughShared
        | K::SharedPayloadWrite => {
            return Err(format!(
                "refused by a check the model does not have: {refusal}"
            ));
        }
    };
    let block = refusal
        .block
        .expect("a refusal of the flow names its block") as usize;
    Ok(if faults.is_empty() {
        Verdict::Derived(block)
    } else {
        Verdict::Faults(block, faults)
    })
}

fn fault_list(faults: &[Fault]) -> String {
    let faults = faults.iter().map(|f| format!(".{}", f.lean()));
    format!("[{}]", faults.collect::<Vec<_>>().join(", "))
}

struct Lowered {
    prog: String,
    rows: String,
    verdict: Verdict,
    /// Why `wf::module` refuses a body `wf::own` accepts.
    beside: Option<String>,
}

/// Emit the fixture for `cases`, each a test's name for a body and the body.
pub(crate) fn prog_fixture(cases: &[(String, Module)]) -> String {
    let mut out = String::from(HEADER);
    let mut statements = Vec::new();
    let mut skipped = Vec::new();
    let mut rejected = Vec::new();
    for (case, module) in cases {
        let lowered = match lower(module) {
            Ok(lowered) => lowered,
            Err(why) => {
                skipped.push(format!("* `{case}`: {why}"));
                continue;
            }
        };
        let name = ident(case);
        let what = match lowered.verdict {
            Verdict::Accepted => "accepted".to_owned(),
            Verdict::Faults(bi, faults) => {
                format!("refused at `b{bi}`, faulting {}", fault_list(faults))
            }
            Verdict::Derived(bi) => format!("refused at `b{bi}`: a view-derived place's drop"),
        };
        let beside = lowered.beside.map_or_else(String::new, |e| {
            format!(" `wf::module` refuses it beside the analysis: {e}")
        });
        writeln!(out, "/-- `{case}`: {what}.{beside} -/").unwrap();
        writeln!(out, "def {name} : Prog where\n{}", lowered.prog).unwrap();
        writeln!(
            out,
            "/-- `solve`'s block start states. -/\ndef {name}.start : Nat → Option AState := table {name} [\n{}  ]\n",
            lowered.rows
        )
        .unwrap();
        match lowered.verdict {
            Verdict::Accepted => {
                writeln!(
                    out,
                    "set_option maxRecDepth 100000 in\ntheorem {name}.accepted : Accepted {name} :=\n  ⟨{name}.start, by decide +kernel⟩\n"
                )
                .unwrap();
                statements.push((format!("{name}.accepted"), format!("Accepted {name}")));
            }
            Verdict::Faults(bi, faults) => {
                refused(&mut out, &mut statements, &name, bi);
                let ks = fault_list(faults);
                writeln!(
                    out,
                    "set_option maxRecDepth 100000 in\ntheorem {name}.rejected : ¬ Accepted {name} :=\n  rejected_of_faults (ks := {ks}) (fuel := {FUEL}) (by decide +kernel)\n"
                )
                .unwrap();
                statements.push((format!("{name}.rejected"), format!("¬ Accepted {name}")));
                rejected.push((case.as_str(), faults));
            }
            Verdict::Derived(bi) => refused(&mut out, &mut statements, &name, bi),
        }
    }
    out.push_str("/-! ## Bodies the model does not decide\n\n");
    for line in &skipped {
        writeln!(out, "{line}").unwrap();
    }
    out.push_str("-/\n\n");
    canaries(&mut out, &mut statements, &rejected);
    out.push_str("/-- Every verdict above, for the axiom audit in `OwnSoundness.lean`. -/\n");
    let (proofs, props): (Vec<_>, Vec<_>) = statements.into_iter().unzip();
    writeln!(
        out,
        "theorem verdicts :\n    {} :=\n  ⟨{}⟩\n\nend Hirsel.CoreIR.Own.Fixture",
        props.join(" ∧\n    "),
        proofs.join(",\n    ")
    )
    .unwrap();
    out
}

/// For each fault, a refused body the machine runs to that fault alone, and the
/// theorem that every fault has one: a fault no body reaches is a rule no test checks.
fn canaries(
    out: &mut String,
    statements: &mut Vec<(String, String)>,
    rejected: &[(&str, &[Fault])],
) {
    out.push_str("/-! ## Each fault, reached alone -/\n\n");
    let mut arms = String::new();
    for fault in Fault::ALL {
        let (case, f) = (fault.canary(), fault.lean());
        assert!(
            rejected
                .iter()
                .any(|&(c, ks)| c == case && ks.contains(&fault)),
            "the canary of .{f}, `{case}`, is no body refused for .{f}"
        );
        let name = ident(case);
        writeln!(
            out,
            "set_option maxRecDepth 100000 in\n/-- `{case}` runs to `.{f}` alone. -/\ntheorem canary.{f} : faults {name} [.{f}] {FUEL} = true := by\n  decide +kernel\n"
        )
        .unwrap();
        writeln!(arms, "  | .{f} => ⟨{name}, reachable_of_faults canary.{f}⟩").unwrap();
    }
    let prop = "∀ f : Fault, ∃ P : Prog, Reachable P (.fault f)";
    writeln!(
        out,
        "/-- Every fault of the machine is reached by a body above. -/\ntheorem every_fault_has_canary : {prop}\n{arms}"
    )
    .unwrap();
    statements.push(("every_fault_has_canary".into(), prop.into()));
}

fn refused(out: &mut String, statements: &mut Vec<(String, String)>, name: &str, bi: usize) {
    let prop = format!("refuses {name} {name}.start {bi} = true");
    writeln!(
        out,
        "set_option maxRecDepth 100000 in\ntheorem {name}.refused : {prop} := by\n  decide +kernel\n"
    )
    .unwrap();
    statements.push((format!("{name}.refused"), prop));
}

/// A Lean name for a case: `test/body` as `«test».«body»`.
fn ident(case: &str) -> String {
    case.split('/')
        .map(|part| format!("«{part}»"))
        .collect::<Vec<_>>()
        .join(".")
}

fn lower(module: &Module) -> Result<Lowered, String> {
    let checked = crate::wf::module(module);
    let test_budget = DecodeBudget::fixture();
    let budget = test_budget.debit();
    let mut layouts = Layouts::new(module, &budget);
    let mut found = None;
    let mut stale_only = Vec::new();
    for function in &module.functions {
        let Some(body) = &function.body else { continue };
        let signature = &module.signatures[function.signature.index()];
        let ats = crate::wf::places::walk(module, body)?;
        // `facts` refusing is a check beside the analysis; the body then has no ledger.
        let mut facts_layouts = Layouts::new(module, &budget);
        let ledger =
            crate::wf::ledger_of(module, signature, body, &ats, &mut facts_layouts, &budget).ok();
        match own::prepare(module, signature, body, &ats, &mut layouts, &budget) {
            Err(e) => return Err(format!("refused before the analysis has tables: {e}")),
            Ok(None) => {}
            Ok(Some(own)) if own.0.tracked.is_empty() => stale_only.push((own, ledger)),
            Ok(Some(own)) if found.is_none() => found = Some((own, ledger)),
            Ok(Some(_)) => return Err("more than one function tracks places".into()),
        }
    }
    // A function only the stale-borrow analysis wants stands beside the one that
    // tracks places; with no such one, it is the body itself.
    if found.is_none() && stale_only.len() == 1 {
        found = stale_only.pop();
    } else if found.is_none() && stale_only.len() > 1 {
        return Err("more than one function checks its borrows".into());
    }
    let Some(((own, width), ledger)) = found else {
        return Err(match checked {
            Ok(()) => "tracks no place, so the analysis checks nothing".into(),
            Err(e) => format!("tracks no place; refused by another check: {e}"),
        });
    };
    let mut start = Vec::new();
    let solved = own.solve(module, width, &budget, &mut start);
    let ledger = ledger.filter(crate::wf::facts::Ledger::any);
    let projection = Projection::new(module, &own, ledger.as_ref())?;
    // `wf.rs` runs the ledger after the flow, so its refusal stands only where the
    // flow accepts.
    let solved = solved.and_then(|()| match &ledger {
        Some(l) => crate::wf::ledger::check(own.b, l, &budget),
        None => Ok(()),
    });
    let verdict = match &solved {
        Ok(()) => Verdict::Accepted,
        Err(Error::Own(refusal)) => verdict(refusal, &projection.refs)?,
        Err(e) => return Err(format!("refused by a check the model does not have: {e}")),
    };
    let beside = match (&solved, checked) {
        (Ok(()), Err(e)) => Some(e),
        _ => None,
    };
    let prog = projection.prog()?;
    let rows = rows(&own, &projection.refs, &start);
    Ok(Lowered {
        prog,
        rows,
        verdict,
        beside,
    })
}

fn rows(own: &Own<'_>, refs: &[Ref], start: &[Option<Vec<u8>>]) -> String {
    let bools = |s: &[u8]| {
        let s = s.iter().map(|&x| (x != 0).to_string()).collect::<Vec<_>>();
        format!("[{}]", s.join(", "))
    };
    let mut out = String::new();
    for now in start {
        let Some(now) = now else {
            out.push_str("    none,\n");
            continue;
        };
        let modes = &own.modes;
        let consumed = (0..modes.mode.len())
            .filter(|&v| {
                modes.mode[v] == Mode::Owned && now[own.consumed + modes.bit[v] as usize] != 0
            })
            .collect::<Vec<_>>();
        let gone = (0..refs.len())
            .filter(|&r| now[refs[r].bit] != 0)
            .collect::<Vec<_>>();
        writeln!(
            out,
            "    some ⟨{:?}, {}, {}, {}, {:?}, {:?}⟩,",
            &now[..own.base],
            bools(&now[own.base..own.stale_base]),
            bools(&now[own.stale_base..own.dest_escaped]),
            bools(&now[own.derived..own.derived + own.tracked.len()]),
            consumed,
            gone,
        )
        .unwrap();
    }
    out
}

/// Lean's `Tgt`: what a consume or `dead` that ends a pointer gives up.
#[derive(Clone, Copy, PartialEq)]
enum Tgt {
    Owner(usize),
    Slot(usize),
}

impl Tgt {
    fn lean(self) -> String {
        match self {
            Self::Owner(v) => format!(".owner {v}"),
            Self::Slot(s) => format!(".slot {s}"),
        }
    }
}

/// A borrow the model has as a pointer: a `pointer` result whose stale bit only its
/// `Define`, a consume and a `dead` write, made into the block an owner holds or into
/// a slot.
struct Ref {
    v: usize,
    /// The state index of its stale bit.
    bit: usize,
    /// What it is made into.
    at: Tgt,
    /// What ends it: the owners whose consume and the slots whose `dead` set its bit,
    /// what it is made into, and each owner an edge gives one of those owners to.
    ends: Vec<Tgt>,
}

/// Where an address's chain of bases begins.
#[derive(Clone, Copy)]
enum Origin {
    Slot(usize),
    Param(usize),
    Nothing,
}

struct Projection<'m, 'o, 'a> {
    m: &'m Module,
    own: &'o Own<'a>,
    b: &'a Body,
    /// Per value: the address it is a `pointer` of.
    pointers: HashMap<usize, AddressId>,
    /// Per value: whether it is a block parameter.
    params: Vec<bool>,
    refs: Vec<Ref>,
    /// What `facts` tells the element ledger, where it tracks a carrier.
    ledger: Option<&'o Ledger>,
}

/// A ledger event as the machine's act (`Model.lean` `Act.hole` .. `Act.guard`).
fn ledger_act(e: &Event) -> String {
    match e {
        Event::Open(p) => format!(".hole {}", place(p)),
        Event::Close(p) => format!(".fill {}", place(p)),
        Event::Walk(p) => format!(".reach {}", place(p)),
        Event::Elem | Event::Seal => ".sealed".into(),
        Event::Strand => ".guard false".into(),
        Event::Guard(ok) => format!(".guard {ok}"),
    }
}

fn place(p: &Pl) -> String {
    format!("⟨{}, {:?}, {}⟩", p.root, p.steps, p.cut)
}

fn places(rows: &[Pl]) -> String {
    let rows = rows.iter().map(place).collect::<Vec<_>>();
    format!("[{}]", rows.join(", "))
}

fn path(p: &Pl) -> String {
    format!("⟨{:?}, {}⟩", p.steps, p.cut)
}

fn same(a: &[Pl], b: &[Pl]) -> bool {
    a.iter().all(|p| b.contains(p)) && b.iter().all(|p| a.contains(p))
}

impl<'m, 'o, 'a> Projection<'m, 'o, 'a> {
    fn new(m: &'m Module, own: &'o Own<'a>, ledger: Option<&'o Ledger>) -> Result<Self, String> {
        let b = own.b;
        let wide = own.tracked.iter().chain(own.n.addrs.iter().flatten());
        if wide.flat_map(|p| &p.steps).any(|&(kind, _, _)| kind > 2) {
            return Err("names byte windows; the model's places overlap by prefix only".into());
        }
        let mut pointers = HashMap::new();
        for inst in &b.insts {
            if let Inst::Pointer { result, address } = *inst {
                pointers.insert(result.index(), address);
            }
        }
        let mut params = vec![false; b.values.len()];
        for block in &b.blocks {
            for v in block.params.get(&b.pools.values).unwrap_or_default() {
                params[v.index()] = true;
            }
        }
        let mut this = Self {
            m,
            own,
            b,
            pointers,
            params,
            refs: Vec::new(),
            ledger,
        };
        this.refs = this.refs();
        Ok(this)
    }

    /// What a `pointer` of `a` is made into: the block the owner at the start of its
    /// chain holds, or the slot, unless the chain reads through a `deref`.
    fn target(&self, a: AddressId) -> Option<Tgt> {
        let mut p = Pl {
            root: 0,
            steps: vec![],
            cut: false,
        };
        if self.walk(a, &mut p) {
            return None;
        }
        match self.b.addresses[a.index()].base {
            AddressBase::Slot(s) => Some(Tgt::Slot(s.index())),
            AddressBase::Address(x) => self.target(x),
            AddressBase::Value(v) => match self.pointers.get(&v.index()) {
                Some(&x) => self.target(x),
                None if self.own.modes.owned(v) => Some(Tgt::Owner(v.index())),
                None => None,
            },
        }
    }

    fn refs(&self) -> Vec<Ref> {
        let gives: Vec<(usize, usize)> = (self.b.edges.iter())
            .flat_map(|edge| ptr_args(self.b, edge))
            .filter(|&(_, p)| self.own.modes.owned(p))
            .map(|(a, p)| (p.index(), a.index()))
            .collect();
        let mut refs = Vec::new();
        for (v, bit, consumers, slots) in self.own.stale.plain() {
            if self.params[v] {
                continue;
            }
            let Some(at) = self.pointers.get(&v).and_then(|&a| self.target(a)) else {
                continue;
            };
            let mut ends: Vec<Tgt> = consumers.into_iter().map(Tgt::Owner).collect();
            ends.extend(slots.into_iter().map(Tgt::Slot));
            if !ends.contains(&at) {
                ends.push(at);
            }
            // A consume of an owner an edge gives a block to ends what the block's
            // earlier owner did (`wfGive`).
            let mut grew = true;
            while grew {
                grew = false;
                for &(to, from) in &gives {
                    if ends.contains(&Tgt::Owner(from)) && !ends.contains(&Tgt::Owner(to)) {
                        ends.push(Tgt::Owner(to));
                        grew = true;
                    }
                }
            }
            refs.push(Ref { v, bit, at, ends });
        }
        refs
    }

    fn ref_of(&self, v: ValueId) -> Option<(usize, &Ref)> {
        self.refs.iter().enumerate().find(|(_, r)| r.v == v.index())
    }

    /// Where `a`'s base chain begins, and the steps from there to `a`'s base.
    fn base_chain(&self, a: AddressId) -> Option<(Origin, Pl)> {
        let empty = Pl {
            root: 0,
            steps: vec![],
            cut: false,
        };
        match self.b.addresses[a.index()].base {
            AddressBase::Slot(s) => Some((Origin::Slot(s.index()), empty)),
            AddressBase::Address(x) => self.chain(x),
            AddressBase::Value(v) => match self.pointers.get(&v.index()) {
                Some(&x) => self.chain(x),
                None if self.params[v.index()] => Some((Origin::Param(v.index()), empty)),
                None => Some((Origin::Nothing, empty)),
            },
        }
    }

    /// `a`'s steps from its base, up to a `deref` (`true`) or all of them.
    fn walk(&self, a: AddressId, p: &mut Pl) -> bool {
        let steps = self.b.addresses[a.index()].steps.get(&self.b.pools.steps);
        steps.unwrap_or_default().iter().any(|s| !step(p, s))
    }

    /// The origin and path of `a` itself, unless it reads through a `deref`.
    fn chain(&self, a: AddressId) -> Option<(Origin, Pl)> {
        let (origin, mut p) = self.base_chain(a)?;
        (!self.walk(a, &mut p)).then_some((origin, p))
    }

    /// The origin and path of what `a`'s `deref` step reads.
    fn deref_chain(&self, a: AddressId) -> Option<(Origin, Pl)> {
        let (origin, mut p) = self.base_chain(a)?;
        self.walk(a, &mut p).then_some((origin, p))
    }

    /// The model's addresses: `a` for address `a`, and `addresses + a` for its `deref` read.
    fn deref(&self, a: usize) -> usize {
        self.b.addresses.len() + a
    }

    fn has_deref(&self, a: usize) -> bool {
        !self.own.n.derefs[a].is_empty() || !self.own.j.derefs[a].is_empty()
    }

    /// The model's `base` and `names` of its address `id`, checked against what the
    /// checker reaches through it.
    fn address(&self, id: usize) -> Result<(Option<(usize, Pl)>, &'o [Pl]), String> {
        let (own, count) = (self.own, self.b.addresses.len());
        let (a, chain, names, reached) = if id < count {
            let a = AddressId(id as u32);
            let reached = if own.routed[id] {
                &own.j.addrs[id]
            } else {
                &own.n.addrs[id]
            };
            (id, self.chain(a), &own.n.addrs[id], reached)
        } else {
            let a = id - count;
            let reached = if own.routed[a] {
                &own.j.derefs[a]
            } else {
                &own.n.derefs[a]
            };
            (
                a,
                self.deref_chain(AddressId(a as u32)),
                &own.n.derefs[a],
                reached,
            )
        };
        let base = match chain {
            Some((Origin::Param(v), p)) => Some((v, p)),
            _ => None,
        };
        let model = match &base {
            Some((v, p)) => match own.joins.iter().position(|&x| x == *v) {
                Some(k) => vec![Pl {
                    root: own.roots + k,
                    steps: p.steps.clone(),
                    cut: p.cut,
                }],
                None => names.clone(),
            },
            None => names.clone(),
        };
        if !same(&model, reached) {
            return Err(format!(
                "address a{a} reaches {} in the checker, {} in the model",
                places(reached),
                places(&model)
            ));
        }
        Ok((base, names))
    }

    /// What an edge argument gives a pointer parameter, checked against what it names.
    fn src(&self, v: ValueId) -> Result<String, String> {
        let names = &self.own.n.vals[v.index()];
        let (src, model) = if self.params[v.index()] {
            (format!(".param {}", v.0), names.clone())
        } else {
            match self.pointers.get(&v.index()).and_then(|&x| self.chain(x)) {
                Some((Origin::Slot(s), p)) => {
                    let at = Pl { root: s, ..p };
                    (format!(".at {}", place(&at)), vec![at])
                }
                Some((Origin::Param(u), p)) => {
                    let under = self.own.n.vals[u].iter().map(|x| {
                        let mut x = x.clone();
                        if !x.cut {
                            x.steps.extend(p.steps.iter().copied());
                            x.cut = p.cut;
                        }
                        x
                    });
                    (format!(".ptr {u} {}", path(&p)), under.collect())
                }
                _ => (".none".to_owned(), vec![]),
            }
        };
        if !same(&model, names) {
            return Err(format!(
                "edge argument v{} names {} in the checker, {} in the model",
                v.0,
                places(names),
                places(&model)
            ));
        }
        Ok(src)
    }

    fn act(&self, act: &Act, out: &mut Vec<String>) -> Result<(), String> {
        match *act {
            Act::Use(a) | Act::Reach(a) => {
                out.push(format!(".use {}", a.0));
                if self.has_deref(a.index()) {
                    out.push(format!(".use {}", self.deref(a.index())));
                }
            }
            Act::ReadPacket(_) => return Err("reads a packet, which the model has not".into()),
            Act::Drop(a) => out.push(format!(".drop {}", a.0)),
            Act::Write(a) | Act::Retag(a, _) | Act::ResultWrite(a) => {
                out.push(format!(".write {}", a.0))
            }
            Act::Invalidate(a) => out.push(format!(".invalidate {}", a.0)),
            Act::CopyToDest(_) => {}
            Act::Begin(s) => out.push(format!(".begin {s}")),
            Act::Dead(s) => out.push(format!(".dead {s}")),
            Act::Flag(f, v) => {
                let v = v.map_or("none", |v| if v { "(some true)" } else { "(some false)" });
                out.push(format!(".flag {f} {v}"));
            }
            Act::Fresh(ri) => out.push(format!(".fresh {ri}")),
            Act::Lend(k, false) => out.push(format!(".lend {k}")),
            Act::Lend(_, true) => return Err("lends through a native pointer result".into()),
            Act::Derive(to, from) => out.push(format!(".derive {} {}", to.0, from.0)),
            Act::Consume(v) => {
                if self.own.modes.mode[v.index()] != Mode::Plain {
                    out.push(format!(".consume {}", v.0));
                }
            }
            Act::Define(v) => {
                if self.own.modes.owned(v) {
                    out.push(format!(".define {}", v.0));
                }
                if let Some((r, x)) = self.ref_of(v) {
                    out.push(format!(".point {r} ({})", x.at.lean()));
                }
            }
            // A use of a consumed owner is no fault of the machine; a walk of a stale
            // pointer is.
            Act::Live(v) => {
                if let Some((r, _)) = self.ref_of(v) {
                    out.push(format!(".live {r}"));
                }
            }
            Act::Escape(_) | Act::MutArg(_) => {}
        }
        Ok(())
    }

    fn edge(&self, e: EdgeId) -> Result<String, String> {
        let edge = &self.b.edges[e.index()];
        let ptrs = ptr_args(self.b, edge);
        let args = ptrs
            .iter()
            .map(|&(a, p)| Ok(format!("({}, {})", p.0, self.src(a)?)))
            .collect::<Result<Vec<_>, String>>()?;
        let gives = ptrs
            .iter()
            .filter(|&&(_, p)| self.own.modes.owned(p))
            .map(|&(a, p)| format!("({}, {})", p.0, a.0))
            .collect::<Vec<_>>();
        Ok(format!(
            "⟨{}, [{}], [{}]⟩",
            edge.target.0,
            args.join(", "),
            gives.join(", ")
        ))
    }

    fn blocks(&self) -> Result<(String, Vec<usize>), String> {
        let (b, own) = (self.b, self.own);
        let mut out = String::new();
        let mut used = Vec::new();
        let mut acts = Vec::new();
        let mut events = Vec::new();
        for (bi, term) in b.terminators.iter().enumerate() {
            out.push_str("    ⟨[\n");
            let first = b.blocks[bi].insts.start as usize;
            for (k, inst) in b.blocks[bi]
                .insts
                .get(&b.insts)
                .unwrap_or_default()
                .iter()
                .enumerate()
            {
                own.acts(self.m, inst, &mut acts);
                let fail = inst.fail(b);
                let mut model = Vec::new();
                for act in &acts {
                    self.act(act, &mut model)?;
                }
                if let Some(l) = self.ledger {
                    ledger::events(b, l, first + k, inst, &mut events);
                    model.extend(events.iter().map(ledger_act));
                }
                if model.is_empty() && fail.is_none() {
                    continue;
                }
                let fail = fail.map_or_else(|| "none".to_owned(), |t| format!("(some {})", t.0));
                let drop = matches!(inst, Inst::Drop { .. });
                writeln!(out, "      ⟨[{}], {fail}, {drop}⟩,", model.join(", ")).unwrap();
            }
            // No element may be dead where the block ends.
            let seal = if self.ledger.is_some() { ".sealed" } else { "" };
            let term = match *term {
                Terminator::Branch { condition, yes, no }
                    if own.flag_of.contains_key(&condition.index()) =>
                {
                    let ri = own.read_idx[&condition.index()];
                    format!(".flagBranch {ri} {} {}", self.edge(yes)?, self.edge(no)?)
                }
                Terminator::Jump(e) => format!(".other [{seal}] [{}]", self.edge(e)?),
                Terminator::Branch { yes, no, .. } => {
                    format!(".other [{seal}] [{}, {}]", self.edge(yes)?, self.edge(no)?)
                }
                Terminator::Switch {
                    arms, otherwise, ..
                } => {
                    let arms = arms.get(&b.pools.arms).unwrap_or_default();
                    let edges = arms
                        .iter()
                        .map(|arm| arm.edge)
                        .chain([otherwise])
                        .map(|e| self.edge(e))
                        .collect::<Result<Vec<_>, String>>()?;
                    format!(".other [{seal}] [{}]", edges.join(", "))
                }
                Terminator::Raise { cause, cleanup } => {
                    let mut pre = Vec::new();
                    pre.extend((!seal.is_empty()).then(|| seal.to_owned()));
                    for a in cause.addresses() {
                        self.act(&Act::Use(a), &mut pre)?;
                    }
                    let edges = cleanup.map_or_else(String::new, |c| format!("⟨{}, [], []⟩", c.0));
                    format!(".other [{}] [{edges}]", pre.join(", "))
                }
                Terminator::Return(_) | Terminator::Propagate | Terminator::Unreachable => {
                    format!(".other [{seal}] []")
                }
            };
            writeln!(out, "    ], {term}⟩,").unwrap();
        }
        for a in 0..b.addresses.len() {
            used.push(a);
            if self.has_deref(a) {
                used.push(self.deref(a));
            }
        }
        Ok((out, used))
    }

    /// The places `covers` may ask `sole` of: each prefix of a slot place an address,
    /// a value or `tracked` names, that is a single-field record.
    fn sole(&self) -> Vec<Pl> {
        let own = self.own;
        let n = &own.n;
        let mut sole: Vec<Pl> = Vec::new();
        let named = n.addrs.iter().chain(&n.derefs).chain(&n.vals).flatten();
        for p in named.chain(&own.tracked) {
            if p.cut || p.root >= own.slots {
                continue;
            }
            for n in 0..=p.steps.len() {
                let q = Pl {
                    root: p.root,
                    steps: p.steps[..n].to_vec(),
                    cut: false,
                };
                let mut field = q.clone();
                field.steps.push((0, 0, 0));
                if !sole.contains(&q) && covers(self.m, self.b, &field, &q) {
                    sole.push(q);
                }
            }
        }
        sole
    }

    fn prog(&self) -> Result<String, String> {
        let (b, own) = (self.b, self.own);
        let mut out = String::new();
        writeln!(
            out,
            "  slots := {}\n  roots := {}\n  views := {:?}\n  joins := {:?}",
            own.slots, own.roots, own.views, own.joins
        )
        .unwrap();
        let under = (0..b.values.len())
            .filter(|&v| self.params[v] && !own.n.vals[v].is_empty())
            .map(|v| format!("    | {v} => {}\n", places(&own.n.vals[v])))
            .collect::<String>();
        let (blocks, used) = self.blocks()?;
        let mut names = String::new();
        let mut bases = String::new();
        for id in used {
            let (base, rows) = self.address(id)?;
            if !rows.is_empty() {
                writeln!(names, "    | {id} => {}", places(rows)).unwrap();
            }
            if let Some((v, p)) = base {
                writeln!(bases, "    | {id} => some ({v}, {})", path(&p)).unwrap();
            }
        }
        let table = |rows: String, empty: &str| {
            if rows.is_empty() {
                format!("fun _ => {empty}")
            } else {
                format!("fun\n{rows}    | _ => {empty}")
            }
        };
        writeln!(out, "  under := {}", table(under, "[]")).unwrap();
        writeln!(out, "  names := {}", table(names, "[]")).unwrap();
        writeln!(out, "  base := {}", table(bases, "none")).unwrap();
        let sole = self.sole();
        if sole.is_empty() {
            out.push_str("  sole := fun _ => false\n");
        } else {
            writeln!(out, "  sole := fun p => {}.contains p", places(&sole)).unwrap();
        }
        writeln!(out, "  tracked := {}", places(&own.tracked)).unwrap();
        let guard = |x: usize| {
            own.guards
                .iter()
                .find(|(_, ps)| ps.contains(&x))
                .map_or_else(|| "none".to_owned(), |(f, _)| format!("(some {f})"))
        };
        let mut cells = Vec::new();
        for x in 0..own.base {
            let cell = if let Some(q) = (0..own.tracked.len()).find(|&q| own.pairs[q].contains(&x))
            {
                format!(".pair {} {}", place(&own.tracked[q]), guard(x))
            } else {
                let (q, &(t, p, _)) = (0..own.tracked.len())
                    .flat_map(|q| own.binds[q].iter().map(move |bind| (q, bind)))
                    .find(|(_, bind)| bind.2 == x)
                    .expect("a state below base is a pairing or a bind state");
                let (q, t) = (&own.tracked[q], &own.tracked[t]);
                format!(".bind {} {} {p} {}", place(q), place(t), guard(x))
            };
            cells.push(cell);
        }
        writeln!(out, "  cells := [{}]", cells.join(",\n    ")).unwrap();
        let mut borrows = Vec::new();
        for (k, dest) in own.borrows.iter().enumerate() {
            let call = own
                .lends
                .iter()
                .find(|&(_, &j)| j == k)
                .map(|(&c, _)| c)
                .unwrap();
            let site = &b.calls[call];
            let sig = &self.m.signatures[site.signature.index()];
            let args = site.args.get(&b.pools.args).unwrap_or_default();
            let mut anchor = Vec::new();
            for n in sig.result_anchors() {
                let Arg::Address(a) = args[usize::from(sig.dest.is_some()) + n as usize] else {
                    unreachable!("checked view anchor")
                };
                anchor.extend(
                    own.n.addrs[a.index()]
                        .iter()
                        .chain(&own.n.derefs[a.index()])
                        .cloned(),
                );
            }
            let dest = dest
                .iter()
                .map(|&q| own.tracked[q].clone())
                .collect::<Vec<_>>();
            borrows.push(format!("⟨{}, {}⟩", places(&dest), places(&anchor)));
        }
        writeln!(out, "  borrows := [{}]", borrows.join(", ")).unwrap();
        let mut reads = vec![0; own.read_idx.len()];
        for (value, &ri) in &own.read_idx {
            reads[ri] = own.flag_of[value];
        }
        writeln!(out, "  reads := {reads:?}\n  blocks := [\n{blocks}  ]").unwrap();
        let modes = &own.modes;
        let of = |m: Mode| {
            (0..modes.mode.len())
                .filter(|&v| modes.mode[v] == m)
                .collect::<Vec<_>>()
        };
        writeln!(
            out,
            "  owned := {:?}\n  nulls := {:?}",
            of(Mode::Owned),
            of(Mode::Null)
        )
        .unwrap();
        if !self.refs.is_empty() {
            let refs = self.refs.iter().map(|r| {
                let ends = r.ends.iter().map(|t| t.lean());
                format!("[{}]", ends.collect::<Vec<_>>().join(", "))
            });
            writeln!(out, "  refs := [{}]", refs.collect::<Vec<_>>().join(", ")).unwrap();
        }
        Ok(out)
    }
}
