[
  "fn"
  "type"
  "let"
  "const"
  "pub"
  "pkg"
  "opaque"
  "cold"
  "secret"
  "resource"
  "scoped"
  "region"
  "bound"
  "where"
  "in"
  "take"
  "mut"
  "copy"
  "view"
  "bytes"
  "clone"
  "drop"
  "grant"
  "own"
  "removed"
  "steps"
  "via"
  "nowait"
  "noalloc"
  "nofail"
  "was"
  (steps_mode)
] @keyword

[
  "if"
  "else"
  "match"
] @keyword.conditional

[
  "for"
  "while"
  "loop"
  "limit"
  "forever"
] @keyword.repeat

[
  "break"
  "continue"
  "return"
] @keyword.return

(attribute) @attribute

((identifier) @type.builtin
  (#any-of? @type.builtin
    "u8" "u16" "u32" "u64" "i8" "i16" "i32" "i64" "f8e4m3" "f8e5m2" "bf16" "f16" "f32" "f64" "bool"))

(bound_term
  [
    "plain"
    "shareable"
    "send"
    "cross"
    "key"
    "ordered"
    "integer"
    "float"
    "byte_array"
    "packed"
    "streamable"
    "readable"
    "buildable"
    "codec"
    "inert"
    "noalloc_drop"
  ] @type.builtin)

(callable_bounds
  [
    "plain"
    "shareable"
    "send"
    "cross"
    "key"
    "ordered"
    "integer"
    "float"
    "byte_array"
    "packed"
    "streamable"
    "readable"
    "buildable"
    "codec"
    "inert"
    "noalloc_drop"
  ] @type.builtin)

(type_path
  (identifier) @type)

(type_definition
  name: (identifier) @type.definition)

(variant
  name: (identifier) @constructor)

(function_definition
  name: (identifier) @function)

(function_signature
  name: (identifier) @function)

(_
  function: (identifier) @function.call)

(_
  function: (field_expression
    field: (identifier) @function.call))

(parameter
  name: (identifier) @variable.parameter)

(closure_parameter
  name: (identifier) @variable.parameter)

(callable_parameter
  name: (identifier) @variable.parameter)

(field_definition
  name: (identifier) @property)

(field_expression
  field: [
    (identifier)
    (tuple_index)
  ] @property)

(named_argument
  name: (identifier) @property)

(record_move_update
  "with" @keyword)

(parts
  "parts" @keyword)

(line_comment) @comment

[
  (format_start)
  (format_middle)
  (format_end)
  (string_literal)
  (raw_string_literal)
  (raw_line)
  (byte_string_literal)
  (raw_byte_string_literal)
] @string

[
  (character_literal)
  (byte_literal)
] @character

(integer_literal) @number

(float_literal) @number.float

(boolean_literal) @boolean

(label) @label

[
  "&&"
  "||"
  "??"
  "=="
  "!="
  "<"
  "<="
  ">"
  ">="
  "+"
  "-"
  "*"
  "+%"
  "-%"
  "*%"
  "/"
  "%"
  "&"
  "|"
  "^"
  "~"
  "!"
  "<<"
  ">>"
  ".."
  "..="
  "?"
  "?=>"
  "="
  "+="
  "-="
  "*="
  "+%="
  "-%="
  "*%="
  "/="
  "%="
  "&="
  "|="
  "^="
  "<<="
  ">>="
  "=>"
  "->"
  "::"
] @operator

[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
] @punctuation.bracket

[
  ","
  ";"
  ":"
  "."
] @punctuation.delimiter
