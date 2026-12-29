# SHA-256, SHA-512 and HMAC-SHA256

This workload compares `std.sha256`, `std.sha512` and `std.hmac.sha256` with
RustCrypto `sha2` 0.11.3 at revision
`9efc7ca3478f4618751e7ad3391f86e774d753f1`. HMAC uses RustCrypto `hmac`
0.13.0 at revision `0236c8eb50098dd7f277a71ab89caaeb1e7314df`. Rust is built
with rustc edition 2021, `-C opt-level=3 -C lto=fat -C codegen-units=1` and
`-C target-cpu=x86-64-v3`. Two peer forms are measured. `sha2-shipped` uses
its run-time dispatch and `sha2-soft` forces the crate's portable compression
implementation.

The generated corpus is not committed. SplitMix64 seed `0x53484132` creates
65,536 short messages, 256 irregularly chunked medium messages, and one 64 MiB
message. Keys range from zero to 131 bytes. Setup compares every SHA-256,
SHA-512 and HMAC tag in all three sets against both peer forms before timing.
The package laws contain FIPS 180-4 examples, RFC 4231 cases, irregular update
chunks and the 55, 56, 63, 64, 111, 112, 127 and 128 byte padding edges.

## Instruction forms

The Hirsel executable contains the generated x86 SHA-NI `sha256rnds2`,
`sha256msg1` and `sha256msg2` path and the AVX2 plus BMI2 SHA-512 path. Its
first call probes CPU support, then uses those paths. The Rust shipped peer
contains `sha256::x86_sha::compress` with SHA-NI and the SHA-512 AVX2 path.
The portable peer contains scalar `rorx` compression for both hashes. Thus
`hirsel` and `sha2-shipped` are the matched hardware form. The portable peer
is reported separately.

## Smoke readings

Six rotating rounds per row ran on CPU 10 of an i9-13900 box, its sibling idle,
with the compiler at `1af6fe6e6c1`. The host had a load of 8 to 9, so these are
smoke readings and are not a qualification. Table values are medians across the
six samples. The core's frequency changed between samples, so the times do not
follow the cycles.

| row | engine | instructions/unit | cycles/unit | ns/unit |
|---|---|---:|---:|---:|
| single | Hirsel | 857.36 | 532.33 | 121.62 |
| single | sha2-shipped | 522.95 | 418.38 | 130.28 |
| single | sha2-soft | 7330.16 | 1582.74 | 416.09 |
| chunk256 | Hirsel | 3.12 | 2.27 | 0.51 |
| chunk256 | sha2-shipped | 2.20 | 2.12 | 0.49 |
| chunk256 | sha2-soft | 42.66 | 9.06 | 2.79 |
| chunk512 | Hirsel | 21.33 | 5.20 | 1.26 |
| chunk512 | sha2-shipped | 27.00 | 5.62 | 1.28 |
| chunk512 | sha2-soft | 27.60 | 5.67 | 1.31 |
| hmac | Hirsel | 2127.13 | 1337.47 | 554.59 |
| hmac | sha2-shipped | 1351.50 | 1093.64 | 1017.25 |
| hmac | sha2-soft | 18762.00 | 4044.72 | 1662.54 |
| stream256 | Hirsel | 2.42 | 2.09 | 1.30 |
| stream256 | sha2-shipped | 1.98 | 2.05 | 1.19 |
| stream256 | sha2-soft | 42.41 | 8.92 | 4.50 |
| stream512 | Hirsel | 19.12 | 4.67 | 1.24 |
| stream512 | sha2-shipped | 25.84 | 5.57 | 1.63 |
| stream512 | sha2-soft | 27.34 | 5.54 | 1.39 |

`single` and `hmac` are per message; `chunk256`, `chunk512`, `stream256` and
`stream512` are per byte.

## Largest cause

The short rows are the slow ones: `single` and `hmac` take 1.6 times the
instructions of the shipped peer, while `stream256` takes 1.2 times. `hmac` took
2,701 instructions with `ee5e65555f6`; the shorter path for short inputs in
`std.hmac` brought it to 2,127.

What is left is around each SHA-256 block. `digest_run` in
[lower_core.hirsel](../../../../../compiler/hirsel-compiler/lower_core.hirsel)
copies the eight `u32` state words into 64-bit stack slots. `sha256_blocks` in
[native_cpu.hirsel](../../../../../compiler/hirsel-compiler/native_cpu.hirsel)
reads them back with 16-byte loads, which wait for the 8-byte stores, packs them,
and widens them again after the block. The open vein
[x64-sha256-state-widened](../../../mine/veins/x64-sha256-state-widened/)
isolates one block per call: 252 instructions and 178 cycles, against 146 and 142
for GCC with the state in place. The smallest repair is to hand the routine the
address of the `u32` state, as SHA-512 already does with its `u64` state, and to
drop the packing on both sides. That also changes what the arm64 routine reads.

The older vein `x64-sha256-round-constants` runs the same loop. Its own defect, the
constants built on the stack, is gone: they are read from one table.

The peer builds and all scratch corpus files are under the workload's cache
directory when the workload runs. No corpus file is stored in this repository.
