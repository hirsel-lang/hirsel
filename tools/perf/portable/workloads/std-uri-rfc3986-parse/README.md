# RFC 3986 URI parsing and resolution

The parse and resolve rows compare Hirsel with [uriparser 1.0.3](https://github.com/uriparser/uriparser/tree/fe754ef0d62c882747222c4455cb028b03dca33b)
(BSD-3-Clause). The other three rows compare Hirsel with local C++ routines
in `peer.cpp`. Both native components build with `gcc -O3 -DNDEBUG -march=x86-64-v3`.

Each input file contains 16,384 rows. The fixed RFC 3986 Section 5.4 vectors
are part of that count. Seed `0x55524933` determines the rest of the corpus.
It covers IPv4 and IPv6 hosts, percent-encoded UTF-8 paths, dot segments,
queries, schemes, ports and malformed inputs.

| Operation | Inputs per pass | Passes | Timed work |
| --- | ---: | ---: | --- |
| Parse | 16,384 | 8 | Parse each raw URI and format its component spans or refusal |
| Resolve | 16,384 | 4 | Resolve pre-parsed base/reference pairs and serialize the result |
| Decode | 11,274 | 4 | Decode each valid URI path |
| Encode | 11,274 | 4 | Percent-encode each valid URI path |
| Query | 6,550 | 4 | Walk 127,563 nonempty fields across the raw queries |

`make check` verifies the corpus SHA-256 values and compares all five
per-input output files byte for byte. `make measure` also checks one full
pass of each program. The portable runner checks each sample against fixed
operation, pass count, work count and digest values.

Epoch 2 measures the same operation on each side. Both engines preload the
corpus, prepare inputs outside the counter window and fold the observed
bytes, lengths or cursor offsets inside it. The fold starts at zero and
multiplies the accumulator XOR each value by 1,000,003 modulo 2⁶⁴.
The same rule combines the per-pass folds. Metrics use the number of inputs
actually processed by each operation. Earlier results are incomparable.
