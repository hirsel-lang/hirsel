# lock

`std.lock.inventory(input, limits)` takes the bytes of a workspace lock and
`std.data.Limits`. It returns `Result[std.lock.Inventory, std.lock.InventoryError]`
without a grant, file lookup, locator resolution or compiler call. The same
`pkg_v1.Lock` schema and validation rules govern the package tools. A
`Document(report)` retains decoding, duplicate-key, validation and limit errors.
The reader checks the full graph before returning any rows. A dangling reference
is `Missing`, a repeated directory or digest is `Duplicate`, and an invalid
graph, including a cycle or a disconnected component, is `MalformedGraph`.

`locals` starts with directory `.`. Its `identity` is `None` for a workspace
without a root package. Other local directories follow in lock order. Each
package has a `Some(name@major)` identity. A coalesced member retains its
`exact_root` and stays local. The `pins` list contains each published
identity reachable from any member without passing through a toolchain row,
in lock order. Both kinds of digest use 64 lowercase hex digits. Obtain
canonical content separately and supply it with the root as a
`compiler.LibraryEntry` for verification by `compiler.open_workspace`.

`std.lock.publication_pins(input, limits)` runs the same `pkg_v1.Lock` decoding
and full-graph validation as `inventory`, returning
`Result[List[std.lock.Pin], std.lock.InventoryError]` without a grant, file
lookup, locator resolution or compiler call. Unlike `inventory`, whose `pins`
stop at `Toolchain` rows to match compiler workspace queries and
`require_coverage`, `publication_pins` returns every validated `Published`
`(identity, root)` row in lock order, including pins reachable only through
`Toolchain` rows. Each published pin appears once even when reachable through
both a member path and a toolchain path, and uses the same canonical
`name@major` identity and 64-digit lowercase hex `root` spelling.

`std.lock.require_coverage(scope, workspace, masks, members)` checks that the
compiler covered those exact rows. Give the inventory, the supplied workspace
directory, any explicitly masked directories, and `Some(view answer.members)`
from a workspace query or `None` after refusal. It maps `.` to the supplied
directory, prefixes other local directories with it and matches pins at
`@<root>`. A mask returns `Masked`. Absent answers and incomplete member
coverage return `Unavailable`. A missing, repeated, extra or mismatched
row returns `Missing`, `Duplicate`, `Unexpected` or `WrongIdentity`.
Success checks the answer's scope only. The caller still checks its revision
and query resolution.
