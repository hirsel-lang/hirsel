/-!
One live sequence row of CONC-15. Admission sees the logical charge. The
allocator sees the requested extent, which can differ even before rounding.
A step covers the whole commit under the channel lock or before publication.
The model takes queue ordering, cancellation and helper outcome as inputs.
-/
namespace Hirsel.CoreIR.Own.ShippingBinding.Transfer

structure Block where
  base : Nat
  releaseKey : Nat
  observer : Nat
  stride : Nat
  width : Nat
  extent : Nat
  charge : Nat

/-- External facts about ordinary storage. Observation is indexed by the
worker and the list of physical discards, independent of unit teardown. -/
structure Allocator where
  independentBase : Block → Prop
  compatibleLayout : Block → Prop
  noOutstandingAccess : Block → Prop
  inspect : Block → Nat → List Nat → Option Block

structure AllocatorLifetime (a : Allocator) (b : Block) : Prop where
  ordinary : a.independentBase b
  aligned : a.compatibleLayout b
  exclusive : a.noOutstandingAccess b
  survivesSenderExit : ∀ worker, a.inspect b worker [] = some b
  remoteDiscard : ∀ worker observer, a.inspect b observer [worker] = none

inductive User where
  | sender | receiver
deriving DecidableEq

inductive Site where
  | localUnit (u : User)
  | queue | helper | handoff
deriving DecidableEq

def Site.writable : Site → Bool
  | .localUnit _ | .helper => true
  | .queue | .handoff => false

inductive Payer where
  | unit (u : User)
  | child
deriving DecidableEq

def Site.payer : Site → Option Payer
  | .localUnit u => some (.unit u)
  | .queue => none
  | .helper | .handoff => some .child

structure Wallet where
  free : Nat
  pending : Nat

def Wallet.drain (w : Wallet) : Wallet := ⟨w.free + w.pending, 0⟩

structure Refund where
  generation : Nat
  payer : Payer
  bytes : Nat
deriving DecidableEq

structure Ledger where
  sender : Wallet
  receiver : Wallet
  child : Wallet
  room : Nat
  reserved : Nat
  cores : Nat
  lent : Nat
  issued : List Refund

def Ledger.balance (l : Ledger) (u : User) : Wallet :=
  match u with
  | .sender => l.sender
  | .receiver => l.receiver

def Ledger.total (l : Ledger) : Nat :=
  l.sender.free + l.sender.pending + l.receiver.free + l.receiver.pending +
    l.child.free + l.child.pending + l.room + l.reserved

def Ledger.post (l : Ledger) (g n : Nat) (payer : Option Payer) : Ledger :=
  match payer with
  | none => l
  | some p =>
    let booked := { l with issued := ⟨g, p, n⟩ :: l.issued }
    match p with
    | .unit .sender => { booked with sender.pending := l.sender.pending + n }
    | .unit .receiver => { booked with receiver.pending := l.receiver.pending + n }
    | .child => { booked with child.pending := l.child.pending + n }

def Ledger.drain (l : Ledger) : Payer → Ledger
  | .unit .sender => { l with sender := l.sender.drain }
  | .unit .receiver => { l with receiver := l.receiver.drain }
  | .child => { l with child := l.child.drain }

/-- The closed child forwards remaining credit to its parent. On join the
live charge stays outstanding until the result is given up. -/
def Ledger.close (l : Ledger) : Ledger :=
  { l with
    sender.free := l.sender.free + l.child.drain.free + l.reserved,
    child := ⟨0, 0⟩, reserved := 0, cores := l.cores + l.lent, lent := 0 }

inductive Refusal where
  | full | closed | bounds | capacity (requested available : Nat)
  | cancelledWait | failedHelper | cancelledHelper
deriving DecidableEq

inductive Outcome where
  | success | failed | cancelled

inductive Crossing where
  | send (fromUnit : User) (limit : Nat) (openChannel slotReady cancelled : Bool)
  | receive (toUnit : User) (cancelled : Bool)
  | input (budget resultSize : Nat) (dedicated : Bool)
  | result (status : Outcome)

def Crossing.source : Crossing → Site
  | .send u .. => .localUnit u
  | .receive .. => .queue
  | .input .. => .localUnit .sender
  | .result .. => .helper

def Crossing.dest : Crossing → Site
  | .send .. => .queue
  | .receive u _ => .localUnit u
  | .input .. => .helper
  | .result .. => .handoff

def Crossing.check (l : Ledger) (n : Nat) : Crossing → Option Refusal
  | .send _ limit opened ready cancelled =>
    if cancelled then some .cancelledWait
    else if !opened then some .closed
    else if limit < n then some .bounds
    else if !ready || l.room < n then some .full
    else none
  | .receive u cancelled =>
    if cancelled then some .cancelledWait
    else if (l.balance u).free < n then some (.capacity n (l.balance u).free)
    else none
  | .input budget size dedicated =>
    let total := 288 + size + budget
    if dedicated && l.cores == 0 then some (.capacity 1 0)
    else if l.sender.free < total then some (.capacity total l.sender.free)
    else if budget < n then some (.capacity n budget)
    else none
  | .result .success => none
  | .result .failed => some .failedHelper
  | .result .cancelled => some .cancelledHelper

def Crossing.fund (l : Ledger) (n : Nat) : Crossing → Ledger
  | .send .. => { l with room := l.room - n }
  | .receive .sender _ => { l with sender.free := l.sender.free - n, room := l.room + n }
  | .receive .receiver _ => { l with receiver.free := l.receiver.free - n, room := l.room + n }
  | .input budget size dedicated =>
    let loan := if dedicated then 1 else 0
    { l with
      sender.free := l.sender.free - (288 + size + budget),
      child.free := l.child.free + (budget - n), reserved := l.reserved + 288 + size,
      cores := l.cores - loan, lent := l.lent + loan }
  | .result _ => { l with child := ⟨l.child.drain.free - n, 0⟩ }

abbrev Slots := Site → Option Nat

def erase (slots : Slots) (src : Site) : Slots :=
  fun i => if i = src then none else slots i

def move (slots : Slots) (src dst : Site) (g : Nat) : Slots :=
  fun i => if i = dst then some g else erase slots src i

structure State where
  block : Block
  value : List Nat
  capacity : Nat
  generation : Nat
  slots : Slots
  ledger : Ledger
  discards : List Nat

def State.holds (s : State) (i : Site) : Prop := s.slots i = some s.generation

def State.writer (s : State) (i : Site) : Prop := s.holds i ∧ i.writable = true

def State.commit (s : State) (c : Crossing) : State :=
  let posted := s.ledger.post s.generation s.block.charge c.source.payer
  { s with
    slots := move s.slots c.source c.dest (s.generation + 1),
    generation := s.generation + 1, ledger := c.fund posted s.block.charge }

def State.attempt (s : State) (c : Crossing) : Option Refusal × State :=
  match c.check s.ledger s.block.charge with
  | some reason => (some reason, s)
  | none => (none, s.commit c)

def State.join (s : State) : State :=
  { s with
    slots := move s.slots .handoff (.localUnit .sender) s.generation,
    ledger := s.ledger.close }

def State.cleanup (s : State) (src : Site) (worker : Nat) : State :=
  let l := s.ledger.post s.generation s.block.charge src.payer
  let settled := match src with
    | .queue => { l with room := l.room + s.block.charge }
    | .helper | .handoff => l.close
    | .localUnit _ => l
  { s with
    slots := erase s.slots src, discards := worker :: s.discards,
    generation := s.generation + 1, ledger := settled }

structure Entry where
  block : Block
  value : List Nat
  capacity : Nat
  exactCapacity : capacity = value.length
  sender : Wallet
  receiver : Wallet
  room : Nat
  cores : Nat
  nonempty : value ≠ []
  extent : block.extent = value.length * block.stride
  charge : block.charge = (value.length * block.width + 7) / 8 * 8

def onlySlot (i : Site) (g : Nat) : Slots := fun j => if j = i then some g else none

def Entry.start (e : Entry) : State :=
  ⟨e.block, e.value, e.capacity, 0, onlySlot (.localUnit .sender) 0,
    ⟨e.sender, e.receiver, ⟨0, 0⟩, e.room, 0, e.cores, 0, []⟩, []⟩

inductive Reached (e : Entry) : State → Prop where
  | start : Reached e e.start
  | transfer {s t c r} : Reached e s → s.holds c.source → s.attempt c = (r, t) → Reached e t
  | write {s i v} : Reached e s → s.writer i → v.length = s.value.length →
      Reached e { s with value := v }
  | drain {s} (p : Payer) : Reached e s → Reached e { s with ledger := s.ledger.drain p }
  | join {s} : Reached e s → s.holds .handoff → Reached e s.join
  | drop {s i w} : Reached e s → s.holds i → Reached e (s.cleanup i w)

theorem refusal_identity {s t : State} {c : Crossing} {r : Refusal}
    (h : s.attempt c = (some r, t)) : t = s := by
  unfold State.attempt at h
  split at h <;> simp_all

private theorem admitted {p : Prop} [Decidable p] {r : Refusal} {f : Option Refusal} :
    (if p then some r else f) = none ↔ ¬p ∧ f = none := by split <;> simp_all

private theorem funded (s : State) (c : Crossing) (ok : c.check s.ledger s.block.charge = none) :
    (s.commit c).ledger.total = s.ledger.total ∧
    (s.commit c).ledger.cores + (s.commit c).ledger.lent = s.ledger.cores + s.ledger.lent := by
  cases c with
  | send u _ _ _ _ =>
    cases u <;> simp [Crossing.check, admitted] at ok <;>
      simp [State.commit, Crossing.source, Site.payer, Ledger.post, Crossing.fund, Ledger.total] <;> omega
  | receive u _ =>
    simp [Crossing.check, admitted] at ok
    cases u <;> simp [Ledger.balance] at ok <;>
      simp [State.commit, Crossing.source, Site.payer, Ledger.post, Crossing.fund, Ledger.total] <;> omega
  | input _ _ d =>
    cases d <;> simp [Crossing.check, admitted] at ok <;>
      simp [State.commit, Crossing.source, Site.payer, Ledger.post, Crossing.fund, Ledger.total] <;> omega
  | result _ =>
    simp [State.commit, Crossing.source, Site.payer, Ledger.post, Crossing.fund,
      Ledger.total, Wallet.drain] <;> omega

variable {e : Entry} {s t : State} {i : Site} {c : Crossing}

private theorem committed (h : s.attempt c = (none, t)) :
    c.check s.ledger s.block.charge = none ∧ t = s.commit c := by
  unfold State.attempt at h
  split at h <;> simp_all

private theorem erased (i : Site) (g : Nat) :
    erase (onlySlot i g) i = fun _ => none := by
  funext j
  simp [erase, onlySlot]

private theorem moved (i j : Site) (g k : Nat) :
    move (onlySlot i g) i j k = onlySlot j k := by
  unfold move
  rw [erased]
  rfl

private def History (g : Nat) (rs : List Refund) : Prop :=
  (rs.map Refund.generation).Nodup ∧ ∀ r ∈ rs, r.generation < g

private theorem History.post {l : Ledger} {g : Nat} (h : History g l.issued)
    (n : Nat) (p : Option Payer) : History (g + 1) (l.post g n p).issued := by
  have fresh : g ∉ l.issued.map Refund.generation := by
    intro hm
    obtain ⟨r, hr, he⟩ := List.mem_map.mp hm
    exact Nat.ne_of_lt (h.2 r hr) he
  have older : ∀ r ∈ l.issued, r.generation < g + 1 :=
    fun r hr => Nat.lt_succ_of_lt (h.2 r hr)
  cases p with
  | none => exact ⟨h.1, older⟩
  | some payer =>
    have add : History (g + 1) (⟨g, payer, n⟩ :: l.issued) := by
      simp [History, fresh, h.1]
      exact older
    cases payer with
    | unit u => cases u <;> exact add
    | child => exact add

private theorem commit_issued (s : State) (c : Crossing) :
    (s.commit c).ledger.issued =
      (s.ledger.post s.generation s.block.charge c.source.payer).issued := by
  cases c with
  | receive u _ => cases u <;> rfl
  | _ => rfl

private theorem cleanup_issued (s : State) (i : Site) (w : Nat) :
    (s.cleanup i w).ledger.issued =
      (s.ledger.post s.generation s.block.charge i.payer).issued := by
  cases i <;> rfl

/-- Prepaid room and spendable balances exclude the live payload. -/
def State.total (s : State) : Nat :=
  s.ledger.total + if s.discards.isEmpty then s.block.charge else 0

private structure Safe (e : Entry) (s : State) : Prop where
  backing : s.block = e.block
  capacity : s.capacity = e.value.length
  length : s.value.length = e.value.length
  custody : (s.discards = [] ∧ ∃ j, s.slots = onlySlot j s.generation) ∨
    (∃ w, s.discards = [w]) ∧ s.slots = fun _ => none
  funding : s.total = e.start.total
  loans : s.ledger.cores + s.ledger.lent = e.cores
  history : History s.generation s.ledger.issued

private theorem Safe.live (inv : Safe e s) (h : s.holds i) :
    s.discards = [] ∧ s.slots = onlySlot i s.generation := by
  rcases inv.custody with ⟨hd, j, hj⟩ | ⟨_, hj⟩
  · have eq : i = j := by simpa [State.holds, hj, onlySlot] using h
    exact ⟨hd, eq.symm ▸ hj⟩
  · simp [State.holds, hj] at h

private theorem cleanup_funded (w : Nat) (live : s.discards = []) (src : Site) :
    (s.cleanup src w).total = s.total ∧
    (s.cleanup src w).ledger.cores + (s.cleanup src w).ledger.lent =
      s.ledger.cores + s.ledger.lent := by
  cases src with
  | localUnit u =>
    cases u <;> simp [State.cleanup, State.total, Site.payer, Ledger.post, Ledger.total, live] <;> omega
  | queue => simp [State.cleanup, State.total, Site.payer, Ledger.post, Ledger.total, live] <;> omega
  | helper | handoff =>
    simp [State.cleanup, State.total, Site.payer, Ledger.post, Ledger.close, Wallet.drain,
      Ledger.total, live] <;> omega

private theorem safe (h : Reached e s) : Safe e s := by
  induction h with
  | start =>
    exact ⟨rfl, e.exactCapacity, rfl, .inl ⟨rfl, _, rfl⟩, rfl, rfl, by simp [History, Entry.start]⟩
  | @transfer s t c r _ held run ih =>
    cases r with
    | some _ => exact (refusal_identity run).symm ▸ ih
    | none =>
      obtain ⟨ok, rfl⟩ := committed run
      obtain ⟨hd, hs⟩ := ih.live held
      obtain ⟨money, cores⟩ := funded s c ok
      refine ⟨ih.backing, ih.capacity, ih.length, .inl ⟨hd, c.dest, ?_⟩, ?_,
        cores.trans ih.loans, ?_⟩
      · simp only [State.commit, hs, moved]
      · rw [← ih.funding, State.total, money]
        rfl
      · rw [commit_issued]
        exact ih.history.post _ _
  | write _ _ len ih =>
    exact ⟨ih.backing, ih.capacity, len.trans ih.length, ih.custody, ih.funding, ih.loans, ih.history⟩
  | drain p _ ih =>
    rcases p with (_ | _) | _ <;>
      refine ⟨ih.backing, ih.capacity, ih.length, ih.custody, ?_, ih.loans, ih.history⟩ <;>
      rw [← ih.funding] <;> simp [State.total, Ledger.drain, Wallet.drain, Ledger.total] <;> omega
  | join _ held ih =>
    obtain ⟨hd, hs⟩ := ih.live held
    refine ⟨ih.backing, ih.capacity, ih.length, .inl ⟨hd, .localUnit .sender, ?_⟩, ?_,
      ih.loans, ih.history⟩
    · simp only [State.join, hs, moved]
    · rw [← ih.funding]
      simp [State.total, State.join, Ledger.close, Wallet.drain, Ledger.total] <;> omega
  | @drop s i w _ held ih =>
    obtain ⟨hd, hs⟩ := ih.live held
    obtain ⟨money, cores⟩ := cleanup_funded w hd i
    refine ⟨ih.backing, ih.capacity, ih.length, .inr ⟨⟨w, ?_⟩, ?_⟩, money.trans ih.funding,
      cores.trans ih.loans, ?_⟩
    · simp [State.cleanup, hd]
    · simp only [State.cleanup, hs, erased]
    · rw [cleanup_issued]
      exact ih.history.post _ _

theorem single_custodian (h : Reached e s) (live : s.discards = []) :
    ∃ j, s.holds j ∧ ∀ k, s.holds k → k = j := by
  rcases (safe h).custody with ⟨_, j, hj⟩ | ⟨⟨w, hw⟩, _⟩
  · exact ⟨j, by simp [State.holds, hj, onlySlot], fun k hk => by
      simpa [State.holds, hj, onlySlot] using hk⟩
  · simp [live] at hw

theorem at_most_one_writer (h : Reached e s) {j : Site}
    (hi : s.writer i) (hj : s.writer j) : i = j := by
  obtain ⟨_, hs⟩ := (safe h).live hj.1
  simpa [State.holds, hs, onlySlot] using hi.1

theorem in_flight_read_only (h : Reached e s) (held : s.holds i)
    (flight : i = .queue ∨ i = .handoff) : ∀ j, ¬s.writer j := by
  obtain ⟨_, hs⟩ := (safe h).live held
  intro j hj
  have eq : j = i := by simpa [State.holds, hs, onlySlot] using hj.1
  subst j
  rcases flight with rfl | rfl <;> exact Bool.noConfusion hj.2

structure Logical where
  generation : Nat
  value : List Nat
  capacity : Nat

def Logical.replace (old : Logical) : Logical :=
  ⟨old.generation + 1, old.value, old.value.length⟩

def State.observe (s : State) (j : Site) : Option Logical :=
  (s.slots j).map fun g => ⟨g, s.value, s.capacity⟩

theorem logical_replacement {a : Allocator} (life : AllocatorLifetime a e.block)
    (h : Reached e s) (held : s.holds c.source) (ok : s.attempt c = (none, t)) :
    t.observe c.dest = (s.observe c.source).map Logical.replace ∧
    t.observe c.source = none ∧ t.holds c.dest ∧
    t.capacity = t.value.length ∧ (∀ j, t.slots j ≠ some s.generation) ∧
    t.block = s.block ∧ (∀ worker, a.inspect t.block worker t.discards = some s.block) := by
  have inv := safe h
  obtain ⟨hd, hs⟩ := inv.live held
  obtain ⟨_, rfl⟩ := committed ok
  have exactCap := inv.capacity.trans inv.length.symm
  refine ⟨?_, ?_, ?_, exactCap, ?_, rfl, ?_⟩
  · simp [State.observe, State.commit, hs, moved, onlySlot, exactCap, Logical.replace]
  · have ne : c.source ≠ c.dest := by cases c <;> simp [Crossing.source, Crossing.dest]
    simp [State.observe, State.commit, hs, moved, onlySlot, ne]
  · simp [State.holds, State.commit, hs, moved, onlySlot]
  · intro j
    simp only [State.commit, hs, moved, onlySlot]
    split <;> simp
  · intro worker
    change a.inspect s.block worker s.discards = some s.block
    rw [hd, inv.backing]
    exact life.survivesSenderExit worker

theorem funding_conserved (h : Reached e s) :
    s.total = e.start.total ∧ s.ledger.cores + s.ledger.lent = e.cores ∧
    (s.ledger.issued.map Refund.generation).Nodup :=
  ⟨(safe h).funding, (safe h).loans, (safe h).history.1⟩

theorem committed_refund (h : Reached e s) (held : s.holds c.source)
    (ok : s.attempt c = (none, t)) {p : Payer} (paid : c.source.payer = some p) :
    t.ledger.issued = ⟨s.generation, p, s.block.charge⟩ :: s.ledger.issued ∧
    (t.ledger.issued.map Refund.generation).count s.generation = 1 := by
  have unique := (safe (Reached.transfer h held ok)).history.1
  have issued : t.ledger.issued = ⟨s.generation, p, s.block.charge⟩ :: s.ledger.issued := by
    rw [(committed ok).2, commit_issued, paid]
    cases p with
    | unit u => cases u <;> rfl
    | child => rfl
  refine ⟨issued, ?_⟩
  rw [issued, List.map_cons, List.nodup_cons] at unique
  have zero : (s.ledger.issued.map Refund.generation).count s.generation = 0 :=
    List.count_eq_zero_of_not_mem unique.1
  simp [issued, zero]

theorem receive_funding {u : User} {cancelled : Bool}
    (ok : s.attempt (.receive u cancelled) = (none, t)) :
    t.ledger.issued = s.ledger.issued ∧ t.ledger.room = s.ledger.room + s.block.charge ∧
    (t.ledger.balance u).free + s.block.charge = (s.ledger.balance u).free := by
  obtain ⟨check, rfl⟩ := committed ok
  simp [Crossing.check, admitted] at check
  cases u <;> exact ⟨rfl, rfl, Nat.sub_add_cancel check.2⟩

theorem unread_no_refund (s : State) (w : Nat) :
    (s.cleanup .queue w).ledger = { s.ledger with room := s.ledger.room + s.block.charge } :=
  rfl

theorem release_at_most_once (h : Reached e s) : s.discards.length ≤ 1 := by
  rcases (safe h).custody with ⟨hd, _⟩ | ⟨⟨w, hd⟩, _⟩ <;> simp [hd]

theorem terminal_release {a : Allocator} (life : AllocatorLifetime a e.block)
    (h : Reached e s) (held : s.holds i) (worker : Nat) :
    (s.cleanup i worker).discards = [worker] ∧ (∀ j, ¬(s.cleanup i worker).holds j) ∧
    (∀ observer, a.inspect (s.cleanup i worker).block observer (s.cleanup i worker).discards = none) := by
  obtain ⟨hd, hs⟩ := (safe h).live held
  simp only [State.cleanup, State.holds, hd, hs, erased, (safe h).backing]
  exact ⟨trivial, fun _ => nofun, life.remoteDiscard worker⟩

theorem exact_storage (h : Reached e s) :
    s.block = e.block ∧ s.value ≠ [] ∧ s.capacity = s.value.length ∧
    s.block.extent = s.value.length * s.block.stride ∧
    s.block.charge = (s.value.length * s.block.width + 7) / 8 * 8 := by
  have inv := safe h
  have hn : s.value ≠ [] := by
    intro he
    have hz := inv.length.symm.trans (congrArg List.length he)
    exact e.nonempty (List.length_eq_zero_iff.mp hz)
  rw [inv.backing, inv.length]
  exact ⟨rfl, hn, inv.capacity, e.extent, e.charge⟩

def State.prepaid (s : State) : Nat :=
  s.ledger.room + if (s.slots .queue).isSome then s.block.charge else 0

theorem prepaid_room (h : Reached e s) : s.prepaid = e.room := by
  induction h with
  | start => simp [State.prepaid, Entry.start, onlySlot]
  | @transfer s t c r hs held run ih =>
    cases r with
    | some _ => exact (refusal_identity run).symm ▸ ih
    | none =>
      obtain ⟨ok, rfl⟩ := committed run
      have slots := ((safe hs).live held).2
      rw [← ih]
      simp only [State.prepaid, State.commit, slots, moved]
      rcases c with ⟨(_ | _), _, _, _, _⟩ | ⟨(_ | _), _⟩ | _ | _ <;>
        simp [Crossing.source, Crossing.dest, Crossing.fund, onlySlot, Site.payer, Ledger.post] <;>
        simp [Crossing.check, admitted] at ok <;> omega
  | write _ _ _ ih => exact ih
  | drain p _ ih => rcases p with (_ | _) | _ <;> exact ih
  | join hs held ih =>
    rw [← ih]
    simp [State.prepaid, State.join, ((safe hs).live held).2, moved, onlySlot, Ledger.close]
  | @drop s i w hs held ih =>
    rw [← ih]
    simp only [State.prepaid, State.cleanup, ((safe hs).live held).2, erased]
    rcases i with (_ | _) | _ | _ | _ <;> rfl

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.Transfer.single_custodian' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs (whitespace := lax) in
#print axioms single_custodian

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.Transfer.at_most_one_writer' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs (whitespace := lax) in
#print axioms at_most_one_writer

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.Transfer.logical_replacement' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs (whitespace := lax) in
#print axioms logical_replacement

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.Transfer.funding_conserved' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs (whitespace := lax) in
#print axioms funding_conserved

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.Transfer.committed_refund' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs (whitespace := lax) in
#print axioms committed_refund

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.Transfer.refusal_identity' depends on axioms: [propext]
-/
#guard_msgs (whitespace := lax) in
#print axioms refusal_identity

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.Transfer.release_at_most_once' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs (whitespace := lax) in
#print axioms release_at_most_once

/--
info: 'Hirsel.CoreIR.Own.ShippingBinding.Transfer.terminal_release' depends on axioms: [propext, Classical.choice, Quot.sound]
-/
#guard_msgs (whitespace := lax) in
#print axioms terminal_release

end Hirsel.CoreIR.Own.ShippingBinding.Transfer
