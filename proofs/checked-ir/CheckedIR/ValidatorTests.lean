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

private def shiftBody (op : BinaryOp) (ty : IntTy) (bits : UInt64) (amount : Nat := 1) : Body :=
  { baseBody with
    values := 3
    origins := [{ site := 0, cleaning := false }, { site := 0, cleaning := false }]
    blocks := [{ params := ⟨0, 1⟩, insts := ⟨0, 2⟩, term := .ret ⟨1, 1⟩ }]
    insts := [.const 1 bits, .binary op ty 2 0 amount none]
    pool := [0, 2] }

private def shiftReturns (op : BinaryOp) (ty : IntTy) (bits arg result : UInt64) : Bool :=
  match validateScalarBody (shiftBody op ty bits) with
  | .ok vb => evalValid vb [arg] == .returned [result]
  | .error _ => false

theorem literal_shifts_at_last_bit :
    shiftReturns .shl .u64 63 1 9223372036854775808 &&
    shiftReturns .shr .u64 63 9223372036854775808 1 &&
    shiftReturns .shl .u8 7 3 128 && shiftReturns .shr .u8 7 128 1 := by decide

private def rejectsShift (op : BinaryOp) (ty : IntTy) (bits : UInt64) : Bool :=
  isErr (validateScalarBody (shiftBody op ty bits)) &&
    match evalUnsignedBinary op ty 1 bits none with
    | .error none => true
    | _ => false

theorem refuses_oversized_shifts_without_failure_edges :
    [BinaryOp.shl, .shr].all (fun op =>
      rejectsShift op .u64 64 && rejectsShift op .u64 65 &&
      rejectsShift op .u8 8 && rejectsShift op .u8 9) := by decide

theorem refuses_variable_shifts_without_failure_edges :
    [BinaryOp.shl, .shr].all (fun op =>
      isErr (validateScalarBody (shiftBody op .u64 6 0))) := by decide

theorem refuses_shift_entered_after_literal :
    isErr (validateScalarBody { shiftBody .shr .u64 6 with
      blocks := [{ params := ⟨0, 1⟩, insts := ⟨1, 1⟩, term := .ret ⟨1, 1⟩ }] }) := by decide

theorem refuses_overlapping_entry_at_shift :
    isErr (validateScalarBody { shiftBody .shr .u64 6 with
      raises := [0, 0]
      blocks := [{ params := ⟨0, 1⟩, insts := ⟨1, 1⟩, term := .ret ⟨1, 1⟩ },
                 { params := ⟨0, 1⟩, insts := ⟨0, 2⟩, term := .ret ⟨1, 1⟩ }] }) := by decide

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

theorem rejects_missing_origin :
    isErr (validateScalarBody { validNarrowBody with origins := [{ site := 0, cleaning := false }] }) =
      true := by
  decide

/-- The shape the compiler emits for `f(a, b, c, d, e, x, y, z) = y`: five register
parameters, the frame pointer as sixth entry parameter (value 5), and a placed
read of frame field 1. -/
private def frameBody (field : Nat) (base : AddressBase) : Body :=
  { taskBase := 0
    values := 7
    sites := []
    origins := [{ site := 0, cleaning := false }, { site := 0, cleaning := false }]
    raises := [0]
    addresses := [{ base := base, steps := { start := 0, len := 1 } }]
    steps := [.field field]
    blocks := [{ params := { start := 0, len := 6 }, insts := { start := 0, len := 2 }, term := .ret { start := 6, len := 1 } }]
    insts := [.place 0 none, .read 6 0]
    calls := []
    args := []
    edges := []
    arms := []
    pool := [0, 1, 2, 3, 4, 5, 6]
    spelling := "" }

private def readsFrame : Bool :=
  match validateScalarBody (frameBody 1 (.value 5)) 3 with
  | .ok vb =>
    evalValid vb [10, 11, 12, 13, 14, 15, 16, 17] == .returned [16] &&
    evalValid vb [10, 11, 12, 13, 14, 15, 16] == .unsupported "entry argument count mismatch"
  | .error _ => false

theorem frame_field_reads_its_argument : readsFrame = true := by
  decide

theorem rejects_field_beyond_frame :
    isErr (validateScalarBody (frameBody 3 (.value 5)) 3) = true := by
  decide

theorem rejects_read_from_register_param :
    isErr (validateScalarBody (frameBody 1 (.value 4)) 3) = true := by
  decide

theorem rejects_frame_without_extra_args :
    isErr (validateScalarBody (frameBody 1 (.value 5))) = true := by
  decide

theorem rejects_too_many_extra_args :
    isErr (validateScalarBody (frameBody 1 (.value 5)) (maxExtraArgs + 1)) = true := by
  decide

theorem rejects_placed_frame_fail_edge :
    isErr (validateScalarBody { frameBody 1 (.value 5) with insts := [.place 0 (some 0), .read 6 0] } 3) = true := by
  decide

/-- The frame pointer has no value: arithmetic on it cannot be given a meaning. -/
private def pointerArithmetic : Bool :=
  match validateScalarBody { frameBody 1 (.value 5) with
      insts := [.place 0 none, .binary .bitXor .u64 6 5 5 none] } 3 with
  | .ok vb => evalValid vb [10, 11, 12, 13, 14, 15, 16, 17] == .unsupported "undefined binary operand"
  | .error _ => false

theorem frame_pointer_value_is_unsupported : pointerArithmetic = true := by
  decide

end ValidatorTests
end CheckedIR
