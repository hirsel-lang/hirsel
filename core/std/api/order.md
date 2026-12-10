# Order

[API overview](../API.md). [Operations and contracts](../order.hirsel).

Comparisons use the `ordered` bound and core's Less, Equal and Greater values.
All operations declare `noalloc`.
`cmp` delegates to core's `compare`. `min`, `max`, `reverse` and `then` work over ordered scalars and
compositions. Scalar comparison is constant work; sequence comparison visits the
common prefix until the first difference or the shorter sequence's end.

`key_u64`, `key_i64` and `key_f64` return unsigned keys whose order matches the
numeric order of the input type. Both float zeros share a key. All NaNs share
the greatest key. Encode the keys big-endian to preserve unsigned order in bytes.

`clamp[T: ordered + plain](x, lo, hi)` returns lo for x below lo, hi
for x above hi and x otherwise. It fails with `Fail` for inverted bounds
and uses at most three ordered comparisons.
