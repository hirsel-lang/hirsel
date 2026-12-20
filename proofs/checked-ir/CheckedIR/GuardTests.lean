import CheckedIR.PowerOfTwoWitness

/- The compiler's own guarded subtraction supplies both paths. Transform only
   the decoded body for these tests. No modified body is passed to the proof
   exporter as evidence for the installed image. -/
namespace CheckedIR.GuardTests

inductive Variant where
  | original | omitted | reversed | boundary | equivalent

private def generate (v : Variant) : Except String ValidScalarBody := do
  let sel := "member.is_power_of_two"
  let ev ← Decode.findDefinition EvidenceData.bundle sel
  let b := ev.body
  let first :: rest := b.blocks | throw "missing entry"
  let .branch flag yes no := first.term | throw "missing nonzero guard"
  let .const zeroId 0 :: .compare .ne .u64 dst x rhs :: tail := b.insts
    | throw "unexpected guard operands"
  unless dst == flag && rhs == zeroId do throw "guard does not control the entry branch"
  let term := match v with
    | .omitted => Terminator.jump yes
    | .reversed => Terminator.branch flag no yes
    | _ => first.term
  let (op, limit) : CompareOp × UInt64 := match v with
    | .boundary => (.gt, 1)
    | .equivalent => (.gt, 0)
    | _ => (.ne, 0)
  let changed := { b with
    blocks := { first with term } :: rest
    insts := .const zeroId limit :: .compare op .u64 dst x rhs :: tail }
  validateDefinition { ev with body := changed } sel ["u64"] "bool"

private def observe (v : Variant) (x : UInt64) : Option (Outcome × Bool) :=
  match generate v with
  | .error _ => none
  | .ok vb => some (evalValid vb [x], PowerOfTwoWitness.isCounterexample vb x)

-- Invalid or unreachable fixtures cannot satisfy a witness by failing validation.
theorem guarded :
    observe .original 0 = some (.returned [0], false) ∧
    observe .original 1 = some (.returned [1], false) ∧
    observe .original 3 = some (.returned [0], false) := by decide +kernel

theorem omitted :
    observe .omitted 0 = some (.failed .overflow, true) ∧
    observe .omitted 1 = some (.returned [1], false) := by decide +kernel

theorem reversed :
    observe .reversed 0 = some (.failed .overflow, true) ∧
    observe .reversed 1 = some (.returned [0], true) := by decide +kernel

theorem boundary :
    observe .boundary 0 = some (.returned [0], false) ∧
    observe .boundary 1 = some (.returned [0], true) ∧
    observe .boundary 2 = some (.returned [1], false) := by decide +kernel

theorem equivalent :
    observe .equivalent 0 = some (.returned [0], false) ∧
    observe .equivalent 1 = some (.returned [1], false) ∧
    observe .equivalent 3 = some (.returned [0], false) ∧
    observe .equivalent 9223372036854775808 = some (.returned [1], false) := by decide +kernel

end CheckedIR.GuardTests
