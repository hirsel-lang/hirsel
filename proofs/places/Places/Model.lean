/-!
The authoritative control record of one Place namespace and its transactions.

Births index an append-only list. A single installation owns the namespace.
Each unretired birth uses one slot of both the namespace and tenant limits.
-/

namespace Places

inductive Phase
  | pending
  | live
  | retired
deriving DecidableEq, Repr

structure Entry where
  key : Nat
  seed : Nat
  room : Nat
  op : Nat
  phase : Phase
  erased : Bool
deriving DecidableEq, Repr

structure Approval where
  owner : String
  holders : List (String × Nat)
  limit : Nat
  tenantLimit : Nat
deriving DecidableEq, Repr

def Approval.allows (a : Approval) (name : String) (bit : Nat) : Bool :=
  a.holders.any fun h => h.1 == name && h.2.testBit bit

def ensureBit : Nat := 0
def callBit : Nat := 2

structure Intent where
  gen : Nat
  op : Nat
  key : Nat
  seed : Nat
  room : Nat
  /-- A fork reserves its birth and quota before the copy is ready. -/
  fork : Bool
deriving DecidableEq, Repr

structure Request extends Intent where
  holder : String
deriving DecidableEq, Repr

inductive Outcome
  | created (birth : Nat)
  | conflict
  | exhausted
deriving DecidableEq, Repr

structure Receipt where
  request : Intent
  outcome : Outcome
deriving DecidableEq, Repr

inductive Reply
  | created (birth : Nat)
  | pending (birth : Nat)
  | conflict
  | exhausted
  | denied
  | gone
  | misused
  | done
deriving DecidableEq, Repr

structure Store where
  gen : Nat
  entries : List Entry
  approval : Approval
  used : Nat
  bound : Nat → Option Nat
  receipts : Nat → Option Receipt

inductive Event
  | ensure (r : Request)
  | settle (birth : Nat)
  | retire (birth : Nat)
  | erase (birth : Nat)
  | replace (approval : Approval)
deriving DecidableEq, Repr

def put (f : Nat → α) (k : Nat) (v : α) : Nat → α := fun x => if x = k then v else f x

def Phase.reply (b : Nat) : Phase → Reply
  | .pending => .pending b
  | .live => .created b
  | .retired => .gone

namespace Store

/-- What a recorded birth means now. -/
def current (s : Store) (b : Nat) : Reply :=
  match s.entries[b]? with
  | some e => e.phase.reply b
  | none => .gone

def replay (s : Store) (r : Request) (seen : Receipt) : Reply :=
  if seen.request = r.toIntent then
    match seen.outcome with
    | .created b => s.current b
    | .conflict => .conflict
    | .exhausted => .exhausted
  else .misused

def room (s : Store) : Bool :=
  s.used < s.approval.limit ∧ s.used < s.approval.tenantLimit

def record (s : Store) (r : Request) (o : Outcome) : Store :=
  { s with receipts := put s.receipts r.op (some ⟨r.toIntent, o⟩) }

def create (s : Store) (r : Request) : Store :=
  { s with
    entries := s.entries ++
      [⟨r.key, r.seed, r.room, r.op, if r.fork then .pending else .live, false⟩]
    used := s.used + 1
    bound := put s.bound r.key (some s.entries.length)
    receipts := put s.receipts r.op (some ⟨r.toIntent, .created s.entries.length⟩) }

/-- An authorized request with no receipt: join the key's birth, refuse, or create. -/
def admit (s : Store) (r : Request) : Store × Reply :=
  match s.bound r.key with
  | some b =>
    match s.entries[b]? with
    | some e =>
      if e.seed = r.seed ∧ e.room = r.room then (s.record r (.created b), e.phase.reply b)
      else (s.record r .conflict, .conflict)
    | none => (s, .denied)
  | none =>
    if s.room then
      (s.create r, if r.fork then .pending s.entries.length else .created s.entries.length)
    else (s.record r .exhausted, .exhausted)

def ensure (s : Store) (r : Request) : Store × Reply :=
  if r.gen ≠ s.gen then (s, .gone)
  else if !s.approval.allows r.holder ensureBit then (s, .denied)
  else
    match s.receipts r.op with
    | some seen => (s, s.replay r seen)
    | none => s.admit r

def settle (s : Store) (b : Nat) : Store × Reply :=
  match s.entries[b]? with
  | some e =>
    if e.phase = .pending then
      ({ s with entries := s.entries.set b { e with phase := .live } }, .created b)
    else (s, e.phase.reply b)
  | none => (s, .gone)

/-- The authoritative retirement: unbind the key and refund its charge, once. -/
def retire (s : Store) (b : Nat) : Store × Reply :=
  match s.entries[b]? with
  | some e =>
    if e.phase = .retired then (s, .done)
    else
      ({ s with
          entries := s.entries.set b { e with phase := .retired }
          used := s.used - 1
          bound := put s.bound e.key none }, .done)
  | none => (s, .gone)

/-- Evidence that a retired birth's bytes are gone. -/
def erase (s : Store) (b : Nat) : Store × Reply :=
  match s.entries[b]? with
  | some e =>
    if e.phase = .retired then
      ({ s with entries := s.entries.set b { e with erased := true } }, .done)
    else (s, .denied)
  | none => (s, .gone)

def replace (s : Store) (a : Approval) : Store × Reply :=
  if a.owner = s.approval.owner then ({ s with approval := a }, .done) else (s, .denied)

def apply (s : Store) : Event → Store × Reply
  | .ensure r => s.ensure r
  | .settle b => s.settle b
  | .retire b => s.retire b
  | .erase b => s.erase b
  | .replace a => s.replace a

def run (s : Store) : List Event → Store
  | [] => s
  | e :: es => (s.apply e).1.run es

/-- A namespace generation before its first request. -/
def fresh (gen : Nat) (approval : Approval) : Store :=
  { gen
    entries := []
    approval
    used := 0
    bound := fun _ => none
    receipts := fun _ => none }

end Store
end Places
