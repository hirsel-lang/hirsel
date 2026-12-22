/-!
The authoritative control record of one Place namespace and its transactions.

A birth is an index into `entries`, which only grows, and an account is an index into `grants`,
which only grows. Account 0 is the tenant. `Store.apply` is one transaction.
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
  /-- The accounts this birth is charged to: its grant, that grant's issuers, the tenant. -/
  chain : List Nat
  phase : Phase
  erased : Bool
deriving DecidableEq, Repr

structure Grant where
  /-- The grant itself and every issuer above it. -/
  chain : List Nat
  limit : Nat
  rights : List Nat
  active : Bool
deriving DecidableEq, Repr

structure Request where
  gen : Nat
  op : Nat
  grant : Nat
  key : Nat
  seed : Nat
  room : Nat
  /-- A fork reserves its birth and quota before the copy is ready. -/
  fork : Bool
deriving DecidableEq, Repr

inductive Outcome
  | created (birth : Nat)
  | conflict
  | exhausted
deriving DecidableEq, Repr

structure Receipt where
  request : Request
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
  grants : List Grant
  used : Nat → Nat
  bound : Nat → Option Nat
  receipts : Nat → Option Receipt

inductive Event
  | ensure (r : Request)
  | settle (birth : Nat)
  | retire (birth : Nat)
  | erase (birth : Nat)
  | delegate (parent limit : Nat) (rights : List Nat)
  | revoke (grant : Nat)
deriving DecidableEq, Repr

/-- The right to create, which an attenuated grant may lack. -/
def createRight : Nat := 0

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
  if seen.request = r then
    match seen.outcome with
    | .created b => s.current b
    | .conflict => .conflict
    | .exhausted => .exhausted
  else .misused

def room (s : Store) (a : Nat) : Bool :=
  match s.grants[a]? with
  | some g => s.used a < g.limit
  | none => false

def record (s : Store) (r : Request) (o : Outcome) : Store :=
  { s with receipts := put s.receipts r.op (some ⟨r, o⟩) }

def create (s : Store) (r : Request) (chain : List Nat) : Store :=
  { s with
    entries := s.entries ++
      [⟨r.key, r.seed, r.room, r.op, chain, if r.fork then .pending else .live, false⟩]
    used := fun a => if a ∈ chain then s.used a + 1 else s.used a
    bound := put s.bound r.key (some s.entries.length)
    receipts := put s.receipts r.op (some ⟨r, .created s.entries.length⟩) }

/-- An authorized request with no receipt: join the key's birth, refuse, or create. -/
def admit (s : Store) (r : Request) (chain : List Nat) : Store × Reply :=
  match s.bound r.key with
  | some b =>
    match s.entries[b]? with
    | some e =>
      if e.seed = r.seed ∧ e.room = r.room then (s.record r (.created b), e.phase.reply b)
      else (s.record r .conflict, .conflict)
    | none => (s, .denied)
  | none =>
    if chain.all s.room then
      (s.create r chain, if r.fork then .pending s.entries.length else .created s.entries.length)
    else (s.record r .exhausted, .exhausted)

def ensure (s : Store) (r : Request) : Store × Reply :=
  if r.gen ≠ s.gen then (s, .gone)
  else
    match s.receipts r.op with
    | some seen => (s, s.replay r seen)
    | none =>
      match s.grants[r.grant]? with
      | some g =>
        if g.active ∧ createRight ∈ g.rights then s.admit r g.chain else (s, .denied)
      | none => (s, .denied)

def settle (s : Store) (b : Nat) : Store × Reply :=
  match s.entries[b]? with
  | some e =>
    if e.phase = .pending then
      ({ s with entries := s.entries.set b { e with phase := .live } }, .created b)
    else (s, e.phase.reply b)
  | none => (s, .gone)

/-- The authoritative retirement: unbind the key and refund the lineage, once. -/
def retire (s : Store) (b : Nat) : Store × Reply :=
  match s.entries[b]? with
  | some e =>
    if e.phase = .retired then (s, .done)
    else
      ({ s with
          entries := s.entries.set b { e with phase := .retired }
          used := fun a => if a ∈ e.chain then s.used a - 1 else s.used a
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

def delegate (s : Store) (parent limit : Nat) (rights : List Nat) : Store × Reply :=
  match s.grants[parent]? with
  | some g =>
    if g.active ∧ limit ≤ g.limit ∧ rights ⊆ g.rights then
      ({ s with grants := s.grants ++ [⟨s.grants.length :: g.chain, limit, rights, true⟩] },
        .created s.grants.length)
    else (s, .denied)
  | none => (s, .denied)

def withdraw (g : Nat) (h : Grant) : Grant :=
  if g ∈ h.chain then { h with active := false } else h

def revoke (s : Store) (g : Nat) : Store × Reply :=
  ({ s with grants := s.grants.map (withdraw g) }, .done)

def apply (s : Store) : Event → Store × Reply
  | .ensure r => s.ensure r
  | .settle b => s.settle b
  | .retire b => s.retire b
  | .erase b => s.erase b
  | .delegate p l r => s.delegate p l r
  | .revoke g => s.revoke g

def run (s : Store) : List Event → Store
  | [] => s
  | e :: es => (s.apply e).1.run es

/-- A namespace generation before its first request. -/
def fresh (gen limit : Nat) (rights : List Nat) : Store :=
  { gen
    entries := []
    grants := [⟨[0], limit, rights, true⟩]
    used := fun _ => 0
    bound := fun _ => none
    receipts := fun _ => none }

end Store
end Places
