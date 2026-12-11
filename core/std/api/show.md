# Show

`std.show.text(value)` returns diagnostic text for a value with a codec.
`std.show.push(mut out, value)` appends the same text to a String.

Use both operations only on cold paths. They construct the codec description,
encode the value in scratch, then render it with the shared codec walker.
The output uses declared field and variant names and shows a via codec's
representation. It is intended for diagnostics. An encoding or traversal failure can leave a prefix in the destination.

```hirsel
fn describe_failure(reason: CauseKind) -> String {
    let mut line = string.from("request failed: ")
    std.show.push(mut line, reason)
    take line
}
```
