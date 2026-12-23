import OwnSoundness.Fixture
import OwnSoundness.UnitTransfer

/-!
# Shipping compiler ownership correspondence

Maps the shipping Hirsel compiler's pre-lowering ownership checks
(`compiler/hirsel-compiler/check_moves.hirsel`, `check_freeze.hirsel`),
lowering and cleanup (`lower_drop.hirsel`, `lower_resource.hirsel`,
`lower_match.hirsel`), and checked-body evidence export (`evidence.hirsel`)
to `OwnSoundness` across five explicit slices:

1. **Joins and moves** (`Join`): `check_moves.hirsel`'s `LIVE`/`MOVED`/`MAYBE`
   three-state merge (`join`, `available`, `used`) and `lower_drop.hirsel`'s
   slot-zeroing on move (`take_place`, `zero_part`).
2. **Anchor rewrites and view holds** (`Anchor`): `check_freeze.hirsel`'s
   `Held`/`touch`/`released` and `check_moves.hirsel`'s `view_parameter`
   against `Model.lean`'s `Borrow`, `.lend`, `.write`, `.drop` (OWN-20, R3).
3. **Finalization and failing paths** (`FailPath`): `lower_drop.hirsel`'s
   `pop_hold`/`drop_leaving` and `lower_resource.hirsel`'s `drop_resource`
   failure-edge cleanup chains.
4. **Checked-body and revision binding** (`CheckedBinding`): cryptographic
   anchoring of exported `hirsel.evidence.v2` to `sources_sha256`,
   `body_sha256`, `code_sha256`, `image_sha256`, `producer_sha256`, and
   `member.revision`.
5. **Unit transfers** (`Transfer`): one exact sequence row crossing through a
   connection or helper, conditional on the allocator contract. The runtime
   must establish provenance and rule out views and provider operations.

What remains outside these mechanized theorems is documented in `README.md`.
-/

namespace Hirsel.CoreIR.Own.ShippingBinding

/-! ## 1. Joins and moves (`check_moves.hirsel` + `lower_drop.hirsel`) -/

/-- Exact three-state move lattice of `check_moves.hirsel` (`LIVE`, `MOVED`, `MAYBE`). -/
inductive FlowState where
  | live
  | moved
  | maybe
deriving DecidableEq, Repr

/-- Exact merge rule of `check_moves.hirsel` `join`. -/
def joinState (a b : FlowState) : FlowState :=
  if a == b then a else .maybe

inductive BranchOp where
  | keep
  | move
  | drop
  | moveThenRefill
deriving DecidableEq, Repr

inductive AfterOp where
  | exit
  | read
  | move
  | drop
  | refillThenRead
deriving DecidableEq, Repr

inductive JoinEvent where
  | create
  | read
  | moved
  | finalize
deriving DecidableEq, Repr

def branchState : BranchOp → FlowState
  | .keep | .moveThenRefill => .live
  | .move | .drop => .moved

def branchEvents : BranchOp → List JoinEvent
  | .keep => [.create]
  | .move => [.create, .moved, .finalize]
  | .drop => [.create, .finalize]
  | .moveThenRefill => [.create, .moved, .finalize, .create]

def afterEvents (st : FlowState) : AfterOp → List JoinEvent
  | .exit => if st == .live then [.finalize] else []
  | .read => [.read, .finalize]
  | .move => [.moved, .finalize]
  | .drop => [.finalize]
  | .refillThenRead =>
    (if st == .live then [.finalize] else []) ++ [.create, .read, .finalize]

/-- Decision of `check_moves.hirsel` (`join` + `available` + `used`) on a
branch-then-join program, together with the per-branch lifecycle traces when accepted. -/
def checkJoin (t e : BranchOp) (a : AfterOp) :
    Except Fault (List JoinEvent × List JoinEvent) :=
  let merged := joinState (branchState t) (branchState e)
  match a with
  | .exit =>
    .ok (branchEvents t ++ afterEvents (branchState t) .exit,
         branchEvents e ++ afterEvents (branchState e) .exit)
  | .refillThenRead =>
    .ok (branchEvents t ++ afterEvents (branchState t) .refillThenRead,
         branchEvents e ++ afterEvents (branchState e) .refillThenRead)
  | .read =>
    if merged == .live then
      .ok (branchEvents t ++ afterEvents (branchState t) .read,
           branchEvents e ++ afterEvents (branchState e) .read)
    else
      .error .useAfterDrop
  | .move | .drop =>
    if merged == .live then
      .ok (branchEvents t ++ afterEvents (branchState t) a,
           branchEvents e ++ afterEvents (branchState e) a)
    else
      .error .doubleDrop

private def branchActs : BranchOp → List Act
  | .keep => []
  | .move | .drop => [.drop 0]
  | .moveThenRefill => [.drop 0, .write 0]

private def afterActs : AfterOp → List Act
  | .exit => []
  | .read => [.use 0]
  | .move | .drop => [.drop 0]
  | .refillThenRead => [.write 0, .use 0]

private def p0 : Pl := ⟨0, [], false⟩
private def p1 : Pl := ⟨1, [], false⟩

/-- Four-block CFG modelling `if cond { t } else { e }; a` over one owning slot `0`. -/
def joinProg (t e : BranchOp) (a : AfterOp) : Prog where
  slots := 1
  roots := 1
  views := []
  joins := []
  under := fun _ => []
  names := fun _ => [p0]
  base := fun _ => none
  sole := fun _ => false
  tracked := [p0]
  cells := [.pair p0 none]
  borrows := []
  reads := []
  blocks := [
    ⟨[], .other [] [⟨1, [], []⟩, ⟨2, [], []⟩]⟩,
    ⟨[⟨branchActs t, none, false⟩], .other [] [⟨3, [], []⟩]⟩,
    ⟨[⟨branchActs e, none, false⟩], .other [] [⟨3, [], []⟩]⟩,
    ⟨[], .other (afterActs a) []⟩
  ]
  owned := []
  nulls := []

private def flowBits : FlowState → Bits
  | .live => Bits.Z
  | .moved => ⟨false, false, true, true⟩
  | .maybe => ⟨true, true, true, true⟩

private def joinStart (t e : BranchOp) : Nat → Option AState
  | 0 | 1 | 2 => some AState.init
  | 3 => some { AState.init with bits := fun _ => flowBits (joinState (branchState t) (branchState e)) }
  | _ => none

private theorem join_accepted_aux :
    ∀ t e a,
      match checkJoin t e a with
      | .ok (evT, evE) =>
        validate (joinProg t e a) (joinStart t e) = true ∧
        evT.count .finalize = evT.count .create ∧
        evE.count .finalize = evE.count .create
      | .error k =>
        faults (joinProg t e a) [k] 6 = true := by
  intro t e a
  cases t <;> cases e <;> cases a <;>
    (dsimp only [checkJoin, joinState, branchState, branchEvents, afterEvents];
     first | exact ⟨rfl, rfl, rfl⟩ | exact rfl)

theorem join_accepted_sound {t e : BranchOp} {a : AfterOp} {evT evE : List JoinEvent}
    (h : checkJoin t e a = .ok (evT, evE)) :
    Accepted (joinProg t e a) ∧
    evT.count .finalize = evT.count .create ∧
    evE.count .finalize = evE.count .create := by
  have haux := join_accepted_aux t e a
  rw [h] at haux
  exact ⟨⟨joinStart t e, haux.1⟩, haux.2.1, haux.2.2⟩

theorem join_refused_faults {t e : BranchOp} {a : AfterOp} {k : Fault}
    (h : checkJoin t e a = .error k) :
    Reachable (joinProg t e a) (.fault k) ∧ ¬ Accepted (joinProg t e a) := by
  have haux := join_accepted_aux t e a
  rw [h] at haux
  exact ⟨reachable_of_faults haux, rejected_of_faults haux⟩

/-! ## 1b. Pointer joins (`match` returning a borrowed/joined place across arms) -/

inductive PtrJoinCase where
  | bothLiveRead
  | bothLiveDrop
  | dropUnchosenReadJoined
  | leftDroppedRead
  | leftDroppedDrop
deriving DecidableEq, Repr

def ptrJoinVerdict : PtrJoinCase → Except Fault Unit
  | .bothLiveRead => .ok ()
  | .bothLiveDrop => .ok ()
  | .dropUnchosenReadJoined => .ok ()
  | .leftDroppedRead => .error .useAfterDrop
  | .leftDroppedDrop => .error .doubleDrop

private def j0 : Pl := ⟨2, [], false⟩

/-- Four-block CFG with a real join parameter (`joins := [0]`) bound to slot `0` on
edge 1 and slot `1` on edge 2, with address `2` dereferencing the joined parameter. -/
def ptrJoinProg (c : PtrJoinCase) : Prog where
  slots := 2
  roots := 2
  views := []
  joins := [0]
  under := fun v => if v == 0 then [p0, p1] else []
  names := fun a =>
    if a == 0 then [p0]
    else if a == 1 then [p1]
    else [p0, p1]
  base := fun a => if a == 2 then some (0, ⟨[], false⟩) else none
  sole := fun _ => false
  tracked := [p0, p1, j0]
  cells := [.pair p0 none, .pair p1 none, .pair j0 none,
    .bind p0 j0 0 none, .bind p1 j0 1 none]
  borrows := []
  reads := []
  blocks := match c with
    | .bothLiveRead =>
      [⟨[], .other [] [⟨1, [], []⟩, ⟨2, [], []⟩]⟩,
       ⟨[], .other [] [⟨3, [(0, .at p0)], []⟩]⟩,
       ⟨[], .other [] [⟨3, [(0, .at p1)], []⟩]⟩,
       ⟨[], .other [.use 2] []⟩]
    | .bothLiveDrop =>
      [⟨[], .other [] [⟨1, [], []⟩, ⟨2, [], []⟩]⟩,
       ⟨[], .other [] [⟨3, [(0, .at p0)], []⟩]⟩,
       ⟨[], .other [] [⟨3, [(0, .at p1)], []⟩]⟩,
       ⟨[], .other [.drop 2] []⟩]
    | .dropUnchosenReadJoined =>
      [⟨[], .other [] [⟨1, [], []⟩, ⟨2, [], []⟩]⟩,
       ⟨[⟨[.drop 1], none, false⟩], .other [] [⟨3, [(0, .at p0)], []⟩]⟩,
       ⟨[⟨[.drop 0], none, false⟩], .other [] [⟨3, [(0, .at p1)], []⟩]⟩,
       ⟨[], .other [.use 2] []⟩]
    | .leftDroppedRead =>
      [⟨[], .other [] [⟨1, [], []⟩, ⟨2, [], []⟩]⟩,
       ⟨[⟨[.drop 0], none, false⟩], .other [] [⟨3, [(0, .at p0)], []⟩]⟩,
       ⟨[], .other [] [⟨3, [(0, .at p1)], []⟩]⟩,
       ⟨[], .other [.use 2] []⟩]
    | .leftDroppedDrop =>
      [⟨[], .other [] [⟨1, [], []⟩, ⟨2, [], []⟩]⟩,
       ⟨[⟨[.drop 0], none, false⟩], .other [] [⟨3, [(0, .at p0)], []⟩]⟩,
       ⟨[], .other [] [⟨3, [(0, .at p1)], []⟩]⟩,
       ⟨[], .other [.drop 2] []⟩]
  owned := []
  nulls := []

private def ptrJoinStart (c : PtrJoinCase) : Nat → Option AState
  | 0 | 1 | 2 => some AState.init
  | 3 => some { AState.init with
      bits := fun x =>
        match c, x with
        | .dropUnchosenReadJoined, 0 => ⟨true, true, true, true⟩
        | .dropUnchosenReadJoined, 1 => ⟨true, true, true, true⟩
        | _, 3 => ⟨true, true, true, true⟩
        | _, 4 => ⟨true, true, true, true⟩
        | _, _ => Bits.Z }
  | _ => none

private theorem ptr_join_aux :
    ∀ c,
      match ptrJoinVerdict c with
      | .ok () => validate (ptrJoinProg c) (ptrJoinStart c) = true
      | .error k => faults (ptrJoinProg c) [k] 6 = true := by
  intro c
  cases c <;> (dsimp only [ptrJoinVerdict]; exact rfl)

theorem ptr_join_accepted_sound {c : PtrJoinCase} (h : ptrJoinVerdict c = .ok ()) :
    Accepted (ptrJoinProg c) := by
  have haux := ptr_join_aux c
  rw [h] at haux
  exact ⟨ptrJoinStart c, haux⟩

theorem ptr_join_refused_faults {c : PtrJoinCase} {k : Fault} (h : ptrJoinVerdict c = .error k) :
    Reachable (ptrJoinProg c) (.fault k) ∧ ¬ Accepted (ptrJoinProg c) := by
  have haux := ptr_join_aux c
  rw [h] at haux
  exact ⟨reachable_of_faults haux, rejected_of_faults haux⟩

/-! ## 2. Anchor rewrites and view holds (`check_freeze.hirsel` + `check_moves.hirsel`) -/

inductive AnchorCase where
  | readAnchorWhileViewed
  | rewriteAfterLastRead
  | rewriteAnchorAfterViewEnds
  | rewriteAnchorWhileViewed
  | moveAnchorWhileViewed
  | dropViewAfterAnchorRewrite
  | dropViewParam
deriving DecidableEq, Repr

/-- Expected verdict of `check_freeze.hirsel` (`check_loans`/`released`, OWN-10, OWN-20)
and `check_moves.hirsel` (`view_parameter`, R3) on each anchor case. -/
def anchorVerdict : AnchorCase → Except Fault Unit
  | .readAnchorWhileViewed => .ok ()
  | .rewriteAfterLastRead => .ok ()
  | .rewriteAnchorAfterViewEnds => .ok ()
  | .rewriteAnchorWhileViewed => .error .danglingView
  | .moveAnchorWhileViewed => .error .danglingView
  | .dropViewAfterAnchorRewrite => .error .danglingView
  | .dropViewParam => .error .viewDrop

/-- Lowered CoreIR model program for each anchor / view-hold case.
Slot `0` is the anchor; slot `1` is the view destination (`Borrow.dest := [p1]`,
`Borrow.anchor := [p0]`), except `dropViewParam` where root `0` is a `view` parameter. -/
def anchorProg : AnchorCase → Prog
  | .dropViewParam =>
    { slots := 0
      roots := 1
      views := [true]
      joins := []
      under := fun _ => [p0]
      names := fun _ => [p0]
      base := fun _ => some (0, ⟨[], false⟩)
      sole := fun _ => false
      tracked := [p0]
      cells := [.pair p0 none]
      borrows := []
      reads := []
      blocks := [⟨[], .other [.drop 0] []⟩]
      owned := []
      nulls := [] }
  | c =>
    let acts : List Act := match c with
      | .readAnchorWhileViewed => [.lend 0, .use 0, .use 1]
      | .rewriteAfterLastRead => [.lend 0, .use 1, .write 0, .use 0]
      | .rewriteAnchorAfterViewEnds => [.lend 0, .write 1, .write 0, .use 1]
      | .rewriteAnchorWhileViewed => [.lend 0, .write 0, .use 1]
      | .moveAnchorWhileViewed => [.lend 0, .drop 0, .use 1]
      | .dropViewAfterAnchorRewrite => [.lend 0, .write 0, .drop 1]
      | .dropViewParam => [.drop 0]
    { slots := 2
      roots := 2
      views := []
      joins := []
      under := fun _ => []
      names := fun a => if a == 0 then [p0] else [p1]
      base := fun _ => none
      sole := fun _ => false
      tracked := [p0, p1]
      cells := [.pair p0 none, .pair p1 none]
      borrows := [⟨[p1], [p0]⟩]
      reads := []
      blocks := [⟨[], .other acts []⟩]
      owned := []
      nulls := [] }

private theorem anchor_aux :
    ∀ c,
      match anchorVerdict c with
      | .ok () => validate (anchorProg c) (fun _ => some AState.init) = true
      | .error k => faults (anchorProg c) [k] 4 = true := by
  intro c
  cases c <;> (dsimp only [anchorVerdict]; exact rfl)

theorem anchor_accepted_sound {c : AnchorCase} (h : anchorVerdict c = .ok ()) :
    Accepted (anchorProg c) := by
  have haux := anchor_aux c
  rw [h] at haux
  exact ⟨fun _ => some AState.init, haux⟩

theorem anchor_refused_faults {c : AnchorCase} {k : Fault} (h : anchorVerdict c = .error k) :
    Reachable (anchorProg c) (.fault k) ∧ ¬ Accepted (anchorProg c) := by
  have haux := anchor_aux c
  rw [h] at haux
  exact ⟨reachable_of_faults haux, rejected_of_faults haux⟩

/-! ## 3. Finalization and failing paths (`lower_drop.hirsel` + `lower_resource.hirsel`) -/

inductive FailCase where
  | liveThenFallible
  | movedBeforeFallible
  | dropFailsWithCleanup
  | doubleDropOnFail
  | useAfterDropOnFail
  | dropFailsAndRedrops
deriving DecidableEq, Repr

inductive FailEvent where
  | read
  | moved
  | finalize
  | failed
  | returned
deriving DecidableEq, Repr

/-- Expected verdict and normal/failure lifecycle traces for each failing-path case. -/
def failVerdict : FailCase → Except Fault (List FailEvent × List FailEvent)
  | .liveThenFallible =>
    .ok ([.read, .finalize, .returned], [.read, .finalize, .failed])
  | .movedBeforeFallible =>
    .ok ([.moved, .finalize, .returned], [.moved, .finalize, .failed])
  | .dropFailsWithCleanup =>
    .ok ([.finalize, .returned], [.finalize, .failed])
  | .doubleDropOnFail => .error .doubleDrop
  | .useAfterDropOnFail => .error .useAfterDrop
  | .dropFailsAndRedrops => .error .doubleDrop

/-- Two-block CFG modelling `pop_hold`/`drop_leaving`/`drop_resource` cleanup:
block `0` runs the body with a fallible instruction targeting cleanup block `1`. -/
def failProg (c : FailCase) : Prog where
  slots := 1
  roots := 1
  views := []
  joins := []
  under := fun _ => []
  names := fun _ => [p0]
  base := fun _ => none
  sole := fun _ => false
  tracked := [p0]
  cells := [.pair p0 none]
  borrows := []
  reads := []
  blocks := match c with
    | .liveThenFallible =>
      [⟨[⟨[.use 0], some 1, false⟩], .other [.drop 0] []⟩,
       ⟨[], .other [.drop 0] []⟩]
    | .movedBeforeFallible =>
      [⟨[⟨[.drop 0], none, false⟩, ⟨[], some 1, false⟩], .other [] []⟩,
       ⟨[], .other [] []⟩]
    | .dropFailsWithCleanup =>
      [⟨[⟨[.drop 0], some 1, true⟩], .other [] []⟩,
       ⟨[], .other [] []⟩]
    | .doubleDropOnFail =>
      [⟨[⟨[.drop 0], none, false⟩, ⟨[], some 1, false⟩], .other [] []⟩,
       ⟨[], .other [.drop 0] []⟩]
    | .useAfterDropOnFail =>
      [⟨[⟨[.drop 0], none, false⟩, ⟨[], some 1, false⟩], .other [] []⟩,
       ⟨[], .other [.use 0] []⟩]
    | .dropFailsAndRedrops =>
      [⟨[⟨[.drop 0], some 1, true⟩], .other [] []⟩,
       ⟨[], .other [.drop 0] []⟩]
  owned := []
  nulls := []

private def failStart (c : FailCase) : Nat → Option AState
  | 0 => some AState.init
  | 1 => match c with
    | .liveThenFallible => some AState.init
    | _ => some { AState.init with bits := fun _ => ⟨false, false, true, true⟩ }
  | _ => none

private theorem fail_aux :
    ∀ c,
      match failVerdict c with
      | .ok (evOk, evFail) =>
        validate (failProg c) (failStart c) = true ∧
        evOk.count .finalize = 1 ∧
        evFail.count .finalize = 1
      | .error k =>
        faults (failProg c) [k] 6 = true := by
  intro c
  cases c <;> (dsimp only [failVerdict]; first | exact ⟨rfl, rfl, rfl⟩ | exact rfl)

theorem fail_path_accepted_sound {c : FailCase} {evOk evFail : List FailEvent}
    (h : failVerdict c = .ok (evOk, evFail)) :
    Accepted (failProg c) ∧ evOk.count .finalize = 1 ∧ evFail.count .finalize = 1 := by
  have haux := fail_aux c
  rw [h] at haux
  exact ⟨⟨failStart c, haux.1⟩, haux.2.1, haux.2.2⟩

theorem fail_path_refused_faults {c : FailCase} {k : Fault} (h : failVerdict c = .error k) :
    Reachable (failProg c) (.fault k) ∧ ¬ Accepted (failProg c) := by
  have haux := fail_aux c
  rw [h] at haux
  exact ⟨reachable_of_faults haux, rejected_of_faults haux⟩

/-! ## 4. Checked-body and revision binding (`evidence.hirsel`) -/

private def isLowerHexChar (c : Char) : Bool :=
  ('0' ≤ c && c ≤ '9') || ('a' ≤ c && c ≤ 'f')

/-- A 64-character lowercase hexadecimal SHA-256 digest. -/
def isHex64 (s : String) : Bool :=
  s.length == 64 && s.toList.all isLowerHexChar

/-- Anchors an ownership correspondence claim to the exact checked body, placed
machine code, standalone ELF image, source snapshot, compiler executable, and
session member revision emitted by `compiler/hirsel-compiler/evidence.hirsel`. -/
structure CheckedBinding where
  selector : String
  sourcesSha256 : String
  bodySha256 : String
  codeSha256 : String
  imageSha256 : String
  producerSha256 : String
  memberRevision : Nat
deriving DecidableEq, Repr

def CheckedBinding.wellFormed (b : CheckedBinding) : Bool :=
  !b.selector.isEmpty &&
  isHex64 b.sourcesSha256 &&
  isHex64 b.bodySha256 &&
  isHex64 b.codeSha256 &&
  isHex64 b.imageSha256 &&
  isHex64 b.producerSha256

def CheckedBinding.matches (expected actual : CheckedBinding) : Bool :=
  expected.wellFormed && decide (expected = actual)

theorem binding_matches_iff (expected actual : CheckedBinding) :
    expected.matches actual = true ↔ expected.wellFormed = true ∧ expected = actual := by
  simp [CheckedBinding.matches]

theorem binding_rejects_unanchored (expected actual : CheckedBinding)
    (h : expected.wellFormed = false) :
    expected.matches actual = false := by
  simp [CheckedBinding.matches, h]

theorem binding_rejects_stale_body (expected actual : CheckedBinding)
    (h : actual.bodySha256 ≠ expected.bodySha256) :
    expected.matches actual = false := by
  unfold CheckedBinding.matches
  have hne : expected ≠ actual := fun heq => h (by rw [heq])
  simp [hne]

theorem binding_rejects_stale_sources (expected actual : CheckedBinding)
    (h : actual.sourcesSha256 ≠ expected.sourcesSha256) :
    expected.matches actual = false := by
  unfold CheckedBinding.matches
  have hne : expected ≠ actual := fun heq => h (by rw [heq])
  simp [hne]

theorem binding_rejects_stale_code (expected actual : CheckedBinding)
    (h : actual.codeSha256 ≠ expected.codeSha256) :
    expected.matches actual = false := by
  unfold CheckedBinding.matches
  have hne : expected ≠ actual := fun heq => h (by rw [heq])
  simp [hne]

theorem binding_rejects_stale_image (expected actual : CheckedBinding)
    (h : actual.imageSha256 ≠ expected.imageSha256) :
    expected.matches actual = false := by
  unfold CheckedBinding.matches
  have hne : expected ≠ actual := fun heq => h (by rw [heq])
  simp [hne]

theorem binding_rejects_stale_producer (expected actual : CheckedBinding)
    (h : actual.producerSha256 ≠ expected.producerSha256) :
    expected.matches actual = false := by
  unfold CheckedBinding.matches
  have hne : expected ≠ actual := fun heq => h (by rw [heq])
  simp [hne]

theorem binding_rejects_stale_revision (expected actual : CheckedBinding)
    (h : actual.memberRevision ≠ expected.memberRevision) :
    expected.matches actual = false := by
  unfold CheckedBinding.matches
  have hne : expected ≠ actual := fun heq => h (by rw [heq])
  simp [hne]

namespace Transfer

/-- At the packing boundary the input is the unique unconsumed CoreIR owner.
Heap uniqueness covers other owning places. External accesses and storage
lifetime are separate obligations of the runtime. -/
theorem reuse_from_heap {P : Prog} {σ : Store} {st : AState} {u : Nat}
    {e : Entry} {s : State} {a : Allocator}
    (heap : Heap P σ st) (owner : u ∈ P.owned) (live : st.consumed u = false)
    (cap : σ.val u = .cap e.block.base) (life : AllocatorLifetime a e.block)
    (h : Reached e s) (active : s.discards = []) :
    σ.heap s.block.base = true ∧
    (∀ v ∈ P.owned, st.consumed v = false → σ.val v = .cap s.block.base → v = u) ∧
    a.independentBase s.block ∧ a.compatibleLayout s.block ∧
    a.noOutstandingAccess s.block ∧
    (∀ worker, a.inspect s.block worker s.discards = some s.block) := by
  rw [(exact_storage h).1, active]
  refine ⟨?_, ?_, life.ordinary, life.aligned, life.exclusive, life.survivesSenderExit⟩
  · rcases heap.live u owner live with null | ⟨b, hb, allocated⟩
    · simp [cap] at null
    · rw [cap] at hb
      exact (Val.cap.inj hb).symm ▸ allocated
  · intro v owned available same
    by_cases ne : v = u
    · exact ne
    · exact False.elim (heap.uniq v u e.block.base owned owner ne available live same cap)

end Transfer

end Hirsel.CoreIR.Own.ShippingBinding
