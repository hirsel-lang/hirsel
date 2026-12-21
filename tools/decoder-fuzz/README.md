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
members and laws. A passing run requires one fresh execution with the Direct backend.
The compiler uses its normal build cache and skips the test result cache.

In the compiler checkout, use `hirsel run tools/ci/decoder_fixtures --dir . --dir . --grant Args --grant Stdout --grant Stderr -- check json`.
Replace `check` with `rows` to print the projection or `write` to update its literal.
The second directory is the owner checkout for external cohorts, such as the QUIC package
directory for `quic-tls` or the parent of the RTP and DTLS packages for `rtp-wire` and `dtls-record`.
