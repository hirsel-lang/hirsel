# TLS primitive measurements

From the repository root, build one native executable with the installed kit.
The runtime in the executable comes from that kit. Changes to runtime source in
the checkout require a kit containing those changes.

```sh
pkg=runtime/hirsel-rt-tls/bench
hirsel test "$pkg" --all --grant Clock --exact local/tls_primitives@1/main/published_vectors
hirsel build --release "$pkg" -o ./primitives
./primitives vectors
./primitives runtime aes-128-gcm seal 1200 500000
./primitives control aes-128-gcm seal 1200 10000
./primitives std sha256 hash 1200 500000
```

Arguments are provider, algorithm, operation, payload bytes (1 to 1048576)
and iterations (1 to 1000000000). An invalid selection exits with status 2.

| Provider | Algorithm | Operation | Work per iteration |
| --- | --- | --- | --- |
| `runtime` | `aes-128-gcm`, `aes-256-gcm`, `chacha20-poly1305` | `seal`, `open` | Runtime `secret.aead_seal` or `secret.aead_open` with preloaded handles and a reusable output buffer |
| `control` | Same AEADs | `seal`, `open` | Synthetic `std.tls_aead` control, including its owned output |
| `std` | `sha1`, `sha256` | `hash` | Whole-message `std.sha1.hash` or `std.sha256.hash`, including padding and core compression |

Each invocation checks the GCM examples (cases 4 and 16), RFC 8439 §2.8.2,
RFC 3174 and NIST SHA examples before timing. AEAD also checks the requested
length across both providers. The data are public fixtures. Seals advance a
12-byte nonce by sequence number. Opens authenticate the same valid input
each time. Each uses 13 bytes of associated data and a 16-byte tag. No TLS
session or packet framing is involved.

The JSON line gives elapsed nanoseconds for the loop, iteration count,
payload size and a sum of first output bytes. Divide payload bytes times
iterations by elapsed nanoseconds and multiply by 1000 for decimal MB/s.
Use 64, 1200 and 16384 bytes for a small message, datagram and full record.
Warm each selection and report the median of at least three repeats on the
same idle CPU. Measure profiling runs separately.

```sh
taskset -c "$cpu" perf stat -e cycles:u,instructions:u -- ./primitives runtime aes-128-gcm open 1200 500000
taskset -c "$cpu" perf stat -e cycles:u,instructions:u -- openssl speed -mr -elapsed -seconds 1 -aead -decrypt -bytes 1200 -evp aes-128-gcm
taskset -c "$cpu" openssl speed -mr -elapsed -seconds 1 -bytes 1200 -evp sha256
```

Divide process cycles by payload bytes times completed operations (OpenSSL
`+R` count). This includes process setup and vector checks, so use long
batches. OpenSSL 3.5 `speed -aead` reinitializes the EVP key and IV for
each record. Its encryption loop omits tag export and works in place.
Keep those numbers separate from full seals. Decryption verifies the tag.
