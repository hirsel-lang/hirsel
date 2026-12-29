# BitSet

[API overview](../API.md). [Operations and contracts](../bitset.hirsel).

A `BitSet` is an opaque `: shareable + send` owner of `ceil(len / 64)` `u64` words.
It can be shared behind `Arc` and moved across tasks. Bit positions below `len` may
be set or clear; bits past `len` are always zero, including the tail bits of the last
word. Growth appends zero words or zero tail bits under `List`'s growth rule.
Shrinking truncates whole words and masks the surviving tail word, so a later growth
never exposes stale bits. Storage is charged as a `List` of `u64` words, an eighth of
the storage of one `bool` per bit.

`get`, `set`, `clear`, and `toggle` assert `i < len`; `contains` safely returns
`false` for indices at or past `len`. Word-level scans (`is_empty`, `count`,
`first_set`, `next_set`, `for_each_set`, `append_set_bits`) and set algebra
(`complement`, `union_with`, `intersect_with`, `difference_with`,
`symmetric_difference_with`, `union`, `intersect`, `difference`,
`symmetric_difference`, `is_subset`, `is_disjoint`, `same_bits`) operate directly on
64-bit words and support operands of differing bit lengths without violating the
zero-tail invariant.

`next_set` masks the cursor's first word. If no bits remain there, it skips
four zero words at a time and searches the first nonempty block in order.
The final partial block uses the same scalar search, including any tail bits.
