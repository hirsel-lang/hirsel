# Write-ahead log commit

Measures how long a server's writers wait for their records to be durable. A database, queue or
store that promises a record survives a crash appends it to a log and calls `fdatasync` before it
answers. The peer is `peer.c`, POSIX threads around `pwrite` and `fdatasync`.

Run `bash hirsel-perf/run --rows wal-commit` in a Linux x86-64 bundle with GCC, GNU Make, zlib and
`taskset`. The bundle must lie on a disk. On `tmpfs` a sync does nothing, so the rows are `UNMET`.

Each writer has one record in flight. It frames the record, hands it to the committer and waits. The
committer takes one record from every writer, puts them in writer order, writes them at the end of
the log with one call, syncs once and wakes the writers. `commit-1` has one writer and 16,000
commits. `commit-16` has 16 writers and 6,000 commits of 16 records. A unit is one record.

The committer always waits for the whole group, so both engines make the same writes and the same
number of syncs. A log that commits whatever has arrived would do neither. The log is written full of
zeros and synced before the timed window, so no commit changes the file's size.

A frame is a length, a CRC-32 of everything after it, a writer number, a sequence number, all 32-bit
little-endian, and 64 to 1,024 bytes of payload cut from a fixed 64 KiB corpus.

## Reading the numbers

Both engines run on one CPU, and most of the time is in the kernel or off the CPU, so
`instructions_per_record` and `cycles_per_record`, which count user space, show little of it.
`ns_per_record` includes the disk, and swings with whatever else uses that disk.

Hirsel syncs on a helper thread while another task can run, or while a timer, a socket or other work
outside the run could wake one. With one writer the other task only waits for the caller, so the caller
syncs on its own thread. C always syncs on the committer's thread, and pays for a thread switch per
writer instead.

## Oracle

Setup runs both engines with 1 and 16 writers for 500 groups, compares the two logs byte for byte,
and checks them against `log.sha256`, which a separate generator of the format produced. After every
timed run each program reads its log back and refuses a torn, damaged, reordered or extra record.
