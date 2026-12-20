import CheckedIR.Eval

/-!
The `witness_json:` record a witness module logs when a proof fails, so the verifier
can tell a disproved claim from an unsupported body.
-/

namespace CheckedIR

structure WitnessRecord where
  kind : String
  selector : String
  inputs : List UInt64
  outcome : String
  value : Option UInt64
  detail : String
  deriving Repr

private def jsonEscape (s : String) : String :=
  s.foldl (fun acc c =>
    match c with
    | '"' => acc ++ "\\\""
    | '\\' => acc ++ "\\\\"
    | '\n' => acc ++ "\\n"
    | '\r' => acc ++ "\\r"
    | '\t' => acc ++ "\\t"
    | _ => acc.push c) ""

private def jsonQuote (s : String) : String :=
  "\"" ++ jsonEscape s ++ "\""

private def jsonUInt64List (xs : List UInt64) : String :=
  "[" ++ String.intercalate "," (xs.map fun x => toString x.toNat) ++ "]"

private def jsonOptUInt64 : Option UInt64 → String
  | some v => toString v.toNat
  | none => "null"

def WitnessRecord.toJson (w : WitnessRecord) : String :=
  "{" ++
  "\"kind\":" ++ jsonQuote w.kind ++ "," ++
  "\"selector\":" ++ jsonQuote w.selector ++ "," ++
  "\"inputs\":" ++ jsonUInt64List w.inputs ++ "," ++
  "\"outcome\":" ++ jsonQuote w.outcome ++ "," ++
  "\"value\":" ++ jsonOptUInt64 w.value ++ "," ++
  "\"detail\":" ++ jsonQuote w.detail ++
  "}"

def outcomeTag : Outcome → String
  | .returned _ => "returned"
  | .failed _ => "failed"
  | .unreachable => "unreachable"
  | .unsupported _ => "unsupported"
  | .outOfFuel => "out_of_fuel"

end CheckedIR
