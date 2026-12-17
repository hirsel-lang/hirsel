# Porting from Rust

This guide maps common Rust concurrency, serialization, and systems idioms to Hirsel's
shipped primitives.

| Rust pattern | Hirsel equivalent | Notes and references |
| --- | --- | --- |
| `Arc<Mutex<T>>` / `Arc<RwLock<T>>` | Owner unit with `conn` (`Client[Cmd]` / `Inbox[Cmd]`), or an in-unit task with `channel` | One unit owns mutable state and answers typed requests; no cross-unit mutex or shared mutable memory ([CONC-15](spec/tasks.md#conc-15-units), [CONC-17](spec/tasks.md#conc-17-connections)). |
| `Arc<T>` (immutable) | `Arc[T]` inside one unit; `Shared[T]` across units | `Shared[T]` transfers a live zero-copy holder while keeping payload bytes charged to the home unit ([Cross-unit transfers](COOKBOOK.md#what-crosses-between-units)). |
| `ArcSwap` / `tokio::sync::watch` | `Latest[T]` within one unit; cap-1 `conn` lane or owner unit across units | `Latest[T]` delivers the newest published value inside a unit ([CONC-13](spec/tasks.md#conc-13-latest)). |
| `AtomicU64` metrics / counters | Write-only `Telemetry` cells (`std.telemetry`) | Write-only counters, gauges, and annotations pass nothing through the replay point ([CAP-11](spec/capabilities.md#cap-11-the-telemetry-sink)). |
| `tokio::select!` | One inbox/channel with coalescing notes, `receive_until`, and `SharedReceive` | Multiplex many sockets and a cross-unit `Inbox` with `host.shared_watch` and two-set hot-first `host.shared_take` draining ([Reactor recipe](COOKBOOK.md#10-single-task-reactor-with-sharedreceive), [CONC-4](spec/tasks.md#conc-4-channels), [NET-20](spec/net.md#net-20-shared-receives)). |
| `#[derive(Eq, Hash, Debug, Serialize, Deserialize)]` | `key` (`SEM-7`), `codec` (`SEM-10`), `@wire`, `@json` (including `@json(untagged)`), and `std.format` / string interpolation (`SEM-3`) | Structural `==` and ordering come from `key`; binary/JSON codecs come from `SEM-10`, `@wire`, and `std.json` ([SEM-10](spec/semantics.md#sem-10-codecs), [JSON](../core/std/api/json.md), [Formatting](../core/std/api/format.md)). |
| `u128` / `i128` arithmetic | `int.mul_wide(a, b) -> (u64, u64)` with `int.wrapping_add` / `int.wrapping_sub` limb arithmetic, or a package | Primitive 128-bit integers are intentionally omitted; compose multi-limb arithmetic from `u64` operations ([SEM-1](spec/semantics.md#sem-1-integers)). |

## Related guides

- [What crosses between units](COOKBOOK.md#what-crosses-between-units) (including transport-owner and `Shared[Bytes]` fan-out recipes)
- [Single-task reactor with `SharedReceive`](COOKBOOK.md#10-single-task-reactor-with-sharedreceive)
- [Upgrade and connection-continuity guarantees](DEPLOY.md#upgrade-and-connection-continuity-guarantees)
- [Testing and deterministic simulation](testing-and-simulation.md)
