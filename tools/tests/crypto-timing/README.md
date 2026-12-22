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
