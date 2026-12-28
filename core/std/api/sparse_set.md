# SparseSet

`std.sparse_set.SparseSet[T]` maps `u64` keys to owned values while keeping a
packed dense key/value pair for cache-friendly scans. The sparse index maps page
numbers to entries in a lazily allocated list of 256-entry pages. A page stores
dense-index sentinels, so scattered keys do not allocate a huge flat index.
Removing an entry swap-removes the dense slot and updates the moved key in O(1).

`new` allocates nothing. `with_capacity` and `try_with_capacity` reserve dense
entries and return or raise `Capacity` on refusal. `insert` replaces an existing
value and returns the old value. `try_insert` reports a refusal as
`Error(Capacity)`. `contains`, `index_of`, `get`, `remove`, and `clear` perform
no allocation. `get` and `value_at` return views anchored to the set.

`ids` and `values` expose zero-copy packed views. `key_at` and `value_at` access
one dense slot. `get_mut`, `value_at_mut`, and `values_mut` lend mutable values
to scoped callbacks, preserving ownership and aliasing checks.
