import Rsa.Montgomery
import Lean.Elab.Command

namespace Rsa.Replay

def words (x : Nat) := (List.range 4).map (fun i => x / R i % B)

def vectors (s : Schedule) : List Nat :=
  let m := R 4 - 59
  let all := R 4 - 1
  let sum := chain plus 4 all 1 0
  let diff := chain minus 4 0 1 0
  let square := constant s 4 m 255 1 8
  [sum.2, diff.2] ++ [sum.1, diff.1, rsaAdd 4 m (m-1) 1, rsaSub 4 m 0 1,
    rsaAdd 4 m (m-1) (m-1), square, mul s 4 m all square,
    rsaReduce s 4 m all all square].flatMap words

def fixture := "const rsa_expected: Inline[u64, 34] = [\n" ++
  String.join ((vectors .x86).map fun w => s!"    {w},\n") ++ "]\n"

run_cmd
  unless vectors .arm == vectors .x86 do throwError "field schedules disagree"
  unless fixture == (include_str "../../../runtime/hirsel-direct-shells/tests/rsa_words.inc") do
    throwError "RSA replay must use these model results\n{fixture}"

end Rsa.Replay
