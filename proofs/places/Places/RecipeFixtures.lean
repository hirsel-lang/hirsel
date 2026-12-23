import Places.RecipeProofs
import Lean.Elab.Command

namespace Places.Recipe.Fixtures

open Input

def base : Input where
  exports := []
  groups := []
  bodies := []
  target := "x86_64-unknown-linux-gnu"
  builtin := fun _ => none
  headerSignature := fun _ => 0
  headerInterface := fun _ => "Reader"
  typedHash := fun _ _ => none

def fixture (line : String) : Except String (Input × String) := do
  let [name, id, addr, sig, call, binding, leaf, verdict] := line.splitOn " "
    | throw s!"bad recipe row {line}"
  let slots := if call == "-" then [] else [Slot.call ⟨call, 0⟩]
  let bindings ← match binding with
    | "-" => pure []
    | "external" => pure [Binding.external (.member 2 0)]
    | "internal" => pure [Binding.internal 1]
    | _ => throw s!"unknown binding {binding}"
  let e : Export := {
    name, role := .serve, address := .member (if addr == "root" then 1 else 7) 0,
    abi := ⟨id, if sig == "unit" then 0 else 1⟩ }
  let entry : Body := { hash := 1, annex := 1, abi := ⟨"entry", 0⟩, slots }
  let callee : Body := { hash := 2, annex := 2, abi := ⟨leaf, 0⟩ }
  let groups := [Group.mk 1 [⟨1, bindings⟩]] ++
    (if leaf == "-" then [] else [Group.mk 2 [⟨2, []⟩]])
  let bodies := entry :: (if leaf == "-" then [] else [callee])
  return ({ base with exports := [e], groups, bodies }, verdict)

def table : String :=
  include_str "../../../compiler/hirsel-code-admission/tests/recipe_fixtures.hirsel"

open Lean Elab Command in
run_cmd do
  let [_, rest] := table.splitOn "fn recipe_cases() -> List[String] {"
    | throwError "expected one shared recipe table"
  let some rows := ((rest.splitOn "}").head?).map (·.trimAscii.toString)
    | throwError "missing recipe cases"
  let "[" :: lines := rows.splitOn "\n" | throwError "missing opening bracket"
  unless lines.getLast?.map (·.trimAscii.toString) == some "]" do throwError "missing closing bracket"
  let mut kinds := #[]
  for raw in lines.dropLast do
    let ["", line, ","] := raw.trimAscii.toString.splitOn "\"" | throwError "bad case {raw}"
    let .ok (r, want) := fixture line | throwError "bad fixture {line}"
    let got := r.judge
    let label := match got with
      | .Accept => "Accept"
      | .Missing => "Missing"
      | .Extra => "Extra"
      | .Conflict => "Conflict"
      | .Binding => "Binding"
    unless label == want do
      throwError "recipe {line} gave {repr got}"
    kinds := kinds.push got
  for k in [Verdict.Accept, .Missing, .Extra, .Conflict, .Binding] do
    unless kinds.contains k do throwError "no shared recipe case for {repr k}"
  logInfo m!"recipe admission: {kinds.size} shared cases"

def api : Function := ⟨"read", "read", "word"⟩
def library : Leaf := ⟨1, "lib_", [(base.target, (1, 8))], [api]⟩

/-- Two exports reach one constant and one foreign function. Every kind uses digest 1. -/
def shared : Input :=
  let entry : ABI := ⟨"entry", 0⟩
  let helper : ABI := ⟨"helper", 0⟩
  { base with
    exports := [
      { name := "main", role := .serve, address := .member 2 0, abi := entry,
        grants := [⟨0, .foreign "Reader", some (1, 8)⟩] },
      { name := "read", role := .publish, address := .member 1 0, abi := helper }]
    groups := [⟨1, [⟨1, [.external (library.address api), .value 1]⟩]⟩,
               ⟨2, [⟨2, [.external (.member 1 0)]⟩]⟩]
    bodies := [
      { hash := 1, annex := 1, abi := helper, visible := true, adapter := true,
        slots := [.call ⟨"read", 0⟩, .constant 3] },
      { hash := 2, annex := 2, abi := entry, slots := [.call helper],
        parameters := [(64, .foreign "Reader")] }]
    leaves := [library]
    values := [1]
    archives := [(1, 8)]
    typedHash := fun h t => if h == 1 && t == 3 then some 1 else none }

#guard shared.judge == .Accept
#guard [Object.group 1, .body 1, .annex 1, .value 1, .leaf 1, .archive (1, 8)].all
  (shared.required.contains ·)
#guard (shared.admitted (.value 1)).map (·.map (·.1.name)) == some ["main", "read"]
#guard { shared with values := [] }.judge == .Missing
#guard { shared with archives := [(1, 7)] }.judge == .Missing
#guard { shared with archives := [(1, 8), (2, 8)] }.judge == .Extra
#guard { shared with typedHash := fun _ _ => some 2 }.judge == .Binding
#guard { shared with target := "other" }.judge == .Missing
#guard { shared with headerInterface := fun _ => "Writer" }.judge == .Binding
#guard { shared with leaves := [{ library with functions := [api, ⟨"write", "write", "word"⟩] }] }.judge == .Extra
#guard { shared with exports := shared.exports ++ shared.exports }.judge == .Conflict

end Places.Recipe.Fixtures
