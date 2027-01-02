# Result

[API overview](../API.md). [Operations and contracts](../result.hirsel).

This module extends core's Result operations. `map_err` converts only the error
through a scoped callback and passes Ok through unchanged. Error propagation
requires the function's exact error type; `?=>` and `match` convert the rest.

`unwrap_or` takes the result and an eagerly evaluated fallback. It returns
the success payload or the fallback on error. `unwrap_or_else(take r, f)`
returns the success payload on `Ok`, or moves the error payload into the scoped
callback `f` on `Error`; it is lazy and places no `noalloc_drop` bound on `T` or
`E`. `ok` takes the success payload as an option, and `err` takes the error
payload as an option. `unwrap_or`, `ok`, and `err` drop the unused value, so
both payload types must satisfy `noalloc_drop` and those three operations
declare `nofail`.
