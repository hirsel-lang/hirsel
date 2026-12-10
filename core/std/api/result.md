# Result

[API overview](../API.md). [Operations and contracts](../result.hirsel).

This module extends core's Result operations. `map_err` converts only the error
through a scoped callback and passes Ok through unchanged. Error propagation
requires the function's exact error type; `?=>` and `match` convert the rest.

`unwrap_or` takes the result and an eagerly evaluated fallback. It returns
the success payload or the fallback on error. `ok` takes the success payload
as an option, and `err` takes the error payload as an option. Each operation
drops the unused value.
Both payload types must satisfy `noalloc_drop`. The three operations declare
`noalloc`.
