import Lean.Elab.Command
import TriggersProofs
import OMapProofs
import RegisterProofs
import SequenceProofs
import EvolutionProofs

/-!
The statements of the headline theorems `README.md` presents. Each `example` restates a
theorem's full type and proves it by that theorem, so weakening a statement or removing the
theorem fails `lake build`; the axiom audit at the end does not catch a weaker statement
that rests on the same axioms. Change a statement here only together with the theorem.
-/

open Hirsel

section Triggers
open runner.triggers Hirsel.store

example (a : Attempt) (tx : T) (row : StoredSubRow)
    (h : tx.data.rows.get a.id.key = some row) (hne : row.attempt ≠ a.number) :
    run (fence Tables.handle a) tx = (.ok (.error .StaleAttempt), tx) :=
  fence_stale a tx row h hne

example (a : Attempt) (t : Terminal) (tx : T) (row : StoredSubRow)
    (h : tx.data.rows.get a.id.key = some row) (hne : row.attempt ≠ a.number) :
    run (finish Tables.handle a t) tx = (.ok (.error .StaleAttempt), tx) :=
  finish_stale a t tx row h hne

example (a : Attempt) (step : UInt64) (x y : Bytes) (tx : T) (row : StoredSubRow)
    (h : tx.data.rows.get a.id.key = some row) (hne : row.attempt ≠ a.number) :
    run (hold Tables.handle a step x y) tx = (.ok (.error .StaleAttempt), tx) :=
  hold_stale a step x y tx row h hne

example (p : Pending) (rev : Bytes) (tx tx' : T) (a : Attempt)
    (h : run (start Tables.handle p rev) tx = (.ok (.ok (.Body a)), tx')) :
    ∃ row, tx.data.rows.get p.id.key = some row ∧ a.number.toNat = row.attempt.toNat + 1 ∧
      tx'.data.rows.get p.id.key = some { row with
        attempt := a.number
        state := .Running
        revision := (if row.attempt = 0 then rev else row.revision) } :=
  start_issues_next p rev tx tx' a h

example {d v d' v'} (h0 : History Tables.Data.empty 0 d v)
    (h : History d v d' v') {id : Id} {t : Terminal} (ho : d.outcomes.get id.key = some t) :
    d'.outcomes.get id.key = some t :=
  terminal_never_changes h0 h ho

end Triggers

section OMap
open std.omap

example (m : OMap K V) (history : List Unit) :
    history.foldl (fun version _ => snapshot version) m = m :=
  OMapProofs.snapshot_history m history

end OMap

section Register
open store.history

example (candidate observed : Bytes) (saved : Vector UInt8 48)
    (origin : Option (Vector UInt8 65)) (base : 112 ≤ candidate.length)
    (fits : candidate.length + (if origin.isSome then 65 else 0) < 2^64)
    (readable : observed.length < 2^64) :
    history_claim_same candidate saved origin observed = .ok true ↔
      observed = candidate.take 8 ++ saved.toList.take 8 ++ (candidate.drop 16).take 32 ++
        (saved.toList.drop 8).take 8 ++ (candidate.drop 56).take 24 ++ saved.toList.drop 16 ++
        candidate.drop 112 ++ (origin.map Vector.toList).getD [] :=
  RegisterProofs.claim_iff candidate observed saved origin base fits readable

example (candidate observed : Bytes) (saved : Vector UInt8 48)
    (h : list.len observed ≠ list.len candidate) :
    history_claim_same candidate saved none observed = .ok false :=
  RegisterProofs.claim_rejects_different_length candidate observed saved h

example (candidate observed : Bytes) (saved : Vector UInt8 48) (origin : Vector UInt8 65)
    (expected : UInt64) (add : int.checked_add (list.len candidate) 65 = some expected)
    (h : (list.len observed).toNat ≠ (list.len candidate).toNat + 65) :
    history_claim_same candidate saved (some origin) observed = .ok false :=
  RegisterProofs.claim_rejects_different_origin_length candidate observed saved origin expected
    add h

example (candidate observed : Bytes) (saved : Vector UInt8 48) (before after : Bytes)
    (length : list.len observed = list.len candidate)
    (hc : list.slice candidate 0 8 = .ok before)
    (ho : list.slice observed 0 8 = .ok after)
    (changed : after ≠ before) :
    history_claim_same candidate saved none observed = .ok false :=
  RegisterProofs.claim_rejects_changed_prefix candidate observed saved before after length hc ho
    changed

end Register

section Sequence
open SequenceProofs

example (source : Line) (r : Rewrite) :
    publish source [r] = some r.target ↔
      0 < source.origin ∧ source.origin ≤ source.row ∧ source.row < r.initial ∧
      0 < source.counter ∧ source.counter < r.initial ∧
      source.counter ≠ source.row ∧ source.counter ≠ source.origin ∧
      r.initial ≤ r.target.row ∧ r.target.row < 2^32 - 1 ∧
      r.target.origin = source.origin ∧ r.target.counter = source.counter ∧ r.schemas = 1 :=
  publish_one source r

example (source origin counter target first retained initial : UInt32) (schemas : Nat) :
    store.transfer.sequence_successor source origin counter target first retained initial
      (decide (schemas = 1)) = true ↔
    publish ⟨source.toNat, origin.toNat, counter.toNat⟩
      [⟨⟨target.toNat, first.toNat, retained.toNat⟩, initial.toNat, schemas⟩] =
      some ⟨target.toNat, first.toNat, retained.toNat⟩ :=
  successor_iff source origin counter target first retained initial schemas

example (source result : Line) (r : Rewrite) (rs : List Rewrite)
    (accepted : publish source (r :: rs) = some result) :
    result.counter = source.counter ∧ result.origin = source.origin ∧
    source.row < result.row ∧ 0 < result.counter ∧ result.counter ≠ result.origin ∧
    result.counter ≠ result.row :=
  custody source result r rs accepted

example (source current : Line) (prior : List Rewrite) (r : Rewrite) (rest : List Rewrite)
    (reached : publish source prior = some current) (invalid : ¬ permitted current r) :
    publish source (prior ++ r :: rest) = none :=
  refused source current prior r rest reached invalid

end Sequence

section Evolution
open EvolutionProofs
variable {P K V W : Type} [DecidableEq K]

example (after : K → Option W) (rows : Map K W) (keys : List K) (k : K) :
    (replay after rows keys).get k = if k ∈ keys then after k else rows.get k :=
  read_replay after rows keys k

example [DecidableEq P] [DecidableEq W]
    (source : P → Option K) (readers : P → List K) (changes : List P)
    (before final : Map P V) (view : Map P V → K → Option W)
    (rows : Map K W) (after : K → Option W) (keys : List K)
    (initial : ∀ k, rows.get k = view before k)
    (complete : ∀ p, before.get p ≠ final.get p → p ∈ changes)
    (reads : ∀ k, (∀ p, source p = some k ∨ k ∈ readers p → before.get p = final.get p) →
      view before k = view final k)
    (covered : ∀ k, k ∈ changes.flatMap (fun p => (source p).toList ++ readers p) → k ∈ keys) :
    keys.all (fun k => decide (after k = view final k)) = true ↔
      ∀ k, (replay after rows keys).get k = view final k :=
  recheck_iff source readers changes before final view rows after keys initial complete reads covered

example [DecidableEq P] [DecidableEq W]
    (source : P → Option K) (readers : P → List K) (changes : List P)
    (before final : Map P V) (view : K → Query P V W)
    (rows : Map K W) (after : K → Option W) (keys : List K)
    (initial : ∀ k, rows.get k = (view k).run before)
    (complete : ∀ p, before.get p ≠ final.get p → p ∈ changes)
    (reads : ∀ k, ∀ p ∈ (view k).trace before, source p = some k ∨ k ∈ readers p)
    (covered : ∀ k, k ∈ changes.flatMap (fun p => (source p).toList ++ readers p) → k ∈ keys) :
    keys.all (fun k => decide (after k = (view k).run final)) = true ↔
      ∀ k, (replay after rows keys).get k = (view k).run final :=
  recheck_trace_iff source readers changes before final view rows after keys initial complete reads covered

end Evolution

/-! Axiom audit: every theorem this project declares, in any of its modules, may rest only on
propext, Classical.choice and Quot.sound. `check.py` records the audited set. -/
open Lean in
run_cmd do
  let allowed := #[`propext, `Classical.choice, `Quot.sound]
  let env ← getEnv
  let mut seen : Array Name := #[]
  let mut theorems : Nat := 0
  for (name, info) in env.constants.toList do
    let some module := env.getModuleIdxFor? name | continue
    if [`Init, `Std, `Lean, `Lake].contains (env.header.moduleNames[module]!).getRoot then continue
    if let .thmInfo _ := info then
      theorems := theorems + 1
      for axiomName in ← collectAxioms name do
        unless allowed.contains axiomName do
          throwError "{name} depends on unexpected axiom {axiomName}"
        unless seen.contains axiomName do
          seen := seen.push axiomName
  if theorems == 0 then
    throwError "the axiom audit found no theorem"
  logInfo m!"axiom audit: {theorems} theorems depend on axioms: {seen.qsort Name.lt}"
