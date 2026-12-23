import Lean

set_option warningAsError true

/- Abstract ownership projection only. The register supplies lawful durable
Permit and Continue claims, fresh holders and a linearizable conditional head.
A Store commit includes its durability barrier. Topology can change arbitrarily
between these events. FleetRefinement proves the separate register-to-Veil step. -/
namespace FleetProjection

variable {ι α : Type}

structure Head (ι : Type) where
  epoch : Nat
  holder : ι
  writer : ι
  originAttempt : Option ι
  permitEpoch : Nat
  permitAttempt : Option ι

structure Claim (ι : Type) where
  epoch : Nat
  holder : ι
  attempt : ι
  fresh : ι
  target : ι
  permit : Bool

structure State (ι α : Type) where
  topology : α
  head : Head ι
  inflight : List (Claim ι)
  durable : List ι
  acknowledgments : List ι

def install (h : Head ι) (c : Claim ι) : Head ι :=
  ⟨h.epoch + 1, c.fresh, if c.permit then c.target else h.writer, some c.attempt,
   if c.permit then h.epoch + 1 else h.permitEpoch,
   if c.permit then some c.attempt else h.permitAttempt⟩

inductive Event (ι : Type) where
  | topology | receipt | crash | refuse | issue | win (c : Claim ι) | commit | acknowledge

inductive Step (replay : Bool) (authorized : Claim ι → Prop) (s : State ι α) :
    Event ι → State ι α → Prop
  | topology (x : α) : Step replay authorized s .topology {s with topology := x}
  | receipt (x : α) : Step replay authorized s .receipt {s with topology := x}
  | crash (x : α) : Step replay authorized s .crash {s with topology := x, inflight := []}
  | refuse : Step replay authorized s .refuse s
  | issue (c : Claim ι) (grant : authorized c)
      (expect : c.epoch = s.head.epoch ∧ c.holder = s.head.holder)
      (same : c.permit = false → c.target = s.head.writer) :
      Step replay authorized s .issue {s with inflight := c :: s.inflight}
  | cas (c : Claim ι) (rest : List (Claim ι)) (pending : s.inflight.Perm (c :: rest))
      (matchHead : (c.epoch = s.head.epoch ∧ c.holder = s.head.holder) ∨ replay = true) :
      Step replay authorized s (.win c) {s with head := install s.head c, inflight := rest}
  | commit (op : ι) (epoch : Nat) (holder : ι)
      (fence : epoch = s.head.epoch ∧ holder = s.head.holder) :
      Step replay authorized s .commit {s with durable := op :: s.durable}
  | acknowledge (op : ι) (proof : op ∈ s.durable) :
      Step replay authorized s .acknowledge {s with acknowledgments := op :: s.acknowledgments}

inductive Reach (replay : Bool) (authorized : Claim ι → Prop) : State ι α → Prop
  | init (x : α) (holder writer : ι) :
      Reach replay authorized ⟨x, ⟨1, holder, writer, none, 0, none⟩, [], [], []⟩
  | next {s e t} : Reach replay authorized s → Step replay authorized s e t → Reach replay authorized t

def Inv (authorized : Claim ι → Prop) (s : State ι α) :=
  (∀ c ∈ s.inflight, authorized c) ∧ (∀ op ∈ s.acknowledgments, op ∈ s.durable)

theorem invariant {authorized : Claim ι → Prop} {s : State ι α}
    (h : Reach false authorized s) : Inv authorized s := by
  induction h with
  | init => simp [Inv]
  | next _ step ih =>
    obtain ⟨claims, receipts⟩ := ih
    cases step with
    | topology | receipt | refuse => exact ⟨claims, receipts⟩
    | crash => exact ⟨by simp, receipts⟩
    | issue _ grant _ _ => exact ⟨by simp [grant]; exact claims, receipts⟩
    | cas _ _ pending _ =>
      exact ⟨fun _ h => claims _ (pending.mem_iff.mpr (List.mem_cons_of_mem _ h)), receipts⟩
    | commit => exact ⟨claims, fun op h => List.mem_cons_of_mem _ (receipts op h)⟩
    | acknowledge _ proof => exact ⟨claims, by simp [proof]; exact receipts⟩

def Winning (authorized : Claim ι → Prop) (s : State ι α) (c : Claim ι) (h : Head ι) :=
  c ∈ s.inflight ∧ authorized c ∧ c.epoch = s.head.epoch ∧ c.holder = s.head.holder ∧
  h.epoch = c.epoch + 1 ∧ h.holder = c.fresh ∧ h.originAttempt = some c.attempt ∧
  (if c.permit then
    h.writer = c.target ∧ h.permitEpoch = h.epoch ∧ h.permitAttempt = some c.attempt
   else
    h.writer = s.head.writer ∧ h.permitEpoch = s.head.permitEpoch ∧
      h.permitAttempt = s.head.permitAttempt)

def Projects (authorized : Claim ι → Prop) (s : State ι α) (e : Event ι) (t : State ι α) :=
  match e with
  | .win c => Winning authorized s c t.head
  | .topology | .receipt | .refuse | .crash =>
    t.head = s.head ∧ t.durable = s.durable ∧ t.acknowledgments = s.acknowledgments
  | _ => t.head = s.head

theorem TransportPreservesWriter {authorized : Claim ι → Prop} {s t : State ι α} {e : Event ι}
    (reachable : Reach false authorized s) (step : Step false authorized s e t) :
    Projects authorized s e t ∧ Inv authorized t := by
  refine ⟨?_, invariant (.next reachable step)⟩
  cases step with
  | cas c _ pending guard =>
    have mem := pending.mem_iff.mpr List.mem_cons_self
    simp at guard
    refine ⟨mem, (invariant reachable).1 c mem, guard.1, guard.2, ?_⟩
    cases b : c.permit <;> simp [install, b, guard.1]
  | _ => simp [Projects]

theorem ReplayNegative :
    ∃ (s t : State Nat Unit) (c : Claim Nat), Reach true (fun _ => True) s ∧
      Step true (fun _ => True) s (.win c) t ∧ s.head.writer ≠ t.head.writer ∧
      ¬ Projects (fun _ => True) s (.win c) t := by
  let old : Claim Nat := ⟨1, 0, 1, 1, 1, true⟩
  let winner : Claim Nat := ⟨1, 0, 2, 2, 2, true⟩
  have genesis := Reach.init (replay := true) (authorized := fun _ => True) () (0 : Nat) 0
  have a := Reach.next genesis (.issue old trivial ⟨rfl, rfl⟩ (by simp [old]))
  have b := Reach.next a (.issue winner trivial ⟨rfl, rfl⟩ (by simp [winner]))
  have moved := Reach.next b (.cas winner [old] (.refl _) (.inl ⟨rfl, rfl⟩))
  exact ⟨_, _, old, moved, .cas old [] (.refl _) (.inr rfl), by decide +kernel,
    by simp [Projects, Winning, install, old, winner]⟩

end FleetProjection
