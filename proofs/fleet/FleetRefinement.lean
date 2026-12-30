import FleetFencing
import FleetRegisterProofs

set_option warningAsError true

open Veil FleetMoveVeil fleet_kernel.register_model
namespace FleetRegister

noncomputable section
open Classical

def ep (e : UInt64) := e.toNat - 1
-- The two checked counters have overlapping numeric ranges.
def tag (c : UInt8) (a : UInt64) : A := (decide (c = 1), a)
def cls (c : UInt8) : C := if c = 0 then .ccPermit else if c = 1 then .ccContinue else .ccAdopt

def Pending (xs : List InFlight) (a : A) (e : Nat) (j : UInt64) (c : C) (h n : UInt64) :=
  ∃ x ∈ xs, tag x.class x.attempt = a ∧ ep x.expect_epoch = e ∧ x.expect_holder = j ∧
    cls x.class = c ∧ x.holder = h ∧ x.target_node = n

structure Project (s : RegState) (v : V) : Prop where
  head : v.headEpoch = ep s.head.epoch
  holder : v.headHolder = s.head.holder
  origin : v.originEpoch = ep s.head.origin_epoch
  attempt : v.originAttempt = tag s.head.origin_class s.head.origin_attempt
  kind : v.originClass = cls s.head.origin_class
  permit : v.permitEpoch = ep s.head.permit_epoch
  last : v.permitAttempt = (false, s.head.permit_attempt)
  incumbent : v.incumbent = s.incumbent_node
  holders : ∀ h, v.usedHolder h → h < s.next_holder
  permits : ∀ a, v.usedAttempt (false, a) → a < s.next_permit_attempt
  continues : ∀ a, v.usedAttempt (true, a) → a < s.next_continue_attempt
  winners : ∀ e h, v.epochWinner e h ↔ ∃ x ∈ s.epoch_winners, ep x.epoch = e ∧ x.holder = h
  consumed : ∀ e f, v.consumedPred e f ↔ ∃ x ∈ s.epoch_winners,
    x.predecessor_epoch ≠ 0 ∧ ep x.predecessor_epoch = e ∧ ep x.epoch = f
  authorized : ∀ a e j, (∃ n, v.authorizedPermit a e j n) ↔
    ∃ x ∈ s.authorized, (false, x.1) = a ∧ ep x.2.1 = e ∧ x.2.2 = j
  opens : ∀ a e j n, v.openPermit a e j n ↔ ∃ p ∈ s.open_permits,
    (false, p.attempt) = a ∧ ep p.expect_epoch = e ∧ p.expect_holder = j ∧ p.target_node = n
  pending : ∀ a e j c h n, v.inflight a e j c h n ↔ Pending s.inflight a e j c h n

theorem initial (e n : UInt64) : Project (initial_state e n) genesis := by
  constructor <;> simp [genesis, initial_state, ep, tag, cls, Pending]
  grind

variable {s : RegState} {v : V}

theorem ep_lt {a b : UInt64} (pos : 0 < a) : ep a < ep b ↔ a < b := by
  simp only [UInt64.lt_iff_toNat_lt] at *
  simp [ep] at *
  omega

theorem ep_inj {a b : UInt64} (ha : 0 < a) (hb : 0 < b) : ep a = ep b ↔ a = b := by
  simp only [UInt64.lt_iff_toNat_lt] at *
  simp [ep, ← UInt64.toNat_inj] at *
  omega

theorem Project.writer (p : Project s v) (b : Bounds s) (i : inv th v) :
    v.writer = writer_node s := by
  have auth : ∀ a e h n, v.openPermit a e h n → v.authorizedPermit a e h n ∧ v.epochWinner e h :=
    i.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1
  have target : ∀ e h n, v.authorizedPermit v.permitAttempt e h n → n = v.writer :=
    i.2.2.2.2.2.2.2.1
  have lag : v.writer ≠ v.incumbent → ∃ e h, v.openPermit v.permitAttempt e h v.writer ∧
      e ≤ v.headEpoch ∧ e ≠ v.headEpoch ∧ e ≤ v.permitEpoch ∧ e ≠ v.permitEpoch :=
    i.2.2.2.2.2.2.2.2.1
  have w := winner_spec s
  unfold writer_node
  cases eq : settle_winner s <;> rw [eq] at w
  · suffices v.writer = v.incumbent from this.trans p.incumbent
    by_contra ne
    obtain ⟨e, h, mem, le, lt, le', lt'⟩ := lag ne
    rw [p.last, p.opens] at mem
    obtain ⟨x, hx, a, rfl, _, _⟩ := mem
    rw [p.head] at le lt
    rw [p.permit] at le' lt'
    have pos := (b.opens x hx).1
    exact w x hx ⟨(ep_lt pos).mp (by omega), (Prod.mk.inj a).2.symm,
      (ep_lt pos).mp (by omega)⟩
  · obtain ⟨x, hx, won, rfl⟩ := w
    symm
    apply target (ep x.expect_epoch) x.expect_holder
    apply (auth _ _ _ _ ?_).1
    rw [p.opens, p.last, won.2.1]
    exact ⟨x, hx, rfl, rfl, rfl, rfl⟩

def Sim (v : V) (t : RegState) := ∃ w, sys.next th v w ∧ Project t w

theorem label {l : L} {t : RegState} (h : ∃ w, sys.tr th v l w ∧ Project t w) : Sim v t := by
  obtain ⟨w, step, p⟩ := h
  exact ⟨w, ⟨l, step⟩, p⟩

theorem bump {x : UInt64} (f : Fresh x) (u : UInt64 → Bool)
    (lt : ∀ a, u a → a < x) (a : UInt64) (ha : (if x = a then true else u a) = true) :
    a < x + 1 := by
  rw [UInt64.lt_iff_toNat_lt, f]
  split at ha
  · subst a; exact Nat.lt_succ_self _
  · exact Nat.lt_succ_of_lt (lt a ha)

theorem spawn (p : Project s v) (b : Bounds s) (i : inv th v)
    (fresh : Fresh s.next_holder) (att : Fresh s.next_continue_attempt) :
    Sim v (restart s) := by
  apply label (l := .spawnContinue (true, s.next_continue_attempt) s.next_holder)
  simp only [sys, nextSimp, and_assoc, exists_and_left]
  refine ⟨by simp [th], fun h => UInt64.lt_irrefl _ (p.continues _ h),
    fun h => UInt64.lt_irrefl _ (p.holders _ h), _, rfl, ?_⟩
  refine ⟨p.head, p.holder, p.origin, p.attempt, p.kind, p.permit, p.last, p.incumbent,
    bump fresh _ p.holders, ?_, ?_, p.winners, p.consumed, p.authorized, p.opens, ?_⟩
  · simpa [restart] using p.permits
  · simpa [restart] using bump att (fun a => v.usedAttempt (true, a)) p.continues
  · intro a e j c h n
    simp [p.pending, restart, Pending, List.mem_append, or_and_right, exists_or,
      p.head, p.holder, p.writer b i, tag, cls, ClaimClass_EnumClass.ccContinue]
    grind

theorem auth (p : Project s v) (b : Bounds s) (n e j : UInt64) (other : n ≠ s.incumbent_node)
    (source : (s.open_permits = [] ∧ e = s.head.epoch ∧ j = s.head.holder) ∨
      ∃ x, s.open_permits = [x] ∧ n ≠ x.target_node ∧ e = x.expect_epoch ∧ j = x.expect_holder)
    (fresh : Fresh s.next_holder) (att : Fresh s.next_permit_attempt) :
    Sim v (grant s n e j) := by
  have hn : n ≠ v.incumbent := by rwa [p.incumbent]
  have ha : (false, s.next_permit_attempt) ≠ th.noAttempt := by
    simpa [th] using (UInt64.ne_of_lt b.permit).symm
  have unused : ¬ v.usedAttempt (false, s.next_permit_attempt) :=
    fun h => UInt64.lt_irrefl _ (p.permits _ h)
  have free : ¬ v.usedHolder s.next_holder := fun h => UInt64.lt_irrefl _ (p.holders _ h)
  rcases source with ⟨empty, rfl, rfl⟩ | ⟨x, one, diff, rfl, rfl⟩
  case' inl =>
    apply label (l := .authPrimary n (false, s.next_permit_attempt) s.next_holder)
    simp only [sys, nextSimp, and_assoc, exists_and_left]
    refine ⟨hn, ha, unused, free, by simp [p.opens, empty], _, rfl, ?_⟩
    rw [p.head, p.holder]
  case' inr =>
    apply label (l := .authRecovery n (false, x.attempt) (ep x.expect_epoch) x.expect_holder
      x.target_node (false, s.next_permit_attempt) s.next_holder)
    simp only [sys, nextSimp, and_assoc, exists_and_left]
    refine ⟨(p.opens ..).mpr ⟨x, by simp [one], rfl, rfl, rfl, rfl⟩, hn, diff, ha, unused,
      free, _, rfl, ?_⟩
  all_goals
    refine ⟨?_, ?_, p.origin, p.attempt, p.kind, p.permit, p.last, p.incumbent,
      bump fresh _ p.holders, ?_, ?_, p.winners, p.consumed, ?_, ?_, ?_⟩
    · first | exact p.head | rfl
    · first | exact p.holder | rfl
    · simpa [grant] using bump att (fun a => v.usedAttempt (false, a)) p.permits
    · simpa [grant] using p.continues
    · intro a f k
      simp [grant, or_and_right, exists_or, p.authorized]
      grind
    · intro a f k m
      simp [grant, p.opens, or_and_right, exists_or]
      grind
    · intro a f k c h m
      simp [grant, p.pending, Pending, or_and_right, exists_or, tag, cls,
        ClaimClass_EnumClass.ccPermit]
      grind

theorem erased (p : Project s v) (b : Bounds s) (op : InFlight) (rest : List InFlight)
    (perm : s.inflight.Perm (op :: rest)) (a : A) (e : Nat) (j : UInt64) (c : C) (h n : UInt64) :
    (if tag op.class op.attempt = a ∧ ep op.expect_epoch = e ∧ op.expect_holder = j ∧
        cls op.class = c ∧ op.holder = h ∧ op.target_node = n then false
      else v.inflight a e j c h n) = true ↔ Pending rest a e j c h n := by
  split
  · rename_i eq
    simp only [Bool.false_eq_true, false_iff, Pending]
    rintro ⟨x, mem, _, _, _, _, hx, _⟩
    exact (b.remove perm).2.1 (List.mem_map.mpr ⟨x, mem, hx.trans eq.2.2.2.2.1.symm⟩)
  · rw [p.pending]
    simp only [Pending, perm.mem_iff, List.mem_cons, or_and_right, exists_or]
    grind

theorem pending_op (p : Project s v) (op : InFlight) (mem : op ∈ s.inflight) :
    v.inflight (tag op.class op.attempt) (ep op.expect_epoch) op.expect_holder
      (cls op.class) op.holder op.target_node :=
  (p.pending ..).mpr ⟨op, mem, rfl, rfl, rfl, rfl, rfl, rfl⟩

theorem lose (p : Project s v) (b : Bounds s) (op : InFlight) (rest : List InFlight)
    (perm : s.inflight.Perm (op :: rest)) (lost : cas_matches s op = false) :
    Sim v {s with inflight := rest} := by
  have mem := (b.remove perm).1
  obtain ⟨_, pos, room, _⟩ := b.pending op mem
  apply label (l := .execCasSuperseded (tag op.class op.attempt) (ep op.expect_epoch)
    op.expect_holder (cls op.class) op.holder op.target_node)
  simp only [sys, nextSimp, and_assoc, exists_and_left]
  refine ⟨pending_op p op mem, ?_, _, rfl, p.head, p.holder, p.origin, p.attempt, p.kind,
    p.permit, p.last, p.incumbent, p.holders, p.permits, p.continues, p.winners, p.consumed,
    p.authorized, p.opens, ?_⟩
  · rw [p.head, p.holder, ep_inj pos b.head]
    by_cases same : op.expect_epoch = s.head.epoch
    · rw [same] at room
      simpa [cas_matches, same, room] using lost
    · exact .inl same
  · intro a e j c h n
    simpa using erased p b op rest perm a e j c h n

theorem win (p : Project s v) (b : Bounds s) (op : InFlight) (rest : List InFlight)
    (perm : s.inflight.Perm (op :: rest))
    (same : op.expect_epoch = s.head.epoch ∧ op.expect_holder = s.head.holder)
    (fresh : Fresh s.head.epoch) : Sim v (install s op rest) := by
  have mem := (b.remove perm).1
  have pos := (b.pending op mem).2.1
  have succ : th.succ v.headEpoch (ep (s.head.epoch + 1)) := by
    have := b.head
    rw [UInt64.lt_iff_toNat_lt] at this
    unfold Fresh at fresh
    simp only [th, decide_eq_true_eq, p.head, ep, fresh]
    simp at this
    omega
  apply label (l := .execCasWon (tag op.class op.attempt) (ep op.expect_epoch)
    op.expect_holder (cls op.class) op.holder op.target_node (ep (s.head.epoch + 1)))
  simp only [sys, nextSimp, and_assoc, exists_and_left]
  refine ⟨pending_op p op mem, by rw [same.1, p.head], same.2.trans p.holder.symm, succ, ?_⟩
  have isPermit : cls op.class = ClaimClass_EnumClass.ccPermit ↔ op.class = 0 := by
    simp [cls, ClaimClass_EnumClass.ccPermit]
    split <;> simp_all
  simp only [isPermit]
  by_cases permit : op.class = 0
  all_goals
    first
    | simp only [propext (iff_true_intro permit), ↓reduceIte]
    | simp only [propext (iff_false_intro permit), ↓reduceIte]
  all_goals
    refine ⟨_, rfl, rfl, rfl, rfl, rfl, rfl, ?_, ?_, p.incumbent, p.holders,
      p.permits, p.continues, ?_, ?_, p.authorized, p.opens, ?_⟩
    · simp [install, permit] <;> exact p.permit
    · first | simpa [install, permit] using p.last | simp [install, permit, tag]
    · intro e h
      simp [install, p.winners, or_and_right, exists_or, or_comm]
    · intro e f
      simp [install, p.consumed, or_and_right, exists_or, (UInt64.ne_of_lt pos).symm, or_comm]
    · intro a e j c h n
      simpa [permit, install] using erased p b op rest perm a e j c h n

theorem settle (p : Project s v) (b : Bounds s) (i : inv th v) (x : OpenPermit)
    (xs : List OpenPermit) (hp : s.open_permits = x :: xs) (later : x.expect_epoch < s.head.epoch) :
    Sim v {s with incumbent_node := writer_node s, open_permits := []} := by
  have spec := winner_spec s
  cases eq : settle_winner s <;> rw [eq] at spec
  · have shared : ∀ a e j n a' e' j' n', v.openPermit a e j n ∧ v.openPermit a' e' j' n' →
        e = e' ∧ j = j' := i.2.2.2.1
    have mem : x ∈ s.open_permits := by simp [hp]
    have first := (p.opens ..).mpr ⟨x, mem, rfl, rfl, rfl, rfl⟩
    have lt : ep x.expect_epoch < v.headEpoch := by
      rw [p.head]; exact (ep_lt (b.opens x mem).1).mpr later
    apply label (l := .readSettleDead)
    simp only [sys, nextSimp, and_assoc, exists_and_left]
    refine ⟨⟨_, _, _, _, first⟩, ?_, _, rfl, p.head, p.holder, p.origin, p.attempt, p.kind,
      p.permit, p.last, ?_, p.holders, p.permits, p.continues, p.winners, p.consumed,
      p.authorized, by simp, p.pending⟩
    · intro a e j n openP
      have lt' : e < v.headEpoch := (shared _ _ _ _ _ _ _ _ ⟨first, openP⟩).1 ▸ lt
      refine ⟨Nat.le_of_lt lt', Nat.ne_of_lt lt', ?_⟩
      intro last le
      change e ≤ v.permitEpoch at le
      by_contra ne
      obtain ⟨y, hy, rfl, rfl, rfl, rfl⟩ := (p.opens ..).mp openP
      rw [p.last] at last
      rw [p.head] at lt'
      rw [p.permit] at le ne
      have pos := (b.opens y hy).1
      exact spec y hy ⟨(ep_lt pos).mp lt', (Prod.mk.inj last).2, (ep_lt pos).mp (by omega)⟩
    · simpa [writer_node, eq] using p.incumbent
  · obtain ⟨y, hy, won, rfl⟩ := spec
    have pos := (b.opens y hy).1
    have lt : ep y.expect_epoch < v.headEpoch := by rw [p.head]; exact (ep_lt pos).mpr won.1
    have lt' : ep y.expect_epoch < v.permitEpoch := by rw [p.permit]; exact (ep_lt pos).mpr won.2.2
    apply label (l := .readSettleWon (false, y.attempt) (ep y.expect_epoch) y.expect_holder y.target_node)
    simp only [sys, nextSimp, and_assoc, exists_and_left]
    refine ⟨(p.opens ..).mpr ⟨y, hy, rfl, rfl, rfl, rfl⟩, Nat.le_of_lt lt, Nat.ne_of_lt lt,
      by rw [p.last, won.2.1], Nat.le_of_lt lt', Nat.ne_of_lt lt', _, rfl, p.head, p.holder,
      p.origin, p.attempt, p.kind, p.permit, p.last, by simp [writer_node, eq], p.holders,
      p.permits, p.continues, p.winners, p.consumed, p.authorized, by simp, p.pending⟩

theorem simulate (r : Reach s) (p : Project s v) (i : inv th v) {a t}
    (enabled : Enabled s a) (ok : reg_step s a = pure t) : Sim v t := by
  have b := bounds r
  cases effect enabled ok with
  | auth n e j _ other source fresh att => exact auth p b n e j other source fresh att
  | spawn _ fresh att => exact spawn p b i fresh att
  | win op rest perm same fresh => exact win p b op rest perm same fresh
  | lose op rest perm lost => exact lose p b op rest perm lost
  | settle x xs hp later => exact settle p b i x xs hp later

theorem reg_step_refines {s a t} (r : Reach s) (enabled : Enabled s a)
    (ok : reg_step s a = pure t) {v : V} (rv : sys.reachable th v) (p : Project s v) :
    v.writer = writer_node s ∧ ∃ w, sys.next th v w ∧ Project t w ∧ w.writer = writer_node t := by
  have i := veil_inv rv
  obtain ⟨w, step, q⟩ := simulate r p i enabled ok
  exact ⟨p.writer (bounds r) i, w, step, q,
    q.writer (bounds (.step r enabled ok)) (preserve_all i step)⟩

theorem reachable {s : RegState} (r : Reach s) : ∃ v, sys.reachable th v ∧ Project s v := by
  induction r with
  | init e n => exact ⟨genesis, .init _ laws init, initial e n⟩
  | step r enabled ok ih =>
    obtain ⟨v, rv, p⟩ := ih
    obtain ⟨_, w, step, q, _⟩ := reg_step_refines r enabled ok rv p
    exact ⟨w, .step _ _ rv step, q⟩

theorem register_fenced {s} (r : Reach s) :
    (∃ v, sys.reachable th v ∧ Project s v ∧ v.writer = writer_node s ∧ safe th v) ∧
    ∀ x ∈ s.epoch_winners, ∀ y ∈ s.epoch_winners, x.epoch = y.epoch → x.holder = y.holder := by
  obtain ⟨v, rv, p⟩ := reachable r
  have i := veil_inv rv
  refine ⟨⟨v, rv, p, p.writer (bounds r) i, fencing i⟩, ?_⟩
  intro x hx y hy same
  have unique : ∀ e j h, v.epochWinner e j ∧ v.epochWinner e h → j = h := i.2.1
  exact unique (ep x.epoch) _ _ ⟨(p.winners ..).mpr ⟨x, hx, rfl, rfl⟩,
    (p.winners ..).mpr ⟨y, hy, congrArg ep same.symm, rfl⟩⟩

end
end FleetRegister
