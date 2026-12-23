# Path pattern compilation

[Path pattern grammar and matching](path.md#patterns). [Glob](dir.md#glob).

`compile` validates a pattern and records its components, tokens and classes. It admits
O(len(pattern)) bytes, which the `Pattern` holds.
`base` returns the byte length of the leading literal path in the source.
`test` reports whether a path matches and whether a descendant can match. Up to the first
`**`, the path must match the pattern component by component. A descendant can then match if
the path reaches that `**` or ends before the pattern does.
`test` is `noalloc`: it admits nothing, whatever the size of the pattern, in
O(len(pattern) × len(path)) steps ([Algorithm and cost](path.md#patterns)).
`path.matches` and `dir.glob` share these operations.
