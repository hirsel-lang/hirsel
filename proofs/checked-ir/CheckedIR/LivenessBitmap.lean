import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval
import CheckedIR.Spec
import CheckedIR.EvidenceData

namespace CheckedIR
namespace LivenessBitmap

open Spec

def wordsForDecoded : Except String ValidScalarBody :=
  match Decode.findDefinition EvidenceData.bundle "liveness.words_for" with
  | .ok ev => validateDefinition ev "liveness.words_for" ["u64"] "u64"
  | .error e => .error e

def tailMaskDecoded : Except String ValidScalarBody :=
  match Decode.findDefinition EvidenceData.bundle "liveness.tail_mask" with
  | .ok ev => validateDefinition ev "liveness.tail_mask" ["u64", "u64"] "u64"
  | .error e => .error e

def provenanceMatches : Bool :=
  let b := EvidenceData.bundle
  b.format == "hirsel.evidence.v1" &&
  b.backend == "direct" &&
  b.build.mode == "standalone" &&
  b.build.imageSha256 == EvidenceData.expectedImageSha256 &&
  b.build.sourcesSha256 == EvidenceData.expectedSourcesSha256 &&
  b.build.shellSha256 == EvidenceData.expectedShellSha256

theorem provenance_ok : provenanceMatches = true := by
  decide +kernel

theorem words_for_valid : ∃ vb, wordsForDecoded = .ok vb := by
  have hf : wordsForDecoded.isOk = true := by decide +kernel
  cases h : wordsForDecoded with
  | ok vb => exact ⟨vb, rfl⟩
  | error e =>
    rw [h] at hf
    cases hf

theorem tail_mask_valid : ∃ vb, tailMaskDecoded = .ok vb := by
  have hf : tailMaskDecoded.isOk = true := by decide +kernel
  cases h : tailMaskDecoded with
  | ok vb => exact ⟨vb, rfl⟩
  | error e =>
    rw [h] at hf
    cases hf

private theorem pow2_sub_one_bit (u i : Nat) :
    (((2 ^ u - 1) >>> i) &&& 1 = 1) ↔ i < u := by
  rw [Nat.shiftRight_eq_div_pow, Nat.and_one_is_mod]
  constructor
  · intro h
    by_cases hlt : i < u
    · exact hlt
    · have hle : u ≤ i := Nat.le_of_not_lt hlt
      have hpow : 2 ^ u ≤ 2 ^ i := Nat.pow_le_pow_right (by omega) hle
      have hpos : 1 ≤ 2 ^ u := Nat.one_le_pow u 2 (by omega)
      have hdiv : (2 ^ u - 1) / 2 ^ i = 0 := Nat.div_eq_of_lt (by omega)
      rw [hdiv] at h
      omega
  · intro hlt
    have hex : ∃ d, u = i + (d + 1) := ⟨u - i - 1, by omega⟩
    rcases hex with ⟨d, rfl⟩
    have hpow : 2 ^ (i + (d + 1)) = 2 ^ i * 2 ^ (d + 1) := Nat.pow_add 2 i (d + 1)
    have hpos_i : 0 < 2 ^ i := Nat.pow_pos (by omega)
    have hpos_d : 2 ≤ 2 ^ (d + 1) := by
      have : 2 ^ 1 ≤ 2 ^ (d + 1) := Nat.pow_le_pow_right (by omega) (by omega)
      simpa using this
    have hle_prod : 2 ^ i ≤ 2 ^ i * 2 ^ (d + 1) :=
      Nat.le_mul_of_pos_right (2 ^ i) (by omega)
    have hmul : 2 ^ i * (2 ^ (d + 1) - 1) = 2 ^ i * 2 ^ (d + 1) - 2 ^ i :=
      Nat.mul_sub_one (2 ^ i) (2 ^ (d + 1))
    have hsplit : 2 ^ (i + (d + 1)) - 1 = (2 ^ i - 1) + 2 ^ i * (2 ^ (d + 1) - 1) := by
      rw [hpow, hmul]
      omega
    rw [hsplit, Nat.add_mul_div_left _ _ hpos_i, Nat.div_eq_of_lt (by omega), Nat.zero_add]
    have heven : 2 ∣ 2 ^ (d + 1) := by
      rw [Nat.pow_succ]
      exact Nat.dvd_mul_left 2 (2 ^ d)
    rcases heven with ⟨q, hq⟩
    have hqpos : 1 ≤ q := by omega
    omega

private def emptyBody : Body :=
  { taskBase := 0, values := 0, sites := [], origins := [], raises := [],
    addresses := [], steps := [], blocks := [], insts := [], calls := [],
    edges := [], arms := [], pool := [], args := [], spelling := "" }

private def lookupBody (sel : String) : Body :=
  match EvidenceData.bundle.definitions.find? (fun d => d.selector == sel) with
  | some d => d.body
  | none => emptyBody

private def wordsForBody : Body := lookupBody "liveness.words_for"

private def tailMaskBody : Body := lookupBody "liveness.tail_mask"

private theorem words_for_body_eq (vb : ValidScalarBody) (h : wordsForDecoded = .ok vb) :
    vb.body = wordsForBody := by
  have hc : (match wordsForDecoded with | .ok x => decide (x.body = wordsForBody) | .error _ => false) = true := by
    decide +kernel
  rw [h] at hc
  exact of_decide_eq_true hc

private theorem words_for_fuel_eq (vb : ValidScalarBody) (h : wordsForDecoded = .ok vb) :
    vb.entryRank + 1 = 5 := by
  have hc : (match wordsForDecoded with | .ok x => decide (x.entryRank + 1 = 5) | .error _ => false) = true := by
    decide +kernel
  rw [h] at hc
  exact of_decide_eq_true hc

private theorem tail_mask_body_eq (vb : ValidScalarBody) (h : tailMaskDecoded = .ok vb) :
    vb.body = tailMaskBody := by
  have hc : (match tailMaskDecoded with | .ok x => decide (x.body = tailMaskBody) | .error _ => false) = true := by
    decide +kernel
  rw [h] at hc
  exact of_decide_eq_true hc

private theorem tail_mask_fuel_eq (vb : ValidScalarBody) (h : tailMaskDecoded = .ok vb) :
    vb.entryRank + 1 = 3 := by
  have hc : (match tailMaskDecoded with | .ok x => decide (x.entryRank + 1 = 3) | .error _ => false) = true := by
    decide +kernel
  rw [h] at hc
  exact of_decide_eq_true hc

private theorem uint64_ofNat_beq_zero {k : Nat} (hk : k < 2 ^ 64) :
    (UInt64.ofNat k == 0) = decide (k = 0) := by
  by_cases h0 : k = 0
  · subst h0; rfl
  · simp only [h0, decide_false, beq_eq_false_iff_ne]
    intro heq
    have := congrArg UInt64.toNat heq
    rw [UInt64.toNat_ofNat_of_lt' hk] at this
    exact h0 this

private theorem words_for_eval (n : UInt64) :
    evalBody wordsForBody 5 [n] =
      .returned [
        let w0 := n.toNat / 64
        let w1 := if n.toNat % 64 = 0 then w0 else w0 + 1
        UInt64.ofNat (if w1 = 0 then 1 else w1)
      ] := by
  have hn := n.toNat_lt
  change n.toNat < 2 ^ 64 at hn
  have hsafe : n.toNat / 64 + 1 ≤ 2 ^ 64 - 1 := by omega
  have hwlt0 : n.toNat / 64 < 2 ^ 64 := by omega
  have hwlt1 : n.toNat / 64 + 1 < 2 ^ 64 := by omega
  have hrem_lt : n.toNat % 64 < 2 ^ 64 := by omega
  have hnot0 : n.toNat / 64 + 1 ≠ 0 := by omega
  have hrem_beq : (UInt64.ofNat (n.toNat % 64) == 0) = decide (n.toNat % 64 = 0) :=
    uint64_ofNat_beq_zero hrem_lt
  have hdiv_beq : (UInt64.ofNat (n.toNat / 64) == 0) = decide (n.toNat / 64 = 0) :=
    uint64_ofNat_beq_zero hwlt0
  have hinc_ne : UInt64.ofNat (n.toNat / 64) + 1 ≠ 0 := by
    intro h
    have hto : (UInt64.ofNat (n.toNat / 64) + 1).toNat = 0 := congrArg UInt64.toNat h
    rw [UInt64.toNat_add, UInt64.toNat_ofNat_of_lt' hwlt0] at hto
    have h1 : (1 : UInt64).toNat = 1 := rfl
    rw [h1, Nat.mod_eq_of_lt hwlt1] at hto
    omega
  by_cases hrem : n.toNat % 64 = 0
  · by_cases hz : n.toNat / 64 = 0
    · simp only [hrem, hz, ↓reduceIte]
      have hrb : (UInt64.ofNat (n.toNat % 64) == 0) = true := by rw [hrem_beq]; simp [hrem]
      have hdb : (UInt64.ofNat (n.toNat / 64) == 0) = true := by rw [hdiv_beq]; simp [hz]
      simp [wordsForBody, lookupBody, EvidenceData.bundle, evalBody, evalBlock,
        stepInsts, stepInst, evalUnsignedBinary, evalUnsignedCompare, takeEdge,
        evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned, hrb, hdb]
    · simp only [hrem, hz, ↓reduceIte]
      have hrb : (UInt64.ofNat (n.toNat % 64) == 0) = true := by rw [hrem_beq]; simp [hrem]
      have hdb : (UInt64.ofNat (n.toNat / 64) == 0) = false := by rw [hdiv_beq]; simp [hz]
      simp [wordsForBody, lookupBody, EvidenceData.bundle, evalBody, evalBlock,
        stepInsts, stepInst, evalUnsignedBinary, evalUnsignedCompare, takeEdge,
        evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned, hrb, hdb]
  · simp only [hrem, hnot0, ↓reduceIte]
    have hrb : (UInt64.ofNat (n.toNat % 64) == 0) = false := by rw [hrem_beq]; simp [hrem]
    simp [wordsForBody, lookupBody, EvidenceData.bundle, evalBody, evalBlock,
      stepInsts, stepInst, evalUnsignedBinary, evalUnsignedCompare, takeEdge,
      evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned,
      IntTy.width, IntTy.unsignedMax,
      UInt64.toNat_ofNat_of_lt' hwlt0, hrb, hsafe, hinc_ne]

theorem words_for_spec (n : UInt64) :
    ∃ vb w, wordsForDecoded = .ok vb ∧
      evalValid vb [n] = .returned [w] ∧
      minimumWords n.toNat w.toNat := by
  obtain ⟨vb, hvb⟩ := words_for_valid
  let w0 := n.toNat / 64
  let w1 := if n.toNat % 64 = 0 then w0 else w0 + 1
  let w := UInt64.ofNat (if w1 = 0 then 1 else w1)
  refine ⟨vb, w, hvb, ?_, ?_⟩
  · unfold evalValid
    rw [words_for_body_eq vb hvb, words_for_fuel_eq vb hvb]
    exact words_for_eval n
  · have hn := n.toNat_lt
    change n.toNat < 2 ^ 64 at hn
    have h1_toNat : (UInt64.ofNat 1).toNat = 1 := rfl
    unfold minimumWords
    by_cases hrem : n.toNat % 64 = 0
    · by_cases hz : n.toNat / 64 = 0
      · simp only [w, w1, w0, hrem, hz, ↓reduceIte, h1_toNat]
        refine ⟨by omega, by omega, by omega, ?_⟩
        intro k hk _; omega
      · simp only [w, w1, w0, hrem, hz, ↓reduceIte]
        have hwlt : n.toNat / 64 < 2 ^ 64 := by omega
        rw [UInt64.toNat_ofNat_of_lt' hwlt]
        refine ⟨by omega, by omega, by omega, ?_⟩
        intro k hk hk2; omega
    · simp only [w, w1, w0, hrem, ↓reduceIte]
      have hnz : n.toNat / 64 + 1 ≠ 0 := by omega
      simp only [hnz, ↓reduceIte]
      have hwlt : n.toNat / 64 + 1 < 2 ^ 64 := by omega
      rw [UInt64.toNat_ofNat_of_lt' hwlt]
      refine ⟨by omega, by omega, by omega, ?_⟩
      intro k hk hk2; omega

theorem tail_mask_spec (n w : UInt64) (hw : minimumWords n.toNat w.toNat) :
    ∃ vb mask, tailMaskDecoded = .ok vb ∧
      evalValid vb [n, w] = .returned [mask] ∧
      exactTailMask n.toNat w.toNat mask := by
  obtain ⟨vb, hvb⟩ := tail_mask_valid
  rcases hw with ⟨hw_pos, hw_lt, hw_ge, hw_min⟩
  have hn := n.toNat_lt
  change n.toNat < 2 ^ 64 at hn
  have hlower : (w.toNat - 1) * 64 ≤ n.toNat := by
    by_cases hn0 : n.toNat = 0
    · have : w.toNat ≤ 1 := hw_min 1 (by omega) (by omega)
      omega
    · by_cases hle : (w.toNat - 1) * 64 ≤ n.toNat
      · exact hle
      · have hpos' : 0 < w.toNat - 1 := by omega
        have hge' : n.toNat ≤ 64 * (w.toNat - 1) := by omega
        have := hw_min (w.toNat - 1) hpos' hge'
        omega
  have h1_le_w : 1 ≤ w.toNat := by omega
  have hw1_lt : w.toNat - 1 < 2 ^ 64 := by omega
  have hmul_safe : (w.toNat - 1) * 64 ≤ 2 ^ 64 - 1 := by omega
  have hmul_lt : (w.toNat - 1) * 64 < 2 ^ 64 := by omega
  let used := n.toNat - (w.toNat - 1) * 64
  have hused_le : used ≤ 64 := by omega
  have hused_lt_size : used < 2 ^ 64 := by omega
  let mask : UInt64 :=
    if used ≥ 64 then UInt64.ofNat (2 ^ 64 - 1)
    else UInt64.ofNat (2 ^ used - 1)
  refine ⟨vb, mask, hvb, ?_, ?_⟩
  · unfold evalValid
    rw [tail_mask_body_eq vb hvb, tail_mask_fuel_eq vb hvb]
    have hmul_mod : (w.toNat - 1) * 64 % 18446744073709551616 = (w.toNat - 1) * 64 :=
      Nat.mod_eq_of_lt (by omega)
    have hused_mod : (n.toNat - (w.toNat - 1) * 64) % 18446744073709551616 = n.toNat - (w.toNat - 1) * 64 :=
      Nat.mod_eq_of_lt (by omega)
    have hused_lt_size' : n.toNat - (w.toNat - 1) * 64 < 2 ^ 64 := hused_lt_size
    have hcmp_iff : (64 ≤ UInt64.ofNat (n.toNat - (w.toNat - 1) * 64)) ↔ 64 ≤ used := by
      simp only [UInt64.le_iff_toNat_le, UInt64.toNat_ofNat_of_lt' hused_lt_size']
      rfl
    by_cases hfull : 64 ≤ used
    · have hfull_u : 64 ≤ UInt64.ofNat (n.toNat - (w.toNat - 1) * 64) := hcmp_iff.mpr hfull
      simp only [mask, hfull, ↓reduceIte]
      simp [tailMaskBody, lookupBody, EvidenceData.bundle, evalBody, evalBlock,
        stepInsts, stepInst, evalUnsignedBinary, evalUnsignedCompare, takeEdge,
        evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned,
        IntTy.width, IntTy.unsignedMax,
        h1_le_w, UInt64.toNat_ofNat_of_lt' hw1_lt, hmul_safe, hmul_mod, hlower, hfull_u]
    · have hfull_u : ¬ (64 ≤ UInt64.ofNat (n.toNat - (w.toNat - 1) * 64)) := mt hcmp_iff.mp hfull
      have hused_lt : n.toNat - (w.toNat - 1) * 64 < 64 := by omega
      have hnot_ge64 : ¬ (64 ≤ n.toNat - (w.toNat - 1) * 64) := by omega
      have hpow_lt : 2 ^ (n.toNat - (w.toNat - 1) * 64) < 2 ^ 64 :=
        Nat.pow_lt_pow_right (by omega) hused_lt
      have hshl_eq : (1 <<< (n.toNat - (w.toNat - 1) * 64)) % 18446744073709551616 =
          2 ^ (n.toNat - (w.toNat - 1) * 64) := by
        rw [Nat.shiftLeft_eq, Nat.one_mul]
        exact Nat.mod_eq_of_lt (by simpa using hpow_lt)
      have hshl_pos : 1 ≤ 2 ^ (n.toNat - (w.toNat - 1) * 64) :=
        Nat.one_le_pow _ 2 (by omega)
      simp only [mask, hfull, ↓reduceIte]
      simp [tailMaskBody, lookupBody, EvidenceData.bundle, evalBody, evalBlock,
        stepInsts, stepInst, evalUnsignedBinary, evalUnsignedCompare, takeEdge,
        evalList, Env.bindMany, Env.set, sliceList, IntTy.isSigned,
        IntTy.width, IntTy.unsignedMax,
        h1_le_w, UInt64.toNat_ofNat_of_lt' hw1_lt, hmul_safe, hmul_mod, hlower, hfull_u,
        hused_mod, hnot_ge64, hshl_eq, UInt64.toNat_ofNat_of_lt' hpow_lt, hshl_pos, used]
  · intro i hi
    by_cases hfull : used ≥ 64
    · simp only [mask, hfull, ↓reduceIte]
      have hmask_nat : (UInt64.ofNat (2 ^ 64 - 1)).toNat = 2 ^ 64 - 1 := rfl
      rw [hmask_nat, pow2_sub_one_bit 64 i]
      have h64 : n.toNat - (w.toNat - 1) * 64 = 64 := by omega
      omega
    · simp only [mask, hfull, ↓reduceIte]
      have hused_lt : used < 64 := by omega
      have hpow_lt : 2 ^ used - 1 < 2 ^ 64 := by
        have := Nat.pow_lt_pow_right (a := 2) (by omega) hused_lt
        omega
      have hmask_nat : (UInt64.ofNat (2 ^ used - 1)).toNat = 2 ^ used - 1 :=
        UInt64.toNat_ofNat_of_lt' hpow_lt
      rw [hmask_nat, pow2_sub_one_bit used i]
      omega

theorem liveness_bitmap_composed (n : UInt64) :
    ∃ vbW vbT w mask,
      wordsForDecoded = .ok vbW ∧
      tailMaskDecoded = .ok vbT ∧
      evalValid vbW [n] = .returned [w] ∧
      evalValid vbT [n, w] = .returned [mask] ∧
      minimumWords n.toNat w.toNat ∧
      exactTailMask n.toNat w.toNat mask := by
  obtain ⟨vbW, w, hvbW, hevalW, hmin⟩ := words_for_spec n
  obtain ⟨vbT, mask, hvbT, hevalT, hmask⟩ := tail_mask_spec n w hmin
  exact ⟨vbW, vbT, w, mask, hvbW, hvbT, hevalW, hevalT, hmin, hmask⟩

end LivenessBitmap
end CheckedIR
