import HirselMachine.Admission

/-! How to prove `Implements`: evaluate the subject alone, and run the code. -/

namespace HirselMachine
open X86 X86.User CheckedIR

private theorem stepInsts_placeless (b : Body) (frame : List UInt64) (insts : List Inst) :
    ∀ env, stepInsts (placeless b) frame env insts = stepInsts b frame env insts := by
  induction insts with
  | nil => intro _; rfl
  | cons inst rest ih =>
    intro env
    have same : stepInst (placeless b) frame env inst = stepInst b frame env inst := rfl
    simp only [stepInsts, same, ih]

private theorem evalBlock_placeless (b : Body) (frame : List UInt64) :
    ∀ fuel block env pending,
      evalBlock (placeless b) frame fuel block env pending =
        evalBlock b frame fuel block env pending := by
  intro fuel
  induction fuel with
  | zero => intro _ _ _; rfl
  | succ fuel ih =>
    intro block env pending
    have edge env id : takeEdge (placeless b) env id = takeEdge b env id := rfl
    simp only [evalBlock, stepInsts_placeless, ih, edge]
    rfl

/-- Places in a source file change nothing that a body computes. -/
theorem evalBody_placeless (b : Body) (fuel : Nat) (args : List UInt64) :
    evalBody (placeless b) fuel args = evalBody b fuel args := by
  simp only [evalBody, evalBlock_placeless, ite_true]
  rfl

private theorem evalBody_returned {b : Body} {less more : Nat} {args values : List UInt64}
    (le : less ≤ more) (h : evalBody b less args = .returned values) :
    evalBody b more args = .returned values := by
  unfold evalBody at h ⊢
  split at h
  · cases h
  simp only [ite_true] at h ⊢
  split at h
  · cases h
  rename_i env found
  rw [evalBlock_fuel_mono _ _ _ _ _ _ _ le (by rw [h]; exact fun e => by cases e), h]

/-- For all arguments, `subject` returns a value, and from every entry the code returns that
value. The code may then stand for each definition that computes as `subject` does. -/
theorem implements_of {subject : Body} {selector : String} {arity : Nat} {result : String}
    {code : List Nat} (fuel : Nat) (clobbers : List Gpr) (steps : List UInt64 → Nat)
    (bytes : ∀ n ∈ code, n < 256) (registers : arity ≤ argumentRegs.length)
    (scratch : ∀ g ∈ clobbers, g ∈ scratchRegs)
    (returns : ∀ args : List UInt64, args.length = arity → ∃ r,
      evalBody subject fuel args = .returned [r] ∧
      ∀ (M : Host) (base sp back : U64) (regs : Regs) (m : Contents),
        Entry M (code.map (BitVec.ofNat 8)) base sp back args regs m →
        Exec M (steps args) (Returned sp back r.toBitVec clobbers regs m) regs m) :
    Implements subject selector (.words arity) result code := by
  intro b holds
  unfold fits at holds
  obtain ⟨machine, holds⟩ := Bool.and_eq_true_iff.1 holds
  refine ⟨eq_of_beq machine, bytes, clobbers, steps, registers, scratch, fun args count => ?_⟩
  obtain ⟨r, value, runs⟩ := returns args count
  split at holds
  · cases holds
  rename_i ev found
  dsimp only at holds
  split at holds
  · cases holds
  rename_i vb valid
  obtain ⟨same, whole⟩ := of_decide_eq_true holds
  refine ⟨ev, vb, r, found, valid, ?_, runs⟩
  rw [← same, evalBody_placeless] at value
  rcases Nat.le_total fuel (vb.entryRank + 1) with le | le
  · unfold evalValid
    rw [whole]
    exact evalBody_returned le value
  · rw [evalValid_eq_fuel vb args fuel le, whole, value]

/-- Where a definition fails can't matter to `Admits`, because one that fails has no `Admits`. -/
theorem failing_refused {b : EvidenceBundle} {selector : String} {arity : Nat} {result : String}
    {code : List Nat} {ev : DefinitionEvidence} {vb : ValidScalarBody} {args : List UInt64}
    {kind : FailKind} (found : Decode.findDefinition b selector = .ok ev)
    (valid : validateDefinition ev selector (List.replicate arity "u64") result = .ok vb)
    (count : args.length = arity) (fails : evalValid vb args = .failed kind) :
    ¬ Admits b selector (.words arity) result code := by
  rintro ⟨_, _, _, _, c⟩
  obtain ⟨ev', vb', r, found', valid', returned, _⟩ := c.returns args count
  cases found.symm.trans found'
  cases valid.symm.trans valid'
  cases fails.symm.trans returned

end HirselMachine
