/-
  The store interface model (hand-written, trusted; the KC4 differential checks it against the
  real store on the reference evaluator). Only what a transaction body sees: its CallInfo and
  the typed contents of the tables its handle record names.

  Modelling assumptions S1..S5; every theorem that relies on one says so:
  * S1: an aborted transaction (an `Error` return or a cause) keeps no write.
  * S2: a refused commit keeps no write.
  * S3: each committed transaction runs at a version above every earlier commit.
  * S4: `put`, `fetch` and `delete` are total (a real `Full`/`Limit`/`Io` refusal is
    propagated with `?`, so the transaction aborts and by S1 keeps nothing).
  * S5: the ids an operation names come from committed state, below the running version.
  A typed table returns exactly the value last put under its key (codec round trip).
-/
import Hirsel

inductive Hirsel.runner.HostDirection
  | ToHub | FromHub
  deriving DecidableEq, Repr

namespace Hirsel.store

structure StoreId where
  hi : UInt64
  lo : UInt64
  deriving DecidableEq, Repr, Inhabited

structure Branch where
  store : StoreId
  id : UInt32
  deriving DecidableEq, Repr, Inhabited

structure CallId where
  store : StoreId
  branch : UInt32
  version : UInt64
  deriving DecidableEq, Repr, Inhabited

structure CallInfo where
  id : CallId
  «at» : UInt64
  seed : UInt64
  deriving DecidableEq, Repr, Inhabited

/-- `store.Caller`: who holds a queue lease. -/
structure Caller where
  issuer : UInt8
  subject : Hirsel.Bytes
  deriving DecidableEq, Repr, Inhabited

/-- `store.GrantOrigin`: the grant a transaction runs under. -/
structure GrantOrigin where
  operation : Hirsel.Bytes
  grant : Hirsel.Bytes
  request : Hirsel.Bytes
  intent : Hirsel.Bytes
  deriving DecidableEq, Repr, Inhabited

inductive Limit
  | Key | Value | Transaction | Name | Ids | Manifest | Triggers
  deriving DecidableEq, Repr, Inhabited

/-- The cases of `store.Error` an extracted body names; every other case is `Other`, since a
    body only propagates it. -/
inductive Error
  | Limit (l : Limit)
  | Missing (name : String)
  | Exists (name : String)
  | Other
  deriving DecidableEq, Repr, Inhabited

/-- A transaction: its call info, the grant it runs under and the contents of the tables its
    handle record names. No extracted body changes the grant. -/
structure Tx (D : Type) where
  info : CallInfo
  grant : Option GrantOrigin
  data : D

/-- A table handle: where the table's contents live in `D`. -/
structure Table (D K V : Type) where
  get : D → Hirsel.Map K V
  set : D → Hirsel.Map K V → D

/-- An index handle. An index is a function of its table, so it holds no state of its own. -/
structure Index (J K V P : Type) : Type where
  mk ::

variable {D E K V : Type}

/-- `store.info(mut tx)`. -/
def info : Hirsel.Prog (Tx D) E CallInfo := do
  return (← Hirsel.get).info

/-- `store.bound_grant(tx)`. -/
def boundGrant : Hirsel.Prog (Tx D) E (Option GrantOrigin) := do
  return (← Hirsel.get).grant

/-- `store.fetch(tx, t, k)`. -/
def fetch [DecidableEq K] (t : Table D K V) (k : K) : Hirsel.Prog (Tx D) E (Except Error (Option V)) := do
  return .ok ((t.get (← Hirsel.get).data).get k)

/-- `store.put(mut tx, t, k, v)`. -/
def put [DecidableEq K] (t : Table D K V) (k : K) (v : V) : Hirsel.Prog (Tx D) E (Except Error Unit) := do
  Hirsel.modify fun tx => { tx with data := t.set tx.data ((t.get tx.data).insert k v) }
  return .ok ()

/-- `store.delete(mut tx, t, k)`: whether `k` was present. -/
def delete [DecidableEq K] (t : Table D K V) (k : K) : Hirsel.Prog (Tx D) E (Except Error Bool) := do
  let tx ← Hirsel.get
  Hirsel.modify fun tx => { tx with data := t.set tx.data ((t.get tx.data).erase k) }
  return .ok ((t.get tx.data).get k).isSome

@[simp] theorem run_info (tx : Tx D) :
    Hirsel.run (info : Hirsel.Prog (Tx D) E CallInfo) tx = (.ok (.ok tx.info), tx) := rfl

@[simp] theorem run_boundGrant (tx : Tx D) :
    Hirsel.run (boundGrant : Hirsel.Prog (Tx D) E _) tx = (.ok (.ok tx.grant), tx) := rfl

@[simp] theorem run_fetch [DecidableEq K] (t : Table D K V) (k : K) (tx : Tx D) :
    Hirsel.run (fetch t k : Hirsel.Prog (Tx D) E _) tx = (.ok (.ok (.ok ((t.get tx.data).get k))), tx) := rfl

@[simp] theorem run_put [DecidableEq K] (t : Table D K V) (k : K) (v : V) (tx : Tx D) :
    Hirsel.run (put t k v : Hirsel.Prog (Tx D) E _) tx =
      (.ok (.ok (.ok ())), { tx with data := t.set tx.data ((t.get tx.data).insert k v) }) := rfl

@[simp] theorem run_delete [DecidableEq K] (t : Table D K V) (k : K) (tx : Tx D) :
    Hirsel.run (delete t k : Hirsel.Prog (Tx D) E _) tx =
      (.ok (.ok (.ok ((t.get tx.data).get k).isSome)),
        { tx with data := t.set tx.data ((t.get tx.data).erase k) }) := rfl

/-- Logical table operations for triggers. Under S4 the row codec is total, origins,
    definitions and revisions denote their catalog values and no catalog slot is observable.
    Looking up an absent origin is equivalent to looking in its empty key space. -/
def putRow [DecidableEq K] (t : Table D K V) (k : K) (v : V) : Hirsel.Prog (Tx D) E Unit := do
  let _ ← put t k v

/-- Delete the value under `k` when `held` accepts it: a consumed row gives up its queue turn. -/
def deleteHeld [DecidableEq K] (t : Table D K V) (k : K) (held : V → Bool) :
    Hirsel.Prog (Tx D) E Unit :=
  Hirsel.modify fun tx =>
    if ((t.get tx.data).get k).any held then
      { tx with data := t.set tx.data ((t.get tx.data).erase k) }
    else tx

def scanMaxIndex {O : Type} [DecidableEq O] (parts : K → O × UInt64 × UInt64)
    (t : Table D K V) (origin : O) (version : UInt64) (found : Bool) (largest : UInt64) :
    Hirsel.Prog (Tx D) E (Bool × UInt64) := do
  let rows := t.get (← Hirsel.get).data
  return rows.entries.foldl (fun acc item =>
    let (o, v, i) := parts item.1
    if o = origin ∧ v = version ∧ (!acc.1 || i > acc.2) then (true, i) else acc) (found, largest)

end Hirsel.store

namespace Hirsel.std.codec

inductive EncodeError
  | CountOverflow (n : UInt64)
  deriving DecidableEq, Repr, Inhabited

/-- `std.codec.Codec[A]`: only its encoder is reachable from extracted bodies. -/
structure Codec (A : Type) where
  encode : A → Except EncodeError Hirsel.Bytes

/-- `std.codec.encode(c, mut out, x)`: the `Result` and the new `out`. -/
def encode {A : Type} (c : Codec A) (out : Hirsel.Bytes) (x : A) : Except EncodeError Unit × Hirsel.Bytes :=
  match c.encode x with
  | .ok b => (.ok (), out ++ b)
  | .error e => (.error e, out)

end Hirsel.std.codec
