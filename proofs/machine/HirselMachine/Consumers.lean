import CheckedIR.AxiomAudit
import CheckedIR.PowerOfTwoReference
import HirselMachine.Implements
import HirselMachine.PowerOfTwo
import HirselMachine.Projection
import HirselMachine.Scan
import HirselMachine.ScanWitness
import HirselMachine.Subject
import HirselMachine.Total

namespace HirselMachine
open CheckedIR CheckedIR.PowerOfTwo CheckedIR.Borrow X86

open CheckedIR CheckedIR.PowerOfTwo

load_subject powerSubject "is_power_of_two.json" "member.is_power_of_two"

private theorem subject_value (x : UInt64) :
    evalBody powerSubject 64 [x] = .returned [reference x.toNat] := by
  have hx := x.toNat_lt
  change x.toNat < 2 ^ 64 at hx
  by_cases h0 : x.toNat = 0
  · have hz : x = 0 := UInt64.toNat_inj.mp (by simpa using h0)
    subst hz
    simp [powerSubject, evalBody, evalBlock, stepInsts, stepInst, evalUnsignedCompare, takeEdge,
      evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned, reference]
  · have hne : x ≠ 0 := fun h => h0 (by simp [h])
    have h1 : 1 ≤ x.toNat := by omega
    have hlt : x.toNat - 1 < 2 ^ 64 := by omega
    have hsub : (UInt64.ofNat (x.toNat - 1)).toNat = x.toNat - 1 := UInt64.toNat_ofNat_of_lt' hlt
    have hand : (x &&& UInt64.ofNat (x.toNat - 1) == 0) =
        decide (x.toNat &&& (x.toNat - 1) = 0) := by
      rw [Bool.eq_iff_iff, beq_iff_eq, decide_eq_true_iff, ← UInt64.toNat_inj, UInt64.toNat_and,
        hsub]
      rfl
    simp [powerSubject, evalBody, evalBlock, stepInsts, stepInst, evalUnsignedBinary,
      evalUnsignedCompare, takeEdge, evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned,
      reference, hne, h0, h1, hand]

theorem admitted : Implements powerSubject "member.is_power_of_two" (.words 1) "bool"
    [72, 141, 119, 255, 72, 49, 247, 49, 192, 49, 210, 72, 57, 254, 15, 146, 192, 195] := by
  refine implements_of 64 [.rsi, .rdi] (fun _ => 7) (by decide) (by decide) (by decide)
    fun args one => ?_
  obtain ⟨x, rfl⟩ := List.length_eq_one_iff.1 one
  refine ⟨_, subject_value x, fun M base sp back regs m e => ?_⟩
  rw [boolFor_unique (reference_bool x.toNat x.toNat_lt) (value_correct x)]
  exact replacement_runs e

open CheckedIR

load_subject totalSubject "total.json" "order.total"

/-- The subject computes `total` too, and none of its operations overflows. -/
private theorem subject_total (price first second : UInt64) :
    evalBody totalSubject 64 [price, first, second] =
      .returned [UInt64.ofNat (total price.toNat first.toNat second.toNat)] := by
  have fits := total_lt price.toNat first.toNat second.toNat
  simp only [total, Nat.reducePow] at fits
  have low (n : Nat) : n &&& 4294967295 = n % 4294967296 := Nat.and_two_pow_sub_one_eq_mod n 32
  have count (n : Nat) : n &&& 2147483647 = n % 2147483648 := Nat.and_two_pow_sub_one_eq_mod n 31
  generalize left : price.toNat % 4294967296 * (first.toNat % 2147483648) = l at fits
  generalize right : price.toNat % 4294967296 * (second.toNat % 2147483648) = r at fits
  have l64 : l % 18446744073709551616 = l := Nat.mod_eq_of_lt (by omega)
  have r64 : r % 18446744073709551616 = r := Nat.mod_eq_of_lt (by omega)
  have l' : l ≤ 18446744073709551615 := by omega
  have r' : r ≤ 18446744073709551615 := by omega
  have lr : l + r ≤ 18446744073709551615 := by omega
  simp [totalSubject, evalBody, evalBlock, stepInsts, stepInst, evalUnsignedBinary,
    evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned, IntTy.unsignedMax, IntTy.width,
    total, low, count, left, right, l64, r64, l', r', lr]

theorem totalAdmitted : Implements totalSubject "order.total" (.words 3) "u64"
    [137, 248, 129, 230, 255, 255, 255, 127, 129, 226, 255, 255, 255, 127, 1, 214, 72, 15, 175, 198,
      49, 210, 195] := by
  refine implements_of 64 [.rsi] (fun _ => 7) (by decide) (by decide) (by decide)
    fun args three => ?_
  match args, three with
  | [price, first, second], _ =>
    exact ⟨_, subject_total price first second, fun _ _ _ _ _ _ e => total_runs e⟩

load_subject scanSubject "scan.json" "scan.first"

open CheckedIR CheckedIR.Borrow X86

/-- What `Returns` still needs after one block. -/
private def Goes (b : Body) (xs : List Byte) (n : Nat) : Option Action → Prop
  | some (.next pc s) => Returns b xs n pc s
  | some (.done m) => m = n
  | none => False

private theorem returns_of_goes {b : Body} {xs : List Byte} {n pc : Nat} {s : State}
    (h : Goes b xs n (block b xs pc s)) : Returns b xs n pc s := by
  match eq : block b xs pc s, h with
  | some (.next _ _), h => exact .next eq h
  | some (.done _), h => exact .ret (h ▸ eq)

/-- The loop head: where the entry block goes. -/
private def head : Nat :=
  match block scanSubject [] 0 (initial 0) with
  | some (.next pc _) => pc
  | _ => 0

/-- Runs the block that the goal is at, with facts that decide its branch. It names no block and no
register, so the proof below holds for any numbering of them. -/
local macro "run_block" "[" facts:Lean.Parser.Tactic.simpLemma,* "]" : tactic =>
  `(tactic| (
    refine returns_of_goes ?_
    conv =>
      arg 4
      simp [head, block, scanSubject, sliceList, step, Borrow.read, address, inRange, State.set,
        jump, initial, List.foldlM, Bind.bind, Option.bind, pure, Pure.pure, guard, $facts,*]
    simp only [Goes]))

theorem scanIR (xs : List Byte) (byte : Byte) (small : xs.length ≤ 2 ^ 47) :
    Returns scanSubject xs (xs.idxOf byte) 0 (initial byte) := by
  have loop (rest : List Byte) (i : Nat) (at_i : xs.drop i = rest) (le : i ≤ xs.length)
      (s : State) (slot : s.slot = some i) (needle : s.get 1 = some (.word byte.toNat)) :
      Returns scanSubject xs (i + rest.idxOf byte) head s := by
    induction rest generalizing i s with
    | nil =>
      have endAt := congrArg List.length at_i
      simp only [List.length_drop, List.length_nil] at endAt
      have past : ¬ i < xs.length := by omega
      rw [List.idxOf_nil, Nat.add_zero]
      repeat run_block [slot, needle, past]
    | cons x tail ih =>
      have there := List.getElem?_drop (xs := xs) (i := i) (j := 0)
      rw [at_i, Nat.add_zero] at there
      obtain ⟨lt, found⟩ := List.getElem?_eq_some_iff.1 there.symm
      by_cases hit : x = byte
      · have same : BitVec.toNat x = BitVec.toNat byte := congrArg BitVec.toNat hit
        rw [List.idxOf_cons, ite_eq_left (by simpa using hit), Nat.add_zero]
        repeat run_block [slot, needle, lt, found, same]
      · have miss : ¬ BitVec.toNat x = BitVec.toNat byte := fun h => hit (BitVec.toNat_inj.mp h)
        have inc : (i + 1) % 18446744073709551616 = i + 1 := Nat.mod_eq_of_lt (by omega)
        rw [List.idxOf_cons, ite_eq_right (by simpa using hit),
          show i + (tail.idxOf byte + 1) = i + 1 + tail.idxOf byte by omega]
        have again := fun s => ih (i + 1) (by rw [← List.drop_drop, at_i]; rfl) lt s
        repeat first
          | exact again _ rfl needle
          | run_block [slot, needle, lt, found, miss, inc]
  run_block []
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

theorem scanAdmitted : Implements scanSubject "scan.first" .bytes "u64"
    [72, 139, 79, 8, 72, 139, 63, 49, 192, 72, 57, 200, 116, 12, 64, 56, 52, 7,
      116, 6, 72, 141, 64, 1, 117, 239, 49, 210, 195] := by
  intro b holds
  obtain ⟨machine, ev, found, _, _, same, valid⟩ := fits_checked holds
  refine ⟨machine, by decide, rfl, ev, found, valid, fun xs byte small => ?_⟩
  refine ⟨returns_of_placeless_eq ?_ (scanIR xs byte small),
    scanSteps byte xs + 3, fun _ _ _ _ _ _ _ _ e borrow => scan_runs e borrow small⟩
  rw [← same]
  rfl

end HirselMachine

audit_axioms
