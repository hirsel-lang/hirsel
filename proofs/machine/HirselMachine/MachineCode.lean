import Lean
import X86.Base.Bits

/-! `load_machine_code name "file.hex"` defines `name` as the bytes that a hex dump lists. -/

namespace HirselMachine
open Lean Elab Command

def parseHex : List Char → Option (List Nat)
  | [] => some []
  | a :: b :: rest => do
    let digit (c : Char) := "0123456789abcdef".toList.findIdx? (· == c)
    return (16 * (← digit a) + (← digit b)) :: (← parseHex rest)
  | _ => none

elab "load_machine_code " name:ident path:str : command => do
  let file := (System.FilePath.parent (← getFileName)).getD "." / path.getString
  let some bytes := parseHex ((← IO.FS.readFile file).toList.filter (· != '\n'))
    | throwError "{file} is not a dump of lower-case hex"
  let bytes := bytes.toArray.map fun b => Syntax.mkNumLit (toString b)
  elabCommand (← `(def $name : List X86.Byte := [$[BitVec.ofNat 8 $bytes],*]))

end HirselMachine
