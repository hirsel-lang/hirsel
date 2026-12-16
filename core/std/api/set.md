# Set

[API overview](../API.md). [Operations and contracts](../set.hirsel).

Set[K] owns a Map[K, ()] and preserves insertion order. Storage charges are
the map's with a zero-sized value. Iteration uses the map view returned by
`entries`; Set itself is not a built-in loop source. Membership, insertion and
removal retain the map's key, growth and failure rules. See [Map](map.md).
`is_empty` checks whether any keys are present.

`Set[K]` is `send` exactly when `K` is `send`. A set of `String` keys can move
between tasks. A set of `Rc[String]` keys stays local to its task.
