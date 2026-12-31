# Guest

[API overview](../API.md). [Operations and contracts](../guest.hirsel). [Default limits](../guest-limits.hirsel).

`DEFAULT_EVALUATE_STEPS` (`50000000`), `DEFAULT_EVALUATE_BYTES` (`16777216`),
`MAX_EVALUATE_STEPS` (`1099511627775`), and `MAX_EVALUATE_BYTES` (`536870912`)
hold the shared evaluation defaults and bounds, checked by
`check_evaluate_steps` and `check_evaluate_bytes`.

Passing `0` to either check returns `true` and disables evaluation under the launch
settings. `compiler.evaluate` has a separate contract and rejects a zero step or byte
limit, so a caller that invokes the compiler directly must provide a positive bound.

`guest.evaluate(k, guest, abi, input, step_limit, byte_limit)` runs one call of
a guest export `fn(I) -> O nowait` through `compiler.evaluate`
([PACK-3](../../../docs/spec/packing.md#guest-source)). `I` and `O` are `codec`
types: the caller's `input` is encoded with `codec.of[I]()` and the reply decoded
with `codec.of[O]()`. The worker runs `guest.adapt` over the export on the
validation-hook executor, so decoding the argument and encoding the result count
in the evaluation's steps and bytes, and those steps are charged to the caller's
step bound. An input that does not encode, or a `step_limit` or `byte_limit`
over the designation's `evaluate_steps` or `evaluate_bytes`, returns
`Refused(Limit(Input))`. The canonical stops are `Compute(OutOfTime)` at the step
limit, `Memory` at the byte limit and `Failed` with the guest's cause chain.

`guest.adapt(export, input)` is that adapter: it decodes `input`, calls
`export` and returns the encoded result. An input that does not decode fails
the call. Programs call `evaluate`, not `adapt`.
