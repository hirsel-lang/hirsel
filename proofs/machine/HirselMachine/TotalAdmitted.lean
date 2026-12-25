import CheckedIR.AxiomAudit
import HirselMachine.Implements
import HirselMachine.Subject
import HirselMachine.Total

/-! The proof that lets a build use [`total.s`](total.s) for each `order.total` that computes as
the one in `total.json` does. -/

namespace HirselMachine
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

end HirselMachine

audit_axioms
