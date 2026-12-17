import Lean

set_option warningAsError true

/- One local recipient, arbitrary peers and grants. Verified answers stand for
complete signed snapshots released after a fenced durable batch. We assume
honest approved hosts, authentication, fresh boot identities and a local
suspend-inclusive clock. Uncertainty invalidates the boot. Network must expose
the queued identity, final cancellable guard and actual effect independently
of result delivery. Policy includes current pins, tenure, carrier consent,
profile, session, reservation and operation deadline at the sampled instant. -/
namespace FleetAuthority

variable {ι : Type}

def maxWord : Nat := 2^64 - 1

def checkedAdd (x y : Nat) : Option Nat := if x + y ≤ maxWord then some (x + y) else none

theorem WordBoundary :
    checkedAdd 0 0 = some 0 ∧ checkedAdd 0 maxWord = some maxWord ∧
    checkedAdd maxWord 0 = some maxWord ∧ checkedAdd maxWord 1 = none := by decide

inductive Purpose (ι : Type) where
  | reader
  | origin (binding : ι)

structure Scope (ι : Type) where
  fleet : ι
  place : ι
  key : ι
  serving : ι
  servingIncarnation : Nat
  peer : ι
  peerIncarnation : Nat
  tenure : Nat
  holder : ι
  purpose : Purpose ι

structure Challenge where
  boot : Nat
  serial : Nat
  transfer : Nat

structure Pending where
  q : Challenge
  first : Nat
  anchor : Nat

structure Answer (ι : Type) where
  q : Challenge
  controller : Nat
  revision : Nat
  grant : Scope ι → Option Nat

structure Certificate (ι : Type) where
  answer : Answer ι
  outstanding : Challenge
  first : Nat
  deadline : Nat

inductive Kind where
  | register | send | frame | switch

structure Token (ι : Type) where
  scope : Scope ι
  epoch : Nat
  boot : Nat
  transfer : Nat
  connection : Nat
  path : ι
  generation : Nat
  session : ι
  intent : ι
  kind : Kind

structure Policy (ι : Type) where
  authenticated : Scope ι → Prop
  currentTenure : Scope ι → Prop
  allowedCarrier : Scope ι → ι → Prop
  ready : Token ι → Nat → Prop

structure State (ι : Type) where
  boot : Nat := 0
  now : Nat := 0
  transfer : Nat := 0
  serial : Nat := 0
  pending : Option Pending := none
  cert : Option (Certificate ι) := none
  controller : Nat := 0
  revision : Nat := 0
  floor : Scope ι → Nat := fun _ => 0
  withdrawn : List (Scope ι × Nat) := []
  connection : Nat := 0
  live : Bool := false
  generation : Nat := 0
  carrier : Option ι := none
  policy : Policy ι := ⟨fun _ => False, fun _ => False, fun _ _ => False, fun _ _ => False⟩
  queued : Option (Token ι) := none
  result : Option (Token ι × Bool) := none

def current (s : State ι) : Challenge := ⟨s.boot, s.serial, s.transfer⟩

def Matches (s : State ι) (x : Token ι) :=
  s.live ∧ x.boot = s.boot ∧ x.transfer = s.transfer ∧
  x.connection = s.connection ∧ x.generation = s.generation ∧ s.carrier = some x.path ∧
  s.policy.authenticated x.scope ∧ s.policy.currentTenure x.scope ∧
  s.policy.allowedCarrier x.scope x.path ∧ s.policy.ready x s.now

def Guard (s : State ι) (x : Token ι) :=
  Matches s x ∧ s.floor x.scope < x.epoch ∧
    ∃ c, s.cert = some c ∧ c.answer.grant x.scope = some x.epoch ∧ s.now < c.deadline

def Aligned (s : State ι) (c : Certificate ι) :=
  c.answer.q = c.outstanding ∧ c.answer.q.boot = s.boot ∧ c.answer.q.transfer = s.transfer ∧
  c.answer.revision = s.revision ∧ c.answer.controller = s.controller

def Bound (lease : Nat) (c : Certificate ι) :=
  c.deadline ≤ c.first + lease ∧ c.deadline ≤ maxWord

def Inv (verified : Answer ι → Prop) (lease : Nat) (s : State ι) :=
  (∀ p, s.pending = some p → p.q = current s ∧ p.anchor = p.first) ∧
  (∀ c, s.cert = some c → verified c.answer ∧ Aligned s c ∧ Bound lease c) ∧
  (∀ k n, (k, n) ∈ s.withdrawn → n ≤ s.floor k)

inductive Fault where
  | clean | receipt | retry | reuse | queue | close
  deriving DecidableEq

def install (f : Fault) (lease : Nat) (s : State ι) (p : Pending) (a : Answer ι) :=
  let anchor := if f = .receipt then s.now else p.anchor
  {s with pending := none, revision := a.revision, controller := a.controller,
          cert := some ⟨a, p.q, p.first, anchor + lease⟩}

noncomputable def raiseFloor (old : Scope ι → Nat) (k : Scope ι) (n : Nat) (j : Scope ι) : Nat := by
  classical
  exact if k = j then max (old j) n else old j

inductive Event (ι : Type) where
  | internal | lost (g : Nat) | refuse (x : Token ι) | effect (x : Token ι) | deliver (x : Token ι) (ok : Bool)

inductive Step (f : Fault) (verified : Answer ι → Prop) (lease : Nat) (s : State ι) :
    Event ι → State ι → Prop
  | challenge :
      Step f verified lease s .internal
        {s with serial := s.serial + 1,
                pending := some ⟨⟨s.boot, s.serial + 1, s.transfer⟩, s.now, s.now⟩}
  | retry (p) (sent : s.pending = some p) :
      Step f verified lease s .internal
        {s with pending := some {p with anchor := if f = .retry then s.now else p.anchor}}
  | confirm (p : Pending) (a : Answer ι) (sent : s.pending = some p)
      (auth : verified a) (matchQ : a.q = p.q ∨ (f = .reuse ∧ a.q.boot = p.q.boot))
      (monotone : s.controller ≤ a.controller ∧ s.revision ≤ a.revision)
      (fits : checkedAdd p.anchor lease = some (p.anchor + lease))
      (early : s.now < p.anchor + lease) :
      Step f verified lease s .internal (install f lease s p a)
  | tick (n) (later : s.now ≤ n) (fits : n ≤ maxWord) :
      Step f verified lease s .internal {s with now := n}
  | restartOrUncertain :
      Step f verified lease s .internal
        {s with boot := s.boot + 1, serial := 0, now := 0, pending := none, cert := none,
                live := false, carrier := none}
  | transfer :
      Step f verified lease s .internal
        {s with transfer := s.transfer + 1, pending := none, cert := none}
  | withdraw (k n) :
      Step f verified lease s .internal
        {s with floor := raiseFloor s.floor k n, withdrawn := (k, n) :: s.withdrawn}
  | connect (path : ι) (policy) :
      Step f verified lease s .internal
        {s with connection := s.connection + 1, live := true, carrier := some path,
                generation := 0, policy := policy}
  | pathChanged (path : ι) (policy) :
      Step f verified lease s .internal
        {s with generation := s.generation + 1, carrier := some path, policy := policy}
  | changePolicy (policy) :
      Step f verified lease s .internal {s with policy := policy}
  | lost (g : Nat) :
      Step f verified lease s (.lost g) {s with live := if g = s.connection ∨ f = .close then false else s.live}
  | enqueue (x) (empty : s.queued = none ∧ s.result = none) (ready : Guard s x) :
      Step f verified lease s .internal {s with queued := some x}
  | use (x) (queued : s.queued = some x) (ready : Guard s x ∨ f = .queue) :
      Step f verified lease s (.effect x) {s with queued := none, result := some (x, true)}
  | refuse (x) (queued : s.queued = some x) :
      Step f verified lease s (.refuse x) {s with queued := none, result := some (x, false)}
  | deliver (x ok) (result : s.result = some (x, ok)) :
      Step f verified lease s (.deliver x ok) {s with result := none}
  | reject : Step f verified lease s .internal s

inductive Reach (f : Fault) (verified : Answer ι → Prop) (lease : Nat) : State ι → Prop
  | init : Reach f verified lease {}
  | next {s e t} : Reach f verified lease s → Step f verified lease s e t → Reach f verified lease t

variable {verified : Answer ι → Prop} {lease : Nat} {s t : State ι} {e : Event ι}

theorem preserve (h : Step .clean verified lease s e t) (ih : Inv verified lease s) :
    Inv verified lease t := by
  classical
  obtain ⟨waiting, approved, floors⟩ := ih
  cases h with
  | challenge => exact ⟨by simp [current], approved, floors⟩
  | retry p sent => exact ⟨by simpa [current] using waiting p sent, approved, floors⟩
  | confirm p a sent auth matchQ _ fits _ =>
    have eq := waiting p sent
    simp at matchQ
    simp [checkedAdd] at fits
    refine ⟨by simp [install], ?_, floors⟩
    simp [install, Aligned, Bound, auth, matchQ, eq.1, current, eq.2, eq.2 ▸ fits]
  | restartOrUncertain | transfer => exact ⟨by simp, by simp, floors⟩
  | withdraw k n =>
    refine ⟨waiting, approved, ?_⟩
    intro j m mem
    rcases List.mem_cons.mp mem with eq | old
    · obtain ⟨rfl, rfl⟩ := Prod.mk.inj eq
      simp [raiseFloor]; omega
    · have le := floors j m old
      simp only [raiseFloor]
      split <;> omega
  | _ => exact ⟨waiting, approved, floors⟩

theorem inductiveSafety (h : Reach .clean verified lease s) : Inv verified lease s := by
  induction h with
  | init => simp [Inv]
  | next _ step ih => exact preserve step ih

theorem RenewalBound (h : Reach .clean verified lease s) {c : Certificate ι}
    (installed : s.cert = some c) : Bound lease c :=
  ((inductiveSafety h).2.1 c installed).2.2

def Authorized (verified : Answer ι → Prop) (lease : Nat) (s : State ι) (x : Token ι) :=
  Matches s x ∧ s.floor x.scope < x.epoch ∧
    ∃ c, s.cert = some c ∧ verified c.answer ∧ Aligned s c ∧
      c.answer.grant x.scope = some x.epoch ∧ s.now < c.deadline ∧ s.now < c.first + lease

theorem AuthorizedUse (h : Reach .clean verified lease s) {x : Token ι}
    (act : Step .clean verified lease s (.effect x) t) : Authorized verified lease s x := by
  cases act with
  | use _ _ guard =>
    rcases guard with guard | fault
    case inr => contradiction
    obtain ⟨link, above, c, installed, grant, live⟩ := guard
    obtain ⟨auth, aligned, bound⟩ := (inductiveSafety h).2.1 c installed
    exact ⟨link, above, c, installed, auth, aligned, grant, live, Nat.lt_of_lt_of_le live bound.1⟩

theorem NoRevival (h : Reach .clean verified lease s) :
    (∀ c, s.cert = some c → Aligned s c) ∧
    (∀ x u, Step .clean verified lease s (.effect x) u →
      ∀ n, (x.scope, n) ∈ s.withdrawn → n < x.epoch) := by
  refine ⟨fun c hc => ((inductiveSafety h).2.1 c hc).2.1, ?_⟩
  intro x u act n known
  exact Nat.lt_of_le_of_lt ((inductiveSafety h).2.2 _ _ known) (AuthorizedUse h act).2.1


theorem emptyUntilConfirmed (h : Reach .clean verified lease s) (empty : s.cert = none)
    (x : Token ι) : ¬ Step .clean verified lease s (.effect x) t := by
  intro act
  obtain ⟨c, installed, _⟩ := (AuthorizedUse h act).2.2
  simp [empty] at installed

theorem GenerationIsolation (g : Nat) (old : g ≠ s.connection)
    (step : Step .clean verified lease s (.lost g) t) : t = s := by
  cases step
  simp [old]

theorem SiblingIsolation (n : Nat) (withdrawn : Scope ι) (x : Token ι)
    (other : withdrawn ≠ x.scope) (ready : Guard s x) :
    Guard {s with floor := raiseFloor s.floor withdrawn n,
                  withdrawn := (withdrawn, n) :: s.withdrawn} x := by
  exact ⟨ready.1, by simpa [raiseFloor, other] using ready.2.1, ready.2.2⟩

def offer : Answer Unit := ⟨⟨0, 1, 0⟩, 1, 1, fun _ => some 1⟩
def signed (a : Answer Unit) := a = offer
def first : Pending := ⟨offer.q, 0, 0⟩
def token : Token Unit :=
  ⟨⟨(), (), (), (), 1, (), 1, 1, (), .reader⟩, 1, 0, 0, 1, (), 0, (), (), .switch⟩
def permitted : Policy Unit := ⟨fun _ => True, fun _ => True, fun _ _ => True, fun _ _ => True⟩

theorem ReceiptNegative :
    ∃ s c, Reach .receipt signed 3 s ∧ s.cert = some c ∧ ¬ Bound 3 c := by
  have sent := Reach.next (verified := signed) (f := .receipt) (lease := 3) .init .challenge
  have delayed := Reach.next sent (.tick 1 (by decide) (by decide))
  exact ⟨_, _, .next delayed (.confirm first offer rfl rfl (.inl rfl) (by decide) rfl (by decide)),
    rfl, by simp [Bound, first]⟩

theorem RetryNegative :
    ∃ s c, Reach .retry signed 3 s ∧ s.cert = some c ∧ ¬ Bound 3 c := by
  have sent := Reach.next (verified := signed) (f := .retry) (lease := 3) .init .challenge
  have delayed := Reach.next sent (.tick 1 (by decide) (by decide))
  have reset := Reach.next delayed (.retry first rfl)
  exact ⟨_, _, .next reset (.confirm {first with anchor := 1} offer rfl rfl (.inl rfl)
    (by decide) rfl (by decide)), rfl, by simp [Bound, first]⟩

theorem ReuseNegative :
    ∃ s c, Reach .reuse signed 3 s ∧ s.cert = some c ∧ ¬ Aligned s c := by
  have sent := Reach.next (verified := signed) (f := .reuse) (lease := 3) .init .challenge
  have expired := Reach.next sent (.tick 3 (by decide) (by decide))
  have replacement := Reach.next expired .challenge
  exact ⟨_, _, .next replacement (.confirm ⟨⟨0, 2, 0⟩, 3, 3⟩ offer rfl rfl
    (.inr ⟨rfl, rfl⟩) (by decide) rfl (by decide)), rfl, by simp [install, Aligned, offer]⟩

theorem QueueNegative :
    ∃ s t, Reach .queue signed 3 s ∧ Step .queue signed 3 s (.effect token) t ∧
      (token.scope, token.epoch) ∈ s.withdrawn ∧ ¬ Authorized signed 3 s token := by
  have sent := Reach.next (verified := signed) (f := .queue) (lease := 3) .init .challenge
  have ok := Reach.next sent (.confirm first offer rfl rfl (.inl rfl) (by decide) rfl (by decide))
  have link := Reach.next ok (.connect () permitted)
  have queued := Reach.next link (.enqueue token ⟨rfl, rfl⟩
    (by simp [Guard, Matches, permitted, token, install, offer, first]))
  have revoked := Reach.next queued (.withdraw token.scope token.epoch)
  exact ⟨_, _, revoked, .use _ rfl (.inr rfl), List.mem_cons_self,
    fun h => by have bad := h.2.1; simp [raiseFloor, token, install] at bad⟩

theorem CloseNegative :
    ∃ s t, Reach .close signed 3 s ∧ Step .close signed 3 s (.lost 1) t ∧
      s.live ∧ s.connection = 2 ∧ t.live = false := by
  have one := Reach.next (verified := signed) (f := .close) (lease := 3) .init (.connect () permitted)
  have two := Reach.next one (.connect () permitted)
  exact ⟨_, _, two, .lost 1, rfl, rfl, rfl⟩

end FleetAuthority
