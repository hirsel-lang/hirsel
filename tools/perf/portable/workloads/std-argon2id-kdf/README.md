# Argon2id key derivation

Compare a 32-byte Argon2id v19 derivation in `argon2.id` with
`argon2id_hash_raw` from phc-winner-argon2 20190702 at
`62358ba2123abd17fccf2a108a301d4b52c01a7c`. Both target x86-64-v3.
Hirsel uses a frozen release build. The peer builds `src/opt.c` with
`cc -O3 -DNDEBUG -march=x86-64-v3 -pthread`.

## Correctness before timing

Both programs generate the same four inputs with SplitMix64 from seed
`0x41524732`. Password, salt and key lengths in bytes are (0, 8, 0),
(7, 16, 0), (32, 24, 16) and (64, 32, 24). Each runs at all three costs below.

For each case, compare the raw tag, canonical PHC string, string with the low
bit of the final tag byte flipped, and both verification results. Hirsel uses
`std.argon2.hash_with_options` and `std.argon2.verify_with_options`. The peer
uses `argon2id_hash_encoded` and `argon2id_verify` for unkeyed inputs and the
context API for keyed inputs. Both engines must reject all ten malformed
strings in `malformed.txt`. A tag mismatch alone fails the rejection check.

[RFC 9106 section 5.3](https://www.rfc-editor.org/rfc/rfc9106#section-5.3)
also supplies a keyed case with associated data. PHC has no field for that
data. Hirsel compares the derived tag directly with the published tag and its
one-bit mutation and encodes the PHC fields separately. The peer restores
the key and associated data before context verification.

`make check` checks the peer's input lines, PHC lines and entire transcript
against `corpus.sha256`, then compares the full Hirsel transcript byte for
byte with the peer's. Every timed sample must also return its frozen tag
and working set in KiB.

## Measurement

Each process prepares the 7-byte password, 16-byte salt and output buffer
before timing one unkeyed raw derivation. The interval includes working
memory allocation, block filling and finalization. Process startup, input
generation, PHC handling and comparison take place outside the interval.
The runner alternates engines with one warmup and five samples per engine.
Both use the first available CPU for one lane and four distinct cores for four lanes.

## Smoke results

Medians on one Linux Core i9-13900 with GCC 15.2 and Hirsel `6ceb70bdeb91`.
The portable run did not establish mine idle, drift or freshness requirements.
Counters cover user instructions and cycles per derivation. Peak RSS covers
the whole process. Costs give memory in KiB, passes and lanes.

| Profile | Cost | Engine | ms/hash | Instructions | Cycles | Peak RSS (MiB) |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| interactive-p1 | 19456, 2, 1 | Hirsel | 80.665 | 733896430 | 291014981 | 21.57 |
| interactive-p1 | 19456, 2, 1 | libargon2 | 19.805 | 68453023 | 50124760 | 20.34 |
| balanced-p1 | 65536, 3, 1 | Hirsel | 405.587 | 3747290394 | 1511036655 | 66.57 |
| balanced-p1 | 65536, 3, 1 | libargon2 | 91.691 | 344258268 | 269007329 | 65.34 |
| parallel-p4 | 65536, 3, 4 | Hirsel | 252.558 | 3749022958 | 923900761 | 66.57 |
| parallel-p4 | 65536, 3, 4 | libargon2 | 59.081 | 345228060 | 257259595 | 65.63 |

A separate balanced-p1 `perf record` run attributed 64.20% of Hirsel's sampled
user cycles to `argon_quarter` and 24.66% to `argon_xor` in
`runtime/hirsel-direct-shells/bare/argon2_block.hirsel` (lines 9 and 41).
The scalar quarter round runs 128 times per 1 KiB block and uses shifts and
ORs for rotations. The peer spent 88.14% in `fill_block` in `src/opt.c`,
which uses AVX2 packed multiplies, adds and shuffles. The four-lane Hirsel
path also walks the lanes serially in
`runtime/hirsel-direct-shells/bare/argon2.hirsel` at line 30. These costs
are in the native runtime below the standard library's PHC functions.
