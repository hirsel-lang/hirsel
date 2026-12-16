import OwnSoundness.ExplicitDrop

/-! Run with `lake env lean --run OwnSoundness/DropDifferential.lean /path/to/compiler`
after building OwnSoundness and the self-hosted compiler on Linux x86-64. -/

open Hirsel.CoreIR.Own Hirsel.CoreIR.Own.ExplicitDrop

private def statement (i : Nat) : Op → String
  | .read => "    observe(x, out)\n"
  | .drop => "    drop(take x)\n"
  | .move => s!"    let y{i} = take x\n    mark(out, \"<\")\n"

private def header (mode : String) : String :=
  "resource type Note { out: Stdout, tag: String } drop(n) { let _ = stdout.write(n.out, n.tag) }
type Wrapped { pad: u64, note: Note }
fn note(out: Stdout, tag: String) -> Note {
    match Note(out: out, tag: clone(tag)) { Ok(n) => n, Error(_) => core.fail(\"note\") }
}
fn mark(out: Stdout, tag: String) waits { let _ = stdout.write(out, tag) }
fn observe[T](x: T, out: Stdout) waits { mark(out, \".\") }
fn exercise[T](" ++ mode ++ "x: T, out: Stdout) waits {
"

private def caller (mode : String) : String :=
  "    mark(out, \"|\")
}
fn main(out: Stdout) -> Result[(), Exit] waits {
    {
        let a = note(out, \"a\")
        exercise(" ++ mode ++ "a, out)
        mark(out, \"!\")
    }
    {
        let b = Wrapped(pad: 7, note: note(out, \"b\"))
        exercise(" ++ mode ++ "b, out)
        mark(out, \"!\")
    }
    Ok(())
}
"

private def render (events : List Event) (tag : Char) : String :=
  String.ofList <| events.map fun
    | .read => '.'
    | .moved => '<'
    | .finalize => tag
    | .leaving => '|'
    | .returned => '!'

private def checkProgram (compiler : String) (view : Bool) (ops : List Op) : IO Unit := do
  let mode := if view then "" else "take "
  let lines := ops.mapIdx statement
  let label := s!"{if view then "view" else "take"} {repr ops}"
  IO.FS.withTempDir fun dir => do
    let image := dir / "program"
    let result ← IO.Process.output {
      cmd := "sh", args := #["-c", "exec \"$1\" native > \"$2\"", "sh", compiler, image.toString]
    } (some (header mode ++ String.join lines ++ caller mode))
    match trace view ops with
    | .error fault =>
      let reason ← match fault with
        | .viewDrop => pure "cannot move out of a view"
        | .doubleDrop | .useAfterDrop => pure "`x` was moved"
        | _ => throw <| IO.userError s!"unexpected fault {repr fault}"
      let some last := lines.getLast? | throw <| IO.userError "fault without a use"
      let line := ((header mode ++ String.join lines.dropLast).splitOn "\n").length
      let col := (last.takeWhile (· != 'x')).positions.length + 1
      let expected := s!"{line}:{col}: {reason}\n"
      unless result.exitCode == 65 && (← image.metadata).byteSize == 0 && result.stderr == expected do
        throw <| IO.userError s!"{label}: expected {expected}, got {result.exitCode} {result.stderr}"
      IO.println s!"{label}: refused {expected.trimAscii}"
    | .ok events =>
      unless result.exitCode == 0 && result.stderr.isEmpty do
        throw <| IO.userError s!"{label}: compiler exited {result.exitCode} {result.stderr}"
      IO.setAccessRights image { user := { read := true, execution := true } }
      let ran ← IO.Process.output { cmd := image.toString }
      let expected := render events 'a' ++ render events 'b'
      unless ran.exitCode == 0 && ran.stdout == expected && ran.stderr.isEmpty do
        throw <| IO.userError s!"{label}: expected {expected}, got {ran.exitCode} {ran.stdout} {ran.stderr}"
      IO.println s!"{label}: {expected}"

def main (args : List String) : IO Unit := do
  let [compiler] := args | throw <| IO.userError "expected the self-hosted compiler path"
  let actions : List Op := [.read, .drop, .move]
  checkProgram compiler false []
  for op in actions do
    checkProgram compiler false [op]
    checkProgram compiler true [op]
    for next in actions do
      checkProgram compiler false [op, next]
