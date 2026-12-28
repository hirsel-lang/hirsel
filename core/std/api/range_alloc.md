# Aligned ranges

[API overview](../API.md) · [Signatures and contracts](../range_alloc.hirsel)

`std.range_alloc` tracks offsets in `[0, capacity)`. The caller owns the backing
storage and decides when it is safe to reuse a range. Keep the opaque
`Allocation` key until then. Only `free(mut a, handle)` releases one range.
`offset` and `size` still describe the original request after release.

## Sizing

All coordinates, lengths, alignments and limits are `u64`. Zero capacity is
valid. `new(capacity)` reserves metadata for 1,024 concurrent allocations.
`with_max_allocations(capacity, n)` reserves one list of `2 * n + 2` nodes,
including an empty tree sentinel. There can be at most one more gap than live
ranges, so even an aligned split fits through the nth live allocation. This
is a storage guarantee. Further requests can succeed while slots remain.
`try_new` and `try_with_max_allocations` return `Error(Capacity)` on refusal.

## Placement and retirement

`alloc(mut a, size, align)` returns the lowest aligned start that fits the
exact size. Both padding and trailing space remain available. A doubly linked
list keeps neighbours in address order. An AVL tree of gaps keeps the largest
usable suffix for each of the 64 power-of-two alignments at each node. These
64 words per node let a search choose a single path even when every earlier
gap is long enough before alignment and too short afterwards.

`free` merges both free neighbours immediately. `grow` preserves live offsets
and extends the last gap or appends one. These operations and allocation take
O(log(gaps + 1)) time. `reset` invalidates every handle, keeps the pool and
restores the full extent in O(1). All operations after construction are
`noalloc`. The O(1) queries are `capacity`, `used` (sum of live sizes),
`available` (sum of gaps), `largest_free` (before alignment), `offset` and `size`.

## Refusals

Errors leave all ranges and accounting unchanged.

- `ZeroSize` takes precedence over `InvalidAlignment` (zero or a non-power of two).
- If nothing fits, `Overflow` means an aligned start or requested end would
  exceed `u64` in the last gap. Otherwise the result is `OutOfSpace`.
- `NodeLimit` means the lowest fit needs more split slots than remain, or
  growth needs a new tail slot. `InvalidGrowth` rejects shrinkage.
- `WrongAllocator` rejects a different owner. `DoubleFree` rejects a stale
  epoch, slot or generation. Each release gives its slot a fresh generation.
  Reset advances the epoch and renews the owner before the epoch could wrap.
