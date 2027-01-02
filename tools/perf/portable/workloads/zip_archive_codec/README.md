# ZIP reading and writing

Compare [archive.zip](https://github.com/hirsel-lang/archive/blob/c43abb9f3bba8a4a949866ff6e70e436d50b559f/zip.hirsel)
with [zip2 9.10.1](https://github.com/zip-rs/zip2/tree/2751e6df15df32d56d545951ce9a8333bbe2510c)
on whole archives held in memory. zip2 uses `zlib-rs` for Deflate and the
bundled `libzstd` for Zstandard. Both engines target x86-64-v3.

| Row | One pass | Unit |
|---|---|---|
| `metadata` | Read and validate the directory of 2,048 members, 32 times | member |
| `extract-small` | Extract 2,048 stored members of 32 to 256 bytes, 16 times | member |
| `write-small` | Write the same members, 16 times | member |
| `extract-mixed` | Extract 48 members, 16 MiB in all, through the directory | byte |
| `stream-mixed` | Extract the same members from local records only | byte |
| `write-mixed` | Write the same members | byte |
| `reject` | Refuse ten damaged archives, 64 times | archive |

## Reproduce

From the repository root, use a fresh output directory and a release kit.

```bash
w="$PWD/tools/perf/portable/workloads/zip_archive_codec"
out=$(mktemp -d)
(cd "$w" && "$HIRSEL" build hirsel --frozen --package-store ../../../../../core/vendor \
    --target-cpu x86-64-v3 --grant Args --grant Clock --grant Stdout \
    --dir "$out" -o "$out/hirsel")
make -C "$out" -f "$w/Makefile" check
```

The first peer build fetches the exact zip2 commit into an empty directory.
The portable runner makes the same check during setup. Use
`--rows zip_archive_codec` for all rows, or append `/ROW`.

## Corpus and oracle

[The peer](peer.rs) generates every input from SplitMix64 seed `0x5a495036`,
and [the SHA-256 list](corpus.sha256) pins the results. The mixed members
alternate newline-delimited JSON with instruction-like blocks and rotate
through Store, Deflate and Zstandard. Names include non-ASCII UTF-8.

`mixed.zip` is written to a stream, so its members carry data descriptors,
and some use ZIP64 fields. `sized.zip` holds the same members with sizes in
the local headers. The streaming row reads `sized.zip`, because neither
engine can stream all of `mixed.zip`. zip2 refuses every descriptor member
in a stream unless the caller supplies its compressed size. Hirsel refuses
only the stored ones, whose end nothing marks.

zip2 is the oracle. Setup compares every name, method, size and byte that
both engines extract. zip2 also reads back the three archives that Hirsel
writes, one of them with forced ZIP64 fields. Both must refuse the ten
damaged archives for the same member and [the same reason](refusals.txt).
[The laws](hirsel/laws.hirsel) use archives written by hand from the
specification, and the published CRC-32 check value `cbf43926`.

zip2 runs with `validate_header_consistency()` and `enclosed_name()`,
because Hirsel always checks header agreement, overlap, unlisted records and
unsafe names.

[Two archives](stricter.txt) are accepted by zip2 and refused by Hirsel.
They are checked but not timed. The
[specification](https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT)
supports the refusal in both cases:

- `descriptor-crc`: the data descriptor and the directory give different
  CRC-32 values. Section 4.4.4 (bit 3) says that the descriptor holds the
  correct value, so the archive contradicts itself. zip2 accepts it even with
  its consistency check.
- `backslash-path`: section 4.4.17.1 requires forward slashes in names.

## What is timed

Each process loads its inputs and expected members first. The clock and the
acknowledged perf window cover only the library calls and the collection of
their results. Both sides then compare everything with the expected members,
and a wrong byte fails the sample. Written archives are read back.

Hirsel reads through `archive.zip.read` and `read_local`, which hand the
caller chunks of at most 32 KiB. zip2 reads into the caller's buffer.
`archive.zip.part` is not timed.

Both encoders use Deflate level 6 and Zstandard level 1, but the encoders
differ. Hirsel's Zstandard frames use a 128 KiB window and a checksum, and
zip2's use the library defaults. The write rows compare the time to write a
valid archive at the same nominal level.

## Smoke measurements on 2026-12-29

These numbers carry no qualification or speedup claim. The host was shared:
a Core i9-13900 with a one-minute load of about 25. Both engines ran on
P-core CPU 0 with kit `6ceb70bdeb91`. One warm-up pair preceded 21 pairs per
row in alternating order. The table gives medians per pass.

| Row | Engine | Instructions | Cycles | Median ms | Range ms |
|---|---|---:|---:|---:|---:|
| metadata | Hirsel | 281,559,843 | 110,246,703 | 35.675 | 33.092–42.896 |
| metadata | zip2 | 431,793,202 | 185,088,752 | 57.659 | 54.489–60.688 |
| extract-small | Hirsel | 154,774,709 | 63,923,101 | 22.403 | 13.632–29.284 |
| extract-small | zip2 | 244,794,747 | 108,024,818 | 35.102 | 21.010–45.006 |
| extract-mixed | Hirsel | 163,298,778 | 64,314,780 | 25.583 | 21.902–44.409 |
| extract-mixed | zip2 | 112,727,106 | 58,164,624 | 22.008 | 18.606–28.894 |
| stream-mixed | Hirsel | 164,325,296 | 63,355,434 | 23.075 | 20.773–31.625 |
| stream-mixed | zip2 | 112,597,337 | 61,505,138 | 22.610 | 19.402–27.255 |
| write-small | Hirsel | 62,994,829 | 17,379,026 | 7.591 | 6.620–11.892 |
| write-small | zip2 | 117,737,052 | 80,703,783 | 29.587 | 24.602–42.178 |
| write-mixed | Hirsel | 655,147,551 | 365,374,568 | 110.111 | 71.150–234.766 |
| write-mixed | zip2 | 595,060,485 | 475,849,466 | 147.754 | 132.989–154.292 |
| reject | Hirsel | 11,343,886 | 6,079,762 | 1.966 | 1.698–5.005 |
| reject | zip2 | 13,618,345 | 6,908,409 | 2.096 | 2.010–5.204 |

Hirsel needs more cycles only on the two mixed read rows. That gap changed
with the load: four runs put it between 3 % and 18 %.

## Two compilers on one host, 29 December 2026

Test host 5, an Intel Core i9-13900, P-core CPU 8. The programs built by compiler
kits `243a7f4e4a1d802670a5996f8b933bb875595ead` (old) and
`1af6fe6e6c1e7445b58a7b16ed99ea2d4a27f993` (new) and the peer ran in the same
alternating rounds, one warm-up and nine measured. The counters cover only the
timed window. The host was shared, with a one-minute load of about 80 at the start, so times
and cycles are smoke observations. The instruction counts repeat.

| Row | Million instructions, old / new / zip2 | Million cycles, old / new / zip2 | ms, old / new / zip2 |
|---|---:|---:|---:|
| metadata | 272.96 / 290.10 / 431.80 | 100.27 / 110.65 / 178.84 | 39.65 / 44.33 / 62.37 |
| extract-small | 149.73 / 158.52 / 244.80 | 57.76 / 61.80 / 102.87 | 24.25 / 26.22 / 39.66 |
| extract-mixed | 162.26 / 166.48 / 112.73 | 77.97 / 79.76 / 68.65 | 35.42 / 35.31 / 30.70 |
| stream-mixed | 163.29 / 167.19 / 112.60 | 80.04 / 81.67 / 68.96 | 45.05 / 42.95 / 32.02 |
| write-small | 62.86 / 63.88 / 117.73 | 25.31 / 24.88 / 99.38 | 12.78 / 12.60 / 46.27 |
| write-mixed | 651.78 / 647.57 / 595.06 | 344.36 / 342.94 / 454.55 | 118.14 / 117.22 / 161.35 |
| reject | 11.07 / 11.22 / 13.67 | 5.32 / 5.59 / 6.36 | 1.77 / 1.83 / 1.98 |

The newer compiler needs about 6 % more instructions for `metadata` and
`extract-small`, and 2 to 3 % more for the two mixed read rows. By function,
the growth on `metadata` is in `zip.central`, `zip.local`, `zip.index_parts`
and the runtime's `free_list` (the old program carries no function names, so its
functions were matched by size and position). The code of the first three also grew. The
compiler change behind it is not identified.

## The mixed read rows

Hirsel spends most of these rows in the standard library's Deflate and
Zstandard decoders. The largest cost that zip2 mostly avoids is copying
finished bytes. In a scratch build that repeated the pass 500 times,
`hirsel prof exec` put 18 % of the streaming row and 13 % of the directory
row in `move_bytes`. A `perf record` of zip2 on the directory row put 8 % in
all of libc. The callers of `move_bytes` on the streaming row were:

- 4.7 % of all cycles: the caller appends each chunk to its member. The
  library delivers [owned 32 KiB pieces](https://github.com/hirsel-lang/archive/blob/d20cd88e62e1f81e8764299e5c0a80ce2dbcd671/zip_read.hirsel#L548),
  while zip2 decodes into the caller's buffer.
- 3.0 %: the source clones each packed range, because
  [`fetch`](https://github.com/hirsel-lang/archive/blob/d20cd88e62e1f81e8764299e5c0a80ce2dbcd671/limits.hirsel#L141)
  takes owned bytes.
- About 8 %: window and output copies inside the standard library's decoders.
- 2.0 %: `forward_read` cloned each fresh chunk out of its window.

The last one is repaired in
[the measured revision](https://github.com/hirsel-lang/archive/commit/d20cd88e62e1f81e8764299e5c0a80ce2dbcd671).
Over 90 alternating triples, the streaming row took 1.1 % fewer cycles by
paired median, and fewer in 69 of the 90. The first two need a different read
interface, so they remain.

With the new kit, `hirsel prof annotate` at 500 Hz on scratch copies that repeat
the row 50 times attributed these retained cycles, in millions, to
`extract-mixed` and `stream-mixed`: Deflate symbols 685 and 632, Zstandard
sequences 544 and 458, `move_bytes` 384 and 343, and the window copy 83 and 79.
They overlap and are not additive. The open vein `x64-long-byte-copy` holds the
long copies in `move_bytes`.
