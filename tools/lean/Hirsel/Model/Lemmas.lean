import Hirsel.Model.Seq
import Hirsel.Model.Map

/-! When each modelled operation succeeds, and what it returns. -/

namespace Hirsel.Model

class LawfulHInt (α : Type) [HInt α] : Prop where
  inRange_toInt : ∀ a : α, HInt.inRange α (HInt.toInt a) = true
  toInt_ofInt : ∀ n : Int, HInt.inRange α n = true → HInt.toInt (HInt.ofInt n : α) = n
  toInt_inj : ∀ a b : α, HInt.toInt a = HInt.toInt b → a = b

@[simp] theorem toInt_u8 (a : UInt8) : HInt.toInt a = (a.toNat : Int) := rfl
@[simp] theorem toInt_u16 (a : UInt16) : HInt.toInt a = (a.toNat : Int) := rfl
@[simp] theorem toInt_u32 (a : UInt32) : HInt.toInt a = (a.toNat : Int) := rfl
@[simp] theorem toInt_u64 (a : UInt64) : HInt.toInt a = (a.toNat : Int) := rfl
@[simp] theorem toInt_i8 (a : Int8) : HInt.toInt a = a.toInt := rfl
@[simp] theorem toInt_i16 (a : Int16) : HInt.toInt a = a.toInt := rfl
@[simp] theorem toInt_i32 (a : Int32) : HInt.toInt a = a.toInt := rfl
@[simp] theorem toInt_i64 (a : Int64) : HInt.toInt a = a.toInt := rfl

theorem inRange_u8 (n : Int) : HInt.inRange UInt8 n = true ↔ 0 ≤ n ∧ n < 2 ^ 8 := by
  simp [HInt.inRange, HInt.minVal, HInt.maxVal, HInt.signed, HInt.bits]; omega
theorem inRange_u16 (n : Int) : HInt.inRange UInt16 n = true ↔ 0 ≤ n ∧ n < 2 ^ 16 := by
  simp [HInt.inRange, HInt.minVal, HInt.maxVal, HInt.signed, HInt.bits]; omega
theorem inRange_u32 (n : Int) : HInt.inRange UInt32 n = true ↔ 0 ≤ n ∧ n < 2 ^ 32 := by
  simp [HInt.inRange, HInt.minVal, HInt.maxVal, HInt.signed, HInt.bits]; omega
theorem inRange_u64 (n : Int) : HInt.inRange UInt64 n = true ↔ 0 ≤ n ∧ n < 2 ^ 64 := by
  simp [HInt.inRange, HInt.minVal, HInt.maxVal, HInt.signed, HInt.bits]; omega
theorem inRange_i8 (n : Int) : HInt.inRange Int8 n = true ↔ -2 ^ 7 ≤ n ∧ n < 2 ^ 7 := by
  simp [HInt.inRange, HInt.minVal, HInt.maxVal, HInt.signed, HInt.bits]; omega
theorem inRange_i16 (n : Int) : HInt.inRange Int16 n = true ↔ -2 ^ 15 ≤ n ∧ n < 2 ^ 15 := by
  simp [HInt.inRange, HInt.minVal, HInt.maxVal, HInt.signed, HInt.bits]; omega
theorem inRange_i32 (n : Int) : HInt.inRange Int32 n = true ↔ -2 ^ 31 ≤ n ∧ n < 2 ^ 31 := by
  simp [HInt.inRange, HInt.minVal, HInt.maxVal, HInt.signed, HInt.bits]; omega
theorem inRange_i64 (n : Int) : HInt.inRange Int64 n = true ↔ -2 ^ 63 ≤ n ∧ n < 2 ^ 63 := by
  simp [HInt.inRange, HInt.minVal, HInt.maxVal, HInt.signed, HInt.bits]; omega

instance : LawfulHInt UInt8 where
  inRange_toInt a := by have := a.toNat_lt; rw [inRange_u8]; simp; omega
  toInt_ofInt n h := by rw [inRange_u8] at h; simp [HInt.ofInt]; omega
  toInt_inj a b h := UInt8.toNat_inj.mp (Int.ofNat.inj h)
instance : LawfulHInt UInt16 where
  inRange_toInt a := by have := a.toNat_lt; rw [inRange_u16]; simp; omega
  toInt_ofInt n h := by rw [inRange_u16] at h; simp [HInt.ofInt]; omega
  toInt_inj a b h := UInt16.toNat_inj.mp (Int.ofNat.inj h)
instance : LawfulHInt UInt32 where
  inRange_toInt a := by have := a.toNat_lt; rw [inRange_u32]; simp; omega
  toInt_ofInt n h := by rw [inRange_u32] at h; simp [HInt.ofInt]; omega
  toInt_inj a b h := UInt32.toNat_inj.mp (Int.ofNat.inj h)
instance : LawfulHInt UInt64 where
  inRange_toInt a := by have := a.toNat_lt; rw [inRange_u64]; simp; omega
  toInt_ofInt n h := by rw [inRange_u64] at h; simp [HInt.ofInt]; omega
  toInt_inj a b h := UInt64.toNat_inj.mp (Int.ofNat.inj h)
instance : LawfulHInt Int8 where
  inRange_toInt a := by rw [inRange_i8]; exact ⟨a.le_toInt, a.toInt_lt⟩
  toInt_ofInt n h := by rw [inRange_i8] at h; exact Int8.toInt_ofInt_of_le h.1 h.2
  toInt_inj a b h := Int8.toInt_inj.mp h
instance : LawfulHInt Int16 where
  inRange_toInt a := by rw [inRange_i16]; exact ⟨a.le_toInt, a.toInt_lt⟩
  toInt_ofInt n h := by rw [inRange_i16] at h; exact Int16.toInt_ofInt_of_le h.1 h.2
  toInt_inj a b h := Int16.toInt_inj.mp h
instance : LawfulHInt Int32 where
  inRange_toInt a := by rw [inRange_i32]; exact ⟨a.le_toInt, a.toInt_lt⟩
  toInt_ofInt n h := by rw [inRange_i32] at h; exact Int32.toInt_ofInt_of_le h.1 h.2
  toInt_inj a b h := Int32.toInt_inj.mp h
instance : LawfulHInt Int64 where
  inRange_toInt a := by rw [inRange_i64]; exact ⟨a.le_toInt, a.toInt_lt⟩
  toInt_ofInt n h := by rw [inRange_i64] at h; exact Int64.toInt_ofInt_of_le h.1 h.2
  toInt_inj a b h := Int64.toInt_inj.mp h

section Int
set_option linter.unusedSectionVars false
variable {α β : Type} [HInt α] [LawfulHInt α] [HInt β] [LawfulHInt β] {a b : α}

theorem add_ok (h : HInt.inRange α (HInt.toInt a + HInt.toInt b) = true) :
    ∃ c, add a b = pure c ∧ HInt.toInt c = HInt.toInt a + HInt.toInt b :=
  ⟨_, by simp only [add, h, ite_true], LawfulHInt.toInt_ofInt _ h⟩
theorem sub_ok (h : HInt.inRange α (HInt.toInt a - HInt.toInt b) = true) :
    ∃ c, sub a b = pure c ∧ HInt.toInt c = HInt.toInt a - HInt.toInt b :=
  ⟨_, by simp only [sub, h, ite_true], LawfulHInt.toInt_ofInt _ h⟩
theorem mul_ok (h : HInt.inRange α (HInt.toInt a * HInt.toInt b) = true) :
    ∃ c, mul a b = pure c ∧ HInt.toInt c = HInt.toInt a * HInt.toInt b :=
  ⟨_, by simp only [mul, h, ite_true], LawfulHInt.toInt_ofInt _ h⟩
theorem neg_ok (h : HInt.inRange α (-HInt.toInt a) = true) :
    ∃ c, neg a = pure c ∧ HInt.toInt c = -HInt.toInt a :=
  ⟨_, by simp only [neg, h, ite_true], LawfulHInt.toInt_ofInt _ h⟩
theorem div_ok (z : HInt.toInt b ≠ 0)
    (h : HInt.inRange α ((HInt.toInt a).tdiv (HInt.toInt b)) = true) :
    ∃ c, div a b = pure c ∧ HInt.toInt c = (HInt.toInt a).tdiv (HInt.toInt b) :=
  ⟨_, by simp [div, h, z], LawfulHInt.toInt_ofInt _ h⟩
theorem rem_ok (z : HInt.toInt b ≠ 0)
    (h : HInt.inRange α ((HInt.toInt a).tmod (HInt.toInt b)) = true) :
    ∃ c, rem a b = pure c ∧ HInt.toInt c = (HInt.toInt a).tmod (HInt.toInt b) :=
  ⟨_, by simp [rem, z], LawfulHInt.toInt_ofInt _ h⟩
theorem divFloor_ok (z : HInt.toInt b ≠ 0)
    (h : HInt.inRange α ((HInt.toInt a).fdiv (HInt.toInt b)) = true) :
    ∃ c, divFloor a b = pure c ∧ HInt.toInt c = (HInt.toInt a).fdiv (HInt.toInt b) :=
  ⟨_, by simp [divFloor, h, z], LawfulHInt.toInt_ofInt _ h⟩
theorem divCeil_ok (z : HInt.toInt b ≠ 0)
    (h : HInt.inRange α (-(-HInt.toInt a).fdiv (HInt.toInt b)) = true) :
    ∃ c, divCeil a b = pure c ∧ HInt.toInt c = -(-HInt.toInt a).fdiv (HInt.toInt b) :=
  ⟨_, by simp [divCeil, h, z], LawfulHInt.toInt_ofInt _ h⟩
theorem shl_ok (l : 0 ≤ HInt.toInt b) (h : HInt.toInt b < HInt.bits α) :
    shl a b = pure (HInt.ofU64Bits
      ((HInt.toU64Bits a <<< (HInt.toInt b).toNat.toUInt64) &&& HInt.mask64 α)) := by
  have : ¬(HInt.toInt b < 0 ∨ HInt.toInt b ≥ Int.ofNat (HInt.bits α)) := by
    simp only [Int.ofNat_eq_natCast]; omega
  simp only [shl, this, ite_false]
theorem shr_ok (l : 0 ≤ HInt.toInt b) (h : HInt.toInt b < HInt.bits α) :
    shr a b = pure (HInt.ofInt ((HInt.toInt a).fdiv (2 ^ (HInt.toInt b).toNat))) := by
  have : ¬(HInt.toInt b < 0 ∨ HInt.toInt b ≥ Int.ofNat (HInt.bits α)) := by
    simp only [Int.ofNat_eq_natCast]; omega
  simp only [shr, this, ite_false]; simp
theorem narrow_ok (h : HInt.inRange β (HInt.toInt a) = true) :
    ∃ c : β, narrow a = pure c ∧ HInt.toInt c = HInt.toInt a :=
  ⟨_, by simp only [narrow, h, ite_true], LawfulHInt.toInt_ofInt _ h⟩
theorem toInt_widen (h : HInt.inRange β (HInt.toInt a) = true) :
    HInt.toInt (widen a : β) = HInt.toInt a :=
  LawfulHInt.toInt_ofInt _ h
theorem tryNarrow_eq :
    (tryNarrow a : Option β) =
      if HInt.inRange β (HInt.toInt a) then some (HInt.ofInt (HInt.toInt a)) else none := rfl
theorem intAbs_ok (h : HInt.inRange α (HInt.toInt a).natAbs = true) :
    ∃ c, intAbs a = pure c ∧ HInt.toInt c = (HInt.toInt a).natAbs :=
  ⟨_, by simp only [intAbs, Int.ofNat_eq_natCast, h, ite_true], LawfulHInt.toInt_ofInt _ h⟩
theorem checkedAdd_some (h : HInt.inRange α (HInt.toInt a + HInt.toInt b) = true) :
    ∃ c, checkedAdd a b = some c ∧ HInt.toInt c = HInt.toInt a + HInt.toInt b :=
  ⟨_, by simp only [checkedAdd, h, ite_true], LawfulHInt.toInt_ofInt _ h⟩
theorem checkedSub_some (h : HInt.inRange α (HInt.toInt a - HInt.toInt b) = true) :
    ∃ c, checkedSub a b = some c ∧ HInt.toInt c = HInt.toInt a - HInt.toInt b :=
  ⟨_, by simp only [checkedSub, h, ite_true], LawfulHInt.toInt_ofInt _ h⟩
theorem checkedMul_some (h : HInt.inRange α (HInt.toInt a * HInt.toInt b) = true) :
    ∃ c, checkedMul a b = some c ∧ HInt.toInt c = HInt.toInt a * HInt.toInt b :=
  ⟨_, by simp only [checkedMul, h, ite_true], LawfulHInt.toInt_ofInt _ h⟩
theorem checkedAdd_none (h : HInt.inRange α (HInt.toInt a + HInt.toInt b) = false) :
    checkedAdd a b = none := by simp [checkedAdd, h]
theorem checkedSub_none (h : HInt.inRange α (HInt.toInt a - HInt.toInt b) = false) :
    checkedSub a b = none := by simp [checkedSub, h]
theorem checkedMul_none (h : HInt.inRange α (HInt.toInt a * HInt.toInt b) = false) :
    checkedMul a b = none := by simp [checkedMul, h]

@[simp] theorem lt_iff : lt a b = true ↔ HInt.toInt a < HInt.toInt b := by
  simp only [lt, HOrd.cmp]; split
  · simp_all
  · split <;> simp <;> omega
@[simp] theorem gt_iff : gt a b = true ↔ HInt.toInt b < HInt.toInt a := by
  simp only [gt, HOrd.cmp]; split
  · simp; omega
  · split <;> simp_all
@[simp] theorem le_iff : le a b = true ↔ HInt.toInt a ≤ HInt.toInt b := by
  simp only [le, HOrd.cmp]; split
  · simp; omega
  · split <;> simp <;> omega
@[simp] theorem ge_iff : ge a b = true ↔ HInt.toInt b ≤ HInt.toInt a := by
  simp only [ge, HOrd.cmp]; split
  · simp; omega
  · split <;> simp <;> omega
  repeat (split <;> try rfl)

theorem mem_range {lo hi x : α} :
    x ∈ range lo hi ↔ HInt.toInt lo ≤ HInt.toInt x ∧ HInt.toInt x < HInt.toInt hi := by
  have rl := LawfulHInt.inRange_toInt lo
  have rh := LawfulHInt.inRange_toInt hi
  simp only [HInt.inRange, decide_eq_true_eq] at rl rh
  have back (i : Nat) (h : HInt.toInt lo + i < HInt.toInt hi) :
      HInt.toInt (HInt.ofInt (HInt.toInt lo + i) : α) = HInt.toInt lo + i :=
    LawfulHInt.toInt_ofInt _ (by simp only [HInt.inRange, decide_eq_true_eq]; omega)
  simp only [range]
  split
  · simp only [List.mem_map, List.mem_range, Int.ofNat_eq_natCast]
    constructor
    · rintro ⟨i, hi, rfl⟩
      rw [back i (by omega)]; omega
    · intro h
      refine ⟨(HInt.toInt x - HInt.toInt lo).toNat, by omega, ?_⟩
      apply LawfulHInt.toInt_inj
      rw [back _ (by omega)]; omega
  · simp; omega
end Int

theorem fits_mono {size m n : Nat} (h : fits size n = true) (l : m ≤ n) : fits size m = true := by
  simp only [fits] at *
  split at h
  · simp_all; omega
  · simp_all; exact Nat.lt_of_le_of_lt (Nat.mul_le_mul_right _ l) h
theorem wfLen_lt {size len : Nat} (h : wfLen size len) : len < 2 ^ 64 := by
  simp only [wfLen, fits] at h
  split at h
  · simpa using h
  · rename_i z
    have p : 0 < size := Nat.pos_of_ne_zero (by simpa using z)
    have l : len * size < MAX_BYTES := by simpa using h
    exact Nat.lt_trans (Nat.lt_of_le_of_lt (Nat.le_mul_of_pos_right len p) l) (by decide)
theorem listLen_toNat {xs : List α} (h : xs.length < 2 ^ 64) :
    (listLen xs).toNat = xs.length := by
  simp [listLen]; omega
theorem stringByteLen_toNat {s : String} (h : s.utf8ByteSize < 2 ^ 64) :
    (stringByteLen s).toNat = s.utf8ByteSize := by
  simp [stringByteLen]; omega

section List
variable {α : Type} {xs ys : List α} {i j lo hi n : UInt64} {size : Nat} {v : α}

theorem listIdx_ok (h : i.toNat < xs.length) : listIdx xs i = pure xs[i.toNat] := by
  simp [listIdx, h]
theorem listGet_some (h : i.toNat < xs.length) : listGet xs i = some xs[i.toNat] := by
  simp [listGet, h]
theorem listGet_none (h : xs.length ≤ i.toNat) : listGet xs i = none := by
  simp [listGet, h]
theorem listSet_ok (h : i.toNat < xs.length) :
    listSet xs i v = pure (xs[i.toNat], xs.set i.toNat v) := by simp [listSet, h]
theorem listWithCapacity_ok (h : fits size n.toNat = true) :
    (listWithCapacity size n : Prog (List α)) = pure [] := by simp [listWithCapacity, h]
theorem listPush_ok (h : fits size (xs.length + 1) = true) :
    listPush size xs v = pure (xs ++ [v]) := by simp [listPush, h]
theorem listAppend_ok (h : fits size (xs.length + ys.length) = true) :
    listAppend size xs ys = pure (xs ++ ys) := by simp [listAppend, h]
theorem formatText_ok (h : fits 1 (String.join parts).utf8ByteSize = true) :
    formatText parts = pure (String.join parts) := by simp [formatText, h]
theorem formatBytes_ok (h : fits 1 parts.flatten.length = true) :
    formatBytes parts = pure parts.flatten := by rw [formatBytes, ite_eq_left h]
theorem listFill_ok (h : fits size (xs.length + n.toNat) = true) :
    listFill size xs n v = pure (xs ++ List.replicate n.toNat v) := by simp [listFill, h]
theorem listReserve_ok (h : fits size (xs.length + n.toNat) = true) :
    listReserve size xs n = pure xs := by simp [listReserve, h]
theorem listInsert_ok (b : i.toNat ≤ xs.length) (h : fits size (xs.length + 1) = true) :
    listInsert size xs i v = pure (xs.take i.toNat ++ [v] ++ xs.drop i.toNat) := by
  simp [listInsert, h]; omega
theorem listRemove_ok (h : i.toNat < xs.length) :
    listRemove xs i = pure (xs[i.toNat], xs.take i.toNat ++ xs.drop (i.toNat + 1)) := by
  simp [listRemove, h]
theorem listSwap_ok (h : i.toNat < xs.length) (k : j.toNat < xs.length) :
    listSwap xs i j = pure ((xs.set i.toNat xs[j.toNat]).set j.toNat xs[i.toNat]) := by
  simp [listSwap, h, k]
theorem listSlice_ok (l : lo.toNat ≤ hi.toNat) (h : hi.toNat ≤ xs.length) :
    listSlice xs lo hi = pure ((xs.drop lo.toNat).take (hi.toNat - lo.toNat)) := by
  simp [listSlice, l, h]
theorem listCopyFromSlice_ok (h : i.toNat + ys.length ≤ xs.length) :
    listCopyFromSlice xs i ys =
      pure (xs.take i.toNat ++ ys ++ xs.drop (i.toNat + ys.length)) := by
  simp [listCopyFromSlice, h]
theorem listFillSlice_ok (h : i.toNat + n.toNat ≤ xs.length) :
    listFillSlice xs i n v =
      pure (xs.take i.toNat ++ List.replicate n.toNat v ++ xs.drop (i.toNat + n.toNat)) := by
  simp [listFillSlice, h]
theorem inlineIdx_ok {k : Nat} {a : Inline α k} (w : a.data.length = k) (h : i.toNat < k) :
    inlineIdx a i = pure (a.data[i.toNat]'(by omega)) := listIdx_ok (by omega)
theorem listCopyWithin_ok (h : i.toNat + n.toNat ≤ xs.length) (k : j.toNat + n.toNat ≤ xs.length) :
    listCopyWithin xs i j n = pure (xs.take j.toNat ++ (xs.drop i.toNat).take n.toNat ++
      xs.drop (j.toNat + n.toNat)) := by
  simp [listCopyWithin, h, k]
theorem tryReserve_zero (used : Nat) (r : Refusals) : tryReserve size used 0 r = (.ok (), r) := rfl
theorem tryReserve_fits {used : Nat} {r : Refusals} {c : Refusals} (z : n ≠ 0)
    (h : tryReserve size used n r = (.ok (), c)) : fits size (used + n.toNat) = true := by
  simp only [tryReserve, beq_iff_eq, z, ite_false] at h
  split at h <;> simp_all
end List

section Words
variable {α : Type} [HInt α] {bs : List UInt8} {i : UInt64} {x : α}

theorem wordLe_ok (h : i.toNat + HInt.bits α / 8 ≤ bs.length) :
    (wordLe bs i : Prog α) =
      pure (HInt.ofU64Bits (readLeAux ((bs.drop i.toNat).take (HInt.bits α / 8)) 0)) := by
  simp [wordLe, h]
theorem wordBe_ok (h : i.toNat + HInt.bits α / 8 ≤ bs.length) :
    (wordBe bs i : Prog α) =
      pure (HInt.ofU64Bits (readBeAux ((bs.drop i.toNat).take (HInt.bits α / 8)) 0)) := by
  simp [wordBe, h]
theorem putWordLe_ok (h : fits 1 (bs.length + HInt.bits α / 8) = true) :
    putWordLe bs x = pure (bs ++ encodeLeAux (HInt.toU64Bits x) (HInt.bits α / 8)) := by
  simp [putWordLe, h]
theorem putWordBe_ok (h : fits 1 (bs.length + HInt.bits α / 8) = true) :
    putWordBe bs x = pure (bs ++ encodeBeAux (HInt.toU64Bits x) (HInt.bits α / 8)) := by
  simp [putWordBe, h]
theorem setWordLe_ok (h : i.toNat + HInt.bits α / 8 ≤ bs.length) :
    setWordLe bs i x = pure (bs.take i.toNat ++ encodeLeAux (HInt.toU64Bits x) (HInt.bits α / 8) ++
      bs.drop (i.toNat + HInt.bits α / 8)) := by
  simp [setWordLe, h]
theorem setWordBe_ok (h : i.toNat + HInt.bits α / 8 ≤ bs.length) :
    setWordBe bs i x = pure (bs.take i.toNat ++ encodeBeAux (HInt.toU64Bits x) (HInt.bits α / 8) ++
      bs.drop (i.toNat + HInt.bits α / 8)) := by
  simp [setWordBe, h]
end Words

section String
variable {s t : String} {c : Char} {n : UInt64}

theorem stringReserve_ok (h : fits 1 (s.utf8ByteSize + n.toNat) = true) :
    stringReserve s n = pure s := by simp [stringReserve, h]
theorem stringPush_ok (h : fits 1 (s.utf8ByteSize + t.utf8ByteSize) = true) :
    stringPush s t = pure (s ++ t) := by simp [stringPush, h]
theorem stringPushChar_ok (h : fits 1 (s.utf8ByteSize + c.utf8Size) = true) :
    stringPushChar s c = pure (s.push c) := by simp [stringPushChar, h]
end String


/-- An integer made from any number is that number wrapped into range. -/
class WrappingHInt (α : Type) [HInt α] : Prop extends LawfulHInt α where
  toInt_ofInt_mod : ∀ n : Int, HInt.toInt (HInt.ofInt n : α) % 2 ^ HInt.bits α = n % 2 ^ HInt.bits α
  bits_ofBits : ∀ u : UInt64,
    HInt.toU64Bits (HInt.ofU64Bits (u &&& HInt.mask64 α) : α) = u &&& HInt.mask64 α
  bits_le : HInt.bits α ≤ 64
  bits_lt : ∀ a : α, (HInt.toU64Bits a).toNat < 2 ^ HInt.bits α

theorem and_mask (u : UInt64) (k : Nat) (m : UInt64) (h : m.toNat = 2 ^ k - 1) :
    (u &&& m).toNat < 2 ^ k := by
  rw [UInt64.toNat_and, h, Nat.and_two_pow_sub_one_eq_mod]
  exact Nat.mod_lt _ (Nat.two_pow_pos k)

instance : WrappingHInt UInt8 where
  bits_le := by decide
  bits_lt a := by have := a.toNat_lt; simpa [HInt.toU64Bits, HInt.bits] using this
  toInt_ofInt_mod n := by simp [HInt.ofInt, HInt.bits]; omega
  bits_ofBits u := by
    have := and_mask u 8 (HInt.mask64 UInt8) rfl
    generalize u &&& HInt.mask64 UInt8 = v at *
    apply UInt64.toNat_inj.mp; simp only [HInt.toU64Bits, HInt.ofU64Bits]; simp at *; omega
instance : WrappingHInt UInt16 where
  bits_le := by decide
  bits_lt a := by have := a.toNat_lt; simpa [HInt.toU64Bits, HInt.bits] using this
  toInt_ofInt_mod n := by simp [HInt.ofInt, HInt.bits]; omega
  bits_ofBits u := by
    have := and_mask u 16 (HInt.mask64 UInt16) rfl
    generalize u &&& HInt.mask64 UInt16 = v at *
    apply UInt64.toNat_inj.mp; simp only [HInt.toU64Bits, HInt.ofU64Bits]; simp at *; omega
instance : WrappingHInt UInt32 where
  bits_le := by decide
  bits_lt a := by have := a.toNat_lt; simpa [HInt.toU64Bits, HInt.bits] using this
  toInt_ofInt_mod n := by simp [HInt.ofInt, HInt.bits]; omega
  bits_ofBits u := by
    have := and_mask u 32 (HInt.mask64 UInt32) rfl
    generalize u &&& HInt.mask64 UInt32 = v at *
    apply UInt64.toNat_inj.mp; simp only [HInt.toU64Bits, HInt.ofU64Bits]; simp at *; omega
instance : WrappingHInt UInt64 where
  bits_le := by decide
  bits_lt a := a.toNat_lt
  toInt_ofInt_mod n := by simp [HInt.ofInt, HInt.bits]; omega
  bits_ofBits _ := rfl
instance : WrappingHInt Int8 where
  bits_le := by decide
  bits_lt a := Nat.lt_of_le_of_lt (Nat.mod_le _ _) a.toBitVec.isLt
  toInt_ofInt_mod n := by
    simp only [HInt.ofInt, HInt.bits, toInt_i8, Int8.toInt_ofInt]; exact Int.bmod_emod
  bits_ofBits u := by
    have := and_mask u 8 (HInt.mask64 Int8) rfl
    apply UInt64.toNat_inj.mp; simp only [HInt.toU64Bits, HInt.ofU64Bits]; simp at *; omega
instance : WrappingHInt Int16 where
  bits_le := by decide
  bits_lt a := Nat.lt_of_le_of_lt (Nat.mod_le _ _) a.toBitVec.isLt
  toInt_ofInt_mod n := by
    simp only [HInt.ofInt, HInt.bits, toInt_i16, Int16.toInt_ofInt]; exact Int.bmod_emod
  bits_ofBits u := by
    have := and_mask u 16 (HInt.mask64 Int16) rfl
    apply UInt64.toNat_inj.mp; simp only [HInt.toU64Bits, HInt.ofU64Bits]; simp at *; omega
instance : WrappingHInt Int32 where
  bits_le := by decide
  bits_lt a := Nat.lt_of_le_of_lt (Nat.mod_le _ _) a.toBitVec.isLt
  toInt_ofInt_mod n := by
    simp only [HInt.ofInt, HInt.bits, toInt_i32, Int32.toInt_ofInt]; exact Int.bmod_emod
  bits_ofBits u := by
    have := and_mask u 32 (HInt.mask64 Int32) rfl
    apply UInt64.toNat_inj.mp; simp only [HInt.toU64Bits, HInt.ofU64Bits]; simp at *; omega
instance : WrappingHInt Int64 where
  bits_le := by decide
  bits_lt a := Nat.lt_of_le_of_lt (Nat.mod_le _ _) a.toBitVec.isLt
  toInt_ofInt_mod n := by
    simp only [HInt.ofInt, HInt.bits, toInt_i64, Int64.toInt_ofInt]; exact Int.bmod_emod
  bits_ofBits u := by
    apply UInt64.toNat_inj.mp; simp only [HInt.toU64Bits, HInt.ofU64Bits]; simp

section Wrap
variable {α β : Type} [HInt α] [HInt β] [WrappingHInt α] {a b : α} {c : β} {n : UInt32}

theorem wrappingAdd_mod : HInt.toInt (wrappingAdd a b) % 2 ^ HInt.bits α =
    (HInt.toInt a + HInt.toInt b) % 2 ^ HInt.bits α := WrappingHInt.toInt_ofInt_mod _
theorem wrappingSub_mod : HInt.toInt (wrappingSub a b) % 2 ^ HInt.bits α =
    (HInt.toInt a - HInt.toInt b) % 2 ^ HInt.bits α := WrappingHInt.toInt_ofInt_mod _
theorem wrappingMul_mod : HInt.toInt (wrappingMul a b) % 2 ^ HInt.bits α =
    (HInt.toInt a * HInt.toInt b) % 2 ^ HInt.bits α := WrappingHInt.toInt_ofInt_mod _
theorem wrappingNeg_mod : HInt.toInt (wrappingNeg a) % 2 ^ HInt.bits α =
    -HInt.toInt a % 2 ^ HInt.bits α := WrappingHInt.toInt_ofInt_mod _
theorem truncate_mod : HInt.toInt (truncate c : α) % 2 ^ HInt.bits α =
    HInt.toInt c % 2 ^ HInt.bits α := WrappingHInt.toInt_ofInt_mod _
theorem wrappingShl_bits : HInt.toU64Bits (wrappingShl a n) =
    (HInt.toU64Bits a <<< (n.toNat % HInt.bits α).toUInt64) &&& HInt.mask64 α :=
  WrappingHInt.bits_ofBits _
theorem bitAnd_bits : HInt.toU64Bits (bitAnd a b) =
    (HInt.toU64Bits a &&& HInt.toU64Bits b) &&& HInt.mask64 α := WrappingHInt.bits_ofBits _
theorem bitOr_bits : HInt.toU64Bits (bitOr a b) =
    (HInt.toU64Bits a ||| HInt.toU64Bits b) &&& HInt.mask64 α := WrappingHInt.bits_ofBits _
theorem bitXor_bits : HInt.toU64Bits (bitXor a b) =
    (HInt.toU64Bits a ^^^ HInt.toU64Bits b) &&& HInt.mask64 α := WrappingHInt.bits_ofBits _
theorem bitNot_bits : HInt.toU64Bits (bitNot a) =
    ~~~HInt.toU64Bits a &&& HInt.mask64 α := WrappingHInt.bits_ofBits _
end Wrap

section Turn
set_option linter.unusedSectionVars false
variable {α : Type} [HInt α] [WrappingHInt α] {a : α} {n : UInt32}

theorem mask64_toNat : (HInt.mask64 α).toNat = 2 ^ HInt.bits α - 1 := by
  have le := WrappingHInt.bits_le (α := α)
  by_cases w : HInt.bits α ≥ 64
  · have : HInt.bits α = 64 := by omega
    simp [HInt.mask64, this]
  · have l : 2 ^ HInt.bits α < 2 ^ 64 := Nat.pow_lt_pow_right (by decide) (by omega)
    have p := Nat.two_pow_pos (HInt.bits α)
    have b : (HInt.bits α).toUInt64.toNat % 64 = HInt.bits α := by simp; omega
    have s : ((1 : UInt64) <<< (HInt.bits α).toUInt64).toNat = 2 ^ HInt.bits α := by
      rw [UInt64.toNat_shiftLeft, b, Nat.shiftLeft_eq]
      simpa using Nat.mod_eq_of_lt l
    rw [HInt.mask64, ite_eq_right w,
      UInt64.toNat_sub_of_le _ _ (by rw [UInt64.le_iff_toNat_le, s]; exact p), s]
    rfl
theorem and_mask64 {u : UInt64} (h : u.toNat < 2 ^ HInt.bits α) : u &&& HInt.mask64 α = u := by
  apply UInt64.toNat_inj.mp
  rw [UInt64.toNat_and, mask64_toNat, Nat.and_two_pow_sub_one_eq_mod, Nat.mod_eq_of_lt h]

theorem bits_ofNat {r : Nat} (h : r < 2 ^ HInt.bits α) :
    (HInt.toU64Bits (HInt.ofU64Bits r.toUInt64 : α)).toNat = r := by
  have l : r < 2 ^ 64 := Nat.lt_of_lt_of_le h (Nat.pow_le_pow_right (by decide) (WrappingHInt.bits_le (α := α)))
  have e : r.toUInt64.toNat = r := by simpa using Nat.mod_eq_of_lt l
  have k := WrappingHInt.bits_ofBits (α := α) r.toUInt64
  rw [and_mask64 (by rw [e]; exact h)] at k
  rw [k, e]

theorem swapBytesAux_acc (x n : Nat) : ∀ k acc,
    swapBytesAux x n k acc = acc + swapBytesAux x n k 0
  | 0, acc => by simp [swapBytesAux]
  | k + 1, acc => by
    rw [swapBytesAux, swapBytesAux_acc x n k, swapBytesAux, swapBytesAux_acc x n k (0 + _)]; omega

theorem swapBytesAux_lt (x n : Nat) : ∀ k, swapBytesAux x n k 0 < 2 ^ (k * 8)
  | 0 => by simp [swapBytesAux]
  | k + 1 => by
    have h := swapBytesAux_lt x n k
    rw [swapBytesAux, swapBytesAux_acc, Nat.succ_mul, Nat.pow_add]
    have b : x / 2 ^ ((n - 1 - k) * 8) % 256 ≤ 255 := Nat.le_of_lt_succ (Nat.mod_lt _ (by decide))
    have := Nat.mul_le_mul_right (2 ^ (k * 8)) b
    omega

theorem swapBytesAux_byte (x n : Nat) : ∀ {k j}, j < k →
    swapBytesAux x n k 0 / 2 ^ (j * 8) % 256 = x / 2 ^ ((n - 1 - j) * 8) % 256
  | k + 1, j, h => by
    have l := swapBytesAux_lt x n k
    rw [swapBytesAux, swapBytesAux_acc, Nat.zero_add]
    by_cases e : j = k
    · subst e
      rw [Nat.mul_comm, Nat.mul_add_div (Nat.two_pow_pos _), Nat.div_eq_of_lt l]
      simp
    · have p : 2 ^ (k * 8) = 2 ^ (j * 8) * (256 * 2 ^ ((k - j - 1) * 8)) := by
        rw [show (256 : Nat) = 2 ^ 8 by rfl, ← Nat.pow_add, ← Nat.pow_add]; congr 1; omega
      rw [p, Nat.mul_left_comm, Nat.mul_add_div (Nat.two_pow_pos _), Nat.mul_left_comm,
        Nat.mul_add_mod]
      exact swapBytesAux_byte x n (by omega)

theorem swapBytes_byte {j : Nat} (h : j < HInt.bits α / 8) :
    (HInt.toU64Bits (swapBytes a)).toNat / 2 ^ (j * 8) % 256 =
      (HInt.toU64Bits a).toNat / 2 ^ ((HInt.bits α / 8 - 1 - j) * 8) % 256 := by
  have l := swapBytesAux_lt (HInt.toU64Bits a).toNat (HInt.bits α / 8) (HInt.bits α / 8)
  rw [swapBytes, bits_ofNat (Nat.lt_of_lt_of_le l (Nat.pow_le_pow_right (by decide) (by omega)))]
  exact swapBytesAux_byte _ _ h

theorem reverseBitsAux_acc : ∀ k x acc,
    reverseBitsAux x k acc = acc * 2 ^ k + reverseBitsAux x k 0
  | 0, x, acc => by simp [reverseBitsAux]
  | k + 1, x, acc => by
    rw [reverseBitsAux, reverseBitsAux_acc k, reverseBitsAux, reverseBitsAux_acc k _ (0 * 2 + _),
      Nat.pow_succ, Nat.add_mul, Nat.add_mul, Nat.mul_assoc, Nat.mul_comm 2]
    omega

theorem reverseBitsAux_lt : ∀ k x, reverseBitsAux x k 0 < 2 ^ k
  | 0, x => by simp [reverseBitsAux]
  | k + 1, x => by
    have h := reverseBitsAux_lt k (x / 2)
    rw [reverseBitsAux, reverseBitsAux_acc, Nat.pow_succ]
    rcases Nat.mod_two_eq_zero_or_one x with e | e <;> rw [e] <;> omega

theorem reverseBitsAux_bit : ∀ {k j} (x : Nat), j < k →
    (reverseBitsAux x k 0).testBit j = x.testBit (k - 1 - j)
  | k + 1, j, x, h => by
    have l := reverseBitsAux_lt k (x / 2)
    rw [reverseBitsAux, reverseBitsAux_acc, Nat.zero_mul, Nat.zero_add, Nat.mul_comm]
    by_cases e : j = k
    · subst e
      rw [Nat.testBit_two_pow_mul_add _ l]
      simp [Nat.testBit_zero]
    · rw [Nat.testBit_two_pow_mul_add _ l, ite_eq_left (by omega), reverseBitsAux_bit _ (by omega),
        Nat.testBit_div_two]
      congr 1; omega

theorem reverseBits_bit {j : Nat} (h : j < HInt.bits α) :
    (HInt.toU64Bits (reverseBits a)).toNat.testBit j =
      (HInt.toU64Bits a).toNat.testBit (HInt.bits α - 1 - j) := by
  rw [reverseBits, bits_ofNat (reverseBitsAux_lt _ _)]
  exact reverseBitsAux_bit _ h

theorem rotateLeft_zero (z : n.toNat % HInt.bits α = 0) : rotateLeft a n = a := by
  simp [rotateLeft, z]
theorem or_shift_lt {s t : UInt64} : (((HInt.toU64Bits a <<< s) &&& HInt.mask64 α) |||
    HInt.toU64Bits a >>> t).toNat < 2 ^ HInt.bits α := by
  rw [UInt64.toNat_or, UInt64.toNat_shiftRight]
  exact Nat.or_lt_two_pow (and_mask _ _ _ mask64_toNat)
    (Nat.lt_of_le_of_lt (Nat.shiftRight_le _ _) (WrappingHInt.bits_lt a))
theorem rotateLeft_bits (z : n.toNat % HInt.bits α ≠ 0) : HInt.toU64Bits (rotateLeft a n) =
    ((HInt.toU64Bits a <<< (n.toNat % HInt.bits α).toUInt64) &&& HInt.mask64 α) |||
      HInt.toU64Bits a >>> (HInt.bits α - n.toNat % HInt.bits α).toUInt64 := by
  have k := WrappingHInt.bits_ofBits (α := α)
    (((HInt.toU64Bits a <<< (n.toNat % HInt.bits α).toUInt64) &&& HInt.mask64 α) |||
      HInt.toU64Bits a >>> (HInt.bits α - n.toNat % HInt.bits α).toUInt64)
  rw [and_mask64 or_shift_lt] at k
  simpa [rotateLeft, z] using k
theorem rotateRight_zero (z : n.toNat % HInt.bits α = 0) : rotateRight a n = a := by
  simp [rotateRight, z]
theorem rotateRight_bits (z : n.toNat % HInt.bits α ≠ 0) : HInt.toU64Bits (rotateRight a n) =
    ((HInt.toU64Bits a <<< (HInt.bits α - n.toNat % HInt.bits α).toUInt64) &&& HInt.mask64 α) |||
      HInt.toU64Bits a >>> (n.toNat % HInt.bits α).toUInt64 := by
  have k := WrappingHInt.bits_ofBits (α := α)
    (((HInt.toU64Bits a <<< (HInt.bits α - n.toNat % HInt.bits α).toUInt64) &&& HInt.mask64 α) |||
      HInt.toU64Bits a >>> (n.toNat % HInt.bits α).toUInt64)
  rw [and_mask64 or_shift_lt] at k
  simpa [rotateRight, z] using k

theorem toInt_wrappingShr : HInt.toInt (wrappingShr a n) =
    Int.fdiv (HInt.toInt a) (2 ^ (n.toNat % HInt.bits α)) := by
  have r := LawfulHInt.inRange_toInt a
  have e : (Int.ofNat (2 ^ (n.toNat % HInt.bits α))) = 2 ^ (n.toNat % HInt.bits α) := by simp
  rw [wrappingShr, e]
  refine LawfulHInt.toInt_ofInt _ ?_
  have p : (1 : Int) ≤ 2 ^ (n.toNat % HInt.bits α) := Int.pow_pos (by decide)
  generalize (2 : Int) ^ (n.toNat % HInt.bits α) = q at *
  simp only [HInt.inRange, decide_eq_true_eq] at *
  have z : HInt.minVal α ≤ 0 := by
    unfold HInt.minVal; split
    · have : (0 : Int) < 2 ^ (HInt.bits α - 1) := Int.pow_pos (by decide)
      omega
    · exact Int.le_refl _
  have m : 0 ≤ HInt.maxVal α := by
    unfold HInt.maxVal; split
    · have : (0 : Int) < 2 ^ (HInt.bits α - 1) := Int.pow_pos (by decide)
      omega
    · have : (0 : Int) < 2 ^ HInt.bits α := Int.pow_pos (by decide)
      omega
  rw [Int.fdiv_eq_ediv_of_nonneg _ (by omega)]
  by_cases s : 0 ≤ HInt.toInt a
  · have := Int.ediv_nonneg s (b := q) (by omega)
    have := Int.ediv_le_self q s
    omega
  · have := Int.ediv_neg_of_neg_of_pos (a := HInt.toInt a) (b := q) (by omega) (by omega)
    have : HInt.toInt a ≤ HInt.toInt a / q := by
      rw [Int.le_ediv_iff_mul_le (by omega)]
      have := Int.mul_le_mul_of_nonneg_left p (show 0 ≤ -HInt.toInt a by omega)
      simp only [Int.neg_mul, Int.mul_one] at this
      omega
    omega
end Turn

section Total
variable {α : Type} [HInt α] [LawfulHInt α] {a b : α}

theorem toInt_clampToRange (r : Int) :
    HInt.toInt (clampToRange α r) = max (HInt.minVal α) (min r (HInt.maxVal α)) := by
  have z := LawfulHInt.inRange_toInt (HInt.ofInt 0 : α)
  have e (k : Int) (l : HInt.minVal α ≤ k) (h : k ≤ HInt.maxVal α) :
      HInt.toInt (HInt.ofInt k : α) = k :=
    LawfulHInt.toInt_ofInt k (by simp [HInt.inRange, l, h])
  simp only [HInt.inRange, decide_eq_true_eq] at z
  simp only [clampToRange]
  split
  · rw [e _ (by omega) (by omega)]; omega
  · split
    · rw [e _ (by omega) (by omega)]; omega
    · rw [e _ (by omega) (by omega)]; omega
theorem toInt_saturatingAdd : HInt.toInt (saturatingAdd a b) =
    max (HInt.minVal α) (min (HInt.toInt a + HInt.toInt b) (HInt.maxVal α)) :=
  toInt_clampToRange _
theorem toInt_saturatingSub : HInt.toInt (saturatingSub a b) =
    max (HInt.minVal α) (min (HInt.toInt a - HInt.toInt b) (HInt.maxVal α)) :=
  toInt_clampToRange _
theorem toInt_saturatingMul : HInt.toInt (saturatingMul a b) =
    max (HInt.minVal α) (min (HInt.toInt a * HInt.toInt b) (HInt.maxVal α)) :=
  toInt_clampToRange _
theorem checkedDiv_some (z : HInt.toInt b ≠ 0)
    (h : HInt.inRange α ((HInt.toInt a).tdiv (HInt.toInt b)) = true) :
    ∃ c, checkedDiv a b = some c ∧ HInt.toInt c = (HInt.toInt a).tdiv (HInt.toInt b) :=
  ⟨_, by simp [checkedDiv, h, z], LawfulHInt.toInt_ofInt _ h⟩
omit [LawfulHInt α] in
theorem checkedDiv_none (h : HInt.toInt b = 0 ∨
    HInt.inRange α ((HInt.toInt a).tdiv (HInt.toInt b)) = false) : checkedDiv a b = none := by
  rcases h with h | h <;> simp [checkedDiv, h]
theorem checkedRem_some (z : HInt.toInt b ≠ 0)
    (h : HInt.inRange α ((HInt.toInt a).tmod (HInt.toInt b)) = true) :
    ∃ c, checkedRem a b = some c ∧ HInt.toInt c = (HInt.toInt a).tmod (HInt.toInt b) :=
  ⟨_, by simp [checkedRem, z], LawfulHInt.toInt_ofInt _ h⟩
omit [LawfulHInt α] in
theorem checkedRem_none (z : HInt.toInt b = 0) : checkedRem a b = none := by
  simp [checkedRem, z]
theorem mem_rangeInclusive {lo hi x : α} :
    x ∈ rangeInclusive lo hi ↔ HInt.toInt lo ≤ HInt.toInt x ∧ HInt.toInt x ≤ HInt.toInt hi := by
  have rl := LawfulHInt.inRange_toInt lo
  have rh := LawfulHInt.inRange_toInt hi
  simp only [HInt.inRange, decide_eq_true_eq] at rl rh
  have back (i : Nat) (h : HInt.toInt lo + i ≤ HInt.toInt hi) :
      HInt.toInt (HInt.ofInt (HInt.toInt lo + i) : α) = HInt.toInt lo + i :=
    LawfulHInt.toInt_ofInt _ (by simp only [HInt.inRange, decide_eq_true_eq]; omega)
  simp only [rangeInclusive]
  split
  · simp only [List.mem_map, List.mem_range, Int.ofNat_eq_natCast]
    constructor
    · rintro ⟨i, hi, rfl⟩
      rw [back i (by omega)]; omega
    · intro h
      refine ⟨(HInt.toInt x - HInt.toInt lo).toNat, by omega, ?_⟩
      apply LawfulHInt.toInt_inj
      rw [back _ (by omega)]; omega
  · simp; omega
end Total

theorem countTrailingAux_spec : ∀ (k x : Nat), x ≠ 0 → x < 2 ^ k →
    x % 2 ^ countTrailingAux x k = 0 ∧ x / 2 ^ countTrailingAux x k % 2 = 1
  | 0, x, z, h => by simp at h; omega
  | k + 1, x, z, h => by
    simp only [countTrailingAux, beq_iff_eq]
    split
    · simp_all [Nat.mod_one]
    · have := countTrailingAux_spec k (x / 2) (by omega) (by rw [Nat.pow_succ] at h; omega)
      rw [Nat.pow_add, Nat.pow_one, ← Nat.div_div_eq_div_mul, Nat.mod_mul]
      omega
theorem countLeadingAux_spec (w : Nat) : ∀ (k x : Nat), x ≠ 0 → x < 2 ^ k → k ≤ w →
    2 ^ (w - 1 - countLeadingAux w x k) ≤ x ∧ x < 2 ^ (w - countLeadingAux w x k) ∧
      countLeadingAux w x k < w
  | 0, x, z, h, _ => by simp at h; omega
  | k + 1, x, z, h, l => by
    have p := Nat.two_pow_pos k
    have d : x / 2 ^ k < 2 := by
      rw [Nat.div_lt_iff_lt_mul p]; rw [Nat.pow_succ] at h; omega
    simp only [countLeadingAux, beq_iff_eq]
    split
    · rename_i o
      have : 2 ^ k ≤ x := Nat.le_of_not_lt fun s => by simp [Nat.div_eq_of_lt s] at o
      rw [show w - 1 - (w - (k + 1)) = k by omega, show w - (w - (k + 1)) = k + 1 by omega]
      exact ⟨this, h, by omega⟩
    · rename_i o
      have e : x / 2 ^ k = 0 := by
        rcases Nat.lt_succ_iff_lt_or_eq.mp d with s | s
        · exact Nat.lt_one_iff.mp s
        · simp [s] at o
      exact countLeadingAux_spec w k x z ((Nat.div_eq_zero_iff_lt p).mp e) (by omega)

theorem countOnesAux_le : ∀ (k x : Nat), countOnesAux x k ≤ k
  | 0, _ => Nat.le_refl 0
  | k + 1, x => by
    have := countOnesAux_le k (x / 2)
    simp only [countOnesAux]; omega

section Count
variable {α : Type} [HInt α] {a : α}

/-- The highest set bit is bit `bits - 1 - leadingZeros`. -/
theorem leadingZeros_spec (w : HInt.bits α < 2 ^ 32) (z : (HInt.toU64Bits a).toNat ≠ 0)
    (h : (HInt.toU64Bits a).toNat < 2 ^ HInt.bits α) :
    2 ^ (HInt.bits α - 1 - (leadingZeros a).toNat) ≤ (HInt.toU64Bits a).toNat ∧
      (HInt.toU64Bits a).toNat < 2 ^ (HInt.bits α - (leadingZeros a).toNat) := by
  have s := countLeadingAux_spec (HInt.bits α) _ _ z h (Nat.le_refl _)
  have e : (leadingZeros a).toNat =
      countLeadingAux (HInt.bits α) (HInt.toU64Bits a).toNat (HInt.bits α) := by
    simp only [leadingZeros, beq_iff_eq, z, ite_false, Nat.toUInt32, UInt32.toNat_ofNat']
    exact Nat.mod_eq_of_lt (by omega)
  rw [e]; exact ⟨s.1, s.2.1⟩
/-- The lowest set bit is bit `trailingZeros`. -/
theorem trailingZeros_spec (w : HInt.bits α < 2 ^ 32) (z : (HInt.toU64Bits a).toNat ≠ 0)
    (h : (HInt.toU64Bits a).toNat < 2 ^ HInt.bits α) :
    (HInt.toU64Bits a).toNat % 2 ^ (trailingZeros a).toNat = 0 ∧
      (HInt.toU64Bits a).toNat / 2 ^ (trailingZeros a).toNat % 2 = 1 := by
  have s := countTrailingAux_spec _ _ z h
  have l : ∀ (k x : Nat), countTrailingAux x k ≤ k := by
    intro k; induction k with
    | zero => intro x; exact Nat.le_refl 0
    | succ k ih => intro x; have := ih (x / 2); simp only [countTrailingAux]; split <;> omega
  have e : (trailingZeros a).toNat = countTrailingAux (HInt.toU64Bits a).toNat (HInt.bits α) := by
    have := l (HInt.bits α) (HInt.toU64Bits a).toNat
    simp only [trailingZeros, beq_iff_eq, z, ite_false, Nat.toUInt32, UInt32.toNat_ofNat']
    exact Nat.mod_eq_of_lt (by omega)
  rw [e]; exact s
theorem countOnes_le (w : HInt.bits α < 2 ^ 32) : (countOnes a).toNat ≤ HInt.bits α := by
  have := countOnesAux_le (HInt.bits α) (HInt.toU64Bits a).toNat
  simp only [countOnes, Nat.toUInt32, UInt32.toNat_ofNat']
  rw [Nat.mod_eq_of_lt (by omega)]; exact this
theorem ilog2_some (z : HInt.toInt a ≠ 0) :
    ilog2 a = some ((HInt.bits α - 1).toUInt32 - leadingZeros a) := by simp [ilog2, z]
theorem ilog2_none (z : HInt.toInt a = 0) : ilog2 a = none := by simp [ilog2, z]
end Count

theorem charFrom_some {n : UInt32} (h : n.isValidChar) : charFrom n = some ⟨n, h⟩ := by
  simp [charFrom, h]
theorem charFrom_none {n : UInt32} (h : ¬n.isValidChar) : charFrom n = none := by
  simp [charFrom, h]
theorem accumulateDigit_some {v l : UInt64} {r : UInt32} {d : UInt8}
    (h : v.toNat * r.toNat + d.toNat ≤ l.toNat) :
    ∃ c, accumulateDigit v r d l = some c ∧ c.toNat = v.toNat * r.toNat + d.toNat := by
  have := l.toNat_lt
  refine ⟨(v.toNat * r.toNat + d.toNat).toUInt64,
    by simp only [accumulateDigit, h, ite_true], ?_⟩
  simp only [Nat.toUInt64, UInt64.toNat_ofNat']; exact Nat.mod_eq_of_lt (by omega)
theorem accumulateDigit_none {v l : UInt64} {r : UInt32} {d : UInt8}
    (h : l.toNat < v.toNat * r.toNat + d.toNat) : accumulateDigit v r d l = none := by
  simp only [accumulateDigit, Nat.not_le.mpr h, ite_false]
theorem asciiDigit_some {b d : UInt8} {r : UInt32} (h : asciiDigit b r = some d) :
    d.toNat < r.toNat := by
  have small (k : Nat) (s : k < 256) (l : k < r.toNat) : k.toUInt8.toNat < r.toNat := by
    simp only [Nat.toUInt8, UInt8.toNat_ofNat']; omega
  have := b.toNat_lt
  have := (b ||| 32).toNat_lt
  simp only [asciiDigit] at h
  rw [Option.ite_none_right_eq_some] at h
  obtain ⟨l, h⟩ := h
  simp only [Option.some.injEq] at h
  rw [← h]
  refine small _ ?_ l
  split
  · omega
  · split <;> omega

theorem mulWide_eq (a b : UInt64) :
    (mulWide a b).1.toNat * 2 ^ 64 + (mulWide a b).2.toNat = a.toNat * b.toNat := by
  have h : a.toNat * b.toNat < 2 ^ 64 * 2 ^ 64 := Nat.mul_lt_mul'' a.toNat_lt b.toNat_lt
  simp only [mulWide, Nat.toUInt64, UInt64.toNat_ofNat']
  have := Nat.div_lt_of_lt_mul h
  omega
theorem divWide_some {hi lo d : UInt64} (h : hi < d) : ∃ q r, divWide hi lo d = some (q, r) ∧
    q.toNat * d.toNat + r.toNat = hi.toNat * 2 ^ 64 + lo.toNat ∧ r < d := by
  have h' : hi.toNat < d.toNat := h
  have ld := d.toNat_lt
  have ll := lo.toNat_lt
  have q : (hi.toNat * 2 ^ 64 + lo.toNat) / d.toNat < 2 ^ 64 := by
    rw [Nat.div_lt_iff_lt_mul (by omega)]
    have : (hi.toNat + 1) * 2 ^ 64 ≤ d.toNat * 2 ^ 64 := Nat.mul_le_mul_right _ h'
    omega
  have r : (hi.toNat * 2 ^ 64 + lo.toNat) % d.toNat < d.toNat := Nat.mod_lt _ (by omega)
  refine ⟨((hi.toNat * 2 ^ 64 + lo.toNat) / d.toNat).toUInt64,
    ((hi.toNat * 2 ^ 64 + lo.toNat) % d.toNat).toUInt64,
    by simp only [divWide, ge_iff_le, UInt64.not_le.mpr h, ite_false], ?_, ?_⟩
  · simp only [Nat.toUInt64, UInt64.toNat_ofNat']
    rw [Nat.mod_eq_of_lt q, Nat.mod_eq_of_lt (Nat.lt_trans r ld), Nat.mul_comm]
    exact Nat.div_add_mod _ _
  · rw [UInt64.lt_iff_toNat_lt]
    simp only [Nat.toUInt64, UInt64.toNat_ofNat']
    rw [Nat.mod_eq_of_lt (Nat.lt_trans r ld)]; exact r
theorem divWide_none {hi lo d : UInt64} (h : d ≤ hi) : divWide hi lo d = none := by
  simp [divWide, h]
theorem addCarry_eq (a b : UInt64) (c : Bool) : (addCarry a b c).1.toNat +
    (addCarry a b c).2.toNat * 2 ^ 64 = a.toNat + b.toNat + c.toNat := by
  have := a.toNat_lt; have := b.toNat_lt
  cases c <;> simp [addCarry, Bool.toNat, cond_eq_ite] <;> split <;> omega
theorem subBorrow_eq (a b : UInt64) (c : Bool) : (subBorrow a b c).1.toNat + b.toNat + c.toNat =
    a.toNat + (subBorrow a b c).2.toNat * 2 ^ 64 := by
  have := a.toNat_lt; have := b.toNat_lt
  cases c <;> simp [subBorrow, Bool.toNat, cond_eq_ite] <;> split <;> omega

theorem lexList_equal : ∀ {xs ys : List UInt8}, lexList xs ys = .equal ↔ xs = ys
  | [], [] => by simp [lexList]
  | [], _ :: _ => by simp [lexList]
  | _ :: _, [] => by simp [lexList]
  | x :: xs, y :: ys => by
    have ih := @lexList_equal xs ys
    rcases Nat.lt_trichotomy x.toNat y.toNat with h | h | h
    · have n : x ≠ y := fun e => by simp [e] at h
      simp [lexList, HOrd.cmp, h, n]
    · have e : x = y := UInt8.toNat_inj.mp h
      simp [lexList, HOrd.cmp, e, ih]
    · have n : x ≠ y := fun e => by simp [e] at h
      simp [lexList, HOrd.cmp, h, n, Nat.not_lt.mpr (Nat.le_of_lt h)]

theorem listPop_eq (xs : List α) : listPop xs = (xs.getLast?, xs.dropLast) := by
  rcases List.eq_nil_or_concat xs with rfl | ⟨i, l, rfl⟩ <;> simp [listPop]
theorem listCopyFirst_ok {k : Nat} {xs : List α} {i n : UInt64} {ys : Inline α k}
    (l : n.toNat ≤ ys.data.length) (h : i.toNat + n.toNat ≤ xs.length) :
    listCopyFirst xs i ys n =
      pure (xs.take i.toNat ++ ys.data.take n.toNat ++ xs.drop (i.toNat + n.toNat)) := by
  simp [listCopyFirst, listCopyFromSlice, l, h, Nat.min_eq_left l]

theorem stringViewUtf8_bytes (s : String) : stringViewUtf8 (stringAsBytes s) = some s := by
  simp [stringViewUtf8, stringAsBytes, String.fromUTF8?, s.isValidUTF8]
theorem stringViewUtf8_some {bs : List UInt8} {s : String} (h : stringViewUtf8 bs = some s) :
    stringAsBytes s = bs := by
  simp only [stringViewUtf8, String.fromUTF8?] at h
  split at h <;> simp_all [stringAsBytes]
  simp [← h]
theorem stringFromUtf8_eq (bs : List UInt8) :
    stringFromUtf8 bs = (stringViewUtf8 bs).elim (.error bs) .ok := by
  simp only [stringFromUtf8, stringViewUtf8]; split <;> simp_all
theorem stringOfBytes_ok {bs : List UInt8} {s : String} (h : stringViewUtf8 bs = some s) :
    stringOfBytes bs = pure s := by
  simp only [stringViewUtf8] at h; simp [stringOfBytes, h]
theorem stringSlice_ok {s pre out : String} {lo hi : UInt64} (l : lo.toNat ≤ hi.toNat)
    (h : hi.toNat ≤ (stringAsBytes s).length)
    (p : stringViewUtf8 ((stringAsBytes s).take lo.toNat) = some pre)
    (o : stringViewUtf8 (((stringAsBytes s).drop lo.toNat).take (hi.toNat - lo.toNat)) = some out) :
    stringSlice s lo hi = pure out := by
  simp only [stringViewUtf8, stringAsBytes] at h p o
  simp only [stringSlice, l, h, p, o, and_self, ite_true]
theorem stringTruncate_ok {s out : String} {n : UInt64}
    (h : n.toNat ≤ (stringAsBytes s).length)
    (o : stringViewUtf8 ((stringAsBytes s).take n.toNat) = some out) :
    stringTruncate s n = pure out := by
  simp only [stringViewUtf8, stringAsBytes] at h o
  simp only [stringTruncate, gt_iff_lt, Nat.not_lt.mpr h, o, ite_false]

section Map
variable {K V : Type} [BEq K] {m : HMap K V} {k : K} {v : V} {entrySize : Nat} {n : UInt64}

omit [BEq K] in
theorem mapLen_toNat (h : m.entries.length < 2 ^ 64) : (mapLen m).toNat = m.entries.length := by
  simp [mapLen]; omega
omit [BEq K] in
theorem mapReserve_ok (h : fits entrySize (m.entries.length + n.toNat) = true) :
    mapReserve entrySize m n = pure m := by
  simp [mapReserve, h]
theorem mapInsert_replace {old : V} {es : List (K × V)}
    (h : replaceEntry m.entries k v = some (old, es)) :
    mapInsert entrySize m k v = pure ⟨es⟩ := by
  simp [mapInsert, h]
theorem mapInsert_new (h : replaceEntry m.entries k v = none)
    (f : fits entrySize (m.entries.length + 1) = true) :
    mapInsert entrySize m k v = pure ⟨m.entries ++ [(k, v)]⟩ := by
  simp [mapInsert, h, f]
theorem mapInsertPrev_replace {old : V} {es : List (K × V)}
    (h : replaceEntry m.entries k v = some (old, es)) :
    mapInsertPrev entrySize m k v = pure (some old, ⟨es⟩) := by
  simp [mapInsertPrev, h]
theorem mapInsertPrev_new (h : replaceEntry m.entries k v = none)
    (f : fits entrySize (m.entries.length + 1) = true) :
    mapInsertPrev entrySize m k v = pure (none, ⟨m.entries ++ [(k, v)]⟩) := by
  simp [mapInsertPrev, h, f]
theorem mapContains_eq_isSome : mapContains m k = (mapGet m k).isSome := by
  simp only [mapContains, mapGet]
  induction m.entries with
  | nil => rfl
  | cons hd tl ih =>
    cases hd with | mk k' v' =>
    simp only [List.any_cons, List.find?_cons]
    cases (k' == k) <;> simp [ih]
theorem mapRemove_eq : mapRemove m k = ((removeEntry m.entries k).1, ⟨(removeEntry m.entries k).2⟩) := rfl
end Map
end Hirsel.Model
