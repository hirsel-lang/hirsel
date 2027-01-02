# Why Hirsel

## Why software fails at the seams

**Software rarely fails inside the boxes. It fails in the seams between them.**

A payment commits, the reply is lost, and the retry charges the customer again. A cache accepts a write that the database loses. A paused leader wakes after its lease expires and writes over its successor. A dependency opens a socket the application never meant to grant it. A flaky mock test passes on retry, leaving the team to discover in production that a power cut can lose an unflushed write.

Each component can behave as designed while the system breaks a promise. Hirsel puts more of those promises under one contract for code, authority, and state.

## How the language enforces four fences

A library can define a careful API. Its guarantees end at the API boundary if callers and dependencies can still open sockets directly, allocate outside its accounting, or hide effects from a function's signature. Hirsel checks those rules across the program and uses the same runtime rules in application code, the Store, and tests.

1. **Explicit capabilities.** `CAP-1` gives Hirsel code zero ambient authority. A function needs a capability to open a socket, read a file, look up a secret, or read the clock. Capabilities enter at launch and flow through function parameters. The compiler checks dependency authority ceilings, and `hirsel audit --since origin/main` reports new capability kinds reached by workspace exports, with a call path. [Capabilities](https://hirsel.ai/docs/spec/capabilities/)
2. **Hard in-process limits.** Ownership reclaims memory without a garbage collector. `bound bytes` caps charged allocations and `bound steps` caps execution steps. `isolate` lets a caller handle exhaustion as a value, so a runaway Hirsel plugin can stop while its host keeps serving. [Memory](https://hirsel.ai/docs/spec/memory/) and [Brownout](https://hirsel.ai/blog/brownout/)
3. **Local complete signatures.** Under `LANG-8`, the checker needs a function's body and the signatures and type summaries it names. Ownership modes, capabilities, `nowait`, `noalloc`, and `nofail` promises are visible where a reviewer checks the call. The `Clock` parameter below is how the function gets permission to read the monotonic clock. [Language signatures](https://hirsel.ai/docs/spec/language/#lang-8-signatures)

   ```hirsel
   fn stamp(clock: Clock) -> u64 {
       host.mono_ns(clock)
   }
   ```

4. **An embedded ACID Store and deterministic crash tests.** A handler can commit a state change and its request receipt in one transaction. With `std.sim`, a test runs the production handler and Store code against a simulated disk, cuts power at a seeded fault point, reopens the Store, and checks what a retry can observe. A payment sent to an outside processor still needs a protocol with that processor. [Testing and simulation](https://hirsel.ai/docs/testing-and-simulation/) and [Payment ledger](https://hirsel.ai/gallery/payment-ledger/)

Good fences make fast systems.

## What runs in a Place

**Which changes must commit together?** Keep that state in one Place. Each Place has its own Store, one writer and one commit history. It serves typed calls and live queries. An App can use many Places.

For example, give each team its own board in a separate Place. Moving a card between columns and saving the request receipt can happen in one transaction. Subscribers see the change once it is durable. Moving a card to another team's board crosses a Place boundary. Strict serializability stops there, so the two Places need an [explicit protocol](https://hirsel.ai/docs/fleet-and-scaling/#why-hirsel-has-no-cross-place-2pc).

Run a Place locally or on a Linux host you operate; multi-host topologies, sharding, and orchestration live in userspace. Hirsel also compiles standalone native programs, Wasm32 compute modules, and GPU shaders (`SPIR-V`, `MSL`, `WGSL`). [Your first Place](https://hirsel.ai/docs/places/) and [Deploying Hirsel](https://hirsel.ai/docs/deploy/)

## Honest comparisons

| Existing choice | Keep it when | Evaluate Hirsel when |
| --- | --- | --- |
| Rust + Postgres + Redis + Docker + Terraform | Postgres already owns the invariant, your team operates the stack well, and you rely on SQL, the Rust ecosystem, or container isolation. | A new service can own its transactions, receipts, and live queries in one Place. Count which services your application can remove while keeping backups and host operations in the plan. |
| Cloudflare Durable Objects | You want a managed edge, the Workers ecosystem, and a named object with its own storage. | You need native execution, control of the host, or a repeatable local crash test over the production Store. |
| SpacetimeDB / Convex | Live client sync is the main job and you want SpacetimeDB's relational reducers or Convex's reactive TypeScript backend. | You want to inspect which host effects a handler can reach and prove which writes survive a cut before clients see an update. |
| Temporal | You need mature polyglot orchestration across existing services, with durable workflows and external activities. | The work is primarily a service's own state transitions, receipts, and live queries. External effects still need retry and reconciliation rules. |
| Elixir / Phoenix | You want OTP supervision, LiveView, and the libraries and operating experience your team already has. | The decision turns on a durable row, explicit grants, native resource limits, and a repeatable recovery test. |

## When not to use Hirsel

- You need a stable on-disk format, wire protocol, or CLI schema. Hirsel is pre-1.0, and a prerelease upgrade can require rebuilding or migrating state. [Pre-1.0 status](https://hirsel.ai/docs/status/)
- You need arbitrary cross-tenant SQL, ad-hoc joins, or BI connectors. Use a relational or analytical database. For atomic writes across arbitrary shards, use a database that offers distributed transactions. [Place Store](https://hirsel.ai/docs/place-store/)
- You need a managed production service on day one. The documented Place deployment expects you to operate a Linux host with systemd and cgroup v2, and configure HTTPS and a production issuer. [Deploying Hirsel](https://hirsel.ai/docs/deploy/)
- Your application depends on deep Python, JVM, or C ecosystems, such as ML training libraries or a large existing SDK. Keep that stack if the cost of wrapping it outweighs the Place boundary. [Foreign code](https://hirsel.ai/docs/foreign/)
- You need production Windows or macOS Place hosting. Native Windows (`x86_64-pc-windows-msvc`) PE32+ cross-compilation and smoke tests are shipped for standalone programs, while hosted Places require Linux. Consult the current platform matrix before building around a target. [Install](https://hirsel.ai/docs/install/) and [Pre-1.0 status](https://hirsel.ai/docs/status/)
