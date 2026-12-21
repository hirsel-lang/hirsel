import Lean

set_option warningAsError true

namespace CutGroup

structure Epoch where
  owner : Nat
  counter : Nat
  deriving DecidableEq

/- Project one successful wave onto an ordered channel. Messages carry
   identities as well as amounts. The two queues are the FIFO split at
   the source cut. A stamped arrival can substitute for the marker only
   after the pre-cut prefix drains. -/
structure Message where
  serial : Nat
  amount : Nat

structure Link where
  sourceCut : Bool := false
  taken : Bool := false
  marked : Bool := false
  sent : List Message := []
  pending : List Message := []
  late : List Message := []
  live : List Message := []
  saved : List Message := []
  log : List Message := []

def snapshot (s : Link) := if s.taken then s.saved else s.live

inductive Run : Link → Prop where
  | start : Run {}
  | send {s} (r : Run s) (h : s.sourceCut = false) (x : Message) :
      Run { s with sent := s.sent ++ [x], pending := s.pending ++ [x] }
  | source {s} (r : Run s) : Run { s with sourceCut := true }
  | sendLate {s} (r : Run s) (h : s.sourceCut = true) (x : Message) :
      Run { s with late := s.late ++ [x] }
  | request {s} (r : Run s) :
      Run { s with taken := true, saved := snapshot s }
  | receive {s x xs} (r : Run s) (head : s.pending = x :: xs) :
      Run { s with live := s.live ++ [x], pending := xs,
                   log := if s.taken then s.log ++ [x] else s.log }
  | marker {s} (r : Run s) (cut : s.sourceCut = true) (drained : s.pending = []) :
      Run { s with taken := true, saved := snapshot s, marked := true }
  | stamped {s x xs} (r : Run s) (cut : s.sourceCut = true)
      (drained : s.pending = []) (head : s.late = x :: xs) :
      Run { s with taken := true, saved := snapshot s, marked := true,
                   live := s.live ++ [x], late := xs }

theorem prefixAccounting {s} (r : Run s) :
    s.sent = snapshot s ++ s.log ++ s.pending ∧
    (s.taken = false → s.log = []) ∧
    (s.marked = true → s.sourceCut = true ∧ s.pending = [] ∧ s.taken = true) := by
  induction r with
  | start => simp [snapshot]
  | @send s r h x ih =>
    have unmarked : s.marked ≠ true := fun hm => Bool.noConfusion (h.symm.trans (ih.2.2 hm).1)
    simp [snapshot] at ih ⊢
    exact ⟨by rw [ih.1]; simp, ih.2.1, by simpa using unmarked⟩
  | source r ih => simp [snapshot] at ih ⊢; grind
  | sendLate r h x ih => exact ih
  | request r ih => simp [snapshot] at ih ⊢; grind
  | @receive s x xs r head ih =>
    have off : s.marked = false := by
      cases h : s.marked with
      | false => rfl
      | true => have := (ih.2.2 h).2.1; simp [head] at this
    cases t : s.taken <;> simp [snapshot, t, head, off] at ih ⊢ <;> simp_all
  | marker r cut drained ih => simp [snapshot, cut, drained] at ih ⊢; exact ih.1
  | stamped r cut drained head ih => simp [snapshot, cut, drained] at ih ⊢; exact ih.1

theorem causalCut {s} (r : Run s) (closed : s.marked = true) :
    s.sent = s.saved ++ s.log := by
  obtain ⟨eq, _, h⟩ := prefixAccounting r
  obtain ⟨_, empty, taken⟩ := h closed
  simpa [snapshot, empty, taken] using eq

/- A tree is an ordered roster, grouped by concatenation and arbitrarily
   nested owner boundaries. Each receiver owns its inbound channel logs.
   The roster permutation below requires each leaf exactly once. -/
inductive Tree (k : Nat) where
  | leaf (dst : Fin k)
  | join (left right : Tree k)
  | hub (epoch : Epoch) (children : Tree k)

variable {k : Nat}
abbrev Network (k : Nat) := Fin k → Fin k → Link

def roster : Tree k → List (Fin k)
  | .leaf dst => [dst]
  | .join l r => roster l ++ roster r
  | .hub _ t => roster t

def Complete (net : Network k) (wave : Epoch) : Tree k → Prop
  | .leaf dst => ∀ src, Run (net src dst) ∧ (net src dst).marked = true
  | .join l r => Complete net wave l ∧ Complete net wave r
  | .hub e t => e = wave ∧ Complete net e t

def owners : Tree k → List Epoch
  | .leaf _ => []
  | .join l r => owners l ++ owners r
  | .hub e t => e :: owners t

theorem oneEpoch {net : Network k} {wave} {t : Tree k} (ok : Complete net wave t) :
    ∀ e ∈ owners t, e = wave := by
  induction t generalizing wave with
  | leaf => simp [owners]
  | join l r il ir =>
    intro e h
    rcases List.mem_append.mp h with hl | hr
    · exact il ok.1 e hl
    · exact ir ok.2 e hr
  | hub e t ih =>
    intro p h
    rcases List.mem_cons.mp h with head | tail
    · exact head.trans ok.1
    · exact (ih ok.2 p tail).trans ok.1

theorem nestedCut {net : Network k} {wave} {t : Tree k}
    (ok : Complete net wave t) (dst : Fin k) (member : dst ∈ roster t) (src : Fin k) :
    (net src dst).sent = (net src dst).saved ++ (net src dst).log := by
  induction t generalizing wave with
  | leaf d =>
    simp [roster] at member
    subst d
    exact causalCut (ok src).1 (ok src).2
  | join l r il ir =>
    rcases List.mem_append.mp member with hl | hr
    · exact il ok.1 hl
    · exact ir ok.2 hr
  | hub e t ih => exact ih ok.2 member

def total {α : Type} (xs : List α) (f : α → Nat) := (xs.map f).sum

theorem totalAdd {α : Type} (xs : List α) (f g : α → Nat) :
    total xs (fun x => f x + g x) = total xs f + total xs g := by
  induction xs with
  | nil => rfl
  | cons x xs ih => simp [total] at ih ⊢; omega

theorem transpose {α : Type} (xs ys : List α) (f : α → α → Nat) :
    total xs (fun i => total ys (f i)) = total ys (fun j => total xs (fun i => f i j)) := by
  induction xs with
  | nil =>
    simp [total]
    induction ys with
    | nil => rfl
    | cons y ys ih => simpa using ih
  | cons x xs ih =>
    change total ys (f x) + total xs (fun i => total ys (f i)) =
      total ys (fun j => f x j + total xs (fun i => f i j))
    rw [totalAdd, ih]

def amount (xs : List Message) := total xs Message.amount

/- Local application law: each send debits its source and each delivery
   credits its destination. Transpose the debits to match the logs by
   receiver. There is no assumption of global balance or empty channels. -/
theorem conservation {net : Network k} {wave} {t : Tree k}
    (ok : Complete net wave t) (all : (roster t).Perm (List.finRange k))
    (initial balance : Fin k → Nat)
    (ledger : ∀ i, initial i + total (roster t) (fun j => amount (net j i).saved) =
                   balance i + total (roster t) (fun j => amount (net i j).sent)) :
    total (roster t) initial = total (roster t) balance +
      total (roster t) (fun i => total (roster t) (fun j => amount (net j i).log)) := by
  have split (i j : Fin k) : amount (net j i).sent =
      amount (net j i).saved + amount (net j i).log := by
    rw [nestedCut ok i (all.mem_iff.mpr (List.mem_finRange i)) j]
    simp [amount, total]
  have sum := congrArg (total (roster t)) (funext ledger)
  rw [totalAdd, totalAdd, transpose _ _ (fun i j => amount (net i j).sent)] at sum
  simp only [split, totalAdd] at sum
  omega

/- Durable member projection. A zero high is an unused slot. Requests
   from a different owner are busy. Its marker/stamp can raise a fence
   without joining the wave. A newer counter can replace its own wave.
   Replays and refusals leave this projection unchanged. -/
structure Member where
  active : List Epoch := []
  high : Nat → Nat := fun _ => 0

def room (s : Member) (e : Epoch) : Prop :=
  s.high e.owner > 0 ∨
    ∃ owners : List Nat, owners.length < 4 ∧ ∀ i, s.high i > 0 → i ∈ owners

def allows (s : Member) (e : Epoch) : Prop :=
  room s e ∧ s.high e.owner < e.counter ∧
  ∀ old ∈ s.active, old.owner = e.owner ∧ old.counter < e.counter

def raise (s : Member) (e : Epoch) : Member :=
  { s with high := fun i => if i = e.owner then max (s.high i) e.counter else s.high i }

def beginWave (s : Member) (e : Epoch) : Member := { raise s e with active := [e] }

def restart (s : Member) : Member := { s with active := [] }

inductive Step : Member → Member → Prop where
  | begin {s e} (ok : allows s e) : Step s (beginWave s e)
  | fence {s e} (space : room s e) (busy : ∃ p ∈ s.active, p.owner ≠ e.owner) :
      Step s (raise s e)
  | abandon {s e} (matchWave : e ∈ s.active) : Step s (restart s)
  | recover (s) : Step s (restart s)
  | unchanged (s) : Step s s

inductive History (s : Member) : Member → Prop where
  | refl : History s s
  | next {u v} (prior : History s u) (last : Step u v) : History s v

def Fits (s : Member) : Prop :=
  ∃ slots : List Nat, slots.length ≤ 4 ∧ ∀ i, s.high i > 0 → i ∈ slots

private theorem raiseFits {s e} (fit : Fits s) (space : room s e) : Fits (raise s e) := by
  rcases space with known | ⟨slots, small, cover⟩
  · obtain ⟨slots, bound, cover⟩ := fit
    refine ⟨slots, bound, fun i h => cover i ?_⟩
    by_cases same : i = e.owner
    · exact same.symm ▸ known
    · simpa [raise, same] using h
  · refine ⟨e.owner :: slots, by simp; omega, fun i h => ?_⟩
    by_cases same : i = e.owner
    · exact List.mem_cons.mpr (.inl same)
    · exact List.mem_cons.mpr (.inr (cover i (by simpa [raise, same] using h)))

theorem fourSlots {s} (r : History {} s) : Fits s := by
  induction r with
  | refl => exact ⟨[], by simp, by simp⟩
  | next prior last ih =>
    cases last with
    | begin ok => exact raiseFits ih ok.1
    | fence space _ => exact raiseFits ih space
    | abandon _ | recover | unchanged => exact ih

private theorem sameMember {xs : List Epoch} {a b : Epoch} (h : xs.length ≤ 1)
    (ha : a ∈ xs) (hb : b ∈ xs) : a = b := by
  cases xs with
  | nil => simp at ha
  | cons x xs =>
    cases xs <;> simp_all

theorem singleOpen {s} (r : History {} s) :
    s.active.length ≤ 1 ∧ ∀ e ∈ s.active, s.high e.owner = e.counter := by
  induction r with
  | refl => simp
  | next prior last ih =>
    cases last with
    | begin ok => simp [beginWave, raise, Nat.max_eq_right (Nat.le_of_lt ok.2.1)]
    | fence space busy =>
      obtain ⟨p, hp, other⟩ := busy
      refine ⟨ih.1, ?_⟩
      intro e he
      have eq : e = p := sameMember ih.1 he hp
      subst e
      simp [raise, other, ih.2 p hp]
    | abandon _ | recover => simp [restart]
    | unchanged => exact ih

theorem competingRoot {s : Member} {p e : Epoch} (held : p ∈ s.active)
    (foreign : p.owner ≠ e.owner) : ¬allows s e :=
  fun ok => foreign (ok.2.2 p held).1

theorem monotone {s t : Member} (h : History s t) (i : Nat) : s.high i ≤ t.high i := by
  induction h with
  | refl => exact Nat.le_refl _
  | next prior last ih =>
    apply Nat.le_trans ih
    cases last <;> simp [restart, beginWave, raise] <;> split <;> omega

theorem fenced {s t : Member} {e retry : Epoch} (ok : allows s e)
    (later : History (beginWave s e) t) (same : retry.owner = e.owner)
    (stale : retry.counter ≤ e.counter) : ¬allows t retry := by
  have h := monotone later e.owner
  simp [beginWave, raise, Nat.max_eq_right (Nat.le_of_lt ok.2.1)] at h
  intro allowed
  have newer := allowed.2.1
  rw [same] at newer
  omega

theorem restartFence (s : Member) (e : Epoch) (old : e.counter ≤ s.high e.owner) :
    (restart s).active = [] ∧ ¬allows (restart s) e :=
  ⟨rfl, fun ok => Nat.not_lt_of_ge old ok.2.1⟩

#print axioms prefixAccounting
#print axioms causalCut
#print axioms oneEpoch
#print axioms nestedCut
#print axioms totalAdd
#print axioms transpose
#print axioms conservation
#print axioms fourSlots
#print axioms singleOpen
#print axioms competingRoot
#print axioms monotone
#print axioms fenced
#print axioms restartFence

end CutGroup

open Lean in
run_cmd do
  let allowed := #[`propext, `Classical.choice, `Quot.sound]
  let env ← getEnv
  for (name, info) in env.constants.map₂.toList do
    if info.isAxiom then throwError "unexpected axiom {name}"
    if let .thmInfo _ := info then
      for axiomName in ← collectAxioms name do
        unless allowed.contains axiomName do
          throwError "{name} depends on unexpected axiom {axiomName}"
