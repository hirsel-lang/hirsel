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

def approval (j : Json) : Check Approval := do
  let holders ← (← field j (Array Json) "holders").toList.mapM fun h => do
    return (← field h String "name", ← field h Nat "rights")
  return ⟨← field j String "owner", holders, ← field j Nat "limit", ← field j Nat "tenantLimit"⟩

structure Scenario where
  initial : Approval
  replacement : Approval
  requests : Array Json

namespace Scenario

def request (s : Scenario) (event : Json) : Check Request := do
  let op ← find s.requests "operation" (← field event String "operation")
  let r := s.requests[op]?.getD .null
  let holder ← field r String "holder"
  need ((← field event String "holder") == holder) "holder"
  let number (name : String) : Check Nat := do
    let text ← field r String name
    match text.toNat? with
    | some n => .ok n
    | none => .error s!"{name} {text} is not a number"
  return { gen := ← field event Nat "generation", op, holder,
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
  need ((← field state Nat "used") = c.store.used) "used"
  need ((← approval (← field state Json "approval")) == c.store.approval) "approval"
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
  | "replace", "commit" => return commit (.replace s.replacement)
  | "control", "takeover" => return c.step .tenure
  | "control", "restore" =>
    return ⟨Store.fresh (c.store.gen + 1) s.initial, ← field state Nat "fence"⟩
  | _, _ => return c

def parsed (text : String) : Check (Json × List Json) := do
  let rows ← ((text.splitOn "\n").filter (· ≠ "")).mapM Json.parse
  match rows with
  | head :: rows@(_ :: _) => return (head, rows)
  | _ => .error "the trace holds no event"

/-- The number of rows the model accepts, and why it refused the next. -/
def registry (text : String) : Check (Nat × Option String) := do
  let (head, rows) ← parsed text
  let s : Scenario := ⟨← approval (← field head Json "initial"),
    ← approval (← field head Json "replacement"), ← field head (Array Json) "requests"⟩
  let mut c : Control := ⟨Store.fresh 1 s.initial, ← field head Nat "fence"⟩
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

/-- Check each confirmation and binding. A launcher may have a pending old lease.
After conclusion even an otherwise valid confirmation needs the current right. -/
def references (text : String) : Check (Nat × Option String) := do
  let (head, rows) ← parsed text
  let gen ← field head Nat "generation"
  let names ← field head (Array String) "names"
  let hosts ← field head Nat "hosts"
  let mut cells : Array (Array Cell) := .replicate hosts (.replicate names.size .fresh)
  let mut current := Store.fresh gen (← approval (← field head Json "initial"))
  let next ← approval (← field head Json "replacement")
  let mut concluded := false
  let mut done := 0
  let mut calls := 0
  for row in rows do
    let event ← field row Json "event"
    let state ← field row Json "state"
    let binding ← field event Json "binding"
    let host := (← field event Nat "host") - 1
    let op ← field event String "op"
    let step ← field event String "step"
    let result ← field event String "answer"
    if op == "replace" then current := (current.replace next).1
    if step == "conclude" then concluded := true
    need ((← approval (← field state Json "approval")) == current.approval) "approval"
    need ((← field state Bool "concluded") == concluded) "conclusion"
    if op == "confirm" || op == "call" then
      need ((← field binding Nat "generation") == gen &&
        (← field binding String "birth") == (← field head String "birth")) "birth"
      let holder ← field binding String "holder"
      let some i := names.idxOf? holder | throw "unknown holder"
      let named : Binding := ⟨⟨gen, 0⟩, holder, ← field binding Nat "fence"⟩
      let some cell := cells[host]?.bind (·[i]?) | throw "unknown launcher"
      if concluded && (result == "admitted" || result == "confirmed") &&
          !current.approval.allows holder callBit then return (done, some "withdrawn")
      if op == "confirm" && result == "confirmed" then
        let (after, verdict) := cell.confirm named.birth 0 ⟨named, callRight, longest, 1⟩
        need (verdict == .confirmed) "a confirmation the reference refuses"
        cells := cells.modify host (·.set! i after)
      if op == "call" then
        need (cell.held == some named) "a call under a binding never confirmed"
        calls := calls + 1
    done := done + 1
  need (calls > 0 && concluded) "no call or conclusion"
  return (done, none)

/-- The first row, not counting the scenario, where the runs differ. -/
def differs (a b : String) : Option Nat :=
  ((a.splitOn "\n").zip (b.splitOn "\n")).findIdx? (fun (x, y) => x ≠ y) |>.map (· - 1)

open Elab Command in
run_cmd do
  let read (name : String) : CommandElabM String := IO.FS.readFile s!"traces/{name}.ndjson"
  for (name, check) in [("registry", registry), ("grants", references)] do
    let green ← read name
    let red ← read (name ++ "-late")
    match check green with
    | .ok (n, none) => logInfo m!"{name} trace: {n} rows accepted"
    | .ok (n, some why) => throwError "{name} trace: row {n}: {why}"
    | .error why => throwError "{name} trace: {why}"
    match check red, differs green red with
    | .ok (n, some why), some planted =>
      unless n = planted do throwError "{name}: false answer at {planted}, refused at {n}"
      logInfo m!"{name} trace: false answer refused at {n} ({why})"
    | _, _ => throwError "{name}: the false answer was accepted or invalid"

end Places.Replay
