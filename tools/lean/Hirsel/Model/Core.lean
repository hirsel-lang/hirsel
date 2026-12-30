namespace Hirsel.Model

inductive Cause where
  | overflow
  | bounds
  | division
  | unwrap
  | fail
  | capacity
  | notGiven
  deriving DecidableEq, Repr

abbrev Prog (α : Type) := ExceptT Cause Option α

inductive Order where
  | less
  | equal
  | greater
  deriving DecidableEq, Repr

structure Capacity where
  requested : UInt64
  available : UInt64
  deriving DecidableEq, Repr

structure Refusals where
  refuse : Nat → Bool
  req : Nat → UInt64 := fun _ => 0
  avail : Nat → UInt64 := fun _ => 0
  step : Nat := 0

def Refusals.never : Refusals :=
  { refuse := fun _ => false }

def MAX_BYTES : Nat := 2 ^ 57

/-- Whether `len` elements of at least `size` bytes each stay under the size limit. -/
def fits (size len : Nat) : Bool :=
  if size == 0 then len < 2 ^ 64 else len * size < MAX_BYTES

/-- The size fact for a list, `Bytes` (`size` 1) or `String` (its bytes, `size` 1). -/
def wfLen (size len : Nat) : Prop := fits size len = true

class RuleResult (α : Type) where
  okResult : α → Prop

instance : RuleResult Bool where
  okResult b := b = true

instance : RuleResult Unit where
  okResult _ := True

instance : RuleResult (Except ε Unit) where
  okResult
    | .ok () => True
    | .error _ => False

def Holds [RuleResult α] (r : Prog α) : Prop :=
  match r.run with
  | some (.ok v) => RuleResult.okResult v
  | some (.error .notGiven) => True
  | some (.error .capacity) => True
  | _ => False

def HoldsWithRefusals [RuleResult α] (r : Prog (α × Refusals)) : Prop :=
  match r.run with
  | some (.ok (v, _)) => RuleResult.okResult v
  | some (.error .notGiven) => True
  | some (.error .capacity) => True
  | _ => False

def HoldsAny (r : Prog α) : Prop :=
  match r.run with
  | some (.ok _) => True
  | some (.error .notGiven) => True
  | some (.error .capacity) => True
  | _ => False

def HoldsAnyWithRefusals (r : Prog (α × Refusals)) : Prop :=
  match r.run with
  | some (.ok _) => True
  | some (.error .notGiven) => True
  | some (.error .capacity) => True
  | _ => False

instance [BEq ε] [BEq α] : BEq (Except ε α) where
  beq
    | .ok a, .ok b => a == b
    | .error a, .error b => a == b
    | _, _ => false

instance [DecidableEq ε] [DecidableEq α] : DecidableEq (Except ε α) := fun a b =>
  match a, b with
  | .ok x, .ok y =>
    if h : x = y then isTrue (by rw [h])
    else isFalse (by intro h'; cases h'; exact h rfl)
  | .error x, .error y =>
    if h : x = y then isTrue (by rw [h])
    else isFalse (by intro h'; cases h'; exact h rfl)
  | .ok _, .error _ => isFalse (by intro h; cases h)
  | .error _, .ok _ => isFalse (by intro h; cases h)

inductive LoopAction (σ β ρ : Type) where
  | cont (state : σ)
  | brk (val : β) (state : σ)
  | ret (res : ρ)

def runLoop (step : σ → Prog (LoopAction σ β ρ)) (init : σ) : Prog (Sum (β × σ) ρ) := do
  match ← step init with
  | .cont next => runLoop step next
  | .brk v final => pure (.inl (v, final))
  | .ret r => pure (.inr r)
partial_fixpoint

def runFor (xs : List α) (step : α → σ → Prog (LoopAction σ Unit ρ)) (init : σ) :
    Prog (Sum σ ρ) :=
  match xs with
  | [] => pure (.inl init)
  | x :: rest => do
    match ← step x init with
    | .cont next => runFor rest step next
    | .brk () final => pure (.inl final)
    | .ret r => pure (.inr r)

open Lean.Order in
@[partial_fixpoint_monotone]
theorem runFor_mono {γ : Sort u} [PartialOrder γ]
    (xs : List α) (step : γ → α → σ → Prog (LoopAction σ Unit ρ)) (init : σ)
    (h : monotone step) : monotone fun z => runFor xs (step z) init := by
  induction xs generalizing init with
  | nil => intro x y _; exact PartialOrder.rel_refl
  | cons hd tl ih =>
    intro x y hxy
    simp only [runFor]
    refine PartialOrder.rel_trans (MonoBind.bind_mono_left (h x y hxy hd init)) ?_
    apply MonoBind.bind_mono_right
    intro r
    cases r with
    | cont next => exact ih next x y hxy
    | brk _ _ => exact PartialOrder.rel_refl
    | ret _ => exact PartialOrder.rel_refl

def assert (cond : Bool) : Prog Unit :=
  if cond then pure () else throw .fail

def fail (_msg : String) : Prog α :=
  throw .fail

def given (cond : Bool) : Prog Unit :=
  if cond then pure () else throw .notGiven

def unwrapOption : Option α → Prog α
  | some x => pure x
  | none => throw .unwrap

def unwrapResult : Except ε α → Prog α
  | .ok x => pure x
  | .error _ => throw .unwrap

def unwrapOrOption (opt : Option α) (fallback : α) : α :=
  opt.getD fallback

def isSome : Option α → Bool
  | some _ => true
  | none => false

def isNone : Option α → Bool
  | some _ => false
  | none => true

def isOk : Except ε α → Bool
  | .ok _ => true
  | .error _ => false

def isErr : Except ε α → Bool
  | .ok _ => false
  | .error _ => true

class HOrd (α : Type) where
  cmp : α → α → Order

def orderCompare [HOrd α] (a b : α) : Order := HOrd.cmp a b

def lt [HOrd α] (a b : α) : Bool := HOrd.cmp a b == .less
def le [HOrd α] (a b : α) : Bool := HOrd.cmp a b != .greater
def gt [HOrd α] (a b : α) : Bool := HOrd.cmp a b == .greater
def ge [HOrd α] (a b : α) : Bool := HOrd.cmp a b != .less

/-- `a`, or `b` where `a` finds no difference. -/
@[macro_inline] def orderThen (a b : Order) : Order :=
  match a with
  | .equal => b
  | other => other

def natOrder (a b : Nat) : Order :=
  if a < b then .less else if b < a then .greater else .equal

instance : HOrd Bool where
  cmp a b :=
    match a, b with
    | false, true => .less
    | true, false => .greater
    | _, _ => .equal

instance : HOrd Char where
  cmp a b :=
    if a.val < b.val then .less
    else if a.val > b.val then .greater
    else .equal

instance : HOrd Order where
  cmp a b :=
    match a, b with
    | .less, .less | .equal, .equal | .greater, .greater => .equal
    | .less, _ => .less
    | .equal, .greater => .less
    | _, _ => .greater

instance : HOrd Unit where
  cmp _ _ := .equal

def lexList [HOrd α] : List α → List α → Order
  | [], [] => .equal
  | [], _ :: _ => .less
  | _ :: _, [] => .greater
  | x :: xs, y :: ys =>
    match HOrd.cmp x y with
    | .equal => lexList xs ys
    | other => other

instance [HOrd α] : HOrd (List α) where
  cmp := lexList

instance [HOrd α] : HOrd (Option α) where
  cmp a b :=
    match a, b with
    | none, none => .equal
    | none, some _ => .less
    | some _, none => .greater
    | some x, some y => HOrd.cmp x y

instance [HOrd α] [HOrd β] : HOrd (α × β) where
  cmp a b :=
    match HOrd.cmp a.1 b.1 with
    | .equal => HOrd.cmp a.2 b.2
    | other => other

instance [HOrd ε] [HOrd α] : HOrd (Except ε α) where
  cmp a b :=
    match a, b with
    | .ok x, .ok y => HOrd.cmp x y
    | .ok _, .error _ => .less
    | .error _, .ok _ => .greater
    | .error x, .error y => HOrd.cmp x y

instance : HOrd Capacity where
  cmp a b :=
    let one (x y : UInt64) : Order := if x < y then .less else if y < x then .greater else .equal
    match one a.requested b.requested with
    | .equal => one a.available b.available
    | other => other

theorem runLoop_unfold (step : σ → Prog (LoopAction σ β ρ)) (s : σ) :
    runLoop step s = (do
      match ← step s with
      | .cont next => runLoop step next
      | .brk v final => pure (.inl (v, final))
      | .ret r => pure (.inr r)) := by
  rw [runLoop]

/-- A loop ends when every step that goes on lowers `measure` and keeps `Inv`. -/
theorem runLoop_ends {step : σ → Prog (LoopAction σ β ρ)} (Inv : σ → Prop) (measure : σ → Nat)
    (Post : Sum (β × σ) ρ → Prop)
    (h : ∀ s, Inv s →
      (∃ t, step s = pure (.cont t) ∧ Inv t ∧ measure t < measure s) ∨
      (∃ v t, step s = pure (.brk v t) ∧ Post (.inl (v, t))) ∨
      (∃ r, step s = pure (.ret r) ∧ Post (.inr r)))
    (s : σ) (hs : Inv s) : ∃ r, runLoop step s = pure r ∧ Post r := by
  induction hn : measure s using Nat.strongRecOn generalizing s with
  | ind n ih =>
    subst hn
    rcases h s hs with ⟨t, e, hi, hm⟩ | ⟨v, t, e, hp⟩ | ⟨r, e, hp⟩
    · obtain ⟨r, er, pr⟩ := ih _ hm t hi rfl
      exact ⟨r, by rw [runLoop_unfold, e]; simpa using er, pr⟩
    · exact ⟨_, by rw [runLoop_unfold, e]; simp, hp⟩
    · exact ⟨_, by rw [runLoop_unfold, e]; simp, hp⟩

open Lean.Order in
/-- Lets a function call itself inside a loop. -/
@[partial_fixpoint_monotone]
theorem runLoop_mono {γ : Sort u} [PartialOrder γ] {σ β ρ : Type}
    (step : γ → σ → Prog (LoopAction σ β ρ)) (init : σ) (h : monotone step) :
    monotone fun x => runLoop (step x) init := by
  intro x y hxy
  have key : ∀ s, runLoop (step x) s ⊑ runLoop (step y) s := by
    apply runLoop.fixpoint_induct (step x) (fun f => ∀ s, f s ⊑ runLoop (step y) s)
    · exact admissible_pi_apply (fun s z => z ⊑ runLoop (step y) s) fun s => by
        intro c hc hall
        exact csup_le hc hall
    · intro f ih s
      rw [runLoop]
      refine PartialOrder.rel_trans (MonoBind.bind_mono_left (h x y hxy s)) ?_
      apply MonoBind.bind_mono_right
      intro a
      cases a with
      | cont n => exact ih n
      | brk v e => exact PartialOrder.rel_refl
      | ret r => exact PartialOrder.rel_refl
  exact key init

@[simp] theorem assert_true : assert true = pure () := rfl
@[simp] theorem assert_false : assert false = throw .fail := rfl
@[simp] theorem given_true : given true = pure () := rfl
@[simp] theorem given_false : given false = throw .notGiven := rfl
@[simp] theorem unwrapOption_some (x : α) : unwrapOption (some x) = pure x := rfl
@[simp] theorem unwrapOption_none : unwrapOption (none : Option α) = throw .unwrap := rfl
@[simp] theorem unwrapResult_ok (x : α) : unwrapResult (.ok x : Except ε α) = pure x := rfl
@[simp] theorem unwrapResult_error (e : ε) : unwrapResult (.error e : Except ε α) = throw .unwrap := rfl

end Hirsel.Model
