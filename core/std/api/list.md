# List

[API overview](../API.md). [Operations and contracts](../list.hirsel).

This module extends core's List operations; Bytes is List[u8], so the helpers
also apply to byte lists. A list owns a 24-byte header and a capacity-sized block
charged to the limit where it was made. Growth reserves max(needed, 4, 2 * capacity)
before refunding the old block. Removal does not shrink or allocate.
Returned element views anchor to and freeze the list. Bounds checks and refused
growth precede mutation as stated in each source contract.

A refused growth raises `Capacity`; the element passed to `list.push`
is cleaned with the unwound frame. `list.try_reserve` returns the refusal as a
value for inline recovery. Plain elements may be passed as `x` without `take`.

## Writing into spare bytes

Use [`bytebuf.write_within`](../../core/bytebuf.hirsel) for a decoder that
needs to read its own output or overwrite the end of a previous vector.
Call `list.reserve(mut out, room)` before entering a `noalloc` kernel if the
buffer might need to grow. The window itself never grows or fills the buffer.

```hirsel
fn repeat_block(mut out: Bytes, block: Simd[u8, 16]) -> bool noalloc {
    let result = bytebuf.write_within(
        mut out,
        32,
        scoped fn(mut w: bytebuf.Window) noalloc {
            assert(bytebuf.set_lanes(mut w, 0, block))
            let back: Simd[u8, 16] = list.lanes(bytebuf.written(w), 0)
            assert(bytebuf.set_lanes(mut w, 16, back))
            bytebuf.truncate(mut w, 29)
        },
    )
    result == Some(())
}
```

All offsets start at zero after the original list. `bytebuf.limit(w)` is
the requested room. `bytebuf.written(w)` borrows only the contiguous bytes
written so far. Index it or use `list.lanes` on it. If fewer than 16 bytes
are available for a back-reference, copy a shorter range with
`bytebuf.copy_within` and repeat from the enlarged prefix.

`bytebuf.set_byte`, `set_lanes` (16 bytes), `copy_from_slice` and
`copy_within` take `mut w` and return false without changing anything for
a gap, an overrun or a source outside the written prefix. Write lanes in
increasing order when extending. Rewrites keep the longer prefix.
`bytebuf.truncate` discards speculative bytes and cannot extend the prefix.

Insufficient spare capacity returns `None` without calling the kernel.
Every normal return appends just the written prefix and returns `Some(result)`,
including `Some(Error(e))`. For rollback on a decoder error, truncate the
window to zero before returning it. For append-only transactions that roll
back automatically on error, use `bytebuf.within`. An unwinding failure
during the window drops the backing and leaves the destination empty.

## Byte ranges

```hirsel
pub fn u32_be(b: Bytes, at: u64) -> Option[u32] noalloc
pub fn u32_le(b: Bytes, at: u64) -> Option[u32] noalloc
pub fn u64_be(b: Bytes, at: u64) -> Option[u64] noalloc
pub fn u64_le(b: Bytes, at: u64) -> Option[u64] noalloc
pub fn find_byte(xs: Bytes, start: u64, end: u64, byte: u8) -> Option[u64] noalloc
pub fn find_byte2(xs: Bytes, start: u64, end: u64, a: u8, b: u8) -> Option[u64] noalloc
pub fn find_byte3(xs: Bytes, start: u64, end: u64, a: u8, b: u8, c: u8) -> Option[u64] noalloc
pub fn find_byte4(xs: Bytes, start: u64, end: u64, a: u8, b: u8, c: u8, d: u8) -> Option[u64] noalloc
pub fn byte_mask(xs: Bytes, start: u64, end: u64, byte: u8) -> u64 noalloc
pub fn byte_mask4(xs: Bytes, start: u64, end: u64, a: u8, b: u8, c: u8, d: u8) -> u64 noalloc
pub fn append_byte_offsets(mut out: List[u64], xs: Bytes, start: u64, end: u64, byte: u8)
```

`list.u32_be`, `list.u32_le`, `list.u64_be`, and `list.u64_le` read a big- or
little-endian integer starting at `b[at]` from owned `Bytes` or a borrowed
`View[Bytes]`. Unlike core `list.word_be` and `list.word_le`, they return `None`
when fewer than 4 (or 8) bytes remain or `at` is out of range, without raising
`Bounds` or allocating.

These operations check the entire half-open range `xs[start..end]` before
returning a match or appending anything. They raise `Bounds` if `start > end`
or `end > list.len(xs)`. Indices are relative to `xs`, even when it is a slice.
Repeating a needle has no effect.

`list.find_byte` through `list.find_byte4` return the first index matching
any needle, or `None` on an empty range or a miss. `list.rfind_byte` finds the
last match for one byte. `list.count_byte` counts all matches for one byte.

`list.byte_mask` and `list.byte_mask4` examine the first 64 bytes of the range
or the whole range if shorter. Bit `i` is set exactly when `xs[start + i]`
matches any needle in that window. Unused bits are zero. An empty window
or a miss returns zero. For example, `list.byte_mask(b"x,a,b", 1, 5, b',')`
returns `5`. For each nonzero mask, `int.trailing_zeros(mask)` gives the
next relative offset and `mask &= mask - 1` removes it. Advance the window by
64 bytes once the mask is empty.

`list.append_byte_offsets` appends every matching index in increasing order,
preserving the existing prefix of `out`. An empty range or a miss leaves
`out` unchanged. The scan takes one pass and grows the list only when needed.
For example, `list.append_byte_offsets(mut lines, text, 0, list.len(text), 10)`
appends the offsets of all LF bytes. Use `list.clear(mut lines)` to reuse
the allocation for another input.

## Other operations

`list.starts_with` compares the list with a prefix of the same element type.
`list.ends_with` compares a suffix. `list.find_slice` finds the first contiguous
match and returns its element index. The empty needle matches at index zero.
`list.find_bytes(xs: Bytes, start: u64, needle: Bytes) -> Option[u64]` returns the
absolute index of the first match in `Bytes` at or after `start`. Any byte value may
occur in either argument. The empty needle matches at `start`, and `start` past the end
raises `Bounds`. It takes time linear in the bytes searched plus the needle, whatever
they hold; `string.find` is the same search over text.
`list.byte_hits(needle: Bytes) -> ByteHits` starts a search for every match in one
haystack, and `list.next_hit(xs, needle, mut hits, from)` returns the first match at or
after `from`. It answers as `list.find_bytes` would, but matches near each other share
one scan. Continue one byte after a match to include those that overlap it.
These searches allocate nothing.

`list.is_empty` checks the length. `list.filled(n, x)` admits room for n plain
elements and initializes each to x. `list.partition_point(xs, ctx, before)`
finds the first false element in a true prefix followed by a false suffix.
It calls the supplied non-capturing function with the element and context
O(log len) times. It returns the length when every element satisfies the predicate.

`list.sort` sorts in place without preserving the order of equal keys. It runs
in O(len) on nondecreasing or strictly descending input and O(len log len) in
the worst case. A failing comparator or one that does not give a total order
leaves every original element in the list. Use core's `list.sort_ordered(mut xs)`
for the natural order. It sorts fixed-width integers without allocating and
uses the stable comparison sort for other ordered types.

`list.sort_strings` and `list.sort_bytes` keep equal keys in input order and
compare unsigned bytes, including embedded zeros. A proper prefix sorts first.
The string order is UTF-8 byte order. For large unordered inputs these sorts
skip each group's common prefix and distribute indices by the next byte.
The two index buffers use eight bytes per element together, rounded up to
eight bytes per buffer. Small inputs, long initial runs and lists beyond
the 23-bit index range can use the regular stable sort and its scratch.

`list.is_sorted(xs)` and `list.is_sorted_by(xs, before)` report whether no
element is less than its predecessor, the order the sorts produce; equal
neighbours count as sorted. They stop at the first descent. `list.dedup(mut xs)`
keeps the first element of each run of equal neighbours, and
`list.dedup_by(mut xs, same)` lets the caller group neighbours. `same(kept, next)`
compares the next candidate with the last kept element, so a run is judged
against its first element. Sort first to remove every duplicate. Both allocate
nothing, keep order and clean removed elements; a failing callback leaves every
original element in the list exactly once.

```hirsel
fn unique_hosts(mut hosts: List[String]) {
    list.sort_stable(mut hosts, fn(a: String, b: String) -> Order { order.compare(a, b) })
    list.dedup_by(mut hosts, fn(a: String, b: String) -> bool { string.eq_ignore_ascii_case(a, b) })
    assert(list.is_sorted(hosts))
}
```

`list.map(mut out, xs, f)` and `list.try_map(mut out, xs, f)` call their
callbacks in list order and append the results to `out`, reserving room for
`len(xs)` more elements first, so an `out` sized for them does not grow. A refused reservation raises `Capacity` before the
callback runs. `map` cannot collect views. `try_map` stops at the first
`Error` and returns it, with `out` truncated back to its entry length. A `?` within the callback exits only that
callback. Both operations accept scoped callbacks that may wait. With a known
non-waiting callback, mapping does not introduce a wait.

`list.filter_map(mut out, xs, f)` calls `f` once per input in order and
appends the values inside `Some`, skipping `None`. It keeps the prefix of
`out` and needs no list of selected inputs. It reserves room for
`len(xs)` additional results before the first call, even if few results
will be kept. A refused reservation leaves `out` unchanged. The callback
can itself allocate or fail, and earlier results stay appended if it fails.

Core's `list.append` copies plain elements. `list.append_owned(mut xs, take ys)` moves any
elements, such as strings, to the end of `xs` in order, and grows `xs` at most once.

`list.retain` tests each element once in order and keeps matches without
allocating. It leaves the prefix before the first rejection in place and cleans
removed elements after the last predicate call. A failing predicate leaves
every original element in the list exactly once, in unspecified order. The
predicate cannot capture the list.

`list.find` and `list.position` stop at the first match, returning a view or
an index respectively. Both return `None` if no element matches. The view
freezes the list while it lives. Use `position` to find an element for mutation
because Hirsel has no mutable views.

Core's `list.prefetch(xs, i)` hints that `xs[i]` will be read soon, as
`__builtin_prefetch` does in C. An index past the end does nothing; the call never
fails, allocates nothing and takes no step. Issue it a few iterations ahead of the
read it serves, for example for the children of a heap node before descending.

`list.any` stops at the first match and returns `false` for an empty list.
`list.all` stops at the first nonmatch and returns `true` for an empty list.
These helpers accept non-plain elements and pass them to callbacks by view.

A fixed-size plain array can use the same search routines without copying its
storage. The list view borrows the array for the duration of the search.

```hirsel
fn find() -> Result[u64, u64] {
    let sorted: Inline[u64, 4] = [2, 4, 8, 16]
    list.binary_search(inline.as_list(sorted), 8u64)
}
```

Use `inline.from_bytes` to copy a byte list into fixed-size storage. The result
is `None` when the source has a different length.

```hirsel
fn fixed_bytes(bytes_in: Bytes) -> Option[Inline[u8, 4]] noalloc {
    inline.from_bytes(bytes_in)
}
```
