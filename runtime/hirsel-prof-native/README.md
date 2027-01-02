# Linux capture and runtime archive

The [Darwin implementation](../README.md#darwin-arm64) writes HPROF version 8
snapshots directly. The following capture and stage APIs cover Linux.

From this directory, with an absolute path to the bare compiler, run

```sh
set -eo pipefail
cat ./*.hirsel ../hirsel-linux-custody/descriptors.hirsel | "$RT_BUILD" --runtime-build --emit=obj >prof.o
cat ./*.hirsel ../hirsel-linux-custody/descriptors.hirsel | "$RT_BUILD" --runtime-build --emit=archive >prof.a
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
failures in HPROF version 8. The ring laws also exercise wrapping counters, split headers,
malformed samples, overflow, write failure, loss, mappings and thread events.

[tools/prof](../../tools/prof/README.md) also links `pages`, `perf`, `records`
and `retain`, so check both after editing one.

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
  its initial thread. The function emits HPERF002 and HCAPT002.
* `build(builder,scratch,output,buf)` runs the trusted prof-image ELF by
  fd in that private stage directory. Supply a fresh read/write scratch
  file, a separate empty profile output and 65536 scratch bytes.
  The checked builder owns HPROF version 8 encoding. The bare writer checks
  HCAPOUT1 framing and profile magic, copies the exact u64-sized profile
  and retains the source request trailer in scratch.
* `open(ring,tid,cpu,pages,event,kind,config,precise,freq,stack,options)`
  opens one disabled ring. Pages are a power of two through 1024. Event
  is the index in the bundle. Options bits 0 through 3 enable kernel samples,
  sideband events, enable-on-exec and user-space branch stacks. Use kind 1, config 9 and zero Hz for
  tracking. Otherwise stack is 8 through 65408 in multiples of eight.
  Use `header(fd,buf)` once per perf file, `control(ring,1)` to start,
  `drain(ring,fd)` per wake, `control(ring,0)` to stop, then drain and
  `close(ring)`. Ring offsets 40, 48 and 56 hold u64 loss, sample count
  and peak pending bytes. The producer owns bytes until acquire of head.
  Release of tail follows successful output of each consumed batch.
  The Linux sampler distinguishes permission errors from `perf_event_open`
  from errors during setup. The native CLI recognizes the former by the
  address of `perf_denied` subtracted from the negative errno. `run` returns
  the plain negative errno.
* The separate runtime `observation(out,time,tid,kind,seq,words,count,data,len)`
  codec encodes one HIRSOBS8 event record. It returns
  the byte length in a 64 KiB output buffer or zero on a size error.
  The caller supplies a valid observation kind and matching payload.

## Integration coverage

The Linux archive test exercises single-thread CPU-clock capture. Installed
profiler qualification also requires run, attach, replay, rolling, report
and query on each target. Check multi-ring timestamp ordering, thread
discovery, PMU selection and precision, memory and flight observations,
debug and auxiliary images, source resolution and durable publication.

The [Exec helper](../hirsel-exec-helper/README.md) has its own startup
identity and supervision tests. The [native archive tests](../hirsel-native-tests/archive.hirsel)
exercise the pool opener and slab entry, including symbol visibility,
loader selection and import filtering.
