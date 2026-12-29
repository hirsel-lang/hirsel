# Ordered persistent map

[API overview](../API.md).

`std.omap.OMap[K: ordered + shareable + send, V: shareable + send]` is a
persistent B+ tree with maximum fan-out 32 and minimum non-root occupancy 16.
`new` allocates nothing, `snapshot` shares the root in O(1) without allocation,
and `len` reads its entry count. `get`, `first` and `last` borrow one version.
An update returns a new version while every held version retains its contents.
The types decide how a node holds its entries. A key is flat when `plain[K]` holds and it is
at most 16 bytes. Every node then keeps its keys in one list: a leaf its entries' keys, a branch
the least key of each child. When V is plain and at most 64 bytes as well, a leaf keeps its values in
a second list and an entry has no allocation of its own. Any other leaf holds a contiguous list
of Arc[Entry[K,V]] rows, beside its flat keys if it has them, and path copying
shares each unchanged row without copying its key or value. Unique node
holders keep in-place editing, including the left half of a split. Branches whose keys are not flat
share an Arc of separator holders while boundaries stay unchanged. New
separators retain their minimum leaf row; decoded separators retain the
supplied key in an Arc, preserving the decoder's exact input. Rebuilding
separators shares these holders without copying payloads. Branch search uses
an upper bound and leaf search uses a lower bound. Both search
a flat list for its last key at or below the wanted one, without a jump on key order.
Splits and merges copy or move flat entries and share row holders. Resources fail the ordinary `shareable` bound.
Versions are sendable; last-holder release frees unreachable nodes and payloads
through the existing constant-stack Arc worklist.

`insert(mut ids,m,take k,take v)` and `remove(mut ids,m,k)` path-copy, split, merge or
redistribute O(log n) nodes, at most 32 holders per node. `ids` is the writer's
last issued u64, shared across all branches. Every new node receives the next
id after its children; an exhausted counter raises checked Overflow. Both forms
borrow m, so a raised Capacity leaves the input version valid. Failed attempts
may consume ids, which must never be reused. Insertion moves the key and value
into the leaf's lists or into one shared row.

`remove_sorted(mut ids,m,keys)` removes every key of a strictly increasing
list in one pass and borrows m. Each changed leaf uses a removal mask to copy
contiguous runs of surviving entries in order. At each level `join_level`
merges or redistributes short neighbours as it packs the surviving siblings.
The last packed node may be joined again when the next sibling is short.
Absent keys are ignored. When all are absent the result shares m's root and
issues no ids. Capacity leaves m valid.

`insert_owned(mut ids,take m,take k,take v)` is a separate consuming update.
At a unique Arc, `arc.with_unique` lends the payload for in-place edits.
An overwrite whose entire path is unique completes without allocation when the leaf
holds its values or the row is unique too. An insertion into a flat leaf allocates only
when a list must grow; into any other leaf it also allocates the new row.
The node stays allocated, including the left half of a split; a split allocates
only the new sibling. Shared nodes use path copying. Branches whose keys are not flat retain
their shared separator block while boundaries stay unchanged and rebuild it when they change.
Capacity consumes the draft m. Keep an independent snapshot for rollback.
Every held version and its node ids stay unchanged.

`remove_owned(mut ids,take m,k)` consumes the map and produces the same ids,
shape and separators as `remove`. While the tree contains decoded separators,
it calls `remove` to match both the separator holders and the list capacities
charged to the result.

Otherwise it edits unique nodes on the search path through `arc.with_unique`.
A short node trades or joins entries in place with a unique sibling. When
every touched node is unique, only a list that must grow or a shared separator
block allocates. A shared node is path copied, and a short node beside a shared
sibling is rebuilt with it. Held versions stay unchanged. A missing key issues
no id. Capacity consumes the draft m. Keep an independent snapshot for rollback.

Both insert forms return `(map, Option[Replaced[K,V]])`. New keys return
`None`. Replacements return the value that was stored before the update, from
the insertion descent without a second lookup. Read it with
`replaced_value(old) -> View[V] in old`. The opaque, sendable result holds a flat value
itself, moves the old value out of a unique row, or
retains just the old shared row through its Arc, independently of its leaf.
It allocates no box and clones no owned payload. Snapshots keep their previous values. A caller
uninterested in the entry can drop the second tuple field.

| form | map input | success | Capacity | reason today |
|---|---|---|---|---|
| insert | borrowed | new map, optional old value holder | input map remains valid | persistent update while retaining a version |
| insert_owned | taken | new map, optional old value holder | draft consumed | in-place edits through arc.with_unique |
| remove_owned | taken | new map | draft consumed | in-place edits through arc.with_unique |

`range(m, lower, take upper)` accepts `Unbounded`, `Included(k)` or
`Excluded(k)` endpoints and returns an owned, sendable `Cursor` that pins its
version. Its `CursorPath` holds eight ancestor frames inline. Deeper trees
reserve space for the remaining frames once. The cursor seeks in O(log n)
and uses iterative loops for both seeking and walking between leaves.
`range_reverse(m, take lower, upper)` seeks from the upper bound and walks the
same interval in descending order. `next(mut cursor)`
returns `Option[(K, V)]`. It copies just that row. A raised Capacity leaves
the row unconsumed. Traversing k rows costs O(k + log n) node work and the cost
of copying their payloads. Inverted bounds yield an empty cursor. A cursor
can outlive its originating map and move to another task.

`count(m, lower, upper)` uses subtree sizes to return the number of keys in
the requested interval. It visits O(log n) nodes and allocates nothing.

`nth(m, i: u64) -> Option[(K, V)]` selects the entry at zero-based rank `i`
in ascending key order. It returns `None` when `i >= len(m)`. It uses subtree
sizes to visit O(log n) nodes and copies only the selected key and value.
A refused copy raises Capacity.

Checkpoint writers use `root` for an Arc holder and `node_id`, `node_level`,
`node_count`, `node_len`, `node_key`, `node_value`, `node_child` for individual
nodes. Node level is zero at leaves. Leaf count is the number of key/value
pairs; branch count is the number of children and their minimum keys. Keys,
values and children outside their count return None. Branches have no values;
leaves have no children. A node has stamp, depth, size, its cached storage, flat key, flat value
and row-holder lists, a child-holder list and an optional shared separator list. The logical node
charge is 160 bytes, plus list backing capacities. An entry held in the leaf costs its bytes in the
two flat lists and nothing else, so a full u64/u64 leaf charges 672 bytes: 160 for the node, 256 for
its keys and 256 for its values. `storage_charge` ignores the supplied widths for such a map. Each
row pays one counted allocation for K and V and their owned payloads; shared holders never charge
those payloads again. Consuming updates reserve spare leaf slots explicitly; fan-out by count stays 32.
Checkpoint views expose keys and values independently of how a leaf holds them.

A checkpoint cutoff can skip a whole subtree whose id is already persisted.
`leaf(id,keys,values)` and `branch(id,low_keys,children)` borrow the input
lists and construct decoded nodes with recorded ids, without rechecking tree
invariants. The decoder must provide the documented shape. Capacity leaves the
input lists unchanged. `from_root(take optional_root)` publishes the tree in
O(1). Loading is eager and bottom-up, O(n) nodes plus payload bytes. There are
no disk, codec or unloaded-child operations in omap.

`from_sorted(mut ids,keys,values)` builds bottom-up in O(n) payload work without
path copies. Its borrowed input lists stay unchanged on Capacity. Like the
node constructors, callers supply the invariant: strictly increasing keys
and equally many values. It balances the last groups to retain minimum
occupancy 16, stamps children before parents, and preserves the same node views.

`graft(mut ids,base,lo,hi,replacement)` replaces `[lo, hi)` with a sorted tree
whose keys are all in that interval. Both trees are borrowed. Unchanged subtrees
stay shared. The caller supplies ids after every root it passes. Fresh paths
receive new ids and Capacity leaves the input trees valid.

`scan_storage_charge(m,key_bytes,value_bytes)` traverses a tree without allocation
and computes the same MEM-24 total as the cached `storage_charge` in O(n) node work.
