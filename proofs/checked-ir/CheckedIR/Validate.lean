import CheckedIR.Model

namespace CheckedIR

def sliceList {α : Type} (xs : List α) (r : Range) : List α :=
  (xs.drop r.start).take r.len

def inRange (r : Range) (limit : Nat) : Bool :=
  decide (r.start + r.len ≤ limit)

def sliceStr (s : String) (r : Range) : String :=
  String.ofList (sliceList s.toList r)

/-- The compiler passes at most six scalar entry parameters. A function with more keeps the
first five in registers and receives the rest as fields of a read-only frame whose
address is its sixth entry parameter. -/
def registerParams : Nat := 6

/-- The most frame-passed arguments the scalar fragment admits. -/
def maxExtraArgs : Nat := 16

/-- The value id of the extra-argument frame pointer, the last of six entry parameters. -/
def framePointer (b : Body) : Option Nat :=
  match b.blocks[0]? with
  | some entry => if entry.params.len = registerParams then b.pool[entry.params.start + 5]? else none
  | none => none

/-- `some k` when address row `a` is field `k` of the extra-argument frame. -/
def frameField (b : Body) (a : Nat) : Option Nat :=
  match b.addresses[a]?, framePointer b with
  | some row, some fp =>
    match row.base, sliceList b.steps row.steps with
    | .value v, [.field k] => if v = fp then some k else none
    | _, _ => none
  | _, _ => none

def instFailTarget (b : Body) : Inst → Option Nat
  | .binary _ _ _ _ _ f => f
  | .place _ f => f
  | .drop _ f => f
  | .tick f => f
  | .call cid =>
    match b.calls[cid]? with
    | some row => row.fail
    | none => none
  | _ => none

def termTargets (b : Body) : Terminator → List Nat
  | .jump eid =>
    match b.edges[eid]? with
    | some e => [e.target]
    | none => []
  | .branch _ y n =>
    let ys := match b.edges[y]? with | some e => [e.target] | none => []
    let ns := match b.edges[n]? with | some e => [e.target] | none => []
    ys ++ ns
  | .switch _ ar ow =>
    let armTargets := (sliceList b.arms ar).flatMap fun arm =>
      match b.edges[arm.edge]? with
      | some e => [e.target]
      | none => []
    let owTarget := match b.edges[ow]? with | some e => [e.target] | none => []
    armTargets ++ owTarget
  | .raise _ (some cl) => [cl]
  | _ => []

def succsOfBlock (b : Body) (blk : Block) : List Nat :=
  let instSuccs := (sliceList b.insts blk.insts).flatMap fun inst =>
    match instFailTarget b inst with
    | some t => [t]
    | none => []
  instSuccs ++ termTargets b blk.term

private def relaxOnce (b : Body) (ranks : List Nat) : List Nat :=
  b.blocks.zipIdx.map fun (blk, i) =>
    (succsOfBlock b blk).foldl (fun acc s => max acc (ranks.getD s 0 + 1)) (ranks.getD i 0)

private def relaxLoop (b : Body) : Nat → List Nat → List Nat
  | 0, ranks => ranks
  | n + 1, ranks => relaxLoop b n (relaxOnce b ranks)

def computeRanks (b : Body) : List Nat :=
  relaxLoop b b.blocks.length (List.replicate b.blocks.length 0)

def checkRanks (b : Body) (ranks : List Nat) : Bool :=
  ranks.length == b.blocks.length &&
  b.blocks.zipIdx.all fun (blk, i) =>
    (succsOfBlock b blk).all fun s =>
      decide (s < b.blocks.length ∧ ranks.getD s 0 < ranks.getD i 0)

structure ValidScalarBody where
  body : Body
  /-- How many arguments arrive as fields of the extra-argument frame (0 for none). -/
  extra : Nat
  ranks : List Nat
  h_ranks : checkRanks body ranks = true

def ValidScalarBody.entryRank (vb : ValidScalarBody) : Nat :=
  vb.ranks.getD 0 0

private def checkCallRow (b : Body) (row : CallRow) : Except String Unit := do
  if !inRange row.args b.args.length then
    throw "call args range out of bounds"
  if !inRange row.results b.pool.length then
    throw "call results range out of bounds"
  match row.callee with
  | .runtime r name =>
    if !inRange r b.spelling.length then
      throw "runtime spelling range out of bounds"
    if sliceStr b.spelling r != name then
      throw s!"runtime spelling mismatch for `{name}`"
    if name != "narrow" then
      throw s!"unsupported runtime call `{name}`"
    if row.args.len != 2 || row.results.len != 1 then
      throw "narrow call expects 2 arguments and 1 result"
    match row.fail with
    | some fb =>
      if fb ≥ b.blocks.length then
        throw "narrow fail block out of bounds"
    | none => throw "narrow call requires explicit failure edge"
  | .direct _ => throw "unsupported direct call in scalar IR fragment"
  | .taskEntry _ => throw "unsupported task entry call in scalar IR fragment"
  | .indirect _ => throw "unsupported indirect call in scalar IR fragment"
  | .closure _ => throw "unsupported closure call in scalar IR fragment"

private def checkFrameAddress (b : Body) (extra a : Nat) : Except String Unit :=
  if extra = 0 then
    throw "address and memory operations are outside scalar IR fragment"
  else
    match frameField b a with
    | some k => if k < extra then pure () else throw "extra-argument field beyond the frame"
    | none => throw "address is not a fixed field of the extra-argument frame"

-- A block must execute the defining constant immediately before the shift.
-- In particular, a second block must not enter the same slice at the shift.
private def literalShift (b : Body) (i amount width : Nat) : Bool :=
  match i, b.insts[i - 1]? with
  | _ + 1, some (.const r bits) =>
    r == amount && bits.toNat < width &&
    b.blocks.any (fun blk => blk.insts.start < i && i < blk.insts.start + blk.insts.len) &&
    !b.blocks.any (fun blk => blk.insts.start == i && blk.insts.len != 0)
  | _, _ => false

private def checkInst (b : Body) (extra i : Nat) (inst : Inst) : Except String Unit := do
  match inst with
  | .const r _ =>
    if r ≥ b.values then throw "const result out of bounds"
  | .binary op ty r l x f =>
    if ty.isSigned then throw "signed binary op outside unsigned scalar fragment"
    if r ≥ b.values || l ≥ b.values || x ≥ b.values then
      throw "binary operand out of bounds"
    match op with
    | .bitAnd | .bitOr | .bitXor =>
      if f.isSome then throw "bitwise op must not carry failure edge"
    | .add | .sub | .mul | .div | .rem | .shl | .shr =>
      match f with
      | some fb =>
        if fb ≥ b.blocks.length then throw "binary fail block out of bounds"
      | none =>
        unless (op == .shl || op == .shr) && literalShift b i x ty.width do
          throw "checked unsigned arithmetic requires failure edge"
    | .min | .max => throw "unsupported min/max op in scalar fragment"
  | .compare _ ty r l x =>
    if ty.isSigned then throw "signed compare outside unsigned scalar fragment"
    if r ≥ b.values || l ≥ b.values || x ≥ b.values then
      throw "compare operand out of bounds"
  | .call cid =>
    if cid ≥ b.calls.length then throw "call index out of bounds"
  | .place a none => checkFrameAddress b extra a
  | .read r a =>
    if r ≥ b.values then throw "read result out of bounds"
    checkFrameAddress b extra a
  | .place _ (some _) | .locate _ _ | .store _ _ =>
    throw "address and memory operations are outside scalar IR fragment"
  | .drop _ _ => throw "drop is outside scalar IR fragment"
  | .tick _ => throw "tick is outside scalar IR fragment"

private def checkEdge (b : Body) (e : Edge) : Except String Unit := do
  if e.target ≥ b.blocks.length then
    throw "edge target out of bounds"
  if !inRange e.args b.pool.length then
    throw "edge args range out of bounds"
  match b.blocks[e.target]? with
  | none => throw "edge target missing"
  | some targetBlk =>
    if e.args.len != targetBlk.params.len then
      throw s!"malformed branch arguments: edge passes {e.args.len}, block b{e.target} expects {targetBlk.params.len}"

private def checkBlock (b : Body) (blk : Block) : Except String Unit := do
  if !inRange blk.params b.pool.length then
    throw "block params range out of bounds"
  if !inRange blk.insts b.insts.length then
    throw "block insts range out of bounds"
  match blk.term with
  | .jump eid =>
    if eid ≥ b.edges.length then throw "jump edge out of bounds"
  | .branch cond y n =>
    if cond ≥ b.values then throw "branch condition out of bounds"
    if y ≥ b.edges.length || n ≥ b.edges.length then throw "branch edge out of bounds"
  | .switch val ar ow =>
    if val ≥ b.values then throw "switch value out of bounds"
    if !inRange ar b.arms.length then throw "switch arms range out of bounds"
    if ow ≥ b.edges.length then throw "switch otherwise edge out of bounds"
  | .raise _ (some _) =>
    throw "unsupported cleanup block on raise"
  | .raise cause none =>
    match cause with
    | .bounds => pure ()
    | .unwrap none => pure ()
    | .capacity req avail =>
      if req ≥ b.values || avail ≥ b.values then throw "capacity value out of bounds"
    | .unwrap (some _) | .fail _ | .assert _ _ _ _ =>
      throw "raise cause references address outside scalar IR fragment"
  | .ret vals =>
    if !inRange vals b.pool.length then throw "return values range out of bounds"
  | .propagate | .unreachable => pure ()

def validateScalarBody (b : Body) (extra : Nat := 0) : Except String ValidScalarBody := do
  if b.blocks.isEmpty then
    throw "body has no blocks"
  if b.origins.length != b.insts.length then
    throw "origins table length disagrees with insts"
  if b.raises.length != b.blocks.length then
    throw "raises table length disagrees with blocks"
  if extra > maxExtraArgs then
    throw "too many extra arguments for the scalar IR fragment"
  if extra = 0 && (!b.addresses.isEmpty || !b.steps.isEmpty) then
    throw "address tables are outside scalar IR fragment"
  for a in List.range b.addresses.length do
    checkFrameAddress b extra a
  for v in b.pool do
    if v ≥ b.values then throw "pool value out of bounds"
  for a in b.args do
    match a with
    | .byValue v =>
      if v ≥ b.values then throw "call arg value out of bounds"
    | .byAddress _ => throw "by-address call argument outside scalar IR fragment"
  for row in b.calls do
    checkCallRow b row
  for inst in b.insts, i in [:b.insts.length] do
    checkInst b extra i inst
  for arm in b.arms do
    if arm.edge ≥ b.edges.length then throw "switch arm edge out of bounds"
  for e in b.edges do
    checkEdge b e
  for blk in b.blocks do
    checkBlock b blk
  let ranks := computeRanks b
  if h : checkRanks b ranks = true then
    .ok { body := b, extra := extra, ranks := ranks, h_ranks := h }
  else
    .error "control-flow cycle detected in IR body"

private def checkTypeMatches (actual : TypeDesc) (expected : String) : Bool :=
  match expected with
  | "u64" => actual == .int "u64" 64 false 1
  | "u32" => actual == .int "u32" 32 false 1
  | "u16" => actual == .int "u16" 16 false 1
  | "u8" => actual == .int "u8" 8 false 1
  | "bool" => actual == .bool 1
  | _ => false

def validateDefinition (ev : DefinitionEvidence) (expectedSelector : String)
    (expectedParams : List String) (expectedResult : String) : Except String ValidScalarBody := do
  if ev.selector != expectedSelector then
    throw s!"mismatched definition selector: expected `{expectedSelector}`, got `{ev.selector}`"
  if s!"{ev.unit}.{ev.name}" != expectedSelector then
    throw s!"definition `{ev.unit}.{ev.name}` does not match `{expectedSelector}`"
  if ev.signature.waits then
    throw s!"definition `{expectedSelector}` waits; expected pure scalar function"
  if !ev.signature.result.knownConstants.isEmpty then
    throw s!"definition `{expectedSelector}` uses constant-folded return words"
  if ev.signature.params.length != expectedParams.length then
    throw s!"parameter count mismatch for `{expectedSelector}`"
  for (p, want) in ev.signature.params.zip expectedParams do
    if p.mode != "plain" || p.byAddress || p.words != 1 || !checkTypeMatches p.ty want then
      throw s!"parameter `{p.name}` of `{expectedSelector}` does not match `{want}`"
  if ev.signature.result.words != 1 || !checkTypeMatches ev.signature.result.ty expectedResult then
    throw s!"result type of `{expectedSelector}` does not match `{expectedResult}`"
  -- Arguments past the fifth arrive in the frame once the registers run out.
  let extra := if expectedParams.length > registerParams then expectedParams.length - 5 else 0
  let entryArity := min expectedParams.length registerParams
  let vb ← validateScalarBody ev.body extra
  match ev.body.blocks[0]? with
  | none => throw "missing entry block"
  | some entry =>
    if entry.params.len != entryArity || ev.signature.entryParams != entryArity then
      throw s!"entry block arity mismatch for `{expectedSelector}`"
  .ok vb

end CheckedIR
