import FleetMoveVeil
open Veil FleetMoveVeil

set_option warningAsError true

noncomputable section
open Classical

namespace FleetRegister

abbrev A := Bool × UInt64
abbrev C := ClaimClass_IndT
abbrev V := FleetMoveVeil.State (FieldAbstractType UInt64 Nat UInt64 A C)
abbrev T := Theory UInt64 Nat UInt64 A C
abbrev L := Label UInt64 Nat UInt64 A C
scoped instance : TotalOrder Nat := total_order_by_inj_on_nat id (fun _ _ h => h)
-- The initializer leaves the incumbent at the default node.
scoped instance : Inhabited UInt64 := ⟨1⟩
abbrev F := FieldAbstractType UInt64 Nat UInt64 A C

section
local instance : DecidableEq UInt64 := Classical.typeDecidableEq _
local instance : DecidableEq Nat := Classical.typeDecidableEq _
local instance : DecidableEq A := Classical.typeDecidableEq _
local instance : DecidableEq C := Classical.typeDecidableEq _

abbrev sys := relationalTransitionSystem UInt64 Nat UInt64 A C
def th : T := ⟨0, 1, (false, 0), fun e f => decide (f = e + 1)⟩

abbrev inv := Invariants T V UInt64 Nat UInt64 A C F
abbrev safe := Safeties T V UInt64 Nat UInt64 A C F
abbrev assm := Assumptions T UInt64 Nat UInt64 A C

theorem laws : sys.assumptions th := by
  simp only [sys, invSimp, actSimp, th, TotalOrder.le, id, decide_eq_true_eq]
  exact ⟨fun _ => by omega, fun _ _ _ => by omega, fun _ _ _ _ => by omega,
    fun _ _ _ _ => by omega, fun _ _ _ _ => by omega⟩

theorem vc {m : Mode} {act : VeilM m T V Unit} {pre post : T → V → Prop} {v w : V}
    (proof : act.meetsSpecificationIfSuccessfulAssuming assm pre post)
    (prior : pre th v) (step : act.toTransitionDerived th v w) : post th w := by
  unfold VeilM.meetsSpecificationIfSuccessfulAssuming at proof
  rw [← Transition.meetsSpecificationIfSuccessful_eq, VeilM.toTransitionDerived_sound] at proof
  exact proof th v w ⟨laws, prior⟩ step

-- Each generated proof covers one action and one conjunct of Invariants.
open Lean in
macro "preserve " act:ident "(" args:ident* ")" prior:ident step:ident : term => do
  let clauses := #[`OriginEpochMatchesHead, `UniqueHolderPerEpoch, `FreshHoldersNeverRepeat,
    `RuleF1SharedExpect, `PermitWinnerAuthorized, `OriginLineagePreserved,
    `PredecessorConsumedAtMostOnce, `WriterIsAuthorizedTarget, `UnsettledWriter,
    `CurrentContinueAtWriter, `inv_head_is_winner, `inv_winners_le_head_and_used,
    `inv_inflight_used_and_auth, `inv_inflight_fresh_holders, `inv_inflight_distinct_holders,
    `inv_consumed_lt_head, `inv_permit_attempt_used, `inv_authorized_used,
    `inv_authorized_target_unique, `inv_open_authorized, `inv_inflight_expect_installed,
    `inv_current_permit_open]
  let proofs ← clauses.mapM fun clause => do
    let name := mkIdent (`FleetMoveVeil ++ Name.mkSimple s!"{act.getId}_{clause}")
    `(vc ($name T V UInt64 Nat UInt64 A C F $args*) $prior $step)
  `(⟨$proofs,*⟩)

set_option maxHeartbeats 1500000 in
theorem preserve_all {v w : V} (prior : inv th v) (next : sys.next th v w) : inv th w := by
  obtain ⟨l, step⟩ := next
  cases l with
  | authPrimary n a h => exact preserve authPrimary (n a h) prior step
  | authRecovery n b e j t a h => exact preserve authRecovery (n b e j t a h) prior step
  | spawnContinue a h => exact preserve spawnContinue (a h) prior step
  | execCasWon a e j c h n f => exact preserve execCasWon (a e j c h n f) prior step
  | execCasSuperseded a e j c h n => exact preserve execCasSuperseded (a e j c h n) prior step
  | readSettleWon a e j n => exact preserve readSettleWon (a e j n) prior step
  | readSettleDead => exact preserve readSettleDead () prior step

def genesis : V :=
  ⟨0, 1, 0, (false, 0), .ccAdopt, 0, (false, 0), 1, 1,
    fun x => decide (x = (1 : UInt64)), fun x => decide (x = (false, (0 : UInt64))),
    fun e h => decide (e = (0 : Nat) ∧ h = (1 : UInt64)), fun _ _ _ _ => false,
    fun _ _ _ _ => false, fun _ _ _ _ _ _ => false, fun _ _ => false⟩

theorem init : sys.init th genesis := by
  simp only [sys, nextSimp]
  rfl

theorem init_inv : inv th genesis := by
  simp only [inv, invSimp, nextSimp]
  simp [genesis, th, TotalOrder.le, ClaimClass_EnumClass.ccPermit, getFrom]
  grind

theorem veil_inv {v : V} (r : sys.reachable th v) : inv th v := by
  induction r with
  | init v _ start =>
    have base := init
    simp only [sys, nextSimp] at start base
    rw [← start, base]
    exact init_inv
  | step _ _ _ step ih => exact preserve_all ih step

theorem fencing {v : V} (h : inv th v) : safe th v := by
  obtain ⟨origin, unique, fresh, shared, winner, lineage, consumed, target, lag, current, _⟩ := h
  exact ⟨origin, unique, fresh, shared, winner, lineage, consumed, target, lag, current⟩

end
end FleetRegister
