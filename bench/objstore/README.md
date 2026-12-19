# Single-core object transfer benchmark

The client reuses one HTTP/1.1 connection for 8 MiB PUTs or GETs.
The loopback server drains PUTs before replying and sends a prefilled
object for GETs. There is no disk I/O. The client and server run on
separate physical cores. All TLS clients use the same TLS 1.3
AES-128-GCM server.

The Rust peer is the original crate at
1163d25ed7fd1151459fc48aa21dac0392a6eb7f, kept outside the tree as a frozen
offline control. The
staged crate still uses this checkout's `crates/hirsel-test-platform`.

On x86-64 Linux, prepare Buck2 as usual, then build the standalone
Rust binary and the Hirsel client. Use a new output directory for each run.

```sh
hirsel-perf "--hirsel-exec=exec.policy PROFILES" run systems/objstore
```

The smoke run checks every byte in both directions. The timing run reports 60
interleaved samples of eight requests per cell after one warmup request per
connection. It gates client cycles with perf and locks the local timing cores.
Divide bytes by nanoseconds for GB/s and cycles by bytes for cycles/byte.

Use `instructions` with the shipping client for user instructions. For
allocation counts, build the linked Rust measurement executable and select
the instrumented Hirsel client.

```sh
hirsel-perf "--hirsel-exec=exec.policy PROFILES" run systems/objstore
```

The Rust executable counts successful calls to five libc allocation APIs
from Rust and the native libraries linked into the executable. Hirsel counts
allocations through its instrumented runtime. The Hirsel DONE marker adds
a small fixed cost per batch.

The default matrix includes `ktls-send` (kernel TLS using ordinary
`IORING_OP_SEND` and fixed-buffer receives). Select `--mode ktls` to
use `IORING_OP_SEND_ZC` for sends of at least 4 KiB on the kTLS socket.
Linux software kTLS may refuse PUT data with `EOPNOTSUPP`. GET has only
a small outbound HTTP head. The ring uses ordinary sends below 4 KiB in
every mode. SEND_ZC usage counts include the warmup
and exclude the TLS handshake. The io_uring client waits for each send's
notification before reusing transmit storage. Buffered rustls uses
registered staging buffers for its ciphertext.
