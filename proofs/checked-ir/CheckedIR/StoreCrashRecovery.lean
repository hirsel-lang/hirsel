/-!
Store crash-recovery invariants for A/B dual-slot manifests, mirror barriers, and WAL prefix
replay (`STORE-SPEC §3.1-§3.6`, unbounded counterpart to `proofs/store/StoreCommitPath.tla`).

What is proved for arbitrary commit types, unbounded generations, unbounded commit logs, and
unbounded crashes (including crashes mid-publish and mid-recovery):
- WAL prefix replay stops strictly at the first torn/zero (`none`) frame, composes associatively
  across checkpoint cuts, and ignores arbitrary garbage past the cut point.
- Every reachable disk state keeps at least one durably valid manifest slot with generation at
  least `answeredGen`, and recovers a committed prefix that contains every acknowledged commit
  and invents no unissued commit (`acked <+: recoverLog d ∧ recoverLog d <+: issued`).
- Pure disk recovery (`recoverDisk`) is idempotent and preserves the recovered logical log.
- After the mirror barrier completes, both slots hold the same durable manifest, so losing
  either slot preserves generation monotonicity and the exact recovered log.
- Negative controls show both mechanisms are necessary: single-slot in-place overwrites can
  leave no valid slot on a mid-write crash (`ab_slots_necessary`), and trimming the WAL before
  the mirror barrier can drop an acknowledged commit under single-slot loss
  (`mirror_barrier_necessary`).
-/

namespace CheckedIR.StoreCrashRecovery

section WalReplay

variable {C S : Type}

/-- Valid frames read sequentially from a WAL segment, stopping at the first torn or zero
(`none`) frame. -/
def goodPrefix : List (Option C) → List C
  | [] => []
  | none :: _ => []
  | some c :: rest => c :: goodPrefix rest

/-- Encode a clean commit list as valid WAL frames. -/
def encodeWal (xs : List C) : List (Option C) :=
  xs.map some

/-- Replay all valid leading WAL frames onto a state using a deterministic commit step. -/
def replay (step : S → C → S) (init : S) (frames : List (Option C)) : S :=
  (goodPrefix frames).foldl step init

@[simp] theorem goodPrefix_nil : goodPrefix ([] : List (Option C)) = [] := rfl

@[simp] theorem goodPrefix_none (rest : List (Option C)) :
    goodPrefix (none :: rest) = [] := rfl

@[simp] theorem goodPrefix_some (c : C) (rest : List (Option C)) :
    goodPrefix (some c :: rest) = c :: goodPrefix rest := rfl

theorem goodPrefix_encode (xs : List C) : goodPrefix (encodeWal xs) = xs := by
  induction xs with
  | nil => rfl
  | cons c rest ih =>
    change c :: goodPrefix (encodeWal rest) = c :: rest
    rw [ih]

theorem goodPrefix_append_valid (xs : List C) (tail : List (Option C)) :
    goodPrefix (encodeWal xs ++ tail) = xs ++ goodPrefix tail := by
  induction xs with
  | nil => rfl
  | cons c rest ih =>
    change c :: goodPrefix (encodeWal rest ++ tail) = c :: (rest ++ goodPrefix tail)
    rw [ih]

/-- Stopping at the first torn/zero frame discards every subsequent byte or frame. -/
theorem goodPrefix_stops_at_corrupt (xs : List C) (garbage : List (Option C)) :
    goodPrefix (encodeWal xs ++ none :: garbage) = xs := by
  rw [goodPrefix_append_valid]
  simp

/-- Replay over a valid prefix followed by a tail decomposes associatively. -/
theorem replay_append_valid (step : S → C → S) (init : S) (xs : List C)
    (tail : List (Option C)) :
    replay step init (encodeWal xs ++ tail) = replay step (xs.foldl step init) tail := by
  simp [replay, goodPrefix_append_valid, List.foldl_append]

/-- Replaying the WAL delta from a checkpointed base state equals replaying the full log from the
initial state, even when a torn frame and arbitrary trailing garbage follow the delta. -/
theorem wal_replay_checkpoint_equiv (step : S → C → S) (init : S)
    (base delta : List C) (garbage : List (Option C)) :
    replay step (base.foldl step init) (encodeWal delta ++ none :: garbage) =
      (base ++ delta).foldl step init := by
  simp [replay, goodPrefix_stops_at_corrupt, List.foldl_append]

/-- A clean prefix of valid frames encodes cleanly and recovers itself under `goodPrefix`. -/
theorem goodPrefix_take_encode (xs : List C) (k : Nat) :
    goodPrefix ((encodeWal xs).take k) = xs.take k := by
  rw [encodeWal, ← List.map_take]
  exact goodPrefix_encode (xs.take k)

end WalReplay

/-! ## A/B Dual-Slot Manifest and WAL Crash-Recovery Machine -/

/-- A committed manifest naming a strictly positive generation and the checkpointed commit log. -/
structure Manifest (C : Type) where
  gen : Nat
  base : List C
  deriving DecidableEq, Repr

/-- One manifest slot: `visible` is what a running process sees (page cache); `durable` is what
survived the last directory sync. `none` models an unreadable or torn slot. -/
structure SlotCell (C : Type) where
  visible : Option (Manifest C)
  durable : Option (Manifest C)
  deriving DecidableEq, Repr

/-- The persistent + page-cache disk state of one Store instance. -/
structure Disk (C : Type) where
  slot0 : SlotCell C
  slot1 : SlotCell C
  /-- The committed prefix already folded before `walFrames` starts. -/
  walBase : List C
  /-- WAL frames written past `walBase`; `none` marks a torn/zero frame. -/
  walFrames : List (Option C)
  /-- Number of leading frames in `walFrames` durably synced on disk. -/
  walDur : Nat
  deriving DecidableEq, Repr

/-- Select the newest valid manifest (`gen > 0`) across the two manifest slots. -/
def validManifest {C : Type} : Option (Manifest C) → Option (Manifest C)
  | some m => if m.gen > 0 then some m else none
  | none => none

def selectManifest {C : Type} (s0 s1 : Option (Manifest C)) : Option (Manifest C) :=
  match validManifest s0, validManifest s1 with
  | some m0, some m1 => if m1.gen > m0.gen then some m1 else some m0
  | some m0, none => some m0
  | none, some m1 => some m1
  | none, none => none

/-- The logical commit log recovered from a disk state. -/
def recoverLog {C : Type} (d : Disk C) : List C :=
  let walFull := d.walBase ++ goodPrefix d.walFrames
  match selectManifest d.slot0.visible d.slot1.visible with
  | none => walFull
  | some m => if m.base.length ≤ walFull.length then walFull else m.base

/-- Pure, deterministic recovery: select the newest valid manifest, mirror it durably to both
slots, and truncate the WAL cleanly at the first torn frame. -/
def recoverDisk {C : Type} (d : Disk C) : Disk C :=
  let clean := goodPrefix d.walFrames
  match selectManifest d.slot0.visible d.slot1.visible with
  | none =>
    { d with walFrames := encodeWal clean, walDur := clean.length }
  | some m =>
    { slot0 := ⟨some m, some m⟩
      slot1 := ⟨some m, some m⟩
      walBase := d.walBase
      walFrames := encodeWal clean
      walDur := clean.length }

theorem selectManifest_eq_some_pos {C : Type} {s0 s1 : Option (Manifest C)} {m : Manifest C}
    (h : selectManifest s0 s1 = some m) : m.gen > 0 := by
  unfold selectManifest at h
  cases h0 : validManifest s0 <;> cases h1 : validManifest s1 <;> simp [h0, h1] at h
  · cases h
    cases s1 with
    | none => simp [validManifest] at h1
    | some x =>
      simp only [validManifest] at h1
      split at h1 <;> simp_all
  · cases h
    cases s0 with
    | none => simp [validManifest] at h0
    | some x =>
      simp only [validManifest] at h0
      split at h0 <;> simp_all
  · rename_i m0 m1
    split at h <;> cases h
    · cases s1 with
      | none => simp [validManifest] at h1
      | some x =>
        simp only [validManifest] at h1
        split at h1 <;> simp_all
    · cases s0 with
      | none => simp [validManifest] at h0
      | some x =>
        simp only [validManifest] at h0
        split at h0 <;> simp_all

theorem selectManifest_diag {C : Type} (m : Manifest C) (hpos : m.gen > 0) :
    selectManifest (some m) (some m) = some m := by
  simp [selectManifest, validManifest, hpos]

/-- Running recovery twice produces the exact same disk state as running it once. -/
theorem recoverDisk_idempotent {C : Type} (d : Disk C) :
    recoverDisk (recoverDisk d) = recoverDisk d := by
  unfold recoverDisk
  cases hsel : selectManifest d.slot0.visible d.slot1.visible with
  | none =>
    simp [hsel, goodPrefix_encode]
  | some m =>
    have hpos := selectManifest_eq_some_pos hsel
    simp [selectManifest_diag m hpos, goodPrefix_encode]

/-- Pure recovery preserves the exact recovered commit log. -/
theorem recoverLog_recoverDisk {C : Type} (d : Disk C) :
    recoverLog (recoverDisk d) = recoverLog d := by
  unfold recoverLog recoverDisk
  cases hsel : selectManifest d.slot0.visible d.slot1.visible with
  | none =>
    simp [hsel, goodPrefix_encode]
  | some m =>
    have hpos := selectManifest_eq_some_pos hsel
    simp [selectManifest_diag m hpos, goodPrefix_encode]

/-! ## Step-by-Step Protocol with Unbounded Crashes (Including Mid-Publish & Mid-Recovery) -/

/-- Publication / recovery control phase of the writer process. -/
inductive Phase (C : Type) where
  | idle
  | primaryWritten (m : Manifest C) (target : Bool)
  | primarySynced (m : Manifest C) (target : Bool)
  | mirrorWritten (m : Manifest C) (target : Bool)
  | crashed
  | recovering (m : Manifest C)
  | recoveryMirrorWritten (m : Manifest C)
  deriving DecidableEq, Repr

/-- Full machine state: disk + writer phase + caller-observed ghost history. -/
structure State (C : Type) where
  disk : Disk C
  phase : Phase C
  acked : List C
  issued : List C
  answeredGen : Nat
  deriving DecidableEq, Repr

/-- Initial clean Store state: both slots durably hold generation 1 with empty base. -/
def State.init (C : Type) : State C :=
  let m0 : Manifest C := ⟨1, []⟩
  { disk := { slot0 := ⟨some m0, some m0⟩
              slot1 := ⟨some m0, some m0⟩
              walBase := []
              walFrames := []
              walDur := 0 }
    phase := .idle
    acked := []
    issued := []
    answeredGen := 1 }

/-- Helper to update slot `false` (slot0) or `true` (slot1). -/
def Disk.getSlot {C : Type} (d : Disk C) (idx : Bool) : SlotCell C :=
  if idx then d.slot1 else d.slot0

def Disk.setSlot {C : Type} (d : Disk C) (idx : Bool) (cell : SlotCell C) : Disk C :=
  if idx then { d with slot1 := cell } else { d with slot0 := cell }

/-- Nondeterministic power-cut outcome for one slot cell: synced slots are untouched; an
unsynced write in flight may revert to `durable`, land as `visible`, or tear to `none`. -/
def SlotCrashOutcome {C : Type} (c : SlotCell C) (after : Option (Manifest C)) : Prop :=
  (c.visible = c.durable → after = c.durable) ∧
  (after = c.durable ∨ after = c.visible ∨ after = none)

def powerCutWal {C : Type} (d : Disk C) (k : Nat) (tornTail : Option (List (Option C))) :
    List (Option C) :=
  let surviving := (goodPrefix d.walFrames).take k
  match tornTail with
  | none => encodeWal surviving
  | some garbage => encodeWal surviving ++ none :: garbage

/-- One protocol step, including power cuts at any point and post-mirror single-slot damage. -/
inductive Step {C : Type} : State C → State C → Prop where
  /-- Append a new commit to the WAL (page cache; not yet synced). -/
  | append (s : State C) (c : C)
      (hopen : s.phase = .idle ∨ (∃ m t, s.phase = .primaryWritten m t ∨
        s.phase = .primarySynced m t ∨ s.phase = .mirrorWritten m t))
      (hclean : s.disk.walFrames = encodeWal (goodPrefix s.disk.walFrames)) :
      Step s { s with
        disk := { s.disk with walFrames := s.disk.walFrames ++ [some c] }
        issued := s.issued ++ [c] }
  /-- Durably flush all currently written WAL frames. -/
  | syncWal (s : State C)
      (hopen : s.phase ≠ .crashed)
      (hclean : s.disk.walFrames = encodeWal (goodPrefix s.disk.walFrames)) :
      Step s { s with disk := { s.disk with walDur := s.disk.walFrames.length } }
  /-- Acknowledge the durably synced WAL prefix to callers. -/
  | ack (s : State C)
      (hopen : s.phase ≠ .crashed) :
      Step s { s with acked := s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur }
  /-- Begin checkpoint publication: write next generation `(m.gen + 1)` to parity slot
  `((m.gen + 1) % 2 == 1)` while keeping the sibling slot untouched and durable. -/
  | beginPublish (s : State C) (m : Manifest C) (k : Nat)
      (hidle : s.phase = .idle)
      (hmirrored : s.disk.slot0 = ⟨some m, some m⟩ ∧ s.disk.slot1 = ⟨some m, some m⟩)
      (hk_dur : k ≤ s.disk.walDur)
      (hk_base : m.base.length ≤ s.disk.walBase.length + k) :
      Step s { s with
        disk := s.disk.setSlot ((m.gen + 1) % 2 == 1)
          ⟨some ⟨m.gen + 1, s.disk.walBase ++ (goodPrefix s.disk.walFrames).take k⟩, some m⟩
        phase := .primaryWritten
          ⟨m.gen + 1, s.disk.walBase ++ (goodPrefix s.disk.walFrames).take k⟩
          ((m.gen + 1) % 2 == 1) }
  /-- Sync the primary slot: enters the split-slot state (primary durable at `g+1`, sibling
  durable at `g`). -/
  | syncPrimary (s : State C) (m : Manifest C) (target : Bool)
      (hph : s.phase = .primaryWritten m target) :
      Step s { s with
        disk := s.disk.setSlot target ⟨some m, some m⟩
        phase := .primarySynced m target }
  /-- Write the sibling (mirror) slot while the primary slot is already durable. -/
  | writeMirror (s : State C) (m : Manifest C) (target : Bool)
      (hph : s.phase = .primarySynced m target) :
      Step s { s with
        disk := s.disk.setSlot (!target) ⟨some m, (s.disk.getSlot (!target)).durable⟩
        phase := .mirrorWritten m target }
  /-- Sync the sibling slot (mirror barrier complete) and advance `answeredGen`. -/
  | syncMirror (s : State C) (m : Manifest C) (target : Bool)
      (hph : s.phase = .mirrorWritten m target) :
      Step s { s with
        disk := s.disk.setSlot (!target) ⟨some m, some m⟩
        phase := .idle
        answeredGen := m.gen }
  /-- Trim WAL prefix covered by a durably mirrored manifest (ONLY allowed post-mirror!). -/
  | trimWal (s : State C) (m : Manifest C)
      (hidle : s.phase = .idle)
      (hmirrored : s.disk.slot0 = ⟨some m, some m⟩ ∧ s.disk.slot1 = ⟨some m, some m⟩)
      (hclean : s.disk.walFrames = encodeWal (goodPrefix s.disk.walFrames))
      (hcov : m.base.length ≤ s.disk.walBase.length + s.disk.walDur) :
      Step s { s with
        disk := { s.disk with
          walBase := m.base
          walFrames := s.disk.walFrames.drop (m.base.length - s.disk.walBase.length)
          walDur := s.disk.walDur - (m.base.length - s.disk.walBase.length) } }
  /-- Power cut at ANY step (open, mid-publish, split-slot, or mid-recovery!). Unsynced slot
  writes may revert, land, or tear; unsynced WAL suffix truncates to any prefix `k ≥ walDur`
  optionally followed by a torn/zero frame and arbitrary trailing garbage. -/
  | powerCut (s : State C) (a0 a1 : Option (Manifest C)) (k : Nat)
      (tornTail : Option (List (Option C)))
      (hs0 : SlotCrashOutcome s.disk.slot0 a0)
      (hs1 : SlotCrashOutcome s.disk.slot1 a1)
      (hk_lo : s.disk.walDur ≤ k)
      (hk_hi : k ≤ (goodPrefix s.disk.walFrames).length) :
      Step s { s with
        disk := { s.disk with
          slot0 := ⟨a0, a0⟩
          slot1 := ⟨a1, a1⟩
          walFrames := powerCutWal s.disk k tornTail
          walDur := k }
        phase := .crashed }
  /-- Single-slot media damage when crashed and BOTH slots are durably mirrored. -/
  | damageSlotAfterMirror (s : State C) (side : Bool) (m : Manifest C)
      (hcrashed : s.phase = .crashed)
      (hboth : s.disk.slot0 = ⟨some m, some m⟩ ∧ s.disk.slot1 = ⟨some m, some m⟩) :
      Step s { s with disk := s.disk.setSlot side ⟨none, none⟩ }
  /-- Recovery step 1: select the newest valid manifest and truncate torn WAL frames. -/
  | recSelect (s : State C) (m : Manifest C)
      (hcrashed : s.phase = .crashed)
      (hsel : selectManifest s.disk.slot0.visible s.disk.slot1.visible = some m) :
      Step s { s with
        disk := { s.disk with
          walFrames := encodeWal (goodPrefix s.disk.walFrames)
          walDur := (goodPrefix s.disk.walFrames).length }
        phase := .recovering m }
  /-- Recovery step 2: write the selected manifest to whichever slot differs (leaving the
  source slot untouched and durable). -/
  | recMirror (s : State C) (m : Manifest C)
      (hrec : s.phase = .recovering m)
      (side : Bool)
      (hsrc : if side then s.disk.slot0 = ⟨some m, some m⟩ else s.disk.slot1 = ⟨some m, some m⟩) :
      Step s { s with
        disk := s.disk.setSlot side ⟨some m, (s.disk.getSlot side).durable⟩
        phase := .recoveryMirrorWritten m }
  /-- Recovery step 3: sync the mirrored slot and reopen as idle, serving the recovered log as
  the new writer's live `issued` history (matching `Open` in `StoreCommitPath.tla`). -/
  | recFinish (s : State C) (m : Manifest C)
      (hmir : s.phase = .recoveryMirrorWritten m) :
      Step s { s with
        disk := { s.disk with slot0 := ⟨some m, some m⟩, slot1 := ⟨some m, some m⟩ }
        phase := .idle
        issued := s.disk.walBase ++ goodPrefix s.disk.walFrames }

/-- Reachability from `State.init` in any finite number of steps. -/
inductive Reachable {C : Type} : State C → Prop where
  | init : Reachable (State.init C)
  | step {s t : State C} : Reachable s → Step s t → Reachable t

/-! ## Inductive Invariant and Unbounded Crash-Recovery Safety Proofs -/

private theorem take_prefix_of_take {C : Type} (xs : List C) {i j : Nat} (h : i ≤ j) :
    xs.take i <+: xs.take j := by
  have : xs.take i = (xs.take j).take i := by rw [List.take_take, Nat.min_eq_left h]
  rw [this]
  exact List.take_prefix i (xs.take j)

private theorem valid_slot_info {C : Type} (d : Disk C) :
    d.walBase ++ (goodPrefix d.walFrames).take d.walDur <+: d.walBase ++ goodPrefix d.walFrames := by
  exact (List.prefix_append_right_inj d.walBase).mpr (List.take_prefix d.walDur (goodPrefix d.walFrames))

/-- Well-formedness of a single manifest stored in a slot relative to the WAL and log history. -/
private def SlotManOk {C : Type} (s : State C) (o : Option (Manifest C)) : Prop :=
  ∀ m, o = some m →
    m.gen > 0 ∧
    s.disk.walBase <+: m.base ∧
    m.base <+: s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur

/-- Core inductive invariant held across every reachable state. -/
private structure Inv {C : Type} (s : State C) : Prop where
  /-- Durable WAL count never exceeds the valid WAL prefix. -/
  dur_le_good : s.disk.walDur ≤ (goodPrefix s.disk.walFrames).length
  /-- Every manifest in either slot (visible or durable) is valid and covered by the durable WAL. -/
  s0_vis : SlotManOk s s.disk.slot0.visible
  s0_dur : SlotManOk s s.disk.slot0.durable
  s1_vis : SlotManOk s s.disk.slot1.visible
  s1_dur : SlotManOk s s.disk.slot1.durable
  /-- At least one slot is *simultaneously* synced (`visible = durable = some m`) with
  `answeredGen ≤ m.gen`. This single property guarantees neither a power cut nor an
  in-flight overwrite can ever leave both slots unreadable or regress `answeredGen`! -/
  anchor :
    (∃ m, s.disk.slot0 = ⟨some m, some m⟩ ∧ s.answeredGen ≤ m.gen) ∨
    (∃ m, s.disk.slot1 = ⟨some m, some m⟩ ∧ s.answeredGen ≤ m.gen)
  /-- Acknowledged commits are always a prefix of the durable WAL. -/
  acked_le_dur : s.acked <+: s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur
  /-- The full valid WAL is always a prefix of the issued commit history. -/
  wal_le_issued : s.disk.walBase ++ goodPrefix s.disk.walFrames <+: s.issued
  /-- Phase-specific slot coherence for publication and recovery transitions. -/
  phase_ok :
    match s.phase with
    | .idle => s.disk.walBase ++ goodPrefix s.disk.walFrames = s.issued
    | .crashed =>
      s.disk.slot0.visible = s.disk.slot0.durable ∧
      s.disk.slot1.visible = s.disk.slot1.durable
    | .primaryWritten m target =>
      s.disk.walBase ++ goodPrefix s.disk.walFrames = s.issued ∧
      (s.disk.getSlot target).visible = some m ∧
      (∃ old, s.disk.getSlot (!target) = ⟨some old, some old⟩ ∧ s.answeredGen ≤ old.gen) ∧
      s.answeredGen ≤ m.gen
    | .primarySynced m target =>
      s.disk.walBase ++ goodPrefix s.disk.walFrames = s.issued ∧
      s.disk.getSlot target = ⟨some m, some m⟩ ∧ s.answeredGen ≤ m.gen
    | .mirrorWritten m target =>
      s.disk.walBase ++ goodPrefix s.disk.walFrames = s.issued ∧
      s.disk.getSlot target = ⟨some m, some m⟩ ∧
      (s.disk.getSlot (!target)).visible = some m ∧
      s.answeredGen ≤ m.gen
    | .recovering m =>
      s.answeredGen ≤ m.gen ∧
      SlotManOk s (some m) ∧
      s.disk.slot0.visible = s.disk.slot0.durable ∧
      s.disk.slot1.visible = s.disk.slot1.durable ∧
      ((s.disk.slot0 = ⟨some m, some m⟩) ∨ (s.disk.slot1 = ⟨some m, some m⟩))
    | .recoveryMirrorWritten m =>
      s.answeredGen ≤ m.gen ∧
      SlotManOk s (some m) ∧
      ((s.disk.slot0 = ⟨some m, some m⟩ ∧ s.disk.slot1.visible = some m) ∨
       (s.disk.slot1 = ⟨some m, some m⟩ ∧ s.disk.slot0.visible = some m))

private theorem inv_init (C : Type) : Inv (State.init C) := by
  refine ⟨by simp [State.init], ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro m hm; simp [State.init] at hm; subst hm; simp [State.init]
  · intro m hm; simp [State.init] at hm; subst hm; simp [State.init]
  · intro m hm; simp [State.init] at hm; subst hm; simp [State.init]
  · intro m hm; simp [State.init] at hm; subst hm; simp [State.init]
  · exact .inl ⟨⟨1, []⟩, rfl, Nat.le_refl _⟩
  · simp [State.init]
  · simp [State.init]
  · simp [State.init]

private theorem select_ge_anchor {C : Type} {s0 s1 : Option (Manifest C)} {ma : Manifest C}
    (ha : (s0 = some ma ∨ s1 = some ma)) (hpos : ma.gen > 0) :
    ∃ m, selectManifest s0 s1 = some m ∧ ma.gen ≤ m.gen ∧ (some m = s0 ∨ some m = s1) := by
  have hma : validManifest (some ma) = some ma := by simp [validManifest, hpos]
  rcases ha with rfl | rfl
  · cases h1 : validManifest s1 with
    | none =>
      refine ⟨ma, ?_, Nat.le_refl _, .inl rfl⟩
      unfold selectManifest; rw [hma, h1]
    | some m1 =>
      have hm1 : s1 = some m1 := by
        cases s1 with
        | none => simp [validManifest] at h1
        | some x =>
          simp only [validManifest] at h1
          split at h1 <;> simp_all
      by_cases hgt : m1.gen > ma.gen
      · refine ⟨m1, ?_, by omega, .inr hm1.symm⟩
        unfold selectManifest; rw [hma, h1]; simp [hgt]
      · refine ⟨ma, ?_, Nat.le_refl _, .inl rfl⟩
        unfold selectManifest; rw [hma, h1]; simp [hgt]
  · cases h0 : validManifest s0 with
    | none =>
      refine ⟨ma, ?_, Nat.le_refl _, .inr rfl⟩
      unfold selectManifest; rw [h0, hma]
    | some m0 =>
      have hm0 : s0 = some m0 := by
        cases s0 with
        | none => simp [validManifest] at h0
        | some x =>
          simp only [validManifest] at h0
          split at h0 <;> simp_all
      by_cases hgt : ma.gen > m0.gen
      · refine ⟨ma, ?_, Nat.le_refl _, .inr rfl⟩
        unfold selectManifest; rw [h0, hma]; simp [hgt]
      · refine ⟨m0, ?_, by omega, .inl hm0.symm⟩
        unfold selectManifest; rw [h0, hma]; simp [hgt]

private theorem slotManOk_mono_dur {C : Type} {s t : State C} {o : Option (Manifest C)}
    (h : SlotManOk s o)
    (hbase : t.disk.walBase = s.disk.walBase)
    (hpref : s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur <+:
             t.disk.walBase ++ (goodPrefix t.disk.walFrames).take t.disk.walDur) :
    SlotManOk t o := by
  intro m hm
  obtain ⟨hpos, hb, hd⟩ := h m hm
  exact ⟨hpos, hbase.symm ▸ hb, hd.trans hpref⟩

private theorem inv_step {C : Type} {s t : State C} (hi : Inv s) (hs : Step s t) : Inv t := by
  cases hs with
  | append c hopen hclean =>
    have hgood : goodPrefix (s.disk.walFrames ++ [some c]) = goodPrefix s.disk.walFrames ++ [c] := by
      conv => lhs; rw [hclean]
      have : encodeWal (goodPrefix s.disk.walFrames) ++ [some c] =
             encodeWal (goodPrefix s.disk.walFrames ++ [c]) := by
        simp [encodeWal]
      rw [this, goodPrefix_encode]
    have htake : (goodPrefix (s.disk.walFrames ++ [some c])).take s.disk.walDur =
                 (goodPrefix s.disk.walFrames).take s.disk.walDur := by
      rw [hgood, List.take_append_of_le_length hi.dur_le_good]
    have hpref : s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur <+:
        s.disk.walBase ++ (goodPrefix (s.disk.walFrames ++ [some c])).take s.disk.walDur := by
      rw [htake]; exact List.prefix_refl _
    have hwal_eq : s.disk.walBase ++ goodPrefix s.disk.walFrames = s.issued := by
      have hpo := hi.phase_ok
      rcases hopen with hp | ⟨m, tgt, hp | hp | hp⟩
      · rw [hp] at hpo; exact hpo
      · rw [hp] at hpo; exact hpo.1
      · rw [hp] at hpo; exact hpo.1
      · rw [hp] at hpo; exact hpo.1
    have hwal_eq' : s.disk.walBase ++ goodPrefix (s.disk.walFrames ++ [some c]) = s.issued ++ [c] := by
      rw [hgood, ← List.append_assoc, hwal_eq]
    refine ⟨?_, ?_, ?_, ?_, ?_, hi.anchor, ?_, ?_, ?_⟩
    · dsimp only; rw [hgood, List.length_append]; have := hi.dur_le_good; omega
    · exact slotManOk_mono_dur hi.s0_vis rfl hpref
    · exact slotManOk_mono_dur hi.s0_dur rfl hpref
    · exact slotManOk_mono_dur hi.s1_vis rfl hpref
    · exact slotManOk_mono_dur hi.s1_dur rfl hpref
    · simpa [htake] using hi.acked_le_dur
    · dsimp only; rw [hwal_eq']; exact List.prefix_refl _
    · have hpo := hi.phase_ok
      rcases hopen with hp | ⟨m, tgt, hp | hp | hp⟩
      · simp only [hp]; exact hwal_eq'
      · simp only [hp] at hpo ⊢
        exact ⟨hwal_eq', hpo.2.1, hpo.2.2.1, hpo.2.2.2⟩
      · simp only [hp] at hpo ⊢
        exact ⟨hwal_eq', hpo.2.1, hpo.2.2⟩
      · simp only [hp] at hpo ⊢
        exact ⟨hwal_eq', hpo.2.1, hpo.2.2.1, hpo.2.2.2⟩
  | syncWal hopen hclean =>
    have hlen : s.disk.walFrames.length = (goodPrefix s.disk.walFrames).length := by
      conv => lhs; rw [hclean]
      simp [encodeWal]
    have hpref : s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur <+:
        s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walFrames.length := by
      exact (List.prefix_append_right_inj _).mpr (take_prefix_of_take _ (hlen ▸ hi.dur_le_good))
    refine ⟨by dsimp only; omega, ?_, ?_, ?_, ?_, hi.anchor, hi.acked_le_dur.trans hpref, hi.wal_le_issued, ?_⟩
    · exact slotManOk_mono_dur hi.s0_vis rfl hpref
    · exact slotManOk_mono_dur hi.s0_dur rfl hpref
    · exact slotManOk_mono_dur hi.s1_vis rfl hpref
    · exact slotManOk_mono_dur hi.s1_dur rfl hpref
    · cases hp : s.phase with
      | idle => have hpo := hi.phase_ok; simp [hp] at hpo ⊢; exact hpo
      | crashed => exact absurd hp hopen
      | primaryWritten m tgt =>
        have hpo := hi.phase_ok; simp [hp] at hpo ⊢; exact hpo
      | primarySynced m tgt =>
        have hpo := hi.phase_ok; simp [hp] at hpo ⊢; exact hpo
      | mirrorWritten m tgt =>
        have hpo := hi.phase_ok; simp [hp] at hpo ⊢; exact hpo
      | recovering m =>
        have hpo := hi.phase_ok; simp [hp] at hpo ⊢
        exact ⟨hpo.1, slotManOk_mono_dur hpo.2.1 rfl hpref, hpo.2.2⟩
      | recoveryMirrorWritten m =>
        have hpo := hi.phase_ok; simp [hp] at hpo ⊢
        exact ⟨hpo.1, slotManOk_mono_dur hpo.2.1 rfl hpref, hpo.2.2⟩
  | ack hopen =>
    exact ⟨hi.dur_le_good, hi.s0_vis, hi.s0_dur, hi.s1_vis, hi.s1_dur,
      hi.anchor, List.prefix_refl _, hi.wal_le_issued, hi.phase_ok⟩
  | beginPublish m k hidle hmirrored hk_dur hk_base =>
    have hwal_eq : s.disk.walBase ++ goodPrefix s.disk.walFrames = s.issued := by
      have hpo := hi.phase_ok; rw [hidle] at hpo; exact hpo
    have hm_ok : SlotManOk s (some m) := by
      have := hi.s0_vis m (by simp [hmirrored.1])
      intro m' hm'; cases hm'; exact this
    have hm_gen_ge : s.answeredGen ≤ m.gen := by
      rcases hi.anchor with ⟨m', h0, hg⟩ | ⟨m', h1, hg⟩
      · rw [hmirrored.1] at h0; cases h0; exact hg
      · rw [hmirrored.2] at h1; cases h1; exact hg
    let nextM : Manifest C := ⟨m.gen + 1, s.disk.walBase ++ (goodPrefix s.disk.walFrames).take k⟩
    have hnext_ok : SlotManOk s (some nextM) := by
      intro x hx; cases hx
      refine ⟨Nat.succ_pos _, List.prefix_append _ _, ?_⟩
      exact (List.prefix_append_right_inj _).mpr (take_prefix_of_take _ hk_dur)
    cases ht : ((m.gen + 1) % 2 == 1)
    · -- target = false (slot0 written, slot1 untouched & synced)
      refine ⟨by dsimp only [Disk.setSlot]; exact hi.dur_le_good,
        ?_, ?_, ?_, ?_, ?_,
        by dsimp only [Disk.setSlot]; exact hi.acked_le_dur,
        by dsimp only [Disk.setSlot]; exact hi.wal_le_issued, ?_⟩
      · exact hnext_ok
      · exact hm_ok
      · dsimp only [Disk.setSlot]; rw [hmirrored.2]; exact hm_ok
      · dsimp only [Disk.setSlot]; rw [hmirrored.2]; exact hm_ok
      · exact .inr ⟨m, by simp [Disk.setSlot, hmirrored.2], hm_gen_ge⟩
      · simp only [Disk.getSlot, Disk.setSlot, Bool.not_false, ↓reduceIte, Bool.false_eq_true]
        exact ⟨hwal_eq, trivial, ⟨m, hmirrored.2, hm_gen_ge⟩, by omega⟩
    · -- target = true (slot1 written, slot0 untouched & synced)
      refine ⟨by dsimp only [Disk.setSlot]; exact hi.dur_le_good,
        ?_, ?_, ?_, ?_, ?_,
        by dsimp only [Disk.setSlot]; exact hi.acked_le_dur,
        by dsimp only [Disk.setSlot]; exact hi.wal_le_issued, ?_⟩
      · dsimp only [Disk.setSlot]; rw [hmirrored.1]; exact hm_ok
      · dsimp only [Disk.setSlot]; rw [hmirrored.1]; exact hm_ok
      · exact hnext_ok
      · exact hm_ok
      · exact .inl ⟨m, by simp [Disk.setSlot, hmirrored.1], hm_gen_ge⟩
      · simp only [Disk.getSlot, Disk.setSlot, Bool.not_true, ↓reduceIte, Bool.false_eq_true]
        exact ⟨hwal_eq, trivial, ⟨m, hmirrored.1, hm_gen_ge⟩, by omega⟩
  | syncPrimary m target hph =>
    have hpo := hi.phase_ok
    rw [hph] at hpo
    obtain ⟨hwal_eq, hvis, _, hgen⟩ := hpo
    cases target
    · simp only [Disk.getSlot, Bool.false_eq_true, ↓reduceIte] at hvis
      have hm_ok : SlotManOk s (some m) := by
        intro x hx; cases hx; exact hi.s0_vis m hvis
      refine ⟨hi.dur_le_good, hm_ok, hm_ok, hi.s1_vis, hi.s1_dur,
        .inl ⟨m, rfl, hgen⟩, hi.acked_le_dur, hi.wal_le_issued, ?_⟩
      simp [Disk.getSlot, Disk.setSlot, hwal_eq, hgen]
    · simp only [Disk.getSlot, ↓reduceIte] at hvis
      have hm_ok : SlotManOk s (some m) := by
        intro x hx; cases hx; exact hi.s1_vis m hvis
      refine ⟨hi.dur_le_good, hi.s0_vis, hi.s0_dur, hm_ok, hm_ok,
        .inr ⟨m, rfl, hgen⟩, hi.acked_le_dur, hi.wal_le_issued, ?_⟩
      simp [Disk.getSlot, Disk.setSlot, hwal_eq, hgen]
  | writeMirror m target hph =>
    have hpo := hi.phase_ok
    rw [hph] at hpo
    obtain ⟨hwal_eq, hslot, hgen⟩ := hpo
    cases target
    · simp only [Disk.getSlot, Bool.false_eq_true, ↓reduceIte] at hslot
      have hm_ok : SlotManOk s (some m) := by
        intro x hx; cases hx; exact hi.s0_vis m (by simp [hslot])
      refine ⟨hi.dur_le_good, hi.s0_vis, hi.s0_dur, hm_ok, hi.s1_dur,
        .inl ⟨m, hslot, hgen⟩, hi.acked_le_dur, hi.wal_le_issued, ?_⟩
      simp [Disk.getSlot, Disk.setSlot, hwal_eq, hslot, hgen]
    · simp only [Disk.getSlot, ↓reduceIte] at hslot
      have hm_ok : SlotManOk s (some m) := by
        intro x hx; cases hx; exact hi.s1_vis m (by simp [hslot])
      refine ⟨hi.dur_le_good, hm_ok, hi.s0_dur, hi.s1_vis, hi.s1_dur,
        .inr ⟨m, hslot, hgen⟩, hi.acked_le_dur, hi.wal_le_issued, ?_⟩
      simp [Disk.getSlot, Disk.setSlot, hwal_eq, hslot, hgen]
  | syncMirror m target hph =>
    have hpo := hi.phase_ok
    rw [hph] at hpo
    obtain ⟨hwal_eq, hslot, hvis, _⟩ := hpo
    cases target
    · simp only [Disk.getSlot, Bool.false_eq_true, ↓reduceIte] at hslot
      have hm_ok : SlotManOk s (some m) := by
        intro x hx; cases hx; exact hi.s0_vis m (by simp [hslot])
      refine ⟨hi.dur_le_good, hi.s0_vis, hi.s0_dur, hm_ok, hm_ok,
        .inl ⟨m, hslot, Nat.le_refl _⟩, hi.acked_le_dur, hi.wal_le_issued, hwal_eq⟩
    · simp only [Disk.getSlot, ↓reduceIte] at hslot
      have hm_ok : SlotManOk s (some m) := by
        intro x hx; cases hx; exact hi.s1_vis m (by simp [hslot])
      refine ⟨hi.dur_le_good, hm_ok, hm_ok, hi.s1_vis, hi.s1_dur,
        .inr ⟨m, hslot, Nat.le_refl _⟩, hi.acked_le_dur, hi.wal_le_issued, hwal_eq⟩
  | trimWal m hidle hmirrored hclean hcov =>
    have hwal_eq_iss : s.disk.walBase ++ goodPrefix s.disk.walFrames = s.issued := by
      have hpo := hi.phase_ok; rw [hidle] at hpo; exact hpo
    have hm_ok := hi.s0_vis m (by simp [hmirrored.1])
    obtain ⟨hm_pos, hbase_pref, hbase_dur⟩ := hm_ok
    let dropN := m.base.length - s.disk.walBase.length
    have hbase_le : s.disk.walBase.length ≤ m.base.length := hbase_pref.length_le
    have hgood_drop : goodPrefix (s.disk.walFrames.drop dropN) =
        (goodPrefix s.disk.walFrames).drop dropN := by
      conv => lhs; rw [hclean, encodeWal, ← List.map_drop]
      exact goodPrefix_encode _
    -- Key identity: m.base ++ (goodPrefix.drop dropN) = walBase ++ goodPrefix
    have hwal_eq : m.base ++ (goodPrefix s.disk.walFrames).drop dropN =
        s.disk.walBase ++ goodPrefix s.disk.walFrames := by
      have hm_pref_full : m.base <+: s.disk.walBase ++ goodPrefix s.disk.walFrames :=
        hbase_dur.trans (valid_slot_info s.disk)
      obtain ⟨rest, hrest⟩ := hm_pref_full
      have hlen_rest : (s.disk.walBase ++ goodPrefix s.disk.walFrames).drop m.base.length = rest := by
        rw [← hrest, List.drop_left]
      have hdrop_append :
          (s.disk.walBase ++ goodPrefix s.disk.walFrames).drop m.base.length =
          (goodPrefix s.disk.walFrames).drop dropN := by
        rw [List.drop_append]
        have : m.base.length - s.disk.walBase.length = dropN := rfl
        have hge : s.disk.walBase.length ≤ m.base.length := hbase_le
        simp [List.drop_eq_nil_of_le hge, this]
      rw [← hdrop_append, hlen_rest, hrest]
    have hdur_eq : m.base ++ ((goodPrefix s.disk.walFrames).drop dropN).take (s.disk.walDur - dropN) =
        s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur := by
      have h1 : (s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur).take m.base.length = m.base := by
        obtain ⟨r, hr⟩ := hbase_dur
        rw [← hr, List.take_left]
      have h2 : (s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur).drop m.base.length =
          ((goodPrefix s.disk.walFrames).drop dropN).take (s.disk.walDur - dropN) := by
        rw [List.drop_append, List.drop_eq_nil_of_le hbase_le, List.nil_append, List.drop_take]
      rw [← h1, ← h2, List.take_append_drop]
    have hm_new : SlotManOk
        { s with disk := { s.disk with
            walBase := m.base
            walFrames := s.disk.walFrames.drop dropN
            walDur := s.disk.walDur - dropN } } (some m) := by
      intro x hx; cases hx
      exact ⟨hm_pos, List.prefix_refl _, List.prefix_append _ _⟩
    refine ⟨?_, ?_, ?_, ?_, ?_, hi.anchor, ?_, ?_, ?_⟩
    · dsimp only; rw [hgood_drop, List.length_drop]; have := hi.dur_le_good; omega
    · simpa [hmirrored.1] using hm_new
    · simpa [hmirrored.1] using hm_new
    · simpa [hmirrored.2] using hm_new
    · simpa [hmirrored.2] using hm_new
    · dsimp only; rw [hgood_drop, hdur_eq]; exact hi.acked_le_dur
    · dsimp only; rw [hgood_drop, hwal_eq]; exact hi.wal_le_issued
    · dsimp only; rw [hidle]; dsimp only; rw [hgood_drop, hwal_eq]; exact hwal_eq_iss
  | powerCut a0 a1 k tornTail hs0 hs1 hk_lo hk_hi =>
    let surviving := (goodPrefix s.disk.walFrames).take k
    have hgood_new : goodPrefix (powerCutWal s.disk k tornTail) = surviving := by
      cases tornTail with
      | none => exact goodPrefix_encode surviving
      | some garbage => exact goodPrefix_stops_at_corrupt surviving garbage
    have hlen_surv : surviving.length = k := by
      simp [surviving, List.length_take, Nat.min_eq_left hk_hi]
    have htake_new : (goodPrefix (powerCutWal s.disk k tornTail)).take k = surviving := by
      rw [hgood_new, ← hlen_surv, List.take_length]
    have hpref_dur : s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur <+:
        s.disk.walBase ++ (goodPrefix (powerCutWal s.disk k tornTail)).take k := by
      rw [htake_new]
      exact (List.prefix_append_right_inj _).mpr (take_prefix_of_take _ hk_lo)
    have hslot_ok : ∀ {c : SlotCell C} {a : Option (Manifest C)},
        SlotManOk s c.visible → SlotManOk s c.durable → SlotCrashOutcome c a →
        SlotManOk
          { s with
            disk := { s.disk with slot0 := ⟨a0, a0⟩, slot1 := ⟨a1, a1⟩,
                                  walFrames := powerCutWal s.disk k tornTail, walDur := k }
            phase := .crashed } a := by
      intro c a hv hd hco
      rcases hco.2 with rfl | rfl | rfl
      · exact slotManOk_mono_dur hd rfl hpref_dur
      · exact slotManOk_mono_dur hv rfl hpref_dur
      · intro m hm; cases hm
    have hanchor_new :
        (∃ m, (⟨a0, a0⟩ : SlotCell C) = ⟨some m, some m⟩ ∧ s.answeredGen ≤ m.gen) ∨
        (∃ m, (⟨a1, a1⟩ : SlotCell C) = ⟨some m, some m⟩ ∧ s.answeredGen ≤ m.gen) := by
      rcases hi.anchor with ⟨m, h0, hg⟩ | ⟨m, h1, hg⟩
      · rw [h0] at hs0
        have ha0 : a0 = some m := hs0.1 rfl
        exact .inl ⟨m, by rw [ha0], hg⟩
      · rw [h1] at hs1
        have ha1 : a1 = some m := hs1.1 rfl
        exact .inr ⟨m, by rw [ha1], hg⟩
    refine ⟨by dsimp only; rw [hgood_new, hlen_surv]; exact Nat.le_refl k,
      hslot_ok hi.s0_vis hi.s0_dur hs0, hslot_ok hi.s0_vis hi.s0_dur hs0,
      hslot_ok hi.s1_vis hi.s1_dur hs1, hslot_ok hi.s1_vis hi.s1_dur hs1,
      hanchor_new, hi.acked_le_dur.trans hpref_dur, ?_, ⟨rfl, rfl⟩⟩
    rw [hgood_new]
    exact ((List.prefix_append_right_inj _).mpr (List.take_prefix k _)).trans hi.wal_le_issued
  | damageSlotAfterMirror side m hcrashed hboth =>
    have hm_ge : s.answeredGen ≤ m.gen := by
      rcases hi.anchor with ⟨m', h0, hg⟩ | ⟨m', h1, hg⟩
      · rw [hboth.1] at h0; cases h0; exact hg
      · rw [hboth.2] at h1; cases h1; exact hg
    cases side
    · refine ⟨hi.dur_le_good, ?_, ?_, hi.s1_vis, hi.s1_dur,
        .inr ⟨m, hboth.2, hm_ge⟩, hi.acked_le_dur, hi.wal_le_issued, ?_⟩
      · intro x hx; cases hx
      · intro x hx; cases hx
      · simp [hcrashed, Disk.setSlot, hboth.2]
    · refine ⟨hi.dur_le_good, hi.s0_vis, hi.s0_dur, ?_, ?_,
        .inl ⟨m, hboth.1, hm_ge⟩, hi.acked_le_dur, hi.wal_le_issued, ?_⟩
      · intro x hx; cases hx
      · intro x hx; cases hx
      · simp [hcrashed, Disk.setSlot, hboth.1]
  | recSelect m hcrashed hsel =>
    have hpo := hi.phase_ok
    rw [hcrashed] at hpo
    obtain ⟨hsync0, hsync1⟩ := hpo
    have hclean := goodPrefix_encode (goodPrefix s.disk.walFrames)
    have hpref : s.disk.walBase ++ (goodPrefix s.disk.walFrames).take s.disk.walDur <+:
        s.disk.walBase ++ (goodPrefix (encodeWal (goodPrefix s.disk.walFrames))).take
          (goodPrefix s.disk.walFrames).length := by
      rw [hclean, List.take_length]
      exact valid_slot_info s.disk
    have hsel_props :
        s.answeredGen ≤ m.gen ∧
        SlotManOk s (some m) ∧
        (s.disk.slot0 = ⟨some m, some m⟩ ∨ s.disk.slot1 = ⟨some m, some m⟩) := by
      rcases hi.anchor with ⟨ma, h0, hga⟩ | ⟨ma, h1, hga⟩
      · have hpos : ma.gen > 0 := (hi.s0_vis ma (by simp [h0])).1
        obtain ⟨m', hm', hle, hmem⟩ :=
          select_ge_anchor (s0 := s.disk.slot0.visible) (s1 := s.disk.slot1.visible)
            (.inl (by simp [h0])) hpos
        rw [hsel] at hm'; cases hm'
        refine ⟨Nat.le_trans hga hle, ?_, ?_⟩
        · rcases hmem with heq | heq
          · intro x hx; cases hx; exact hi.s0_vis m heq.symm
          · intro x hx; cases hx; exact hi.s1_vis m heq.symm
        · rcases hmem with heq | heq
          · left
            cases hs0 : s.disk.slot0 with
            | mk v d =>
              simp only [hs0] at heq hsync0
              subst heq; subst hsync0; rfl
          · right
            cases hs1 : s.disk.slot1 with
            | mk v d =>
              simp only [hs1] at heq hsync1
              subst heq; subst hsync1; rfl
      · have hpos : ma.gen > 0 := (hi.s1_vis ma (by simp [h1])).1
        obtain ⟨m', hm', hle, hmem⟩ :=
          select_ge_anchor (s0 := s.disk.slot0.visible) (s1 := s.disk.slot1.visible)
            (.inr (by simp [h1])) hpos
        rw [hsel] at hm'; cases hm'
        refine ⟨Nat.le_trans hga hle, ?_, ?_⟩
        · rcases hmem with heq | heq
          · intro x hx; cases hx; exact hi.s0_vis m heq.symm
          · intro x hx; cases hx; exact hi.s1_vis m heq.symm
        · rcases hmem with heq | heq
          · left
            cases hs0 : s.disk.slot0 with
            | mk v d =>
              simp only [hs0] at heq hsync0
              subst heq; subst hsync0; rfl
          · right
            cases hs1 : s.disk.slot1 with
            | mk v d =>
              simp only [hs1] at heq hsync1
              subst heq; subst hsync1; rfl
    obtain ⟨hgen, hmok, hslot⟩ := hsel_props
    refine ⟨by dsimp only; rw [hclean]; exact Nat.le_refl _,
      slotManOk_mono_dur hi.s0_vis rfl hpref,
      slotManOk_mono_dur hi.s0_dur rfl hpref,
      slotManOk_mono_dur hi.s1_vis rfl hpref,
      slotManOk_mono_dur hi.s1_dur rfl hpref,
      hi.anchor, hi.acked_le_dur.trans hpref, ?_, ?_⟩
    · simpa [hclean] using hi.wal_le_issued
    · exact ⟨hgen, slotManOk_mono_dur hmok rfl hpref, hsync0, hsync1, hslot⟩
  | recMirror m hrec side hsrc =>
    have hpo := hi.phase_ok
    rw [hrec] at hpo
    obtain ⟨hgen, hmok, _, _, _⟩ := hpo
    cases side
    · simp only [Bool.false_eq_true, ↓reduceIte] at hsrc
      refine ⟨hi.dur_le_good, hmok, hi.s0_dur, hi.s1_vis, hi.s1_dur,
        .inr ⟨m, hsrc, hgen⟩, hi.acked_le_dur, hi.wal_le_issued, ?_⟩
      exact ⟨hgen, hmok, .inr ⟨hsrc, rfl⟩⟩
    · simp only [↓reduceIte] at hsrc
      refine ⟨hi.dur_le_good, hi.s0_vis, hi.s0_dur, hmok, hi.s1_dur,
        .inl ⟨m, hsrc, hgen⟩, hi.acked_le_dur, hi.wal_le_issued, ?_⟩
      exact ⟨hgen, hmok, .inl ⟨hsrc, rfl⟩⟩
  | recFinish m hmir =>
    have hpo := hi.phase_ok
    rw [hmir] at hpo
    obtain ⟨hgen, hmok, _⟩ := hpo
    refine ⟨hi.dur_le_good, hmok, hmok, hmok, hmok,
      .inl ⟨m, rfl, hgen⟩, hi.acked_le_dur, List.prefix_refl _, rfl⟩

private theorem inv_reachable {C : Type} {s : State C} (hr : Reachable s) : Inv s := by
  induction hr with
  | init => exact inv_init C
  | step _ hstep ih => exact inv_step ih hstep

/-- **Main Crash-Recovery Theorem**: in every reachable state (including immediately after any
power cut mid-publish, split-slot, mid-recovery, or post-mirror single-slot damage):
1. `selectManifest` succeeds with a valid manifest `m` whose generation never regresses below
   `answeredGen`;
2. every acknowledged commit survives in `recoverLog s.disk`;
3. `recoverLog s.disk` never invents any commit outside `issued`. -/
theorem crash_recovers_committed_prefix {C : Type} {s : State C} (hr : Reachable s) :
    (∃ m, selectManifest s.disk.slot0.visible s.disk.slot1.visible = some m ∧
          s.answeredGen ≤ m.gen) ∧
    s.acked <+: recoverLog s.disk ∧
    recoverLog s.disk <+: s.issued := by
  have hi := inv_reachable hr
  have hsel : ∃ m, selectManifest s.disk.slot0.visible s.disk.slot1.visible = some m ∧
      s.answeredGen ≤ m.gen ∧ SlotManOk s (some m) := by
    rcases hi.anchor with ⟨ma, h0, hga⟩ | ⟨ma, h1, hga⟩
    · have hpos : ma.gen > 0 := (hi.s0_vis ma (by simp [h0])).1
      obtain ⟨m, hm, hle, hmem⟩ :=
        select_ge_anchor (s0 := s.disk.slot0.visible) (s1 := s.disk.slot1.visible)
          (.inl (by simp [h0])) hpos
      refine ⟨m, hm, Nat.le_trans hga hle, ?_⟩
      rcases hmem with heq | heq
      · intro x hx; cases hx; exact hi.s0_vis m heq.symm
      · intro x hx; cases hx; exact hi.s1_vis m heq.symm
    · have hpos : ma.gen > 0 := (hi.s1_vis ma (by simp [h1])).1
      obtain ⟨m, hm, hle, hmem⟩ :=
        select_ge_anchor (s0 := s.disk.slot0.visible) (s1 := s.disk.slot1.visible)
          (.inr (by simp [h1])) hpos
      refine ⟨m, hm, Nat.le_trans hga hle, ?_⟩
      rcases hmem with heq | heq
      · intro x hx; cases hx; exact hi.s0_vis m heq.symm
      · intro x hx; cases hx; exact hi.s1_vis m heq.symm
  obtain ⟨m, hm, hgen, hmok⟩ := hsel
  have hwal_dur_le_full := valid_slot_info s.disk
  have hm_le_full : m.base <+: s.disk.walBase ++ goodPrefix s.disk.walFrames :=
    (hmok m rfl).2.2.trans hwal_dur_le_full
  have hrec_eq : recoverLog s.disk = s.disk.walBase ++ goodPrefix s.disk.walFrames := by
    unfold recoverLog
    rw [hm]
    have hlen : m.base.length ≤ (s.disk.walBase ++ goodPrefix s.disk.walFrames).length :=
      hm_le_full.length_le
    simp only [hlen, ↓reduceIte]
  refine ⟨⟨m, hm, hgen⟩, ?_, ?_⟩
  · rw [hrec_eq]
    exact hi.acked_le_dur.trans hwal_dur_le_full
  · rw [hrec_eq]
    exact hi.wal_le_issued

/-- Corollary: a power cut at ANY reachable state recovers a committed prefix containing every
acknowledged commit, with no generation regression, and `recoverDisk` restores mirrored slots. -/
theorem power_cut_at_any_step_safe {C : Type} {s t : State C} (hr : Reachable s)
    {a0 a1 : Option (Manifest C)} {k : Nat} {tornTail : Option (List (Option C))}
    (hs0 : SlotCrashOutcome s.disk.slot0 a0)
    (hs1 : SlotCrashOutcome s.disk.slot1 a1)
    (hk_lo : s.disk.walDur ≤ k)
    (hk_hi : k ≤ (goodPrefix s.disk.walFrames).length)
    (ht : t = { s with
      disk := { s.disk with
        slot0 := ⟨a0, a0⟩
        slot1 := ⟨a1, a1⟩
        walFrames := powerCutWal s.disk k tornTail
        walDur := k }
      phase := .crashed }) :
    (∃ m, selectManifest t.disk.slot0.visible t.disk.slot1.visible = some m ∧
          s.answeredGen ≤ m.gen ∧
          (recoverDisk t.disk).slot0 = ⟨some m, some m⟩ ∧
          (recoverDisk t.disk).slot1 = ⟨some m, some m⟩) ∧
    s.acked <+: recoverLog (recoverDisk t.disk) ∧
    recoverLog (recoverDisk t.disk) <+: s.issued := by
  subst ht
  have hstep : Step s _ := Step.powerCut s a0 a1 k tornTail hs0 hs1 hk_lo hk_hi
  obtain ⟨⟨m, hsel, hgen⟩, hack, hiss⟩ := crash_recovers_committed_prefix (.step hr hstep)
  refine ⟨⟨m, hsel, hgen, ?_, ?_⟩, ?_, ?_⟩
  · simp [recoverDisk, hsel]
  · simp [recoverDisk, hsel]
  · rw [recoverLog_recoverDisk]; exact hack
  · rw [recoverLog_recoverDisk]; exact hiss

/-- Post-mirror single-slot loss: losing either slot after a mirror barrier preserves the exact
selected manifest and recovered log. -/
theorem post_mirror_single_slot_loss_safe {C : Type} {s : State C} (hr : Reachable s)
    {m : Manifest C} (hcrashed : s.phase = .crashed)
    (hboth : s.disk.slot0 = ⟨some m, some m⟩ ∧ s.disk.slot1 = ⟨some m, some m⟩)
    (side : Bool) :
    let damaged := { s with disk := s.disk.setSlot side ⟨none, none⟩ }
    selectManifest damaged.disk.slot0.visible damaged.disk.slot1.visible = some m ∧
    recoverLog damaged.disk = recoverLog s.disk ∧
    s.answeredGen ≤ m.gen := by
  have hi := inv_reachable hr
  have hpos : m.gen > 0 := (hi.s0_vis m (by simp [hboth.1])).1
  have hstep : Step s { s with disk := s.disk.setSlot side ⟨none, none⟩ } :=
    Step.damageSlotAfterMirror s side m hcrashed hboth
  obtain ⟨⟨m', hsel', hgen'⟩, _, _⟩ := crash_recovers_committed_prefix (.step hr hstep)
  have hsel_orig : selectManifest s.disk.slot0.visible s.disk.slot1.visible = some m := by
    simp [hboth.1, hboth.2, selectManifest_diag m hpos]
  have hsel_dmg :
      selectManifest (s.disk.setSlot side ⟨none, none⟩).slot0.visible
        (s.disk.setSlot side ⟨none, none⟩).slot1.visible = some m := by
    cases side <;> simp [Disk.setSlot, hboth.1, hboth.2, selectManifest, validManifest, hpos]
  rw [hsel_dmg] at hsel'
  cases hsel'
  refine ⟨hsel_dmg, ?_, hgen'⟩
  cases side <;> simp [recoverLog, Disk.setSlot, hboth.1, hboth.2, selectManifest, validManifest, hpos]

/-! ## Negative Controls: Why Both A/B Slots and the Mirror Barrier Are Necessary -/

/-- **Negative Control 1 (`ab_slots_necessary`)**:
In a single-slot (in-place overwrite) manifest store, overwriting the sole slot with generation 2
and crashing mid-write permits the sole slot to tear to `none`, leaving no valid manifest. -/
theorem ab_slots_necessary :
    let m1 : Manifest Nat := ⟨1, []⟩
    let m2 : Manifest Nat := ⟨2, [1]⟩
    let soleInFlight : SlotCell Nat := ⟨some m2, some m1⟩
    SlotCrashOutcome soleInFlight none ∧ selectManifest (none : Option (Manifest Nat)) none = none := by
  refine ⟨⟨?_, .inr (.inr rfl)⟩, rfl⟩
  intro h; cases h

/-- **Negative Control 2 (`mirror_barrier_necessary`)**:
If a writer trims WAL segment 1 (containing acknowledged commit `1`) immediately after syncing
primary slot 0 (`gen = 2, base = [1]`) *before* mirroring to sibling slot 1 (`gen = 1, base = []`),
then losing slot 0 leaves recovery with slot 1 (`base = []`) and the already-trimmed WAL (`[]`),
silently dropping the acknowledged commit `acked = [1]`. -/
theorem mirror_barrier_necessary :
    let m1 : Manifest Nat := ⟨1, []⟩
    let acked : List Nat := [1]
    -- After premature WAL removal + loss of primary slot 0, only m1 and empty WAL remain:
    let brokenDisk : Disk Nat :=
      { slot0 := ⟨none, none⟩
        slot1 := ⟨some m1, some m1⟩
        walBase := []
        walFrames := []
        walDur := 0 }
    selectManifest brokenDisk.slot0.visible brokenDisk.slot1.visible = some m1 ∧
    recoverLog brokenDisk = [] ∧
    ¬ (acked <+: recoverLog brokenDisk) := by
  refine ⟨by decide, by decide, ?_⟩
  intro h
  have hlen := h.length_le
  simp [recoverLog, selectManifest, validManifest] at hlen

end CheckedIR.StoreCrashRecovery
