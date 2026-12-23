# Show

`std.show.text(value)` returns diagnostic text for a value with a codec.
`std.show.push(mut out, value)` appends the same text to a String.

The text is written from the value itself, through a traversal the checker derives
beside its codec. It uses declared field and variant names and shows a `via` codec's
representation, never the type's other fields. A variant that names its fields is
shown with the names, as a record is. It is intended for diagnostics, and
its form is not a format to parse. A value nested over 256 levels deep panics.

```hirsel
fn describe_failure(reason: CauseKind) -> String {
    let mut line = string.from("request failed: ")
    std.show.push(mut line, reason)
    take line
}
```
