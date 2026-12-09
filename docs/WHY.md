# Why Hirsel

Hirsel is a vertically integrated programming system. One compiled, GC-free language, capability runtime, and embedded ACID store scale from standalone native binaries, protocol stacks, and 3D games to a distributed Fleet of durable realtime services, with no cloud lock-in.

Explicit capabilities (`CAP-1`), logical byte and step budgets (`bound bytes`, `bound steps`), local complete signatures (`LANG-8`), and deterministic event order (`CONC-10`) cannot be retrofitted onto a language with ambient I/O, mutable globals, or `unsafe`. Enforcing those fences in the compiler lets the embedded Store, live Runner, deterministic simulator (`std.sim`), supply-chain auditor (`hirsel audit --since`), in-process sandbox (`isolate`, `compiler.evaluate`), and Lean 4 / TLA+ proofs all run on one mechanism. Good fences make fast systems.

Every claim links straight to evidence: `0.95×` retired instructions and `0.94×` wall time versus safe Rust ([Benchmarks](https://hirsel.ai/docs/benchmarks/)), Lean 4 ownership proofs plus Veil and 19 TLA+ models ([Verification](https://hirsel.ai/docs/verification/)), zero-import Wasm fault simulators ([Double-entry payment ledger](https://hirsel.ai/gallery/payment-ledger/)), and a live 60-bot in-process sandbox ([Brownout](https://hirsel.ai/blog/brownout/)).

```hirsel
fn count(xs: List[u64]) -> u64 {
    list.len(xs)
}
```

Calls spell out their module path, and Hirsel has no `import` statements or methods. A reader or coding agent can check what a function accepts, mutates, allocates, and reaches from its signature and body alone. See the [Primer](PRIMER.md) and [Places](PLACES.md).

## The single design bet

Most stacks bolt a language, a database, a realtime layer, a test harness, and a sandbox together across process boundaries. Putting three rules in the compiler removes the seams between them:

| Language rule | What breaks when bolted on as libraries | What falls out in Hirsel |
| --- | --- | --- |
| Explicit capabilities (`CAP-1`) | Any transitive package can open a socket, read the filesystem, or touch the wall clock; deterministic tests require mock frameworks or container orchestration. | Per-dependency authority ceilings (`hirsel audit --since`), deterministic `std.sim` fault simulation over the exact production code, and zero-container in-process `isolate` sandboxes. |
| Explicit ownership and budgets (`OWN`, `MEM-25`, `noalloc`) | Tracing GCs add tail-latency spikes; untrusted handlers or queries can exhaust host RAM or spin forever without OS cgroups. | Predictable zero-GC memory reclamation without lifetime annotations, hard `bound bytes` and `bound steps` ceilings per handler, query, or bot, and Lean 4 ownership soundness. |
| Pure-Hirsel Store and Runner over the same runtime | Serialization hops between app code and database, stale caches, ad-hoc pub-sub glue, and clock-lease split-brain on failover. | Strict-serializable embedded commits in the same process, tracked-read live query diffs, exact-version forks, and S3-direct ETag CAS without clock leases. |

## How Hirsel compares as a language

| Axis | Hirsel | Rust | Go | Elixir / BEAM | Unison |
| --- | --- | --- | --- | --- | --- |
| Memory model | Owned values, lexical views, explicit `region`, opt-in `Rc`/`Arc`; zero GC, no lifetime annotations | Borrow checker with lifetime annotations; zero GC | Tracing GC | Per-process GC on the BEAM VM | Tracing GC on the Haskell/Unison runtime |
| Speed profile | Native LLVM release (`0.94×` wall and `0.95×` instructions vs safe Rust on 30 Structures cases) | Native LLVM (reference systems speed) | Native compiled; GC and allocation overhead | VM bytecode / JIT; NIFs for CPU-heavy loops | Bytecode / native JIT; runtime overhead from GC and functional data structures |
| Capabilities and supply chain | Compile-time `CAP-1` grants plus per-dependency `authority` ceilings (`hirsel audit --since`) | Ambient std and OS; any crate can call libc, net, fs, or `unsafe` | Ambient std and OS; any package can import `net` or `os/exec` | Ambient OS and NIFs; strong process isolation, no capability confinement | Algebraic abilities track effects in types; no per-dependency native authority ceiling or byte/step budgets |
| Concurrency and determinism | Structured tasks, channels, deterministic event order (`CONC-10`), `std.sim`, `hirsel tape replay` | Multi-threaded async or OS threads; deterministic sim requires custom harnesses (`madsim`, Turmoil) | Goroutines and channels; non-deterministic scheduler | Preemptive actors and supervisors; non-deterministic scheduling | Lightweight threads and distributed abilities; non-deterministic runtime scheduling |
| Escape hatch and FFI | No `unsafe`; Wasm-contained `Foreign` (Linux) or audited pinned native `Foreign` (refuses replay) | `unsafe` blocks and direct C FFI | `cgo` | NIFs and Ports | Host FFI / foreign functions |
| Source files and maturity | Ordinary source files in Git; pre-1.0 (`v0.4.x-pre` / `v0.5.0-pre`), small package set | Ordinary source files; huge mature crate graph | Ordinary source files; huge mature library set | Ordinary source files; mature Phoenix and OTP stack | Content-addressed codebase stored in a SQLite database managed by UCM; small library set |

### When each peer wins

Rust is the stronger choice when you need `unsafe` for kernels, device drivers, or bare-metal targets, or when your project depends directly on the mature Rust crate graph.

Go wins when team onboarding speed, static cross-compilation across every OS including Windows, and mature cloud infrastructure libraries matter more than zero-GC tail latency or capability confinement.

Elixir / BEAM is the right fit when you want Phoenix, LiveView, Oban, and decades of proven soft-realtime telecom operations without building on a pre-1.0 toolchain.

Unison shines when you want pure functional programming with algebraic effect handlers, a content-addressed codebase that eliminates dependency conflicts inside UCM, and distributed code mobility without managing native memory layouts or budgets. Hirsel takes the opposite path on tooling and execution: ordinary text files in Git, GC-free native LLVM binaries, compile-time `CAP-1` capability confinement, and explicit byte and step budgets.

## How Place Store and Runner compare as a stateful backend

A Hirsel Place compiles a typed B+tree database ([Place Store](https://hirsel.ai/docs/place-store/)), transactional handlers, and live query subscriptions into one native binary.

| System | Durability and replication | Consistency and scope | Live queries and realtime | Hosting and lock-in | Tradeoff vs Hirsel |
| --- | --- | --- | --- | --- | --- |
| Hirsel Place (`store@1` + `runner@1`) | Local WAL and packs (`Directory`) or S3-direct ETag CAS (`Bucket`), with Tiered cold paging and no clock leases | Strict serializable inside one Place; no cross-Place 2PC (uses outboxes and reservations) | Built-in tracked-read query diffs (WebSocket, SSE, Datastar, typed TS SDK, `hirsel mcp`) | One native binary on any Linux host plus S3 | No SQL query planner; pre-1.0 disk format; single writer per Place |
| SpacetimeDB | Write-ahead log over an in-memory relational database | Serializable Wasm or Rust reducers per database instance | Built-in live SQL subscriptions and typed client SDKs | Self-hostable server or SpacetimeDB Cloud | Fast in-memory relational SQL and mature multiplayer sync, but state is RAM-bound, reducers run in a separate Wasm/Rust boundary, and there is no capability confinement or deterministic `std.sim` crash simulation |
| SQLite + Litestream / Turso | Local WAL plus async S3 streaming (Litestream) or libSQL replication (Turso) | ACID per SQLite file; async Litestream has non-zero RPO on hard host loss | External polling, triggers, or custom pub-sub | Self-hosted or Turso Cloud | Mature SQL and tooling, with async replication RPO on Litestream and no built-in reactive runner, budgets, or deterministic crash simulator |
| Cloudflare Durable Objects | Cloudflare-managed SQLite or KV per actor | Single-threaded strong consistency per object | WebSockets and Hibernation API (manual diffing) | Cloudflare-only proprietary edge | Instant global placement and zero server ops, locked to Cloudflare with JS/Wasm runtime limits and no self-hosting |
| Convex | Managed reactive document database | Serializable TypeScript mutations | Built-in reactive subscriptions | Primarily managed cloud (self-hostable server) | Polished TypeScript developer experience and instant cloud hosting, running at JS runtime speed separately from native protocol or systems workloads |
| PostgreSQL | WAL plus streaming replication | Full relational SQL, arbitrary joins, multi-table ACID | `LISTEN`/`NOTIFY` or CDC pipelines (Debezium, Electric) | Self-hosted or any cloud | Unmatched ad-hoc SQL, BI, extensions, and decades of ops maturity; separate network server with no embedded actor, live-diff, or budget boundary |
| FoundationDB | Distributed Paxos log and storage servers | Multi-key strict serializability across a cluster | Built in layers on top | Self-hosted cluster | True distributed multi-key ACID across machines; heavy cluster operations and no built-in language or live-query runtime |
| Temporal | Durable workflow history over PostgreSQL or Cassandra | Activity and workflow replay state machine | Query handlers (not a live row store) | Self-hosted cluster or Temporal Cloud | Polyglot SDKs and mature enterprise workflow ops; separate cluster and determinism hazards in general-purpose host languages |

## Why macOS 26 or later

The Apple Silicon distribution requires macOS 26 or later because a `Dir` grant depends on a kernel-confined open. Hirsel uses `openat` with `O_RESOLVE_BENEATH` so path resolution stays under the granted directory even when symlinks or concurrent renames race the open. See [Embed](spec/embed.md) and [Building and running](building.md).

## When not to use Hirsel

- You need format, wire, or CLI stability guarantees today. Hirsel is pre-1.0, and Store disk formats and CLI JSON schemas break cleanly across prereleases; see [Pre-1.0 status](STATUS.md).
- You need ad-hoc SQL analytics, arbitrary multi-table joins, or BI connectors. Use PostgreSQL or DuckDB; Store is a typed key, index, and projector engine built for operational state.
- You need distributed multi-node ACID transactions across arbitrary shards. Use FoundationDB, CockroachDB, or Spanner; Hirsel stops strict serializability at one Place and handles cross-Place coordination with outboxes or reservations.
- You need deep third-party C, Python, or JVM library graphs (ML training, enterprise ERP connectors, large existing SDKs) and wrapping them through [Foreign code](https://hirsel.ai/docs/foreign/) does not pay for the boundary.
- You need native Windows binaries or production macOS Place hosting today. Places qualify on Linux x86-64 and ARM64; macOS Place qualification and Windows WSL2 support are still in progress (see [Status](STATUS.md) and [Install](https://hirsel.ai/docs/install/)).
