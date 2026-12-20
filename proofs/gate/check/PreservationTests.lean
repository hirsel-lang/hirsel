import Preservation

open Lean LeanExport Preservation

-- Independent tables from leanexport. All negative controls below operate
-- on decoded declarations, never on a checkout or generated proof source.
def replaceDecl (e : ExportedEnv) (d : ConstantInfo) : ExportedEnv :=
  { e with constMap := e.constMap.insert d.name d }

def runTests (args : List String) : IO Unit := do
  let [base, extended] := args | throw <| IO.userError "expected pinned and extended exports"
  let old ← readExport base
  let new ← readExport extended
  let axioms := [`propext, `Classical.choice, `Quot.sound]
  let bitmap := `CheckedIR.RequiredTyped
  let power := `CheckedIR.PowerOfTwoTyped
  let strong := `Preservation.stronger
  let check := fun n cert => compareClaims old new bitmap n cert axioms
  for n in [bitmap, power] do
    unless (← IO.ofExcept (compareClaims old new n n none axioms)) == "unchanged" do
      throw <| IO.userError s!"unrelated addition changed {n}"
  unless (← IO.ofExcept (check `Preservation.weakened none)) == "changed" do
    throw <| IO.userError "lost conjunct passed"
  let .defnInfo helper ← IO.ofExcept (get new `CheckedIR.Spec.minimumWords) | throw <| IO.userError "helper"
  let body := mkLambda `n .default (mkConst `Nat) (mkLambda `w .default (mkConst `Nat) (mkConst `True))
  let edited := replaceDecl new (.defnInfo { helper with value := body })
  unless (← IO.ofExcept (compareClaims old edited bitmap bitmap none axioms)) == "changed" do
    throw <| IO.userError "indirect edit passed"
  unless (← IO.ofExcept (compareClaims old edited power power none axioms)) == "unchanged" do
    throw <| IO.userError "unrelated helper edit"
  let .defnInfo evaluator ← IO.ofExcept (get new `CheckedIR.evalValid) | throw <| IO.userError "evalValid"
  let changed := replaceDecl new (.defnInfo { evaluator with value := mkConst `False })
  unless (← IO.ofExcept (compareClaims old changed bitmap bitmap (some new) axioms)) == "unknown" do
    throw <| IO.userError "changed evaluator"
  let claim ← IO.ofExcept (predicate new bitmap)
  let incompatible := replaceDecl new (.defnInfo { claim with type := mkConst `Nat })
  unless (← IO.ofExcept (compareClaims old incompatible bitmap bitmap none axioms)) == "unknown" do
    throw <| IO.userError "changed evidence type"
  let proof ← IO.ofExcept (check strong (some new))
  unless proof.startsWith "preserved Preservation.preserves " do throw <| IO.userError proof
  IO.println proof
  let .error "misbound new predicate" := check power (some new) | throw <| IO.userError "misbound strengthening"
  let .error "misbound old predicate" := compareClaims old new power strong (some new) axioms
    | throw <| IO.userError "wrong old predicate"
  if let .ok _ := certify old new new bitmap strong [`propext] then
    throw <| IO.userError "unapproved axioms"
  for n in [`Preservation.reversed, `Preservation.reflexive, `Preservation.proofEdit] do
    let .thmInfo th ← IO.ofExcept (get new n) | throw <| IO.userError "theorem"
    let cert := replaceDecl new (.thmInfo { th with name := `Preservation.preserves })
    let target := if n == `Preservation.reversed then `Preservation.weakened else strong
    let verdict := check target (some cert)
    if n == `Preservation.proofEdit then
      unless (← IO.ofExcept verdict) == proof do throw <| IO.userError "proof edit"
    else
      let .error "wrong implication direction or subjects" := verdict | throw <| IO.userError s!"accepted {n}"
  IO.println "PASS decoded claims and directed implication"

#eval runTests ["base", "fixture"]
