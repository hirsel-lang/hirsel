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

`list.find_byte` returns the first absolute byte index in a checked range.
`list.find_byte2`, `list.find_byte3` and `list.find_byte4` accept several byte values.
`list.count_byte` counts every occurrence of a byte in a checked range.
`list.starts_with` compares the list with a prefix of the same element type.
`list.ends_with` compares a suffix. `list.find_slice` finds the first contiguous
match and returns its element index. The empty needle matches at index zero.
`list.find_bytes(xs: Bytes, start: u64, needle: Bytes) -> Option[u64]` returns the
absolute index of the first match in `Bytes` at or after `start`. Any byte value may
occur in either argument. The empty needle matches at `start`, and `start` past the end
raises `Bounds`. It takes time linear in the bytes searched plus the needle, whatever
they hold; `string.find` is the same search over text.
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
callback. Scoped callbacks cannot wait. Use a `for` loop for waiting
calls.

`list.retain` keeps matching elements in order without allocating. It cleans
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
All seven helpers accept non-plain elements and pass them to callbacks by view.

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
