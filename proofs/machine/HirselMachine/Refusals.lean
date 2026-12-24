import HirselMachine.Outcome
import HirselMachine.PowerOfTwo
import HirselMachine.Witness

/-! The refinement has something to say: its entries exist and its returns are reached, and three
near copies of the code that each break one of its conditions are refuted. -/

namespace HirselMachine
open X86 X86.User X86.Insn CheckedIR CheckedIR.Spec

/-- With memory that the thread cannot write, for every setting and argument, some run of
`replacement` is entered and returns what the claim asks. -/
theorem replacement_returns (h : UserConfig) (cpu : CpuModel) (x : UInt64) :
    ∃ (base sp back : U64) (r r' : Regs) (m m' : Contents) (v : UInt64),
      Entry ⟨h, space, readOnly⟩ code base sp back [x] r m ∧
      Returned sp back v.toBitVec replacement.clobbers r m r' m' ∧
      boolFor (powerOfTwo64 x.toNat) v := by
  have e := entry_exists h x (bytes := code) (by decide)
  obtain ⟨r', m', done⟩ := Exec.outcome cpu (replacement_runs e)
  exact ⟨_, _, _, _, r', _, m', ⟨value false x.toBitVec⟩, e, done, value_correct x⟩

section
variable {bytes : List Byte} {pred cleared : Gpr} {orEqual : Bool} {clobbers : List Gpr}
  {b : EvidenceBundle} {selector result : String}

/-- What a refinement claims of code with this shape is also what the code does. -/
theorem claimed_and_actual (c : Shape bytes pred cleared orEqual)
    (predFree : pred ∉ [.rax, .rdi, .rsp]) (clearedFree : cleared ∉ [.rax, .rdi, .rsp, pred])
    (refines : Candidate.Refines ⟨bytes, clobbers, fun _ => 7⟩ b selector 1 result) (x : UInt64) :
    ∃ ev vb v, Decode.findDefinition b selector = .ok ev ∧
      validateDefinition ev selector ["u64"] result = .ok vb ∧ evalValid vb [x] = .returned [v] ∧
      ∃ r' m', Returned 0x800800#64 0x400100#64 v.toBitVec clobbers (regs someConfig x.toBitVec)
          (memory bytes) r' m' ∧
        r'.gpr = left (user x.toBitVec).gpr pred cleared 0x800800#64 x.toBitVec
          (value orEqual x.toBitVec) := by
  obtain ⟨ev, vb, v, found, valid, returned, run⟩ := refines.returns [x] rfl
  have e := entry_exists someConfig x (bytes := bytes) (by have := c.size; omega)
  obtain ⟨r', m', claimed, _, f, _, rfl⟩ :=
    Exec.outcome someCpu ((run _ _ _ _ _ _ e).and (runs c predFree clearedFree e))
  exact ⟨ev, vb, v, found, valid, returned, _, m', claimed, rfl⟩

end

theorem user_other {x : U64} {i : Gpr} (rsp : i ≠ .rsp) (rdi : i ≠ .rdi) :
    (user x).gpr.get i = 7#64 :=
  (get_other rdi).trans ((get_other rsp).trans (Table.get_const _ _))

/-! ## A wrong value -/

/-- SETBE for SETB. -/
def zeroIsPower : List Byte := code.set 15 0x96#8

theorem zeroIsPower_shape : Shape zeroIsPower .rsi .rdx true :=
  ⟨rfl, decodes_of (by kernel_rfl), decodes_of (by kernel_rfl), decodes_of (by kernel_rfl),
    decodes_of (by kernel_rfl), decodes_of (by kernel_rfl), decodes_of (by kernel_rfl),
    decodes_of (by kernel_rfl)⟩

/-- This code is right for every argument but zero. -/
theorem zeroIsPower_value (x : U64) : value true x = value false x ↔ x ≠ 0#64 := by
  constructor
  · rintro same rfl
    exact absurd same (by decide)
  · intro nonzero
    have apart (y : U64) : (y - (x ^^^ y) == 0#64) = false := beq_eq_false_iff_ne.2 fun h => by
      have h := BitVec.sub_eq_iff_eq_add.1 h
      rw [BitVec.zero_add] at h
      have h := congrArg (· ^^^ y) h
      exact nonzero (by simpa [BitVec.xor_assoc] using h.symm)
    unfold value
    dsimp only
    rw [apart]
    rfl

theorem zeroIsPower_refused {b : EvidenceBundle} (claim : PowerOfTwoTyped b) :
    ¬ Candidate.Refines ⟨zeroIsPower, [.rsi, .rdi], fun _ => 7⟩ b "member.is_power_of_two" 1
      "bool" := by
  intro refines
  obtain ⟨ev, vb, v, found, valid, returned, r', _, claimed, actual⟩ :=
    claimed_and_actual zeroIsPower_shape (by decide) (by decide) refines 0
  obtain ⟨ev', vb', v', found', valid', returned', correct⟩ := claim 0
  cases found.symm.trans found'
  cases valid.symm.trans valid'
  cases returned.symm.trans returned'
  have zero : v.toBitVec = value false 0#64 :=
    congrArg UInt64.toBitVec (boolFor_unique correct (value_correct 0))
  have one : v.toBitVec = value true 0#64 :=
    claimed.result.symm.trans (by rw [actual]; exact left_result)
  exact (zeroIsPower_value 0#64).1 (one.symm.trans zero) rfl

/-! ## A broken calling convention -/

/-- `xor ecx, ecx` for `xor edx, edx`. The value is right, and the status is the caller's RDX. -/
def noStatus : List Byte := code.set 10 0xc9#8

theorem noStatus_shape : Shape noStatus .rsi .rcx false :=
  ⟨rfl, decodes_of (by kernel_rfl), decodes_of (by kernel_rfl), decodes_of (by kernel_rfl),
    decodes_of (by kernel_rfl), decodes_of (by kernel_rfl), decodes_of (by kernel_rfl),
    decodes_of (by kernel_rfl)⟩

theorem noStatus_refused (b : EvidenceBundle) (clobbers : List Gpr) :
    ¬ Candidate.Refines ⟨noStatus, clobbers, fun _ => 7⟩ b "member.is_power_of_two" 1 "bool" := by
  intro refines
  obtain ⟨_, _, _, _, _, _, r', _, claimed, actual⟩ :=
    claimed_and_actual noStatus_shape (by decide) (by decide) refines 0
  have caller : r'.gpr.get .rdx = 7#64 := by
    rw [actual]
    exact (left_other (by decide)).trans (user_other (by decide) (by decide))
  exact absurd (claimed.status.symm.trans caller) (by decide)

/-- RBX for RSI. The value and the status are right, and the caller's RBX is lost. -/
def losesRbx : List Byte := ((code.set 2 0x5f#8).set 6 0xdf#8).set 13 0xfb#8

theorem losesRbx_shape : Shape losesRbx .rbx .rdx false :=
  ⟨rfl, decodes_of (by kernel_rfl), decodes_of (by kernel_rfl), decodes_of (by kernel_rfl),
    decodes_of (by kernel_rfl), decodes_of (by kernel_rfl), decodes_of (by kernel_rfl),
    decodes_of (by kernel_rfl)⟩

theorem losesRbx_refused (b : EvidenceBundle) (clobbers : List Gpr) :
    ¬ Candidate.Refines ⟨losesRbx, clobbers, fun _ => 7⟩ b "member.is_power_of_two" 1 "bool" := by
  intro refines
  obtain ⟨_, _, _, _, _, _, r', _, claimed, actual⟩ :=
    claimed_and_actual losesRbx_shape (by decide) (by decide) refines 0
  have kept := claimed.kept .rbx fun h => by
    simp only [List.mem_cons, reduceCtorEq, false_or] at h
    exact absurd (refines.scratch _ h) (by decide)
  have caller := kept.trans (user_other (by decide) (by decide))
  have pred : r'.gpr.get .rbx = 0#64 + -1#64 := by
    rw [actual]
    exact (get_other (by decide)).trans ((get_other (by decide)).trans ((get_other (by decide)).trans
      ((get_other (by decide)).trans ((get_other (by decide)).trans get_same))))
  exact absurd (pred.symm.trans caller) (by decide)

end HirselMachine
