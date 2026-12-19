import CheckedIR.Model
import CheckedIR.Decode
import CheckedIR.Validate
import CheckedIR.Eval

namespace CheckedIR
namespace ValidatorTests

private def baseBody : Body :=
  { taskBase := 0
    values := 2
    sites := []
    origins := []
    raises := [0]
    addresses := []
    steps := []
    blocks := [{ params := { start := 0, len := 1 }, insts := { start := 0, len := 0 }, term := .ret { start := 0, len := 1 } }]
    insts := []
    calls := []
    args := []
    edges := []
    arms := []
    pool := [0]
    spelling := "" }

private def malformedBranchBody : Body :=
  { baseBody with
    raises := [0, 0]
    blocks :=
      [ { params := { start := 0, len := 1 }, insts := { start := 0, len := 0 }, term := .jump 0 }
      , { params := { start := 0, len := 0 }, insts := { start := 0, len := 0 }, term := .ret { start := 0, len := 1 } } ]
    edges := [{ target := 1, args := { start := 0, len := 1 } }] }

private def cyclicBody : Body :=
  { baseBody with
    raises := [0, 0]
    blocks :=
      [ { params := { start := 0, len := 1 }, insts := { start := 0, len := 0 }, term := .jump 0 }
      , { params := { start := 0, len := 1 }, insts := { start := 0, len := 0 }, term := .jump 1 } ]
    edges :=
      [ { target := 1, args := { start := 0, len := 1 } }
      , { target := 0, args := { start := 0, len := 1 } } ] }

private def unknownRuntimeBody : Body :=
  { baseBody with
    values := 3
    origins := [{ site := 0, cleaning := false }]
    raises := [0, 0]
    blocks :=
      [ { params := { start := 0, len := 1 }, insts := { start := 0, len := 1 }, term := .ret { start := 1, len := 1 } }
      , { params := { start := 0, len := 0 }, insts := { start := 1, len := 0 }, term := .propagate } ]
    insts := [.call 0]
    calls := [{ callee := .runtime { start := 0, len := 7 } "mystery", args := { start := 0, len := 1 }, results := { start := 1, len := 1 }, fail := some 1 }]
    args := [.byValue 0]
    pool := [0, 1]
    spelling := "mystery" }

private def addressOpBody : Body :=
  { baseBody with
    origins := [{ site := 0, cleaning := false }]
    blocks := [{ params := { start := 0, len := 1 }, insts := { start := 0, len := 1 }, term := .ret { start := 0, len := 1 } }]
    insts := [.read 1 0] }

private def cleanupRaiseBody : Body :=
  { baseBody with
    raises := [0, 0]
    blocks :=
      [ { params := { start := 0, len := 1 }, insts := { start := 0, len := 0 }, term := .raise .bounds (some 1) }
      , { params := { start := 0, len := 0 }, insts := { start := 0, len := 0 }, term := .propagate } ] }

private def signedOpBody : Body :=
  { baseBody with
    values := 3
    origins := [{ site := 0, cleaning := false }]
    raises := [0, 0]
    blocks :=
      [ { params := { start := 0, len := 1 }, insts := { start := 0, len := 1 }, term := .ret { start := 1, len := 1 } }
      , { params := { start := 0, len := 0 }, insts := { start := 1, len := 0 }, term := .propagate } ]
    insts := [.binary .add .i64 1 0 0 (some 1)]
    pool := [0, 1] }

private def validNarrowBody : Body :=
  { taskBase := 0
    values := 3
    sites := []
    origins := [{ site := 0, cleaning := false }, { site := 0, cleaning := false }]
    raises := [0, 0]
    addresses := []
    steps := []
    blocks :=
      [ { params := { start := 0, len := 1 }, insts := { start := 0, len := 2 }, term := .ret { start := 1, len := 1 } }
      , { params := { start := 0, len := 0 }, insts := { start := 2, len := 0 }, term := .propagate } ]
    insts := [.const 1 255, .call 0]
    calls := [{ callee := .runtime { start := 0, len := 6 } "narrow", args := { start := 0, len := 2 }, results := { start := 1, len := 1 }, fail := some 1 }]
    args := [.byValue 0, .byValue 1]
    edges := []
    arms := []
    pool := [0, 2]
    spelling := "narrow" }

private def isErr {α : Type} : Except String α → Bool
  | .error _ => true
  | .ok _ => false

theorem rejects_malformed_branch_args :
    isErr (validateScalarBody malformedBranchBody) = true := by
  decide

theorem rejects_control_flow_cycle :
    isErr (validateScalarBody cyclicBody) = true := by
  decide

theorem rejects_unknown_runtime_call :
    isErr (validateScalarBody unknownRuntimeBody) = true := by
  decide

theorem rejects_address_op :
    isErr (validateScalarBody addressOpBody) = true := by
  decide

theorem rejects_cleanup_raise :
    isErr (validateScalarBody cleanupRaiseBody) = true := by
  decide

theorem rejects_signed_binary :
    isErr (validateScalarBody signedOpBody) = true := by
  decide

private def sampleDef : DefinitionEvidence :=
  { selector := "liveness.tail_mask"
    functionId := 0
    slot := 0
    unit := "liveness"
    name := "tail_mask"
    package := "hirsel-compiler"
    module := ["liveness"]
    specialized := false
    reused := false
    signature :=
      { params := [{ name := "n", mode := "plain", ty := .int "u64" 64 false 1, words := 1, byAddress := false }]
        result := { ty := .int "u64" 64 false 1, words := 1, knownConstants := [] }
        waits := false
        noalloc := false
        entryParams := 1 }
    bodySha256 := ""
    member :=
      { origin := 0, revision := 0, codeBytes := 0, codeSha256 := "", linkOffset := 0, sections := []
        refs := [], entry := 0, frame := 0, status := 0, returns := [], calls := [], fails := [] }
    dependencies := ⟨[], []⟩
    body := baseBody }

theorem rejects_mismatched_definition :
    isErr (validateDefinition sampleDef "liveness.words_for" ["u64"] "u64") = true := by
  decide

theorem rejects_mismatched_param_type :
    isErr (validateDefinition { sampleDef with selector := "liveness.words_for", name := "words_for" }
      "liveness.words_for" ["u32"] "u64") = true := by
  decide

theorem rejects_unknown_op_decode :
    isErr (Decode.decodeInst (.obj [("kind", .str "bogus")])) = true := by
  decide

private def checkNarrow : Bool :=
  match validateScalarBody validNarrowBody with
  | .ok vb =>
    evalValid vb [255] == .returned [255] &&
    evalValid vb [256] == .failed .overflow
  | .error _ => false

theorem narrow_in_range_and_overflow : checkNarrow = true := by
  decide

end ValidatorTests
end CheckedIR
