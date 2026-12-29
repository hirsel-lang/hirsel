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

Six rotating rounds per row ran on CPU 0 of an i9-13900 box. The host was busy,
so these are smoke readings and are not a qualification. Table values are
medians across the six samples.

| row | engine | instructions/unit | cycles/unit | ns/unit |
|---|---|---:|---:|---:|
| single | Hirsel | 1043.10 | 659.76 | 173.97 |
| single | sha2-shipped | 522.95 | 436.68 | 118.57 |
| single | sha2-soft | 7330.17 | 2836.88 | 753.53 |
| chunk256 | Hirsel | 3.34 | 2.54 | 0.68 |
| chunk256 | sha2-shipped | 2.20 | 2.17 | 0.58 |
| chunk256 | sha2-soft | 42.66 | 15.04 | 3.93 |
| chunk512 | Hirsel | 21.33 | 7.31 | 1.97 |
| chunk512 | sha2-shipped | 27.00 | 8.60 | 2.28 |
| chunk512 | sha2-soft | 27.60 | 9.94 | 2.63 |
| hmac | Hirsel | 3279.36 | 2006.99 | 538.92 |
| hmac | sha2-shipped | 1351.50 | 1166.23 | 307.94 |
| hmac | sha2-soft | 18762.00 | 7064.19 | 1853.32 |
| stream256 | Hirsel | 2.42 | 2.07 | 0.54 |
| stream256 | sha2-shipped | 1.98 | 2.06 | 0.53 |
| stream256 | sha2-soft | 42.41 | 16.54 | 4.20 |
| stream512 | Hirsel | 19.12 | 6.69 | 1.75 |
| stream512 | sha2-shipped | 25.84 | 8.71 | 2.32 |
| stream512 | sha2-soft | 27.34 | 10.94 | 2.98 |

`single` and `hmac` are per message; `chunk256`, `chunk512`, `stream256` and
`stream512` are per byte.

## Largest cause

The HMAC profile put 2,458 of 3,379 Hirsel samples in `sha256_blocks`.
Disassembly shows that each generated compression call rebuilds the 64 SHA-256
round constants as stack immediates (`compiler/hirsel-compiler/native_cpu.hirsel`).
A one-block reduction compared with a GCC SHA-NI peer measured 2,442,857
instruction ppm and 1,624,533 cycle ppm for Hirsel versus GCC. This is recorded
as vein `x64-sha256-round-constants`, with a probe for the stack-constant
sequence. No stdlib edit was made because the constants are emitted by the
compiler.

The peer builds and all scratch corpus files are under the workload's cache
directory when the workload runs. No corpus file is stored in this repository.
