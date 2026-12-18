import Hirsel

/-!
A successful same-key catch-up round. A point identifies a table and key.
The independently specified view includes absence. A conversion failure aborts
the round and must never be represented by an absent row.
-/
namespace EvolutionProofs
open Hirsel

variable {P K V W : Type}

/-- A changed source point invalidates its own row even if it had no prior
    entry. Other tables can affect the result through recorded point reads. -/
def dirty (source : P → Option K) (readers : P → List K) (changes : List P) : List K :=
  changes.flatMap fun p => (source p).toList ++ readers p

variable [DecidableEq K]

/-- Replacement or deletion, using the final snapshot for every recomputation. -/
def replay (after : K → Option W) (rows : Map K W) : List K → Map K W
  | [] => rows
  | k :: ks => replay after (match after k with
      | some v => rows.insert k v
      | none => rows.erase k) ks

theorem read_replay (after : K → Option W) (rows : Map K W) (keys : List K) (k : K) :
    (replay after rows keys).get k = if k ∈ keys then after k else rows.get k := by
  induction keys generalizing rows with
  | nil => simp [replay]
  | cons j js ih =>
    rw [replay, ih]
    by_cases h : k ∈ js
    · simp [h]
    · cases e : after j <;> by_cases he : k = j <;> simp [h, he, e]

/-- An arbitrary replay order (including duplicates) suffices. The input
    change set and the old read index may overestimate their dependencies.
    The left side checks only replayed keys, the right side every possible key. -/
theorem recheck_iff [DecidableEq P] [DecidableEq W]
    (source : P → Option K) (readers : P → List K) (changes : List P)
    (before final : Map P V) (view : Map P V → K → Option W)
    (rows : Map K W) (after : K → Option W) (keys : List K)
    (initial : ∀ k, rows.get k = view before k)
    (complete : ∀ p, before.get p ≠ final.get p → p ∈ changes)
    (reads : ∀ k, (∀ p, source p = some k ∨ k ∈ readers p → before.get p = final.get p) →
      view before k = view final k)
    (covered : ∀ k, k ∈ dirty source readers changes → k ∈ keys) :
    keys.all (fun k => decide (after k = view final k)) = true ↔
      ∀ k, (replay after rows keys).get k = view final k := by
  simp only [List.all_eq_true, decide_eq_true_eq]
  constructor
  · intro checked k
    rw [read_replay]
    by_cases h : k ∈ keys
    · exact (ite_eq_left h).trans (checked k h)
    · rw [ite_eq_right h]
      rw [initial]
      apply reads
      intro p depends
      by_cases same : before.get p = final.get p
      · exact same
      · apply False.elim
        apply h
        apply covered
        exact List.mem_flatMap.mpr ⟨p, complete p same, by simpa using depends⟩
  · intro allRows k hk
    simpa [read_replay, hk] using allRows k

/- A previously absent lookup becomes present. Checking just the changed
   table's own key passes but leaves the dependent row stale. -/
private def prepared : Map Nat Nat := Map.empty.insert 0 7
private def expected (k : Nat) : Option Nat :=
  if k = 0 then some 9 else if k = 2 then some 4 else none
private def stale (k : Nat) : Option Nat := if k = 2 then some 4 else prepared.get k
private def own (p : Nat) : Option Nat := if p = 1 then none else some p
private def users (p : Nat) : List Nat := if p = 1 then [0] else []

example :
    let keys := dirty own (fun _ => []) [1, 2]
    keys.all (fun k => decide (stale k = expected k)) = true ∧
    (replay stale prepared keys).get 0 ≠ expected 0 := by decide

example :
    let keys := dirty own users [1, 2]
    (replay expected prepared keys).get 0 = some 9 ∧
    keys.all (fun k => decide (stale k = expected k)) = false := by decide

-- A deletion and an insertion in one round, with a duplicate invalidation.
example :
    let keys := dirty some (fun _ => []) [0, 1, 0]
    let next := replay (fun k => if k = 1 then some 7 else none) prepared keys
    next.get 0 = none ∧ next.get 1 = some 7 := by decide

end EvolutionProofs
