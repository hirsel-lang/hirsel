# HiBitSet

`std.hi_bitset.HiBitSet` is a dynamically sized hierarchical bitset. Level zero
stores 64-bit leaves. Each higher level stores one summary bit per non-zero word
below it, and levels are added lazily as the highest bit grows. This gives
constant-time mutation and an allocation-free iterator that skips empty summary
words with trailing-zero operations.

`new` is empty and allocation-free. `with_capacity` and `try_with_capacity`
reserve leaf and summary words. `insert` and `try_insert` grow on demand and
report whether the bit was newly set. `remove`, `contains`, `len`, `is_empty`,
and `clear` are allocation-free. `next_set` returns the first set bit at or
above a cursor. `next_common_2` and `next_common_3` intersect cursors without a
temporary set. `union_with` may grow the receiver. `intersect_with` and
`difference_with` mutate in place without allocation.
