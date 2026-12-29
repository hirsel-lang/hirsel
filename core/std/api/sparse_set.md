# SparseSet

`std.sparse_set.SparseSet[T]` maps `u64` keys to owned values while keeping a
packed list of keys and a parallel list of values. The sparse index maps page
numbers to lazily allocated pages of 256 slots. Zero means absent. Every other
slot stores one plus the dense index. Insertion and removal reuse the first
page lookup. A swap-removal repairs the moved key's slot in O(1).

`new` allocates nothing. `with_capacity` and `try_with_capacity` reserve dense
entries and return or raise `Capacity` on refusal. `insert` replaces an existing
value and returns the old value. `try_insert` reports a refusal as
`Error(Capacity)`. `contains`, `index_of`, `get`, `remove`, and `clear` perform
no allocation. `get` and `value_at` return views anchored to the set.

`ids` and `values` expose zero-copy packed views. `key_at` and `value_at` access
one dense slot. `get_mut`, `value_at_mut`, and `values_mut` lend mutable values
to scoped callbacks, preserving ownership and aliasing checks.
