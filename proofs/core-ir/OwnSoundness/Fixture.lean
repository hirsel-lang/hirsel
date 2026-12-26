import OwnSoundness.Exec
import OwnSoundness.Sound

/-!
# Block start states and fault witnesses

`Correspondence` uses `Row` to solve for block start states and `table` to pass them to
`validate`. For refusals, `Correspondence` and `ShippingBinding` use `witness` to search
for a run to a fault. The kernel checks the run by replaying it with `exec`.
-/

namespace Hirsel.CoreIR.Own

/-- A body that reaches a fault is not accepted. -/
theorem rejected {P : Prog} {k : Fault} (h : Reachable P (.fault k)) : ¬ Accepted P :=
  fun ha => sound ha k h

/-- A pairing state from its bits: 1 is `ZT`, 2 `ZF`, 4 `DT` and 8 `DF`. -/
def Bits.ofNat (n : Nat) : Bits := ⟨n.testBit 0, n.testBit 1, n.testBit 2, n.testBit 3⟩

/-- A block's start state as `solve` leaves it: `now` below `base`, the borrows in force,
the stale flag reads, each tracked place's view-derived bit, in `tracked` order, the
owners that may be consumed, and the pointers that may be stale. -/
structure Row where
  bits : List Nat
  lend : List Bool
  stale : List Bool
  derived : List Bool
  consumed : List Nat
  gone : List Nat

def Row.state (P : Prog) (r : Row) : AState :=
  ⟨fun x => .ofNat (r.bits.getD x 0), fun k => r.lend.getD k false,
    fun ri => r.stale.getD ri false,
    fun q => match P.tracked.findIdx? (· == q) with
      | some i => r.derived.getD i false
      | none => false,
    fun v => r.consumed.contains v, fun x => r.gone.contains x, none⟩

/-- `solve`'s start states; `none` for a block it does not reach. -/
def table (P : Prog) (rows : List (Option Row)) : Nat → Option AState := fun b =>
  (rows.getD b none).map (Row.state P)

/-- The moves that may change `c`: the instruction and its failure edge, or the
terminator's edges, or at an exit its acts. -/
def moves (P : Prog) : Cfg → List Move
  | .run b pc _ =>
    match P.blocks[b]? with
    | none => []
    | some blk =>
      match blk.insts[pc]? with
      | some i => if i.fail.isSome then [.next, .fail] else [.next]
      | none =>
        match blk.term with
        | .flagBranch .. => [.next]
        | .other pre [] => if pre.isEmpty then [] else [.next]
        | .other _ es => (List.range es.length).map .edge
  | _ => []

/-- A run of at most `d` moves from `c` to a fault in `ks`. -/
def search (P : Prog) (wr : Bool) (ks : List Fault) : Nat → Cfg → Option (List Move)
  | 0, _ => none
  | d + 1, c => (moves P c).findSome? fun m =>
    let c' := execMove P wr m c
    match c'.faultOf with
    | some k => if ks.contains k then some [m] else none
    | none => (search P wr ks d c').map (m :: ·)

/-- The shortest run from entry, of at most `fuel` moves, to a fault in `ks`, with each
flag holding `false` and then `true`. -/
def witness (P : Prog) (ks : List Fault) (fuel : Nat) : Option (Bool × List Move) :=
  [false, true].findSome? fun wr => (List.range fuel).findSome? fun d =>
    (search P wr ks (d + 1) (.run 0 0 (Store.entry P wr))).map (wr, ·)

/-- `witness` found a run, and `exec` along it faults with one of `ks`. -/
def faults (P : Prog) (ks : List Fault) (fuel : Nat) : Bool :=
  match witness P ks fuel with
  | some (wr, ms) =>
    match (exec P wr ms (.run 0 0 (Store.entry P wr))).faultOf with
    | some k => ks.contains k
    | none => false
  | none => false

theorem rejected_of_faults {P : Prog} {ks : List Fault} {fuel : Nat}
    (h : faults P ks fuel = true) : ¬ Accepted P := by
  unfold faults at h
  split at h
  · rename_i wr ms _
    split at h
    · rename_i k hk
      exact rejected (reach_of_exec wr ms hk)
    · cases h
  · cases h

/-- A body `faults` runs to the one fault `k` reaches `k`. -/
theorem reachable_of_faults {P : Prog} {k : Fault} {fuel : Nat}
    (h : faults P [k] fuel = true) : Reachable P (.fault k) := by
  unfold faults at h
  split at h
  · rename_i wr ms _
    split at h
    · rename_i k' hk
      have hk' : k' = k := by simpa using h
      subst hk'
      exact reach_of_exec wr ms hk
    · cases h
  · cases h

end Hirsel.CoreIR.Own
