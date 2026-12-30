/-!
A successful same-key catch-up round. A point identifies a table and key.
The independently specified view includes absence. A conversion failure aborts
the round and must never be represented by an absent row.
-/
namespace EvolutionProofs

/-! ## An insertion-ordered map: a store table's contents -/

structure Map (K V : Type) where
  entries : List (K × V)
  deriving Repr

namespace Map

variable {K V : Type} [DecidableEq K]

def getL (k : K) : List (K × V) → Option V
  | [] => none
  | (j, v) :: r => if j = k then some v else getL k r

def insertL (k : K) (v : V) : List (K × V) → List (K × V)
  | [] => [(k, v)]
  | (j, w) :: r => if j = k then (k, v) :: r else (j, w) :: insertL k v r

def eraseL (k : K) : List (K × V) → List (K × V)
  | [] => []
  | (j, w) :: r => if j = k then eraseL k r else (j, w) :: eraseL k r

def empty : Map K V := ⟨[]⟩
def get (m : Map K V) (k : K) : Option V := getL k m.entries
/-- Replace the value of a present key in place; append a new key. -/
def insert (m : Map K V) (k : K) (v : V) : Map K V := ⟨insertL k v m.entries⟩
def erase (m : Map K V) (k : K) : Map K V := ⟨eraseL k m.entries⟩

theorem getL_insertL (j k : K) (v : V) (l : List (K × V)) :
    getL j (insertL k v l) = if j = k then some v else getL j l := by
  induction l with
  | nil => simp [insertL, getL, eq_comm]
  | cons p r ih =>
    obtain ⟨i, w⟩ := p
    by_cases hik : i = k
    · subst hik; by_cases hj : j = i <;> simp [insertL, getL, hj, eq_comm]
    · simp only [insertL, getL, hik, ite_false, ih]
      by_cases hj : j = k
      · subst hj; simp [hik]
      · simp [hj]

theorem getL_eraseL (j k : K) (l : List (K × V)) :
    getL j (eraseL k l) = if j = k then none else getL j l := by
  induction l with
  | nil => simp [eraseL, getL]
  | cons p r ih =>
    obtain ⟨i, w⟩ := p
    by_cases hik : i = k
    · subst hik
      by_cases hj : j = i
      · subst hj; simp [eraseL, ih]
      · simp [eraseL, getL, ih, hj, Ne.symm hj]
    · simp only [eraseL, getL, hik, ite_false, ih]
      by_cases hj : j = k
      · subst hj; simp [hik]
      · simp [hj]

@[simp] theorem get_empty (j : K) : (empty : Map K V).get j = none := rfl

@[simp] theorem get_insert (m : Map K V) (j k : K) (v : V) :
    (m.insert k v).get j = if j = k then some v else m.get j := getL_insertL j k v m.entries

@[simp] theorem get_erase (m : Map K V) (j k : K) :
    (m.erase k).get j = if j = k then none else m.get j := getL_eraseL j k m.entries

end Map

variable {P K V W : Type}

/-- A deterministic row view can branch on previous point reads, including
    failed lookups. The trace is taken on the old snapshot only. -/
inductive Query (P V W : Type) where
  | done (value : Option W)
  | read (point : P) (next : Option V → Query P V W)

namespace Query
variable [DecidableEq P]

def run (db : Map P V) : Query P V W → Option W
  | .done v => v
  | .read p next => run db (next (db.get p))

def trace (db : Map P V) : Query P V W → List P
  | .done _ => []
  | .read p next => p :: trace db (next (db.get p))

theorem stable (before final : Map P V) (q : Query P V W)
    (same : ∀ p ∈ q.trace before, before.get p = final.get p) :
    q.run before = q.run final := by
  induction q with
  | done => rfl
  | read p next ih =>
    have head := same p (by simp [trace])
    rw [run, run, ← head]
    exact ih _ fun j hj => same j (by simp [trace, hj])

end Query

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

/-- For deterministic point reads the old read trace suffices, even when
    later queries depend on earlier answers. -/
theorem recheck_trace_iff [DecidableEq P] [DecidableEq W]
    (source : P → Option K) (readers : P → List K) (changes : List P)
    (before final : Map P V) (view : K → Query P V W)
    (rows : Map K W) (after : K → Option W) (keys : List K)
    (initial : ∀ k, rows.get k = (view k).run before)
    (complete : ∀ p, before.get p ≠ final.get p → p ∈ changes)
    (reads : ∀ k, ∀ p ∈ (view k).trace before, source p = some k ∨ k ∈ readers p)
    (covered : ∀ k, k ∈ dirty source readers changes → k ∈ keys) :
    keys.all (fun k => decide (after k = (view k).run final)) = true ↔
      ∀ k, (replay after rows keys).get k = (view k).run final := by
  apply recheck_iff source readers changes before final (fun db k => (view k).run db)
    rows after keys initial complete _ covered
  intro k same
  exact Query.stable before final (view k) fun p hp => same p (reads k p hp)

/- A previously absent lookup becomes present. Checking just the changed
   table's own key passes but leaves the dependent row stale. -/
private def prepared : Map Nat Nat := Map.empty.insert 0 7
private def lookupView (k : Nat) : Query Nat Nat Nat :=
  if k = 1 then .done none  -- The lookup point belongs to a different table.
  else .read k fun row => if k = 0 then
    .read 1 fun other => .done (other.or row)
  else .done row
private def expected (k : Nat) : Option Nat :=
  (lookupView k).run ((prepared.insert 1 9).insert 2 4)
private def stale (k : Nat) : Option Nat := if k = 2 then some 4 else prepared.get k
private def own (p : Nat) : Option Nat := if p = 1 then none else some p
private def users (p : Nat) : List Nat := if p = 1 then [0] else []

example : (lookupView 0).trace prepared = [0, 1] ∧
    (lookupView 0).run prepared = some 7 := by decide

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
