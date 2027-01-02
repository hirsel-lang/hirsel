# Option

[API overview](../API.md). [Operations and contracts](../option.hirsel).

This module extends core's Option operations (`unwrap`, `is_some`, `is_none`,
`unwrap_or`, `copied`).

`unwrap_or_else(take x, f)` returns the present payload on `Some`, or evaluates
the scoped callback `f` on `None`. Because `None` carries no payload to drop,
it places no `noalloc_drop` bound on `T` and accepts owned types such as
`String` and `List`. The callback is not called when `x` is `Some`.
