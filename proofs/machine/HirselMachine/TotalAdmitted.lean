import CheckedIR.AxiomAudit
import CheckedIR.EvidenceData
import HirselMachine.Admission
import HirselMachine.Total

/-! The proof that lets a build of [`example`](../example) use [`total.s`](total.s). It needs the
evidence in that function's draft. -/

namespace HirselMachine
open CheckedIR

private def decoded : Except String ValidScalarBody :=
  match Decode.findDefinition EvidenceData.bundle "order.total" with
  | .ok ev => validateDefinition ev "order.total" (List.replicate 3 "u64") "u64"
  | .error e => .error e

private def body : Body :=
  match EvidenceData.bundle.definitions with
  | d :: _ => d.body
  | [] => ⟨0, 0, [], [], [], [], [], [], [], [], [], [], [], [], ""⟩

private theorem decided : decidedShape body 64 decoded = true := by
  decide +kernel

/-- The checked definition computes `total` too, and none of its operations overflows. -/
private theorem body_total (price first second : UInt64) :
    evalBody body 64 [price, first, second] =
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
  simp [body, EvidenceData.bundle, evalBody, evalBlock, stepInsts, stepInst, evalUnsignedBinary,
    evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned, IntTy.unsignedMax, IntTy.width,
    total, low, count, left, right, l64, r64, l', r', lr]

theorem totalAdmitted : Admits EvidenceData.bundle "order.total" 3 "u64"
    [137, 248, 129, 230, 255, 255, 255, 127, 129, 226, 255, 255, 255, 127, 1, 214, 72, 15, 175, 198,
      49, 210, 195] := by
  refine ⟨by decide, [.rsi], fun _ => 7, by decide, by decide, fun args three => ?_⟩
  match args, three with
  | [price, first, second], _ =>
    have shape := decided
    unfold decoded at shape
    cases found : Decode.findDefinition EvidenceData.bundle "order.total" with
    | error e => rw [found] at shape; cases shape
    | ok ev =>
      rw [found] at shape
      cases valid : validateDefinition ev "order.total" (List.replicate 3 "u64") "u64" with
      | error e => simp only [valid] at shape; cases shape
      | ok vb =>
        exact ⟨ev, vb, _, rfl, valid,
          (evalValid_of_decided body 64 shape valid _).trans (body_total price first second),
          fun _ _ _ _ _ _ e => total_runs e⟩

end HirselMachine

audit_axioms
