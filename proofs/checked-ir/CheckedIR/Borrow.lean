import CheckedIR.Validate

/-! A borrowed byte list and one byte. SSA temporaries, immutable entry parameters and
one mutable local slot. A pointer is an offset in the borrow, never an integer. Only successful
finite executions have a derivation. A raise, tick, call or unsupported instruction stops it. -/

namespace CheckedIR.Borrow

def valid (ev : DefinitionEvidence) (selector : String) : Bool :=
  let b := ev.body
  ev.selector == selector && s!"{ev.unit}.{ev.name}" == selector &&
  ev.dependencies == ⟨[], []⟩ && b.taskBase == 0 && b.calls.isEmpty &&
  b.origins.length == b.insts.length && b.raises.length == b.blocks.length &&
  b.origins.all (fun o => !o.cleaning && o.site ≤ b.sites.length) &&
  b.raises.all (· ≤ b.sites.length) &&
  match ev.signature.params, b.blocks[0]? with
  | [xs, byte], some entry =>
    ev.signature == ⟨[⟨xs.name, .other "List[u8]" 1, "plain", 1, false⟩,
      ⟨byte.name, .int "u8" 8 false 1, "plain", 1, false⟩],
      ⟨.int "u64" 64 false 1, 1, []⟩, false, true, 2⟩ &&
    entry.params.len == 2 && sliceList b.pool entry.params == [0, 1]
  | _, _ => false

/-- What the compiler's `ir.validate` asks of the places in a body that numbers its own sites.
Sites count from one, and zero is an operation that the compiler made. -/
def Placed (b : Body) (sites : List String) (origins : List Origin) (raises : List Nat) : Prop :=
  origins.length = b.insts.length ∧ raises.length = b.blocks.length ∧
  (∀ o ∈ origins, o.site ≤ sites.length) ∧ ∀ r ∈ raises, r ≤ sites.length

/-- `valid` accepts a definition with exactly the places that the compiler allows, except those of
an operation that cleans up. -/
theorem valid_places {ev : DefinitionEvidence} {selector : String}
    (ok : valid ev selector = true) (sites : List String) (origins : List Origin)
    (raises : List Nat) :
    valid { ev with body := { ev.body with sites, origins, raises } } selector = true ↔
      Placed ev.body sites origins raises ∧ ∀ o ∈ origins, o.cleaning = false := by
  simp only [valid, Bool.and_eq_true, beq_iff_eq] at ok
  obtain ⟨⟨⟨⟨⟨⟨⟨⟨⟨selected, named⟩, alone⟩, own⟩, calls⟩, _⟩, _⟩, _⟩, _⟩, shape⟩ := ok
  simp only [valid, Placed, selected, named, alone, own, calls, shape, Bool.and_eq_true,
    beq_iff_eq, List.all_eq_true, Bool.not_eq_true', decide_eq_true_eq, and_true, true_and]
  constructor
  · rintro ⟨⟨⟨origins, raises⟩, each⟩, located⟩
    exact ⟨⟨origins, raises, fun o h => (each o h).2, located⟩, fun o h => (each o h).1⟩
  · rintro ⟨⟨origins, raises, each, located⟩, kept⟩
    exact ⟨⟨⟨origins, raises⟩, fun o h => ⟨kept o h, each o h⟩⟩, located⟩

inductive Value where
  | word (n : Nat)
  | data (offset : Nat)

structure State where
  slot : Option Nat
  get : Nat → Option Value

def State.set (s : State) (i : Nat) (v : Value) : State :=
  { s with get := fun j => if i == j then some v else s.get j }

def address (b : Body) (a : Nat) : Option (AddressBase × List Step) := do
  let row ← b.addresses[a]?
  guard (inRange row.steps b.steps.length)
  return (row.base, sliceList b.steps row.steps)

def read (b : Body) (xs : List (BitVec 8)) (s : State) (a : Nat) : Option Value := do
  match ← address b a with
  | (.slot 0, []) => return .word (← s.slot)
  | (.value 0, [.field 0]) => return .data 0
  | (.value 0, [.field 1]) => return .word xs.length
  | (.value p, [.byte k]) =>
    let .data off ← s.get p | none
    let .word delta ← s.get k | none
    return .word (← xs[off + delta]?).toNat
  | _ => none

def step (b : Body) (xs : List (BitVec 8)) (s : State) (inst : Inst) : Option State := do
  match inst with
  | .const r bits => return s.set r (.word bits.toNat)
  | .place a none => let _ ← address b a; return s
  | .read r a => return s.set r (← read b xs s a)
  | .store a v =>
    let (.slot 0, []) ← address b a | none
    let .word n ← s.get v | none
    return { s with slot := some n }
  | .binary .add .i64 r l k none =>
    let .word n ← s.get k | none
    match ← s.get l with
    | .data off => return s.set r (.data (off + n))
    | .word i => return s.set r (.word ((i + n) % 2^64))
  | .compare op ty r l k =>
    let .word x ← s.get l | none
    let .word y ← s.get k | none
    match op, ty with
    | .lt, .u64 => return s.set r (.word (if x < y then 1 else 0))
    | .eq, .u8 => return s.set r (.word (if x = y then 1 else 0))
    | _, _ => none
  | _ => none

inductive Action where
  | next (block : Nat) (state : State)
  | done (n : Nat)

def jump (b : Body) (s : State) (edge : Nat) : Option Action := do
  let e ← b.edges[edge]?
  guard (e.args.len == 0 && (← b.blocks[e.target]?).params.len == 0)
  return .next e.target s

def initial (byte : BitVec 8) : State :=
  ⟨none, fun j => if j == 1 then some (.word byte.toNat) else none⟩

def block (b : Body) (xs : List (BitVec 8)) (pc : Nat) (s : State) : Option Action := do
  let blk ← b.blocks[pc]?
  guard (inRange blk.insts b.insts.length)
  let s ← (sliceList b.insts blk.insts).foldlM (step b xs) s
  match blk.term with
  | .jump e => jump b s e
  | .branch c y n =>
    let .word flag ← s.get c | none
    jump b s (if flag = 0 then n else y)
  | .ret vs =>
    let [v] := sliceList b.pool vs | none
    let .word r ← s.get v | none
    return .done r
  | _ => none

inductive Returns (b : Body) (xs : List (BitVec 8)) (n : Nat) :
    Nat → State → Prop where
  | ret {pc s} : block b xs pc s = some (.done n) → Returns b xs n pc s
  | next {pc s pc' s'} : block b xs pc s = some (.next pc' s') →
      Returns b xs n pc' s' → Returns b xs n pc s

end CheckedIR.Borrow
