import CheckedIR.Model
import CheckedIR.Json

namespace CheckedIR
namespace Decode

private def evidenceTarget := "x86_64-unknown-linux-gnu"
private def evidenceAbi := "hirsel-x86-64-v1"

private def asObj : JsonVal → Except String (List (String × JsonVal))
  | .obj fs => .ok fs
  | _ => .error "expected JSON object"

private def asArr : JsonVal → Except String (List JsonVal)
  | .arr xs => .ok xs
  | _ => .error "expected JSON array"

private def asStr : JsonVal → Except String String
  | .str s => .ok s
  | _ => .error "expected JSON string"

private def asNat : JsonVal → Except String Nat
  | .nat n => .ok n
  | _ => .error "expected JSON natural number"

private def asUInt64 (v : JsonVal) : Except String UInt64 := do
  let n ← asNat v
  if n < 2 ^ 64 then .ok (UInt64.ofNat n)
  else .error "integer exceeds u64 range"

private def asBool : JsonVal → Except String Bool
  | .bool b => .ok b
  | _ => .error "expected JSON boolean"

private def req (fs : List (String × JsonVal)) (k : String) : Except String JsonVal :=
  match Json.field? fs k with
  | some v => .ok v
  | none => .error s!"missing required field `{k}`"

private def reqStr (fs : List (String × JsonVal)) (k : String) : Except String String :=
  req fs k >>= asStr

private def reqNat (fs : List (String × JsonVal)) (k : String) : Except String Nat :=
  req fs k >>= asNat

private def reqUInt64 (fs : List (String × JsonVal)) (k : String) : Except String UInt64 :=
  req fs k >>= asUInt64

private def reqBool (fs : List (String × JsonVal)) (k : String) : Except String Bool :=
  req fs k >>= asBool

private def reqOptNat (fs : List (String × JsonVal)) (k : String) : Except String (Option Nat) := do
  match ← req fs k with
  | .null => .ok none
  | .nat n => .ok (some n)
  | _ => .error s!"field `{k}` must be nat or null"

private def mapMList {α β : Type} (f : α → Except String β) : List α → Except String (List β)
  | [] => .ok []
  | x :: xs => do
    let y ← f x
    let ys ← mapMList f xs
    .ok (y :: ys)

private def decodeRange (v : JsonVal) : Except String Range := do
  let fs ← asObj v
  .ok { start := ← reqNat fs "start", len := ← reqNat fs "len" }

private def decodeIntTy (s : String) : Except String IntTy :=
  match s with
  | "u64" => .ok .u64
  | "u32" => .ok .u32
  | "u16" => .ok .u16
  | "u8" => .ok .u8
  | "i64" => .ok .i64
  | "i32" => .ok .i32
  | "i16" => .ok .i16
  | "i8" => .ok .i8
  | _ => .error s!"unknown integer type `{s}`"

private def decodeBinOp (s : String) : Except String BinaryOp :=
  match s with
  | "add" => .ok .add
  | "sub" => .ok .sub
  | "mul" => .ok .mul
  | "div" => .ok .div
  | "rem" => .ok .rem
  | "shl" => .ok .shl
  | "shr" => .ok .shr
  | "bit_and" => .ok .bitAnd
  | "bit_or" => .ok .bitOr
  | "bit_xor" => .ok .bitXor
  | "min" => .ok .min
  | "max" => .ok .max
  | _ => .error s!"unknown binary op `{s}`"

private def decodeCmpOp (s : String) : Except String CompareOp :=
  match s with
  | "eq" => .ok .eq
  | "ne" => .ok .ne
  | "lt" => .ok .lt
  | "le" => .ok .le
  | "gt" => .ok .gt
  | "ge" => .ok .ge
  | _ => .error s!"unknown compare op `{s}`"

private def decodeOrigin (v : JsonVal) : Except String Origin := do
  let fs ← asObj v
  .ok { site := ← reqNat fs "site", cleaning := ← reqBool fs "cleaning" }

private def decodeAddressBase (v : JsonVal) : Except String AddressBase := do
  let fs ← asObj v
  match ← reqStr fs "kind" with
  | "slot" => .ok (.slot (← reqNat fs "id"))
  | "value" => .ok (.value (← reqNat fs "id"))
  | "address" => .ok (.address (← reqNat fs "id"))
  | other => .error s!"unknown address base `{other}`"

private def decodeAddressRow (v : JsonVal) : Except String AddressRow := do
  let fs ← asObj v
  .ok { base := ← decodeAddressBase (← req fs "base"), steps := ← decodeRange (← req fs "steps") }

private def decodeStep (v : JsonVal) : Except String Step := do
  let fs ← asObj v
  match ← reqStr fs "kind" with
  | "field" => .ok (.field (← reqNat fs "value"))
  | "index" => .ok (.index (← reqNat fs "value"))
  | "element" => .ok (.element (← reqNat fs "value"))
  | "byte" => .ok (.byte (← reqNat fs "value"))
  | "deref" => .ok .deref
  | other => .error s!"unknown step `{other}`"

private def decodeCause (v : JsonVal) : Except String Cause := do
  let fs ← asObj v
  match ← reqStr fs "kind" with
  | "bounds" => .ok .bounds
  | "unwrap" => .ok (.unwrap (← reqOptNat fs "address"))
  | "fail" => .ok (.fail (← reqNat fs "address"))
  | "assert" =>
    .ok (.assert (← decodeCmpOp (← reqStr fs "op"))
      (← reqNat fs "text") (← reqNat fs "left") (← reqNat fs "right"))
  | "capacity" => .ok (.capacity (← reqNat fs "requested") (← reqNat fs "available"))
  | other => .error s!"unknown raise cause `{other}`"

private def decodeTerm (v : JsonVal) : Except String Terminator := do
  let fs ← asObj v
  match ← reqStr fs "kind" with
  | "jump" => .ok (.jump (← reqNat fs "edge"))
  | "branch" => .ok (.branch (← reqNat fs "condition") (← reqNat fs "yes") (← reqNat fs "no"))
  | "switch" =>
    .ok (.switch (← reqNat fs "value") (← decodeRange (← req fs "arms")) (← reqNat fs "otherwise"))
  | "raise" =>
    .ok (.raise (← decodeCause (← req fs "cause")) (← reqOptNat fs "cleanup"))
  | "return" => .ok (.ret (← decodeRange (← req fs "values")))
  | "propagate" => .ok .propagate
  | "unreachable" => .ok .unreachable
  | other => .error s!"unknown terminator `{other}`"

private def decodeBlock (v : JsonVal) : Except String Block := do
  let fs ← asObj v
  .ok {
    params := ← decodeRange (← req fs "params")
    insts := ← decodeRange (← req fs "insts")
    term := ← decodeTerm (← req fs "term")
  }

def decodeInst (v : JsonVal) : Except String Inst := do
  let fs ← asObj v
  match ← reqStr fs "kind" with
  | "const" => .ok (.const (← reqNat fs "result") (← reqUInt64 fs "bits"))
  | "binary" =>
    .ok (.binary (← decodeBinOp (← reqStr fs "op")) (← decodeIntTy (← reqStr fs "ty"))
      (← reqNat fs "result") (← reqNat fs "left") (← reqNat fs "right") (← reqOptNat fs "fail"))
  | "compare" =>
    .ok (.compare (← decodeCmpOp (← reqStr fs "op")) (← decodeIntTy (← reqStr fs "ty"))
      (← reqNat fs "result") (← reqNat fs "left") (← reqNat fs "right"))
  | "place" => .ok (.place (← reqNat fs "address") (← reqOptNat fs "fail"))
  | "read" => .ok (.read (← reqNat fs "result") (← reqNat fs "address"))
  | "locate" => .ok (.locate (← reqNat fs "result") (← reqNat fs "address"))
  | "store" => .ok (.store (← reqNat fs "address") (← reqNat fs "value"))
  | "drop" => .ok (.drop (← reqNat fs "address") (← reqOptNat fs "fail"))
  | "tick" => .ok (.tick (← reqOptNat fs "fail"))
  | "call" => .ok (.call (← reqNat fs "call"))
  | other => .error s!"unknown instruction `{other}`"

private def decodeCallee (v : JsonVal) : Except String Callee := do
  let fs ← asObj v
  match ← reqStr fs "kind" with
  | "direct" => .ok (.direct (← reqNat fs "id"))
  | "task_entry" => .ok (.taskEntry (← reqNat fs "id"))
  | "indirect" => .ok (.indirect (← reqNat fs "value"))
  | "closure" => .ok (.closure (← reqNat fs "address"))
  | "runtime" => .ok (.runtime (← decodeRange (← req fs "range")) (← reqStr fs "name"))
  | other => .error s!"unknown callee `{other}`"

private def decodeCallRow (v : JsonVal) : Except String CallRow := do
  let fs ← asObj v
  .ok {
    callee := ← decodeCallee (← req fs "callee")
    args := ← decodeRange (← req fs "args")
    results := ← decodeRange (← req fs "results")
    fail := ← reqOptNat fs "fail"
  }

private def decodeEdge (v : JsonVal) : Except String Edge := do
  let fs ← asObj v
  .ok { target := ← reqNat fs "target", args := ← decodeRange (← req fs "args") }

private def decodeArm (v : JsonVal) : Except String Arm := do
  let fs ← asObj v
  .ok { key := ← reqUInt64 fs "key", edge := ← reqNat fs "edge" }

private def decodeCallArg (v : JsonVal) : Except String CallArg := do
  let fs ← asObj v
  match ← reqStr fs "kind" with
  | "value" => .ok (.byValue (← reqNat fs "id"))
  | "address" => .ok (.byAddress (← reqNat fs "id"))
  | other => .error s!"unknown call arg `{other}`"

def decodeBody (v : JsonVal) : Except String Body := do
  let fs ← asObj v
  .ok {
    taskBase := ← reqUInt64 fs "task_base"
    values := ← reqNat fs "values"
    sites := ← mapMList asStr (← asArr (← req fs "sites"))
    origins := ← mapMList decodeOrigin (← asArr (← req fs "origins"))
    raises := ← mapMList asNat (← asArr (← req fs "raises"))
    addresses := ← mapMList decodeAddressRow (← asArr (← req fs "addresses"))
    steps := ← mapMList decodeStep (← asArr (← req fs "steps"))
    blocks := ← mapMList decodeBlock (← asArr (← req fs "blocks"))
    insts := ← mapMList decodeInst (← asArr (← req fs "insts"))
    calls := ← mapMList decodeCallRow (← asArr (← req fs "calls"))
    edges := ← mapMList decodeEdge (← asArr (← req fs "edges"))
    arms := ← mapMList decodeArm (← asArr (← req fs "arms"))
    pool := ← mapMList asNat (← asArr (← req fs "pool"))
    args := ← mapMList decodeCallArg (← asArr (← req fs "args"))
    spelling := ← reqStr fs "spelling"
  }

private def decodeTypeDesc (v : JsonVal) : Except String TypeDesc := do
  let fs ← asObj v
  match ← reqStr fs "kind" with
  | "int" =>
    .ok (.int (← reqStr fs "name") (← reqNat fs "width") (← reqBool fs "signed") (← reqNat fs "words"))
  | "bool" => .ok (.bool (← reqNat fs "words"))
  | "unit" => .ok (.unit (← reqNat fs "words"))
  | "other" => .ok (.other (← reqStr fs "name") (← reqNat fs "words"))
  | other => .error s!"unknown type kind `{other}`"

private def decodeParamSig (v : JsonVal) : Except String ParamSig := do
  let fs ← asObj v
  .ok {
    name := ← reqStr fs "name"
    ty := ← decodeTypeDesc (← req fs "type")
    mode := ← reqStr fs "mode"
    words := ← reqNat fs "words"
    byAddress := ← reqBool fs "by_address"
  }

private def decodeKnownConst (v : JsonVal) : Except String KnownConst := do
  let fs ← asObj v
  .ok { word := ← reqNat fs "word", bits := ← reqUInt64 fs "bits" }

private def decodeSignature (v : JsonVal) : Except String Signature := do
  let fs ← asObj v
  let resFs ← asObj (← req fs "result")
  .ok {
    params := ← mapMList decodeParamSig (← asArr (← req fs "params"))
    result := {
      ty := ← decodeTypeDesc (← req resFs "type")
      words := ← reqNat resFs "words"
      knownConstants := ← mapMList decodeKnownConst (← asArr (← req resFs "known_constants"))
    }
    waits := ← reqBool fs "waits"
    noalloc := ← reqBool fs "noalloc"
    entryParams := ← reqNat fs "entry_params"
  }

private def decodeFailRecord (v : JsonVal) : Except String FailRecord := do
  let fs ← asObj v
  .ok { insn := ← reqNat fs "insn", site := ← reqNat fs "site" }

private def decodeSection (v : JsonVal) : Except String MemberSection := do
  let fs ← asObj v
  let role ← reqStr fs "role"
  if role != "code" && role != "data" then throw s!"unknown member section role `{role}`"
  .ok {
    role := role
    align := ← reqNat fs "align"
    start := ← reqNat fs "start"
    len := ← reqNat fs "len"
    zero := ← reqNat fs "zero"
  }

private def decodeMember (v : JsonVal) : Except String Member := do
  let fs ← asObj v
  let refs ← asArr (← req fs "refs")
  if !refs.isEmpty then throw "member references are not modeled"
  .ok {
    origin := ← reqNat fs "origin"
    revision := ← reqNat fs "revision"
    codeBytes := ← reqNat fs "code_bytes"
    codeSha256 := ← reqStr fs "code_sha256"
    linkOffset := ← reqNat fs "link_offset"
    sections := ← mapMList decodeSection (← asArr (← req fs "sections"))
    refs := []
    entry := ← reqNat fs "entry"
    frame := ← reqNat fs "frame"
    status := ← reqNat fs "status"
    returns := ← mapMList asNat (← asArr (← req fs "returns"))
    calls := ← mapMList asNat (← asArr (← req fs "calls"))
    fails := ← mapMList decodeFailRecord (← asArr (← req fs "fails"))
  }

private def decodeDependencies (v : JsonVal) : Except String Dependencies := do
  let fs ← asObj v
  let direct ← asArr (← req fs "direct_callees")
  let runtime ← asArr (← req fs "runtime_callees")
  if !direct.isEmpty || !runtime.isEmpty then throw "call dependencies are not modeled"
  .ok ⟨[], []⟩

private def decodeDefinition (v : JsonVal) : Except String DefinitionEvidence := do
  let fs ← asObj v
  let defFs ← asObj (← req fs "definition")
  .ok {
    selector := ← reqStr fs "selector"
    functionId := ← reqNat fs "function_id"
    slot := ← reqNat fs "slot"
    unit := ← reqStr defFs "unit"
    name := ← reqStr defFs "name"
    package := ← reqStr fs "package"
    module := ← mapMList asStr (← asArr (← req fs "module"))
    specialized := ← reqBool fs "specialized"
    reused := ← reqBool fs "reused"
    bodySha256 := ← reqStr fs "body_sha256"
    member := ← decodeMember (← req fs "member")
    dependencies := ← decodeDependencies (← req fs "dependencies")
    signature := ← decodeSignature (← req fs "signature")
    body := ← decodeBody (← req fs "body")
  }

private def decodeBuild (v : JsonVal) : Except String BuildMeta := do
  let fs ← asObj v
  .ok {
    mode := ← reqStr fs "mode"
    relink := ← reqStr fs "relink"
    compiled := ← reqNat fs "compiled"
    reused := ← reqNat fs "reused"
    unitCount := ← reqNat fs "unit_count"
    sourcesSha256 := ← reqStr fs "sources_sha256"
    shellBytes := ← reqNat fs "shell_bytes"
    shellSha256 := ← reqStr fs "shell_sha256"
    shellDescriptorSha256 := ← reqStr fs "shell_descriptor_sha256"
    imageBytes := ← reqNat fs "image_bytes"
    imageSha256 := ← reqStr fs "image_sha256"
    textOffset := ← reqNat fs "text_offset"
    textBytes := ← reqNat fs "text_bytes"
    prefixBytes := ← reqNat fs "prefix_bytes"
  }

def decodeEvidence (raw : String) : Except String EvidenceBundle := do
  let root ← Json.parse raw
  let fs ← asObj root
  let fmt ← reqStr fs "format"
  if fmt != "hirsel.evidence.v2" then
    .error s!"unsupported evidence format `{fmt}`"
  let target ← reqStr fs "target"
  if target != evidenceTarget then
    .error s!"unsupported evidence target `{target}`"
  let abi ← reqStr fs "abi"
  if abi != evidenceAbi then
    .error s!"unsupported evidence ABI `{abi}`"
  let backend ← reqStr fs "backend"
  if backend != "direct" then
    .error s!"unsupported backend `{backend}`"
  let defs ← mapMList decodeDefinition (← asArr (← req fs "definitions"))
  .ok {
    format := fmt
    request := ← reqNat fs "request"
    target := target
    abi := abi
    backend := backend
    memberSchema := ← reqNat fs "member_schema"
    build := ← decodeBuild (← req fs "build")
    definitions := defs
  }

def findDefinition (bundle : EvidenceBundle) (selector : String) : Except String DefinitionEvidence :=
  match bundle.definitions.filter (fun d => d.selector == selector) with
  | [d] =>
    if s!"{d.unit}.{d.name}" == selector then .ok d
    else .error s!"definition `{d.unit}.{d.name}` disagrees with selector `{selector}`"
  | [] => .error s!"missing evidence definition `{selector}`"
  | _ => .error s!"duplicate evidence definition `{selector}`"

end Decode
end CheckedIR
