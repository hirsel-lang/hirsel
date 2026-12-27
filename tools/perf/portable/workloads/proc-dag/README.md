# Process fan-out and pipe latency

Run `make -C proc-dag measure CPU=16 CPUS=16-23 ROUNDS=3` on Linux with
Bash 5, taskset, gcc, rustc and Hirsel on PATH. Select one logical CPU and
eight distinct physical cores from your allowed set. The default uses the
first permitted CPU for serial runs and the allowed set for parallel runs.
Set `HIRSEL` to select the compiler. The generated Exec policy names the
absolute path of the shared child. Rebuild after moving the checkout.

The parent fans out eight independent chains of 64 subprocesses and joins
their transcripts in seed order. Width one runs the same graph serially.
Each child reads the preceding stdout byte and the step number from stdin.
The parent captures one stdout byte, one stderr byte and the exit or signal
status. Both pipes must reach EOF. This measures small-message latency.

All three runners execute the same tiny C fixture with an empty environment.
For seed 0 through 7 and step 0 through 63, stdout is
`(33 * prior + step + 1) mod 256`, stderr is `prior XOR step`. Steps 12,
25, 38 and 51 exit 7. Step 63 writes both bytes and blocks. After receiving
the bytes, each runner gives that child 5 ms, checks that it has timed out,
requests SIGKILL and verifies the terminating signal. Other steps exit 0.
The fixture has no descendants. Hirsel uses process-group termination and
the peers signal their direct child.

Each run checks all 512 triples with `cmp` and the [pinned SHA-256](transcript.sha256).
The 1,536 bytes include 32 nonzero exits and eight signals encoded as 137.
The digest is `7be5fa5e36cbf8324fe8cd1ce8c9e7bf6a309e978496249eb2da5e4ad4333a80`.

[`workload.json`](workload.json) runs each program directly, as `WIDTH json ROUNDS`,
so a profile samples the Hirsel parent. It repeats the graph `ROUNDS` times and
prints the byte count and the FNV-1a 64 digest of the transcripts.

## Measured run

Three interleaved rounds per width on an AMD EPYC 7401P, Linux x86-64,
ext4, CPU 16 or CPUs 16–23, Hirsel 82051f35c5 release, GCC 15.2 -O3 and
Rust 1.99.0 -O. Median wall milliseconds include taskset, runner startup,
all child launches, pipes, deadlines and transcript output.

| Workers | Hirsel std.process | C posix_spawn + pthreads | Rust Command |
|---:|---:|---:|---:|
| 1 | 1,455.963 | 474.192 | 478.105 |
| 8 | 389.328 | 72.332 | 68.997 |

Separate serial `strace -f -c` runs including taskset and descendants
counted 156,043 calls for Hirsel and 32,935 for C. Hirsel's Exec helper
and process supervision add work on every launch. The trace counted
1,537 clone calls, 1,024 execveat, 1,024 setsid, 512 memfd_create,
512 socketpair, 2,560 pipe2, 2,049 waitid and 13,881 ppoll calls.
C used 512 clone3 calls, 1,536 pipe2 and 512 wait4. Traced counts include
the dynamic loader and scheduling-dependent waits. Trace times are excluded
from the table. The eight-worker speedup was 3.74× for Hirsel and 6.56×
for C. These counts do not identify a single cause of the scaling gap.
