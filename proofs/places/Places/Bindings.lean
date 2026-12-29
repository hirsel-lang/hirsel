import Places.References

/-!
The binding a launcher confirms for a reference: generation, birth, holder name and fence. A reference
asks again when its confirmation runs out, and the launcher checks every frame against the
newest fence it has reached.
-/

namespace Places

structure Binding where
  birth : Birth
  holder : String
  fence : Nat
deriving DecidableEq, Repr

/-- A confirmation, in milliseconds. -/
structure Confirmed where
  binding : Binding
  rights : Nat
  validity : Nat
  credits : Nat
deriving DecidableEq, Repr

def longest : Nat := 300000

def Confirmed.WellFormed (a : Confirmed) : Prop :=
  a.binding.birth.gen ≠ 0 ∧ 0 < a.rights ∧ a.rights ≤ 7 ∧ 0 < a.validity ∧
    a.validity ≤ longest ∧ 0 < a.credits

instance (a : Confirmed) : Decidable a.WellFormed := inferInstanceAs (Decidable (_ ∧ _))

inductive Verdict
  | confirmed
  | gone
  | denied
  | malformed
deriving DecidableEq, Repr

/-- What the runtime keeps for one reference. -/
structure Cell where
  held : Option Binding
  rights : Nat
  credits : Nat
  expires : Nat
  closed : Bool
deriving DecidableEq, Repr

namespace Cell

def fresh : Cell := ⟨none, 0, 0, 0, false⟩

def accept (c : Cell) (asked : Nat) (a : Confirmed) : Cell :=
  { c with held := some a.binding, rights := a.rights, credits := a.credits,
           expires := asked + a.validity }

/-- `claim` is the birth the reference asked about, at time `asked`. -/
def confirm (c : Cell) (claim : Birth) (asked : Nat) (a : Confirmed) : Cell × Verdict :=
  if ¬ a.WellFormed then (c, .malformed)
  else if c.closed then (c, .denied)
  else if claim ≠ a.binding.birth then (c, .malformed)
  else
    match c.held with
    | none => (c.accept asked a, .confirmed)
    | some b =>
      if b.birth ≠ a.binding.birth then ({ c with closed := true }, .gone)
      else if a.binding.fence < b.fence then (c, .malformed)
      else (c.accept asked a, .confirmed)

inductive Event
  | confirm (claim : Birth) (asked : Nat) (a : Confirmed)
  | close

def step (c : Cell) : Event → Cell
  | .confirm claim asked a => (c.confirm claim asked a).1
  | .close => { c with closed := true }

def run (c : Cell) : List Event → Cell
  | [] => c
  | e :: es => (c.step e).run es

/-- The binding a call carries at `now`. -/
def carries (c : Cell) (now : Nat) : Option Binding :=
  if c.closed ∨ c.expires ≤ now then none else c.held

end Cell

theorem step_keeps_the_birth (c : Cell) (e : Cell.Event) {b : Binding} (h : c.held = some b) :
    ∃ b', (c.step e).held = some b' ∧ b'.birth = b.birth ∧ b.fence ≤ b'.fence := by
  cases e with
  | close => exact ⟨b, h, rfl, Nat.le_refl _⟩
  | confirm claim asked a =>
    simp only [Cell.step, Cell.confirm, h]
    repeat' split
    all_goals first
      | exact ⟨b, h, rfl, Nat.le_refl _⟩
      | exact ⟨b, rfl, rfl, Nat.le_refl _⟩
      | (refine ⟨a.binding, rfl, ?_, ?_⟩ <;> simp_all)

/-- Whatever launchers answer, a reference keeps its generation and birth, and its fence never
falls. -/
theorem binding_never_moves (c : Cell) (es : List Cell.Event) {b : Binding}
    (h : c.held = some b) :
    ∃ b', (c.run es).held = some b' ∧ b'.birth = b.birth ∧ b.fence ≤ b'.fence := by
  induction es generalizing c b with
  | nil => exact ⟨b, h, rfl, Nat.le_refl _⟩
  | cons e es ih =>
    obtain ⟨x, hx, h1, h2⟩ := step_keeps_the_birth c e h
    obtain ⟨y, hy, h3, h4⟩ := ih (c.step e) hx
    exact ⟨y, hy, h3.trans h1, Nat.le_trans h2 h4⟩

/-- An answer for another birth closes the reference. -/
theorem another_birth_closes (c : Cell) (asked : Nat) (a : Confirmed) {b : Binding}
    (ok : a.WellFormed) (still : c.closed = false) (h : c.held = some b)
    (other : b.birth ≠ a.binding.birth) :
    c.confirm a.binding.birth asked a = ({ c with closed := true }, .gone) := by
  simp [Cell.confirm, ok, still, h, other]

theorem closed_reference_carries_nothing (c : Cell) (es : List Cell.Event)
    (h : c.closed = true) (now : Nat) : (c.run es).carries now = none := by
  have : (c.run es).closed = true := by
    induction es generalizing c with
    | nil => exact h
    | cons e es ih =>
      refine ih (c.step e) ?_
      cases e with
      | close => rfl
      | confirm claim asked a =>
        simp only [Cell.step, Cell.confirm, h]
        repeat' split
        all_goals first | exact h | simp_all
  simp [Cell.carries, this]

/-- A refusal leaves the reference no authority it lacked. -/
theorem refusal_extends_nothing (c : Cell) (claim : Birth) (asked : Nat) (a : Confirmed)
    (h : (c.confirm claim asked a).2 ≠ .confirmed) (now : Nat) {b : Binding}
    (hb : (c.confirm claim asked a).1.carries now = some b) : c.carries now = some b := by
  revert h hb
  simp only [Cell.confirm]
  repeat' split
  all_goals simp_all [Cell.carries]

/-- No confirmation outlives the launcher's word by more than five minutes. -/
theorem authority_expires (c : Cell) (claim : Birth) (asked now : Nat) (a : Confirmed)
    (h : (c.confirm claim asked a).2 = .confirmed) (late : asked + longest ≤ now) :
    (c.confirm claim asked a).1.carries now = none := by
  revert h
  simp only [Cell.confirm]
  repeat' split
  all_goals simp_all [Cell.carries, Cell.accept, Confirmed.WellFormed]
  all_goals omega

/-! ## The launcher's check -/

/-- The control record with its fence, raised by every tenure and every withdrawal. -/
structure Control where
  store : Store
  fence : Nat

namespace Control

inductive Event
  | commit (e : Places.Event)
  | withdraw (a : Approval)
  | tenure

def step (c : Control) : Event → Control
  | .withdraw a =>
    ⟨(c.store.replace a).1, if a.owner = c.store.approval.owner ∧ a ≠ c.store.approval
                            then c.fence + 1 else c.fence⟩
  | .commit e => ⟨(c.store.apply e).1, c.fence⟩
  | .tenure => ⟨c.store, c.fence + 1⟩

def run (c : Control) : List Event → Control
  | [] => c
  | e :: es => (c.step e).run es

/-- A frame is honoured for a live birth, for a named caller and the newest fence. -/
def honours (c : Control) (b : Binding) : Bool :=
  c.store.stands b.birth ∧ c.store.approval.allows b.holder callBit ∧ b.fence = c.fence

theorem step_is_a_run (c : Control) (e : Event) : ∃ es, (c.step e).store = c.store.run es := by
  cases e with
  | tenure => exact ⟨[], rfl⟩
  | withdraw a => exact ⟨[.replace a], rfl⟩
  | commit e =>
    refine ⟨[e], ?_⟩
    cases e <;> rfl

theorem run_is_a_run (c : Control) (es : List Event) : ∃ xs, (c.run es).store = c.store.run xs := by
  have join : ∀ (s : Store) (xs ys : List Places.Event), (s.run xs).run ys = s.run (xs ++ ys) := by
    intro s xs
    induction xs generalizing s with
    | nil => intro ys; rfl
    | cons x xs ih => intro ys; exact ih _ ys
  induction es generalizing c with
  | nil => exact ⟨[], rfl⟩
  | cons e es ih =>
    obtain ⟨xs, hx⟩ := step_is_a_run c e
    obtain ⟨ys, hy⟩ := ih (c.step e)
    exact ⟨xs ++ ys, by rw [← join, ← hx]; exact hy⟩

theorem fence_never_falls (c : Control) (es : List Event) : c.fence ≤ (c.run es).fence := by
  induction es generalizing c with
  | nil => exact Nat.le_refl _
  | cons e es ih =>
    refine Nat.le_trans ?_ (ih (c.step e))
    cases e with
    | tenure => exact Nat.le_succ _
    | commit _ => exact Nat.le_refl _
    | withdraw a =>
      simp only [step]
      split <;> omega

/-- Even a freshly fenced binding needs the holder's own current call right. -/
theorem withdrawn_binding_is_refused (c : Control) (a : Approval) (b : Binding)
    (same : a.owner = c.store.approval.owner) (off : a.allows b.holder callBit = false) :
    (c.step (.withdraw a)).honours b = false := by
  simp [step, Store.replace, same, honours, off]

/-- A binding from before a withdrawal or a takeover is refused until it is confirmed again. -/
theorem stale_fence_is_refused (c : Control) {b : Binding} (old : b.fence ≤ c.fence)
    (raise : Event) (raises : c.fence < (c.step raise).fence) (es : List Event) :
    ((c.step raise).run es).honours b = false := by
  have := fence_never_falls (c.step raise) es
  have : b.fence ≠ ((c.step raise).run es).fence := by omega
  simp [honours, this]

theorem retained_binding_is_confirmed_again (c : Control) (a : Approval) (b : Binding)
    (ok : c.honours b = true) (same : a.owner = c.store.approval.owner)
    (keep : a.allows b.holder callBit = true) :
    let next := c.step (.withdraw a)
    next.honours { b with fence := next.fence } = true := by
  simp only [honours, decide_eq_true_eq] at ok
  simp [step, Store.replace, same, honours, keep, Store.stands, Store.current] at ok ⊢
  exact of_decide_eq_true ok.1

/-- A retired birth is never honoured again. -/
theorem retired_binding_is_refused (c : Control) {b : Binding} {e : Entry}
    (he : c.store.entries[b.birth.index]? = some e) (hr : e.phase = .retired)
    (es : List Event) : (c.run es).honours b = false := by
  obtain ⟨xs, hx⟩ := run_is_a_run c es
  obtain ⟨e', he', _, _, _, _, hp, _⟩ := (run_keeps c.store xs).entry _ e he
  rw [← hx] at he'
  simp [honours, Store.stands, Store.current, he', hp hr, Phase.reply]

end Control

/-! ## Credits per reference -/

structure Calls where
  limit : Nat → Nat
  waiting : List Nat

namespace Calls

def charged (c : Calls) (a : Nat) : Nat := c.waiting.countP (· == a)

def admit (c : Calls) (a : Nat) : Calls :=
  if c.charged a < c.limit a then { c with waiting := a :: c.waiting } else c

def answer (c : Calls) (a : Nat) : Calls :=
  { c with waiting := c.waiting.erase a }

inductive Event
  | admit (a : Nat)
  | answer (a : Nat)

def run (c : Calls) : List Event → Calls
  | [] => c
  | .admit x :: es => (c.admit x).run es
  | .answer x :: es => (c.answer x).run es

/-- Unanswered calls never exceed a reference's credits. -/
theorem credits_bound_every_reference (limit : Nat → Nat) (es : List Event) (a : Nat) :
    (Calls.run ⟨limit, []⟩ es).charged a ≤ limit a := by
  have keep : ∀ (es : List Event) (c : Calls), (∀ a, c.charged a ≤ c.limit a) →
      ∀ a, (c.run es).charged a ≤ c.limit a := by
    intro es
    induction es with
    | nil => intro c h; exact h
    | cons e es ih =>
      intro c h
      cases e with
      | answer x =>
        refine ih (c.answer x) fun a => Nat.le_trans ?_ (h a)
        exact List.Sublist.countP_le List.erase_sublist
      | admit x =>
        have same : (c.admit x).limit = c.limit := by
          unfold admit; split <;> rfl
        rw [← same]
        refine ih (c.admit x) fun a => ?_
        rw [same]
        unfold admit
        split
        · next ok =>
          simp only [charged, List.countP_cons, beq_iff_eq]
          split
          · next ha => subst a; exact ok
          · exact h a
        · exact h a
  exact keep es ⟨limit, []⟩ (fun _ => Nat.zero_le _) a

end Calls

end Places
