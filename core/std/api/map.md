# Map

[API overview](../API.md). [Operations and contracts](../map.hirsel).

This module extends core's Map operations with membership and plain-value
helpers. The insertion-ordered representation has one capacity-sized storage
block and an index with twice the entry capacity. Growth doubles from four entries.
The per-run hash seed is not exposed. Iteration returns views and freezes the map.
`map.update` lends a present value after one lookup; `map.insert` inserts an absent
key, or replaces a present key's value without allocating or moving its key. See also [Set](set.md).

`map.put` uses the insertion and replacement rules of `map.insert`.
`map.is_empty` checks for live entries. `map.clear` drops all entries and
releases the backing allocation.

## Updating in one lookup

When recording a generation only for keys already in a map, use the result
of `update` as the membership test. The callback runs once on a hit. A miss
leaves the map alone. The key is borrowed in either case.

```hirsel
fn record(mut pending: Map[u32, u64], id: u32, stamp: u64) -> bool {
    option.is_some(map.update(mut pending, id, scoped fn(mut value: u64) {
        value = stamp
    }))
}
```

For a tally, `map.update_or_insert` takes an owned key and initial value,
then calls the callback on either the stored or newly inserted value.
If the caller needs to recover a refused input, `map.get_or_insert` copies a
plain value on a hit and tries to reserve one entry only on a miss. A refused
reservation returns `Error((capacity, (key, value)))` with the map unchanged.

## Index sets

`map.index_set(source)` creates an empty set that borrows a list of keys.
`map.include_source(mut s, i)` includes the source element at `i`.
`map.include_owned(mut s, take k)` includes an owned key. Both return the key's
ordinal. The first occurrence of each distinct key receives the next ordinal
in insertion order. Ordinals are dense in `0 .. map.index_len(s)` and stable
for the set's lifetime.

`map.index_of(s, k)` returns the ordinal of a present key. `map.key_at(s, i)`
returns a view of the key at ordinal `i` in constant time. Each returns `None`
when its argument has no corresponding entry.
