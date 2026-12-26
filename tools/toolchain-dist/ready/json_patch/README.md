# JSON Patch

The pure Hirsel package `hirsel.ai/json_patch@1` depends only on std.
Bind it as `json_patch` with a workspace `Path` dependency.
Both operations borrow [JSON documents](../../../../core/std/api/json.md).

`json_patch.apply(r, input, operations)` applies an RFC 6902 array in order.
Its `add`, `remove`, `replace`, `move`, `copy` and `test` operations take
RFC 6901 pointers. The empty pointer addresses the root. Array additions
insert before the given index or append at the array length or `-`.
A move resolves its destination after removing the source.

The function borrows both inputs. It edits a private tree and publishes the
result into `r` after all operations have succeeded. `Ok(None)` represents
a removed root, and a later root add can restore a document in the same
patch. An error publishes nothing. Operation errors carry a zero-based index.
An operation can have extra fields. Duplicate required fields and paths to
ambiguous object members fail.

The `test` operation compares numbers by exact decimal value, strings by
decoded code points, arrays in order, and objects by their uniquely named
members in any order. Results keep number spellings, object member order and
the JSON document's nesting limit. Working allocations include the editable
tree, copies requested by the patch, and a serialization of the final result.

## Deep documents

`json_patch.apply_with(mut traversal, input, operations)` edits two
`std.json.DeepDocument` values iteratively. It returns a new document
or `None` if the final operation removed the root. The traversal's depth
limit applies to each intermediate tree, including moved and copied subtrees.
The edit arena, unescaped keys and pointer tokens, and comparison scratch
share the workspace remaining after the traversal's fixed reservation.
The final document and output bytes are charged separately.

Both calls report `json_patch.PatchError`. Compact result errors carry
`PatchResult(std.json.Error)`. Deep operations report traversal errors as
`Deep(std.json.DeepError)`, including `Depth(operation)` and
`Workspace(capacity)`. The traversal is reusable after a refusal.
