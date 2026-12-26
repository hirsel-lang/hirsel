# Reviewed decoder fixtures

Unpack the companion as `fixtures` and the matching compiler as `prefix` below a fresh working directory.
Set `member` to the absolute path of a locked package member. Run from that working directory.
The first command verifies the two release records and the compiler digest, then writes a policy
that grants only the paired compiler in that member. Build the runner locally to bind these grants. The last command runs the selected owner law.

```sh
prefix="$PWD/prefix"
"$prefix/hirsel" run fixtures/decoder_fixtures --frozen --grant ReadOnlyDir=fixtures --grant ReadOnlyDir=prefix --grant Args --grant Stdout --grant Stderr -- policy "$prefix" "$member" "$HOME" > fixture-exec.hdata
"$prefix/hirsel" build fixtures/hirsel-fixtures --frozen --grant ReadOnlyDir=fixtures --grant ReadOnlyDir=prefix --grant "ReadOnlyDir=$member" --grant ReadOnlyDir=. --grant Args --grant Stdout --grant Stderr --grant Tasks --grant 'Exec=fixture-exec.hdata hirsel' -o hirsel-fixtures
./hirsel-fixtures '--hirsel-exec=fixture-exec.hdata hirsel' decoder-replay "$prefix" "$member" "$HOME"
```

Use `stun-binding-vectors` for the STUN member. The suite catalog names the supported
members and laws. A passing run requires one fresh execution as native code.
The compiler uses its normal build cache and skips the test result cache.

In the compiler checkout, use `hirsel run tools/ci/decoder_fixtures --dir . --dir . --grant Args --grant Stdout --grant Stderr -- check json`.
Replace `check` with `rows` to print the projection or `write` to update its literal.
The second directory is the owner checkout for external cohorts, such as the QUIC package
directory for `quic-tls` or the parent of the RTP and DTLS packages for `rtp-wire` and `dtls-record`.

## QPACK

Set `member` to the H3 workspace root containing `qpack_laws.hirsel`. From the compiler
checkout, check the projection against that source with

```sh
hirsel run tools/ci/decoder_fixtures --dir . --dir "$member" --grant Args --grant Stdout --grant Stderr -- check qpack
```

For `hirsel.ai/h3@6`, `decoder-replay` runs `laws/reviewed_qpack`. The 23 cases in
`core/tests/decoder-corpus/qpack.json` (shipped as `corpus/qpack.json`) use zero dynamic table capacity.
They cover field sections and both instruction streams. The RFC 9204 Appendix B.2
section `03811011` must fail decompression in that state.

Use `qpack-dynamic` in place of `decoder-replay` to run `laws/rfc_9204_appendix_b`.
This law owns the stateful vectors. With a 220-byte table and the B.2 encoder
instructions, the same section decodes to `:authority: www.example.com` and
`:path: /sample/path`. B.3–B.5 cover further inserts, blocking, cancellation,
duplication and eviction.
