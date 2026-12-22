# Failure

[API overview](../API.md). [Operations and contracts](../failure.hirsel).

`Failure[E]` carries an operation's typed error together with the cleanups that
failed after it. `primary` keeps the error the caller matches on. `effect` says
what the operation left behind: `Unchanged`, `Committed`, or `Possible` when the
outcome is unknown. It makes no claim about durability.

Start with `new(take primary, effect)` and call `add(mut f, step, path, reason)`
for each cleanup that fails, in the order they run. A failed cleanup never
replaces `primary`. `add` keeps the first 16 failures and the first 512 bytes of
each field, cut at a UTF-8 boundary. Past either limit it sets `truncated`.
Keep running the remaining cleanups after the limit.

`effect_name` returns `none`, `committed` or `possible`. `context(f)` renders one
line for each cleanup failure, and a last line if any were truncated. Each line
starts with a newline, so the result can follow a separately rendered primary
error. It is empty when every cleanup succeeded.
