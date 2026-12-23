/-!
When a saved result may stand in for a fresh one.

A computation asks for its inputs one at a time, and what it asks next may depend on what it was
told. An input can be there, be absent, or fail to be read; the last is no answer at all. A saved
result keeps every question with the answer it got, in the order asked.
-/

namespace CheckedIR.Reuse

inductive Seen (V : Type) where
  | found (v : V)
  | absent
  deriving DecidableEq, Repr

/-- `none` is an input that cannot be read just now. -/
abbrev Snapshot (K V : Type) := K → Option (Seen V)

inductive Comp (K V A : Type) where
  | done (a : A)
  | ask (k : K) (next : Seen V → Comp K V A)

abbrev Reads (K V : Type) := List (K × Seen V)

variable {K V A N M : Type}

/-- A fresh run: the answer and everything read, or nothing if an input it needs is unreadable. -/
def fresh : Comp K V A → Snapshot K V → Option (A × Reads K V)
  | .done a, _ => some (a, [])
  | .ask k next, s =>
    match s k with
    | none => none
    | some v => (fresh (next v) s).map fun (a, reads) => (a, (k, v) :: reads)

inductive Verdict (K : Type) where
  | same
  | changed (k : K)
  | blocked (k : K)
  deriving DecidableEq, Repr

/-- Compare saved reads with a snapshot in the order they were made, stopping at the first that
differs or cannot be read. -/
def check [DecidableEq V] : Reads K V → Snapshot K V → Verdict K
  | [], _ => .same
  | (k, v) :: rest, s =>
    match s k with
    | none => .blocked k
    | some w => if w = v then check rest s else .changed k

/-- A saved result whose every read still holds is the fresh one, with the reads a fresh run
would save. -/
theorem reuse_is_fresh [DecidableEq V] {c : Comp K V A} {s t : Snapshot K V} {a : A}
    {reads : Reads K V} (saved : fresh c s = some (a, reads)) (fits : check reads t = .same) :
    fresh c t = some (a, reads) := by
  induction c generalizing a reads with
  | done b => simpa [fresh] using saved
  | ask k next ih =>
    simp only [fresh] at saved
    cases hs : s k with
    | none => simp [hs] at saved
    | some v =>
      simp only [hs, Option.map_eq_some_iff] at saved
      obtain ⟨⟨a', reads'⟩, run, eq⟩ := saved
      simp only [Prod.mk.injEq] at eq
      obtain ⟨rfl, rfl⟩ := eq
      simp only [check] at fits
      cases ht : t k with
      | none => simp [ht] at fits
      | some w =>
        simp only [ht] at fits
        split at fits
        · next same =>
          subst same
          simp [fresh, ht, ih _ run fits]
        · cases fits

/-- Checking stops for an unreadable input only when a fresh run would need it too, so a target
the program no longer names cannot hold it up. -/
theorem blocked_is_needed [DecidableEq V] {c : Comp K V A} {s t : Snapshot K V} {a : A}
    {reads : Reads K V} {at_ : K} (saved : fresh c s = some (a, reads))
    (stops : check reads t = .blocked at_) : fresh c t = none := by
  induction c generalizing a reads with
  | done b =>
    simp only [fresh, Option.some.injEq, Prod.mk.injEq] at saved
    obtain ⟨rfl, rfl⟩ := saved
    simp [check] at stops
  | ask k next ih =>
    simp only [fresh] at saved
    cases hs : s k with
    | none => simp [hs] at saved
    | some v =>
      simp only [hs, Option.map_eq_some_iff] at saved
      obtain ⟨⟨a', reads'⟩, run, eq⟩ := saved
      simp only [Prod.mk.injEq] at eq
      obtain ⟨rfl, rfl⟩ := eq
      simp only [check] at stops
      cases ht : t k with
      | none => simp [fresh, ht]
      | some w =>
        simp only [ht] at stops
        split at stops
        · next same =>
          subst same
          simp [fresh, ht, ih _ run stops]
        · cases stops

/-- A fit is made of answers actually read: absence in a saved read is never matched by a read
that failed. -/
theorem fit_was_read [DecidableEq V] {reads : Reads K V} {t : Snapshot K V}
    (fits : check reads t = .same) : ∀ r ∈ reads, t r.1 = some r.2 := by
  induction reads with
  | nil => simp
  | cons r rest ih =>
    obtain ⟨k, v⟩ := r
    simp only [check] at fits
    cases ht : t k with
    | none => simp [ht] at fits
    | some w =>
      simp only [ht] at fits
      split at fits
      · next same =>
        intro r mem
        cases mem with
        | head => simp [ht, same]
        | tail _ mem => exact ih fits r mem
      · cases fits

/-! ### Views -/

/-- One snapshot and the results listed for it. -/
structure View (N K V A : Type) where
  snap : Snapshot K V
  rows : N → Option (A × Reads K V)

/-- A view lists only what a fresh run over its own snapshot gives. -/
def Established (prog : N → Comp K V A) (v : View N K V A) : Prop :=
  ∀ n r, v.rows n = some r → fresh (prog n) v.snap = some r

/-- What a build over `t` may list: its own rows, and of the rest those whose every read holds. -/
def carry [DecidableEq K] [DecidableEq V] (base : View N K V A) (t : Snapshot K V)
    (mine : N → Option (A × Reads K V)) : View N K V A where
  snap := t
  rows n :=
    match mine n with
    | some r => some r
    | none =>
      match base.rows n with
      | some r => if check r.2 t = .same then some r else none
      | none => none

theorem carry_established [DecidableEq K] [DecidableEq V] {prog : N → Comp K V A}
    {base : View N K V A} {t : Snapshot K V} {mine : N → Option (A × Reads K V)}
    (old : Established prog base)
    (new : ∀ n r, mine n = some r → fresh (prog n) t = some r) :
    Established prog (carry base t mine) := by
  intro n r listed
  simp only [carry] at listed ⊢
  cases hm : mine n with
  | some m =>
    simp only [hm, Option.some.injEq] at listed
    exact new n r (listed ▸ hm)
  | none =>
    simp only [hm] at listed
    cases hb : base.rows n with
    | none => simp [hb] at listed
    | some b =>
      simp only [hb] at listed
      split at listed
      · next fits =>
        cases listed
        exact reuse_is_fresh (old n r hb) fits
      · cases listed

/-- Replace the head only if it still carries the mark of the one this build pinned. The mark is a
digest of the head. -/
def publish [DecidableEq M] (mark : View N K V A → M) (pinned : M)
    (head mine : View N K V A) : View N K V A :=
  if mark head = pinned then mine else head

theorem publish_established [DecidableEq M] {prog : N → Comp K V A} {mark : View N K V A → M}
    {pinned : M} {head mine : View N K V A} (theirs : Established prog head)
    (ours : Established prog mine) : Established prog (publish mark pinned head mine) := by
  unfold publish
  split
  · exact ours
  · exact theirs

/-- A head that this build never saw stays, so long as its mark differs from the pinned one's. -/
theorem winner_stays [DecidableEq M] {mark : View N K V A → M} {base head mine : View N K V A}
    (distinct : mark head = mark base → head = base) (raced : head ≠ base) :
    publish mark (mark base) head mine = head := by
  unfold publish
  split
  · next same => exact absurd (distinct same) raced
  · rfl

/-! ### Why each rule is there

`x` reads `a` or `b` as `sel` says. -/

namespace Example

inductive Key where
  | sel | a | b
  deriving DecidableEq

def x : Comp Key Nat Nat :=
  .ask .sel fun
    | .found 0 => .ask .a fun | .found v => .done v | .absent => .done 9
    | _ => .ask .b fun | .found v => .done v | .absent => .done 9

def at_ (sel a b : Nat) : Snapshot Key Nat
  | .sel => some (.found sel)
  | .a => some (.found a)
  | .b => some (.found b)

def view (s : Snapshot Key Nat) : View Unit Key Nat Nat := ⟨s, fun _ => fresh x s⟩

/-- Keeping an unrequested row without checking it. -/
def carryAll (base : View Unit Key Nat Nat) (t : Snapshot Key Nat) : View Unit Key Nat Nat :=
  { base with snap := t }

/-- Listing a loser's rows in the winner's view. -/
def merge (winner loser : View Unit Key Nat Nat) : View Unit Key Nat Nat :=
  { winner with rows := fun n => (loser.rows n).or (winner.rows n) }

/-- A count that starts again after the head was lost can give two heads one mark. -/
theorem repeated_mark_loses_the_winner :
    ∃ (mark : View Unit Key Nat Nat → Nat) (base head mine : View Unit Key Nat Nat),
      Established (fun _ => x) head ∧ head.snap .a ≠ base.snap .a ∧
      publish mark (mark base) head mine ≠ head := by
  refine ⟨fun _ => 1, view (at_ 0 0 0), view (at_ 0 1 0), view (at_ 0 0 0), fun _ _ h => h, ?_, ?_⟩
  · simp [view, at_]
  · intro same
    have := congrArg (fun v => v.snap .a) same
    simp [publish, view, at_] at this

theorem view_established (s : Snapshot Key Nat) : Established (fun _ => x) (view s) :=
  fun _ _ h => h

theorem carrying_unchecked_rows_is_wrong :
    ¬ Established (fun _ => x) (carryAll (view (at_ 0 0 0)) (at_ 0 1 0)) := by
  intro h
  have := h () (0, [(.sel, .found 0), (.a, .found 0)]) rfl
  simp [carryAll, x, at_, fresh] at this

theorem merging_views_is_wrong :
    ¬ Established (fun _ => x) (merge (view (at_ 0 1 0)) (view (at_ 0 0 0))) := by
  intro h
  have := h () (0, [(.sel, .found 0), (.a, .found 0)]) rfl
  simp [merge, view, x, at_, fresh] at this

/-- `x` moves from `a` to `b` and keeps its value. The reads saved before the move, checked only
against what changed after it, fit a snapshot where the answer is another. -/
theorem keeping_old_reads_is_wrong :
    (fresh x (at_ 0 0 0)).map (·.1) = (fresh x (at_ 1 0 0)).map (·.1) ∧
    (∀ k ∈ [Key.sel, .a], at_ 1 0 0 k = at_ 1 0 1 k) ∧
    (fresh x (at_ 1 0 0)).map (·.1) ≠ (fresh x (at_ 1 0 1)).map (·.1) := by
  refine ⟨rfl, ?_, by simp [x, at_, fresh]⟩
  intro k mem
  cases k <;> simp_all [at_]

end Example

/-! ### Fragments -/

/-- Generated code, the input it is filed under and the input it was generated from. -/
structure Fragment (Input Code : Type) where
  key : Input
  origin : Input
  code : Code

variable {Input Code : Type}

/-- The producer wrote the origin when it generated the code. Nothing is said of the key. -/
def Honest (gen : Input → Code) (f : Fragment Input Code) : Prop := f.code = gen f.origin

def take [DecidableEq Input] (want : Input) (f : Fragment Input Code) : Option Code :=
  if f.key = want ∧ f.origin = want then some f.code else none

theorem taken_is_generated [DecidableEq Input] {gen : Input → Code} {f : Fragment Input Code}
    {want : Input} {code : Code} (honest : Honest gen f) (taken : take want f = some code) :
    code = gen want := by
  unfold take at taken
  split at taken
  · next fits =>
    cases taken
    rw [honest, fits.2]
  · cases taken

/-- Code filed under the right key can still be another input's, and its producer is not at fault.
Only the origin tells. -/
theorem key_is_not_enough :
    ∃ (gen : Bool → Nat) (f : Fragment Bool Nat), Honest gen f ∧ f.code ≠ gen f.key ∧
      take f.key f = none :=
  ⟨fun b => if b then 1 else 0, ⟨true, false, 0⟩, rfl, by decide, by decide⟩

end CheckedIR.Reuse
