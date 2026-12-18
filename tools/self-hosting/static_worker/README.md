# Private static LLVM worker checks

These development checks run on x86-64 Linux. They need cgroup v2 with
memory and pids delegation, clone3 with CLONE_INTO_CGROUP, Landlock ABI 6,
seccomp TSYNC, 4 KiB pages, CPython 3.12 and permission to start a transient
system service with DynamicUser and DelegateSubgroup. The service runs as
its own unprivileged user. No installed compiler or engine selection changes.

## Prepare the independent reference

Compile `ready.c` as C with the private bridge's PIE flags and sysroot.
Link its object directly into the stripped static PIE. The linker must
give GNU_RELRO a dedicated writable LOAD ending on a page boundary.
Use a single module, jobs zero, no exports, no plugins and no thread pool.
After static registration, initialize LLVM and check options and targets
without diagnostics. In the private copy of the indexed worker, declare

```cpp
extern "C" bool hirsel_sh4_initialize(void);
extern "C" bool hirsel_sh4_ready(void);
extern "C" void hirsel_relro_law(void);
```

Start main with the following checks before allocating or reading a packet.

```cpp
if (argc != 3 || !hirsel_sh4_initialize() || !hirsel_sh4_ready()) return 64;
if (__builtin_strcmp(argv[0], "indexed-worker-relro-law") == 0) {
    hirsel_relro_law();
    return 70;
}
```

Obtain the byte count and SHA-256 from the independent producer. Retain the
pinned inputs, working directory, linker and arguments for one offline replay.
Never run the named reference. The replay command must check the input
manifest and send only the final stripped image to stdout. Route all logs
to stderr and propagate the linker's exit status.

## Check the replay

From this directory, supply an absolute private scratch directory visible
to the system manager and a trusted offline link command. For example,
in the pinned build environment with a response file specifying `-o -`,

```sh
python3 -B check.py --scratch "$scratch" --length "$bytes" --sha256 "$pin" \
    -- /tools/ld.lld @/work/evidence/link.rsp
```

The driver can also invoke a bounded offline container wrapper in place of
the linker. Keep the supervisor on the host. The optional `--measure` flag
requires a hardware instructions counter for the calling task and rejects
multiplexed readings. It measures supervisor user instructions only.

The supervisor holds one unnamed inode from link through reap. It checks
the digest both on the stream and after closing the writer. Each child
starts in its own one-task leaf. Startup must pass three controls before
the driver can submit a request through `linked_worker`.

* Denied final seccomp installation must produce no marker and exit 64.
* A store at the first GNU_RELRO byte after readiness must fault with
  SEGV_ACCERR at that byte. The handler emits ACCERR01 and exits 73.
  A completed store returns 70 and fails the check.
* Two simultaneous workers must have distinct leaves, each containing
  exactly its worker and excluding PID 1. Both must refuse empty input.
  Each leaf must be empty after reap and removed before completion.

For object laws, use the yielded batch's `call(header_digest, packet_digest,
packet, mode, allowed_statuses)` with raw digests. Mode NORMAL delivers
one packet. LOST closes the response pipe before delivery. Neither releases
stdin until the exact HLLVMRD1 packet, stderr EOF, file identity, filter
count, read-only relocation pages and live process checks all pass.
