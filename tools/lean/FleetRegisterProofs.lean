import Generated.FleetRegister

namespace FleetRegister
open fleet_kernel.register_model

inductive Enabled (s : RegState) : RegAction → Prop where
  | permit (n : UInt64) (room : s.head.epoch < s.max_epoch ∧ s.inflight.length < 3)
      (node : 1 ≤ n ∧ n ≤ s.max_nodes ∧ s.max_nodes.toNat + 1 < UInt64.size ∧ n ≠ s.incumbent_node)
      (openSet : s.open_permits = [] ∨ ∃ p, s.open_permits = [p] ∧ n ≠ p.target_node) :
      Enabled s (.AuthPermit n)
  | restart (room : s.head.epoch < s.max_epoch ∧ s.inflight.length < 3)
      (absent : ∀ op ∈ s.inflight, op.class = 1 → op.expect_epoch ≠ s.head.epoch) :
      Enabled s (.SpawnContinue (writer_node s))
  | cas (i : UInt64) (hi : i.toNat < s.inflight.length) :
      Enabled s (.ExecCas i (cas_matches s s.inflight[i.toNat]))
  | settle (p ps) (hp : s.open_permits = p :: ps) (later : p.expect_epoch < s.head.epoch) :
      Enabled s (.ReadSettle (settle_winner s).isSome)

inductive Reach : RegState → Prop where
  | init (e n) : Reach (initial_state e n)
  | step {s a t} : Reach s → Enabled s a → reg_step s a = .ok t → Reach t

def Won (h : RegHead) (p : OpenPermit) : Prop :=
  p.expect_epoch < h.epoch ∧ h.permit_attempt = p.attempt ∧ p.expect_epoch < h.permit_epoch

theorem winner_spec (s : RegState) :
    match settle_winner s with
    | some n => ∃ p ∈ s.open_permits, Won s.head p ∧ p.target_node = n
    | none => ∀ p ∈ s.open_permits, ¬ Won s.head p := by
  unfold settle_winner
  generalize s.open_permits = ps
  induction ps with
  | nil => simp
  | cons p ps ih =>
    rw [List.forIn_cons]
    by_cases h : Won s.head p
    · simp [Won, h.1, h.2.1, h.2.2]
    · simp only [Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq, gt_iff_lt, and_assoc,
        show ¬ (p.expect_epoch < s.head.epoch ∧ s.head.permit_attempt = p.attempt ∧
          p.expect_epoch < s.head.permit_epoch) from h, ite_false] at ih ⊢
      simp only [List.mem_cons]
      split at ih <;> simp_all

theorem took {α : Type} (xs : List α) (i : Nat) (hi : i < xs.length) :
    xs.Perm (xs[i] :: xs.eraseIdx i) := by
  induction xs generalizing i with
  | nil => simp at hi
  | cons x xs ih =>
    cases i with
    | zero => simp
    | succ i =>
      simp only [List.length_cons, Nat.succ_lt_succ_iff] at hi
      exact ((ih i hi).cons x).trans (.swap _ _ _)

theorem increment (x : UInt64) :
    Hirsel.checkedAdd x 1 = .error .overflow ∨
    (Hirsel.checkedAdd x 1 = .ok (x + 1) ∧ (x + 1).toNat = x.toNat + 1) := by
  simp [Hirsel.checkedAdd, Hirsel.int.checked_add, Hirsel.Width.toNat, Hirsel.Width.ofNat,
    Hirsel.Width.size]
  by_cases h : x.toNat + 1 < UInt64.size <;> simp [h]

def grant (s : RegState) (n e h : UInt64) : RegState :=
  { s with
    next_permit_attempt := s.next_permit_attempt + 1
    next_holder := s.next_holder + 1
    open_permits := s.open_permits ++ [⟨s.next_permit_attempt, e, h, n⟩]
    authorized := s.authorized ++ [(s.next_permit_attempt, e, h)]
    inflight := s.inflight ++ [⟨s.next_permit_attempt, e, h, 0, s.next_holder, n⟩] }

def restart (s : RegState) : RegState :=
  { s with
    next_continue_attempt := s.next_continue_attempt + 1
    next_holder := s.next_holder + 1
    inflight := s.inflight ++ [⟨s.next_continue_attempt, s.head.epoch, s.head.holder, 1,
      s.next_holder, writer_node s⟩] }

def install (s : RegState) (op : InFlight) (rest : List InFlight) : RegState :=
  let e := s.head.epoch + 1
  { s with
    inflight := rest
    head := ⟨e, op.holder, e, op.attempt, op.class,
      if op.class = 0 then e else s.head.permit_epoch,
      if op.class = 0 then op.attempt else s.head.permit_attempt⟩
    epoch_winners := s.epoch_winners ++ [⟨op.expect_epoch, e, op.holder⟩] }

def Fresh (x : UInt64) := (x + 1).toNat = x.toNat + 1

inductive Change (s : RegState) : RegState → Prop where
  | auth (n e h) (room : s.head.epoch < s.max_epoch) (other : n ≠ s.incumbent_node)
      (source : (s.open_permits = [] ∧ e = s.head.epoch ∧ h = s.head.holder) ∨
        ∃ p, s.open_permits = [p] ∧ n ≠ p.target_node ∧ e = p.expect_epoch ∧ h = p.expect_holder)
      (fresh : Fresh s.next_holder) (att : Fresh s.next_permit_attempt) : Change s (grant s n e h)
  | spawn (room : s.head.epoch < s.max_epoch) (fresh : Fresh s.next_holder)
      (att : Fresh s.next_continue_attempt) : Change s (restart s)
  | win (op rest) (perm : s.inflight.Perm (op :: rest))
      (matchHead : op.expect_epoch = s.head.epoch ∧ op.expect_holder = s.head.holder)
      (fresh : Fresh s.head.epoch) : Change s (install s op rest)
  | lose (op rest) (perm : s.inflight.Perm (op :: rest)) (lost : cas_matches s op = false) :
      Change s { s with inflight := rest }
  | settle (p ps) (hp : s.open_permits = p :: ps) (later : p.expect_epoch < s.head.epoch) :
      Change s { s with incumbent_node := writer_node s, open_permits := [] }

theorem effect {s a t} (enabled : Enabled s a) (ok : reg_step s a = .ok t) : Change s t := by
  cases enabled with
  | permit n room node permits =>
    rcases increment s.next_permit_attempt with bad | ⟨add, att⟩
    · simp [reg_step, bad, bind, Except.bind] at ok
    rcases increment s.next_holder with bad | ⟨inc, fresh⟩
    · simp [reg_step, add, bad, bind, Except.bind] at ok
    rcases permits with empty | ⟨p, one, diff⟩
    · have eq : reg_step s (.AuthPermit n) = .ok (grant s n s.head.epoch s.head.holder) := by
        simp [reg_step, add, inc, empty, Hirsel.list.len, grant, Hirsel.list.push,
          bind, Except.bind, pure, Except.pure]
      rw [← Except.ok.inj (eq.symm.trans ok)]
      exact .auth _ _ _ room.1 node.2.2.2 (.inl ⟨empty, rfl, rfl⟩) fresh att
    · have eq : reg_step s (.AuthPermit n) = .ok (grant s n p.expect_epoch p.expect_holder) := by
        simp [reg_step, add, inc, one, Hirsel.list.len, Hirsel.getIndex, grant, Hirsel.list.push,
          bind, Except.bind, pure, Except.pure]
      rw [← Except.ok.inj (eq.symm.trans ok)]
      exact .auth _ _ _ room.1 node.2.2.2 (.inr ⟨p, one, diff, rfl, rfl⟩) fresh att
  | restart room _ =>
    rcases increment s.next_continue_attempt with bad | ⟨add, att⟩
    · simp [reg_step, bad, bind, Except.bind] at ok
    rcases increment s.next_holder with bad | ⟨inc, fresh⟩
    · simp [reg_step, add, bad, bind, Except.bind] at ok
    simp [reg_step, add, inc, bind, Except.bind, pure, Except.pure] at ok
    subst t
    exact .spawn room.1 fresh att
  | cas i hi =>
    have perm := took s.inflight i.toNat hi
    have rm : Hirsel.list.remove s.inflight i = .ok (s.inflight[i.toNat], s.inflight.eraseIdx i.toNat) := by
      simp [Hirsel.list.remove, Hirsel.getIndex, hi, bind, Except.bind, pure, Except.pure]
    cases win : cas_matches s s.inflight[i.toNat] with
    | false =>
      simp [reg_step, rm, win, bind, Except.bind, pure, Except.pure] at ok
      subst t
      exact .lose _ _ perm win
    | true =>
      rcases increment s.head.epoch with bad | ⟨add, fresh⟩
      · simp [reg_step, rm, win, bad, bind, Except.bind] at ok
      simp [reg_step, rm, win, add, bind, Except.bind, pure, Except.pure] at ok
      simp [cas_matches] at win
      subst t
      exact .win _ _ perm win.1 fresh
  | settle p ps hp later =>
    have eq : ∀ b, reg_step s (.ReadSettle b) =
        .ok { s with incumbent_node := writer_node s, open_permits := [] } := by
      intro b
      cases w : settle_winner s <;>
        simp [reg_step, writer_node, w, Hirsel.list.clear, pure, Except.pure]
    rw [eq] at ok
    rw [← Except.ok.inj ok]
    exact .settle _ _ hp later

structure Bounds (s : RegState) : Prop where
  head : 0 < s.head.epoch
  permit : 0 < s.next_permit_attempt
  cont : 1001 ≤ s.next_continue_attempt
  distinct : (s.inflight.map InFlight.holder).Nodup
  pending : ∀ op ∈ s.inflight, op.holder < s.next_holder ∧ 0 < op.expect_epoch ∧
    op.expect_epoch < s.max_epoch ∧ (op.class = 0 ∨ op.class = 1)
  opens : ∀ p ∈ s.open_permits, 0 < p.expect_epoch ∧ p.expect_epoch < s.max_epoch

theorem Bounds.remove {s} (b : Bounds s) {op rest} (perm : s.inflight.Perm (op :: rest)) :
    op ∈ s.inflight ∧ op.holder ∉ rest.map InFlight.holder ∧
    (rest.map InFlight.holder).Nodup ∧ ∀ x ∈ rest, x ∈ s.inflight := by
  have nd := (perm.map InFlight.holder).nodup_iff.mp b.distinct
  rw [List.map_cons, List.nodup_cons] at nd
  exact ⟨perm.mem_iff.mpr (by simp), nd.1, nd.2, fun _ hx => perm.mem_iff.mpr (by simp [hx])⟩

theorem Bounds.push {s} (b : Bounds s) (a e h : UInt64) (c : UInt8) (n : UInt64)
    (pos : 0 < e) (room : e < s.max_epoch) (cls : c = 0 ∨ c = 1)
    (fresh : Fresh s.next_holder) :
    let xs := s.inflight ++ [⟨a, e, h, c, s.next_holder, n⟩]
    (xs.map InFlight.holder).Nodup ∧ ∀ op ∈ xs, op.holder < s.next_holder + 1 ∧
      0 < op.expect_epoch ∧ op.expect_epoch < s.max_epoch ∧ (op.class = 0 ∨ op.class = 1) := by
  unfold Fresh at fresh
  constructor
  · rw [List.map_append, List.map_singleton, List.nodup_append]
    refine ⟨b.distinct, by simp, ?_⟩
    simp only [List.mem_map, List.mem_singleton]
    rintro _ ⟨op, mem, rfl⟩ _ rfl eq
    exact UInt64.ne_of_lt (b.pending op mem).1 eq
  · intro op mem
    simp only [List.mem_append, List.mem_singleton] at mem
    rcases mem with mem | rfl
    · obtain ⟨lt, rest⟩ := b.pending op mem
      exact ⟨by rw [UInt64.lt_iff_toNat_lt, fresh]; exact Nat.lt_succ_of_lt lt, rest⟩
    · exact ⟨by dsimp; rw [UInt64.lt_iff_toNat_lt, fresh]; omega, pos, room, cls⟩

theorem bounds {s} (r : Reach s) : Bounds s := by
  induction r with
  | init => constructor <;> simp [initial_state]
  | @step s a t r enabled ok ih =>
    cases effect enabled ok with
    | auth n e h room _ source fresh att =>
      have valid : 0 < e ∧ e < s.max_epoch := by
        rcases source with ⟨_, rfl, rfl⟩ | ⟨p, hp, _, rfl, rfl⟩
        · exact ⟨ih.head, room⟩
        · exact ih.opens p (by simp [hp])
      have add := ih.push s.next_permit_attempt e h 0 n valid.1 valid.2 (.inl rfl) fresh
      unfold Fresh at att
      refine ⟨ih.head, ?_, ih.cont, add.1, add.2, ?_⟩
      · simp only [grant]; rw [UInt64.lt_iff_toNat_lt, att]; simp
      · intro p mem
        simp only [grant, List.mem_append, List.mem_singleton] at mem
        rcases mem with mem | rfl
        · exact ih.opens p mem
        · exact valid
    | spawn room fresh att =>
      have add := ih.push s.next_continue_attempt _ s.head.holder 1 (writer_node s)
        ih.head room (.inr rfl) fresh
      unfold Fresh at att
      have := ih.cont
      exact ⟨ih.head, ih.permit, by simp only [restart]; rw [UInt64.le_iff_toNat_le, att]; exact Nat.le_succ_of_le this, add.1, add.2, ih.opens⟩
    | win op rest perm _ fresh =>
      obtain ⟨_, _, nd, sub⟩ := ih.remove perm
      unfold Fresh at fresh
      exact ⟨by simp only [install]; rw [UInt64.lt_iff_toNat_lt, fresh]; simp, ih.permit, ih.cont, nd,
        fun x mem => ih.pending x (sub x mem), ih.opens⟩
    | lose op rest perm _ =>
      obtain ⟨_, _, nd, sub⟩ := ih.remove perm
      exact ⟨ih.head, ih.permit, ih.cont, nd, fun x mem => ih.pending x (sub x mem), ih.opens⟩
    | settle => exact ⟨ih.head, ih.permit, ih.cont, ih.distinct, ih.pending, by simp⟩

end FleetRegister
