# Set

[API overview](../API.md). [Operations and contracts](../set.hirsel).

Set[K] owns a Map[K, ()] and preserves insertion order. Storage charges are
the map's with a zero-sized value. Iteration uses the map view returned by
`entries`; Set itself is not a built-in loop source. Membership, insertion and
removal retain the map's key, growth and failure rules. See [Map](map.md).
`is_empty` checks whether any keys are present.

`insert` uses one map insertion and reports whether the number of keys grew.
A duplicate drops the incoming key and keeps the original key in place, even
when the map is full.

`try_union_with(mut left, take right)` moves keys without cloning them.
The keys of left keep their order, followed by new keys in right's order.
An empty left takes over right's storage. Otherwise a first pass counts
missing keys so the map can reserve for that count before moving any key.
On refusal `Error((capacity, right))` gives back the original right and
leaves left unchanged. This costs an extra membership pass compared with
inserting keys one by one. A subset needs no growth.

`difference_with(mut left, right)` removes every key of right from left
without allocating. It visits right in insertion order until left is empty
or right is exhausted. The remaining keys keep their order and right stays
available to the caller.

`Set[K]` is `send` exactly when `K` is `send`. A set of `String` keys can move
between tasks. A set of `Rc[String]` keys stays local to its task.
