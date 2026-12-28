# Local request and reply

[API overview](../API.md) · [Operations](../request.hirsel)

Use a channel of `Request[Q, R]`. The receiver takes the payload and calls
`std.request.answer(take reply, take value)` once. Dropping the reply closes
the answer channel. If the caller has left, `answer` returns `Closed(value)`.
The receiver can finish work even when it can no longer deliver its answer.

`ask` waits for room and then waits without limit for an answer. Its only
unknown outcome is `Unknown(Dropped)`. For an inbox with several answer
types, give each variant its own `Request[Q, R]`. Pass `ask_variant` a
constructor that puts the entire request in that variant and its inverse.
The inverse runs only when admission fails.

`try_ask_until` tries once for room. The deadline bounds the reply wait
only. Even an expired deadline can enqueue work. A worker that must skip
expired work needs a deadline in the payload and must check it before
starting. A queued answer can win the receive even at expiry.

`try_ask_variant_until` has the same admission and reply-wait behavior for a
mixed inbox. Give it a constructor that wraps the complete request in one
variant and its inverse. The inverse runs only when admission fails, so a
rejected payload can be returned without waiting. An admitted request remains
in the inbox after a timeout.

| Result | What the caller knows |
| --- | --- |
| `Error(Full(q))` or `Error(Closed(q))` | Nothing was admitted. Only the immediate form can return `Full`. |
| `Ok(Answered(r))` | The receiver returned `r`, which may itself be a domain error. |
| `Ok(Unknown(Dropped))` or `Ok(Unknown(TimedOut))` | The receiver could have committed the effect. |

For example, after `Error(Full(take q))`, a caller willing to wait can use
`std.request.ask(to, take q)`. This builds a fresh request and reply endpoint.
Never resend after `Unknown` without an idempotency key and a provider that
honors it. The library never retries. Cancelling the caller after admission
leaves the work with the receiver.

Each attempt allocates one capacity-one channel for the answer under the
caller's byte limit. Setup can fail with `Capacity` before publication.
The operations use normal channel charging and cancellation points and
start no tasks. They require no additional grants.
