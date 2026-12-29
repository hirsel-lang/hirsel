# Mmap

[API overview](../API.md). [Operations and contracts](../mmap.hirsel). [File](file.md).

`std.mmap` reads a large regular file at random offsets through a read-only memory map.
Use it for index and table files that a program searches many times.
For one pass over a file, or a few reads, [`file.read_at`](file.md) is simpler.

```
let f = std.file.open(d, "objects.idx", Read)?
let mut m = std.mmap.open(take f, Random)?
let count = std.mmap.read_u32_be(mut m, 1028)?
match std.mmap.compare_at(mut m, 1032 + 20 * mid, id)? { Less => .., Equal => .., Greater => .. }
std.mmap.close(take m)?
```

`mmap.open(take f, hint)` maps the whole file and `mmap.open_range(take f, offset, length, hint)`
a part of it, at any offset. The `Map` owns the file: `mmap.close` or a drop unmaps the range
and closes the file. The size is fixed when the map is made. Offsets count from the start of the
range. An empty file gives an empty map. One map covers at most `mmap.MAX_BYTES`, 1 TiB.
A `Map` needs no right beyond the one that opened the file for reading.

`read_exact` appends exactly the requested bytes to a buffer with that much spare capacity.
`read_u32_be` and `read_u64_be` read integers. `compare_at` orders the mapped bytes against a
needle, `Less` when the mapped bytes sort first. None of them allocates, and each is a
cancellation point. A failure leaves the buffer as it was.

## Files that change

Every read copies the bytes out. No value points into the file, because another process can
change it at any time.

- **Cut short.** A read of a page past the new end gives `Truncated`. The process keeps running and
  other maps still work. The rest of the last page reads as zero, so a file cut in the
  middle of a page can give zeros instead of an error.
- **Overwritten in place.** Reads see the new bytes, and one read can mix old and new bytes. Check a
  checksum, or replace files by rename.
- **Renamed over or removed.** The map keeps the file that was opened.

## Waiting for the disk

A read of a page that is not in memory **stops the worker thread** until the disk answers, and
the other tasks on that thread wait too. `WillNeed`, at the open or with `mmap.advise`, asks the
system to start reading a range early. `Random` turns off read-ahead and `Sequential` extends it.
Hints change no answer.

## Where files are mapped

Linux and macOS map files. A program that uses this module does not build for Windows yet.

A served or simulated file, a recorded run, an embedded runtime and a file system without
maps cannot use a map. There each call reads whole 4096-byte pages with `host.read_at`. The answers
are the same, but it is slower. Where the system's page is larger than 4096 bytes, only the end
of a file that was cut short can differ: a map gives zeros up to the end of the larger page.
