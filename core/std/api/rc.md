# Rc

[API overview](../API.md). [Operations and contracts](../rc.hirsel).

This module extends core's `rc` operations for `Rc[T]` with `T: shareable`.

`update(mut h, f)` calls `f` once with a mutable view of the payload and returns
its result. A unique holder updates in place. A shared holder gets a copy first,
so other holders keep the original payload. `update_with(mut h, clone_shared, f)`
uses the caller's copy function for shared payloads. If copying or allocating
the replacement raises `Capacity`, `h` is unchanged and `f` has yet to run.

`into_owned(take h)` consumes the holder and returns its payload, moving it out
when unique and cloning it when shared. `into_owned_with(take h, clone_shared)`
calls the supplied copy function once in the shared case. Both `_with` operations
skip the copy function when the holder is unique.
