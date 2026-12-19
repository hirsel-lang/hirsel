namespace CheckedIR

inductive JsonVal where
  | null
  | bool (b : Bool)
  | nat (n : Nat)
  | str (s : String)
  | arr (items : List JsonVal)
  | obj (fields : List (String × JsonVal))
  deriving Repr, BEq

namespace Json

private def skipWs : List Char → List Char
  | ' ' :: cs | '\n' :: cs | '\r' :: cs | '\t' :: cs => skipWs cs
  | cs => cs

private def hexDigit? (c : Char) : Option Nat :=
  let n := c.toNat
  if 48 ≤ n ∧ n ≤ 57 then some (n - 48)
  else if 97 ≤ n ∧ n ≤ 102 then some (n - 87)
  else if 65 ≤ n ∧ n ≤ 70 then some (n - 55)
  else none

private def parseStringLoop (acc : List Char) : List Char → Except String (String × List Char)
  | [] => .error "unterminated JSON string"
  | '"' :: rest => .ok (String.ofList acc.reverse, rest)
  | '\\' :: c :: rest =>
    match c with
    | '"' => parseStringLoop ('"' :: acc) rest
    | '\\' => parseStringLoop ('\\' :: acc) rest
    | '/' => parseStringLoop ('/' :: acc) rest
    | 'n' => parseStringLoop ('\n' :: acc) rest
    | 'r' => parseStringLoop ('\r' :: acc) rest
    | 't' => parseStringLoop ('\t' :: acc) rest
    | 'b' => parseStringLoop (Char.ofNat 8 :: acc) rest
    | 'f' => parseStringLoop (Char.ofNat 12 :: acc) rest
    | 'u' =>
      match rest with
      | a :: b :: c :: d :: tail =>
        match hexDigit? a, hexDigit? b, hexDigit? c, hexDigit? d with
        | some h1, some h2, some h3, some h4 =>
          let code := h1 * 4096 + h2 * 256 + h3 * 16 + h4
          parseStringLoop (Char.ofNat code :: acc) tail
        | _, _, _, _ => .error "invalid \\u escape in JSON string"
      | _ => .error "truncated \\u escape in JSON string"
    | _ => .error "unsupported escape in JSON string"
  | c :: rest => parseStringLoop (c :: acc) rest

private def parseDigits (acc : Nat) : List Char → Nat × List Char
  | c :: rest =>
    let n := c.toNat
    if 48 ≤ n ∧ n ≤ 57 then parseDigits (acc * 10 + (n - 48)) rest
    else (acc, c :: rest)
  | [] => (acc, [])

private def parseNatLit : List Char → Except String (Nat × List Char)
  | '0' :: c :: rest =>
    let n := c.toNat
    if 48 ≤ n ∧ n ≤ 57 then .error "leading zero in JSON number"
    else .ok (0, c :: rest)
  | '0' :: [] => .ok (0, [])
  | c :: rest =>
    let n := c.toNat
    if 49 ≤ n ∧ n ≤ 57 then
      .ok (parseDigits (n - 48) rest)
    else .error "expected JSON natural number"
  | [] => .error "unexpected EOF in JSON number"

private def hasKey (k : String) : List (String × JsonVal) → Bool
  | [] => false
  | (k', _) :: rest => k == k' || hasKey k rest

mutual
  private def parseVal : Nat → List Char → Except String (JsonVal × List Char)
    | 0, _ => .error "JSON parse fuel exhausted"
    | fuel + 1, cs =>
      match skipWs cs with
      | '"' :: rest =>
        match parseStringLoop [] rest with
        | .ok (s, tail) => .ok (.str s, tail)
        | .error e => .error e
      | '[' :: rest =>
        match skipWs rest with
        | ']' :: tail => .ok (.arr [], tail)
        | next => parseArr fuel [] next
      | '{' :: rest =>
        match skipWs rest with
        | '}' :: tail => .ok (.obj [], tail)
        | next => parseObj fuel [] next
      | 't' :: 'r' :: 'u' :: 'e' :: rest => .ok (.bool true, rest)
      | 'f' :: 'a' :: 'l' :: 's' :: 'e' :: rest => .ok (.bool false, rest)
      | 'n' :: 'u' :: 'l' :: 'l' :: rest => .ok (.null, rest)
      | c :: rest =>
        let n := c.toNat
        if 48 ≤ n ∧ n ≤ 57 then
          match parseNatLit (c :: rest) with
          | .ok (v, tail) => .ok (.nat v, tail)
          | .error e => .error e
        else .error s!"unexpected JSON token `{c}`"
      | [] => .error "unexpected EOF in JSON value"

  private def parseArr : Nat → List JsonVal → List Char → Except String (JsonVal × List Char)
    | 0, _, _ => .error "JSON array fuel exhausted"
    | fuel + 1, acc, cs =>
      match parseVal fuel cs with
      | .error e => .error e
      | .ok (v, rest) =>
        match skipWs rest with
        | ',' :: tail => parseArr fuel (v :: acc) tail
        | ']' :: tail => .ok (.arr (v :: acc).reverse, tail)
        | _ => .error "expected `,` or `]` in JSON array"

  private def parseObj : Nat → List (String × JsonVal) → List Char → Except String (JsonVal × List Char)
    | 0, _, _ => .error "JSON object fuel exhausted"
    | fuel + 1, acc, cs =>
      match skipWs cs with
      | '"' :: rest =>
        match parseStringLoop [] rest with
        | .error e => .error e
        | .ok (key, afterKey) =>
          if hasKey key acc then
            .error s!"duplicate JSON object key `{key}`"
          else
            match skipWs afterKey with
            | ':' :: afterColon =>
              match parseVal fuel afterColon with
              | .error e => .error e
              | .ok (v, afterVal) =>
                match skipWs afterVal with
                | ',' :: tail => parseObj fuel ((key, v) :: acc) tail
                | '}' :: tail => .ok (.obj ((key, v) :: acc).reverse, tail)
                | _ => .error "expected `,` or `}` in JSON object"
            | _ => .error "expected `:` after JSON key"
      | _ => .error "expected string key in JSON object"
end

def parse (input : String) : Except String JsonVal :=
  let chars := input.toList
  match parseVal (chars.length + 2) chars with
  | .error e => .error e
  | .ok (v, rest) =>
    match skipWs rest with
    | [] => .ok v
    | _ => .error "trailing characters after JSON value"

def field? (fields : List (String × JsonVal)) (name : String) : Option JsonVal :=
  match fields with
  | [] => none
  | (k, v) :: rest => if k == name then some v else field? rest name

end Json

end CheckedIR
