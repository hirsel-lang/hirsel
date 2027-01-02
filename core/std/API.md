# Hirsel standard library: API contracts

Admit a module to `std` when it meets all three conditions. It is universal across real
Hirsel services and CLIs. It has one settled, familiar shape with either an RFC or a spec
behind it or an implementation under about 300 lines. It must get a Hirsel invariant right,
such as `bound bytes` and `Capacity`, `Secret[T]` redaction, explicit capabilities, constant-time
cryptography, or deterministic simulation with `Clock` and `Pcg`. As a tie-breaker, put
it in `std` if an agent would otherwise hand-roll 80 lines of subtle, bug-prone boilerplate.

Keep modules in separate libraries when they pick an opinionated or competing style, as web
frameworks, ORMs, auth stacks, rich CLI frameworks, and caching or DataLoader policies do.
The same applies to modules that track vendors or fast-moving protocols, such as database,
cloud, and LLM SDKs, or that are heavy or specific to one domain, such as media, HTML,
YAML, XML, and domain engines.

[`hirsel.hdata`](hirsel.hdata) maps each module to one or more `.hirsel` files.
Each public module has a contract in `api/<module>.md`. This document explains how
to read contracts, name modules and run contract tests. Signatures and implementations
live in the source files. Generate the [operation index](API-INDEX.md),
[capabilities](CAPABILITIES.md) and lexer keyword list from the checkout
root. Pass the core interface first, then std. Use `--check` in place of
`--write` to fail on stale files, or omit the mode to print just the index.

```bash
{
  hirsel inspect --core --interface --json --libraries core &&
  hirsel inspect --std --interface --json --libraries core
} | hirsel run core/tools/std_api_index --frozen -- --write
```

**HTTP servers.** Start with [`http.defaults()`](api/http.md) and set the head,
field, body and retry limits for your listener. [Routes](api/router.md) can
override the body limit and select CONNECT authorities. WebSocket upgrades
share an [origin policy](api/http_origin.md). [Range sources](api/http_range.md)
can supply a modification timestamp alongside their ETag.

**Core and std code.** `core/core/*.hirsel` contains the core types, engine-backed
operations and Hirsel bodies over private kernels. `core/std/*.hirsel` extends that library
with Hirsel bodies over the public core operations. A body can therefore occur in either
directory. `Deque[T]`, `Heap[T]`, `list.swap` and `list.sort_stable` belong to core;
`list.sort` is std's unstable sort. Each public operation is declared in one module.
A plain `fn` or `const` is private to its module. A `pkg` declaration is visible only
within its package. The laws of both live in
`core/core/tests` and `core/std/tests` as `@test` functions, which `hirsel test` runs
([how to run and write them](tests/README.md)).

**Naming std from another package.** There are no imports. A module that extends core
(`arc`, `argon2`, `char`, `check`, `clock`, `crc32`, `cred`, `exec`, `float`, `int`, `list`, `map`,
`net`, `option`, `order`, `process`, `rc`, `result`, `sha1`, `sha256`, `sha512`, `string`, `task`, `telemetry` —
see the `Extends` column in [API-INDEX.md](API-INDEX.md)) merges into core's name, so `list.sort` and
`string.find` are written bare everywhere. Core collections use bare names: `Deque[T]`, `deque.push_back`, `Heap[T]`,
`heap.pop`, `list.swap` and `list.sort_stable`. The stable sort's scratch is specified
in [logical charges](../../docs/spec/budgets.md#mem-24-logical-charges). A comparator failure
preserves every element in unspecified order, and Capacity leaves the list unchanged.
The Deque ring is a List of `Option` slots,
and the Heap sifts over one List. Their modules are in `core/core`, with no
std copies or re-exports. `string.make_ascii_upper` and `string.make_ascii_lower` are core too, written over the carrier without a second UTF-8 pass; std no longer defines them, and callers keep the same names. Modules that are std's alone (`omap`, `set`, `bitset`, `hi_bitset`, `sparse_set`, `pool`, `tally`, `dir`,
`file`, and the rest with blank `Extends` in [API-INDEX.md](API-INDEX.md)) are reached from another
package through the package name: `std.omap.Map[K, V]`, `std.set.Set[u64]`, `std.bitset.BitSet`,
`std.pool.Pool[T]`, `std.sparse_set.SparseSet[T]`, `std.hi_bitset.HiBitSet`, `std.file.read(d, mut out, p)`, `std.file.Error`. Variants are
written bare (`Held(f)`, `NotUtf8`).

Use [`std.range_alloc`](api/range_alloc.md) to partition an address space into
aligned ranges. Keep each allocation handle until the range can be reused.

**Argon2.** Core supplies `argon2.id` and `argon2.derive` for raw tags.
The [PHC module](api/argon2.md) supplies `hash`, `verify` and `verify_with_limits`
for canonical Argon2id v19. Use `hash_with_options` and `verify_with_options` with
`std.argon2.PhcOptions` when a protocol specifies another variant, a key identifier
or a different parameter order.

**Authority.** The language rules live in `docs/spec/*.md` and `core/core/*.hirsel`. The core
library is source in `core/core/`; `std` restates none of it. Everything here is library code
over core, and no rule is bent to make a signature legal.

**Prior art.** Names and shapes follow Rust std (with `indexmap` and `slotmap`), Go, Zig std,
and Goose's standard library, in that order of preference, differing only where a Hirsel rule
requires it.

## HTTP client policy

Use [`http_client.limits(body_max)`](api/http_client.md#fetch) to set the response
bound. Its `request` record controls request head bytes and fields. The same record
works with `preflight` and `set_request_limits`. The pool keeps redirect credential
handling, sealed body replay and Retry-After handling independent. The default strips
cross-origin credentials, declines sealed replay and returns 429 or 503 immediately.
`proxy_profile` selects TLS for an HTTPS proxy. A low-level CONNECT request can hand
its stream and buffered bytes to `take_tunnel`.

## Output buffers

An operation whose result is a run of bytes, text or elements appends it to a buffer the caller
owns: `mut out: Bytes`, `mut out: String` or `mut out: List[T]`. `out` follows the operation's
subject, the handle or state it works on, and precedes every input, as in core's
`list.push(mut xs, x)`. The operation has that one form under its plain name, and a value
formatter is named `push` or `push_<what>`. A fresh value is a new buffer and the same call:

```hirsel
fn id_text(id: u64) -> String {
    let mut text = string.new()
    string.push(mut text, "\(id:016x)")
    text
}
```

- **Append.** The operation neither reads nor clears what `out` holds. The caller clears a
  buffer it reuses.
- **Result.** `()`, or `Result[(), E]` when it can fail, with `bool` where the allocating
  shape would be an `Option`. The appended length is `list.len(out)` after the call less
  before it and is not returned. A host read returns its count, where zero means end of input.
- **Failure.** A returned `Error` or `false` leaves `out` at its entry length.
- **Growth.** Appending grows `out` against the current limit
  ([growth](../../docs/spec/budgets.md#mem-26-growth-charges-the-current-limit)), and a refused
  growth is the `Capacity` failure of
  [admission](../../docs/spec/budgets.md#mem-21-admission), which no result type names. When
  the appended length follows from the inputs, the operation reserves all of it before its
  first write and its `Alloc:` line states that length, so a refusal leaves `out` unchanged
  and a caller that reserved that length admits nothing in the call.
- **Limits.** Spare capacity never bounds the output. A size limit that is part of the answer
  is a `max: u64` parameter counted in appended elements, and exceeding it is an error of the
  module's own type. Windowed step decoders ([flate](api/flate.md#streaming),
  [zstd](api/zstd.md)) are the one exception: a step's window is the spare capacity of `out`,
  and a step that fills it returns `NeedOutput` in its `Step` instead of growing `out`.
- **Scratch.** Working storage that is not the result is a separate `mut scratch` buffer with
  unspecified contents.
- **Marking.** A growing sink operation is unmarked. Only a writer that never grows `out`,
  claiming its whole length first and reporting a short buffer in its own error type, is
  `noalloc`.

An operation returns an owned buffer only when ownership is its contract: a constructor, a
decoded value that becomes a field of the value being built, a transfer of storage that
already exists, or a value the caller keeps beyond every buffer it holds. A result of fixed
size is returned by value as `Inline[u8, n]`.

## Files

A module with a core module's name **extends** it: `list.push` is core's and `list.sort`
`std`'s, read through one name. No extension declares a core member's name.

The generated [operation index](API-INDEX.md) lists every module and operation.
Module contracts live in [api/](api/), one file per module named `<module>.md`.
[Process](api/process.md) covers CLI child processes and the core stop wait.
After changing a module contract, regenerate the index and its links with the command above.

[JSON](api/json.md) defaults to 128 open containers and accepts a caller-selected depth.
[JWT](api/jwt.md) supports explicit audience checks, rotating keys, byte limits and caller-selected Ed25519/RSA verification profiles.
[Tree copies](api/dir.md#copying-a-tree) take a link policy. [Temporary files](api/file.md)
start at mode 0600 and support the same mode changes as other exclusive creations.

## Reading a contract

The module's `.hirsel` file holds each signature and its operation contract.
`Fails:` names the failure or returned error and which inputs survive it.
`Alloc:` states the reservation and the limit charged. `View:` names the owner
that anchors a returned view. `FREEZE` means that owner cannot be mutated while
the view lives. `Prefix:` describes host effects that remain after failure or
cancellation. `Cost:` gives the work bound; `Ex:` shows a call.

`GROWTH` follows the module's allocation rule. For list-backed collections it
reserves the replacement before refunding the old block; the module contract
states the capacity rule. Module-specific layouts and algorithms live in
`api/<module>.md`, reached through the generated operation index.
