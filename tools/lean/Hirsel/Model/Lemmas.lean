import Hirsel.Model.Seq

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
theorem orderClamp_ok {x lo hi : α} (h : HInt.toInt lo ≤ HInt.toInt hi) :
    orderClamp x lo hi =
      pure (if HInt.toInt hi < HInt.toInt x then hi
        else if HInt.toInt x < HInt.toInt lo then lo else x) := by
  have : le lo hi = true := by simp [h]
  simp only [orderClamp, this, lt_iff]
  simp only [Bool.not_true, Bool.false_eq_true, ite_false]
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

theorem stringWithCapacity_ok (h : fits 1 n.toNat = true) :
    stringWithCapacity n = pure "" := by simp [stringWithCapacity, h]
theorem stringReserve_ok (h : fits 1 (s.utf8ByteSize + n.toNat) = true) :
    stringReserve s n = pure s := by simp [stringReserve, h]
theorem stringPush_ok (h : fits 1 (s.utf8ByteSize + t.utf8ByteSize) = true) :
    stringPush s t = pure (s ++ t) := by simp [stringPush, h]
theorem stringPushChar_ok (h : fits 1 (s.utf8ByteSize + c.utf8Size) = true) :
    stringPushChar s c = pure (s.push c) := by simp [stringPushChar, h]
end String

end Hirsel.Model
