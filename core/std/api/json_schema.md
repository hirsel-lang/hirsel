# JSON wire plans

`prepare(description, profile)` checks the codec graph and computes the wire
shapes, field names, defaults, and dispatch information used by [JSON](json.md).
`rejects_unknown(profile)` reports how a record treats undeclared members.
`pointer_token` appends one escaped RFC 6901 segment to a path.

`length_bound(plan)` returns a bound on the wire representation when the
shape admits one. HTTP uses it to reject unbounded bindings.
[JSON Schema export](../../programs/runner/json_schema_export/README.md)
uses the same plan to describe records, tagged and untagged variants, and
`std.presence.Presence` fields.
