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

def Refusals.always : Refusals :=
  { refuse := fun _ => true }

def MAX_BYTES : Nat := 2 ^ 57

class ByteSize (α : Type) where
  size : Nat

class WellFormed (α : Type) where
  wf : α → Prop

def wf [WellFormed α] (x : α) : Prop := WellFormed.wf x

instance : ByteSize Unit where size := 0
instance : ByteSize Bool where size := 1
instance : ByteSize UInt8 where size := 1
instance : ByteSize UInt16 where size := 2
instance : ByteSize UInt32 where size := 4
instance : ByteSize UInt64 where size := 8
instance : ByteSize Int8 where size := 1
instance : ByteSize Int16 where size := 2
instance : ByteSize Int32 where size := 4
instance : ByteSize Int64 where size := 8
instance : ByteSize Char where size := 4
instance : ByteSize Order where size := 1
instance : ByteSize Capacity where size := 16
instance : ByteSize String where size := 8
instance : ByteSize (List α) where size := 8
instance [ByteSize α] : ByteSize (Option α) where size := ByteSize.size α + 8
instance [ByteSize ε] [ByteSize α] : ByteSize (Except ε α) where
  size := max (ByteSize.size ε) (ByteSize.size α) + 8
instance [ByteSize α] [ByteSize β] : ByteSize (α × β) where
  size := ByteSize.size α + ByteSize.size β

instance : WellFormed Unit where wf _ := True
instance : WellFormed Bool where wf _ := True
instance : WellFormed UInt8 where wf _ := True
instance : WellFormed UInt16 where wf _ := True
instance : WellFormed UInt32 where wf _ := True
instance : WellFormed UInt64 where wf _ := True
instance : WellFormed Int8 where wf _ := True
instance : WellFormed Int16 where wf _ := True
instance : WellFormed Int32 where wf _ := True
instance : WellFormed Int64 where wf _ := True
instance : WellFormed Char where wf _ := True
instance : WellFormed Order where wf _ := True
instance : WellFormed Capacity where wf _ := True
instance : WellFormed String where wf s := s.utf8ByteSize < MAX_BYTES

instance [ByteSize α] [WellFormed α] : WellFormed (List α) where
  wf xs := (ByteSize.size α = 0 ∨ xs.length * ByteSize.size α < MAX_BYTES) ∧
    ∀ x ∈ xs, WellFormed.wf x

instance [WellFormed α] : WellFormed (Option α) where
  wf
    | none => True
    | some x => WellFormed.wf x

instance [WellFormed ε] [WellFormed α] : WellFormed (Except ε α) where
  wf
    | .ok x => WellFormed.wf x
    | .error e => WellFormed.wf e

instance [WellFormed α] [WellFormed β] : WellFormed (α × β) where
  wf p := WellFormed.wf p.1 ∧ WellFormed.wf p.2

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

def unwrapOrResult (res : Except ε α) (fallback : α) : α :=
  match res with
  | .ok x => x
  | .error _ => fallback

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

def clone (x : α) : α := x

def drop (_x : α) : Unit := ()

def boxNew (x : α) : α := x

def boxUnbox (x : α) : α := x

class HOrd (α : Type) where
  cmp : α → α → Order

def orderCompare [HOrd α] (a b : α) : Order := HOrd.cmp a b

def lt [HOrd α] (a b : α) : Bool := HOrd.cmp a b == .less
def le [HOrd α] (a b : α) : Bool := HOrd.cmp a b != .greater
def gt [HOrd α] (a b : α) : Bool := HOrd.cmp a b == .greater
def ge [HOrd α] (a b : α) : Bool := HOrd.cmp a b != .less

def orderMin [HOrd α] (a b : α) : α :=
  if lt b a then b else a

def orderMax [HOrd α] (a b : α) : α :=
  if lt b a then a else b

def orderClamp [HOrd α] (x lo hi : α) : Prog α := do
  if !le lo hi then throw .fail
  if lt hi x then pure hi
  else if lt x lo then pure lo
  else pure x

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

instance : HOrd UInt8 where
  cmp a b := if a < b then .less else if a > b then .greater else .equal

instance : HOrd UInt16 where
  cmp a b := if a < b then .less else if a > b then .greater else .equal

instance : HOrd UInt32 where
  cmp a b := if a < b then .less else if a > b then .greater else .equal

instance : HOrd UInt64 where
  cmp a b := if a < b then .less else if a > b then .greater else .equal

instance : HOrd Int8 where
  cmp a b := if a < b then .less else if a > b then .greater else .equal

instance : HOrd Int16 where
  cmp a b := if a < b then .less else if a > b then .greater else .equal

instance : HOrd Int32 where
  cmp a b := if a < b then .less else if a > b then .greater else .equal

instance : HOrd Int64 where
  cmp a b := if a < b then .less else if a > b then .greater else .equal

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

instance : HOrd String where
  cmp a b := lexList a.toUTF8.toList b.toUTF8.toList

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

@[simp] theorem assert_true : assert true = pure () := rfl
@[simp] theorem assert_false : assert false = throw .fail := rfl
@[simp] theorem given_true : given true = pure () := rfl
@[simp] theorem given_false : given false = throw .notGiven := rfl
@[simp] theorem unwrapOption_some (x : α) : unwrapOption (some x) = pure x := rfl
@[simp] theorem unwrapOption_none : unwrapOption (none : Option α) = throw .unwrap := rfl
@[simp] theorem unwrapResult_ok (x : α) : unwrapResult (.ok x : Except ε α) = pure x := rfl
@[simp] theorem unwrapResult_error (e : ε) : unwrapResult (.error e : Except ε α) = throw .unwrap := rfl

end Hirsel.Model
