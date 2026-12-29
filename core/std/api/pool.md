# Pool

[API overview](../API.md). [Operations and contracts](../pool.hirsel).

A Pool is an opaque owner of generational slots with a plain Id containing
its Unique identity, slot index and generation. Every access checks all three;
a wrong identity returns WrongPool and a removed generation returns Removed.
A `Columns` row holds a generation and either an owned value or a free-list
link. The generation column lets stale handles fail before reading the value
column. Growing the pool admits both columns together. Removal allocates
nothing, and `next` still walks live values in slot order.
Removal increments the generation; a slot at the maximum generation is retired.
Cleaning the pool cleans its live values. Pool itself cannot be cloned.
`is_empty` checks the live count even when the pool has reusable slots.
