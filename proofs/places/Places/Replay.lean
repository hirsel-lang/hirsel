import Places.Bindings
import Lean.Data.Json
import Lean.Elab.Command

/-!
Recorded runs of the harness, replayed through the definitions the proofs are about. Each commit
is one `Control.step`, each answer is what `Store.ensure` replies, and each row's record must be
the model's. A run with one false answer must be refused at that row.
-/

namespace Places.Replay

open Lean

abbrev Check := Except String

def field (j : Json) (α : Type) [FromJson α] (name : String) : Check α := j.getObjValAs? α name

def need (ok : Bool) (what : String) : Check Unit := if ok then .ok () else .error what

/-- The position of the item whose `name` is `text`. -/
def find (items : Array Json) (name text : String) : Check Nat :=
  match items.findIdx? fun j => (field j String name).toOption == some text with
  | some i => .ok i
  | none => .error s!"no {name} {text}"

structure Scenario where
  accounts : Array Json
  requests : Array Json

namespace Scenario

/-- The model counts the tenant first and the trace counts it last. -/
def account (s : Scenario) (at_ : Nat) : Nat := if at_ = s.accounts.size then 0 else at_

def store (s : Scenario) (gen : Nat) : Check Store := do
  let limits ← s.accounts.mapM (field · Nat "limit")
  let mut out := Store.fresh gen (limits.back?.getD 0) [createRight]
  for i in [1:s.accounts.size] do
    out := (out.apply (.delegate 0 (limits[i - 1]?.getD 0) [createRight])).1
    let chain ← field (s.accounts[i - 1]?.getD .null) (List Nat) "chain"
    let made := (out.grants[i]?.map (·.chain)).getD []
    need (made == chain.map s.account) s!"grant {i} has another lineage"
  return out

def request (s : Scenario) (event : Json) : Check Request := do
  let op ← find s.requests "operation" (← field event String "operation")
  let r := s.requests[op]?.getD .null
  let grant ← find s.accounts "grant" (← field r String "grant")
  let number (name : String) : Check Nat := do
    let text ← field r String name
    match text.toNat? with
    | some n => .ok n
    | none => .error s!"{name} {text} is not a number"
  return { gen := ← field event Nat "generation", op, grant := grant + 1,
           key := ← number "key", seed := ← number "seed", room := ← field r Nat "room",
           fork := ← field r Bool "fork" }

end Scenario

/-- The model's record is the row's. -/
def agrees (s : Scenario) (c : Control) (state : Json) : Check Unit := do
  need ((← field state Nat "generation") = c.store.gen) "generation"
  need ((← field state Nat "fence") = c.fence) "fence"
  let births ← field state (Array Json) "births"
  need (births.size = c.store.entries.length) "births"
  for (b, e) in births.toList.zip c.store.entries do
    let phase := match e.phase with
      | .pending => "pending"
      | .live => "live"
      | .retired => "retired"
    need ((← field b String "phase") == phase) "phase"
    need ((← field b Bool "erased") == e.erased) "erased"
    need ((← find s.requests "operation" (← field b String "operation")) = e.op) "operation"
  let used ← field state (Array Nat) "used"
  for i in [0:used.size] do
    need (used[i]? = some (c.store.used (s.account (i + 1)))) "used"
  let receipts ← field state (Array Json) "receipts"
  for r in receipts do
    let op ← find s.requests "operation" (← field r String "operation")
    let want ← match c.store.receipts op with
      | none => .error "a receipt the model lacks"
      | some ⟨_, .conflict⟩ => pure ("conflict", none)
      | some ⟨_, .exhausted⟩ => pure ("exhausted", none)
      | some ⟨_, .created b⟩ => pure ("birth", some b)
    need ((← field r String "outcome") == want.1) "receipt"
    if let some b := want.2 then
      need ((← find births "birth" (← field r String "birth")) = b) "receipt birth"
  for op in [0:s.requests.size] do
    if (c.store.receipts op).isSome then
      let text ← field (s.requests[op]?.getD .null) String "operation"
      discard <| find receipts "operation" text
  let withdrawn ← field state (Array String) "withdrawn"
  for i in [1:s.accounts.size] do
    let grant ← field (s.accounts[i - 1]?.getD .null) String "grant"
    need (withdrawn.contains grant == (c.store.grants[i]?.any (!·.active))) "withdrawn"

def answer (births : Array Json) (event : Json) : Check Reply := do
  let birth := find births "birth" (← field event String "birth")
  match ← field event String "answer" with
  | "created" => return .created (← birth)
  | "pending" => return .pending (← birth)
  | "conflict" => return .conflict
  | "exhausted" => return .exhausted
  | "denied" => return .denied
  | "gone" => return .gone
  | other => .error s!"no answer {other}"

def advance (s : Scenario) (c : Control) (row : Json) : Check Control := do
  let event ← field row Json "event"
  let state ← field row Json "state"
  let births ← field state (Array Json) "births"
  let birth : Check Nat := do find births "birth" (← field event String "birth")
  let commit (e : Event) : Control := c.step (.commit e)
  match ← field event String "op", ← field event String "step" with
  | "ensure", "commit" | "fork", "commit" => return commit (.ensure (← s.request event))
  | "ensure", "answer" | "fork", "answer" =>
    let (after, reply) := c.store.ensure (← s.request event)
    need (reply == (← answer births event)) "answer"
    return { c with store := after }
  | "resolve_cut", _ => return commit (.settle (← birth))
  | "remove", "commit" => return commit (.retire (← birth))
  | "remove", "erase" => return commit (.erase (← birth))
  | "withdraw", _ =>
    return commit (.revoke ((← find s.accounts "grant" (← field event String "grant")) + 1))
  | "control", "takeover" => return c.step .tenure
  | "control", "restore" =>
    return ⟨← s.store (c.store.gen + 1), ← field state Nat "fence"⟩
  | _, _ => return c

def parsed (text : String) : Check (Json × List Json) := do
  let rows ← ((text.splitOn "\n").filter (· ≠ "")).mapM Json.parse
  match rows with
  | head :: rows@(_ :: _) => return (head, rows)
  | _ => .error "the trace holds no event"

/-- The number of rows the model accepts, and why it refused the next. -/
def registry (text : String) : Check (Nat × Option String) := do
  let (head, rows) ← parsed text
  let s : Scenario := ⟨← field head (Array Json) "accounts", ← field head (Array Json) "requests"⟩
  let mut c : Control := ⟨← s.store 1, ← field head Nat "fence"⟩
  let mut done := 0
  for row in rows do
    let next := do
      let c ← advance s c row
      agrees s c (← field row Json "state")
      return c
    match next with
    | .ok after => c := after; done := done + 1
    | .error why => return (done, some why)
  return (done, none)

/-- Every confirmation a launcher gave is one the reference's `Cell` takes, and every call
carries the binding that cell holds. -/
def references (text : String) : Check Nat := do
  let (head, rows) ← parsed text
  let gen ← field head Nat "generation"
  let grants ← field head (Array Json) "grants"
  let hosts ← field head Nat "hosts"
  let mut cells : Array (Array Cell) := .replicate hosts (.replicate grants.size .fresh)
  let mut calls := 0
  for row in rows do
    let event ← field row Json "event"
    let binding ← field event Json "binding"
    let host := (← field event Nat "host") - 1
    let op ← field event String "op"
    let result ← field event String "answer"
    if op == "confirm" || op == "call" then
      let grant ← find grants "grant" (← field binding String "grant")
      let named : Binding := ⟨⟨gen, 0⟩, grant, ← field binding Nat "fence"⟩
      let cell := (cells[host]?.bind (·[grant]?)).getD .fresh
      if op == "confirm" && result == "confirmed" then
        let (next, verdict) := cell.confirm named.birth 0 ⟨named, callRight, longest, 1⟩
        need (verdict == .confirmed) "a confirmation the reference refuses"
        cells := cells.modify host (·.set! grant next)
      if op == "call" then
        need (cell.held == some named) "a call under a binding never confirmed"
        calls := calls + 1
  return calls

/-- The first row, not counting the scenario, where the runs differ. -/
def differs (a b : String) : Option Nat :=
  ((a.splitOn "\n").zip (b.splitOn "\n")).findIdx? (fun (x, y) => x ≠ y) |>.map (· - 1)

open Elab Command in
run_cmd do
  let read (name : String) : CommandElabM String := IO.FS.readFile s!"traces/{name}.ndjson"
  let green ← read "registry"
  let red ← read "registry-late"
  match registry green with
  | .ok (n, none) => logInfo m!"registry trace: {n} rows are the model's"
  | .ok (n, some why) => throwError "registry trace: row {n} is not the model's: {why}"
  | .error why => throwError "registry trace: {why}"
  match registry red, differs green red with
  | .ok (n, some _), some planted =>
    unless n = planted do throwError "the false answer is in row {planted}, refused at {n}"
  | _, _ => throwError "the false answer was accepted"
  match references (← read "grants") with
  | .ok (n + 1) => logInfo m!"grant trace: {n + 1} calls carry their reference's binding"
  | .ok 0 => throwError "grant trace: no call"
  | .error why => throwError "grant trace: {why}"

end Places.Replay
