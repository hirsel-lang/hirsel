# Simulation network

Mount a network with `provide.net` and pass `serve` the server end, the
Net itself and a `Tasks`. The network uses a bounded pipe in each
direction. A seeded plan chooses the prefix committed by each send and
receive. A positive latency delays delivery, not the sender: a send
completes at once and its bytes become readable one latency later, so
concurrent connections overlap. The server arms one alarm task for the
next arrival on that Net. Run the world clock driver alongside the server.
`interrupted` reports whether any direction of a `Network` is cut. A
`Network` from `new` has none; cuts are made during the run with `cut`
below. A listener can accept only queued connections, and closing a write
half lets its peer drain the pipe before EOF.

The `bytes` of `provide.net` are the port's own budget, apart from the budget of
the task that runs `serve`. It must hold the largest fragment plus 32 bytes for
each open socket: with `fragment_bytes: 16384`, a port of 4,096 bytes is too
small and 65,536 is ample. When one receive doesn't fit, the server's task ends
with `Capacity`, and every later call on the Net returns `Reset`. A connection
that resets without a scripted fault usually means this; join the server's task
to see it.

`resolve_as` and `handshake_as` configure name-specific replies. `with_allowances`
sets simulated host TCP/UDP kernel buffer limits, `SO_BUSY_POLL` cap, hardware
timestamp availability, and `OsProfile` (`LinuxProfile` or `DarwinProfile`) for
a served `Network` before calling `serve`. `accept_tls`
enables peer-to-peer TLS server handshakes (`tls.hello` and `tls.accept`)
between simulated peers on the network. The server
counts each successful opaque secret send once, including sends with base64 runs
or JSON string insertions. It never reads the secret bytes. Virtual
TLS supplies no trust authority for entry-granted secrets.

Use [CIDR exclusions](../../../../docs/spec/net.md#net-18-destination-filters-and-address-classes)
on the served Net to deny specific destinations before a call reaches the simulator.

`answer_name` answers one served Resolve or Handshake using the same
scripts as `serve`. It replies Denied to other operations.

## Changing partitions during a run

```hirsel
pub fn cut(n: Net, from: Ip, to: Ip, action: Partition) -> Result[(), NetError] waits
pub fn restore(n: Net, from: Ip, to: Ip) -> Result[(), NetError] waits
pub fn restore_at(tasks: Tasks, clock: Clock, n: Net, a: Ip, b: Ip, at: u64) -> Task[Result[(), NetError]]
```

`serve` holds the scripted `Network` for its life, and these calls change
its partitions through the served Net `n` while it runs. `cut` interrupts
the bytes sent from `from` to `to` from now on, and leaves the reverse
direction as it was. A `Stall` cut makes an established connection's calls
wait for their deadline or cancellation; a `Break` cut reports Reset. A
send checks the direction from its own address to the peer's, and a receive
or readiness wait the reverse. A new connection needs both directions, so
either one being cut resets it. `restore` lifts the interruption of that
direction, and the server retries the calls it stalled. `restore_at`
starts a task that restores both directions between `a` and `b` when
`clock` reaches `at`; join it for the result.
[`sim.partition`](partition.md) generates seeded schedules of these cuts.

## Dropping one connection direction

`black_hole(n, from, to)` selects a simulated TCP connection by both socket
addresses, including their ports. The order selects the sending direction.
New sends in that direction complete locally and discard their accepted bytes.
Closing that write half sends no EOF. The peer can still read bytes sent before
the fault. The reverse direction and other connections keep their own pipes.

`abort(n, from, to)` resets both directions and wakes their waiting operations.
Both calls return `Denied` if the ordered addresses do not identify a unique
connection in the simulator.

```hirsel
fn lose_requests(n: Net, server: Socket) -> Result[(), NetError] waits {
    std.sim.net.black_hole(n, net.peer_addr(server)?, net.local_addr(server)?)
}
```

## Cross-Unit simulated world (`hirsel test --all --sim`)

When `n` is a world-level simulated `Net` bound by `hirsel test --all --sim`,
`cut`, `restore`, `connect_as`, `black_hole`, `abort`, and `restore_at`
dispatch directly to `WorldSimNet` and record each mutation as a crossing
point. Whole plain TCP sockets and listeners on that `Net` cross Units cleanly
without triggering `UnitSocket`.

`configure(n, config)` updates `WorldSimNet`'s buffer, fragment, and one-way
latency settings on `n`. `set_allowances(n, allowances)` updates simulated
host TCP/UDP kernel buffer limits, `SO_BUSY_POLL` cap, hardware timestamp
availability, and `OsProfile` (`LinuxProfile` or `DarwinProfile`). Both return
`Error(Denied)` on non-world providers.
