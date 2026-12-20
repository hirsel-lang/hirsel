import Lean
import LeanExport.Parse

/- Executed by the protected Lean toolchain. Inputs are data, never modules:
   leanexport indices are local to each stream and no declaration is imported
   into the process. The caller checks all streams with con-leche --verified. -/
open Lean LeanExport

namespace Preservation

def readExport (path : String) : IO ExportedEnv := do
  -- LeanExport.parseStream skips the metadata line.
  let header ← IO.FS.Handle.mk path .read
  let row ← IO.ofExcept (Lean.Json.parse (← header.getLine))
  let metadata ← IO.ofExcept (row.getObjVal? "meta")
  let format ← IO.ofExcept (metadata.getObjVal? "format")
  let producer ← IO.ofExcept (metadata.getObjVal? "lean")
  unless (← IO.ofExcept (format.getObjValAs? String "version")) == "3.1.0" &&
      (← IO.ofExcept (producer.getObjValAs? String "version")) == Lean.versionString do
    throw <| IO.userError "incompatible export or Lean version"
  let f ← IO.FS.Handle.mk path .read
  parseStream (IO.FS.Stream.ofHandle f)

def get (e : ExportedEnv) (n : Name) : Except String ConstantInfo :=
  match e.constMap[n]? with
  | some info => .ok info
  | none => .error s!"missing declaration {n}"

/-- Keep the type of a theorem, never the proof term. For an axiom audit,
    follow proof terms as well. Include recursor equations and mutual types. -/
def dependencies (info : ConstantInfo) (proofs : Bool) : NameSet := Id.run do
  let mut ns := info.type.getUsedConstantsAsSet
  match info with
  | .thmInfo t => if proofs then ns := ns ++ t.value.getUsedConstantsAsSet
  | .defnInfo d => ns := ns ++ d.value.getUsedConstantsAsSet
  | .opaqueInfo d => ns := ns ++ d.value.getUsedConstantsAsSet
  | .inductInfo i => ns := ns ++ .ofList (i.ctors ++ i.all)
  | .ctorInfo c => ns := ns.insert c.induct
  | .recInfo r =>
    ns := ns ++ .ofList r.all
    for rule in r.rules do
      ns := (ns.insert rule.ctor) ++ rule.rhs.getUsedConstantsAsSet
  | _ => pure ()
  return ns

def sameDecl (a b : ConstantInfo) : Bool :=
  match a, b with
  | .thmInfo x, .thmInfo y => x.toConstantVal == y.toConstantVal
  | .defnInfo x, .defnInfo y =>
    x.toConstantVal == y.toConstantVal && x.safety == y.safety && x.value == y.value
  | _, _ => a == b

def closure (e : ExportedEnv) (roots : NameSet) (proofs := false) : Except String NameSet := do
  let mut todo := roots
  let mut seen : NameSet := {}
  for _ in [:e.constOrder.size + 1] do
    let some n := todo.min? | return seen
    todo := todo.erase n
    seen := seen.insert n
    for k in dependencies (← get e n) proofs do
      unless seen.contains k do todo := todo.insert k
  throw "incomplete declaration closure"

def same (a b : ExportedEnv) (roots : NameSet) : Except String Bool := do
  for n in ← closure a roots do
    let some other := b.constMap[n]? | return false
    unless sameDecl (← get a n) other do return false
  return true

def allowed (e : ExportedEnv) (names : List Name) : Except String Unit := do
  for n in e.constOrder do
    if let .axiomInfo _ ← get e n then
      unless names.contains n do throw s!"unapproved axiom {n}"

def bundle := mkConst `CheckedIR.EvidenceBundle

def predicate (e : ExportedEnv) (n : Name) : Except String DefinitionVal := do
  let .defnInfo d ← get e n | throw s!"{n} is not a predicate definition"
  unless d.levelParams.isEmpty && d.type == (.forallE .anonymous bundle (.sort .zero) .default)
    && d.safety == .safe do throw s!"incompatible evidence type for {n}"
  return d

/-- Each certificate endpoint either copies the exact predicate body or
    aliases the exact definition. A matching name is insufficient. -/
def binds (src cert : ExportedEnv) (root endpoint : Name) : Except String Bool := do
  let d ← predicate src root
  let copy ← predicate cert endpoint
  if copy.value == mkConst root || copy.value == mkLambda `b .default bundle (mkApp (mkConst root) (.bvar 0)) then
    return ← same src cert (.ofList [root])
  unless copy.value == d.value do return false
  same src cert (dependencies (.defnInfo d) false)

def implication : Expr :=
  .forallE `b bundle (.forallE .anonymous (mkApp (mkConst `Preservation.after) (.bvar 0))
    (mkApp (mkConst `Preservation.before) (.bvar 1)) .default) .default

def certify (old new cert : ExportedEnv) (a b : Name) (axioms : List Name) :
    Except String (Array String) := do
  allowed cert axioms
  let name := `Preservation.preserves
  let .thmInfo th ← get cert name | throw "missing implication theorem"
  unless th.levelParams.isEmpty && th.type == implication do throw "wrong implication direction or subjects"
  unless ← binds old cert a `Preservation.before do throw "misbound old predicate"
  unless ← binds new cert b `Preservation.after do throw "misbound new predicate"
  let mut used := #[]
  for n in ← closure cert (.ofList [name]) true do
    if let .axiomInfo _ ← get cert n then
      unless ← same old cert (.ofList [n]) do throw s!"changed axiom {n}"
      used := used.push n.toString
  return used

def compareClaims (old new : ExportedEnv) (a b : Name) (cert : Option ExportedEnv)
    (axioms : List Name) : Except String String := do
  let _ ← predicate old a
  if let .error _ := predicate new b then return "unknown"
  let semantics := NameSet.ofList [`CheckedIR.EvidenceBundle, `CheckedIR.Decode.findDefinition,
    `CheckedIR.validateDefinition, `CheckedIR.evalValid]
  unless ← same old new (semantics ++ .ofList axioms) do return "unknown"
  if a == b && (← same old new (.ofList [a])) then return "unchanged"
  let some proof := cert | return "changed"
  let used ← certify old new proof a b axioms
  return "preserved Preservation.preserves " ++ (toJson used).compress

end Preservation

open Preservation in
def main (args : List String) : IO Unit := do
  let oldFile :: newFile :: policy :: oldRoots :: newRoots :: pairs := args
    | throw <| IO.userError "expected two exports, policy, roots and triples of predicates and certificate"
  unless pairs.length % 3 == 0 do throw <| IO.userError "incomplete comparison"
  let old ← readExport oldFile
  let new ← readExport newFile
  let names := fun (s : String) => (s.splitOn ",").map String.toName
  let axioms := names policy
  for n in axioms do
    let .axiomInfo _ ← IO.ofExcept (get old n) | throw <| IO.userError s!"not an approved axiom {n}"
  for (env, roots) in [(old, oldRoots), (new, newRoots)] do
    IO.ofExcept (allowed env axioms)
    for r in names roots do
      unless env.constMap.contains r do throw <| IO.userError s!"missing root {r}"
  let rows := pairs.toArray
  for i in [:rows.size / 3] do
    let a := rows[3*i]!.toName
    let b := rows[3*i+1]!.toName
    let file := rows[3*i+2]!
    let cert ← if file == "-" then pure none else some <$> readExport file
    match compareClaims old new a b cert axioms with
    | .ok result => IO.println result
    | .error problem => IO.println s!"unknown {problem}"
