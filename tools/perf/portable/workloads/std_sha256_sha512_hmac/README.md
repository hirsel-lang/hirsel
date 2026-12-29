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

Six rotating rounds per row ran on CPU 8 of an i9-13900 box with the compiler at
`ee5e65555f6`. The host had a load of 4 to 5, so these are smoke readings and are
not a qualification. Table values are medians across the six samples.

| row | engine | instructions/unit | cycles/unit | ns/unit |
|---|---|---:|---:|---:|
| single | Hirsel | 856.58 | 582.40 | 115.62 |
| single | sha2-shipped | 522.95 | 469.27 | 92.60 |
| single | sha2-soft | 7330.16 | 2711.96 | 545.74 |
| chunk256 | Hirsel | 3.12 | 2.75 | 0.55 |
| chunk256 | sha2-shipped | 2.20 | 2.24 | 0.45 |
| chunk256 | sha2-soft | 42.66 | 16.74 | 3.36 |
| chunk512 | Hirsel | 21.33 | 7.87 | 1.59 |
| chunk512 | sha2-shipped | 27.00 | 8.26 | 1.66 |
| chunk512 | sha2-soft | 27.60 | 10.15 | 2.05 |
| hmac | Hirsel | 2701.02 | 1560.70 | 336.02 |
| hmac | sha2-shipped | 1351.50 | 1119.58 | 252.54 |
| hmac | sha2-soft | 18762.00 | 4232.41 | 911.56 |
| stream256 | Hirsel | 2.42 | 2.07 | 0.45 |
| stream256 | sha2-shipped | 1.98 | 2.09 | 0.44 |
| stream256 | sha2-soft | 42.41 | 9.80 | 2.24 |
| stream512 | Hirsel | 19.12 | 4.77 | 1.01 |
| stream512 | sha2-shipped | 25.84 | 5.60 | 1.20 |
| stream512 | sha2-soft | 27.34 | 5.61 | 1.23 |

`single` and `hmac` are per message; `chunk256`, `chunk512`, `stream256` and
`stream512` are per byte.

## Largest cause

The short rows are the slow ones: `single` takes 1.6 times the instructions of
the shipped peer and `hmac` 2.0 times, while `stream256` takes 1.2 times. The
work around each SHA-256 block is what differs. The compiler now reads the 64
round constants from one table instead of building them on the stack, and `hmac`
fell from 3,279 to 2,701 instructions. The one-block reduction in vein
`x64-sha256-round-constants` still measured 1,839,416 instruction ppm and
1,303,018 cycle ppm against a GCC SHA-NI peer. Its disassembly shows what is
left: each call copies the eight state words into 64-bit stack slots, packs them
into vectors, and copies them back after the block.

The peer builds and all scratch corpus files are under the workload's cache
directory when the workload runs. No corpus file is stored in this repository.
