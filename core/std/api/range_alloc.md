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
including a reserved slot for absent links. There can be at most one more
gap than live ranges, so even an aligned split fits through the nth live
allocation. Further requests can succeed while slots remain.
`try_new` and `try_with_max_allocations` return `Error(Capacity)` on refusal.

## Placement and retirement

`alloc(mut a, size, align)` reserves exactly `size` bytes at an aligned
offset. The allocator chooses a best fit by size class. Callers must allow
any aligned placement. Leading padding and the trailing remainder stay free.

Two levels of bitmasks index free lists by length. Sizes 1 through 15 have
individual bins, then each doubling has eight subdivisions. In O(1) the
allocator finds the first occupied class whose lower bound covers
`size + (align - 1)`. If only part of a class meets that bound, the cached
largest gap can supply the fit. When the bound overflows or no gap reaches
it, the allocator checks actual padding in candidate gaps. This can take
O(number of gaps) and finds even an already aligned gap of exactly `size`.

`largest_free` always returns the exact largest length before alignment in
O(1). When allocation consumes or splits the cached maximum, it scans only
the highest remaining occupied bin to refresh that value. Many gaps can
share that bin, so allocation has a linear worst case.

A separate list keeps neighbours in address order. `free` merges both
adjacent gaps immediately. `grow` preserves live offsets and extends the
last gap or appends one. `reset` invalidates every handle, keeps the pool
and restores the full extent. All three take O(1), as do `capacity`, `used`
(sum of live sizes), `available` (sum of gaps), `offset` and `size`.
All operations after construction are `noalloc`.

## Refusals

Errors leave all ranges and accounting unchanged.

- `ZeroSize` takes precedence over `InvalidAlignment` (zero or a non-power of two).
- If nothing fits, `Overflow` means an aligned start or requested end would
  exceed `u64` in the last gap. Otherwise the result is `OutOfSpace`.
- `NodeLimit` means the chosen gap needs more split slots than remain, or
  growth needs a new tail slot. `InvalidGrowth` rejects shrinkage.
- `WrongAllocator` rejects a different owner. `DoubleFree` rejects a stale
  epoch, slot or generation. Each release gives its slot a fresh generation.
  Reset advances the epoch and renews the owner before the epoch could wrap.
