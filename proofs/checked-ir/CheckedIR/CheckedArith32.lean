import CheckedIR.Eval

/-!
Checked 32-bit unsigned ALU equivalence and ZST / non-ZST array layout soundness.

Part 1 proves that the native 32-bit checked arithmetic encodings used on 64-bit registers
(carry-flag add, borrow-flag sub, 64-bit widening multiply with high-half overflow check,
zero-checked div/rem, shift-count-checked masked 32-bit shifts, and bitwise ops) are exact
equivalents of `CheckedIR.evalUnsignedBinary` at `.u32` for all `a b : UInt32`, and preserve
canonical zero-extension (`res.toNat < 2 ^ 32`) across all `BinaryOp`s.

Part 2 proves zero-sized type (ZST) and non-ZST array stride, alignment, containment, and
disjointness invariants, plus the power-of-two bitmask `alignUp` identity and negative controls.
-/

namespace CheckedIR.CheckedArith32

private theorem u64_ext {x y : UInt64} (h : x.toNat = y.toNat) : x = y :=
  UInt64.toBitVec_inj.mp (BitVec.eq_of_toNat_eq h)

private theorem u32_ext {x y : UInt32} (h : x.toNat = y.toNat) : x = y :=
  UInt32.toBitVec_inj.mp (BitVec.eq_of_toNat_eq h)

private theorem toUInt64_toNat (x : UInt32) : x.toUInt64.toNat = x.toNat :=
  UInt32.toNat_toUInt64 x

private theorem toNat_lt_u32 (x : UInt32) : x.toNat < 2 ^ 32 := x.toNat_lt

private theorem u64_ofNat_toNat (n : Nat) : (UInt64.ofNat n).toNat = n % 2 ^ 64 := by
  simp [UInt64.ofNat, UInt64.toNat_ofNat]

/-- Checked `u32` addition matches native 32-bit wrap + unsigned carry check `a + b < a`. -/
theorem u32_add_checked_equiv (a b : UInt32) (fb : Nat) :
    evalUnsignedBinary .add .u32 a.toUInt64 b.toUInt64 (some fb) =
      if a + b < a then .error (some (fb, .overflow))
      else .ok (a + b).toUInt64 := by
  have ha := toNat_lt_u32 a
  have hb := toNat_lt_u32 b
  have hsum_nat : (a + b).toNat = (a.toNat + b.toNat) % 2 ^ 32 := UInt32.toNat_add a b
  have hlt_iff : (a + b < a) ↔ (a.toNat + b.toNat ≥ 2 ^ 32) := by
    rw [UInt32.lt_iff_toNat_lt, hsum_nat]
    by_cases hov : a.toNat + b.toNat < 2 ^ 32
    · rw [Nat.mod_eq_of_lt hov]; omega
    · have hmod : (a.toNat + b.toNat) % 2 ^ 32 = a.toNat + b.toNat - 2 ^ 32 := by
        have h1 : a.toNat + b.toNat - 2 ^ 32 < 2 ^ 32 := by omega
        have h2 : a.toNat + b.toNat = (a.toNat + b.toNat - 2 ^ 32) + 2 ^ 32 := by omega
        conv => lhs; rw [h2]
        rw [Nat.add_mod_right, Nat.mod_eq_of_lt h1]
      rw [hmod]; omega
  unfold evalUnsignedBinary
  simp only [IntTy.isSigned, IntTy.unsignedMax, IntTy.width, toUInt64_toNat, Bool.false_eq_true,
    ↓reduceIte]
  by_cases hov : a.toNat + b.toNat ≤ 2 ^ 32 - 1
  · have hno : ¬ (a + b < a) := by intro h; have := hlt_iff.mp h; omega
    simp only [hov, ↓reduceIte, hno]
    have hlt : a.toNat + b.toNat < 2 ^ 32 := by omega
    apply congrArg Except.ok
    apply u64_ext
    rw [u64_ofNat_toNat, toUInt64_toNat, hsum_nat, Nat.mod_eq_of_lt hlt,
        Nat.mod_eq_of_lt (Nat.lt_trans hlt (by decide))]
  · have hyes : a + b < a := hlt_iff.mpr (by omega)
    simp [hov, hyes]

/-- Checked `u32` subtraction matches native 32-bit wrap + unsigned borrow check `a < b`. -/
theorem u32_sub_checked_equiv (a b : UInt32) (fb : Nat) :
    evalUnsignedBinary .sub .u32 a.toUInt64 b.toUInt64 (some fb) =
      if a < b then .error (some (fb, .overflow))
      else .ok (a - b).toUInt64 := by
  have ha := toNat_lt_u32 a
  have hb := toNat_lt_u32 b
  unfold evalUnsignedBinary
  simp only [IntTy.isSigned, toUInt64_toNat, Bool.false_eq_true, ↓reduceIte]
  by_cases hle : b.toNat ≤ a.toNat
  · have hno : ¬ (a < b) := by rw [UInt32.lt_iff_toNat_lt]; omega
    simp only [hle, ↓reduceIte, hno]
    apply congrArg Except.ok
    apply u64_ext
    rw [u64_ofNat_toNat, toUInt64_toNat, UInt32.toNat_sub_of_le a b (UInt32.le_iff_toNat_le.mpr hle),
        Nat.mod_eq_of_lt (by omega)]
  · have hyes : a < b := by rw [UInt32.lt_iff_toNat_lt]; omega
    simp [hle, hyes]

/-- Widening two `UInt32` values to `UInt64` and multiplying never wraps in 64 bits. -/
theorem u32_mul_widen64_exact (a b : UInt32) :
    (a.toUInt64 * b.toUInt64).toNat = a.toNat * b.toNat := by
  have ha := toNat_lt_u32 a
  have hb := toNat_lt_u32 b
  have hprod : a.toNat * b.toNat < 2 ^ 64 := by
    have h1 : a.toNat * b.toNat ≤ (2 ^ 32 - 1) * (2 ^ 32 - 1) :=
      Nat.mul_le_mul (by omega) (by omega)
    omega
  rw [UInt64.toNat_mul, toUInt64_toNat, toUInt64_toNat, Nat.mod_eq_of_lt hprod]

/-- Checked `u32` multiplication via 64-bit widening multiply and high-32-bit overflow check
`(p >>> 32) != 0` is exact for all `a b : UInt32`. -/
theorem u32_mul_widen64_equiv (a b : UInt32) (fb : Nat) :
    evalUnsignedBinary .mul .u32 a.toUInt64 b.toUInt64 (some fb) =
      let p := a.toUInt64 * b.toUInt64
      if (p >>> 32) != 0 then .error (some (fb, .overflow))
      else .ok p := by
  have hexact := u32_mul_widen64_exact a b
  have hshr : ((a.toUInt64 * b.toUInt64) >>> 32).toNat = (a.toNat * b.toNat) / 2 ^ 32 := by
    rw [UInt64.toNat_shiftRight, hexact]
    simp [Nat.shiftRight_eq_div_pow]
  have hhi_zero : (((a.toUInt64 * b.toUInt64) >>> 32) != 0) = true ↔
      a.toNat * b.toNat ≥ 2 ^ 32 := by
    constructor
    · intro h
      have hne : (a.toUInt64 * b.toUInt64) >>> 32 ≠ 0 := by simpa using h
      have hnat : ((a.toUInt64 * b.toUInt64) >>> 32).toNat ≠ 0 := by
        intro hz
        exact hne (u64_ext (by simpa using hz))
      rw [hshr] at hnat
      rcases Nat.lt_or_ge (a.toNat * b.toNat) (2 ^ 32) with hlt | hge
      · exact absurd (Nat.div_eq_of_lt hlt) hnat
      · exact hge
    · intro hge
      have hdiv : 0 < (a.toNat * b.toNat) / 2 ^ 32 := Nat.div_pos hge (by decide)
      have hne : (a.toUInt64 * b.toUInt64) >>> 32 ≠ 0 := by
        intro hz
        have : ((a.toUInt64 * b.toUInt64) >>> 32).toNat = 0 := by simp [hz]
        omega
      simpa using hne
  unfold evalUnsignedBinary
  simp only [IntTy.isSigned, IntTy.unsignedMax, IntTy.width, toUInt64_toNat, Bool.false_eq_true,
    ↓reduceIte]
  by_cases hle : a.toNat * b.toNat ≤ 2 ^ 32 - 1
  · have hno : (((a.toUInt64 * b.toUInt64) >>> 32) != 0) = false := by
      cases hc : ((a.toUInt64 * b.toUInt64) >>> 32) != 0 with
      | false => rfl
      | true => have := hhi_zero.mp hc; omega
    simp only [hle, ↓reduceIte, hno, Bool.false_eq_true]
    apply congrArg Except.ok
    apply u64_ext
    rw [u64_ofNat_toNat, hexact, Nat.mod_eq_of_lt (by omega)]
  · have hyes : (((a.toUInt64 * b.toUInt64) >>> 32) != 0) = true := hhi_zero.mpr (by omega)
    simp [hle, hyes]

/-- Checked `u32` division matches zero-guarded native `UInt32` division. -/
theorem u32_div_checked_equiv (a b : UInt32) (fb : Nat) :
    evalUnsignedBinary .div .u32 a.toUInt64 b.toUInt64 (some fb) =
      if b == 0 then .error (some (fb, .division))
      else .ok (a / b).toUInt64 := by
  have ha := toNat_lt_u32 a
  unfold evalUnsignedBinary
  simp only [IntTy.isSigned, toUInt64_toNat, Bool.false_eq_true, ↓reduceIte]
  by_cases hz : b.toNat = 0
  · have hb0 : b = 0 := u32_ext (by simpa using hz)
    simp [hb0]
  · have hbn0 : (b == 0) = false := by
      cases hc : (b == 0) with
      | false => rfl
      | true =>
        have hb0 : b = 0 := by simpa using hc
        exact absurd (by simp [hb0]) hz
    have hq_lt : a.toNat / b.toNat < 2 ^ 32 := Nat.lt_of_le_of_lt (Nat.div_le_self _ _) ha
    simp only [beq_iff_eq, hz, ↓reduceIte, hbn0, Bool.false_eq_true]
    apply congrArg Except.ok
    apply u64_ext
    rw [u64_ofNat_toNat, toUInt64_toNat, UInt32.toNat_div,
        Nat.mod_eq_of_lt (Nat.lt_trans hq_lt (by decide))]

/-- Checked `u32` remainder matches zero-guarded native `UInt32` remainder. -/
theorem u32_rem_checked_equiv (a b : UInt32) (fb : Nat) :
    evalUnsignedBinary .rem .u32 a.toUInt64 b.toUInt64 (some fb) =
      if b == 0 then .error (some (fb, .division))
      else .ok (a % b).toUInt64 := by
  have ha := toNat_lt_u32 a
  unfold evalUnsignedBinary
  simp only [IntTy.isSigned, toUInt64_toNat, Bool.false_eq_true, ↓reduceIte]
  by_cases hz : b.toNat = 0
  · have hb0 : b = 0 := u32_ext (by simpa using hz)
    simp [hb0]
  · have hbn0 : (b == 0) = false := by
      cases hc : (b == 0) with
      | false => rfl
      | true =>
        have hb0 : b = 0 := by simpa using hc
        exact absurd (by simp [hb0]) hz
    have hr_lt : a.toNat % b.toNat < 2 ^ 32 := Nat.lt_of_le_of_lt (Nat.mod_le _ _) ha
    simp only [beq_iff_eq, hz, ↓reduceIte, hbn0, Bool.false_eq_true]
    apply congrArg Except.ok
    apply u64_ext
    rw [u64_ofNat_toNat, toUInt64_toNat, UInt32.toNat_mod,
        Nat.mod_eq_of_lt (Nat.lt_trans hr_lt (by decide))]

/-- Euclidean division-remainder identity for every nonzero `UInt32` divisor. -/
theorem u32_div_rem_identity (a b : UInt32) (hb : b ≠ 0) :
    (a / b).toNat * b.toNat + (a % b).toNat = a.toNat ∧ (a % b).toNat < b.toNat := by
  have hbpos : 0 < b.toNat := by
    rcases Nat.eq_zero_or_pos b.toNat with hz | hpos
    · exact absurd (u32_ext (by simpa using hz)) hb
    · exact hpos
  rw [UInt32.toNat_div, UInt32.toNat_mod]
  refine ⟨?_, Nat.mod_lt _ hbpos⟩
  have h := Nat.div_add_mod a.toNat b.toNat
  rw [Nat.mul_comm] at h
  exact h

/-- Checked `u32` left shift matches range-checked native 32-bit left shift (masking to 32 bits). -/
theorem u32_shl_checked_equiv (a b : UInt32) (fb : Nat) :
    evalUnsignedBinary .shl .u32 a.toUInt64 b.toUInt64 (some fb) =
      if b ≥ 32 then .error (some (fb, .overflow))
      else .ok (a <<< b).toUInt64 := by
  unfold evalUnsignedBinary
  simp only [IntTy.isSigned, IntTy.width, toUInt64_toNat, Bool.false_eq_true, ↓reduceIte]
  by_cases hge : b.toNat ≥ 32
  · have hbge : b ≥ 32 := UInt32.le_iff_toNat_le.mpr hge
    simp [hge, hbge]
  · have hlt : b.toNat < 32 := by omega
    have hbnge : ¬ (b ≥ 32) := by
      intro h
      have := UInt32.le_iff_toNat_le.mp h
      change 32 ≤ b.toNat at this
      omega
    simp only [hge, ↓reduceIte, hbnge]
    apply congrArg Except.ok
    apply u64_ext
    have hmod_lt : (a.toNat <<< b.toNat) % 2 ^ 32 < 2 ^ 32 := Nat.mod_lt _ (by decide)
    rw [u64_ofNat_toNat, toUInt64_toNat, UInt32.toNat_shiftLeft,
        Nat.mod_eq_of_lt hlt, Nat.mod_eq_of_lt (Nat.lt_trans hmod_lt (by decide))]

/-- Checked `u32` logical right shift matches range-checked native 32-bit right shift. -/
theorem u32_shr_checked_equiv (a b : UInt32) (fb : Nat) :
    evalUnsignedBinary .shr .u32 a.toUInt64 b.toUInt64 (some fb) =
      if b ≥ 32 then .error (some (fb, .overflow))
      else .ok (a >>> b).toUInt64 := by
  have ha := toNat_lt_u32 a
  unfold evalUnsignedBinary
  simp only [IntTy.isSigned, IntTy.width, toUInt64_toNat, Bool.false_eq_true, ↓reduceIte]
  by_cases hge : b.toNat ≥ 32
  · have hbge : b ≥ 32 := UInt32.le_iff_toNat_le.mpr hge
    simp [hge, hbge]
  · have hlt : b.toNat < 32 := by omega
    have hbnge : ¬ (b ≥ 32) := by
      intro h
      have := UInt32.le_iff_toNat_le.mp h
      change 32 ≤ b.toNat at this
      omega
    simp only [hge, ↓reduceIte, hbnge]
    apply congrArg Except.ok
    apply u64_ext
    have hshr_le : a.toNat >>> b.toNat ≤ a.toNat := by
      rw [Nat.shiftRight_eq_div_pow]; exact Nat.div_le_self _ _
    rw [u64_ofNat_toNat, toUInt64_toNat, UInt32.toNat_shiftRight,
        Nat.mod_eq_of_lt hlt, Nat.mod_eq_of_lt (by omega)]

/-- Bitwise operations on zero-extended `UInt32` values commute with `toUInt64`. -/
theorem u32_bitAnd_equiv (a b : UInt32) :
    evalUnsignedBinary .bitAnd .u32 a.toUInt64 b.toUInt64 none = .ok (a &&& b).toUInt64 := by
  unfold evalUnsignedBinary
  simp only [IntTy.isSigned, Option.isNone_none, Bool.false_eq_true, ↓reduceIte]
  apply congrArg Except.ok
  apply u64_ext
  rw [UInt64.toNat_and, toUInt64_toNat, toUInt64_toNat, toUInt64_toNat, UInt32.toNat_and]

theorem u32_bitOr_equiv (a b : UInt32) :
    evalUnsignedBinary .bitOr .u32 a.toUInt64 b.toUInt64 none = .ok (a ||| b).toUInt64 := by
  unfold evalUnsignedBinary
  simp only [IntTy.isSigned, Option.isNone_none, Bool.false_eq_true, ↓reduceIte]
  apply congrArg Except.ok
  apply u64_ext
  rw [UInt64.toNat_or, toUInt64_toNat, toUInt64_toNat, toUInt64_toNat, UInt32.toNat_or]

theorem u32_bitXor_equiv (a b : UInt32) :
    evalUnsignedBinary .bitXor .u32 a.toUInt64 b.toUInt64 none = .ok (a ^^^ b).toUInt64 := by
  unfold evalUnsignedBinary
  simp only [IntTy.isSigned, Option.isNone_none, Bool.false_eq_true, ↓reduceIte]
  apply congrArg Except.ok
  apply u64_ext
  rw [UInt64.toNat_xor, toUInt64_toNat, toUInt64_toNat, toUInt64_toNat, UInt32.toNat_xor]

/-- **Canonical zero-extension invariant**: every successful `.u32` binary evaluation on canonical
zero-extended `UInt32` inputs yields a canonical zero-extended 32-bit value (`res.toNat < 2 ^ 32`),
never leaving dirty upper bits in a 64-bit register. -/
theorem u32_result_canonical (op : BinaryOp) (a b : UInt32) (fail : Option Nat) (res : UInt64)
    (hok : evalUnsignedBinary op .u32 a.toUInt64 b.toUInt64 fail = .ok res) :
    res.toNat < 2 ^ 32 := by
  cases op with
  | bitAnd =>
    cases fail with
    | some _ => simp [evalUnsignedBinary, IntTy.isSigned] at hok
    | none =>
      rw [u32_bitAnd_equiv] at hok; cases hok
      rw [toUInt64_toNat]; exact toNat_lt_u32 _
  | bitOr =>
    cases fail with
    | some _ => simp [evalUnsignedBinary, IntTy.isSigned] at hok
    | none =>
      rw [u32_bitOr_equiv] at hok; cases hok
      rw [toUInt64_toNat]; exact toNat_lt_u32 _
  | bitXor =>
    cases fail with
    | some _ => simp [evalUnsignedBinary, IntTy.isSigned] at hok
    | none =>
      rw [u32_bitXor_equiv] at hok; cases hok
      rw [toUInt64_toNat]; exact toNat_lt_u32 _
  | add =>
    cases fail with
    | none => simp [evalUnsignedBinary, IntTy.isSigned] at hok
    | some fb =>
      rw [u32_add_checked_equiv] at hok
      split at hok <;> cases hok
      rw [toUInt64_toNat]; exact toNat_lt_u32 _
  | sub =>
    cases fail with
    | none => simp [evalUnsignedBinary, IntTy.isSigned] at hok
    | some fb =>
      rw [u32_sub_checked_equiv] at hok
      split at hok <;> cases hok
      rw [toUInt64_toNat]; exact toNat_lt_u32 _
  | mul =>
    cases fail with
    | none => simp [evalUnsignedBinary, IntTy.isSigned] at hok
    | some fb =>
      unfold evalUnsignedBinary at hok
      simp only [IntTy.isSigned, IntTy.unsignedMax, IntTy.width, toUInt64_toNat,
        Bool.false_eq_true, ↓reduceIte] at hok
      split at hok
      · next hle =>
        cases hok
        rw [u64_ofNat_toNat, Nat.mod_eq_of_lt (by omega)]
        omega
      · cases hok
  | div =>
    cases fail with
    | none => simp [evalUnsignedBinary, IntTy.isSigned] at hok
    | some fb =>
      rw [u32_div_checked_equiv] at hok
      split at hok <;> cases hok
      rw [toUInt64_toNat]; exact toNat_lt_u32 _
  | rem =>
    cases fail with
    | none => simp [evalUnsignedBinary, IntTy.isSigned] at hok
    | some fb =>
      rw [u32_rem_checked_equiv] at hok
      split at hok <;> cases hok
      rw [toUInt64_toNat]; exact toNat_lt_u32 _
  | shl =>
    unfold evalUnsignedBinary at hok
    simp only [IntTy.isSigned, IntTy.width, toUInt64_toNat, Bool.false_eq_true, ↓reduceIte] at hok
    split at hok
    · cases hok
    · cases hok
      have hmod : (a.toNat <<< b.toNat) % 2 ^ 32 < 2 ^ 32 := Nat.mod_lt _ (by decide)
      rw [u64_ofNat_toNat, Nat.mod_eq_of_lt (Nat.lt_trans hmod (by decide))]
      exact hmod
  | shr =>
    unfold evalUnsignedBinary at hok
    simp only [IntTy.isSigned, IntTy.width, toUInt64_toNat, Bool.false_eq_true, ↓reduceIte] at hok
    split at hok
    · cases hok
    · cases hok
      have hle : a.toNat >>> b.toNat ≤ a.toNat := by
        rw [Nat.shiftRight_eq_div_pow]; exact Nat.div_le_self _ _
      have ha := toNat_lt_u32 a
      rw [u64_ofNat_toNat, Nat.mod_eq_of_lt (by omega)]
      omega
  | min | max => simp [evalUnsignedBinary, IntTy.isSigned] at hok

/-- **Negative Control (`shl32_unmasked_64bit_diverges`)**:
An unmasked 64-bit left shift on zero-extended `UInt32` values leaks bit 31 into bit 32,
diverging from `evalUnsignedBinary .shl .u32` and breaking canonical 32-bit zero-extension. -/
theorem shl32_unmasked_64bit_diverges :
    let a : UInt32 := 0x80000000
    let b : UInt32 := 1
    evalUnsignedBinary .shl .u32 a.toUInt64 b.toUInt64 (some 0) = .ok 0 ∧
    (a.toUInt64 <<< b.toUInt64) = (0x100000000 : UInt64) ∧
    ¬ ((a.toUInt64 <<< b.toUInt64).toNat < 2 ^ 32) := by
  exact ⟨rfl, by decide, by decide⟩

/-! ## ZST & Non-ZST Type Layout, Array Stride, and Alignment Soundness -/

/-- Size and alignment of a laid-out type (`align > 0` for well-formed layouts). -/
structure TypeLayout where
  size : Nat
  align : Nat
  deriving DecidableEq, Repr

/-- Round `n` up to the smallest multiple of `align` (`align > 0`). -/
def alignUp (n align : Nat) : Nat :=
  if align = 0 then n else ((n + align - 1) / align) * align

/-- Element-to-element stride in an array of `L`. For a ZST (`L.size = 0`), `stride L = 0`. -/
def stride (L : TypeLayout) : Nat :=
  alignUp L.size L.align

/-- Total byte size of an array of `len` elements of layout `L`. -/
def arraySize (L : TypeLayout) (len : Nat) : Nat :=
  len * stride L

/-- Starting byte offset of element `index` in an array at `base`. -/
def elementOffset (L : TypeLayout) (base index : Nat) : Nat :=
  base + index * stride L

theorem alignUp_zero {a : Nat} (ha : 0 < a) : alignUp 0 a = 0 := by
  unfold alignUp
  have hne : a ≠ 0 := by omega
  simp only [hne, ↓reduceIte, Nat.zero_add]
  have hlt : a - 1 < a := by omega
  rw [Nat.div_eq_of_lt hlt, Nat.zero_mul]

theorem alignUp_dvd (n : Nat) {a : Nat} (ha : 0 < a) : a ∣ alignUp n a := by
  unfold alignUp
  have hne : a ≠ 0 := by omega
  simp only [hne, ↓reduceIte]
  exact Nat.dvd_mul_left a _

theorem alignUp_ge (n : Nat) {a : Nat} (ha : 0 < a) : n ≤ alignUp n a := by
  unfold alignUp
  have hne : a ≠ 0 := by omega
  simp only [hne, ↓reduceIte]
  have hmod := Nat.div_add_mod (n + a - 1) a
  have hrem := Nat.mod_lt (n + a - 1) ha
  rw [Nat.mul_comm] at hmod
  omega

theorem alignUp_lt (n : Nat) {a : Nat} (ha : 0 < a) : alignUp n a < n + a := by
  unfold alignUp
  have hne : a ≠ 0 := by omega
  simp only [hne, ↓reduceIte]
  have hmod := Nat.div_add_mod (n + a - 1) a
  rw [Nat.mul_comm] at hmod
  omega

theorem alignUp_minimal (n m : Nat) {a : Nat} (ha : 0 < a) (hle : n ≤ m) (hdvd : a ∣ m) :
    alignUp n a ≤ m := by
  obtain ⟨q, rfl⟩ := hdvd
  unfold alignUp
  have hne : a ≠ 0 := by omega
  simp only [hne, ↓reduceIte]
  have hq : (n + a - 1) / a ≤ q := by
    have hlt : n + a - 1 < a * (q + 1) := by
      rw [Nat.mul_add, Nat.mul_one]
      omega
    have hdiv_lt : (n + a - 1) / a < q + 1 := by
      rw [Nat.div_lt_iff_lt_mul ha, Nat.mul_comm]
      exact hlt
    omega
  rw [Nat.mul_comm]
  exact Nat.mul_le_mul_left a hq

theorem alignUp_of_dvd {n a : Nat} (ha : 0 < a) (hdvd : a ∣ n) : alignUp n a = n := by
  have h1 := alignUp_ge n ha
  have h2 := alignUp_minimal n n ha (Nat.le_refl n) hdvd
  omega

/-- Power-of-two `alignUp` agrees with the standard 64-bit bitmask `(x + (a - 1)) &&& ~~~(a - 1)`
whenever `x + (a - 1)` does not overflow 64 bits. -/
theorem alignUp_pow2_mask (x : UInt64) (k : Nat) (hk : k < 64)
    (hno_ov : x.toNat + (2 ^ k - 1) < 2 ^ 64) :
    let a : UInt64 := UInt64.ofNat (2 ^ k)
    ((x + (a - 1)) &&& ~~~(a - 1)).toNat = alignUp x.toNat (2 ^ k) := by
  have hpow_pos : 0 < 2 ^ k := Nat.two_pow_pos k
  have hpow_lt64 : 2 ^ k < 2 ^ 64 := Nat.pow_lt_pow_right (by decide) hk
  let a : UInt64 := UInt64.ofNat (2 ^ k)
  have ha_nat : a.toNat = 2 ^ k := by
    rw [u64_ofNat_toNat, Nat.mod_eq_of_lt hpow_lt64]
  have ham1_nat : (a - 1).toNat = 2 ^ k - 1 := by
    have h1 : (1 : UInt64) ≤ a := by
      rw [UInt64.le_iff_toNat_le, ha_nat]; exact hpow_pos
    rw [UInt64.toNat_sub_of_le a 1 h1, ha_nat]
    rfl
  have hsum_nat : (x + (a - 1)).toNat = x.toNat + (2 ^ k - 1) := by
    rw [UInt64.toNat_add, ham1_nat, Nat.mod_eq_of_lt hno_ov]
  have hnot_nat : (~~~(a - 1)).toNat = 2 ^ 64 - 2 ^ k := by
    have hbv : (~~~(a - 1)).toNat = (~~~(a - 1).toBitVec).toNat := rfl
    rw [hbv, BitVec.toNat_not]
    have ham1_bv : (a - 1).toBitVec.toNat = 2 ^ k - 1 := ham1_nat
    rw [ham1_bv]
    omega
  have hand_eq : ∀ (y : Nat), y < 2 ^ 64 →
      y &&& (2 ^ 64 - 2 ^ k) = (y / 2 ^ k) * 2 ^ k := by
    intro y hy
    apply Nat.eq_of_testBit_eq
    intro i
    rw [Nat.testBit_and]
    have hmul : ((y / 2 ^ k) * 2 ^ k).testBit i = if i < k then false else y.testBit i := by
      rw [← Nat.shiftLeft_eq, Nat.testBit_shiftLeft]
      by_cases hi : i < k
      · have hnot : ¬ (k ≤ i) := by omega
        simp [hi, hnot]
      · have hge : k ≤ i := by omega
        simp only [hi, ↓reduceIte, hge, decide_true, Bool.true_and]
        rw [← Nat.shiftRight_eq_div_pow, Nat.testBit_shiftRight]
        have hadd : k + (i - k) = i := by omega
        rw [hadd]
    rw [hmul]
    have hmask_bit : (2 ^ 64 - 2 ^ k).testBit i = decide (k ≤ i ∧ i < 64) := by
      have hdecomp : 2 ^ 64 - 2 ^ k = (2 ^ (64 - k) - 1) <<< k := by
        rw [Nat.shiftLeft_eq, Nat.sub_mul, Nat.one_mul, ← Nat.pow_add]
        have : 64 - k + k = 64 := by omega
        rw [this]
      rw [hdecomp, Nat.testBit_shiftLeft]
      by_cases hge : k ≤ i
      · simp only [hge, decide_true, Bool.true_and, true_and]
        rw [Nat.testBit_two_pow_sub_one]
        by_cases hlt : i < 64
        · have : i - k < 64 - k := by omega
          simp [hlt, this]
        · have : ¬ (i - k < 64 - k) := by omega
          simp [hlt, this]
      · simp [hge]
    rw [hmask_bit]
    by_cases hi : i < k
    · have hnot : ¬ (k ≤ i) := by omega
      simp [hi, hnot]
    · have hge : k ≤ i := by omega
      by_cases h64 : i < 64
      · simp [hi, hge, h64]
      · have hybit : y.testBit i = false := Nat.testBit_lt_two_pow (Nat.lt_of_lt_of_le hy (Nat.pow_le_pow_right (by decide) (by omega)))
        simp [hi, hge, h64, hybit]
  change ((x + (a - 1)) &&& ~~~(a - 1)).toNat = alignUp x.toNat (2 ^ k)
  rw [UInt64.toNat_and, hsum_nat, hnot_nat, hand_eq _ hno_ov]
  unfold alignUp
  have hne : 2 ^ k ≠ 0 := by omega
  simp only [hne, ↓reduceIte]
  have hadd : x.toNat + 2 ^ k - 1 = x.toNat + (2 ^ k - 1) := by omega
  rw [hadd]

/-- **ZST Array Layout Soundness**:
For any zero-sized type (`L.size = 0`, `0 < L.align`):
1. `stride L = 0` and `arraySize L len = 0` for every length `len`;
2. every element offset collapses to `base`, preserving alignment (`L.align ∣ base → L.align ∣ off`);
3. every element's byte footprint `[off, off + L.size)` is empty, so distinct indices share `base`
   with zero overlapping bytes. -/
theorem zst_array_layout_sound (L : TypeLayout) (hz : L.size = 0) (ha : 0 < L.align)
    (base len i : Nat) (haligned : L.align ∣ base) :
    stride L = 0 ∧
    arraySize L len = 0 ∧
    elementOffset L base i = base ∧
    L.align ∣ elementOffset L base i ∧
    (∀ addr, ¬ (elementOffset L base i ≤ addr ∧ addr < elementOffset L base i + L.size)) := by
  have hst : stride L = 0 := by
    unfold stride; rw [hz]; exact alignUp_zero ha
  refine ⟨hst, by simp [arraySize, hst], by simp [elementOffset, hst], ?_, ?_⟩
  · simpa [elementOffset, hst] using haligned
  · intro addr ⟨hlo, hhi⟩
    rw [hz] at hhi
    omega

/-- **Non-ZST Array Layout & Disjointness Soundness**:
For any non-zero-sized type (`0 < L.size`, `0 < L.align`):
1. `L.size ≤ stride L`, `0 < stride L`, and `L.align ∣ stride L`;
2. every element `i < len` is aligned (`L.align ∣ elementOffset L base i`) and lies completely
   within `[base, base + arraySize L len)`;
3. any two distinct indices `i ≠ j` occupy strictly disjoint byte ranges
   `[off i, off i + L.size)` and `[off j, off j + L.size)`. -/
theorem nonzero_array_elements_disjoint (L : TypeLayout) (hpos : 0 < L.size) (ha : 0 < L.align)
    (base len : Nat) (haligned : L.align ∣ base) :
    L.size ≤ stride L ∧
    0 < stride L ∧
    L.align ∣ stride L ∧
    (∀ i, L.align ∣ elementOffset L base i) ∧
    (∀ i, i < len → elementOffset L base i + L.size ≤ base + arraySize L len) ∧
    (∀ i j, i ≠ j →
      elementOffset L base i + L.size ≤ elementOffset L base j ∨
      elementOffset L base j + L.size ≤ elementOffset L base i) := by
  have hge : L.size ≤ stride L := alignUp_ge L.size ha
  have hdvd : L.align ∣ stride L := alignUp_dvd L.size ha
  have hst_pos : 0 < stride L := by omega
  refine ⟨hge, hst_pos, hdvd, ?_, ?_, ?_⟩
  · intro i
    exact Nat.dvd_add haligned (Nat.dvd_mul_left_of_dvd hdvd i)
  · intro i hi
    unfold elementOffset arraySize
    have hstep : (i + 1) * stride L ≤ len * stride L := Nat.mul_le_mul_right _ hi
    rw [Nat.add_mul, Nat.one_mul] at hstep
    omega
  · intro i j hne
    unfold elementOffset
    rcases Nat.lt_or_gt_of_ne hne with hlt | hgt
    · left
      have hstep : (i + 1) * stride L ≤ j * stride L := Nat.mul_le_mul_right _ hlt
      rw [Nat.add_mul, Nat.one_mul] at hstep
      omega
    · right
      have hstep : (j + 1) * stride L ≤ i * stride L := Nat.mul_le_mul_right _ hgt
      rw [Nat.add_mul, Nat.one_mul] at hstep
      omega

/-- **Negative Control (`unaligned_stride_breaks_alignment`)**:
Omitting `alignUp` (using raw `size` as stride for a `{size := 5, align := 4}` struct) leaves
element 1 misaligned relative to `align = 4`, whereas `stride` rounds up to 8 and preserves
alignment. -/
theorem unaligned_stride_breaks_alignment :
    let L : TypeLayout := ⟨5, 4⟩
    stride L = 8 ∧ L.align ∣ elementOffset L 0 1 ∧ ¬ (L.align ∣ (0 + 1 * L.size)) := by
  decide

/-- **Negative Control (`zst_positive_stride_inflates_footprint`)**:
Clamping a ZST's stride to `max 1 (stride L)` inflates a `len`-element ZST array to a non-zero
footprint whenever `len > 0`, violating zero-sized layout equivalence. -/
theorem zst_positive_stride_inflates_footprint (L : TypeLayout) (hz : L.size = 0)
    (ha : 0 < L.align) (len : Nat) (hlen : 0 < len) :
    arraySize L len = 0 ∧ len * max 1 (stride L) > 0 := by
  have hst : stride L = 0 := by unfold stride; rw [hz]; exact alignUp_zero ha
  refine ⟨by simp [arraySize, hst], ?_⟩
  have h1 : max 1 (stride L) = 1 := by simp [hst]
  rw [h1, Nat.mul_one]
  exact hlen

end CheckedIR.CheckedArith32
