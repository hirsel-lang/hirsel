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
above a cursor. It checks the remaining bits of the current word before
consulting a higher level. `next_common_2` and `next_common_3` visit candidate
words from the set with the fewest bits and intersect them without a temporary
set. The starting offset masks only the first word.

`union_with`, `intersect_with`, and `difference_with` combine 64 bits at a
time. Only a transition between zero and nonzero changes a summary bit.
The count tracks the change in each word's population. Union may grow the
receiver. Intersection and difference allocate nothing and keep its storage.
