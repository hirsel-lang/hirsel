# RFC 7468 PEM codec (`std_pem_rfc7468_codec`)

Measures pure-Hirsel `core/std/pem.hirsel` (`reader`, `next`, `parse_any`, and `write`) against RustCrypto `pem-rfc7468` 1.0.0 at commit `8526cc6195306aa0fe781004a648ccdb42ca81eb`. Both engines use release optimization, fat LTO, one codegen unit, and x86-64-v3. Rustc 1.99.1 accepts the upstream edition 2024 crates directly.

The pinned `RustCrypto/formats` source tarball is `formats.tar.gz` with SHA-256 `4d96e758a909250b967aaf1d7181e4a91ed6c109d084e4e57ae539d9feec6ad3`. It contains both `pem-rfc7468` and its exact same-revision `base64ct` dependency.

## Corpus and oracle

The deterministic corpus uses SplitMix64 seed `0x50454d37` and is represented by the four framed files named in `corpus.sha256`.

- `bundles.pack` has 40 LF and CRLF trust bundles, with 23,552 `CERTIFICATE` blocks. Bundle sizes cycle through 256, 512, and 1,024 blocks, with each DER object between 700 B and 2.4 KiB.
- `singles.pack` has 128 `PRIVATE KEY`, `PUBLIC KEY`, `CERTIFICATE REQUEST`, and `CERTIFICATE` blocks spanning 64 B through 64 KiB DER payloads.
- `encodes.pack` has 128 DER payloads for `CERTIFICATE`, `PUBLIC KEY`, and `CERTIFICATE REQUEST` 64-column LF encodes.
- `negative.pack` has 256 malformed inputs covering mismatched labels, non-canonical padding, illegal inner bytes, truncated footers, and oversized payloads.

`make check` compares every parsed label and DER byte, every encoded PEM byte, and the refusal status for all 256 malformed cases. The answer digests in `answers.sha256` are the peer outputs. The corpus digests are:

All 256 negative status bytes are zero for both engines.

```text
3b5494059b43a89a9e0fba5e1f4e77970864ba28742c163758d9c9d150fe03fc  bundles.pack
9f2bc80c891f2047f7672c76bf8ad6b0a866fc69346bc07ace2ee9bc135476ee  singles.pack
3fdc51e00a9f5bc0df1b02bc7a8bbf0574e8fb040421feb6433f18392035f020  encodes.pack
1e7aae5295a84d40e196cd75b9e77f451a19e61ec742e28def493cb69ff98f3d  negative.pack
```

## Paired P-core ABAB receipt

Six paired ABAB runs per row use preloaded immutable buffers. Each perf sample records `cpu_core=100.00%` and `cpu_atom=<not counted>`. The checked rows are `decode-bundle`, `decode-single`, and `encode-pem`. The final medians are recorded in `measurements.tsv`.

| Row | Hirsel instructions | RustCrypto instructions | Hirsel cycles | RustCrypto cycles | Hirsel IPC | RustCrypto IPC | Hirsel branch misses | RustCrypto branch misses |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `decode-bundle` | 933,998,174 | 4,447,619,827 | 209,529,722 | 897,115,154 | 4.457 | 4.958 | 488,054 | 464,866 |
| `decode-single` | 54,232,415 | 202,466,879 | 10,808,550 | 44,610,031 | 5.018 | 4.539 | 11,253 | 1,244 |
| `encode-pem` | 81,166,345 | 216,067,212 | 14,513,194 | 41,093,514 | 5.593 | 5.258 | 1,713 | 3,679 |

No new compiler vein is filed by this admission. A future timed row that shows a reproducible code-generation gap should add a focused probe and liveness law with its disassembly receipt.
