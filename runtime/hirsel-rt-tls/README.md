# Runtime TLS and digest kernels

Run the checked package from this directory.

```sh
hirsel fmt --check .
hirsel check .
hirsel test . --rerun
```

From the repository root, use the [test driver](../README.md#runtime-test-driver)
with `"$runner/host" "$runner/driver" tls-native "$rt_build"` on Linux x86-64.

The ABI tests use the typed Hirsel runtime compiler, a C11 compiler,
libnettle.so.8 and libxxhash.so.0 as independent test oracles. Build the runtime
archive with `rt-build --runtime-build --emit=archive bare native > tls.a`.

The archive supplies the core XXH3, CRC, SHA-256 compression, wipe and byte
ordering symbols and a handshake driver. The short hash takes at most 240
bytes. Stripes process 64 bytes each and advance eight secret bytes per
stripe. Blocks process 1024 bytes each using a 192-byte secret. Both update
eight accumulator words. SHA-256 takes a count of complete 64-byte blocks
and eight native-endian state words. Span validity and bounds are the
caller's responsibility. Byte comparison returns lexicographic order and
must never be used for authenticators.

The checked package uses the toolchain streaming hash and HMAC APIs. The
Argon2id kernel takes caller-admitted scratch memory rounded down to a
multiple of four blocks per lane and wipes it after deriving the tag.
SCRAM takes a prepared password. The driver owns password preparation,
secret storage, admission and erasure. Each packet sender and replay window
belongs to one traffic key. Never copy or rewind a live sender. The AEAD
callback receives a nonce, the authenticated eight-byte sequence prefix and
the body. A failed seal spends its number. Only authenticated opens advance
the window.

The [Direct TLS test](../tests/driver/tls.hirsel) runs separate
Hirsel client and server processes with a pinned localhost identity. The
reactor callback ABI carries only byte spans and progress. Socket ownership
stays with the host.
