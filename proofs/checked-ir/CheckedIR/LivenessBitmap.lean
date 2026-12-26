import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval
import CheckedIR.Spec
import CheckedIR.EvidenceData
import CheckedIR.SymArith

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
  b.format == "hirsel.evidence.v2" &&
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

private theorem words_for_decided : decidedShape wordsForBody 64 wordsForDecoded = true := by
  decide +kernel

private theorem tail_mask_decided : decidedShape tailMaskBody 64 tailMaskDecoded = true := by
  decide +kernel

/-! The two bodies are proved equal to these references by `sym_eval`, which computes each
body's decision tree and closes every branch by arithmetic. Nothing below depends on the
shape of the compiled code, only on what it computes. -/

/-- The least word count for `n` names: `⌈n / 64⌉`, and one word for no names. -/
def wordsRef (n : Nat) : Nat := if n = 0 then 1 else (n + 63) / 64

/-- The names used in the last word, `n - 64 * (w - 1)`, as a mask of low bits. -/
def tailRef (n w : Nat) : Nat := 2 ^ (n - 64 * (w - 1)) - 1

private theorem words_for_eval (n : UInt64) :
    evalBody wordsForBody 64 [n] = .returned [UInt64.ofNat (wordsRef n.toNat)] := by
  unfold wordsRef
  sym_eval

private theorem tail_mask_eval (n w : UInt64) (h1 : 1 ≤ w.toNat)
    (hlo : 64 * (w.toNat - 1) ≤ n.toNat) (hhi : n.toNat ≤ 64 * w.toNat) :
    evalBody tailMaskBody 64 [n, w] = .returned [UInt64.ofNat (tailRef n.toNat w.toNat)] := by
  unfold tailRef
  have used_fits (offset : Nat) : n.toNat - offset ≤ 2 ^ 64 - 1 :=
    Nat.le_trans (Nat.sub_le _ _) (Nat.le_sub_one_of_lt n.toNat_lt)
  sym_eval

private theorem minimumWords_wordsRef {n : Nat} (hn : n < 2 ^ 64) :
    minimumWords n (UInt64.ofNat (wordsRef n)).toNat := by
  have hlt : wordsRef n < 2 ^ 64 := by unfold wordsRef; split <;> omega
  rw [UInt64.toNat_ofNat_of_lt' hlt]
  unfold minimumWords wordsRef
  split <;> refine ⟨by omega, by omega, by omega, fun k hk hk2 => by omega⟩

private theorem minimumWords_bounds {n w : Nat} (hw : minimumWords n w) :
    1 ≤ w ∧ 64 * (w - 1) ≤ n ∧ n ≤ 64 * w := by
  rcases hw with ⟨hw_pos, -, hw_ge, hw_min⟩
  refine ⟨hw_pos, ?_, hw_ge⟩
  by_cases hle : 64 * (w - 1) ≤ n
  · exact hle
  · have := hw_min (w - 1) (by omega) (by omega)
    omega

private theorem exactTailMask_tailRef {n w : Nat} (hlo : 64 * (w - 1) ≤ n) (hhi : n ≤ 64 * w) :
    exactTailMask n w (UInt64.ofNat (tailRef n w)) := by
  have hused : n - 64 * (w - 1) ≤ 64 := by omega
  have hlt : tailRef n w < 2 ^ 64 := by
    unfold tailRef
    have := Nat.pow_le_pow_right (n := 2) (by omega) hused
    have := Nat.two_pow_pos (n - 64 * (w - 1))
    omega
  intro i hi
  rw [UInt64.toNat_ofNat_of_lt' hlt]
  unfold tailRef
  rw [pow2_sub_one_bit]
  omega

theorem words_for_spec (n : UInt64) :
    ∃ vb w, wordsForDecoded = .ok vb ∧
      evalValid vb [n] = .returned [w] ∧
      minimumWords n.toNat w.toNat := by
  obtain ⟨vb, hvb⟩ := words_for_valid
  refine ⟨vb, UInt64.ofNat (wordsRef n.toNat), hvb, ?_, minimumWords_wordsRef n.toNat_lt⟩
  rw [evalValid_of_decided wordsForBody 64 words_for_decided hvb]
  exact words_for_eval n

theorem tail_mask_spec (n w : UInt64) (hw : minimumWords n.toNat w.toNat) :
    ∃ vb mask, tailMaskDecoded = .ok vb ∧
      evalValid vb [n, w] = .returned [mask] ∧
      exactTailMask n.toNat w.toNat mask := by
  obtain ⟨vb, hvb⟩ := tail_mask_valid
  obtain ⟨h1, hlo, hhi⟩ := minimumWords_bounds hw
  refine ⟨vb, UInt64.ofNat (tailRef n.toNat w.toNat), hvb, ?_, exactTailMask_tailRef hlo hhi⟩
  rw [evalValid_of_decided tailMaskBody 64 tail_mask_decided hvb]
  exact tail_mask_eval n w h1 hlo hhi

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
