# Core library

The core library is source: one file per core module under
[`core/core/`](../../core/core/). Each file is a module ([LANG-7](language.md#lang-7-names))
of the package `core`, which differs from any other package in one power: a function there
may end at its header, and is then provided by the implementation. The checker infers suspension from a
core function's body as it does for any other function. A bodiless declaration may
wait unless its header promises `nowait` ([LANG-8](language.md#lang-8-signatures)).
This page specifies the operations' behaviour beyond those signatures.
A bodiless function that is not `pub` is visible only in its module
([PROG-2](programs.md#prog-2-visibility)) and is not part of the contract. A type declared
there with no body is built in, so its summary is the one the table below gives it.
Likewise, a `pub const` there may end at its type, `pub const os: Os`, and
the toolchain then supplies its value from the build's target; module `target`'s `os` and
`arch` are the only such constants ([LANG-20](language.md#lang-20-constants)).

A core function's body still resolves ordinary names:

```hirsel core
fn unknown() -> u64 { missing() }                       // refused: LANG-7, missing is not declared
```

| module | file | rules |
|---|---|---|
| `core` (the prelude: every core type, `fail`, `assert`, `drop`, `isolate`, `replace`, `clone`, `clone_in`, `build_in`, `build_stream_in`, `emit`, `finish`, `finish_trim`) | [core.hirsel](../../core/core/core.hirsel) | LANG-7, MEM-4, MEM-17, OWN-13, FAIL-2, FAIL-16 |
| `option`, `result` | [option](../../core/core/option.hirsel), [result](../../core/core/result.hirsel) | FAIL-2 |
| `int`, `float`, `char`, `core_decimal`, `core_ryu` | [int](../../core/core/int.hirsel), [float](../../core/core/float.hirsel), [char](../../core/core/char.hirsel), [core_decimal](../../core/core/core_decimal.hirsel), [core_ryu](../../core/core/core_ryu.hirsel) | SEM-1 to SEM-3 |
| `simd`, `inline` | [simd](../../core/core/simd.hirsel), [inline](../../core/core/inline.hirsel) | SEM-11, OWN-4 |
| `order` | [order](../../core/core/order.hirsel) | SEM-7 |
| `check`, `crc32`, `crc32c`, `crc64nvme` | [check](../../core/core/check.hirsel), [crc32](../../core/core/crc32.hirsel), [crc32c](../../core/core/crc32c.hirsel), [crc64nvme](../../core/core/crc64nvme.hirsel) | SEM-8, SEM-11, MEM-30 |
| `sha1`, `sha256`, `sha3`, `sha512` | [sha1](../../core/core/sha1.hirsel), [sha256](../../core/core/sha256.hirsel), [sha3](../../core/core/sha3.hirsel), [sha512](../../core/core/sha512.hirsel) | SEM-8, MEM-30; [SHA-512 laws](core-crypto.md#sha-512-laws) |
| `ed25519`, `p256`, `rsa`, `p384` | [ed25519](../../core/core/ed25519.hirsel), [p256](../../core/core/p256.hirsel), [rsa](../../core/core/rsa.hirsel), [p384](../../core/core/p384.hirsel) | SEM-8, MEM-30; [Signature verification](core-crypto.md#signature-verification) |
| `mldsa65`, `mlkem`, `argon2`, `ct` | [mldsa65](../../core/core/mldsa65.hirsel), [mlkem](../../core/core/mlkem.hirsel), [argon2](../../core/core/argon2.hirsel), [ct](../../core/core/ct.hirsel) | SEM-8, MEM-30; [ML-DSA-65](core-crypto.md#ml-dsa-65), [Argon2id](core-crypto.md#argon2id) |
| `box`, `rc`, `arc`, `unique` | [box](../../core/core/box.hirsel), [rc](../../core/core/rc.hirsel), [arc](../../core/core/arc.hirsel), [unique](../../core/core/unique.hirsel) | MEM-13 to MEM-18 |
| `list`, `string`, `text`, `map`, `span`, `dest` | [list](../../core/core/list.hirsel), [string](../../core/core/string.hirsel), [text](../../core/core/text.hirsel), [map](../../core/core/map.hirsel), [span](../../core/core/span.hirsel), [dest](../../core/core/dest.hirsel) | SEM-3 to SEM-6, MEM-3, MEM-4, MEM-12 |
| `charge` | [charge](../../core/core/charge.hirsel) | MEM-24, MEM-33 |
| `bytebuf` | [bytebuf](../../core/core/bytebuf.hirsel) | MEM-21, MEM-28 |
| `columns` | [columns](../../core/core/columns.hirsel) | Columns, SEM-6, OWN-9, MEM-24 |
| `deque` | [deque](../../core/core/deque.hirsel) | Deques and heaps, MEM-24 |
| `description` | [description](../../core/core/description.hirsel) | [LANG-20](language.md#lang-20-constants) |
| `heap` | [heap](../../core/core/heap.hirsel) | Deques and heaps, MEM-24 |
| `hashbank` | [hashbank](../../core/core/hashbank.hirsel) | Hash bank, MEM-30 |
| `seq`, `indexed`, `writer` | [seq](../../core/core/seq.hirsel), [indexed](../../core/core/indexed.hirsel), [writer](../../core/core/writer.hirsel) | MEM-4, MEM-12 |
| `task`, `channel` | [task](../../core/core/task.hirsel), [channel](../../core/core/channel.hirsel) | CONC-1 to CONC-11, CONC-15 |
| `wait` | [wait](../../core/core/wait.hirsel) | CONC-7, CONC-10, CONC-12 |
| `conn` | [conn](../../core/core/conn.hirsel) | CONC-17 |
| `latest` | [latest](../../core/core/latest.hirsel) | CONC-13 |
| `shared` | [shared](../../core/core/shared.hirsel) | CONC-15 |
| `log`, `cell` | [log](../../core/core/log.hirsel), [cell](../../core/core/cell.hirsel) | MEM-29 |
| `code`, `compiler` | [code](../../core/core/code.hirsel), [compiler](../../core/core/compiler.hirsel) | PROG-9, PACK-1 to PACK-17 |
| `flow` | [flow](../../core/core/flow.hirsel) | CONC-14 |
| `provide`, `clock`, `process`, `cores`, `runtime`, `target`, `prof` | [provide](../../core/core/provide.hirsel), [clock](../../core/core/clock.hirsel), [process](../../core/core/process.hirsel), [cores](../../core/core/cores.hirsel), [runtime](../../core/core/runtime.hirsel), [target](../../core/core/target.hirsel), [prof](../../core/core/prof.hirsel) | CAP-2, CAP-5, CONC-7, CONC-15, FAIL-13, FAIL-15, MEM-24, PROG-6, TLS-5; [Provide](provider-operations.md#provide) |
| `places`, `posted`, `launch_grant`, `telemetry` | [places](../../core/core/places.hirsel), [posted](../../core/core/posted.hirsel), [launch_grant](../../core/core/launch_grant.hirsel), [telemetry](../../core/core/telemetry.hirsel) | CAP-4, CAP-5, CAP-11, CONC-15; [Launch](launch.md) |
| `net`, `packet`, `handover`, `tls`, `secret`, `schedule` | [net](../../core/core/net.hirsel), [packet](../../core/core/packet.hirsel), [handover](../../core/core/handover.hirsel), [tls](../../core/core/tls.hirsel), [secret](../../core/core/secret.hirsel), [schedule](../../core/core/schedule.hirsel) | NET-1 to NET-21, TLS-1 to TLS-10 |
| `foreign` | [foreign](../../core/core/foreign.hirsel) (raw handle type `Ptr`) | FFI-4 to FFI-7 |
| `exec` | [exec](../../core/core/exec.hirsel) | EXEC-2 to EXEC-8 |
| `cred` | [cred](../../core/core/cred.hirsel) | TLS-7 |
| `hse1` | [hse1](../../core/core/hse1.hirsel) | TLS-5; [HSE1 sealed objects](core-crypto.md#hse1-sealed-objects) |
| `args`, `raw_args`, `env`, `host`, `stdin`, `stdout`, `stderr` | [args](../../core/core/args.hirsel), [raw_args](../../core/core/raw_args.hirsel), [env](../../core/core/env.hirsel), [host](../../core/core/host.hirsel), [stdin](../../core/core/stdin.hirsel), [stdout](../../core/core/stdout.hirsel), [stderr](../../core/core/stderr.hirsel) | PROG-3, CAP-5, CAP-7 |

A library module may extend a core module by name (LANG-7).

## Built-in types

This table is the complete summary ([OWN-2](ownership.md#own-2-type-summaries)) of every
type that is built in: the builtin type names of [LANG-10](language.md#lang-10-built-in-types)
and the bodiless declarations of the core files. A bound column never lists `plain`:
`plain` holds exactly for a type of plain kind ([OWN-4](ownership.md#own-4-bounds)), so
`List[T]` and `Box[T]` are own and never `plain`, whatever `T` is. "When T" means the type
has each of the listed bounds exactly when every type argument has that bound; `packed`
and `streamable` are never listed either, since MEM-12 says which types have them, nor
`cross`, which [CONC-2](tasks.md#conc-2-the-send-bound) gives, nor
`integer` and `float`, which hold exactly for the integer and the float types; a holds
entry "T's" is the union of its type arguments' holds sets. Tuples, `Option` and `Result`
take their kind and copyability from OWN-3 and their other bounds componentwise; `Inline`
takes its kind from `T`. Sizes are logical ([MEM-24](budgets.md#mem-24-logical-charges)). A
scoped value is never stored in a field of an own or resource type, a collection or
an environment (OWN-19), so it has no heap size; a scoped type's own fields
([OWN-22](ownership.md#own-22-scoped-types)) and a callable's logical width
([LANG-13](language.md#lang-13-callables)) are unaffected.

The [standard codec](../../core/std/api/codec.md) raises Capacity on refused
admission. Its value and schema writers report `EncodeError` for a count beyond
the format's u32 field. Fixed-width scalar and key writers return unit.
`decode` and `read` return `Result[T, DecodeError]`.

| type | kind | bounds | size | holds |
|---|---|---|---|---|
| integers, floats | plain | `shareable`, `send`, `codec`; integers `key`, `ordered` | width | nothing |
| `bool`, `char`, `()` | plain | `shareable`, `send`, `key`, `ordered`, `codec` | 1, 4, 0 | nothing |
| tuples, `Option[T]`, `Result[T, E]` | OWN-3 | `shareable`, `send`, `key`, `ordered`, `codec` when T | tuple: sum; variant rule (MEM-24) | T's |
| `Inline[T, n]` | T's kind (plain or own) | `shareable`, `send`, `key`, `ordered`, `codec` when T | n × size(T) | T's |
| [`Simd[T, n]`](semantics.md#sem-11-vectors) | plain | `shareable`, `send`, `codec` | n × size(T) | nothing |
| `Never` | plain | `shareable`, `send`, `key`, `ordered`, `codec` (SEM-10: no valid encoding) | 0 | nothing |
| `String` | own | `shareable`, `send`, `key`, `ordered`, `codec` | 24 | nothing |
| `FrozenBytes` | own | `shareable`, `send` | 24 | nothing |
| `List[T]` | own | `shareable`, `send`, `key`, `ordered`, `codec` when T | 24 | T's |
| `Map[K, V]` | own | `shareable`, `send`, `codec` when K and V | 24 | K's and V's |
| `Columns[T]` | own | `shareable`, `send` when T | 24 | T's |
| `Deque[T]` | own | `shareable`, `send` when T | 40 | T's |
| `Heap[T]` | own | `shareable`, `send` when T | 24 | T's |
| `Box[T]` | own | `shareable`, `send`, `key`, `ordered` when T | 8 | T's |
| `Rc[T]` | counted | `shareable`; `key`, `ordered` when T | 8 | T's |
| `Arc[T]` | counted | `shareable`, `send`; `key`, `ordered` when T | 8 | T's |
| `Shared[T]` ([CONC-15](tasks.md#conc-15-units)) | counted | `shareable`, `send`, `cross`; `key`, `ordered` when T | 8 | T's |
| `View[T]` | scoped, copyable | `key`, `ordered` when T | | scoped value, and T's |
| `Region`, `Dest[T]`, `Writer[T, in r]` | scoped; `Dest` and `Writer` move | none | | scoped value |
| `Text` | region | `key`, `ordered` | 16 | region reference |
| `FixedSpan[T]`, `SeqSpan[T]`, `IndexedSpan[T]` | region | `key`, `ordered` when T | 16 | region reference, and T's |
| `SeqIndex[T, in a]` | region | none | 16 | region reference, and T's |
| `Link[T]` | a compact field only (MEM-10) | none | its holder's `W` | nothing |
| `Child[T]` | plain | `shareable`, `send`, `key` | 16 | nothing |
| `SpanBuilder[T, in r]`, `Builder[T, in r]` | own, affine | none | 16 | region reference, opaque owner |
| `Unique` | plain | `shareable`, `send`, `key` | 8 | nothing |
| `WaitSet` | resource, mechanical | none | 8 | resource |
| `Task[R]`, `TaskSet[R]` | resource, mechanical | none | 8 | resource, and R's |
| `Sender[T]`, `Receiver[T]` | resource, mechanical | `send` | 24 | communication resource (LANG-14), and T's |
| `ItemPool[T]` ([CONC-18](tasks.md#conc-18-item-pools)) | resource, mechanical | `send` | 8 | communication resource and T's |
| `PoolLease[T]` | resource, mechanical | none | 16 | exclusive holder and T's |
| `Latest[T]` | resource, mechanical | `send` | 8 | communication resource (LANG-14), and T's |
| `Client[T]`, `Inbox[T]` | resource, mechanical | `send` | 8 | resource |
| `Flow` | resource, mechanical | none | 8 | resource |
| `Sink[T]`, `Into[T]`, `Port[T]` | plain | `shareable`, `send` | 8 | nothing |
| `HostFile`, `HostEntries`, `HostDir` | resource, mechanical | `send` | 8 | resource |
| `Socket`, `ReadHalf`, `WriteHalf`, `Listener`, `UdpSocket` ([NET-16](net.md#net-16-udp-sockets-and-batches)), `SharedReceive` ([NET-20](net.md#net-20-shared-receives)) | resource, mechanical | `send` | 8 | resource |
| `UnixListener`, `UnixDatagram` ([NET-13](net.md#net-13-unix-streams), [NET-14](net.md#net-14-unix-datagrams)), `Proc` ([EXEC-3](exec.md#exec-3-spawn)) | resource, mechanical | `send` | 8 | resource |
| `Dir`, `Net`, `Clock`, `Random`, `Stdout`, `Stderr`, `Stdin`, `Env`, `Process`, `Tasks`, `Telemetry`, `TelemetrySource` ([CAP-11](capabilities.md#cap-11-the-telemetry-sink)), `Compiler` ([PACK-1](packing.md#pack-1-trust)), `Handover` ([NET-21](net.md#net-21-live-tcp-handover)) | plain | `shareable`, `send` | 8 | capability |
| `Places`, `Seed`, `ServingEntry` ([CAP-4](capabilities.md#cap-4-entry-grants)) | plain | `shareable`, `send` | 8 | capability |
| `places.Ref[A, R]` ([CAP-4](capabilities.md#cap-4-entry-grants)) | plain | `send` | 8 | capability |
| `Cores` ([CONC-15](tasks.md#conc-15-units)) | resource, mechanical | `send` | 8 | capability |
| `Code[F]`, `CodeSlot[F]` ([PACK-14](packing.md#pack-14-loading-and-calling-an-entry)) | resource, mechanical | `send` | 8 | resource |
| `Secret[T]` ([TLS-5](tls.md#tls-5-secrets)) | resource, mechanical | `send` | 8 | resource |
| `KeyShare`, `Schedule`, `Sealer`, `Opener`, `HeaderMask` ([TLS-8](tls.md#tls-8-packet-ciphers-and-key-agreement)) | resource, mechanical | `send` | 8 | resource |
| `Foreign[I]` ([FFI-4](foreign.md#ffi-4-the-foreign-capability)) | plain | `shareable`, `send` | 8 | capability |
| `Exec` ([EXEC-2](exec.md#exec-2-launch-profiles-and-narrowing)) | plain | `shareable`, `send` | 8 | capability |
| `HostExec` ([EXEC-10](exec.md#exec-10-a-host-command-runs-a-program-the-user-chose)) | plain | `shareable`, `send` | 8 | capability |
| `ControllingTerminal` ([SECRET-7](secret.md#secret-7-plaintext-delivery)) | plain | `shareable`, `send` | 8 | capability |
| `Cred` ([TLS-7](tls.md#tls-7-credential-grants)) | plain | `shareable`, `send` | 8 | capability |
| `foreign.Ptr[K]` ([FFI-6](foreign.md#ffi-6-handles)) | plain | `send` | 8 | a handle-table ordinal of kind `K`; holds a raw handle (OWN-2) |
| `RawArgs` | plain | `shareable`, `send` | 8 | nothing |
| `Args` | plain | `shareable`, `send` | 8 | nothing |
| `Site` | plain | `shareable`, `send`, `key` | 8 | nothing |
| `Causes` | own | `send` | 8 | opaque owner |
| `Cell[T]` | own | none | 8 | opaque owner, and T's |
| `StaticFn[F]` | plain | `shareable`, `send`, `key` | 8 | nothing |

Flow endpoints are usable with the flow that created them. `Wire` has cases
`Foreign`, `Started` and `Zero`. `Push[T]` has cases `Ok`,
`Ended(T)`, `Order(T)`, `Closed(T)` and `Stalled(T)`. `Pull[T]` has cases
`Item(key, from, x)`, `Dropped(from, at)`, `End` and `Stalled`. `Halt` has cases
`OutOfTime` and `Failed`. These types are plain enums. `Failure` is a plain struct
with fields `stage`, `key` and `halt`.

`Args` and `RawArgs` designate the entry arguments, which are host memory outside every limit, immutable
and live for the run. `args.get` borrows a UTF-8 string and `raw_args.get` borrows
the original bytes. [`args.executable`](programs.md#prog-3-entry) returns an owned byte path
when the running image has a name. `Causes` owns its chain's cause
cells, which were charged when each cause was raised
([FAIL-10](failure.md#fail-10-cause-chain)); dropping it refunds them. It is iterated by `for`
([SEM-6](semantics.md#sem-6-iteration)), primary cause first, binding a view of each cause as
a `Cause`, whose `kind` is a `CauseKind`. The core declarations
that have bodies (`Option`, `Result`, `Capacity`, `OutOfTime`, the error types) have the summaries OWN-2
computes, with `Option` and `Result` taking bounds as tuples do. `WaitSet`, `Task[R]` and `TaskSet[R]` are never `send`
([CONC-2](tasks.md#conc-2-the-send-bound)); `R: send` constrains the
result stored by a handle or set. `Cell[T]` is a handle to a separately admitted node that owns a
cell's payload, and `Log[E: inert]` is the `log` module's opaque library type over a
`Cell[List[E]]` ([MEM-29](memory.md#mem-29-append-only-logs-and-task-local-cells)), as
`Deque[T]` owns dense ring storage and `Heap[T]` uses a `List`. `StaticFn[F]` designates static
identity bytes, a revision and a function ([PROG-9](programs.md#prog-9-code-descriptors)).

## Contracts the signatures do not state

Each item gives the domain, result, length and capacity, custody and partial effects of the
operations it names; nothing else about them may be inferred from an implementation.

- **Errors.** An allocating operation whose admission is refused raises the failure
  `Capacity(c)` ([MEM-21](budgets.md#mem-21-admission)) at its commit point: it has taken
  none of its arguments, which the failure's cleanup drops with the rest of the statement,
  and it leaves its other arguments unchanged. An operation named `try_` returns the
  refusal instead: its error is `(Capacity, X)`, `X` the one argument it would have taken
  or the tuple of them in parameter order, as a resource literal's error holds its fields,
  and bare `Capacity` when it takes none; it changes nothing else. The `try_` operations
  that admit include `list.try_reserve`, `list.try_reserve_exact`, `map.try_reserve` and `task.try_spawn`. Only the
  failures named here or by a rule occur: `Bounds`, `Overflow`, `Division`, `Unwrap` and
  `Capacity` are failures ([FAIL-2](failure.md#fail-2-causes)), every other error is a
  `Result`. `fail(take msg) noalloc` takes custody of a message the program already holds,
  so raising `Fail` cannot be refused
  ([FAIL-10](failure.md#fail-10-cause-chain)); a built message's allocation is refused, if
  at all, at its own admission, before `fail`.
- **Drop and copied.** `drop[T](take x: T)` ends `x` where it is called, by the implicit drop
  the end of its scope would perform ([T6.2](ownership.md#own-26-the-transition-table)), a
  resource's finalizer included ([FAIL-11](failure.md#fail-11-resources)), and returns `()`;
  a failure of that finalizer is this call's. `option.copied[T: plain](x: Option[View[T]]) -> Option[T] noalloc`
  returns `Some` of a copy of the viewed `T`, or `None`, so `option.copied(list.get(xs, i))`
  outlives `xs`. Both are headers of the prelude and of `option`, written
  once in those files.
- **Unwrap.** `option.unwrap(take x)` returns the `Some` payload and fails with `Unwrap` on
  `None`. `result.unwrap(take x)` returns the `Ok` payload; on `Error(e)` it fails with
  `Unwrap`, and `e` is cleaned by the failure's cleanup as an ordinary owner.
- **Predicates and defaults.** `option.is_some(x)` and `option.is_none(x)` test the option's
  tag without taking it, and `result.is_ok(r)` and `result.is_err(r)` test the result's.
  All four are `noalloc` and read nothing but the tag: they change neither argument and no
  payload outlives the call. `option.unwrap_or[T: noalloc_drop](take x, take default)`
  returns the `Some` payload and takes custody of `default`, which it drops, or returns
  `default` and drops nothing; the payload is never copied, so `T` need not be `plain`. The
  bound is what lets the body drop the unused value in a `noalloc` body
  ([OWN-4](ownership.md#own-4-bounds)): `plain`, `shareable`, `inert` and `codec` payloads
  have it, and an owned `List`, `Map`, `Deque` or `Heap` does not.
  `result.unwrap_or(take r, take default)` does the same with the `Ok` payload, and drops
  the error. Both move their arguments without the word `take`. One that owns and is only
  lent, such as a field or a view, is refused: read it with `match`, or pass a `clone`.
  The `std` extensions `option.unwrap_or_else(take x, f)` and `result.unwrap_or_else(take r, f)`
  evaluate a scoped callback lazily on `None` or `Error` (passing `take e` to `f`),
  requiring no `noalloc_drop` bound.
- **Assert.** `assert(cond: bool) noalloc` returns when `cond` is true and otherwise fails with
  `Fail("assert")` at the call ([FAIL-2](failure.md#fail-2-causes)), whose site is the
  assertion's own. The check is part of the program in every build
  ([PROG-6](programs.md#prog-6-one-meaning)); the compiler may remove only a check it proves
  true. A direct call `assert(cond, msg)` evaluates the `String` expression `msg` only
  when `cond` is false and moves that string into `Fail(msg)`. Evaluating `msg` in a
  `noalloc` body obeys that body's usual rules. A check on constants is `const _`
  ([LANG-20](language.md#lang-20-constants)).
  When `cond` is one comparison `l OP r`, each operand is evaluated once and the failure's
  line also shows both of them, or the first place they differ
  ([PROG-3](programs.md#prog-3-entry)). That display is outside the `Fail` cause.
  Here `main`'s assertion holds and the one in `half` fails at its own
  call, not inside core, and its line ends `: differ: 1 vs 0`:

```hirsel run
fn half(n: u64) -> u64 {
  assert(n % 2 == 0)
  n / 2
}

pub fn main() -> Result[(), Exit] {
  assert(1u64 + 1 == 2)
  let _ = half(3)
  Ok(())
}
```

Output:

```text
```

Outcome: failure, primary cause `Fail("assert")` at 2:3.

- **Allocation.** `list.new`, `string.new`, `map.new`, `deque.new`, `heap.new`,
  `columns.new` and `span.builder` are `noalloc`. `list.with_capacity(0)` allocates
  nothing. `list.with_capacity(n)` admits exactly `n` elements and
  `span.with_capacity(r, n)` exactly `8 + n × size(T)`, rounded up to 8, its count header
  even when `n` is 0; `text.copy_in` admits its count header even for empty text.
  `build_stream_in` admits `n` bytes once, and `finish_trim` refunds all of them past the
  used bytes, rounded up to 8; `finish` admits nothing and refunds nothing.
  `list.reserve(mut xs, n)` and `list.try_reserve(mut xs, n)` leave capacity at least
  `len + n`, `try_reserve` returning `Error(c)` and leaving `xs` unchanged where `reserve`
  raises. Both use the ordinary growth rule in
  [MEM-24](budgets.md#mem-24-logical-charges). `string.from` copies a literal or a view.
  `list.capacity` is a function of the program's calls alone: exactly `n` after
  `list.with_capacity(n)` or `string.with_capacity(n)`, unchanged by `reserve` when it
  already holds `len + n`, and otherwise the MEM-24 growth capacity, the same on every build
  ([PROG-6](programs.md#prog-6-one-meaning)). Whether a non-growing sink fits is therefore
  the same on every build too.
- **Explicit list capacity.** `list.try_reserve_exact(mut xs, n)` returns `Ok(())` when
  `len + n` fits, keeping the capacity. Otherwise it grows to exactly `len + n` or
  returns `Error(c)` with the list unchanged. `list.shrink_to(mut xs, n)` reduces capacity
  to `max(len, n)` if smaller. A minimum of 0 releases all spare capacity. Neither operation
  changes length or elements. Both need an exclusive lend, even when the call changes
  nothing. With the current limit as payer, exact growth admits the increase in rounded
  charge. Shrinking refunds the original payer
  ([MEM-26](budgets.md#mem-26-growth-charges-the-current-limit)). Lists of zero-sized
  elements keep capacity `2^64 − 1` ([SEM-4](semantics.md#sem-4-lists)).
- **Aligned initial backing.** `list.with_capacity_aligned(n, A)` is `list.with_capacity(n)`
  whose initial backing starts at a multiple of `A`, a constant power of two (anything else
  is refused at compile time). The alignment applies to that backing only. Growth, shrinking and
  `clone` use the ordinary contract, so the storage of a list grown past `n`, or of a clone,
  need not be `A`-aligned. A caller that needs the alignment, such as a buffer for `Direct`
  writes, keeps the initial backing. The alignment never enters a charge
  ([MEM-24](budgets.md#mem-24-logical-charges)): the charge is that of `with_capacity(n)`.
- **Literals.** A string literal has type `String`, is static, allocates nothing and is never
  charged; it has capacity 0, so the first push onto it grows it into new storage. This is
  sound because no operation writes a static `String`'s bytes: growth moves them into new
  storage, `truncate` and `clear` only shorten it, and the ASCII case changes copy it first. A `List` has in-place element writes
  (`list.set`, `xs[i] = x`), so an own `List` that has elements always owns its storage:
  capacity 0 means length 0, and no `List` is static. A byte-string literal (`b".."`,
  `br#".."#`) therefore has type `Bytes`: it admits its length as `List[u8]` storage and
  copies its bytes, and a refusal raises `Capacity`. A byte-string literal that is
  only read uses read-only static backing instead: an argument to an unmarked
  parameter, an operand of a comparison, the
  base of an index expression, the source of a `for` without `take`, a map lookup
  key, and the bytes that `list.append`, `list.append_within`, `list.copy_from_slice`, `list.len`,
  `list.is_empty`, `list.get`, `list.slice`, `list.find_byte` and `list.starts_with_at` read.
  So does one that stands where a written type has a `View[Bytes]`: in a function's result, a
  `let` with a type, a payload or a field. A view of static backing derives from every anchor
  (OWN-20). Elsewhere the literal is an owned list, and a view of it ends with that list. So does
  the payload of an `Error` in a function's result, which its caller owns.
  Parentheses and a `Bytes` ascription preserve this use. The borrowed list has
  length and capacity equal to the literal's byte count. Static backing charges
  nothing during ordinary execution, so a `noalloc` function can use it. A computed constant pays the literal's logical charge (MEM-34).
  When the expected type is `FrozenBytes`, the literal is static, like a string
  literal: read-only static storage that allocates nothing and is never
  charged, on every engine. Its drop refunds nothing. A `clone` of it copies
  the bytes into owned storage at the copy's logical charge.
  `bytebuf.freeze(take b)` transfers the existing charge, length and
  capacity of an owned `Bytes`. `bytebuf.as_bytes(b)` borrows the bytes with
  that length and capacity. `""` is the empty `String` of capacity 0.
- **Bounded append.** `bytebuf.append_inline(mut out, src, start, end)` takes
  an `Inline[u8, n]` source. It copies the range `start .. end` when it is in
  bounds and fits in the destination's spare capacity. It returns false
  without writing if either check fails. It never grows the destination.
  `bytebuf.append_within(mut out, data)` takes an ordinary byte slice and returns
  whether it fit. `bytebuf.within(mut out, room, f)` lends a scoped `bytebuf.Tail`
  to the `noalloc` callback `f`. If the spare capacity is less than `room`, it returns
  `Error(ShortBuffer)` before calling `f`. The tail accepts `push`, `append`, integer
  writes `put_le` and `put_be`, and template writes `put`. Each returns whether the
  entire write fit. `bytebuf.write(mut out, "...")` reserves the entire suffix and
  appends it to a growing byte buffer.
  `put_uleb` and `put_sleb` write shortest-form LEB128. `put_quic_varint` and
  `put_ebml_vint` write shortest-form RFC 9000 integers and RFC 8794 raw VINT
  data. They return `Error(VarintOverflow)` without writing or latching
  `ShortBuffer` when the value exceeds 62 or 56 bits, respectively. Otherwise
  they return `Ok` with whether the entire write fit. Each varint is one tail
  write. `append_uleb` writes into an owned `Bytes` and grows it as needed.
  A write past the window latches refusal. `remaining` gives the unused room, or zero
  after refusal. When `f` returns `Ok(r)`, the operation publishes all written bytes
  and returns `Ok(r)`, or returns `Error(ShortBuffer)` if a write was refused.
  When `f` returns `Error(e)`, the operation returns `Error(Refused(e))` even if a
  write was refused. The original bytes, length and capacity survive either error.
  All tail operations are `noalloc`.
- **Byte write window.** `bytebuf.write_within(mut out, room, f)` returns
  `None` without mutation or a callback if `room` exceeds the spare capacity.
  Otherwise it lends an opaque scoped `bytebuf.Window` to the `noalloc`
  callback. The window owns the backing during the call. Its offsets start
  at the entry length of `out`. Its `limit` is `room` and its `written` view
  starts empty. No operation initializes spare bytes on entry.
  For a written length `k`, a write of `n` bytes at `at` requires
  `at <= k` and `n <= room - at`. `set_byte` writes one byte, `set_lanes`
  writes a `Simd[u8, 16]`, and `copy_from_slice` writes the entire source.
  `copy_within(mut w, src, at, n)` also requires `src <= k` and
  `n <= k - src` and copies as if through a temporary. Invalid writes
  return false with no effect. Successful writes return true and set
  `k = max(k, at + n)`. `truncate(mut w, n)` sets `k = min(k, n)`.
  Only the first `k` bytes are readable, with ordinary list bounds and
  view loans. Every callback return, including an error value, restores
  the original list with those `k` bytes appended and returns `Some(result)`.
  An unwind while the window owns the backing cleans it and leaves `out`
  empty. All operations are `noalloc`.
- **Strings.** A String's length is `string.byte_len(s)`, its UTF-8 byte count, and
  `string.is_empty(s)` is `string.byte_len(s) == 0`; there is no `len`, since a String
  is not a sequence of its scalars. `string.is_ascii(s)` and `list.is_ascii(b)` for
  `Bytes` accept exactly the inputs whose bytes are all below 128, including empty
  inputs. Both are `noalloc`, take at most linear time and read only within the view.
  `string.into_bytes(take s)` transfers `s`'s owned storage unchanged, with its
  length, capacity and charge; a static `s` is copied into newly admitted storage of capacity
  equal to its length; a refused copy has not taken `s`. `string.from_utf8` returns its
  argument when it is not UTF-8. `string.view_utf8(b)` checks the same UTF-8 rules and returns
  a text view anchored to `b`, or `None` for invalid input; it is `noalloc`.
  `string.try_append_utf8(mut s, b)` checks only `b`: it appends valid bytes as `string.push` does
  and returns `true`, or returns `false` with `s` unchanged and nothing admitted. A scalar split
  across two calls is not valid in either. `string.push_utf16_le(mut s, b)` and `push_utf16_be`
  append the longest well-formed UTF-16 prefix of `b` as UTF-8 and return the bytes of `b` they
  took. They replace nothing: what is left starts with a surrogate whose partner is not in `b`, or
  is one odd byte. `string.make_ascii_upper(mut s)` and
  `string.make_ascii_lower(mut s)` change `a`–`z` to `A`–`Z`, or the reverse, in place, and
  leave every other byte as it is, so `s` keeps its length and stays UTF-8 with no second
  check. For an owned `s` they admit nothing and cannot fail. A static `s` is first copied
  as `into_bytes` copies it, and a refused copy leaves `s` unchanged. `string.push_base64(mut s, b)` appends the standard
  RFC 4648 alphabet with `=` padding to `s`, and `string.append_base64_bytes(b, mut out)` appends
  the same encoding to a byte list; both leave the sink unchanged when its growth is refused.
  `string.next_scalar(s, at)` returns `None` when `at`
  is `byte_len(s)`, and fails with `Bounds` when `at` is greater or falls inside a scalar.
- **Slices.** `list.slice(xs, lo, hi)` and `string.slice(s, lo, hi)` view the elements or
  bytes from `lo` up to `hi`; they fail with `Bounds` when `lo > hi` or `hi` exceeds the
  length, and `string.slice` also when `lo` or `hi` falls inside a scalar. A slice's
  capacity is its length; `string.as_bytes` reports its `String`'s capacity, 0 for static
  storage. No view grants spare capacity.
- **Inline list views and byte copies.** `inline.as_list(a)` borrows every
  element of `Inline[T, N]` as a `View[List[T]] in a`. It preserves element
  type, order and length, including arrays with no elements and elements with
  zero storage. The view's capacity equals its length. The array and element
  type must be plain. The call borrows the array without copying or allocating.
  `inline.from_bytes(b)` returns
  `Some(a)` with a copy of the bytes if the input length equals the length of
  the requested `Inline[u8, N]`, and `None` otherwise. It is also `noalloc`.
- **Bulk overwrite.** `list.copy_from_slice(mut dst, at, src)` copies all elements of
  the source List or List view over existing elements starting at `at`. The Inline
  counterpart `inline.copy_from_slice(mut dst, at, src, count)` takes the first
  `count` elements of an Inline array of the same type. Elements must be plain.
  A range outside either carrier raises `Bounds` before any writes. The destination
  keeps its length and capacity. Each copy is `noalloc` and takes one Step
  ([MEM-30](budgets.md#mem-30-step-bounds)).
  `list.fill_slice(mut dst, at, count, x)` overwrites the `count` elements of `dst`
  from `at` with copies of the plain `x`. It raises `Bounds` before any write unless
  `at ≤ len` and `count ≤ len − at`, so an `at + count` past `u64` is refused rather
  than wrapped, and it checks the range even when `T` has no storage. The list keeps
  its length and capacity; the call is `noalloc` and takes one Step whatever
  `count` is. A fill writes the same bytes on every engine
  ([SEM-8](semantics.md#sem-8-determinism)).
  `list.copy_within(mut xs, src, dst, count)` copies the `count` elements of `xs`
  from `src` over those from `dst`, and `inline.copy_within(mut a, src, dst, count)`
  does the same inside an Inline array. The ranges may overlap: every destination
  element ends up holding the source element it had before the call, as if the
  source range were first copied to a temporary. Each raises `Bounds` before any
  write unless `src ≤ len`, `dst ≤ len` and `count ≤ len − max(src, dst)`, so an
  overflowing end is refused, and it checks both ranges even when `count` is 0 or
  the element type has no storage. Elements must be plain. The carrier keeps its
  length and capacity; the call is `noalloc` and takes one Step whatever `count`
  is.
- **Shortening.** `list.truncate(mut xs, n)` keeps the first `n` elements and does
  nothing when `n ≥ len`. Otherwise the length becomes `n` first, and the elements
  from `n` up to the old length are then cleaned in ascending index order, the order
  in which `list.clear` cleans all of them. The capacity stays, so the call refunds
  only what the cleaned elements own, admits nothing, and takes one Step
  ([MEM-30](budgets.md#mem-30-step-bounds)); for plain elements it does no work per
  element.
- **Prefetch.** `list.prefetch(xs, i)` hints that element `i` of `xs` will be read
  soon, and `inline.prefetch(a, i)` does the same for an Inline array. Any index is
  allowed: one at or past the length, of an empty list, or near `2^64`, does nothing.
  Both are `noalloc`; neither checks bounds, fails or takes a Step
  ([MEM-30](budgets.md#mem-30-step-bounds)), and neither has any observable effect, so
  an engine may emit nothing for it. The compiler emits one read prefetch at the
  element's address. There are no locality or write parameters.
- **Packet access.** [SEM-11](semantics.md#sem-11-vectors) gives the element,
  bounds, mutation and Step rules for the List, Inline and Columns lane calls.
- **Words.** `list.word_le(b, at)` and `list.word_be(b, at)` read a little- or big-endian
  word from `b` at a byte offset. The expected `u16`, `u32` or `u64` type fixes the width.
  Without an expected type the result is `u64`. An invalid range, including an overflowing
  end, fails with `Bounds`. `list.put_word_le(mut b, x)` and `list.put_word_be(mut b, x)`
  append the one, two, four or eight bytes of the integer `x` in the specified order.
  Signed integers use two's complement. Growth follows
  [MEM-24](budgets.md#mem-24-logical-charges). A refused growth leaves the list unchanged.
  `list.put_word_le_within(mut b, x)` and `list.put_word_be_within(mut b, x)` are
  `noalloc`. They check spare capacity once, store the whole word at the current end
  (at any alignment) and return `true`. If it does not fit they return `false` before
  writing any byte. Neither grows the buffer. For the bit pattern of a float, pass
  `float.to_bits8(x)`, `float.to_bits16(x)`, `float.to_bits32(x)` or `float.to_bits64(x)` as the word.
  `list.set_word_le(mut b, at, x)` and `list.set_word_be(mut b, at, x)` overwrite the two,
  four or eight bytes of `b` from the byte offset `at` with `x` in that order, at any
  alignment; the type of `x`, which must be `u16`, `u32` or `u64`, fixes the width. Unless `at` plus the width is at most `len`,
  with no overflow, they fail with `Bounds` before any write. The list keeps its length and
  capacity; the call is `noalloc` and takes one Step
  ([MEM-30](budgets.md#mem-30-step-bounds)).
  `inline.word_le` and `inline.word_be` read the same widths from any
  [`byte_array`](ownership.md#own-4-bounds), and `inline.set_word_le(mut a, at, x)` and `inline.set_word_be(mut a, at, x)`
  overwrite them in one under the same rules. The expected type of a read, or the type of
  `x`, fixes the width, and an invalid range fails with `Bounds`.
  `list.compare_bytes(a, b)` returns the `Order` of `a` and `b` as `<` orders them: by the
  first differing byte read as unsigned, and otherwise the shorter first, so it is `Equal`
  only for equal bytes. It reads the common prefix once and fails in no case; it admits
  nothing and takes one Step, whatever the lengths, and returns the same `Order` on every
  engine ([SEM-8](semantics.md#sem-8-determinism)).
  The word operations and [SEM-11](semantics.md#sem-11-vectors) lane operations are the
  multi-byte loads and stores. Library scans use them and the [SEM-1](semantics.md#sem-1-integers)
  integer operations.
- **XXH3 kernels.** `check.xxh3_short(b)` and `check.xxh3_short_inline(b, n)`
  return seed-zero XXH3-64 with the default secret over the byte span. Lengths
  above 240 raise `Bounds`. `check.xxh3_stripes(mut acc, b, key, offset)`
  updates the eight accumulator words from complete 64-byte stripes. Each
  stripe reads 64 bytes of `key`, starting at `offset` and advancing eight bytes
  per stripe. An incomplete stripe or a secret window outside the 192-byte key
  raises `Bounds` before any write. `check.xxh3_stripe` reads one inline stripe.
  These calls admit no bytes. Each takes one step, and `xxh3_stripes` and `xxh3_blocks`
  also take the work steps of `b` ([MEM-30](budgets.md#mem-30-step-bounds)). Vector and portable
  kernels compute the same words ([SEM-8](semantics.md#sem-8-determinism)).
- **Freestanding compute operations.** Digest and checksum kernels use only
  their arguments and debit the same steps and bytes as native execution.
  See the [compute export rules](cli.md#compute-export-roles) for entry requirements.

  | `wasm32-unknown-unknown` operation | Compute admission |
  | --- | --- |
  | SHA-1 padded hashing and block compression, SHA-256 and SHA-512 block compression, CRC-32C and CRC-64/NVME updates and combinations, XXH3 short hashes and stripe accumulation | Admitted. |
  | Ed25519 verification, P-256 and P-384 verification with fixed-width or DER signatures, RSA PKCS#1 v1.5 and RSA-PSS verification with SHA-256 | Admitted. |
  | Argon2id | Admitted. |
  | Map hashing and placement | Admitted. Reachable Map hashing sets `mapKey` and uses the key delivered through the [compute ABI](sdk.md#compute-call-abi-v2). |
  | `net.class`, address predicates and CIDR helpers | Admitted. |
  | ML-DSA-65 verification | Refused at compile time. |
  | `std.data.decode` | Refused at compile time when an export reaches `RtOp::DataDecode`. The freestanding runtime has no witness decoder. |
- **SHA-1 blocks.** `sha1.blocks(mut h, b)` applies RFC 3174 compression to the
  64-byte blocks of `b` and its RFC 3174 padding, updating the five state words
  `h`. This call is `noalloc` and takes one step plus the work steps of `b`
  ([MEM-30](budgets.md#mem-30-step-bounds)). The engine can use the CPU's
  SHA-1 instructions with identical state words and accounting on every CPU
  ([SEM-8](semantics.md#sem-8-determinism), [MEM-30](budgets.md#mem-30-step-bounds)).
  `std.sha1.hash` supplies the RFC initial state and returns the twenty digest bytes.
- **SHA-256 blocks.** `sha256.blocks(mut h, b, at, count)` applies the FIPS 180-4
  SHA-256 compression function to each of the `count` 64-byte blocks of `b` from `at`,
  in order, updating the eight state words `h`. A range outside `b`, including an end
  past `u64`, raises `Bounds` before `h` changes. `sha256.block(mut h, b)` compresses
  the one block whose bytes are the little-endian words of an `Inline[u64, 8]`. Each
  call is `noalloc` and takes one Step; `blocks` also takes the work steps of its
  `64 × count` bytes
  ([MEM-30](budgets.md#mem-30-step-bounds)). An
  engine may use the CPU's SHA-256 instructions; the state words are the same on every
  CPU, so by [SEM-8](semantics.md#sem-8-determinism) a run behaves the same on every CPU.
  `std.sha256` extends this module with the streaming hash.
- **SHA-512 blocks.** `sha512.blocks(mut h, b, at, count)` applies the FIPS 180-4
  SHA-512 compression function to each of the `count` 128-byte blocks of `b` from `at`,
  in order, updating the eight `u64` state words `h` (an `Inline[u64, 8]`). A range outside
  `b`, including an end past `u64`, raises `Bounds` before `h` changes.
  `sha512.block(mut h, b)` compresses the one block whose bytes are the
  little-endian words of an `Inline[u64, 16]`. The charge is
  `sha256.blocks`' charge over `128 × count` bytes: each call is `noalloc` and takes one
  Step, and `blocks` also its work steps ([MEM-30](budgets.md#mem-30-step-bounds)). SHA-384 uses the same compression
  from its own initial words, so there is one kernel for both. It takes given state words,
  as `start_from` needs. An engine may use the CPU's SHA-512
  instructions; the state words are the same on every CPU, so by
  [SEM-8](semantics.md#sem-8-determinism) a run behaves the same on every CPU.
  `std.sha512` extends this module with the streaming hash, shaped as `std.sha256` is:
  `Sha512` holds the eight words, a 128-byte pending block, its fill and the total byte
  count; `start`, `add(mut s, b, lo, hi)`, `add_byte`, `finish` (64 bytes, leaving the state
  usable) and `hash`, plus `start_from(h)`, which starts from given initial words. `add`
  completes the pending block first and compresses the remaining complete blocks in one
  core call. Its step count is bounded independently of the input length. The length field
  is the 128-bit big-endian bit count of the total, exact for every total below 2^64 bytes. `std.sha384` is the same streaming hash over a `Sha512` started from the
  FIPS 180-4 §5.3.4 SHA-384 initial words, and its `finish` and `hash` return the first
  48 bytes.
- **Lists.** `list.set` returns the old element and `list.get` returns `None` out of range,
  where `xs[i]` and `list.set` fail with `Bounds`. The `i` of `xs[i]` may be any unsigned
  integer, zero-extended (LANG-21); `list.get`, `list.set` and every other `u64` parameter
  still take a `u64`. An element is mutated in place through
  its index place (`xs[i] = x`, or `mut xs[i]` as an argument), including nested places
  such as `rows[i][j] = x` and `list.push(mut rows[i], x)`; `list.get` gives a view.
  `list.get_mut(mut xs, i, f)` lends element `i` to `f` and returns `Some` of its result, or
  `None` without calling `f` when `i` is out of range. It and `f` are `nofail`
  ([LANG-8](language.md#lang-8-signatures)), so cleanup can change an element with it. `xs`
  stays lent while `f` runs, so `f` cannot reach, resize or drop the list.
  Maps have no index place; use `map.update(mut m, k, f)` to mutate a value in place.
  `list.fill(mut xs, n, x)` appends `n`
  copies of the plain `x`, growing once to at least `len + n`.
  `list.fill_within(mut xs, n, x)` appends `n` copies, `list.push_within(mut xs, x)`
  appends one, and `list.append_within(mut xs, ys)` copies all `len(ys)` plain elements
  of a list or slice. `list.put_lanes_within(mut xs, v, k)` appends the first `k`
  lanes of a SIMD packet directly into spare storage. It first raises `Bounds` if
  `k` exceeds the lane count ([SEM-11](semantics.md#sem-11-vectors)).
  Each checks spare capacity once. If all the elements fit, the
  call appends them and returns `true`. An empty append always succeeds. Otherwise the
  call returns `false` with `xs` unchanged. These operations never grow, admit nothing
  and are `noalloc` ([LANG-8](language.md#lang-8-signatures)). `string.push_within(mut s, t)`
  and `string.fill_within(mut s, c, count)` are the same for `string.push` of `t` and for
  `count` copies of `c` (`char.utf8_len(c) × count` bytes, which does not fit when the
  product passes `u64`); a static `String` has capacity 0 and takes only an empty write. A
  `noalloc` writer claims its whole length with one of these and then writes by index; a
  function that may grow a parameter is not `noalloc`. `list.sum` adds the elements from index
  0, returns 0 for an empty list, and fails with `Overflow` at the first sum that does not
  fit. A `List` is cleaned element by element from index 0. `list.swap(mut xs, i, j)`
  exchanges elements `i` and `j`, does nothing when `i == j`, is `noalloc`, and fails with
  `Bounds` when either index is not below the length, as `list.set` does.
  `inline.swap(mut xs, i, j)` has the same contract for `Inline[T, N]`.
  Both indices must be in bounds before an exchange moves either element.
  `list.sort_ordered(mut xs)` sorts an `ordered` element type by `<`. For fixed-width
  integers a direct call is `noalloc` and cannot fail with `Capacity`. Other ordered types use
  `list.sort_stable` with the natural order.
  `list.sort_stable(mut xs, before)` permutes `xs` so that no element is followed by one
  that `before` orders `Less` than it, keeping the original order of elements it orders
  `Equal`; when `before` is not a total preorder the result is still a permutation of `xs`.
  It may admit one scratch block of at most the list's length as a `List[T]`
  ([MEM-24](budgets.md#mem-24-logical-charges)) before moving any element, and refunds it
  before it returns; whether it does and how large it is are the build's
  ([MEM-28](budgets.md#mem-28-charges-are-an-upper-bound)). A refused scratch leaves `xs`
  unchanged. A failure inside `before` leaves `xs` holding every element it had, in an
  unspecified order, refunds the scratch and propagates. The number and order of calls to
  `before`, and so the steps they take, are the build's: fixed for one build and one input,
  and not the same across builds ([MEM-30](budgets.md#mem-30-step-bounds)).
  At exact capacity a sink refuses and changes nothing:

```hirsel run
pub fn main() -> Result[(), Exit] {
  let mut xs: List[u8] = list.with_capacity(4)
  assert(list.fill_within(mut xs, 3, 7u8))
  assert(list.push_within(mut xs, 9u8))
  assert(!list.push_within(mut xs, 1u8))
  assert(!list.fill_within(mut xs, 1, 1u8))
  assert(list.fill_within(mut xs, 0, 1u8))
  assert(list.len(xs) == 4 && list.capacity(xs) == 4 && xs[2] == 7 && xs[3] == 9)
  let mut s = string.with_capacity(4)
  assert(string.fill_within(mut s, 'é', 2))
  assert(!string.push_within(mut s, "a"))
  assert(!string.fill_within(mut s, 'a', 1))
  assert(!string.fill_within(mut s, 'é', 0x8000_0000_0000_0000))
  assert(string.byte_len(s) == 4 && list.capacity(string.as_bytes(s)) == 4 && s == "éé")
  let mut t = "ab"
  assert(!string.push_within(mut t, "c"))
  assert(string.push_within(mut t, ""))
  assert(t == "ab")
  Ok(())
}
```

Output:

```text
```

Outcome: success.

- **Columns.** A `Columns[T]` holds a `List[T]`'s rows in one block stored by column: a
  nonempty inline record `T` has one column per field, named `c.f` wherever the field is visible.
  Other rows occupy one column. A vector field is one column of vectors
  ([SEM-11](semantics.md#sem-11-vectors)). Checking refuses `Columns[T]` if `T` or any field it stores,
  at any depth, declares a finalizer ([FAIL-8](failure.md#fail-8-exit-edge-cleanup)). Use `List[T]`
  for such rows. If a generic body forms `Columns` with an open row type, its callers must
  supply finalizer-free types for the parameters stored in that row. This requirement
  follows generic calls even when their signatures do not mention `Columns`.
  `columns.push`, `pop`, `set`, `swap_remove`, `clear`,
  `truncate`, `reserve` and `try_reserve` behave and charge as the `list` calls of the same
  name; `get` and `fill` copy rows and take a `plain` `T`. A row has no address and moves
  by value; an element is `c.f[i]`, and `c.f` is a view of a `List` of the field's type.
  Growth admits every column at once, so a refused growth leaves the length and the
  charge unchanged ([MEM-26](budgets.md#mem-26-growth-charges-the-current-limit)). A column is lent `mut` only to
  `list.set_lanes`, which keeps its length. A `Columns` is cleaned as a `List` is: rows in
  ascending index order, each row's owning columns in field order. It does not cross a unit
  boundary ([CONC-15](tasks.md#conc-15-units)).
- **Deques and heaps.** `deque.push_back` and `deque.push_front` add at either end of a
  `Deque[T]`, and `heap.push` adds to a `Heap[T]`. `heap.from_list(take items)` consumes a
  `List[T]` and heapifies its backing storage in linear time with no extra allocation; its
  element type must satisfy `noalloc_drop`.
  A refused growth leaves the collection
  unchanged and `x` untaken. `deque.push_back_within(mut d, take x)` uses the existing
  capacity and returns `Error(x)` when the deque is full. Its element type must satisfy
  `noalloc_drop`. `deque.is_empty` checks the
  element count. Both are `noalloc`. `deque.pop_front`, `deque.pop_back` and `heap.pop` remove and
  return an element, `None` when empty. The deque pops are `noalloc`; `heap.pop` admits only
  what comparing its elements admits and returns a least element by `<`
  ([SEM-7](semantics.md#sem-7-equality-and-order)), and `heap.peek` views the
  element the next `pop` would return. A deque index counts from the front.
  `deque.get(d, i)` views element `i`, and `deque.front` and `deque.back` the first and last,
  each `None` past the end, as `list.get` does. `deque.iter(d)` borrows the whole deque
  and `deque.iter_from(d, i)` borrows the suffix starting at index `i`, empty at or
  beyond the length. The opaque scoped `deque.Iter[T]` walks at most two runs of
  occupied slots. `deque.next(mut it)` and `deque.next_back(mut it)` yield views
  from opposite ends of the same remaining range and then keep returning `None`.
  These four operations take constant time and are `noalloc`. The views borrow
  the original deque, so they can coexist across cursor advances. The deque stays
  frozen while the cursor or its views are live.
  `deque.set(mut d, i, take x)` replaces
  element `i` and returns the old one. `deque.remove(mut d, i)` removes and returns element
  `i`, keeping the others in order and moving at most `min(i, len - 1 - i)` of them.
  `deque.swap_remove_back` and `deque.swap_remove_front` remove and return element `i`,
  moving the back or front element into its place. Reads and the two swap removes are `noalloc`; the four fail with
  `Bounds` when `i` is not below the length, as `list.set` does, leaving `d` unchanged and `x`
  untaken. `len` counts elements. `deque.with_capacity(n)`, `deque.capacity` and
  `deque.reserve(mut d, n)` mean what the `list` calls of the same name mean, with the same
  admission and refusal: `with_capacity(n)` admits exactly `n` elements (0 admits nothing),
  and `reserve` leaves capacity unchanged when it already holds `len + n`, and otherwise
  moves the elements once into `max(len + n, 4, 2 × capacity)` slots
  ([MEM-24](budgets.md#mem-24-logical-charges)). A push into a full `Deque` grows it as
  `reserve(mut d, 1)` does, so to 4 slots from empty; a `Heap` grows by MEM-24. Neither
  ever shrinks. A
  `Deque` works at any capacity: slot `i` past the head `h` of a ring of `c` slots is `h + i`
  when `i < c − h` and `i − (c − h)` otherwise, so locating an element costs one comparison
  and one add or subtract at every capacity. Each deque call is one
  [MEM-30](budgets.md#mem-30-step-bounds) step at every capacity, as any core call is;
  `remove` adds the work steps of the elements it shifts (MEM-30's work table), and growth,
  `reserve` and `clone` move each element once. The initialized ranges are
  `h .. h + k` and `0 .. len − k`, where `k = min(len, c − h)`. The cursor borrows
  these ranges as contiguous slices. Cleanup visits only these ranges, in increasing
  physical slot order, even after a failing destructor. A
  `Heap` is cleaned in an unspecified order. A heap compares with `<` on an `ordered` type,
  which never fails, so only `sort_stable` calls a caller's comparator. Both are core Hirsel
  code over `List`, checked as any other CoreIR is; no library module provides a deque or a
  heap.
- **Hash bank.** A `hashbank.Bank` is a shared multiset of 64-bit key hashes.
  The caller hashes its keys; the module never sees one. `hashbank.holds(bank, hash)` is
  true for every hash the bank holds and may be true for another. A bank with fewer
  than 2^32 slots keeps and compares the low 32 bits of each hash. A bank with
  2^32 or more slots keeps all 64 bits.
  Edits happen in two phases so a caller can refuse on capacity before committing.
  `hashbank.prepare(mut bank, take removed, take added)` prepares an edit that removes
  `removed` and adds `added` (removals first) without changing `bank`; `hashbank.prepare_one(mut bank, hash, add)`
  prepares a single-hash add or remove without heap lists. When `bank` has a sole owner,
  `prepare` reserves only the new nodes needed for growth or a flat-row shrink; when another
  handle shares `bank` (or a flat bank resizes), `prepare` builds a copy-on-write
  replacement leaving shared holders untouched. Each hash of `removed` must be in `bank`,
  once for each time it is listed, or the edit fails. When the result changes row width,
  `prepare` returns `Ok(None)` so the caller can rebuild from its keys, with one exception:
  a wide bank can shrink directly to 1 through 256 flat rows holding the low 32 bits of each
  hash, or to the empty bank at zero rows. If the caller's byte scope cannot fund the
  reservation or replacement, `prepare` returns `Error(Capacity)` and leaves `bank` unchanged.
  `hashbank.apply(mut bank, take edit)` applies a prepared edit and returns `(added, freed)`:
  when `bank` remained unshared since `prepare`, `apply` edits `bank` in place without
  allocating or failing; if another handle holds a share, `apply` installs the replacement
  and leaves other holders unchanged.
  `hashbank.draft(rows)` starts a bank of exactly `rows` hashes, `hashbank.add` gives it
  one and `hashbank.seal` shares it; `add` past `rows` and `seal` short of it fail.
  `hashbank.hashes(bank)` lists the hash each row keeps, in row order. The order is a
  function of the drafts and edits that made the bank and nothing else, so it replays
  ([SEM-8](semantics.md#sem-8-determinism)); it is not sorted and a caller that
  compares banks sorts it. `len` counts hashes. A bank is resident state: it has no
  encoding and nothing persists one.

  *Bytes.* `hashbank.capacity(rows)` is the slots a bank of `rows` hashes is priced at:
  the next power of two up to 256, the next multiple of 256 above. `bytes_for(rows)`
  is the bytes such a bank holds and `allocated(bank) == bytes_for(len(bank))` for every
  bank, whatever made it. `apply(mut bank, take edit)` returns `(added, freed)`, the exact
  distinct bytes added and freed across all live banks, and `release(take bank)` drops the
  handle and returns the bytes that frees: nothing while another handle shares the bank,
  and never a part another bank shares. So a holder that updates its live total by
  `- freed + added` on each `apply` and `- release(old)` on each drop holds the exact
  distinct bytes of the banks it keeps.

  *Steps.* Hash bank bodies take ordinary [MEM-30](budgets.md#mem-30-step-bounds)
  steps for calls and loop iterations. Draft construction, listing hashes and
  releasing owned nodes pay for the rows or nodes they visit. A lookup or edit
  pays for the chains it walks. When sole-owned, an edit copies no group and frees
  none unless the table grows or shrinks. When shared, a small edit copies only
  groups and paths it writes to, at most once per edit.

  A bank of `n` rows has `n` buckets (linear hashing). Adding a row splits the
  partner of bucket `n`. Removal moves the last row into the hole and joins the
  highest bucket into its partner. Above 256 rows, a sole-owned bank edits its
  radix tree in place; a shared bank shares its radix tree and lineage and copies
  only shared nodes on edited paths.
- **Maps.** `map.insert` inserts an absent key or replaces a present key's value; a
  present key admits nothing, and a refused growth takes neither the key nor the value. `map.update(mut m, k, f)`, where
  `f: scoped fn(mut V) -> R nowait`, runs `f` once on the value of `k` in place and returns
  `Some(r)`, or returns `None` without calling `f` when `k` is absent; it makes one lookup,
  never inserts and admits nothing. `map.update_or_insert(mut m, take k, take initial, f)`
  makes one lookup. It inserts `initial` only if `k` is absent, then calls `f` once on
  the entry and returns `r`. A refused growth takes neither `k` nor `initial`, leaves `m`
  unchanged and does not call `f`. Both operations lend `m` for the call,
  so `f` cannot name `m` ([OWN-9](ownership.md#own-9-overlap)). `map.remove` drops the stored key
  and returns the value. `map.reserve(mut m, n)` makes room for `n` absent keys: after it
  returns, the next `n` insertions admit nothing, whatever removals, replacements and updates
  come between. When the map's slots have room to append `n` more entries, it does nothing.
  Otherwise, when removed entries fill at least half of its slots and the slots hold `len + n`
  entries, it drops them in place and admits nothing; in every other case it grows by
  [MEM-24](budgets.md#mem-24-logical-charges) from a need of `len + n`. A refusal leaves `m`
  unchanged. `map.try_reserve(mut m, n)` does the same and returns a refusal as `Error(c)`. A `Map` is cleaned entry by entry in insertion order, each key
  before its value, and `for take (k, v) in m` consumes one entry by entry
  ([SEM-6](semantics.md#sem-6-iteration)).
- **Index sets.** `map.index_set(source)` creates an empty `map.IndexSet[K]` that borrows
  the list `source`. `map.include_source(mut s, i)` includes the source element at `i` and
  fails with `Bounds` if `i` is outside the list. `map.include_owned(mut s, take k)` takes
  a key. Both return its ordinal. First occurrences receive dense ordinals in insertion
  order, starting at zero. An equal key retains its first ordinal for the lifetime of the
  set. The set borrows each included source element and owns each distinct key first
  included by value. It drops a duplicate passed by value.
  `map.index_len(s)` returns the number of distinct keys. `map.index_of(s, k)` returns
  the ordinal when present. `map.key_at(s, i)` returns a view anchored to `s` for ordinals
  in `0 .. map.index_len(s)`. Both lookups return `None` on a miss. Reading by ordinal
  takes constant time. Lookup by key and insertion take expected amortised constant time
  apart from the cost of reading and comparing keys and cleaning a duplicate.
- **Order.** `order.compare(a, b)` returns the `Order` that `<` decides for every
  `ordered` type: `Less` when `a < b`, `Greater` when `b < a`, and `Equal` otherwise. It
  orders the two values once, leaving at the first component that differs, so a `String`,
  `Text` or `List[u8]` is read over its common prefix once. Its signature is `noalloc`
  for every `T: ordered`, including recursive shapes. It raises no catchable failure
  and takes one step whatever the values, as each core call does
  ([MEM-30](budgets.md#mem-30-step-bounds)). `std.order` extends this module with `min`, `max`,
  `clamp` and the `Order` combinators.
- **Integers.** The `integer` and `float` bounds ([OWN-4](ownership.md#own-4-bounds)) say
  which numeric types a core parameter ranges over. `int.widen` is accepted only where
  every `T` fits in `U`, and `int.truncate` only where `U` is no wider than `T`
  ([SEM-1](semantics.md#sem-1-integers)). `int.narrow` fails with `Overflow` when the value
  does not fit. `int.truncate` keeps the low bits of the destination's width.
  `int.wrapping_u64(x)` accepts any `T: integer` and returns the value modulo 2^64.
  It sign-extends signed inputs and zero-extends unsigned inputs, so `-1i8` gives
  `int.U64_MAX` and `255u8` gives `255u64`.
  `wrapping_neg` and `wrapping_shl` work modulo 2^width, `wrapping_shl` taking
  its count modulo the width. `int.rotate_left(x, n)` and `int.rotate_right(x, n)` rotate the
  width's bits of `x` (a signed `x` by its two's-complement bits) by the `u32` count `n` modulo
  the width, and `int.swap_bytes(x)` reverses the bytes of `x`, so it returns `x` on an 8-bit type.
  None of the three fails or admits bytes, and each call takes one Step
  ([MEM-30](budgets.md#mem-30-step-bounds)), whatever the count. `int.abs(a)` is `a` on an unsigned type; on a signed type it is `-a`<!-- doc-ref: external --> for
  a negative `a` and `a` otherwise, so `int.abs(MIN)` fails with `Overflow` at the call, as `-MIN` does. `checked_div` returns `None` for a zero divisor and for `MIN /
  -1`. `int.mul_wide(a, b)` returns the high and low halves of the exact 128-bit product.
  `int.add_carry(a, b, carry)` and `int.sub_borrow(a, b, borrow)` take two unsigned
  words and one boolean bit. They return the low word and the outgoing carry or
  borrow bit. `int.div_wide(hi, lo, divisor)` returns `Some((quotient, remainder))`
  for the unsigned numerator with high word `hi` and low word `lo`. It returns
  `None` if the divisor is zero or the quotient exceeds a word. All three are `noalloc`.
  `int.ilog2(x)` accepts only an unsigned `T` and returns `None` for 0, otherwise `Some` of
  floor(log2(x)) as a `u32`; it neither fails nor admits bytes and takes one Step. `int.parse` reads ASCII decimal digits, with one leading `-` for a signed `T` and no other
  sign, space or underscore. It checks the whole grammar before the range: it returns
  `Empty` for an empty string, `Invalid(0)` for a lone `-`, `Invalid(i)` at the byte
  position `i` of the first byte that is not allowed, and `OutOfRange` only for a valid
  numeral whose value does not fit.
  `div_floor` and `div_ceil` round the quotient toward negative and positive infinity.
  `div_euclid` pairs the quotient with a remainder in [0, |divisor|). All three
  follow division's `Division` and `Overflow` failures. `rem_euclid` fails only
  on a zero divisor and gives zero for signed MIN % −1.
  `checked_rem` returns the truncating remainder, with `None` only on zero.
  `wrapping_div` and `saturating_div` still fail on zero. For signed MIN / −1
  they give MIN and MAX respectively.

  `checked_neg` and `checked_abs` return `None` when the result cannot fit.
  `saturating_neg` and `saturating_abs` clamp to the destination range.
  Unsigned checked negation succeeds only at zero and unsigned saturating
  negation gives zero. `wrapping_abs` returns MIN on signed MIN. `signum`
  returns −1, 0 or 1. `unsigned_abs` returns the exact magnitude as u64.
  `midpoint` truncates the exact mean toward zero.

  `is_power_of_two` recognizes positive powers of two. `next_power_of_two`
  and `checked_next_power_of_two` choose the smallest positive power at least x,
  including 1 for x ≤ 1. They give `Overflow` and `None` respectively if it
  cannot fit. `count_zeros`, `leading_ones`, `trailing_ones` and
  `reverse_bits` use the original width. `wrapping_shr` takes the count
  modulo that width. `checked_shl` and `checked_shr` give `None` for counts
  at least the width and otherwise use the regular shift. Right shift sign
  extends signed operands.

  `pow`, `checked_pow`, `wrapping_pow` and `saturating_pow` use a u32
  exponent and multiplication under the corresponding overflow policy. They
  give 1 at exponent zero. The loops square only when another exponent bit
  remains, with at most 32 product multiplications and 31 squarings.
  These generic operations allocate nothing.
- **Floats.** `float.widen[A: float, B: float](x: A) -> B` requires B to
  represent every A value exactly, including subnormals and infinities.
  `float.narrow[A: float, B: float](x: A) -> B` converts in the other cases
  with one nearest-even rounding. Both accept identical types. Neither
  `bf16` nor `f16` contains the other, so both directions use `narrow`.
  The same holds for the two 8-bit formats. Supply the destination by context
  or write both types, as in `float.narrow::[f64, bf16](x)`. An unsuffixed
  float literal needs an expected float type. When a conversion has no
  destination context, `f32` widens to `f64` and `f64` narrows to `f32`.
  There is no default for any other source. These defaults also apply to
  the corresponding `simd` operations, subject to the packet shape rules.
  An expected destination always takes precedence.
  `float.narrow_saturating` uses the same types and rounding as `narrow`,
  replacing overflow and infinity by the largest finite magnitude with the
  source sign. NaNs stay NaNs. `float.from_int` rounds once and `float.to_int`
  truncates toward zero, returning `NaN` or `OutOfRange` on error.
  `float.to_bits8` and `float.from_bits8` take the one-byte float types,
  and `to_bits16` and `from_bits16` take the two-byte types. The unsigned
  word width must match the float. Choose the float type by context or
  explicitly, as in `float.from_bits16::[bf16](0x3f80)`. All four constructors
  `from_bits8`, `from_bits16`, `from_bits32` and `from_bits64` return
  the canonical NaN of [SEM-2](semantics.md#sem-2-floats) for every NaN pattern and the
  exact value for every other pattern, so a round trip through the bits is exact except that
  every NaN becomes canonical. These, with `char.from_u32` and `char.to_u32`, are all the
  numeric conversions. Core's other float operations are `+ - * /`, unary `-`,
  `float.mul_add`, `float.sqrt`, `float.abs`, `float.floor`, `float.ceil`, `float.trunc`,
  `float.round` (ties away from zero) and `float.round_even` (ties to even). Each is the IEEE
  754 operation, correctly rounded, so its result is exact or the nearest representable
  value. A NaN operand gives the canonical NaN; `sqrt` of a value below zero gives the
  canonical NaN, `sqrt(-0.0)` is `-0.0` and `sqrt` of `+∞` is `+∞`; `abs` clears the sign;
  the rounding operations return zeros and infinities unchanged and keep the sign of a zero
  result, so `float.floor(-0.5)` is `-1.0` and `float.ceil(-0.5)` is `-0.0`.
  The predicates `float.eq`, `float.lt`, `float.le`, `float.gt` and `float.ge` each take
  two operands of the same type `F: float` and return `bool`. They implement IEEE 754
  `compareQuietEqual`, `compareQuietLess`, `compareQuietLessEqual`, `compareQuietGreater`
  and `compareQuietGreaterEqual`, respectively. All five return `false` if either operand
  is NaN. Negative and positive zero compare equal, and negative and positive infinity
  are below and above every finite value, respectively.
  No other float operation is in core: `sin`, `cos`, `exp`, `ln`, `pow`, `min`, `max` and the rest are not
  correctly rounded on every target, or not one IEEE operation, and are library code over
  these.
- **Host.** A path is resolved relative to its `Dir` and may not leave it, through every
  traversal, symbolic links included. A **valid path** is one or more components joined by
  `/`, where no component is empty, `.` or `..`, and no byte is NUL; so it is never absolute
  and never names the `Dir` itself. Every Host operation that takes a path returns `Denied`
  for one that is not valid, or that leaves its `Dir`, and then has no host effect.
  A provider gives a `Dir` this confinement or does not exist; none opens a path any weaker
  way, and there is no fallback that resolves paths itself. On Linux the host's provider
  needs `openat2` (Linux 5.6 or later) for a nested path and for finding a working directory
  below a grant. Every sandbox in force must permit it, which a version check alone cannot
  show. Where the call is refused, an operation that opens a nested path fails, before Linux
  5.6 with `Other(38)`. A run whose grant names `discover_cwd` tries the call before `main` when it starts below the
  granted directory. If it is refused, the run does not start
  ([CAP-4](capabilities.md#cap-4-entry-grants)): it runs no program code, has no host
  effect, and its one line names the grant and says whether Linux is older than 5.6 or
  `openat2` is blocked.
  `OpenMode`:
  `ReadDevice` opens an existing file read-only with Linux `O_DIRECT` or Darwin
  `F_NOCACHE`. `read_at` requires the offset, spare length and start of spare storage to be
  multiples of 65,536. A final read can return fewer bytes at EOF. An unaligned
  read or a sequential `read` returns `Other(22)`. The Linux
  provider checks published direct-I/O alignment before accepting the file.
  `Other(host.DEVICE_READ_UNAVAILABLE)` identifies a filesystem that cannot
  supply this mode, including memory filesystems and the in-memory providers.
  Other open and read failures retain their usual errors.
  `Read` opens an existing file for reading (`NotFound` when absent); `Write` opens for
  writing, creating the file when absent and emptying it otherwise; `Append` opens for
  writing at the end, creating it when absent; `CreateNew` creates a file for writing and
  returns `Exists` when one is present; `ReadWrite` opens for reading and writing, creating
  the file when absent and never emptying it.
  `WriteExisting` opens for writing only, starting at offset zero. It preserves the file
  contents and returns `NotFound` without creating anything when the path is absent.
  Windows uses `OPEN_EXISTING` with write access for the same behavior.
  Opening a named pipe (FIFO) never waits for its
  other end: `Read` succeeds with no writer, and a mode that only writes fails with `Other(6)`
  when nobody reads. A later read or write of the pipe may wait, and that wait can hold up the
  program's other tasks and cannot be cancelled. A Unix host gives a new file mode 0666
  less the process umask. `Durable` is `Write` with a
  persistence guarantee for each successful write's byte range and the
  metadata needed to read it back. A crash may keep or lose earlier buffered
  writes to other ranges of the same file. Use `host.sync` to persist the whole
  file. `Direct`
  is `Durable` whose `write_at` and `host.zero_at(f, at, len)` (write `len` zeros at `at`)
  take offsets, lengths and buffer addresses that are multiples of 4,096, else `Other(22)`
  with no effect; the host checks this on every provider. A crash while such a write is
  issued keeps any subset of its 512-byte sectors old or new, in the sim fs and the crash
  bridge too. A failed write can leave bytes readable that a crash takes back.
  A process's exit does not wait for
  its in-flight direct writes, so another process can run while they land: a program that hands such a
  file to another process orders the handoff itself, as Store does with an exclusive `host.try_lock` on
  the writing handle, which the kernel holds until the last request issued through it completes
  ([Store §3.3b](../../core/programs/store/STORE-SPEC.md)). A read never returns bytes the host failed to read: an unreadable page is an
  error for the read that reaches it, never zeros. `host.read` appends to `buf` at most its spare
  capacity and advances the cursor by the returned count. `Ok(0)` means EOF. A buffer
  with no spare capacity gives `Error(NoSpace)` before issue, even at EOF.
  A read that returns an error has appended nothing
  and moved no cursor, so a partial read is delivered as `Ok`. A successful `host.write`
  committed all of `b`; a `WriteError`'s `written` bytes stay written. Streams take bytes
  the same way: `stdout.write_bytes(out, b)` and `stderr.write_bytes` commit a prefix of
  `b`, all of it on `Ok`, and `written` counts the bytes of `b` committed, at any byte
  boundary; `stdout.write(out, s)` and `stderr.write` are those operations on
  `string.as_bytes(s)`. So the rest of a partial write is `list.slice(b, written, len)`,
  a view of bytes, and no caller has to form a `String` from a part of a scalar.
  `stdout.write_line(out, s)` and `stderr.write_line` are one provider operation over the
  bytes of `string.as_bytes(s)` followed by the one byte `0x0A`, so no other task's output
  is ordered between a line's text and its newline
  ([CONC-10](tasks.md#conc-10-event-order)); their `written` counts bytes of that
  composite, so `written == string.byte_len(s) + 1` means the whole line is out, and
  `written <= string.byte_len(s)` means the LF was not committed. A slow reader of a
  standard stream stops only the task that writes to it: the write waits for room, and the
  worker runs its other tasks. The bytes of one write stay together in the
  program's output. Later writes to the
  same stream wait behind it in the order they came, also those to the other standard stream
  when both are the same file. A cancellation reaches a write that waits. Before
  its first byte it raises `Cancelled`; after it the write ends with
  `WriteError(written, Other(ECANCELED))`, and the next write goes on from there. The host
  leaves the descriptor's flags as they are, since other processes can share them. In a
  simulated or recorded run a write waits with its worker, so the order of steps does not
  depend on the reader. On macOS
  the kernel gives no count for a write it took part of and then failed, as when a pipe's
  reader goes away while the writer waits for room. So the host there waits for room in a
  pipe before each write longer than `PIPE_BUF` and offers no more than
  that room, which the kernel takes whole: `written` is exact while the program is the
  stream's only writer, and with another writer it is never more than was committed.
  `host.try_lock` tries
  an exclusive advisory lock without waiting: `Ok(true)` when the handle holds it (also when
  it already did), `Ok(false)` when another holder has it, and on an error it acquires
  nothing. `host.unlock` of an unlocked handle returns `Ok(())`; a failed unlock leaves the
  lock held. `host.close` consumes its file whatever it returns and always ends its lock;
  an error reports the host's close outcome. `host.mkdir` creates one directory, `Exists`
  when present, with mode 0777 less the umask on a Unix host; `host.remove` removes one file or empty directory. `host.mkdtemp(d, mut
  name)` checks for at least `host.TEMP_NAME_SPARE_BYTES` (32 bytes) of spare capacity in
  `name` before issue. With less capacity it raises `Bounds` and changes nothing. The bytes already in `name`, possibly none,
  are a prefix: `mkdtemp` creates a new empty directory in `d` named the prefix followed by
  a fresh suffix of 1 to `host.TEMP_NAME_SPARE_BYTES` ASCII letters and digits, appends only the suffix, so `name` is
  then exactly the new directory's name, and returns a `Dir` rooted at it. A Unix host gives
  it mode 0700. A prefix with
  which that name is not a valid path of one component (it holds a `/` or a NUL) gives
  `Denied`. On an error it creates nothing and appends nothing. `host.remove_empty_dir(d, path)`
  removes an empty directory beneath a writable `Dir`, returning `Ok(true)` when removed and
  `Ok(false)` when it still holds entries (without touching them). A missing path gives
  `NotFound`, a read-only `Dir` gives `Denied`, and a regular file or symbolic link fails
  without unlinking it. Use `host.remove(d, p)` to delete a regular file, symbolic link, or
  empty directory. `host.remove_tree(d, name)` removes such a directory without
  following symbolic links; on an error it may have removed part of the tree, and nothing
  removed is restored. A name that `remove`, `remove_empty_dir` or `remove_tree` removed is
  free when the call returns, even while another handle keeps the file or directory open. A
  Windows volume without POSIX deletion (FAT, some network shares) keeps the name until the
  last of those handles closes. `host.rename(d, from, to)` gives the regular file or symbolic link
  `from` the name `to`, both in the one `Dir` `d`, replacing an absent name, regular file or
  symbolic link at `to`. The link itself is moved or replaced, and its target is never
  followed, opened or changed. Moving a symbolic link as `from` requires the `CreateLink`
  right on `d`; without it the result is `Denied`. Replacing a symbolic link at `to` with a
  regular file does not require `CreateLink`. A directory or any other kind of entry at
  either final component is `Denied`. The final component of either path is not followed as
  a symbolic link. It returns `NotFound` when `from` is absent, and `Denied` when `from` is a directory
  or other kind, or `to` names a directory or other kind. On an error it renames nothing.
  When both names identify the same file or symbolic link it succeeds and changes nothing.
  Native hosts inspect the final kinds before `renameat`; if a concurrent change wins that
  check, the underlying descriptor-relative rename still never follows a final link or
  leaves `d`, and POSIX rename semantics decide the changed entry's result. `host.rename_new(d, from, to)`
  moves the regular file (or symbolic link when `d` holds `CreateLink`) `from` to `to` only
  when `to` is absent, failing `Exists` without replacing an existing entry in one syscall
  (`renameat2(..., RENAME_NOREPLACE)` on Linux, `renameatx_np(..., RENAME_EXCL)` on macOS,
  `MoveFileExA(..., 0)` on Windows); where the filesystem cannot do that, it fails and moves
  nothing. Its atomicity is
  visibility only: an `open` of `to` finds the old entry or the new one, never neither, and
  `rename` makes nothing durable, so after a host crash either name may hold the entry unless
  a later `host.sync_dir(d)` returned `Ok(())`. The Windows runtime refuses a symlink or
  reparse point at either final component because its confined adapter cannot provide this
  link-moving contract.
  `host.rename_dir(d, from, to)` atomically moves the directory `from` to the absent name
  `to`, both strictly beneath the one `Dir` `d` (`renameat2` with `RENAME_NOREPLACE` on Linux,
  `renameatx_np` with `RENAME_EXCL` on Darwin), keeping its subtree intact. It never overwrites
  an existing entry: it returns `Exists` when `to` already names a file or directory (including
  when `from` and `to` name the same directory). No symbolic link in any component of `from`
  or `to` is followed; a symbolic link in either path (including a final link at `from` or `to`),
  an invalid or escaping path (including `.`), a read-only `Dir`, a non-directory `from`, or an
  ancestor-to-descendant move (`to` beneath `from`) returns `Denied`. An absent `from` or parent
  directory returns `NotFound`. On an error it moves nothing. Its atomicity is visibility only:
  a lookup observes the directory at `from` or at `to`, never both and never neither, and live
  handles to the moved directory or entries beneath it keep referring to their underlying objects.
  `rename_dir` makes nothing durable by itself: after a host crash, the directory may appear at
  `from` or at `to` unless a later `host.sync_dir` on the affected parent directory (or on both
  the old and new parent directories when `from` and `to` have different parents) returned
  `Ok(())`. In the simulated host (`std.sim.fs`), a directory rename is recorded as one atomic
  pending name change until its parent directory syncs.
  `host.rename_dir_raw(d, from, to)` moves a directory between checked byte paths with
  the same confinement and no-overwrite rules.
  `host.exchange_dir(d, from, to)` and `host.exchange_dir_raw(d, from, to)` atomically
  exchange two existing directories beneath `d`. Both subtrees stay intact. Neither name
  disappears during the exchange. Both parents must be reachable without following links.
  After a successful exchange, sync both parents for durability.
  `host.executable_relative(d, mut out)` returns the byte length of the running executable's
  path below `d`. It appends the path only when the entire path fits in the spare capacity of
  `out`. The call waits and allocates no storage.
  `host.hard_link(source, from, destination, to)` adds a second name for the same regular
  file. Both directories must be writable and on the same filesystem. A served pair must
  belong to the same provider. A read-only directory or a final source symlink gives
  `Denied`. A missing source gives `NotFound` and an existing destination gives `Exists`.
  Removing either name leaves the other valid. Windows returns `Other(38)` for writable
  directories and `Denied` if either is read-only.
  `host.set_times(d, path, access, modified)` updates a regular file through a writable
  directory. A missing file gives `NotFound` and a final symlink is refused. Each
  `FileTime` is `Leave` to preserve the value, `Now` for the kernel's current
  time, or `Exact(ns)` for signed nanoseconds since the Unix epoch. `(Now, Now)`
  lets a writer renew the file even when the writer does not own it. An explicit
  timestamp or a change to just one time requires ownership or equivalent privilege.
  The filesystem can round to its supported precision. Windows returns `Other(38)`
  on a writable directory and `Denied` on a read-only one.
  `host.open_dir(d, p)` returns a `Dir` rooted at the existing directory `p`, with the same
  confinement ([CAP-7](capabilities.md#cap-7-attenuation)). It gives `Denied` when `p` names
  anything other than a directory, without following a final symbolic link.
  A `host.RawPath` (`std.dir.RawPath`) owns a checked relative path. `host.component(b)`
  checks one name of 1–1,023 bytes. `host.raw_path(b)` checks a path of 1–4,095 bytes,
  with names separated by a single slash. Both return `Result[RawPath, NameError]` and
  reject empty names, `.`, `..` and NUL. A leading or trailing slash is invalid.
  `host.path_bytes(p)` borrows the exact bytes. `host.path_text(p)` returns a borrowed
  text view only for valid UTF-8. `host.path_into_bytes(take p)` unwraps the owned
  `Bytes` without copying. `host.path_into_text(take p)` moves valid UTF-8 bytes into an
  owned `String` without copying, or returns `Error(p)` unchanged. A host that cannot encode a name without changing its
  bytes reports `Other(host.PATH_ENCODING)` (92, Darwin EILSEQ). A path conveys no directory rights and pins no inode.
  Raw forms of open, stat, narrow, entries, remove, remove_empty_dir, remove_tree, mkdir, rename, rename_new, hard_link,
  set_times and sync_dir_at use the same host operations, tape arguments, rights and
  containment as their text forms. Only the text form of sync_dir_at also accepts `""`
  or `"."` for the grant root. Use `sync_dir` for that directory.
  `host.open_regular(d, path)` opens a regular file read-only without following a symbolic
  link in any component. Only the file stays open. It gives `Denied` for a link, a parent
  that is not a directory or a final entry that is not a regular file, and `NotFound`
  for a missing component. `host.mkdir_mode(d, name, mode)` requires a writable
  directory with `SetMode`. It accepts modes through `0o3777`, including search
  bits without `CreateExecutable`. An existing name returns `Exists` unchanged.
  The host creates with `0o700`, sets and checks the exact mode through the new
  directory descriptor and returns `Other(5)` for a mismatch. On failure after
  creation it attempts to remove the empty directory and retains the original error.
  `read_link`, `create_link`, `mkdir_mode`, `create_mode` and `create_executable`
  accept the same nested paths and refuse parent links. A link target is separate byte data.
  `host.open_scoped(d, p)` (`std.dir.open_dir`) and `host.open_scoped_raw(d, name)`
  pin an existing directory beneath a live local `Dir`. The resulting `HostDir`
  (`std.dir.ScopedDir`) owns its descriptor and consumes no retained grant slot.
  Drop or `std.dir.close` closes it immediately. `host.open_child` and
  `host.open_child_raw` descend from that descriptor. Each child keeps its
  parent's restrictions, without authority to recover the root path. `host.open_regular_in`
  opens one regular file for reading. `host.entries_in` opens an independent listing of
  the handle (`None`) or a directory below it (`Some(p)`). All resolve relative to the
  supplied descriptor and refuse absolute paths, empty components, NUL, `.`, `..` and
  symbolic links. Closing the parent leaves successfully opened children usable.
  `host.stat_meta` and `host.stat_meta_raw` take a `Dir`. `host.stat_in` and
  `host.stat_in_raw` take a `HostDir`. They follow the same path rules but report a
  final symbolic link itself. `EntryMetadata` carries kind, byte size, allocation in
  512-byte blocks, inode, device and signed modification nanoseconds since the Unix epoch.
  `host.next_entries_meta` appends whole [metadata records](../../core/std/api/dir.md#entry-metadata)
  on the listing's cursor, obtaining each entry's fields relative to its open descriptor.
  It requires `host.ENTRY_META_RECORD_BYTES` (1066) spare bytes before issue or fails
  with `Bounds`. It returns the record count, zero at EOF. Errors preserve buffer length
  but can advance the cursor. These scoped and extended metadata operations are live-only.
  Served handles give `Denied` and no new operation uses a tape record.
  `PosixMetadata` reports kind, size, signed modification and inode change nanoseconds,
  owner and group IDs (`uid`, `gid` as `u32`), permission and special bits (`mode` as `u16`),
  inode and device (`inode`, `dev` as `u64`) from one stat. `host.posix_metadata_in(d: HostDir,
  name: RawPath)` describes the final component without following a final link.
  `host.next_entries_posix_meta(mut h: HostEntries, mut buf: Bytes)` appends whole
  [POSIX records](../../core/std/api/dir.md#posix-entry-metadata) with the same cursor,
  count, EOF and error rules as `host.next_entries_meta`, requiring
  `host.ENTRY_POSIX_META_RECORD_BYTES` (1076) spare bytes.
  Both require live local handles opened with `ReadPosixMetadata`.
  A missing right gives `Denied`. A listing opened from a `Dir` or `HostDir` keeps
  its effective rights, including restrictions, even after its parent closes.
  `host.entries(d, at: Option[String])` opens a `HostEntries` listing of `d`'s root for `None`, or
  of the directory at `p` for `Some(p)`, with `host.open_dir`'s confinement and refusals.
  The listing is a mechanical resource whose finalizer closes its descriptor. `host.next_entries(mut h, mut buf)` appends whole records
  (kind byte, `u16` little-endian name length, name), never `.` or `..`, in host order, and
  `Ok(0)` when exhausted. It fails with `Bounds` before issue when `buf` has less than
  `host.ENTRY_RECORD_BYTES` (1026) bytes spare: one record with a 1023-byte name, the longest
  any host lists. `host.stat(d, p)` and `host.stat_file(mut f)` report kind, size,
  modification nanoseconds and inode without following a final symbolic link. `host.read_at` and
  `host.write_at` read and write at an offset without moving the cursor, with `host.read`'s
  and `host.write`'s partial results. `read_at` needs a readable handle and `write_at` a
  writable one that is not `Append`, or they give `Denied` with no host effect
  ([dir](../../core/std/api/dir.md), [file](../../core/std/api/file.md)).
  `host.write_behind(mut f, at, len)` paces writeback and is **not** a barrier: it starts
  writing the cached bytes of `[at, at + len)` to the device, then waits until those of
  `[0, at)` are written. It makes no byte durable, writes no metadata and flushes no device
  cache, so `host.sync` is still required. `len` 0 only waits, `at` 0 only starts, and a range
  that ends past 2^63 - 1 fails with `Other(27)` and no effect. It needs what a write needs:
  a file not open for writing gives `Denied`. Any host error is returned. After one, bytes of
  the file may be lost and the file must be discarded: a host reports a writeback error to an
  open file once, so a later `host.sync` can succeed over the loss. A host without the call
  (macOS, Windows, a Linux kernel that lacks it) does nothing after those checks, and
  `host.sync` then reports every error. Cancelled before the host starts it, it has no effect;
  after that its result is returned. `host.map_file(mut f, at, len)` maps `[at, at + len)` of a
  file open for reading, read-only, until the file is closed. A file has at most one map: a second
  gives `Exists`. `len` 0 or an end past 2^63 - 1 gives `Other(22)`, and more than 1 TiB
  `Other(12)`. `host.mapped_read(mut f, at, len, mut out)` appends exactly `len` bytes at file offset
  `at` by copy, and gives `NoSpace` when `out` has less spare capacity. No value ever refers to the
  mapped file. When the file no longer reaches the page of a read, it gives
  `Other(host.MAP_TRUNCATED)`; the rest of its last page reads as zero. A page that is not in memory
  stops the thread until the disk answers. `host.advise_map(mut f, at, len, advice)` hints the use of a
  range and changes no answer. A range outside the map gives `Other(22)`, and any error leaves `out`
  unchanged. Served and simulated files, recorded runs, embedded runtimes and file systems
  without maps give `Other(host.MAP_UNAVAILABLE)`, and a Windows build of a program that reaches these
  operations is refused. [`std.mmap`](../../core/std/api/mmap.md) reads with `host.read_at` there.
  `host.sync(mut f)` and `host.sync_dir(d)` are the two sync barriers. `host.sync(f)` returns `Ok(())` once every byte of `f`'s file written
  before its issue, through any handle, survives a host crash, with the file's length and
  whatever else reading those bytes back needs; it makes no name durable. `host.sync_dir(d)`
  returns `Ok(())` once every name in the directory `d` is rooted at that was created,
  renamed or removed before its issue survives a host crash in that state; names in its
  subdirectories are not covered. `host.sync_dir_at(d, p)` is `host.sync_dir` for the directory
  at `p` beneath `d`, or for `d` itself when `p` is `""` or `"."`. It follows no symbolic link in
  any component and holds no handle afterwards. `host.sync_dir_at_raw(d, p)` supplies the same
  directory path as a `RawPath`, preserving non-UTF-8 bytes. The text and raw forms have the same
  containment and cancellation rules. It gives `Denied` when a component is a link, is
  not a directory or escapes `d`, and `NotFound` when one is absent. A failed sync is an **unknown outcome**: which of those
  bytes or names survive a crash is not known, and a later success of the same barrier
  says nothing about them. Each is a cancellation point at its issue only, and the host
  provider completes it at its issue ([CONC-7](tasks.md#conc-7-cancellation-points)), so
  cancellation never interrupts one. The run's other tasks keep running during a sync. It may hold up
  the thread that runs them only while each of them waits for a task of the run, so that nothing but
  the syncing task could make one ready. `host.mkstemp(d, mut name) ->
  Result[HostFile, IoError]` is `host.mkdtemp` for a regular file. It applies the same
  `host.TEMP_NAME_SPARE_BYTES` check (`Bounds` before issue), prefix rules and fresh suffix. It makes one
  exclusive create that never opens an existing file, and a result open for writing as
  `CreateNew` opens one. It is a cancellation point at issue only, and a cancellation
  observed at delivery closes the handle and leaves the file created. The issue records
  `d`'s ordinal, the prefix and spare capacity, and delivery records the file's ordinal
  and suffix. The provider's `DirOp` carries `Mkstemp(dir: u64, prefix: u64, room: u64)`,
  answered `File(u64)` with the suffix staged by `provide.fill`, and `Entries(dir: u64, path:
  u64)`, where path length 0 means `None`.
  ([file](../../core/std/api/file.md#replace), [dir](../../core/std/api/dir.md#listing-below-a-path)).
  `host.wall_ms` is milliseconds since 1970 and
  `host.mono_ns` never decreases in a run. `host.boot_ns` reads suspend-inclusive elapsed
  nanoseconds under the same `Clock` grant. It uses `CLOCK_BOOTTIME` on Linux and
  `mach_continuous_time` on macOS, offset by the run's monotonic epoch. The reading never
  decreases and includes time the host spent suspended. It reads once without waiting,
  allocating, or checking cancellation. `std.clock.boot_ns` exposes the same reading.
  `host.thread_cpu_ns(c: Clock) -> u64 noalloc` reads the calling OS thread's cumulative
  CPU time in nanoseconds using `CLOCK_THREAD_CPUTIME_ID` on Linux and macOS. Readings
  never decrease on the same thread and exclude time asleep. A task may resume on a
  different thread after a wait. Compare readings only on the same thread.
  `std.time.thread_cpu_ns` and `std.clock.thread_cpu_ns` expose the same reading.
  Provided clocks and simulated tests report their virtual monotonic time.
  The recording stores each live reading in a clock frame, and replay delivers that value.
  `host.sleep_until(c, deadline_ns)` returns once
  `host.mono_ns(c) >= deadline_ns`, at once for a deadline already reached. On a
  native host clock the runtime arms a one-shot high-resolution wakeup directly at
  the earliest pending nanosecond deadline (Linux `io_uring` `IORING_ENTER_EXT_ARG`
  timeout, per-poller one-shot `CLOCK_MONOTONIC` `timerfd` on `epoll`, or
  `FUTEX_WAIT_BITSET` without a poller; macOS one-shot `EVFILT_TIMER` with
  `NOTE_NSECONDS | NOTE_CRITICAL`, or `os_sync_wait_on_address_with_timeout`
  without a poller) with no millisecond rounding and no periodic tick: an idle
  runtime with no pending deadlines arms no timer and does not wake, and on an
  idle host live deadline wakeups complete well under 1 ms past `deadline_ns`
  (median overshoot below 500 µs, bounded by host high-resolution timer slack and
  dispatch). It is a
  cancellation point at its entry and while it waits
  ([CONC-7](tasks.md#conc-7-cancellation-points)), and its completion passes the replay
  point ([CAP-8](capabilities.md#cap-8-the-replay-point)). A relative sleep is
  library code over it. `host.wait_until(c, deadline_ns)` waits on the same monotonic
  deadline and returns `Ok(())` when it is reached or `Error(Aborted())` on cancellation.
  Recording and replay use the same clock operation.
  `host.sleep_until_wall(c, at_ms)` is the absolute wall-time wait:
  it returns once `host.wall_ms(c) >= at_ms`, at once for a reading already reached, and
  the run is not woken for it before then. The host provider measures what remains on its
  monotonic clock from a fresh pair of readings, and reads both clocks again when that
  measure runs out, so a wall clock set back while it waits lengthens the wait. A wall
  clock set forward does not shorten a measure already running. It is a cancellation
  point and passes the replay point as `host.sleep_until` does. No host operation admits, and `host.read`, `read_at`, `write`, `write_at` and `random` are
  `noalloc`; every byte it returns
  lands in capacity the caller already holds. `HostFile` is a mechanical resource
  ([MEM-24](budgets.md#mem-24-logical-charges)): its finalizer closes it and ignores the
  outcome. `host.random(r: Random, mut b: Bytes)` overwrites bytes zero through
  `list.capacity(b) - 1` from the host's cryptographic source and sets the length to
  capacity. Zero writable capacity raises `Bounds` before issue. A host entropy failure
  ends the run. A draw is `noalloc` and does not wait. The bytes are unpredictable and
  independent of every other value the run observes; like every provider result they pass
  the replay point at issue and at delivery ([CAP-8](capabilities.md#cap-8-the-replay-point)),
  and a simulation supplies its own.
  `host.stops(p: Process) -> Stops noalloc` subscribes to stop signals.
  `host.next_stop(mut s: Stops) -> StopSignal noalloc` consumes one
  `Interrupt`, `Terminate`, `HangUp` or `Quit`. A standalone process may call
  `host.end_by(take s, signal) -> Never` after cleanup
  ([CAP-5](capabilities.md#cap-5-provider-operations)).
  `stdin.read(i, mut buf, until)` appends at most the spare capacity of `buf` from the
  run's standard input and returns the count, `Ok(0)` only at end of input. With no spare
  capacity it gives `Error(NoSpace)` without waiting, even at end of input or after `until`,
  and so does `stdin.try_read`. Each byte the host supplies is delivered by exactly one read, whichever
  copy of `Stdin` issued it. Like the socket operations of [NET-1](net.md#net-1-socket-operation-declarations), it
  waits after issue for readiness. A cancellation already pending when any read of `Stdin` starts
  raises `Cancelled` before the read checks its buffer or takes any input
  ([CONC-7](tasks.md#conc-7-cancellation-points)). One that arrives while `stdin.read`, `stdin.read_key` or
  `stdin.read_secret` waits makes it give `Aborted`, and it gives `TimedOut` when `until` passes,
  in both cases having appended nothing. Bytes the host supplies afterwards go to the next read.
  The provider never changes the flags of the inherited descriptor
  ([stdin](../../core/std/api/stdin.md)). `stdin.read_key(i, until)` reads up to 32 bytes
  of one [terminal key](../../core/std/api/stdin.md#reading-one-key) without echo,
  restores the saved modes and leaves later input for the next read.
  `stdin.read_secret(i, uses, until)` reads one
  terminal line with echo off into a `Secret[Bytes]` and restores the terminal's modes before it
  returns ([secret input](../../core/std/api/stdin.md#secret-input)). `stdin.is_terminal(i)`, `stdout.is_terminal(o)`
  and `stderr.is_terminal(e)` return the stream's **terminal bit**: whether its descriptor
  referred to a terminal when the run started. The launcher takes the bit once per granted
  stream, before `main`, and it enters with the entry's grants
  ([CAP-8](capabilities.md#cap-8-the-replay-point)), so these calls are not provider
  operations, are `noalloc`, never wait or fail, and take one step. The bit never changes
  during the run, whatever happens to the descriptor
  ([stdin](../../core/std/api/stdin.md#terminals)). An `Env` designates name patterns over a
  snapshot of the environment that the launcher takes before `main`. The snapshot holds
  the covered variables whose names are UTF-8, lives outside every limit and never
  changes. `env.get` gives `Denied` for a name no pattern covers, `None` for a covered
  name that is not set, and `NotUtf8` for a value that is not UTF-8. `env.get_bytes`
  applies the same name and grant checks and borrows the value bytes without checking
  UTF-8. On Windows the standalone runtime returns the bytes of `GetEnvironmentVariableA`
  in the active ANSI code page. `env.len` and `env.name` list the covered names bytewise,
  and `env.narrow` intersects patterns
  ([CAP-7](capabilities.md#cap-7-attenuation), [env](../../core/std/api/env.md)). They
  are not provider operations: the snapshot enters with the entry's grants
  ([CAP-8](capabilities.md#cap-8-the-replay-point)).
- **Other results.** `box.unbox` returns the payload and refunds the node. `ParseError`'s
  `Invalid` holds a byte position. A
  `Box`, `Rc` or `Arc` is read through its payload where its own type does not fit
  ([OWN-8](ownership.md#own-8-views)).
  `task.check_cancel()` and `task.yield()` fail with `Cancelled` when a request is pending, and
  `channel.new(0)` fails with `Bounds`.
- **Built-in forms.** `dest.put(mut d, L)` and `emit(take w, L)` accept only a construction
  literal `L` ([MEM-4](memory.md#mem-4-sized-destinations)). `clone` and `clone_in` are
  typing forms whose result type selects what is copied ([MEM-17](memory.md#mem-17-clone)).
  `emit`'s operand for each writer type is MEM-4's. `writer.scalar` and `writer.push` take a
  writer of `Text`; `writer.close` one of `Text`, `SeqSpan[T]` or
  `IndexedSpan[T]`; the other `writer` operations one of `SeqSpan[T]` or `IndexedSpan[T]`,
  with `T` their element; any other writer is refused at the argument, MEM-4.
- **Sequences.** `seq.nth` walks `i` elements and returns `None` past the count;
  `indexed.get` and `seq.get` return `None` past it after one test.

*Not normative.* A key index over a JSON object is library code, not core. Its contract:
for a `u32` document, an opaque owner holds the object's immutable `IndexedSpan[Member]`
and a `List[u32]` of the `m` member ordinals, reserved exactly, so it admits
`round8(4 × m)`; its own logical size is 40. The ordinals are sorted by key bytes, then by
ordinal. A lookup finds the lower and upper bounds of the equal keys by binary search, so
it makes `O(log m)` key comparisons however many keys are equal, and takes the greatest
ordinal; rendering visits each key at its first ordinal with that last value. A wider
document needs `u64` ordinals or a width error. No operation replaces the source alone or
takes unchecked offsets, and nothing in the document moves.

## SHA-512

See the [SHA-512 laws](core-crypto.md#sha-512).

## Signature verification

See the [signature verification contract](core-crypto.md#signature-verification).

## Argon2id

See the [Argon2id contract](core-crypto.md#argon2id).

### Argon2id laws

See the [Argon2id laws](core-crypto.md#argon2id-laws).

## Provide

See the [provider operations contract](provider-operations.md#provide).
