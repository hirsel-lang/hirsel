import HirselMachine.Projection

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

theorem evalValid_placeless (vb : ValidScalarBody) (whole : vb.extra = 0)
    (args : List UInt64) (fuel : Nat) (enough : vb.entryRank + 1 ≤ fuel) :
    evalValid vb args = evalBody (placeless vb.body) fuel args := by
  rw [evalValid_eq_fuel vb args fuel enough, whole, evalBody_placeless]

/-- Two validated register-only bodies with the same projection have the same outcome, including
the kind of any failure, even when their certified fuel bounds differ. -/
theorem evalValid_of_placeless_eq {a b : ValidScalarBody} (same : placeless a.body = placeless b.body)
    (ha : a.extra = 0) (hb : b.extra = 0) (args : List UInt64) :
    evalValid a args = evalValid b args := by
  let fuel := max (a.entryRank + 1) (b.entryRank + 1)
  rw [evalValid_placeless a ha args fuel (Nat.le_max_left _ _),
    evalValid_placeless b hb args fuel (Nat.le_max_right _ _), same]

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
  obtain ⟨machine, ev, found, _, _, same, vb, valid, body, whole⟩ := fits_checked holds
  refine ⟨machine, bytes, clobbers, steps, registers, scratch, fun args count => ?_⟩
  obtain ⟨r, value, runs⟩ := returns args count
  refine ⟨ev, vb, r, found, valid, ?_, runs⟩
  rw [evalValid_placeless vb whole args _ (Nat.le_max_left _ fuel), body, same]
  exact evalBody_returned (Nat.le_max_right _ _) value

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
