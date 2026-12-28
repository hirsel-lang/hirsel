# S3 client

Measures the client side of [`hirsel.ai/s3`](https://github.com/hirsel-lang/s3) against two Rust
clients, [`object_store`](https://crates.io/crates/object_store) 0.14.3 (MIT or Apache-2.0) and
[`aws-sdk-s3`](https://crates.io/crates/aws-sdk-s3) 1.167.0 (Apache-2.0). All three talk to one
loopback server that this directory builds. Nothing leaves the machine, and the key pair in
`fixtures` and `peer/src/lib.rs` is made up.

Run `bash hirsel-perf/run --rows s3-client` in a Linux x86-64 bundle with Cargo and OpenSSL. The
first setup needs the network for the crates that `peer/Cargo.lock` pins.

| Row | Unit | Peer |
|---|---|---|
| `sign` | Signing one `GET` without sending it | `aws-sigv4`, which `aws-sdk-s3` signs with |
| `list` | A `ListObjectsV2` request and its reply of 1,000 keys | `aws-sdk-s3` |
| `create` | A request that starts a multipart upload, and its reply | `object_store` |
| `put-4k`, `put-64k`, `put-4m` | One `PUT` | `object_store` |
| `get-4k`, `get-64k`, `get-4m` | One `GET` | `object_store` |
| `ranges` | 16 ranges of 64 KiB, asked for at once | `object_store` |
| `upload` | An upload in 8 parts of 5 MiB, all sent at once, with its start and its end | `object_store` |
| `tls-get` | One 64 KiB `GET` over TLS 1.3 on a reused connection | `object_store` |
| `tls-new` | One 4 KiB `GET` over TLS 1.3 with a new connection | `object_store` |

Each row names the Rust client that used fewer cycles for it. The other one takes the same
arguments, as in `peer aws-sdk get 65536 100 PORT -`.

## Equal work

- Each client runs on one CPU with one thread, and every connection but those of `tls-new` is warm
  before the clock starts. The server counts requests and connections used, and a row fails if the
  engines differ in either.
- The server accepts a request only if its SigV4 signature is right and covers the host and every
  `x-amz-` header. It compares every uploaded byte, the checksum of every upload, and the numbers
  and ETags of the parts that complete an upload.
- The warm-up compares every byte that a client received. The timed loop checks each length and the
  last eight bytes, and adds them to the digest that both engines must agree on.
- No client hashes the body for its signature. Each sends one checksum header, not a trailer, with an
  upload: CRC32C from Hirsel and `aws-sdk-s3`, CRC64/NVME from `object_store`, which has no CRC32C.
  None checks a checksum on a `GET`, since the server sends none.
- TLS is 1.3 with AES-128-GCM and X25519 on both sides, checks the certificate against one private
  root, and never resumes. The Rust clients offer a hybrid key share in their first handshake only,
  which is not timed.
- Uploaded bodies are ready in memory, eight of them, and downloads arrive in memory.

The requests are not the same bytes. Hirsel sends a random `x-amz-meta-hirsel-put-id` with a `PUT`
and a multipart start, which it needs to recognise its own write after a lost reply, and
`content-length: 0` with a `GET`. `object_store` sends `accept` and `user-agent`, and
`aws-sdk-s3` those, a second user agent, `amz-sdk-` headers and an `x-id` query. None sends an extra
`HEAD`. `server DIR show` prints the first request of each kind.

## The server

`peer/src/bin/server.rs` has a thread for each connection and moves itself off the client's core
and its hyperthread. It keeps its replies ready and sends large bodies with `sendfile`. The
`served_ns`, `cpu_ns` and `wall_ns` that it reports with each row show how long it was busy.

`sign` has no server. `server verify FILE` recomputes the signature that each engine printed.
