/-!
# Wicket's receive budget

`tools/perf/portable/wicket/wicket.hirsel` lends a fixed budget to the streams of one
connection. Every slot owns `base` bytes, and the rest is a pool. A grant names the absolute
offset a sender may reach. This file proves that however grants, data, final sizes, reads and
slot reuse interleave, and however late or often a grant is heard, the bytes the peer has sent
and nobody has read never pass the budget.
-/

namespace WicketCredit

/-- One slot as both ends and the wire between them see it. `heard` is the sender's limit. -/
structure Slot where
  limit : Nat
  heard : Nat
  sent : Nat
  got : Nat
  read : Nat
  closed : Bool
  known : Bool

/-- What the receiver must still have room for (`due`). -/
def due (s : Slot) : Nat := if s.known then s.got - s.read else s.limit - s.read

/-- What the slot has from the pool (`extra`). -/
def extra (base : Nat) (s : Slot) : Nat := max (due s) base - base

def fresh (base : Nat) : Slot := ⟨base, base, 0, 0, 0, false, false⟩

def Sound (s : Slot) : Prop :=
  s.read ≤ s.got ∧ s.got ≤ s.sent ∧ s.sent ≤ s.heard ∧ s.heard ≤ s.limit ∧
    (s.known = true → s.closed = true ∧ s.got = s.sent)

/-- Every step but a grant. A grant is heard late, twice or after a larger one. -/
inductive Step (base : Nat) : Slot → Slot → Prop
  | hear (s n) : n ≤ s.limit → Step base s { s with heard := max s.heard n }
  | send (s n) : s.closed = false → s.sent + n ≤ s.heard →
      Step base s { s with sent := s.sent + n }
  | close (s) : Step base s { s with closed := true }
  | arrive (s n) : s.got + n ≤ s.sent → Step base s { s with got := s.got + n }
  | learn (s) : s.closed = true → s.got = s.sent → Step base s { s with known := true }
  | read (s n) : s.read + n ≤ s.got → Step base s { s with read := s.read + n }
  | reuse (s) : s.known = true → s.read = s.got → Step base s (fresh base)

theorem fresh_sound (base : Nat) : Sound (fresh base) := by
  simp [Sound, fresh]

theorem step_sound {base s t} (h : Step base s t) (hs : Sound s) : Sound t := by
  obtain ⟨h1, h2, h3, h4, h5⟩ := hs
  cases h with
  | hear n hn => exact ⟨h1, h2, by simp; omega, by simp; omega, h5⟩
  | send n hc hn =>
    refine ⟨h1, by simp; omega, by simpa using hn, h4, ?_⟩
    intro hk
    have := (h5 hk).1
    simp [hc] at this
  | close => exact ⟨h1, h2, h3, h4, fun hk => ⟨rfl, (h5 hk).2⟩⟩
  | arrive n hn =>
    refine ⟨by simp; omega, by simpa using hn, h3, h4, ?_⟩
    intro hk
    obtain ⟨a, b⟩ := h5 hk
    exact ⟨a, by simp; omega⟩
  | learn hc hg => exact ⟨h1, h2, h3, h4, fun _ => ⟨hc, hg⟩⟩
  | read n hn => exact ⟨by simpa using hn, h2, h3, h4, h5⟩
  | reuse => exact fresh_sound base

/-- No step but a grant takes anything from the pool. -/
theorem step_extra {base s t} (h : Step base s t) (hs : Sound s) :
    extra base t ≤ extra base s := by
  obtain ⟨h1, h2, h3, h4, h5⟩ := hs
  cases h with
  | hear | send | close => simp [extra, due]
  | arrive n hn =>
    by_cases hk : s.known = true
    · have := (h5 hk).2
      simp [extra, due, hk]; omega
    · simp [extra, due, hk]
  | learn hc hg => by_cases hk : s.known = true <;> simp [extra, due, hk]; omega
  | read n hn => by_cases hk : s.known = true <;> simp [extra, due, hk] <;> omega
  | reuse => simp [extra, due, fresh]

/-- Bytes sent and not read fit the slot's own share and what it has from the pool. -/
theorem outstanding_le {base s} (hs : Sound s) : s.sent - s.read ≤ base + extra base s := by
  obtain ⟨h1, h2, h3, h4, h5⟩ := hs
  by_cases hk : s.known = true
  · have := (h5 hk).2
    simp [extra, due, hk]; omega
  · simp [extra, due, hk]; omega

def total (f : Slot → Nat) (l : List Slot) : Nat := (l.map f).sum

theorem total_set (f : Slot → Nat) (l : List Slot) (i : Nat) (h : i < l.length) (t : Slot) :
    total f (l.set i t) + f l[i] = total f l + f t := by
  induction l generalizing i with
  | nil => simp at h
  | cons a l ih =>
    cases i with
    | zero => simp [total]; omega
    | succ i =>
      have := ih i (by simpa using h)
      simp [total] at this ⊢
      omega

/-- A connection of a fixed number of slots. The engine grants only what the pool has left. -/
inductive Run (base pool : Nat) : List Slot → List Slot → Prop
  | slot (l i t) (h : i < l.length) : Step base l[i] t → Run base pool l (l.set i t)
  | grant (l i n) (h : i < l.length) : l[i].known = false → l[i].limit ≤ n →
      total (extra base) (l.set i { l[i] with limit := n }) ≤ pool →
      Run base pool l (l.set i { l[i] with limit := n })

def Good (base pool : Nat) (l : List Slot) : Prop :=
  (∀ s ∈ l, Sound s) ∧ total (extra base) l ≤ pool

theorem run_good {base pool l m} (h : Run base pool l m) (g : Good base pool l) :
    Good base pool m ∧ m.length = l.length := by
  obtain ⟨hs, hp⟩ := g
  cases h with
  | slot i t hi st =>
    have own := hs _ (List.getElem_mem hi)
    refine ⟨⟨?_, ?_⟩, by simp⟩
    · intro s hm
      rcases List.mem_or_eq_of_mem_set hm with h | h
      · exact hs s h
      · exact h ▸ step_sound st own
    · have := total_set (extra base) l i hi t
      have := step_extra st own
      omega
  | grant i n hi hk hn hb =>
    have own := hs _ (List.getElem_mem hi)
    refine ⟨⟨?_, hb⟩, by simp⟩
    intro s hm
    rcases List.mem_or_eq_of_mem_set hm with h | h
    · exact hs s h
    · obtain ⟨h1, h2, h3, h4, h5⟩ := own
      exact h ▸ ⟨h1, h2, h3, Nat.le_trans h4 hn, h5⟩

theorem total_outstanding {base} (l : List Slot) (hs : ∀ s ∈ l, Sound s) :
    total (fun s => s.sent - s.read) l ≤ l.length * base + total (extra base) l := by
  induction l with
  | nil => simp [total]
  | cons a l ih =>
    have h1 := outstanding_le (base := base) (hs a (by simp))
    have h2 := ih fun s h => hs s (by simp [h])
    simp [total, Nat.succ_mul] at h2 ⊢
    omega

/-- Any number of steps. -/
inductive Runs (base pool : Nat) : List Slot → List Slot → Prop
  | none (l) : Runs base pool l l
  | more {l m k} : Runs base pool l m → Run base pool m k → Runs base pool l k

theorem runs_good {base pool l m} (h : Runs base pool l m) (g : Good base pool l) :
    Good base pool m ∧ m.length = l.length := by
  induction h with
  | none => exact ⟨g, rfl⟩
  | more _ r ih =>
    obtain ⟨a, b⟩ := ih
    obtain ⟨c, d⟩ := run_good r a
    exact ⟨c, d.trans b⟩

/-- From an empty connection, sent and unread bytes never pass the slots' shares and the pool. -/
theorem never_past_the_budget {base pool slots l}
    (h : Runs base pool (List.replicate slots (fresh base)) l) :
    total (fun s => s.sent - s.read) l ≤ slots * base + pool := by
  have start : Good base pool (List.replicate slots (fresh base)) := by
    refine ⟨?_, ?_⟩
    · intro s hs
      rw [List.eq_of_mem_replicate hs]
      exact fresh_sound base
    · simp [total, extra, due, fresh]
  obtain ⟨⟨hs, hp⟩, hl⟩ := runs_good h start
  have := total_outstanding (base := base) l hs
  simp at hl
  rw [hl] at this
  omega

end WicketCredit
