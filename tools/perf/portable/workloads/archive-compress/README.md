# Archives and compression

Measures writing and reading a ustar archive with
[`hirsel.ai/archive`](https://github.com/hirsel-lang/archive/tree/db047591c2ed204fd8ae17eab359f173be3b4da8),
and zstd and gzip both ways with the standard library, beside C. The C side has a small ustar
writer and reader in `peer.c`, and calls the system's libzstd and zlib. It is built with GCC
`-O3 -march=x86-64-v3`.

Run `bash hirsel-perf/run --rows archive-compress` in a Linux x86-64 bundle with GCC, GNU Make,
`libzstd.so.1` and `libz.so.1`. Everything runs on one thread and in memory: no row touches a file
while the clock and the counters run. A unit is one byte of the archive in the `tar-` rows and one
byte of the uncompressed corpus in the others.

## Input

Both sides generate 10,000 files in 100 directories. Each file mixes English text, JSON, source code,
repeated log lines and 128 bytes from a linear congruential generator with seed 17. Together they
hold 5,046,304 bytes, and their archive 10,301,440. The `tar-` rows cycle through eight archives,
82 MB in all, so that they stream from memory instead of from a cache.

zstd runs at level 3 with a content checksum, and gzip at level 6. Both decoders read the frames that
C wrote.

## Oracle

Setup compares the corpus and the archive of both sides byte for byte, and with the digests in
`corpus.sha256`. The digest of the archive is that of
`tar --format=ustar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner` from GNU tar 1.35.
Each side then unpacks what both sides packed. A measured encoder reports the digest of its output
decoded again, because two encoders may choose different matches; `compressed_ratio` shows the size.

## Reading the numbers

The C reader accepts only what this archive needs: files and directories with ustar headers. The
Hirsel reader also handles long names, extended headers and links, refuses unsafe paths, and lends
each body from the archive input. The timed extraction path copies each body once into its output,
matching the C peer. The Hirsel writer buffers headers and padding and sends body ranges
directly to the sink. Both writers copy each body once into the output.
