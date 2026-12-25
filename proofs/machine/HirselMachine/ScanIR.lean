import HirselMachine.Subject

namespace HirselMachine
open CheckedIR CheckedIR.Borrow X86

load_subject scanSubject "scan.json" "scan.first"

private def atTest (s : State) (i len : Nat) (a : Nat) :=
  ((s.set a (.word i)).set (a+1) (.word len)).set (a+2) (.word (if i < len then 1 else 0))

private theorem testLength (xs : List Byte) (s : State) (i : Nat) (slot : s.slot = some i) :
    block scanSubject xs 1 s = some (.next (if i < xs.length then 2 else 3) (atTest s i xs.length 3)) := by
  cases s
  cases slot
  change jump scanSubject (atTest _ i xs.length 3)
    (if (if i < xs.length then 1 else 0) = 0 then 2 else 1) = _
  by_cases lt : i < xs.length
  · rw [ite_eq_left lt, ite_eq_right (by decide), ite_eq_left lt]; rfl
  · rw [ite_eq_right lt, ite_eq_left rfl, ite_eq_right lt]; rfl

private theorem testBounds (xs : List Byte) (s : State) (i : Nat) (slot : s.slot = some i)
    (lt : i < xs.length) :
    block scanSubject xs 2 s = some (.next 4 (atTest s i xs.length 6)) := by
  cases s
  cases slot
  change jump scanSubject (atTest _ i xs.length 6)
    (if (if i < xs.length then 1 else 0) = 0 then 4 else 3) = _
  rw [ite_eq_left lt, ite_eq_right (by decide)]
  rfl

private theorem testByte (xs : List Byte) (byte x : Byte) (s : State) (i : Nat)
    (needle : s.get 1 = some (.word byte.toNat)) (index : s.get 6 = some (.word i))
    (found : xs[i]? = some x) :
    ∃ t, block scanSubject xs 4 s = some (.next (if x = byte then 7 else 8) t) ∧
      t.slot = s.slot ∧ t.get 1 = some (.word byte.toNat) := by
  simp [block, scanSubject, sliceList, step, Borrow.read, address, inRange, State.set, jump, found,
    needle, index, List.foldlM, Bind.bind, Option.bind, pure, Pure.pure, guard, BitVec.toNat_inj]
  by_cases hit : x = byte <;> simp [hit, needle]

private theorem advance (xs : List Byte) (s : State) (i : Nat) (slot : s.slot = some i)
    (lt : i + 1 < 2 ^ 64) :
    ∃ t, block scanSubject xs 8 s = some (.next 1 t) ∧ t.slot = some (i+1) ∧ t.get 1 = s.get 1 := by
  cases s
  cases slot
  exact ⟨_, rfl, congrArg some (Nat.mod_eq_of_lt lt), rfl⟩

private theorem finish (xs : List Byte) (s : State) (i : Nat) (slot : s.slot = some i) :
    Returns scanSubject xs i 3 s ∧ Returns scanSubject xs i 7 s := by
  cases s
  cases slot
  exact ⟨.ret rfl, .ret rfl⟩

theorem scanIR (xs : List Byte) (byte : Byte) (small : xs.length ≤ 2 ^ 47) :
    Returns scanSubject xs (xs.idxOf byte) 0 (initial byte) := by
  have loop (rest : List Byte) (i : Nat) (at_i : xs.drop i = rest) (le : i ≤ xs.length)
      (s : State) (slot : s.slot = some i) (needle : s.get 1 = some (.word byte.toNat)) :
      Returns scanSubject xs (i + rest.idxOf byte) 1 s := by
    induction rest generalizing i s with
    | nil =>
      have endAt := congrArg List.length at_i
      simp only [List.length_drop, List.length_nil] at endAt
      refine .next (testLength xs s i slot) ?_
      rw [ite_eq_right (by omega)]
      exact (finish xs (atTest s i xs.length 3) i slot).1
    | cons x tail ih =>
      have found : xs[i]? = some x := by
        have h := List.getElem?_drop (xs := xs) (i := i) (j := 0)
        rw [at_i, Nat.add_zero] at h
        exact h.symm
      have lt := (List.getElem?_eq_some_iff.1 found).1
      refine .next (testLength xs s i slot) ?_
      rw [ite_eq_left lt]
      let t := atTest s i xs.length 3
      refine .next (testBounds xs t i slot lt) ?_
      obtain ⟨u, step, kept, same⟩ := testByte xs byte x (atTest t i xs.length 6) i needle rfl found
      have saved := kept.trans slot
      refine .next step ?_
      by_cases hit : x = byte
      · subst x
        rw [ite_eq_left rfl, List.idxOf_cons_self]
        exact (finish _ _ _ saved).2
      · rw [ite_eq_right hit, List.idxOf_cons, ite_eq_right (by simpa using hit),
          show i + (tail.idxOf byte + 1) = i + 1 + tail.idxOf byte by omega]
        obtain ⟨v, next, inc, eq⟩ := advance xs u i saved (by omega)
        exact .next next (ih (i+1) (by rw [← List.drop_drop, at_i]; rfl) lt v inc (eq.trans same))
  refine .next (pc' := 1) (s' := { (initial byte).set 2 (.word 0) with slot := some 0 }) rfl ?_
  rw [← Nat.zero_add (xs.idxOf byte)]
  exact loop xs 0 rfl (Nat.zero_le _) _ rfl rfl

theorem first_spec (xs : List Byte) (byte : Byte) :
    (∀ i, i < xs.idxOf byte → xs[i]? ≠ some byte) ∧
    ((xs.idxOf byte = xs.length ∧ byte ∉ xs) ∨ xs[xs.idxOf byte]? = some byte) := by
  constructor
  · intro i before
    have ne := List.not_of_lt_findIdx (xs := xs) (p := (· == byte)) before
    rw [List.getElem?_eq_getElem (Nat.lt_of_lt_of_le before List.idxOf_le_length)]
    exact fun eq => (beq_eq_false_iff_ne.mp ne) (Option.some.inj eq)
  · by_cases present : byte ∈ xs
    · have lt := List.idxOf_lt_length_of_mem present
      exact .inr ((List.getElem?_eq_getElem lt).trans (congrArg some (List.getElem_idxOf lt)))
    · exact .inl ⟨List.idxOf_eq_length present, present⟩

end HirselMachine
