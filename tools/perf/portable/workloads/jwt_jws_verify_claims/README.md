# Compact JWT and JWS

[Run these seven rows](workload.json) with
`bash hirsel-perf/run --rows jwt_jws_verify_claims`. The [portable runner](../../README.md)
builds both executables and checks the full corpus before sampling. For offline
builds, stage the archives in [sources.sha256](sources.sha256) in
`~/.cache/hirsel-bench-peers/jwt_jws_verify_claims` or the local crate cache.
Make can fetch missing build dependencies from static.crates.io. The fixture
generator, oracle and measured kernels run locally.
All test signing material is public and reproducible. Use it only for fixtures.

## Inputs and library versions

The [generator](corpus.rs) consumes a single SplitMix64 stream seeded with
`0x4a575439`. It takes four little-endian words per test key, then generates
the claims. Keats signs 128 tokens per key for 12 HS256, 10 Ed25519 and 10
P-256 keys. The [hashes](corpus.sha256) cover the complete JWK set, its
public-key projection, signing inputs, and both ordered TSV batches. Each TSV
line holds the expected key slot, expected class and compact token. The slot
selects a verification policy. The verifier still has to resolve the token's
`kid`. Hirsel's public JWK parser rejects symmetric keys, so it reads the
20 public entries separately. The HMAC parser reads all 32.

[hirsel-lang/jwt 1.0.1](https://github.com/hirsel-lang/jwt/tree/2f7353993c0c22bfd1f913d55470ff69069a50a2)
is packed in [package/jwt.hpkg](package/jwt.hpkg) by running
`hirsel pack . --frozen -o jwt.hpkg` on a Git archive of that commit.
The candidate revision `01ee0b2` fails LANG-17 in six matches. The only change
in the library sources since that revision names those remaining variants in
`jwk.hirsel`. The [lock](hirsel.lock) pins the package root.

[Keats/jsonwebtoken 12.0.0](https://github.com/Keats/jsonwebtoken/tree/3b6f68fcd21311143bbeb83e78e3a6001cc15ae5)
uses its RustCrypto provider. The [Makefile](Makefile) checks the released
crate's Git revision. [crates.mk](crates.mk) lists the Linux x86-64 subset
of the published dependency lock with its features, including PKCS#8 encoding
for the test keys and the curve25519-dalek SIMD backend. The final link uses `rustc --edition 2024 -C opt-level=3
-C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3`.

## What is compared

The [peer](peer.rs) and [Hirsel oracle](hirsel/oracle.hirsel) must both match
the expected class on every row. The transcript compares the protected
algorithm, key ID, type and content type, final verdict, signature result
and complete JSON of each authenticated payload. It includes signed claims
rejected by time or presence checks. A failed signature has no claims.
A framing, header, policy or key-selection failure records a skipped signature.
The library-specific errors map separately to framing, encoding, disallowed
algorithm, missing key, invalid signature, expiration, future validity or
missing expiration. An unexpected error fails the run.

For each authenticated payload the peer deserializes a typed record with
unknown fields refused and serializes it again. Hirsel checks the registered
fields and audience order against the parsed JSON. Byte equality with the
peer record also covers every custom scope. The [answer hash](answers.sha256)
pins the whole transcript. Keats then verifies all 4,096 independently signed
Hirsel tokens and compares their headers and claims. JSON member order can
differ between signers.

Both sides require `iss`, `aud` and `exp`, accept one of three issuers,
require audience `bench`, and validate expiration and not-before at Unix
second 1800000000 with 30 seconds of leeway. Hirsel accepts an explicit
timestamp. Keats reads system time inside validation. The peer links a
process-local fixed CLOCK_REALTIME and checks `get_current_timestamp()`
before use. Monotonic time passes through unchanged. No validator is patched.

**Known difference.** Hirsel expires at `exp <= now - leeway`. Keats uses
`exp < now - leeway`. The [law](hirsel/laws.hirsel) and `peer boundary`
exercise equality separately. The frozen batch includes one second inside
and outside expiration leeway and both the inclusive and first excluded
not-before second. All issued-at times are in the past. Hirsel checks
future issuance by default and Keats has no corresponding validation option.

## Timing

Each sample starts with immutable inputs and prepared key sets. The three
verification rows perform key dispatch, signature verification, claims parsing
and validation. Three signing rows call `sign_hmac` or `sign_with` with
`secret.sign` and Keats `encode`. They include the libraries' own JSON work,
including Hirsel's validation of the claims string. The rejection row uses
the same verification paths on 1,024 negative inputs. Its ten cases cover
an unsupported algorithm, a policy mismatch, changed payload, changed
signature, expiration, future validity, absent expiration, absent key,
bad base64url and a truncated compact token.

HS256 runs eight passes, the rejection row two and each other row one.
The runner checks operation counts and accumulated results across engines.
The FIFO window and monotonic timer omit generation, file I/O, key loading,
hashing, cross-checks and startup. An optional second argument `profile`
repeats a Hirsel batch 256 times for sampling only.

## First use

On 2026-12-29 all seven rows passed on both engines. The [raw counts and
run details](first-use/README.md) include all five pairs after warm-up.
H denotes Hirsel and K denotes Keats. The table shows medians per token.
The ratio divides Hirsel instructions by Keats instructions. Lower is better.

| Row | H instructions | K instructions | H/K | H cycles | K cycles | H ns | K ns |
|---|---:|---:|---:|---:|---:|---:|---:|
| hs256 | 26,547 | 36,401 | 0.729 | 8,098 | 11,557 | 3,139 | 4,496 |
| eddsa | 720,528 | 403,038 | 1.788 | 168,891 | 146,794 | 53,498 | 47,247 |
| es256 | 686,401 | 2,140,860 | 0.321 | 212,674 | 587,559 | 66,773 | 179,204 |
| sign-hs256 | 17,552 | 10,726 | 1.636 | 5,428 | 3,576 | 1,602 | 1,069 |
| sign-eddsa | 111,633 | 371,232 | 0.301 | 36,282 | 104,556 | 10,855 | 31,071 |
| sign-es256 | 142,128 | 1,781,159 | 0.080 | 49,815 | 439,979 | 15,748 | 139,627 |
| reject | 218,962 | 423,130 | 0.517 | 60,882 | 122,355 | 19,167 | 38,893 |

Hirsel retired fewer instructions in five rows. It used 79% more for
EdDSA verification and 64% more for HS256 signing. The pinned physical
core was idle before measurement. Other cores were busy, so the cycles
and elapsed times are provisional.

## Profile and reduction

A separate `sign-hs256 profile` run on bazelbox-04 (i9-13900, CPU 2) used
`perf record -F 799 -e cycles:u` and the executable's DWARF line table.
It recorded 5,669 samples with zero lost. Of 19,066,258,523 sampled periods,
948,191,901 (4.97%) landed on the `int.parse` call at
[std/json/read_u64](../../../../../core/std/json.hirsel#L524).
The digit loop alone accounted for 847,996,147 periods (4.45%).
The profile includes one input load for 256 batches. It does not contribute
to the timed comparison.

For a 10-digit Unix timestamp, every decimal prefix fits in a u64.
[Core's parser](../../../../../core/core/int.hirsel#L262) uses a short
path for up to 19 digits. The [builtin lowering](../../../../../compiler/hirsel-compiler/lower_core.hirsel#L1374)
always emits checked accumulation. At offsets `0x255aa0..0x255af7`
the loop computes the high product with `mulx`, checks it and the carry,
then masks the value and accumulates the overflow flag on every digit.

The [reduction](../../../mine/veins/x64-short-decimal-overflow) parses
ten-digit slices at data-dependent offsets. Its C twin implements the
short path with the same digit checks. GCC unrolls the ten steps and
uses paired `lea` instructions. The comparison includes differences in
loop structure and slice handling, so the ratio describes the whole
reduction. A compiler fix must still preserve invalid-byte precedence
over overflow on longer inputs.

The reduction ran seven interleaved pairs at each of three sizes.
All 21 pairs produced equal output. The endpoint slopes were 313 versus
68 instructions per parse (4.603×) and 122.73 versus 44.78 cycles (2.740×).
A separate 2,295-sample profile of the reduction put 88.7% of sampled
periods at `0x7240..0x729e`, the same checked digit loop.

An EdDSA verification profile on bazelbox-03 (CPU 6) used the same Hirsel
executable and 256 batches at 499 Hz. Of 51,325,618,678 periods over
8,106 samples, 47,449,810,736 (92.45%) were in `core/verify_ed`. The peer
uses a different implementation. These samples do not isolate another
compiler defect. On this host `hirsel prof exec` returned
`hirsel: profiler failed (errno 1)`. The profiles above use Linux perf.
