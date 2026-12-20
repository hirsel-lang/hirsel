# Runtime TLS and digest kernels

Run the checked package and the Linux x86-64 ABI consumer from this directory.

```sh
hirsel fmt --check .
hirsel check .
hirsel test . --rerun
tests/native.sh /path/to/rt-build
```

The native tests use the typed Hirsel runtime compiler, a C11 compiler, OpenSSL
3 development files and libxxhash.so.0 as a test oracle. Build the runtime
archive with `rt-build --runtime-build --emit=archive bare native > tls.a`.
Link `native/tls.c` and `native/crypto.c` with libssl and libcrypto. The host
can link `native/roots.c` separately to enumerate the Linux CA bundle.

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

Configure a context for one DNS name, trust scope and ALPN list. Supply
DER anchors and a DER certificate chain with an unencrypted PKCS#8 key.
The host owns all socket I/O. Drain pending ciphertext before advancing an
operation and process peer alerts even after local handshake completion.
Session handles are single use within one client context. Apply the Hirsel
scope and age checks before importing a ticket. The provider accepts only
PublicWeb1. The owned profiles require fresh post-quantum key exchange and
cannot use the OpenSSL 3.0 provider.

The checked package and bare archive have separate build paths. The
standalone ABI tests do not switch the Rust host or evaluator, qualify
Apple trust evaluation, or establish production secret-handling guarantees.
