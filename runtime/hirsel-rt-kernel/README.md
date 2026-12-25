# Hirsel runtime kernel

The [unified runtime](../README.md) supplies all 303 kernel and core ABI
names on Linux x86-64, Linux arm64 and Darwin arm64. The kernel's [bare
sources](bare) contribute 252 exports. [Scheduled entry points](scheduled),
[stream adapters](host) and [platform units](platform) complete the process
ABI with the sibling core, host and TLS packages. The [inventory](symbols.tsv)
records the Linux x86-64 definitions and their owners. Names in the external
category can have different signatures from capability calls.

Build the [native test driver](../hirsel-native-tests/README.md) and
`kernel-direct`, then run these checks from the repository root.
The [archive tests](../hirsel-native-tests/inventory.hirsel) check the inventory,
slots, observation callbacks, cross-thread readiness, charge reports and worker
timing. The [program tests](../hirsel-native-tests/programs.hirsel) exercise
bare probes, a native object and ordinary programs in development and release builds.

```sh
"$d/launch" "$d/driver" "$d" archives "$H"
"$d/launch" "$d/driver" "$d" programs "$CLI"
```

The [step probe](tests/programs/steps.hirsel) checks both sides of MEM-30.
A zero-step parent fails before entering `spawn_unit`. With one step it
pays for the call, the helper inherits zero and its first callback fails
with OutOfTime. Exit 69 signals that both checks passed.

## Runtime contracts and limits

* Install immutable process-lifetime [code](bare/slots.hirsel) and
  [observer](bare/observers.hirsel) callback tables once before concurrent
  use. The pack provider validates loader identity, signatures and pool
  membership. Retain must be non-reentrant and preserve a live image.
  Every successful dispatch owns a pin until dispatch end. With no provider,
  static descriptors work, dynamic loads return Unsupported and observers
  have no sink. Instance release is scoped to the attached task provider.
* The [readiness registry](bare/readiness.hirsel) owns one row per armed
  operation until consumption, cancellation or context retirement. The
  caller reports which stack and frame backing it retains. Channel, task
  join, task drop and foreign waits [park](bare/parking.hirsel) their fiber
  or root until its peer wakes it. Clock sleeps, waits on a handle in use
  and every taped or simulated wait still yield and recheck. Yielded units
  resume in FIFO order. At most four helper threads, started on demand, run
  [foreign calls](bare/foreign.hirsel); further calls queue. The scheduler defaults to two workers
  and honors the configured pool size. Recording and replay use logical
  task identities. Reactor-wide fairness and affinity remain open.
* Memory reports track root reservations, phase labels and charge peaks.
  Retained memory, region slack and per-scope attribution remain outside
  this implementation. The service tests exercise the pinned core's
  supported simulation and recording modes, including explicit refusal of
  unsupported Unit recording. Full production runtime parity and compiler
  cutover are separate from ABI coverage.
