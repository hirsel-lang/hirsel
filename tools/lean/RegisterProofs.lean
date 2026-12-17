import Generated.Register

namespace RegisterProofs
open Hirsel store.history

def expected (candidate : Bytes) (saved : Vector UInt8 48) (origin : Option (Vector UInt8 65)) :
    Bytes :=
  candidate.take 8 ++ saved.toList.take 8 ++ (candidate.drop 16).take 32 ++
  (saved.toList.drop 8).take 8 ++ (candidate.drop 56).take 24 ++ saved.toList.drop 16 ++
  candidate.drop 112 ++ (origin.map Vector.toList).getD []

private theorem splitAtLength (xs a b : Bytes) :
    xs = a ++ b ↔ xs.take a.length = a ∧ xs.drop a.length = b := by
  constructor
  · rintro rfl
    simp
  · rintro ⟨ha, hb⟩
    exact (List.take_append_drop a.length xs).symm.trans (by rw [ha, hb])

private theorem parts (candidate observed : Bytes) (saved : Vector UInt8 48)
    (origin : Option (Vector UInt8 65)) (base : 112 ≤ candidate.length) :
    observed = expected candidate saved origin ↔
      observed.take 8 = candidate.take 8 ∧
      (observed.drop 8).take 8 = saved.toList.take 8 ∧
      (observed.drop 16).take 32 = (candidate.drop 16).take 32 ∧
      (observed.drop 48).take 8 = (saved.toList.drop 8).take 8 ∧
      (observed.drop 56).take 24 = (candidate.drop 56).take 24 ∧
      (observed.drop 80).take 32 = saved.toList.drop 16 ∧
      (observed.drop 112).take (candidate.length - 112) = candidate.drop 112 ∧
      observed.drop candidate.length = (origin.map Vector.toList).getD [] := by
  simp only [expected, List.append_assoc, splitAtLength, List.length_take,
    List.length_drop, Vector.length_toList, List.drop_drop, Nat.min_eq_left (show 8 ≤ candidate.length by omega),
    Nat.min_eq_left (show 32 ≤ candidate.length - 16 by omega),
    Nat.min_eq_left (show 24 ≤ candidate.length - 56 by omega)]
  simp [Nat.add_sub_of_le base]

private abbrev State := Option Bool × Unit

private theorem scan (n : UInt64) (step : UInt64 → State → Except Cause (ForInStep State))
    (p : Nat → Prop) [DecidablePred p]
    (check : ∀ i : UInt64, i.toNat < n.toNat →
      step i (none, ()) = .ok (if p i.toNat then .yield (none, ()) else .done (some false, ()))) :
    forIn (range 0 n) (none, ()) step = .ok
      (if ∀ i < n.toNat, p i then none else some false, ()) := by
  classical
  have aux (xs : List UInt64) (bound : ∀ i ∈ xs, i.toNat < n.toNat) :
      forIn xs (none, ()) step = .ok
        (if ∀ i ∈ xs, p i.toNat then none else some false, ()) := by
    induction xs with
    | nil => simp [pure, Except.pure]
    | cons i xs ih =>
      rw [List.forIn_cons, check i (bound i (by simp))]
      by_cases good : p i.toNat
      · simpa [good, bind, Except.bind] using ih (fun j hj => bound j (by simp [hj]))
      · simp [good, bind, Except.bind, pure, Except.pure]
  have span (x : UInt64) : x ∈ range 0 n ↔ x.toNat < n.toNat := by
    simp [range, List.mem_range']
    constructor
    · rintro ⟨i, hi, rfl⟩
      rw [UInt64.toNat_ofNat_of_lt' (Nat.lt_trans hi n.toNat_lt_size)]
      exact hi
    · intro h
      exact ⟨x.toNat, h, by simp⟩
  rw [aux _ (fun i hi => (span i).mp hi)]
  have iff : (∀ i ∈ range 0 n, p i.toNat) ↔ ∀ i < n.toNat, p i := by
    simp only [span]
    constructor
    · intro h i hi
      have nat := UInt64.toNat_ofNat_of_lt' (n := i) (Nat.lt_trans hi n.toNat_lt_size)
      simpa only [nat] using h (UInt64.ofNat i) (by rwa [nat])
    · exact fun h i => h i.toNat
  simp only [iff]

private theorem span_eq (a b : Bytes) (x y n : Nat) :
    (∀ i < n, a[x + i]? = b[y + i]?) ↔
      (b.drop y).take n = (a.drop x).take n := by
  constructor
  · intro h
    apply List.ext_getElem?
    intro i
    by_cases hi : i < n <;> simp [List.getElem?_take, hi, h]
  · intro h i hi
    simpa [List.getElem?_take, hi] using congrArg (fun l => l[i]?) h.symm

private theorem add_ok (x y : UInt64) (h : x.toNat + y.toNat < 2^64) :
    checkedAdd x y = .ok (UInt64.ofNat (x.toNat + y.toNat)) := by
  simp [checkedAdd, int.checked_add, Width.toNat, Width.size, Width.ofNat, UInt64.size, h]

private theorem either (a b : Bool) :
    Hirsel.orElse (.ok a) (.ok b) = .ok (a || b) := by cases a <;> rfl

/-- Without an origin frame, readback must have the length of the prepared base. -/
theorem claim_rejects_different_length (candidate observed : Bytes) (saved : Vector UInt8 48)
    (h : list.len observed ≠ list.len candidate) :
    history_claim_same candidate saved none observed = .ok false := by
  simp [history_claim_same, Hirsel.orElse, h, bind, Except.bind, pure, Except.pure]

/-- With a saved origin, readback must include the 65-byte frame after the prepared base. -/
theorem claim_rejects_different_origin_length (candidate observed : Bytes)
    (saved : Vector UInt8 48) (origin : Vector UInt8 65) (expected : UInt64)
    (add : int.checked_add (list.len candidate) 65 = some expected)
    (h : (list.len observed).toNat ≠ (list.len candidate).toNat + 65) :
    history_claim_same candidate saved (some origin) observed = .ok false := by
  have ne : list.len observed ≠ expected := by
    intro eq
    apply h
    rw [eq]
    exact int.checked_add_u64 add
  simp [history_claim_same, Hirsel.checkedAdd, add, Hirsel.orElse, ne,
    bind, Except.bind, pure, Except.pure]

/-- The first eight bytes come from the prepared candidate. -/
theorem claim_rejects_changed_prefix (candidate observed : Bytes) (saved : Vector UInt8 48)
    (before after : Bytes) (length : list.len observed = list.len candidate)
    (hc : list.slice candidate 0 8 = .ok before)
    (ho : list.slice observed 0 8 = .ok after)
    (changed : after ≠ before) :
    history_claim_same candidate saved none observed = .ok false := by
  simp [history_claim_same, Hirsel.orElse, length, ho, hc, changed, bind, Except.bind, pure, Except.pure]

theorem claim_iff (candidate observed : Bytes) (saved : Vector UInt8 48)
    (origin : Option (Vector UInt8 65)) (base : 112 ≤ candidate.length)
    (fits : candidate.length + (if origin.isSome then 65 else 0) < 2^64)
    (readable : observed.length < 2^64) :
    history_claim_same candidate saved origin observed = .ok true ↔
      observed = expected candidate saved origin := by
  classical
  have clen : (list.len candidate).toNat = candidate.length :=
    UInt64.toNat_ofNat_of_lt' (by unfold UInt64.size; omega)
  have olen : (list.len observed).toNat = observed.length :=
    UInt64.toNat_ofNat_of_lt' readable
  by_cases length : observed.length = candidate.length + (if origin.isSome then 65 else 0)
  · have size : candidate.length ≤ observed.length := by omega
    rw [parts candidate observed saved origin base]
    unfold history_claim_same
    rw [scan 8 _ (fun i => saved.toList[0 + i]? = observed[8 + i]? ∧
      saved.toList[8 + i]? = observed[48 + i]?)]
    rotate_left
    · intro i hi
      change i.toNat < 8 at hi
      have left := add_ok 8 i (by simp; omega)
      have right := add_ok 48 i (by simp; omega)
      simp (disch := omega) [left, right, getIndex, Nat.mod_eq_of_lt,
        either, bind, Except.bind, pure, Except.pure]
      split <;> simp_all <;> grind
    rw [scan 32 _ (fun i => saved.toList[16 + i]? = observed[80 + i]?)]
    rotate_left
    · intro i hi
      change i.toNat < 32 at hi
      have left := add_ok 16 i (by simp; omega)
      have right := add_ok 80 i (by simp; omega)
      simp (disch := omega) [left, right, getIndex, Nat.mod_eq_of_lt,
        bind, Except.bind, pure, Except.pure]
      split <;> simp_all
    have tail : (candidate.drop 112).length ≤ candidate.length - 112 := by simp
    have last : (saved.toList.drop 16).length ≤ 32 := by simp
    simp only [forall_and, span_eq, List.drop_zero]
    cases origin with
    | none =>
      simp at length
      have eq : list.len observed = list.len candidate := by rw [← UInt64.toNat_inj, olen, clen, length]
      simp (disch := omega) [eq, list.slice, UInt64.le_iff_toNat_le, clen, either, bind,
        Except.bind, pure, Except.pure, ite_eq_left, List.take_of_length_le tail, length, List.take_of_length_le last]
      grind only
    | some frame =>
      simp at length fits
      have eq : checkedAdd (list.len candidate) 65 = .ok (list.len observed) := by
        rw [add_ok _ _ (by simp [clen, fits]), clen]
        simp [list.len, length]
      simp only [eq, bind, Except.bind, pure, Except.pure]
      rw [scan 65 _ (fun i => frame.toList[0 + i]? = observed[candidate.length + i]?)]
      rotate_left
      · intro i hi
        change i.toNat < 65 at hi
        have right := add_ok (list.len candidate) i (by omega)
        simp (disch := omega) [right, clen, getIndex, Nat.mod_eq_of_lt]
        split <;> simp_all
      simp only [span_eq, List.drop_zero]
      have frameSize : (observed.drop candidate.length).length ≤ 65 := by simp [length]
      simp (disch := omega) [list.slice, UInt64.le_iff_toNat_le, clen, either, ite_eq_left,
        List.take_of_length_le tail, List.take_of_length_le last, List.take_of_length_le frameSize,
        List.take_of_length_le (show frame.toList.length ≤ 65 by simp)]
      grind only
  · have ne : observed ≠ expected candidate saved origin := by
      intro h
      apply length
      rw [h]
      cases origin <;> simp [expected] <;> omega
    rw [iff_false_intro ne]
    cases origin with
    | none =>
      simp at length
      have neq : list.len observed ≠ list.len candidate := by
        rw [Ne, ← UInt64.toNat_inj, olen, clen]
        exact length
      rw [claim_rejects_different_length candidate observed saved neq]
      simp
    | some frame =>
      simp at length fits
      have add : int.checked_add (list.len candidate) 65 = some (UInt64.ofNat (candidate.length + 65)) := by
        simp [int.checked_add, Width.toNat, Width.size, Width.ofNat, clen, UInt64.size, fits]
      rw [claim_rejects_different_origin_length candidate observed saved frame _ add
        (by rwa [olen, clen])]
      simp

end RegisterProofs
