# ZIP reading and writing

Compare [archive.zip](https://github.com/hirsel-lang/archive/blob/d20cd88e62e1f81e8764299e5c0a80ce2dbcd671/zip.hirsel)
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
(cd "$w" && "$HIRSEL" build hirsel --release --frozen --package-store vendor \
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

## Rerun on 29 December 2026

Test host 4, an Intel Core i9-13900, P-core CPU 0, and shared compiler kit
`1af6fe6e6c1e7445b58a7b16ed99ea2d4a27f993`. One warm-up pair and five measured
pairs alternated order on the same core. The host was shared and its one-minute
load was not retained in the scratch receipt, so these remain smoke observations.
Each cell is the median of the five measured samples, **Hirsel / zip2**.

| Row | Instructions | Cycles | Median ms |
|---|---:|---:|---:|
| extract-mixed | 173,225,789 / 114,697,707 | 68,719,824 / 63,564,729 | 14.815 / 13.578 |
| stream-mixed | 173,821,561 / 114,534,898 | 69,042,916 / 63,572,755 | 17.398 / 13.529 |

### Copying in the mixed reads

The kernel rejected direct `perf record` and `perf annotate` because
`kernel.perf_event_paranoid=2`. The following retained-cycle counts came from
`hirsel prof annotate` on scratch copies repeated 50 times with
`host.prof.cpu_hz=500`. They are source-line attributions, so they overlap and
are not additive. The peer's measured cycle totals are 63,564,729 for
`extract-mixed` and 63,572,755 for `stream-mixed`. Its visible copy sink is
`peer.rs:268` (`read_to_end`); decoder internals are inside zip2 and were not
source-attributed here.

| Operation | extract-mixed cycles | stream-mixed cycles | Location and purpose |
|---|---:|---:|---|
| Deflate symbol decode | about 684.7M | about 632.3M | `std/flate/decode_symbols`, Huffman symbol loop |
| Zstandard sequence decode | about 544.3M | about 457.9M | `std/zstd/decode_sequences_fast`, sequence loop |
| output and window byte moves | about 383.8M | about 343.4M | `move_bytes`, `list.copy_from_slice` and output chunk appends |
| back-reference window copy | about 83.1M | about 78.5M | `copy_from_window`, the repeated-window copy path |

The largest copy-specific cause remains the owned 32 KiB chunks delivered by
`archive.zip.read` and `read_local`, plus the owned range returned by `fetch`.
The smallest Compiler Core repair is in
`compiler/hirsel-compiler/native_cpu.hirsel` in the `move_bytes` dispatch
selection. Long disjoint copies should select the platform long-copy path
(`rep movsb` where supported) instead of the current AVX2 loop. The workload
also exposes the separate interface cost because `main.hirsel:108-111` appends
each owned chunk. No compiler, runtime or archive library source changed here.
