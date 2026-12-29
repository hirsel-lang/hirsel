# USTAR and PAX archive codecs

Run `bash hirsel-perf/run --rows tar_pax_archive_codec` in a Linux x86-64-v3
bundle. The [driver](hirsel/hirsel.hdata) uses [archive 1.1.0 at
613c03d5302](https://github.com/hirsel-lang/archive/tree/613c03d5302367c638b4b4dc5d2b1d24f4e3887c)
from the included package. [tar-rs 0.4.47](https://github.com/alexcrichton/tar-rs/tree/345f692523563e3c57f204b936aa97c75320b610)
is built offline from the four checksum-pinned crates using rustc 2021 edition,
optimization level 3, fat LTO and one codegen unit. Its optional xattr
support for filesystem operations is off. Setup needs GNU Make, tar,
coreutils, diffutils, taskset and the OpenSSL development library. The Rust
driver calls OpenSSL only for untimed SHA-256. No member is extracted.

## Corpus and answers

[peer.rs](peer.rs) takes SplitMix64 seed `0x54415231` through the three
archives in table order. Their 65,697,792 bytes contain 15,000 regular
files, 1,008 symbolic links and 376 directories. Each path begins with the
archive number and a fixed-width sequence number, so input order is also
the byte order required by the Hirsel writer. Local PAX paths have 37
components including UTF-8 names. The driver sets the entry limit to 16,384,
depth to 37 and input limit to 80 MiB for the combined archive.

| Row | Members | Timed work |
| --- | ---: | --- |
| stream | 256 | Read 32–256 KiB files, including 32 local PAX headers. Both drivers copy all 39,478,453 body bytes into one reserved buffer. Hirsel appends slices lent by `tar.next`. Rust calls `io::copy` on each `Entry`. |
| metadata | 12,032 | Walk a small USTAR tree with 0–4 KiB files, split prefixes, directories and links. Neither driver collects bodies. Hirsel advances over the bytes and checks padding. The Rust iterator skips through its `Read` source. |
| pax | 4,096 | Read metadata only, with local path, size and fractional mtime on every entry and 256 long link targets. The Rust caller converts the raw PAX time to seconds and nanoseconds. |
| write | 16,384 | Copy 49,502,896 body bytes and write all headers, padding and terminators into a pre-touched 80 MiB buffer. Hirsel validates names and ordering and uses a source callback. Rust uses `append_pax_extensions`, `append_data` and `finish` and emits an explicit PAX size. |

Setup verifies [corpus digests](corpus.sha256), compares tar-rs reads with
the generated member table, then reads each writer's combined output with
both libraries. All four reads must reproduce the [ordered manifest](answers.sha256).
Each line contains the exact resolved path, link target, type byte, size,
mode, mtime seconds, nanoseconds and body SHA-256 separated by tabs. Names
in this corpus contain no tabs or newlines. The two writers can spell the
same metadata differently. Hirsel exposes the resolved fields without the
raw extension records. Rust exposes PAX records but `Header::mtime` only
reports whole seconds from the underlying header. The conversion of the
PAX override is confined to valid input.

[workload.json](workload.json) checks each sample after the counter window.
For reads the digest covers a decimal sum of path and link lengths, first
path byte, type, size, mode, seconds and nanoseconds, a colon and the SHA-256
of the collected bytes (empty for metadata). For writes it covers the entire
decoded manifest. Setup performs the full comparison even on metadata rows.
Input loading, table construction, reservation, hashing, verification and
process startup are outside the clock and counter window.

## Where the readers differ

[verdicts.tsv](verdicts.tsv) records case, tar-rs result and Hirsel result.
The first 128 cases comprise eight variants per family. The Rust verdict
uses `Archive::entries`, the mode and mtime accessors, iteration over all
`pax_extensions` and a body read to EOF. It records the actual operation
that failed. No pathname policy or extra validation runs on that path.

* Both refuse 83 cases. Bad checksums and sizes, partial first or following
  headers, cut bodies or body padding and three partial first end blocks
  fail during Rust iteration. Bad mode or mtime fails in its field accessor.
  Invalid PAX lengths and separators fail in its extension iterator.
* Rust lists one member for 45 cases. Sixteen parent paths (eight via PAX)
  violate the [archive path policy](https://github.com/hirsel-lang/archive/blob/613c03d5302367c638b4b4dc5d2b1d24f4e3887c/README.md).
  The remaining 29 cover nonzero body padding, second end block or trailer
  and five cuts at a clean header boundary or after one end block.
  Rust listing skips padding and stops at EOF or the first zero header.
  Hirsel checks padding, both zero blocks and the entire trailer, including
  the advance after the last callback.
* The final five cases are untimed format boundaries. Rust resolves the GNU
  long name, hard link and base-256 size and lists the two PAX sparse
  examples. Hirsel returns `Unsupported` for GNU headers, hard links and
  `GNU.sparse.size` or `SCHILY.realsize`, and `Invalid` for base-256 sizes.
  [Package laws](hirsel/laws.hirsel) use hand-written headers following
  [POSIX pax](https://pubs.opengroup.org/onlinepubs/9799919799/utilities/pax.html)
  and the archive README, including the SHA-256 of `abc`.

## Smoke readings on 2026-12-29

[Six pairs per row](measurements.tsv) ran in alternating order on CPU 10
of an i9-13900, Linux 7.0.0-22, perf 7.0.14, powersave, rustc 1.99.0 and
Hirsel kit `492c970aca6db060517fd749ba38e18620744eda`. The kit contains
`c987ede2e92`, `34ce586d276` and `5c24fc10537`. The table gives medians
per archive. Both user events ran for the entire window on `cpu_core` with
`cpu_atom` uncounted. All 48 answers matched the pinned digests. The host
load was 15.8 and the sibling was busy. These runs lack the mine's idle
host and drift calibration, so they cannot establish a speedup.

| Operation | Hirsel ms | Rust ms | Hirsel instructions | Rust instructions | Hirsel cycles | Rust cycles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| stream | 6.990 | 8.962 | 4,042,725 | 2,045,231 | 16,348,622 | 22,035,077 |
| metadata | 1.931 | 8.627 | 29,668,664 | 48,228,475 | 7,724,721 | 22,365,435 |
| pax | 2.573 | 19.816 | 45,452,690 | 113,494,801 | 10,005,157 | 45,076,118 |
| write | 13.761 | 21.191 | 56,194,680 | 129,020,114 | 33,744,026 | 53,795,156 |

To reproduce the smoke procedure, use the setup command in
[workload.json](workload.json) and run
`make -C "$setup" -f "$workload/Makefile" measure CPU="$cpu"` with an
allowed P-core number on a hybrid Intel host. The FIFOs delimit the same
work as the portable rows. The sample file is `results/samples.tsv`.

## Cost of collecting bodies

The stream row retires about twice as many instructions in Hirsel. In a
separate control using `stream.tar` as the metadata input, the same programs
agreed on all 256 entries. With no collection Hirsel used 935,349 and 935,351
instructions, Rust 1,855,206 and 1,855,315. The Rust iterator still reads
through skipped bodies. This isolates a difference in the cost of collecting
the payload, without assuming the two skip paths do equal work.

For attribution, scratch drivers repeated the stream pass 1,024 times inside
the FIFO window, clearing the same output list between passes. Both returned
the original digest. At a requested period of 100,003 retired user
instructions, `perf record` sampled Hirsel 4,197 times and Rust 5,966 times.
Hirsel had 3,219 samples (76.7%) in `move_bytes`, 3,191 in its long forward
loop. The Rust profile included libc's `rep movsb` and vector copy paths.
Sampling was rate-limited to 1,000 Hz. The counts in the table come from
the separate single-pass `perf stat` runs.

The [append in the consumer](hirsel/main.hirsel#L176) reaches
[`x86_long_copy`](../../../../../compiler/hirsel-compiler/native_cpu.hirsel#L514).
Eight AVX2 loads, eight stores, two pointer advances, a compare and a branch
move 256 bytes. For 39,478,453 bytes this accounts for roughly 3.08 million
instructions before tails, consistent with the observed 3.11 million
increment. This is a second origin of
[`x64-long-byte-copy`](../../../mine/veins/x64-long-byte-copy/baseline.hdata).
The probe now recognizes both the 256-byte loop and its 64-byte remainder.
