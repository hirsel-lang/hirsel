import Lean
import CheckedIR.Model
import CheckedIR.Decode

namespace CheckedIR
namespace ImportEvidence

open Lean Elab Command

deriving instance ToExpr for Range
deriving instance ToExpr for IntTy
deriving instance ToExpr for BinaryOp
deriving instance ToExpr for CompareOp
deriving instance ToExpr for AddressBase
deriving instance ToExpr for Step
deriving instance ToExpr for AddressRow
deriving instance ToExpr for Callee
deriving instance ToExpr for CallArg
deriving instance ToExpr for CallRow
deriving instance ToExpr for Inst
deriving instance ToExpr for Edge
deriving instance ToExpr for Arm
deriving instance ToExpr for Cause
deriving instance ToExpr for Terminator
deriving instance ToExpr for Block
deriving instance ToExpr for Origin
deriving instance ToExpr for Body
deriving instance ToExpr for TypeDesc
deriving instance ToExpr for ParamSig
deriving instance ToExpr for KnownConst
deriving instance ToExpr for ResultSig
deriving instance ToExpr for Signature
deriving instance ToExpr for BuildMeta
deriving instance ToExpr for FailRecord
deriving instance ToExpr for MemberSection
deriving instance ToExpr for MemberRef
deriving instance ToExpr for Member
deriving instance ToExpr for DirectCallee
deriving instance ToExpr for Dependencies
deriving instance ToExpr for DefinitionEvidence
deriving instance ToExpr for EvidenceBundle

def addDef (declName : Name) (ty val : Expr) : CommandElabM Unit := do
  liftTermElabM do
    let decl := Declaration.defnDecl {
      name := declName
      levelParams := []
      type := ty
      value := val
      hints := ReducibilityHints.abbrev
      safety := DefinitionSafety.safe
    }
    addAndCompile decl
    enableRealizationsForConst declName

elab "load_checked_evidence " path:str img:str src:str shl:str : command => do
  let fileName := (← getFileName)
  let baseDir := System.FilePath.parent fileName |>.getD "."
  let fullPath := baseDir / path.getString
  let raw ← IO.FS.readFile fullPath
  let bundle ←
    match Decode.decodeEvidence raw with
    | .ok b => pure b
    | .error e => throwError "failed to decode evidence JSON `{fullPath}`: {e}"
  let wantImg := img.getString
  let wantSrc := src.getString
  let wantShl := shl.getString
  if bundle.format != "hirsel.evidence.v2" then
    throwError "unexpected evidence format `{bundle.format}`"
  if bundle.backend != "direct" then
    throwError "unexpected evidence backend `{bundle.backend}`"
  if bundle.build.mode != "standalone" then
    throwError "unexpected build mode `{bundle.build.mode}`"
  if bundle.build.imageSha256 != wantImg then
    throwError "evidence image_sha256 `{bundle.build.imageSha256}` != expected `{wantImg}`"
  if bundle.build.sourcesSha256 != wantSrc then
    throwError "evidence sources_sha256 `{bundle.build.sourcesSha256}` != expected `{wantSrc}`"
  if bundle.build.shellSha256 != wantShl then
    throwError "evidence shell_sha256 `{bundle.build.shellSha256}` != expected `{wantShl}`"
  let ns ← getCurrNamespace
  addDef (ns ++ `bundle) (mkConst ``EvidenceBundle) (toExpr bundle)
  addDef (ns ++ `expectedImageSha256) (mkConst ``String) (toExpr wantImg)
  addDef (ns ++ `expectedSourcesSha256) (mkConst ``String) (toExpr wantSrc)
  addDef (ns ++ `expectedShellSha256) (mkConst ``String) (toExpr wantShl)

end ImportEvidence
end CheckedIR
