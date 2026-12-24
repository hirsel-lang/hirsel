import CheckedIR.ImportEvidence
import HirselMachine.Admission

/-! `load_subject name "evidence.json" "module.function"` defines `name` as what that function
computes, from the evidence in its draft. -/

namespace HirselMachine
open Lean Elab Command CheckedIR

elab "load_subject " name:ident path:str selector:str : command => do
  let file := (System.FilePath.parent (← getFileName)).getD "." / path.getString
  let raw ← IO.FS.readFile file
  match Decode.decodeEvidence raw >>= (Decode.findDefinition · selector.getString) with
  | .error e => throwError "{file}: {e}"
  | .ok ev =>
    ImportEvidence.addDef ((← getCurrNamespace) ++ name.getId) (mkConst ``Body)
      (toExpr (placeless ev.body))

end HirselMachine
