import Hirsel.Program

/-! The pure form of each function `hirsel prove --write` translates, proved equal to it. -/
namespace fleet_kernel.register_model
open Hirsel.Model Hirsel.Program

abbrev RegState := Rec_fleet_kernel_1_register_model_RegState
abbrev RegHead := Rec_fleet_kernel_1_register_model_RegHead
abbrev OpenPermit := Rec_fleet_kernel_1_register_model_OpenPermit
abbrev InFlight := Rec_fleet_kernel_1_register_model_InFlight
abbrev InFlight.holder : InFlight → UInt64 := Rec_fleet_kernel_1_register_model_InFlight.«holder»
abbrev RegAction := Sum_fleet_kernel_1_register_model_RegAction
abbrev reg_step := fn_fleet_kernel_1_register_model_reg_step

def initial_state (e n : UInt64) : RegState :=
  ⟨⟨1, 1, 1, 0, 2, 0, 0⟩, 1, 2, 1, 1001, [], [], [⟨0, 1, 1⟩], [], e, n⟩

def cas_matches (s : RegState) (op : InFlight) : Bool :=
  op.expect_epoch = s.head.epoch ∧ op.expect_holder = s.head.holder ∧ s.head.epoch < s.max_epoch

def settle_winner (s : RegState) : Option UInt64 :=
  (s.open_permits.find? fun p => p.expect_epoch < s.head.epoch ∧
    s.head.permit_attempt = p.attempt ∧ p.expect_epoch < s.head.permit_epoch).map (·.target_node)

def writer_node (s : RegState) : UInt64 := (settle_winner s).getD s.incumbent_node

theorem lt_u64 (a b : UInt64) : lt a b = decide (a < b) := by
  rw [Bool.eq_iff_iff, lt_iff]; simp [UInt64.lt_iff_toNat_lt]

theorem gt_u64 (a b : UInt64) : gt a b = decide (b < a) := by
  rw [Bool.eq_iff_iff, gt_iff]; simp [UInt64.lt_iff_toNat_lt]

theorem initial_state_eq (e n) :
    fn_fleet_kernel_1_register_model_initial_state e n = pure (initial_state e n) := rfl

theorem cas_matches_eq (s op) :
    fn_fleet_kernel_1_register_model_cas_matches s op = pure (cas_matches s op) := by
  unfold fn_fleet_kernel_1_register_model_cas_matches cas_matches
  by_cases a : op.expect_epoch = s.head.epoch <;> by_cases b : op.expect_holder = s.head.holder <;>
    by_cases c : s.head.epoch < s.max_epoch <;> simp [a, b, c, lt_u64]

theorem settle_winner_eq (s) :
    fn_fleet_kernel_1_register_model_settle_winner s = pure (settle_winner s) := by
  unfold fn_fleet_kernel_1_register_model_settle_winner settle_winner
  generalize s.open_permits = ps
  induction ps with
  | nil => simp
  | cons p ps ih =>
    by_cases a : p.expect_epoch < s.head.epoch <;> by_cases b : s.head.permit_attempt = p.attempt <;>
      by_cases c : p.expect_epoch < s.head.permit_epoch <;>
      first | (simp [a, b, c, gt_u64]; done) | simpa [a, b, c, gt_u64] using ih

theorem writer_node_eq (s) :
    fn_fleet_kernel_1_register_model_writer_node s = pure (writer_node s) := by
  unfold fn_fleet_kernel_1_register_model_writer_node writer_node
  cases h : settle_winner s <;> simp [settle_winner_eq, h]

theorem bind_ok {m : Prog α} {f : α → Prog β} {b} :
    m >>= f = pure b ↔ ∃ a, m = pure a ∧ f a = pure b := by
  rcases m with _ | _ | a
  · exact ⟨nofun, nofun⟩
  · exact ⟨nofun, nofun⟩
  · exact ⟨fun h => ⟨a, rfl, h⟩, fun ⟨_, h, k⟩ => by cases h; exact k⟩

theorem pure_ok {a b : α} : (pure a : Prog α) = pure b ↔ a = b :=
  ⟨fun h => by cases h; rfl, fun h => by rw [h]⟩

theorem map_ok {m : Prog α} {f : α → β} {b} : f <$> m = pure b ↔ ∃ a, m = pure a ∧ f a = b := by
  simp only [← bind_pure_comp, bind_ok, pure_ok]

theorem add_one {x y : UInt64} :
    add x 1 = pure y ↔ (x + 1).toNat = x.toNat + 1 ∧ y = x + 1 := by
  by_cases h : x.toNat + 1 < 2 ^ 64
  · obtain ⟨c, e, v⟩ := add_ok (a := x) (b := 1) ((inRange_u64 _).mpr (by simp; omega))
    have : c = x + 1 := UInt64.toNat_inj.mp (by simp at v ⊢; omega)
    have n : (x + 1).toNat = x.toNat + 1 := by simp; omega
    rw [e, pure_ok, this]
    exact ⟨fun k => ⟨n, k.symm⟩, fun k => k.2.symm⟩
  · constructor
    · intro e
      have r : ¬ HInt.inRange UInt64 (HInt.toInt x + HInt.toInt (1 : UInt64)) = true := by
        rw [inRange_u64]; simp; omega
      simp only [add, r] at e
      cases e
    · intro ⟨k, _⟩; exact absurd (k ▸ (x + 1).toNat_lt) h

theorem push_ok {size} {xs ys : List α} {v} :
    listPush size xs v = pure ys ↔ fits size (xs.length + 1) = true ∧ xs ++ [v] = ys := by
  unfold listPush
  split
  · simp_all [pure_ok]
  · exact ⟨nofun, fun h => absurd h.1 ‹_›⟩

end fleet_kernel.register_model

namespace FleetRegister
open fleet_kernel.register_model Hirsel.Model Hirsel.Program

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
  | step {s a t} : Reach s → Enabled s a → reg_step s a = pure t → Reach t

def Won (h : RegHead) (p : OpenPermit) : Prop :=
  p.expect_epoch < h.epoch ∧ h.permit_attempt = p.attempt ∧ p.expect_epoch < h.permit_epoch

theorem winner_spec (s : RegState) :
    match settle_winner s with
    | some n => ∃ p ∈ s.open_permits, Won s.head p ∧ p.target_node = n
    | none => ∀ p ∈ s.open_permits, ¬ Won s.head p := by
  unfold settle_winner
  cases h : s.open_permits.find? _ with
  | none => simpa [Won] using h
  | some p =>
    exact ⟨p, List.mem_of_find?_eq_some h, by simpa [Won] using List.find?_some h, rfl⟩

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

theorem effect {s a t} (enabled : Enabled s a) (ok : reg_step s a = pure t) : Change s t := by
  unfold reg_step fn_fleet_kernel_1_register_model_reg_step at ok
  cases enabled with
  | permit n room node permits =>
    rcases permits with empty | ⟨p, one, diff⟩
    · simp [bind_ok, map_ok, add_one, push_ok, empty, listLen, -UInt64.toNat_add] at ok
      obtain ⟨_, ⟨att, rfl⟩, _, ⟨fresh, rfl⟩, _, ⟨_, rfl⟩, _, ⟨_, rfl⟩, _, ⟨_, rfl⟩, rfl⟩ := ok
      have := Change.auth n _ _ room.1 node.2.2.2 (.inl ⟨empty, rfl, rfl⟩) fresh att
      simpa [grant, empty] using this
    · simp [bind_ok, map_ok, add_one, push_ok, one, listLen, listIdx, -UInt64.toNat_add] at ok
      obtain ⟨_, ⟨att, rfl⟩, _, ⟨fresh, rfl⟩, _, ⟨_, rfl⟩, _, ⟨_, rfl⟩, _, ⟨_, rfl⟩, rfl⟩ := ok
      have := Change.auth n _ _ room.1 node.2.2.2 (.inr ⟨p, one, diff, rfl, rfl⟩) fresh att
      simpa [grant, one] using this
  | restart room _ =>
    simp [bind_ok, map_ok, add_one, push_ok, -UInt64.toNat_add] at ok
    obtain ⟨_, ⟨att, rfl⟩, _, ⟨fresh, rfl⟩, _, ⟨_, rfl⟩, rfl⟩ := ok
    exact .spawn room.1 fresh att
  | cas i hi =>
    have perm := took s.inflight i.toNat hi
    rw [List.eraseIdx_eq_take_drop_succ] at perm
    cases win : cas_matches s s.inflight[i.toNat] with
    | false =>
      simp [listRemove_ok hi, cas_matches_eq, win, pure_ok] at ok
      subst t
      exact .lose _ _ perm win
    | true =>
      have same := win
      simp [cas_matches] at same
      by_cases c : s.inflight[i.toNat].class = 0 <;>
        simp [listRemove_ok hi, cas_matches_eq, win, c, bind_ok, map_ok, add_one, push_ok,
          -UInt64.toNat_add] at ok <;>
        obtain ⟨_, ⟨fresh, rfl⟩, _, ⟨_, rfl⟩, rfl⟩ := ok <;>
        simpa [install, c] using Change.win _ _ perm ⟨same.1, same.2.1⟩ fresh
  | settle p ps hp later =>
    have eq : t = { s with incumbent_node := writer_node s, open_permits := [] } := by
      cases w : settle_winner s <;>
        simp [settle_winner_eq, w, pure_ok, listClear] at ok <;> simp [writer_node, w, ← ok]
    rw [eq]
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
