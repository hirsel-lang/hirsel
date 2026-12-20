# Linux capture and runtime archive

The [Darwin implementation](../README.md#darwin-arm64) writes HPROF v1
snapshots directly. The following capture and stage APIs cover Linux.

From this directory, with an absolute path to the bare compiler, run

```sh
set -eo pipefail
cat ./*.hirsel | "$RT_BUILD" --runtime-build --emit=obj >prof.o
cat ./*.hirsel | "$RT_BUILD" --runtime-build --emit=archive >prof.a
```

Run the [native test driver](../hirsel-native-tests/README.md) in `profile`
mode from the repository root with the program built from `core/hosts/prof_image`.

The test requires permission to sample a child with perf and a prof-image
builder with the export-folded command. If the enclosing workspace does
not include prof_image, copy core/hosts/prof_image to a fresh directory
outside the workspace and run `hirsel build . -o prof-image` there.
The static ELF workload uses three bare definitions and an explicit
process entry. Check the three FDEs and undefined root return column,
then require a folded target → middle → leaf stack, positive sample count
and zero loss, unknown mappings, truncation, unresolved samples or unwind
failures in HPROF v1. The ring laws also exercise wrapping counters, split headers,
malformed samples, overflow, write failure, loss, mappings and thread events.

All exports use the `hirsel_core_prof_` prefix and word arguments.
Use disjoint live buffers and exclusive fd ownership for each operation.
Errors are negative syscall words except for the length-returning codecs.
Discard the stage after any error.

* `run(ring,image,argv,envp,perf,bundle,freq,stack,cmd,len,status)` owns one
  child through wait. Supply a 266240-byte aligned ring workspace, pinned
  ELF fd for main.exe, terminated pointer vectors, empty writable files
  perf.bin and bundle, Hz, stack bytes, UTF-8 command bytes and a four-byte
  wait status slot. The unprivileged launcher must own SIGCHLD and stdio.
  The child starts after mapping, with CPU-clock sampling on exec for
  its initial thread. The function emits HPERF001 and HCAPT001.
* `build(builder,scratch,output,buf)` runs the trusted prof-image ELF by
  fd in that private stage directory. Supply a fresh read/write scratch
  file, a separate empty profile output and 65536 scratch bytes.
  The checked builder owns HPROF v1 encoding. The bare writer checks
  HCAPOUT1 framing and profile magic, copies the exact u64-sized profile
  and retains the source request trailer in scratch.
* `open(ring,tid,cpu,pages,event,kind,config,precise,freq,stack,options)`
  opens one disabled ring. Pages are a power of two through 1024. Event
  is the index in the bundle. Options bits 0, 1 and 2 enable kernel samples,
  sideband events and enable-on-exec. Use kind 1, config 9 and zero Hz for
  tracking. Otherwise stack is 8 through 65408 in multiples of eight.
  Use `header(fd,buf)` once per perf file, `control(ring,1)` to start,
  `drain(ring,fd)` per wake, `control(ring,0)` to stop, then drain and
  `close(ring)`. Ring offsets 40, 48 and 56 hold u64 loss, sample count
  and peak pending bytes. The producer owns bytes until acquire of head.
  Release of tail follows successful output of each consumed batch.
* `observation_header(fd,buf)` writes HIRSOBS5. The separate runtime
  `observation(out,time,tid,kind,seq,words,count,data,len)` codec returns
  the byte length in a 64 KiB output buffer or zero on a size error.
  The caller supplies a valid observation kind and matching payload.

## Atomic deletion checklist

1. Switch the installed `libexec/hirsel/prof` producer and both test inputs
   in `tools/buck2/{distribution_gates.py,test_inputs.py,native_tests.bzl}`.
   Preserve the sole UTF-8 JSON `prof_job::Job` argument, status 2 on
   invocation failure, Capture outcome file (raw Exited or Failed), Attach
   reporting, and Run, Replay and Rolling modes. Complete the multi-ring
   timestamp merge, thread discovery, PMU selection and precision policy,
   memory and flight observations, debug and auxiliary image staging, source
   resolution, exclusive durable publication and native Darwin qualification. Exercise
   installed run, attach, replay, rolling, report and query on each target.
   The single-thread CPU-clock archive covers only the Linux capture path.
2. Install the matching helper at `runtime/<target>/<hash>/hirsel-exec-helper`
   through the distribution inventory and core-driver lookup. Provide
   native arm64 Linux verification and native tests of the Darwin launch path.
   Switch the embedder and READY identity together. Exercise real embedded
   Exec grants, refusal and abandoned launches. Remove the displaced server,
   export and source hash coupling in `hirsel-rt-host/src/host/exec_helper`.
   Remove the special rules in `sync.py`, `rust_rules.bzl` and
   `runtime_archives.bzl`. Keep standalone supervision while it has users.
3. Replace the native-host archive members including the separately linked
   pool opener. Preserve `hirsel_pack_open_pool`, hidden
   `__hirsel_pool_address` and `__hirsel_open_bound`, Pure/Metered/Task
   import filtering, the decode address, pool limits and per-name reuse.
   Replace the shared Pack pools/runtime join against the image's own kernel.
   Preserve `hirsel_core_slab_main` file identity, slab validation, symbol
   resolution, installation, process name, shifted argv and status 103
   refusal. Run archive link laws with and without Loader and run a slab.
   Remove `core_gates.py` native_host and `rust_rules.bzl` pool-member rules.
4. Delete all three crate directories with those switches. Remove their
   layering registry entries and exceptions, runtime kit inputs, obsolete
   test fixtures and generated targets. Regenerate the workspace lock,
   distribution inventories and notices. Check for remaining reverse users
   before pruning any dependency. The workspace uses the `crates/*` glob.

| Removed crate | Direct internal edges removed (hirsel- prefix omitted) |
| --- | --- |
| prof | bundled, core-ids, guard, durable-publish, mod |
| exec-helper | core-rt, rt-host |
| native-host | code, compiler, core-ids, core-rt, mod, rt-kernel |

The profiler also drops crc32fast, libc, object, sha2, serde_json and
tempfile edges. Observation-format still has core-ir, native-link,
rt-kernel, test-runner and optional core-rt users. Core-rt also links
rt-host. Shared dependencies cannot be deleted from this cut alone.
