import Places.Quota

/-!
A reference names one birth and one entry at one type. Holding it is authority; its bytes are
not.
-/

namespace Places

structure Birth where
  gen : Nat
  index : Nat
deriving DecidableEq, Repr

/-- The types an entry takes and returns. -/
inductive Ty
  | unit
  | number
  | text
  | list (of : Ty)
deriving DecidableEq, Repr

/-- `places.Ref[A, R]`. -/
structure Ref (arg ret : Ty) where
  birth : Birth
  entry : Nat
deriving DecidableEq, Repr

/-- What a birth exports: each entry's types. -/
abbrev Exports := Birth → Nat → Option (Ty × Ty)

def Store.stands (s : Store) (b : Birth) : Bool :=
  b.gen = s.gen ∧ s.current b.index = .created b.index

/-- Binding checks the entry's types once, so a call need not. -/
def bind (x : Exports) (b : Birth) (entry : Nat) (arg ret : Ty) : Option (Ref arg ret) :=
  if x b entry = some (arg, ret) then some ⟨b, entry⟩ else none

/-- The birth and entry a call through `r` reaches. -/
def Ref.target (s : Store) (r : Ref arg ret) : Option (Birth × Nat) :=
  if s.stands r.birth then some (r.birth, r.entry) else none

theorem bound_reference_is_exact {x : Exports} {b : Birth} {n : Nat} {r : Ref arg ret}
    (h : bind x b n arg ret = some r) :
    r.birth = b ∧ r.entry = n ∧ x r.birth r.entry = some (arg, ret) := by
  unfold bind at h
  split at h
  · next hx => cases h; exact ⟨rfl, rfl, hx⟩
  · cases h

/-- A call reaches the reference's own live birth or nothing. -/
theorem reference_reaches_only_its_birth {s : Store} {r : Ref arg ret} {b : Birth} {n : Nat}
    (h : r.target s = some (b, n)) : b = r.birth ∧ n = r.entry ∧
      ∃ e : Entry, s.entries[b.index]? = some e ∧ e.phase = .live := by
  unfold Ref.target at h
  split at h
  · next hs =>
    cases h
    refine ⟨rfl, rfl, ?_⟩
    simp only [Store.stands, decide_eq_true_eq] at hs
    have hc := hs.2
    unfold Store.current at hc
    split at hc
    · next e he =>
      refine ⟨e, he, ?_⟩
      revert hc
      cases e.phase <;> simp [Phase.reply]
    · cases hc
  · cases h

/-- Once its birth retires a reference reaches nothing, whoever later takes the key and whatever
copy is restored. -/
theorem retired_reference_never_rebinds {w : World} (h : w.Ok) (r : Ref arg ret) {e : Entry}
    (old : r.birth.gen = w.register) (he : w.store.entries[r.birth.index]? = some e)
    (hr : e.phase = .retired) (as : List Act) : r.target (w.run as).store = none := by
  have dead : ∀ (as : List Act) (v : World), v.Ok →
      (r.birth.gen < v.register ∨ (r.birth.gen = v.register ∧
        ∃ x : Entry, v.store.entries[r.birth.index]? = some x ∧ x.phase = .retired)) →
      r.target (v.run as).store = none := by
    intro as
    induction as with
    | nil =>
      intro v hv hd
      simp only [World.run, Ref.target, Store.stands, hv.current]
      rcases hd with hlt | ⟨_, x, hx, hp⟩
      · have : r.birth.gen ≠ v.register := by omega
        simp [this]
      · simp [Store.current, hx, hp, Phase.reply]
    | cons a as ih =>
      intro v hv hd
      refine ih (v.step a) (world_step hv a) ?_
      cases a with
      | commit ev =>
        rcases hd with hlt | ⟨heq, x, hx, hp⟩
        · exact .inl hlt
        · obtain ⟨y, hy, _, _, _, _, _, hq, _⟩ := (apply_keeps v.store ev).entry _ x hx
          exact .inr ⟨heq, y, hy, hq hp⟩
      | restore copy l rs =>
        refine .inl ?_
        simp only [World.step]
        rcases hd with hlt | ⟨heq, _⟩ <;> omega
  exact dead as w h (.inr ⟨old, e, he, hr⟩)

/-- No reference made before a restore reaches anything after it. -/
theorem restored_store_honours_no_old_reference {w : World} (h : w.Ok) (r : Ref arg ret)
    (old : r.birth.gen ≤ w.register) (copy : Store) (l : Nat) (rs : List Nat)
    (as : List Act) : r.target ((w.step (.restore copy l rs)).run as).store = none := by
  have hok := world_run (world_step h (.restore copy l rs)) as
  have hreg : w.register + 1 ≤ _ := register_grows (w.step (.restore copy l rs)) as
  have : r.birth.gen ≠ ((w.step (.restore copy l rs)).run as).register := by omega
  simp [Ref.target, Store.stands, hok.current, this]

/-! ## Holding and sending

The host keeps what each Place holds. Bytes pass between Places freely; a held capability moves
only when its holder passes it on. -/

structure Cap where
  birth : Birth
  entry : Nat
  arg : Ty
  ret : Ty
  rights : List Nat
deriving DecidableEq, Repr

def callRight : Nat := 1
def passRight : Nat := 4

structure Host where
  held : Nat → List Cap
  data : Nat → List (List Nat)

inductive Message
  | bytes (to : Nat) (content : List Nat)
  | pass (src to : Nat) (c : Cap)
  | attenuate (at_ : Nat) (c : Cap) (rights : List Nat)
  | drop (at_ : Nat) (c : Cap)

namespace Host

def deliver (h : Host) : Message → Host
  | .bytes to content => { h with data := put h.data to (content :: h.data to) }
  | .pass src to c =>
    if c ∈ h.held src ∧ passRight ∈ c.rights then
      { h with held := put h.held to (c :: h.held to) }
    else h
  | .attenuate p c rights =>
    if c ∈ h.held p ∧ rights ⊆ c.rights then
      { h with held := put h.held p ({ c with rights } :: h.held p) }
    else h
  | .drop p c => { h with held := put h.held p ((h.held p).filter (· ≠ c)) }

def run (h : Host) : List Message → Host
  | [] => h
  | m :: ms => (h.deliver m).run ms

/-- The host admits a call for what the caller holds, whatever value the caller presents. -/
def admits (h : Host) (caller : Nat) (c : Cap) : Bool :=
  c ∈ h.held caller ∧ callRight ∈ c.rights

end Host

def Cap.within (c d : Cap) : Prop :=
  c.birth = d.birth ∧ c.entry = d.entry ∧ c.arg = d.arg ∧ c.ret = d.ret ∧ c.rights ⊆ d.rights

/-- Every capability held after any exchange restricts one held before it. -/
theorem authority_is_never_made (h : Host) (ms : List Message) (p : Nat) (c : Cap)
    (hc : c ∈ (h.run ms).held p) : ∃ q d, d ∈ h.held q ∧ c.within d := by
  induction ms generalizing h with
  | nil => exact ⟨p, c, hc, rfl, rfl, rfl, rfl, fun _ x => x⟩
  | cons m ms ih =>
    obtain ⟨q, d, hd, w1, w2, w3, w4, w5⟩ := ih (h.deliver m) hc
    have back : ∃ q' d', d' ∈ h.held q' ∧ d.within d' := by
      have self : d ∈ h.held q → ∃ q' d', d' ∈ h.held q' ∧ d.within d' :=
        fun hd => ⟨q, d, hd, rfl, rfl, rfl, rfl, fun _ x => x⟩
      cases m with
      | bytes to content => exact self hd
      | pass src to e =>
        simp only [Host.deliver] at hd
        split at hd
        · next ok =>
          simp only [put] at hd
          split at hd
          · next heq =>
            rcases List.mem_cons.mp hd with rfl | hd
            · exact ⟨src, d, ok.1, rfl, rfl, rfl, rfl, fun _ x => x⟩
            · exact self (heq ▸ hd)
          · exact self hd
        · exact self hd
      | attenuate at_ e rights =>
        simp only [Host.deliver] at hd
        split at hd
        · next ok =>
          simp only [put] at hd
          split at hd
          · next heq =>
            rcases List.mem_cons.mp hd with rfl | hd
            · exact ⟨at_, e, ok.1, rfl, rfl, rfl, rfl, ok.2⟩
            · exact self (heq ▸ hd)
          · exact self hd
        · exact self hd
      | drop at_ e =>
        simp only [Host.deliver, put] at hd
        split at hd
        · next heq => exact self (heq ▸ (List.mem_filter.mp hd).1)
        · exact self hd
    obtain ⟨q', d', hd', v1, v2, v3, v4, v5⟩ := back
    exact ⟨q', d', hd', w1.trans v1, w2.trans v2, w3.trans v3, w4.trans v4,
      fun _ x => v5 (w5 x)⟩

/-- Bytes admit no call that was not admitted already, even bytes that spell a capability. -/
theorem bytes_confer_nothing (h : Host) (sent : List (Nat × List Nat)) (caller : Nat) (c : Cap) :
    (h.run (sent.map fun m => .bytes m.1 m.2)).admits caller c = h.admits caller c := by
  induction sent generalizing h with
  | nil => rfl
  | cons m ms ih =>
    simp only [List.map_cons, Host.run]
    rw [ih]
    rfl

/-- A caller that holds nothing gains nothing from creating: only a holder can pass it on. -/
theorem unheld_capability_is_refused (h : Host) (ms : List Message) (caller : Nat) (c : Cap)
    (none_held : ∀ q, ∀ d ∈ h.held q, d.birth ≠ c.birth) :
    (h.run ms).admits caller c = false := by
  cases hv : (h.run ms).admits caller c with
  | false => rfl
  | true =>
    simp only [Host.admits, decide_eq_true_eq] at hv
    obtain ⟨q, d, hd, w, _⟩ := authority_is_never_made h ms caller c hv.1
    exact absurd w.symm (none_held q d hd)

end Places
