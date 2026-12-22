import Lean.Elab.Command
import EvolutionProofs

/-!
The same-key evolution statements and the axioms they rest on. They need no extracted
definitions, so the `lean` job of `formal-proofs.yml` builds this module.
-/
open Hirsel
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

open Lean in
run_cmd do
  for name in [``Query.stable, ``read_replay, ``recheck_iff, ``recheck_trace_iff] do
    for axiomName in ← collectAxioms name do
      unless [``propext, ``Classical.choice, ``Quot.sound].contains axiomName do
        throwError "{name} depends on unexpected axiom {axiomName}"
