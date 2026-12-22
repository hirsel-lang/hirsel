# Timing test for the native cryptographic kernels

This looks for secret-dependent running time in the shipped private-key and symmetric
kernels. It follows dudect (Reparaz, Balasch and Verbauwhede, "Dude, is my code constant
time?", 2017). Each cell times one operation on two classes of input, interleaved at random,
and applies Welch's t-test to all samples and to the samples under each of 100 cut-offs.
A cell fails when the largest |t| reaches 4.5.

[probe.hirsel](probe.hirsel) is compiled after the native `capabilities` unit, so it calls
the same functions a program does, built the same way. It writes raw samples. The checked
program in [main.hirsel](main.hirsel) reads them, prints a table and exits with status 1 for
a failed, missing or undersampled cell.

Every run starts with controls. An early-exit comparison and a square-and-multiply loop must
be detected. Two identical classes must not be.

## Run

Build the native units first, from the repository root on Linux x86-64.

```sh
set -eu
export LC_ALL=C
H=$HOME/.cache/hirsel/self-host/hirsel
d=target/crypto-timing
mkdir -p "$d"
make -sf runtime/tests/Makefile HIRSEL="$H"
target/runtime-tools/host target/runtime-tools/driver direct runtime target/runtime-tools/rt-build "$d" "$H"
cat "$d/capabilities.hirsel" tools/tests/crypto-timing/probe.hirsel | target/runtime-tools/rt-build --runtime-build --emit=obj --target=linux-x86_64 > "$d/timing.o"
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_timing "$d/timing.o" "$d/kernel.o" "$d/core.o" "$d/platform.o" -pthread -o "$d/timing"
"$H" build tools/tests/crypto-timing --release --frozen -o "$d/report"
"$d/timing" 2 23 100 | "$d/report"
```

The arguments are the first and last operation and a percentage of each full sample count.
The table's `cell` is eight times the operation plus its pair of classes. Operations 24 to 35
are RSA and read PKCS #8 DER keys, one after another, on standard input. The key-load cells
need six keys of one size whose fields have equal lengths, so supply about 100 of each size.

```sh
for i in $(seq 100); do
  openssl genpkey -quiet -algorithm RSA -pkeyopt rsa_keygen_bits:2048 | openssl pkcs8 -topk8 -nocrypt -outform DER
done > "$d/keys"
"$d/timing" 24 24 100 < "$d/keys" | "$d/report"
```

Pin the probe to an idle core for numbers worth keeping. Noise hides a leak more often than
it invents one, but a machine that changes speed can do either. Repeat a failed cell before
believing it, and treat a repeated failure as a leak.

## Reading a result

A pass means that this many samples on this CPU showed no difference between these classes.
It is not a proof, and says nothing about power, other microarchitectures or shared-cache
attackers. It does not replace the external audit that RSA private keys still need.

The cells leave out ML-DSA signing, whose number of rejected attempts varies by design, and
RSA-PSS, which uses the private operation tested here. Loading an RSA key may depend on the
DER lengths of its fields, so those cells compare only keys of one shape.

## Result

2026-12-22, revision `92c7f5eb01`, one otherwise idle Core i9-13900, Linux 7.0.0-22,
`powersave` governor. Four pinned probes ran at once at 100 percent. No cell reached 4.5. The
largest |t| of the equal classes was 2.33, and the smallest of the deliberate leaks 173.

| Operation | Class pairs | Samples per pair | Largest \|t\| |
| --- | --- | --- | --- |
| AES-128-GCM seal, portable | 4 | 900,000 | 2.11 (secret fixed, random) |
| AES-128-GCM seal, AES-NI | 4 | 3,600,000 | 2.38 (message bits all clear, all set) |
| AES-128-GCM seal, VAES | 4 | 3,600,000 | 3.49 (secret weight lowest, highest) |
| AES-256-GCM seal, portable | 4 | 900,000 | 2.11 (input fixed, random) |
| AES-256-GCM seal, AES-NI | 4 | 3,600,000 | 2.70 (secret fixed, random) |
| AES-256-GCM seal, VAES | 4 | 3,600,000 | 2.10 (input fixed, random) |
| AES-256-GCM open, portable | 3 | 900,000 | 1.99 (tag wrong in first, last byte) |
| AES-256-GCM open, AES-NI | 3 | 3,600,000 | 2.21 (input fixed, random) |
| AES-256-GCM open, VAES | 3 | 3,600,000 | 2.63 (input fixed, random) |
| ChaCha20-Poly1305 seal | 4 | 3,600,000 | 2.37 (secret weight lowest, highest) |
| ChaCha20-Poly1305 open | 3 | 3,600,000 | 1.87 (tag wrong in first, last byte) |
| HMAC-SHA256 | 4 | 1,800,000 | 2.67 (input fixed, random) |
| X25519 agreement | 4 | 450,000 | 2.61 (secret fixed, random) |
| X25519 public key | 2 | 900,000 | 2.29 (secret weight lowest, highest) |
| Ed25519 key expansion | 2 | 900,000 | 2.50 (secret fixed, random) |
| Ed25519 signature | 3 | 900,000 | 3.32 (input fixed, random) |
| P-256 public key | 3 | 900,000 | 1.72 (secret weight lowest, highest) |
| P-256 agreement | 4 | 450,000 | 2.51 (secret weight lowest, highest) |
| P-256 signature | 4 | 900,000 | 2.48 (secret fixed, random) |
| P-384 public key | 3 | 450,000 | 1.96 (secret fixed, random) |
| P-384 agreement | 4 | 180,000 | 2.29 (secret fixed, random) |
| ML-KEM-768 decapsulation | 4 | 180,000 | 2.12 (input fixed, random) |
| RSA-2048 PKCS #1 signature | 2 | 180,000 | 2.63 (input fixed, random) |
| RSA-3072 PKCS #1 signature | 2 | 90,000 | 1.80 (secret fixed, random) |
| RSA-4096 PKCS #1 signature | 2 | 36,000 | 1.74 (input fixed, random) |
| RSA-2048 private operation | 1 | 180,000 | 2.07 (input 0, 1, n - 1, p or q, random) |
| RSA-3072 private operation | 1 | 90,000 | 0.90 (input 0, 1, n - 1, p or q, random) |
| RSA-4096 private operation | 1 | 36,000 | 2.04 (input 0, 1, n - 1, p or q, random) |
| RSA-2048 prime exponentiation | 3 | 180,000 | 2.68 (exponent bits all clear, all set) |
| RSA-3072 prime exponentiation | 3 | 90,000 | 2.22 (modulus bits all set, three set) |
| RSA-4096 prime exponentiation | 3 | 36,000 | 1.78 (exponent fixed, random) |
| RSA-2048 key load | 1 | 540,000 | 2.98 (secret fixed, random) |
| RSA-3072 key load | 1 | 540,000 | 1.34 (secret fixed, random) |
| RSA-4096 key load | 1 | 540,000 | 1.25 (secret fixed, random) |
