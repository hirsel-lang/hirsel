import OwnSoundness.Drop
import OwnSoundness.Write

/-!
# Each act keeps the analysis state a description of the store

`act_sound`: when `apply`'s checks pass on a state that describes the store, the act does
not fault, and the state `apply` gives describes the store the act leaves.
-/

namespace Hirsel.CoreIR.Own

/-! ## Flags, flag reads and borrows -/

theorem flag_sound {P : Prog} {σ : Store} {s : AState} {f : Nat} {v : Option Bool} {b : Bool}
    (h : Abs P σ s) (hv : ∀ c, v = some c → b = c) :
    Abs P { σ with flag := fun g => if g == f then b else σ.flag g }
      (applyAct P s (.flag f v)) := by
  refine Abs.shift h (fun x b' _ hc => ?_) rfl rfl (fun k hk hl => h.loan k hk hl)
    (fun ri hr hst => ?_)
  · by_cases hg : P.guard x = some f
    · have hgb : (P.guard x == some f) = true := by rw [hg]; exact beq_self_eq_true _
      have hb : b' = b := by
        have := hc f hg
        simpa using this
      refine ⟨σ.flag f, fun f' hf' => ?_, fun hh => ?_, fun hd => ?_⟩
      · rw [hg] at hf'
        cases hf'
        rfl
      · simp only [applyAct]
        rw [ifPos hgb]
        exact Bits.flag_half hh (fun c hcv => hb ▸ hv c hcv)
      · simp only [applyAct]
        rw [ifPos hgb]
        exact Bits.flag_d hd (fun c hcv => hb ▸ hv c hcv)
    · have hgb : ¬ (P.guard x == some f) = true := by simpa using hg
      refine ⟨b', fun f' hf' => ?_, ?_, ?_⟩
      · have hne : f' ≠ f := fun he => hg (he ▸ hf')
        have := hc f' hf'
        simpa [hne] using this
      · simp only [applyAct]
        rw [ifNeg hgb]
        exact id
      · simp only [applyAct]
        rw [ifNeg hgb]
        exact id
  · simp only [applyAct, Bool.or_eq_false_iff] at hst
    have hf := reads_get hr
    have hne : ¬ (P.reads.getD ri 0 == f) = true := by
      intro he
      have h2 := hst.2
      rw [hf, beq_iff_eq.mp he] at h2
      simp at h2
    show σ.read ri = if (P.reads.getD ri 0 == f) = true then b else σ.flag (P.reads.getD ri 0)
    rw [ifNeg hne]
    exact h.fresh ri hr hst.1

theorem fresh_sound {P : Prog} {σ : Store} {s : AState} {ri : Nat} (h : Abs P σ s) :
    Abs P { σ with
        read := fun r => if r == ri then σ.flag (P.reads.getD ri 0) else σ.read r }
      (applyAct P s (.fresh ri)) := by
  refine Abs.shift h (fun x b _ hc => ⟨b, hc, id, id⟩) rfl rfl (fun k hk hl => h.loan k hk hl)
    (fun r hr hst => ?_)
  by_cases he : (r == ri) = true
  · show (if (r == ri) = true then σ.flag (P.reads.getD ri 0) else σ.read r) =
      σ.flag (P.reads.getD r 0)
    rw [ifPos he, beq_iff_eq.mp he]
  · have hst' : (if (r == ri) = true then false else s.stale r) = false := hst
    rw [ifNeg he] at hst'
    show (if (r == ri) = true then σ.flag (P.reads.getD ri 0) else σ.read r) =
      σ.flag (P.reads.getD r 0)
    rw [ifNeg he]
    exact h.fresh r hr hst'

theorem lend_sound {P : Prog} {σ : Store} {s : AState} {k : Nat} (h : Abs P σ s) :
    Abs P { σ with loan := fun j => j == k || σ.loan j } (applyAct P s (.lend k)) := by
  refine Abs.shift h (fun x b _ hc => ⟨b, hc, id, id⟩) rfl rfl (fun j hj hl => ?_)
    (fun ri hr hst => h.fresh ri hr hst)
  have hl' : (j == k || σ.loan j) = true := hl
  show (j == k || s.lend j) = true
  simp only [Bool.or_eq_true] at hl' ⊢
  exact hl'.imp id (h.loan j hj)

/-! ## Owners -/

theorem contains_of_mem {l : List Nat} {x : Nat} (h : x ∈ l) : l.contains x = true := by
  simpa using h

theorem Heap.congr {P : Prog} {σ σ' : Store} {s s' : AState} (h : Heap P σ s)
    (hh : σ'.heap = σ.heap) (hv : σ'.val = σ.val)
    (hc : ∀ v, v ∈ P.owned → s'.consumed v = false → s.consumed v = false) : Heap P σ' s' where
  live := fun v ho hcv => by
    rw [hh, hv]
    exact h.live v ho (hc v ho hcv)
  uniq := fun u v b hu hv' hne hcu hcv hvu hvv => by
    rw [hv] at hvu hvv
    exact h.uniq u v b hu hv' hne (hc u hu hcu) (hc v hv' hcv) hvu hvv
  null := fun v hn => by
    rw [hv]
    exact h.null v hn

theorem Heap.le {P : Prog} {σ : Store} {s t : AState} (h : Heap P σ s)
    (hle : s.le P t = true) : Heap P σ t := by
  simp only [AState.le, Bool.and_eq_true, List.all_eq_true, Bool.or_eq_true,
    Bool.not_eq_true'] at hle
  refine h.congr rfl rfl fun v ho hc => ?_
  rcases hle.2 v ho with h1 | h1
  · exact h1
  · rw [h1] at hc
    cases hc

theorem foldl_consumed {α : Type} {f : AState → α → AState}
    (hf : ∀ s a, (f s a).consumed = s.consumed) :
    ∀ (l : List α) (s : AState), (l.foldl f s).consumed = s.consumed
  | [], _ => rfl
  | a :: l, s => (foldl_consumed hf l (f s a)).trans (hf s a)

theorem dropBound_consumed (P : Prog) (s : AState) (q : Pl) (own : List Pl) :
    (dropBound P s q own).consumed = s.consumed := by
  unfold dropBound
  split <;> rfl

theorem dropName_consumed (P : Prog) (own : List Pl) (routed strong : Bool) (s : AState)
    (r : Pl) : (dropName P own routed strong s r).consumed = s.consumed := by
  unfold dropName
  split
  · dsimp only
    rw [foldl_consumed (fun s t => by split <;> first | rfl | exact rfl)]
    split
    · exact dropBound_consumed ..
    · rfl
  · rfl

/-- An act on places leaves the owners as they were. -/
theorem applyAct_consumed (P : Prog) (s : AState) (act : Act)
    (hown : ∀ v, act ≠ .consume v) (hdef : ∀ v, act ≠ .define v) :
    (applyAct P s act).consumed = s.consumed := by
  cases act with
  | drop a =>
    simp only [applyAct, applyDrop]
    rw [foldl_consumed (dropName_consumed P _ _ _),
      foldl_consumed (f := fun s t => dropPlace P s t true) (fun _ _ => rfl)]
  | write a =>
    simp only [applyAct, applyWrite]
    split
    · split <;> rfl
    · rfl
  | derive dest source =>
    simp only [applyAct, applyDerive]
    split <;> rfl
  | consume v => exact absurd rfl (hown v)
  | define v => exact absurd rfl (hdef v)
  | _ => rfl

theorem Heap.keep {P : Prog} {σ σ' : Store} {s : AState} {act : Act} (h : Heap P σ s)
    (hh : σ'.heap = σ.heap) (hv : σ'.val = σ.val)
    (hown : ∀ v, act ≠ .consume v) (hdef : ∀ v, act ≠ .define v) :
    Heap P σ' (applyAct P s act) :=
  h.congr hh hv fun v _ hc => by rwa [applyAct_consumed P s act hown hdef] at hc

theorem Store.revive_heap (P : Prog) (σ : Store) (y : Pl) :
    (σ.revive P y).heap = σ.heap ∧ (σ.revive P y).val = σ.val := by
  unfold Store.revive
  split <;> exact ⟨rfl, rfl⟩

/-- What an owner the analysis says is not consumed holds. -/
theorem Heap.holds {P : Prog} {σ : Store} {s : AState} {v : Nat} (h : Heap P σ s)
    (hc : checkAct P s (.consume v) = true) :
    σ.val v = .null ∨ ∃ b, σ.val v = .cap b ∧ σ.heap b = true ∧
      v ∈ P.owned ∧ s.consumed v = false := by
  simp only [checkAct] at hc
  by_cases ho : P.owned.contains v = true
  · rw [ifPos ho] at hc
    have ho' := List.elem_iff.mp ho
    have hcv : s.consumed v = false := by simpa using hc
    rcases h.live v ho' hcv with hn | ⟨b, hb, hh⟩
    · exact .inl hn
    · exact .inr ⟨b, hb, hh, ho', hcv⟩
  · rw [ifNeg ho] at hc
    exact .inl (h.null v (List.elem_iff.mp hc))

/-! ## One act -/

/-- An act went well: it did not fault, and `s'` describes the store it left and its
owners. -/
def Res.Good (P : Prog) (s' : AState) : Res → Prop
  | .ok σ' => Abs P σ' s' ∧ Heap P σ' s'
  | .fault _ => False

/-- An act on owners leaves the places as they were. -/
theorem Abs.own {P : Prog} {σ : Store} {s : AState} (h : Abs P σ s)
    (heap : Nat → Bool) (val : Nat → Val) (next : Nat) (consumed : Nat → Bool) :
    Abs P { σ with heap := heap, val := val, next := next } { s with consumed := consumed } :=
  Abs.shift h (fun _ b _ hc => ⟨b, hc, id, id⟩) rfl rfl (fun k hk hl => h.loan k hk hl)
    (fun ri hr hst => h.fresh ri hr hst)

theorem act_sound {P : Prog} {σ : Store} {s : AState} {act : Act} {res : Res}
    (hwf : P.wf = true) (hact : act ∈ P.allActs) (h : Abs P σ s) (hH : Heap P σ s)
    (hc : checkAct P s act = true) (hstep : ActStep P σ act res) :
    res.Good P (applyAct P s act) := by
  have hwa := ((wf_iff P).mp hwf).2.2.1 act hact
  have hw : ∀ a, (act = .use a ∨ act = .drop a ∨ act = .write a ∨ act = .invalidate a) →
      P.wfAddr a = true := fun a ha => ((wf_iff P).mp hwf).2.2.2.1 a (mem_addrs hact ha)
  cases hstep with
  | consume_null hv =>
    refine ⟨h.own σ.heap σ.val σ.next _, hH.congr rfl rfl fun u _ hu => ?_⟩
    simp only [applyAct, Bool.or_eq_false_iff] at hu
    exact hu.2
  | consume_none hv =>
    rcases hH.holds hc with hn | ⟨b, hb, _⟩
    · rw [hv] at hn
      cases hn
    · rw [hv] at hb
      cases hb
  | consume_dead hv hd =>
    rcases hH.holds hc with hn | ⟨b, hb, hh, _⟩
    · rw [hv] at hn
      cases hn
    · rw [hv] at hb
      cases hb
      rw [hd] at hh
      cases hh
  | @consume v b hv hb =>
    refine ⟨h.own _ σ.val σ.next _, ?_⟩
    have hown : v ∈ P.owned ∧ s.consumed v = false := by
      rcases hH.holds hc with hn | ⟨b', _, _, ho, hcv⟩
      · rw [hv] at hn
        cases hn
      · exact ⟨ho, hcv⟩
    refine ⟨fun u hu hcu => ?_, fun u w b' hu hw hne hcu hcw => ?_, fun u hn => hH.null u hn⟩
    · simp only [applyAct, Bool.or_eq_false_iff] at hcu
      have hne : u ≠ v := fun he => by simp [he] at hcu
      rcases hH.live u hu hcu.2 with hn | ⟨b', hb', hh⟩
      · exact .inl hn
      · refine .inr ⟨b', hb', ?_⟩
        show (if b' == b then false else σ.heap b') = true
        have : ¬ (b' == b) = true := fun he => by
          rw [beq_iff_eq.mp he] at hb'
          exact hH.uniq u v b hu hown.1 hne hcu.2 hown.2 hb' hv
        rw [ifNeg this]
        exact hh
    · simp only [applyAct, Bool.or_eq_false_iff] at hcu hcw
      exact hH.uniq u w b' hu hw hne hcu.2 hcw.2
  | @define v hn =>
    simp only [checkAct, Bool.and_eq_true, Bool.not_eq_true'] at hc
    have hvo : v ∈ P.owned := List.elem_iff.mp hc.1
    refine ⟨h.own _ _ _ _, ?_⟩
    have hval : ∀ x, ({ σ with
          heap := fun c => c == σ.next || σ.heap c
          val := fun x => if x == v then .cap σ.next else σ.val x
          next := σ.next + 1 } : Store).val x = if x == v then .cap σ.next else σ.val x :=
      fun _ => rfl
    have hcon : ∀ x, (applyAct P s (.define v)).consumed x = (x != v && s.consumed x) :=
      fun _ => rfl
    refine ⟨fun u hu hcu => ?_, fun u w b hu hw hne hcu hcw hvu hvw => ?_, fun u hu => ?_⟩
    · rw [hval]
      by_cases he : (u == v) = true
      · rw [ifPos he]
        exact .inr ⟨σ.next, rfl, by simp⟩
      · rw [ifNeg he]
        rw [hcon] at hcu
        simp only [bne, he, Bool.not_false, Bool.true_and] at hcu
        rcases hH.live u hu hcu with hn' | ⟨b, hb, hh⟩
        · exact .inl hn'
        · exact .inr ⟨b, hb, by simp [hh]⟩
    · rw [hval] at hvu hvw
      rw [hcon] at hcu hcw
      -- the new block is held by no one else
      have fresh : ∀ x, x ∈ P.owned → (x == v) = false → s.consumed x = false →
          σ.val x ≠ .cap σ.next := fun x hx _ hcx he => by
        rcases hH.live x hx hcx with hn' | ⟨b', hb', hh⟩
        · rw [hn'] at he
          cases he
        · rw [he] at hb'
          cases hb'
          rw [hn] at hh
          cases hh
      by_cases hu' : (u == v) = true
      · have hw' : (w == v) = false := by
          rw [beq_iff_eq] at hu'
          cases hwv : (w == v)
          · rfl
          · exact absurd (hu'.trans (beq_iff_eq.mp hwv).symm) hne
        rw [ifPos hu'] at hvu
        rw [ifNeg (by simp [hw'])] at hvw
        simp only [bne, hw', Bool.not_false, Bool.true_and] at hcw
        cases hvu
        exact fresh w hw hw' hcw hvw
      · have hu'' : (u == v) = false := by simpa using hu'
        rw [ifNeg hu'] at hvu
        simp only [bne, hu'', Bool.not_false, Bool.true_and] at hcu
        by_cases hw' : (w == v) = true
        · rw [ifPos hw'] at hvw
          cases hvw
          exact fresh u hu hu'' hcu hvu
        · have hw'' : (w == v) = false := by simpa using hw'
          rw [ifNeg hw'] at hvw
          simp only [bne, hw'', Bool.not_false, Bool.true_and] at hcw
          exact hH.uniq u w b hu hw hne hcu hcw hvu hvw
    · rw [hval]
      have : ¬ (u == v) = true := fun he => by
        rw [beq_iff_eq.mp he] at hu
        rw [contains_of_mem hu] at hc
        cases hc.2
      rw [ifNeg this]
      exact hH.null u hu
  | use_ok => exact ⟨h, hH.keep rfl rfl (fun _ => nofun) (fun _ => nofun)⟩
  | use_dropped hd hin hp =>
    obtain ⟨q, hq, hm⟩ := stuck h (hw _ (Or.inl rfl)) hd hin (by rw [hp]; exact fun hl => nomatch hl)
    have := List.all_eq_true.mp hc q hq
    rw [hm] at this
    cases this
  | use_dangling hd hin hp =>
    obtain ⟨q, hq, hm⟩ := stuck h (hw _ (Or.inl rfl)) hd hin (by rw [hp]; exact fun hl => nomatch hl)
    have := List.all_eq_true.mp hc q hq
    rw [hm] at this
    cases this
  | drop_view hd hv =>
    simp only [checkAct, Bool.and_eq_true, List.all_eq_true] at hc
    have := hc.1.1 _ (den_names h (hw _ (Or.inr (Or.inl rfl))) hd)
    rw [hv] at this
    cases this
  | drop_dropped hd hin hp =>
    simp only [checkAct, Bool.and_eq_true, List.all_eq_true] at hc
    obtain ⟨q, hq, hm⟩ := stuck h (hw _ (Or.inr (Or.inl rfl))) hd hin
      (by rw [hp]; exact fun hl => nomatch hl)
    have := hc.1.2 q hq
    rw [hm] at this
    cases this
  | drop_dangling hd hin hp =>
    simp only [checkAct, Bool.and_eq_true, List.all_eq_true] at hc
    obtain ⟨q, hq, hm⟩ := stuck h (hw _ (Or.inr (Or.inl rfl))) hd hin
      (by rw [hp]; exact fun hl => nomatch hl)
    have := hc.1.2 q hq
    rw [hm] at this
    cases this
  | drop_none _ =>
    exact ⟨h.grow (applyDrop_sub P s _), hH.keep rfl rfl (fun _ => nofun) (fun _ => nofun)⟩
  | drop_cut _ _ =>
    exact ⟨h.grow (applyDrop_sub P s _), hH.keep rfl rfl (fun _ => nofun) (fun _ => nofun)⟩
  | drop_ok hd hcut hh =>
    exact ⟨drop_sound hwf hwa (hw _ (Or.inr (Or.inl rfl))) h hd hcut hh,
      hH.keep hh.heap hh.val (fun _ => nofun) (fun _ => nofun)⟩
  | write_none hd =>
    exact ⟨write_none_sound hwf (hw _ (Or.inr (Or.inr (Or.inl rfl)))) h hd,
      hH.keep rfl rfl (fun _ => nofun) (fun _ => nofun)⟩
  | @write σ' a y fl hd hh hfl =>
    have hr := Store.revive_heap P { σ' with flag := fl } y
    exact ⟨write_sound hwf (hw _ (Or.inr (Or.inr (Or.inl rfl)))) h hd hh hfl,
      hH.keep (hr.1.trans hh.heap) (hr.2.trans hh.val) (fun _ => nofun) (fun _ => nofun)⟩
  | invalidate_none _ =>
    exact ⟨h.grow (invalidate_sub ..), hH.keep rfl rfl (fun _ => nofun) (fun _ => nofun)⟩
  | invalidate hd hh =>
    exact ⟨hung_views hwf h
      (rewrites_of (den_names h (hw _ (Or.inr (Or.inr (Or.inr rfl)))) hd)) hh,
      hH.keep hh.heap hh.val (fun _ => nofun) (fun _ => nofun)⟩
  | «begin» hh =>
    exact ⟨begin_sound hwf (of_decide_eq_true hwa) h hh,
      hH.keep hh.heap hh.val (fun _ => nofun) (fun _ => nofun)⟩
  | dead hh =>
    exact ⟨dead_sound hwf (of_decide_eq_true hwa) h hh,
      hH.keep hh.heap hh.val (fun _ => nofun) (fun _ => nofun)⟩
  | flag hv => exact ⟨flag_sound h hv, hH.keep rfl rfl (fun _ => nofun) (fun _ => nofun)⟩
  | fresh => exact ⟨fresh_sound h, hH.keep rfl rfl (fun _ => nofun) (fun _ => nofun)⟩
  | lend => exact ⟨lend_sound h, hH.keep rfl rfl (fun _ => nofun) (fun _ => nofun)⟩
  | derive =>
    refine ⟨?_, hH.keep rfl rfl (fun _ => nofun) (fun _ => nofun)⟩
    simp only [applyAct, applyDerive]
    split
    · exact h.grow (Sub.of_bits (fun _ _ => ⟨id, id⟩) (fun _ => id) (fun _ => id))
    · exact h

/-- The acts of an instruction, in order. -/
theorem acts_sound {P : Prog} (hwf : P.wf = true) {acts : List Act} {σ : Store} {s : AState}
    {res : Res} (hall : ∀ a, a ∈ acts → a ∈ P.allActs) (h : Abs P σ s) (hH : Heap P σ s)
    (hc : checkActs P s acts = true) (hstep : ActsStep P σ acts res) :
    res.Good P (applyActs P s acts) := by
  induction hstep generalizing s with
  | nil => exact ⟨h, hH⟩
  | cons h1 _ ih =>
    simp only [checkActs, Bool.and_eq_true] at hc
    have ⟨h', hH'⟩ := act_sound hwf (hall _ (List.mem_cons_self ..)) h hH hc.1 h1
    exact ih (fun a ha => hall a (List.mem_cons_of_mem _ ha)) h' hH' hc.2
  | fault h1 =>
    simp only [checkActs, Bool.and_eq_true] at hc
    exact act_sound hwf (hall _ (List.mem_cons_self ..)) h hH hc.1 h1

end Hirsel.CoreIR.Own
