import X86.Proofs.Encode.RoundTrip
import HirselMachine.MachineCode
import HirselMachine.Refinement
import HirselMachine.Sha256

/-! A replacement for `member.is_power_of_two`. It asks whether `x ^ (x - 1)` is above `x - 1`, and
takes the answer from the borrow of one compare. It has no branch, no frame and no store. -/

namespace HirselMachine
open X86 X86.User X86.Insn X86.User.WpEnv CheckedIR CheckedIR.Spec

load_machine_code code "is_power_of_two.hex"

theorem code_digest : Sha256.digest code =
    "cf12988ed6daa6c167df65f51f6869894daa1ca3d481b17780167995483608a6" :=
  congrArg String.ofList (show Sha256.digits _ =
    ['c', 'f', '1', '2', '9', '8', '8', 'e', 'd', '6', 'd', 'a', 'a', '6', 'c', '1',
     '6', '7', 'd', 'f', '6', '5', 'f', '5', '1', 'f', '6', '8', '6', '9', '8', '9',
     '4', 'd', 'a', 'a', '1', 'c', 'a', '3', 'd', '4', '8', '1', 'b', '1', '7', '7',
     '8', '0', '1', '6', '7', '9', '9', '5', '4', '8', '3', '6', '0', '8', 'a', '6'] by decide +kernel)

def replacement : Candidate := ⟨code, [.rsi, .rdi], fun _ => 7⟩

/-! ## Decoding -/

/-- The bytes are one of the encodings that decode alike on every processor in 64-bit mode. -/
def portable (bs : List Byte) (i : Instr) : Bool :=
  (portableEncodings (Encode.baseline .long64 []) i).contains bs

theorem decodes_of {bs i} (m : portable bs i = true) (cpu) : Decodes cpu bs i :=
  fun _ => portableEncodingsDecode _ _ _ _ (Encode.extends_baseline rfl) (List.contains_iff_mem.1 m)

/-- The code, with three choices left open so that wrong code goes through the same proof: the
register for `x - 1`, the one that is cleared beside RAX, and SETBE for SETB. -/
structure Shape (bytes : List Byte) (pred cleared : Gpr) (orEqual : Bool) : Prop where
  size : bytes.length = 18
  lea : ∀ cpu, Decodes cpu ((bytes.drop 0).take 4)
    (.move (.lea .b64 pred ⟨.ds, .regs (some .rdi) none, -1#64, .b64⟩))
  mix : ∀ cpu, Decodes cpu ((bytes.drop 4).take 3) (alu .xor .b64 .rdi pred)
  clearResult : ∀ cpu, Decodes cpu ((bytes.drop 7).take 2) (alu .xor .b32 .rax .rax)
  clearStatus : ∀ cpu, Decodes cpu ((bytes.drop 9).take 2) (alu .xor .b32 cleared cleared)
  cmp : ∀ cpu, Decodes cpu ((bytes.drop 11).take 3)
    (.arithmetic (.cmp .b64 (.reg (.low pred) (.reg (.low .rdi)))))
  set : ∀ cpu, Decodes cpu ((bytes.drop 14).take 3)
    (.bitOps (.setcc (if orEqual then .belowOrEqual else .below) (.reg (.low .rax))))
  ret : ∀ cpu, Decodes cpu ((bytes.drop 17).take 1) (.branch (.ret .b64 0#16))

theorem code_shape : Shape code .rsi .rdx false :=
  ⟨rfl, decodes_of (by kernel_rfl), decodes_of (by kernel_rfl), decodes_of (by kernel_rfl),
    decodes_of (by kernel_rfl), decodes_of (by kernel_rfl), decodes_of (by kernel_rfl),
    decodes_of (by kernel_rfl)⟩

/-! ## Running -/

def value (orEqual : Bool) (x : U64) : U64 :=
  let pred := x + -1#64
  let mixed := x ^^^ pred
  Bits.ofBool 64 (Bits.ult pred mixed || (orEqual && (pred - mixed == 0#64)))

/-- The integer registers at the return. -/
def left (t : Table Gpr U64) (pred cleared : Gpr) (sp x v : U64) : Table Gpr U64 :=
  (((((t.set pred (x + -1#64)).set .rdi (x ^^^ (x + -1#64))).set .rax 0#64).set cleared 0#64).set
    .rax v).set .rsp (sp + 8#64)

theorem get_same {t : Table Gpr U64} {g : Gpr} {v : U64} : (t.set g v).get g = v := by
  simp [Table.get_set]

theorem get_other {t : Table Gpr U64} {g i : Gpr} {v : U64} (other : i ≠ g) :
    (t.set g v).get i = t.get i := by
  simp [Table.get_set, other]

theorem left_result {t pred cleared sp x v} : (left t pred cleared sp x v).get .rax = v :=
  (get_other (by decide)).trans get_same

theorem left_other {t pred cleared sp x v} {i : Gpr} (out : i ∉ [.rsp, .rax, cleared, .rdi, pred]) :
    (left t pred cleared sp x v).get i = t.get i := by
  simp only [List.mem_cons, List.not_mem_nil, or_false, not_or] at out
  obtain ⟨rsp, rax, clear, rdi, free⟩ := out
  exact (get_other rsp).trans ((get_other rax).trans ((get_other clear).trans ((get_other rax).trans
    ((get_other rdi).trans (get_other free)))))

/-- Every entry reaches the return after seven instructions, with these registers and no store. -/
theorem runs {M : Host} {bytes : List Byte} {base sp back : U64} {x : UInt64} {r : Regs}
    {m : Contents} {pred cleared : Gpr} {orEqual : Bool} (c : Shape bytes pred cleared orEqual)
    (predFree : pred ∉ [.rax, .rdi, .rsp]) (clearedFree : cleared ∉ [.rax, .rdi, .rsp, pred])
    (e : Entry M bytes base sp back [x] r m) :
    Exec M 7 (fun r' m' => m' = m ∧ ∃ f, f.df = r.flags.df ∧ r' = reg r
      ⟨left r.gpr pred cleared sp x.toBitVec (value orEqual x.toBitVec), back, f⟩) r m := by
  have size := c.size
  obtain ⟨_, ⟨⟩, rdi⟩ := e.arguments 0 x rfl
  simp only [List.mem_cons, List.not_mem_nil, or_false, not_or] at predFree clearedFree
  obtain ⟨p1, p2, p3⟩ := predFree
  obtain ⟨c1, c2, c3, c4⟩ := clearedFree
  refine .step 0 4 c.lea e.ordinary e.code e.codeLow (by rw [e.rip]; exact (BitVec.add_zero _).symm)
    (by omega) fun _ _ => .leaDisp rdi ?_
  refine .next 4 3 c.mix e.ordinary e.code e.codeLow (by omega) fun _ _ _ _ _ _ =>
    .xor ((get_other (Ne.symm p2)).trans rdi) get_same fun f1 d1 => ?_
  refine .next 7 2 c.clearResult e.ordinary e.code e.codeLow (by omega) fun _ _ _ _ _ _ =>
    .clear fun f2 d2 => ?_
  refine .next 9 2 c.clearStatus e.ordinary e.code e.codeLow (by omega) fun _ _ _ _ _ _ =>
    .clear fun f3 d3 => ?_
  refine .next 11 3 c.cmp e.ordinary e.code e.codeLow (by omega) fun _ _ _ _ _ _ =>
    .cmp ((get_other (Ne.symm c4)).trans ((get_other p1).trans ((get_other p2).trans get_same)))
      ((get_other (Ne.symm c2)).trans ((get_other (by decide)).trans get_same))
      fun f4 d4 carry zero => ?_
  refine .next 14 3 c.set e.ordinary e.code e.codeLow (by omega) fun _ _ _ _ _ _ =>
    .setcc ((get_other (Ne.symm c1)).trans get_same) ?_
  refine .next 17 1 c.ret e.ordinary e.code e.codeLow (by omega) fun s saved pages own plain
    restarts => .ret (sp := sp) (v := back) plain restarts e.aligned e.stackLow
      ((get_other (by decide)).trans ((get_other (Ne.symm c3)).trans ((get_other (by decide)).trans
        ((get_other (by decide)).trans ((get_other (Ne.symm p3)).trans e.rsp)))))
      e.backLow (by rw [pages, own]; exact e.returnAddress) ?_
  refine ⟨rfl, f4, d4.trans (d3.trans (d2.trans d1)), ?_⟩
  have holds : (if orEqual then Cond.belowOrEqual else .below).holds f4 =
      (Bits.ult (x.toBitVec + -1#64) (x.toBitVec ^^^ (x.toBitVec + -1#64)) ||
        (orEqual && (x.toBitVec + -1#64 - (x.toBitVec ^^^ (x.toBitVec + -1#64)) == 0#64))) := by
    rw [← carry, ← zero]
    cases orEqual
    · exact (Bool.or_false _).symm
    · rfl
  unfold left value
  dsimp only
  rw [← holds]
  rfl

/-! ## The value -/

theorem boolFor_unique {p : Prop} {r s : UInt64} (a : boolFor p r) (b : boolFor p s) : r = s := by
  rcases a with ⟨h, rfl⟩ | ⟨h, rfl⟩ <;> rcases b with ⟨g, rfl⟩ | ⟨g, rfl⟩ <;>
    first | rfl | exact absurd h g | exact absurd g h

/-- `x ^ (x - 1)` is above `x - 1` just for the powers of two. -/
theorem below_iff {x : Nat} (pos : 0 < x) : x - 1 < x ^^^ (x - 1) ↔ ∃ k, x = 2 ^ k := by
  constructor
  · intro above
    refine ⟨x.log2, Classical.byContradiction fun other => ?_⟩
    have low : 2 ^ x.log2 ≤ x := Nat.log2_self_le (by omega)
    have high : x < 2 ^ (x.log2 + 1) := Nat.lt_log2_self
    have top {y : Nat} (l : 2 ^ x.log2 ≤ y) (h : y < 2 ^ (x.log2 + 1)) : y.testBit x.log2 = true := by
      have : y / 2 ^ x.log2 = 1 := Nat.div_eq_of_lt_le (by omega) (by rw [Nat.pow_succ] at h; omega)
      simp [Nat.testBit_eq_decide_div_mod_eq, this]
    have : x ^^^ (x - 1) < 2 ^ x.log2 := by
      refine Nat.lt_pow_two_of_testBit _ fun i ge => ?_
      rw [Nat.testBit_xor]
      rcases Nat.lt_or_eq_of_le ge with gt | rfl
      · have more : 2 ^ (x.log2 + 1) ≤ 2 ^ i := Nat.pow_le_pow_right (by omega) gt
        rw [Nat.testBit_lt_two_pow (by omega), Nat.testBit_lt_two_pow (by omega)]
        rfl
      · rw [top low high, top (by omega) (by omega)]
        rfl
    omega
  · rintro ⟨k, rfl⟩
    have : (2 ^ k ^^^ (2 ^ k - 1)).testBit k = true := by
      rw [Nat.testBit_xor, Nat.testBit_two_pow_self, Nat.testBit_lt_two_pow (by omega)]
      rfl
    have := Nat.ge_two_pow_of_testBit this
    omega

theorem value_correct (x : UInt64) : boolFor (powerOfTwo64 x.toNat) ⟨value false x.toBitVec⟩ := by
  have lt := x.toNat_lt
  by_cases zero : x = 0
  · subst zero
    refine .inr ⟨?_, by decide⟩
    rintro ⟨k, _, e⟩
    have : 0 < 2 ^ k := Nat.pow_pos (by omega)
    simp at e
    omega
  have pos : 0 < x.toNat := Nat.pos_of_ne_zero fun z => zero (UInt64.toNat_inj.1 z)
  have pred : (x.toBitVec + -1#64).toNat = x.toNat - 1 := by
    rw [BitVec.toNat_add]
    change (x.toNat + 18446744073709551615) % 2 ^ 64 = _
    omega
  have power : powerOfTwo64 x.toNat ↔ ∃ k, x.toNat = 2 ^ k := by
    refine ⟨fun ⟨k, _, e⟩ => ⟨k, e⟩, fun ⟨k, e⟩ => ⟨k, Nat.lt_of_not_le fun ge => ?_, e⟩⟩
    have : 2 ^ 64 ≤ 2 ^ k := Nat.pow_le_pow_right (by omega) ge
    omega
  have above : Bits.ult (x.toBitVec + -1#64) (x.toBitVec ^^^ (x.toBitVec + -1#64)) = true ↔
      powerOfTwo64 x.toNat := by
    refine (iff_of_eq Nat.blt_eq).trans ?_
    rw [power, ← below_iff pos, Bits.toNat, Bits.toNat, BitVec.toNat_xor, pred]
    rfl
  simp only [value, Bool.false_and, Bool.or_false]
  by_cases p : powerOfTwo64 x.toNat
  · exact .inl ⟨p, by rw [above.2 p]; rfl⟩
  · exact .inr ⟨p, by rw [Bool.eq_false_iff.2 (mt above.1 p)]; rfl⟩

theorem replacement_runs {M : Host} {base sp back : U64} {x : UInt64} {r : Regs} {m : Contents}
    (e : Entry M code base sp back [x] r m) :
    Exec M 7 (Returned sp back (value false x.toBitVec) [.rsi, .rdi] r m) r m := by
  refine (runs code_shape (by decide) (by decide) e).mono ?_
  rintro _ _ ⟨rfl, f, df, rfl⟩
  refine ⟨rfl, get_same, left_result, (get_other (by decide)).trans ((get_other (by decide)).trans
    get_same), fun g out => left_other fun inside => out ?_, df, rfl, _, rfl⟩
  simp only [List.mem_cons, List.not_mem_nil, or_false] at inside
  rcases inside with rfl | rfl | rfl | rfl | rfl <;> decide

/-- In any build whose `member.is_power_of_two` meets its claim, `replacement` refines it. -/
theorem replacement_refines {b : EvidenceBundle} (claim : PowerOfTwoTyped b) :
    replacement.Refines b "member.is_power_of_two" 1 "bool" where
  fits := by decide
  scratch := by decide
  returns args one := by
    obtain ⟨x, rfl⟩ := List.length_eq_one_iff.1 one
    obtain ⟨ev, vb, r, found, valid, returned, correct⟩ := claim x
    refine ⟨ev, vb, r, found, valid, returned, fun M base sp back regs m e => ?_⟩
    rw [boolFor_unique correct (value_correct x)]
    exact replacement_runs e

end HirselMachine
