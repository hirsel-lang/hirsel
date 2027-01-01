# JSON Schema export

The pure Hirsel package `hirsel.ai/json_schema_export@1` writes JSON Schema
draft 2020-12 from a prepared [JSON wire plan](../../../std/api/json_schema.md).
It depends only on std. Bind the package as `json_schema_export` with a
workspace `Path` dependency. The runner archive includes the same source
module to generate OpenAPI documents.

`json_schema_export.write(plan, mut out, annotations)` accepts a
`std.json.JsonPlan`. Use `write_typed` for a `std.json.Format[T]`.
Both use the exact names, member policy, defaults and variant dispatch
already chosen by the codec. Neither validates JSON instances.

`json_schema_export.write_typed(mut out, format, annotations)` appends a JSON Schema draft
2020-12 document to Bytes. Use an empty list to omit descriptions.
Each annotation pairs an RFC 6901 JSON Pointer to a schema object with its
description. For example, `""` selects the root and `"/properties/query"`
selects the schema for the record's `query` field. Escape `~` as `~0` and
`/` as `~1` in path segments. If a pointer does not select a schema object or
appears twice, the call returns `UnknownAnnotation` or `DuplicateAnnotation`
and leaves `out` intact.

Record schemas from `typed()` and `interop(RejectUnknown)` set
`additionalProperties` to false. `interop(IgnoreUnknown)` omits that keyword
for records. String maps in either external plan still use the map value's
schema for `additionalProperties`. Fields with a
declared default and optional fields may be absent. A field of type
`std.presence.Presence[T]` is also optional. Its schema uses `oneOf` for
`null` and the schema of `T`. Unit variants are tag strings. Payload variants are single-member objects keyed by the tag. The value
is an object when the variant names its fields, even one:
`{"Transfer": {"from": "a", "to": "b"}}` for `Transfer(from: String, to: String)`,
under the same rules for unknown, missing and repeated members as a record,
and none of them has a default. Without names, one field is the value itself and
several are a fixed-length array in declaration order. A Result
uses an `ok` or `error` member. Tuple schemas use `prefixItems` and fix
`minItems` and `maxItems` to the tuple arity. Recursive and shared shapes use
local references. A pointer to a reference can give that occurrence its own
description.

The schema describes parsed JSON values. Integer schemas carry the type's
range. An f32 schema excludes magnitudes from 2^128 - 2^103 up, the first
value that rounds past the largest finite f32 under ties to even. The
corresponding exclusive limits are 65520 for f16, 2^128 − 2^119 for bf16
and 61440 for f8e5m2. The f8e4m3 limit is inclusive at 464, which rounds
to 448. Its strict profile accepts "NaN" as the sole nonfinite spelling. Numeric
keywords see values, not spellings, so the schema cannot refuse `1.0`, `1e0`
or `-0` for an integer. The decoder also checks the input's number
spellings, finite float conversion, duplicate members and map keys, nesting
and allocation limits, and codec `via` constraints.
