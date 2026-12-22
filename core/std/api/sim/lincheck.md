# std.sim.lincheck

[API overview](../../API.md). [Operations and contracts](../../sim/lincheck.hirsel).

`check(history, initial, step, bounds)` checks whether a concurrent history
has a sequential explanation. Start with `new()` and call
`record(mut history, key, invoked, input, completion)` for each operation.
Use a common time axis across clients. You can record operations in any order.
A definite return strictly
before another invocation orders the two operations. Equal timestamps
overlap. A return earlier than its own invocation yields
`InvalidHistory(operation)`, which takes precedence over every other verdict.

A history in which no operation has a definite response yields `Vacuous`,
whatever the bounds. This covers an empty history and one whose operations are
all `Indeterminate`. A key without a definite response adds no constraint when
another key has one.

Use `Returned(time, output)` for a definite response and `Indeterminate` for
an in-flight call, a crash or a timeout with unknown outcome. An indeterminate
operation may take effect at or after its invocation, even after the caller
saw the timeout. The checker may also omit it. The model's output for that
operation is unconstrained by the history.

Supply a deterministic sequential spec as `own fn(S, I) -> (S, O)`. It
returns the next model state and expected output. Model states and outputs
use exact key equality. Each key starts at `initial`. Use a
single key such as `()` for an object with cross-operation invariants, such
as one FIFO queue. Separate keys require independent state and operations.

The checker uses Wing–Gong–Lowe search. It tries operations invoked before
the first outstanding return and remembers failed branches by their
linearized operation set and model state. The checker takes no capabilities.
`Bounds.steps` limits Hirsel execution steps and `Bounds.bytes` limits
allocation during the check, including spec calls. `Bounds.states` limits
memo entries per key. Exhausting a bound yields `Incomplete` with the
limit that was reached.

`NotLinearizable` identifies an outstanding return at a dead end. Its
`operation` is the index returned by `record`, so it also identifies the
failing key. `completed` counts previous definite responses
explained on that branch within the key. The diagnostic describes one
explored branch. The verdict requires exhausting every possible branch
for that key.
