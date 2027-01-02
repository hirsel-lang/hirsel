# Porting from Rust

Hirsel keeps Rust's value ownership and zero-GC memory layout, then cuts three things Rust leans on: shared mutable memory across concurrency boundaries, lifetime-annotated references, and traits. Mutable state stays inside one owning unit behind typed message lanes, borrows become scoped views with call-site `mut`/`take` modes, and effects arrive as explicit capability parameters.

## Language-level shifts

| Rust pattern | Hirsel equivalent | Notes and references |
| --- | --- | --- |
| `&T`, `&mut T`, move | View parameter, call-site `mut`, call-site `take` | Modes repeat at the call site (`OWN-7`). Returned views name their anchor with `in param` instead of lifetime parameters ([OWN-7](spec/ownership.md#own-7-parameter-modes), [OWN-20](spec/ownership.md#own-20-scoped-results-name-their-anchor)). |
| `trait`, `impl` methods, `use` | Module-qualified functions and fixed generic bounds | No imports, methods, or user traits. Call `list.push(mut xs, x)` and bound generics with 16 fixed bounds. [OWN-4](spec/ownership.md#own-4-bounds) lists 15 of them, including `plain`, `key`, `ordered`, `send`, and `codec`. [CONC-2](spec/tasks.md#conc-2-the-send-bound) defines the additional `cross` bound. |
| `Result<T, E>` + `From` on `?`; `unwrap_or_else`; panics | Exact-type `?`, explicit `?=>` mapper, `??` default, `nofail`, failures | `?` does not implicitly convert errors; map with `e ?=> f`, default with `e ?? d` (`take e ?? d` for owned values), and forbid failures with `nofail`. Failures unwind the task and are caught only by `isolate` ([LANG-18](spec/language.md#lang-18-errors), [FAIL-16](spec/failure.md#fail-16-isolation)). |
| `Drop` with arbitrary side effects | `resource type` with `drop(r)` and `noalloc_drop` | Owned values free on scope exit; custom cleanup lives on `resource type` finalizers ([OWN-4](spec/ownership.md#own-4-bounds), [MEM-27](spec/budgets.md#mem-27-finalizer-grants)). |

### Views, call-site modes, and explicit error mapping

In Rust, `&xs`, `&mut xs`, and `xs` distinguish borrowing, mutation, and moves, and `?` converts errors through `From`. In Hirsel, functions are module-qualified, `mut` and `take` appear at the call site, returned views write `in xs`, and `?=>` maps errors explicitly:

```rust
fn first_name(xs: &[String]) -> Option<&str> {
    xs.first().map(String::as_str)
}

fn push_non_empty(xs: &mut Vec<String>, item: String) -> Result<usize, ParseErr> {
    if item.is_empty() { return Err(ParseErr::Empty); }
    xs.push(item);
    Ok(xs.len())
}
```

```hirsel
type ParseErr = Empty()

fn first_name(xs: List[String]) -> Option[View[String]] in xs {
    list.get(xs, 0)
}

fn push_non_empty(mut xs: List[String], take item: String) -> Result[u64, ParseErr] {
    if string.is_empty(item) {
        return Error(Empty())
    }
    list.push(mut xs, take item)
    Ok(list.len(xs))
}
```

## Concurrency, codecs, and systems idioms

| Rust pattern | Hirsel equivalent | Notes and references |
| --- | --- | --- |
| `Arc<Mutex<T>>` / `Arc<RwLock<T>>` | Owner unit with `conn` (`Client[Cmd]` / `Inbox[Cmd]`), or an in-unit task with `channel` | One unit owns mutable state and answers typed requests; no cross-unit mutex or shared mutable memory ([CONC-15](spec/tasks.md#conc-15-units), [CONC-17](spec/tasks.md#conc-17-connections)). |
| `Arc<T>` (immutable) | `Arc[T]` inside one unit; `Shared[T]` across units | `Shared[T]` transfers a live zero-copy holder while keeping payload bytes charged to the home unit ([Cross-unit transfers](COOKBOOK.md#what-crosses-between-units)). |
| `ArcSwap` / `tokio::sync::watch` | `Latest[T]` within one unit; owner unit (or cap-1 `conn` if backpressure is wanted) across units | `Latest[T]` overwrites and delivers the newest `Arc[T]` inside one unit ([CONC-13](spec/tasks.md#conc-13-latest)). Across units, `conn` queues with backpressure rather than overwriting ([CONC-17](spec/tasks.md#conc-17-connections)); use an owner unit holding `Latest[T]` or a reply request when consumers must not stall producers. |
| `AtomicU64` metrics / counters | Write-only `Telemetry` cells (`std.telemetry`) | Write-only additive `u64` counters, point events, spans, and span annotations return `()` and pass nothing through the replay point ([CAP-11](spec/capabilities.md#cap-11-the-telemetry-sink), [Telemetry](../core/std/api/telemetry.md)). |
| `tokio::select!` | One inbox/channel with coalescing notes, `receive_until`, and `SharedReceive` | Multiplex many sockets and a cross-unit `Inbox` with `host.shared_watch`, then drain two `SharedReceive` sets (hot first, bulk second) via `host.shared_take` ([Reactor recipe](COOKBOOK.md#10-single-task-reactor-with-sharedreceive), [CONC-4](spec/tasks.md#conc-4-channels), [NET-20](spec/net.md#net-20-shared-receives)). |
| `#[derive(Eq, Hash, Ord, Debug, Serialize, Deserialize)]` | `key` and `ordered` ([SEM-7](spec/semantics.md#sem-7-equality-and-order)), `codec` ([SEM-10](spec/semantics.md#sem-10-codecs)), `std.json.to_string` / `std.json.from_str`, `std.json.Plan`, and `std.format` / `\(...)` ([SEM-3](spec/semantics.md#sem-3-text)) | `key` gives structural `==`, `!=`, and hashing; `ordered` gives `<`, `<=`, `>`, and `>=`. Binary and JSON codecs come from `codec`, 1-call `std.json.to_string` / `std.json.from_str`, `std.json.Plan`, and `std.json` ([JSON](../core/std/api/json.md), [Formatting](../core/std/api/format.md)). |
| `wrapping_add` / `wrapping_sub` / `wrapping_mul`; `u128` / `i128` | `+%`, `-%`, `*%` (`+%=`, `-%=`, `*%=`); `int.mul_wide(a, b) -> (u64, u64)` | Checked `+`, `-`, `*` fail on overflow while `+%`, `-%`, `*%` wrap. Primitive 128-bit integers are intentionally omitted; compose multi-limb arithmetic from `u64` operations ([SEM-1](spec/semantics.md#sem-1-integers)). |

### Owner unit instead of `Arc<Mutex<T>>`

Instead of sharing a locked counter across threads, keep the state in one unit that receives `Cmd` messages over a `conn` and sends replies on a `Client[u64]`:

```hirsel
type Cmd: cross = Add(u64) | Read(Client[u64])

fn counter_unit(take boot: Client[Client[Cmd]]) -> u64 {
    let (tx, inbox): (Client[Cmd], Inbox[Cmd]) = result.unwrap(conn.new(8, bytes 0))
    let _ = conn.send(boot, take tx)
    drop(take boot)
    let mut total: u64 = 0
    while let Ok(take cmd) = conn.receive(inbox) {
        match take cmd {
            Add(n) => {
                total += n
            },
            Read(take reply) => {
                let _ = conn.send(reply, total)
                drop(take reply)
            },
        }
    }
    total
}
```

## Related guides

- [Hirsel primer](PRIMER.md)
- [What crosses between units](COOKBOOK.md#what-crosses-between-units) (including transport-owner and `Shared[Bytes]` fan-out recipes)
- [Single-task reactor with `SharedReceive`](COOKBOOK.md#10-single-task-reactor-with-sharedreceive)
- [Upgrade and connection-continuity guarantees](DEPLOY.md#upgrade-and-connection-continuity-guarantees)
- [Testing and deterministic simulation](testing-and-simulation.md)
