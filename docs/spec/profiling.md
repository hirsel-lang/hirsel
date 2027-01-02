# CPU profiling

Use `hirsel prof` to sample a running Hirsel program and attribute samples to definitions.
This chapter specifies the sampler, the profile file and the queries it supports.

The profiler is a program of its own, `toolchain/libexec/hirsel/prof` beside `hirsel`, and a
toolchain may come without it. `hirsel prof` then says "this toolchain does not include prof"
and how to add it. It starts only the program whose SHA-256 it was given when the profiler
was added, and calls any other one, or a missing one, "unavailable or invalid".
Use `hirsel prof exec` to profile an existing executable. Run `prof self-check`
directly on the profiler program.

The compiler always applies its optimizations.

## Native unwind information

The compiler describes the frame of every compiled function that keeps the standard frame:
`.eh_frame` records in x86-64 and AArch64 ELF executables, and `__TEXT,__eh_frame`
records in the arm64 macOS object it hands to the linker. Each record holds from the
first instruction to the last, including the prologue and every return. The process entry
marks its return address undefined, so an unwinder stops there. A routine with any other
frame shape has no record.

## DWARF and symbol resolution

The compiler extracts source-relative debug rows when it emits native code.
The link step resolves these rows to file, line and column, with the inlined
call chain and Hirsel definition path where available. In a kit that emits
detached ELF DWARF, the output directory contains the symbols. A GNU
build ID selects `.build-id/XX/REST.debug`, where `XX` is the first byte in
hex. With no GNU build ID, the file is `.hirsel-debug/DIGEST.debug`, where
`DIGEST` is the exact image byte digest. `hirsel prof` looks for that path
relative to the executable's directory, regardless of its working directory.
The detached ELF file also holds function names from the linked image,
including the statically linked runtime.
For images with embedded DWARF, symbols travel with the ELF executable.
On macOS, keep the UUID-matched `.dSYM`.

**Image identity per object format.** The rule above is written for ELF. A Mach-O
image (`aarch64-apple-darwin`) follows the same rule with the platform's
equivalents:

| | ELF | Mach-O |
|---|---|---|
| link identity | GNU build ID | `LC_UUID`, which the linker derives from the image's content |
| link detached file | `.build-id/XX/REST.debug` | `NAME.dSYM/Contents/Resources/DWARF/NAME`, a Mach-O file with a `__DWARF` segment and the same UUID, where `lldb` looks with no configuration |

The driver writes the Mach-O debug file itself, as it writes the ELF one, so no `dsymutil`
and no debug map are involved. In a `.hprof`, the `build_id` column and key hold the
GNU build ID of an ELF image or the `LC_UUID` of a Mach-O image, as lowercase hexadecimal;
the profile file's version does not change.

A resolver reports `full_dwarf` when the image embeds DWARF or the detached
file matches its image identity (GNU build ID, `LC_UUID`) or exact image digest. `symtab_only` provides
ELF function names when the image has a symbol table. `offsets_only` reports
the mapping and relative PC when neither source is available.

## Profile file

`prof run`, `prof attach` and `prof replay` take an output path with `--out`.
The default path is `profile.hprof`.

A `.hprof` is a self-contained, plain single-file binary archive framed in typed
little-endian sections with an 8-byte magic header (`HPROF\0\0\1`), binary archive
format version `8` (`FORMAT_VERSION` in `core/hosts/prof_image/hprof_format.hirsel`),
reserved flags (`0`), section count, framed sections (`u16` tag,
`u16` flags, `u64` byte length, payload), and a trailing IEEE CRC-32 checksum
covering the header and all sections. Readers accept only binary format version `8` and refuse
unknown magic, unsupported versions, unknown section tags, cyclic callsite
ancestry (`parent_id >= id`), trailing bytes and checksum mismatches. The binary
archive format version (`8`) is distinct from `run_meta` and query JSON
`quality.hprof_version` (`1`), which versions the metadata and query JSON contract. The
refusal of another version names both versions and asks for a new capture or
the hirsel that wrote the file. A raw task recording, a memory report, compiler
remarks and a saved build report of another version are refused by name too, and
so is a file of another kind. Pre-1.0
SQLite v9 profiles are retired with no reader or migration. A `cpu_sample`
row's `cpu` is null when the host does not report which CPU ran the sampled
thread. Source snippets and symbol names are recorded in the archive so it can
travel without the source tree, executable or debug files.

Hirsel frames use a logical package and source path. Instruction and inline
call-site lines take precedence. A DWARF row with line zero gives no source
location, even when it names a file. Without a statement line the profiler
uses the frame's own DWARF declaration or leaves the location unknown.

On Linux, `prof run` looks under the nearest enclosing directory with a regular
`hirsel.lock`, using the package directory if it finds none. For `run`, `exec` and
`attach`, an explicit `--source-root DIR` selects that directory alone. A file at
the exact path may supply an unverified line if the build has no digest. A shorter
path requires a matching digest. A changed file at the exact path is stale.

`--source-root FILE` selects a [debug bundle](../debug-bundle.md) from the same
compiler. Each snapshot and the final capture use the same copy. Only a source row
whose full path and SHA-256 match the image can supply a snippet, including for
packed dependencies and std. Conflicting build digests always leave the file stale.
Unavailable or stale sources leave the logical site in the profile. The profile
counts distinct missing lines as `source_sites_missing`.

`core/hosts/prof_image/hprof_format.hirsel` defines the typed sections and their
record layouts: `run_meta` (1), `mapping` (2), `thread` (3), `function` (4),
`frame` (5), `callsite` (6), `cpu_sample` (7), `source_snippet` (8),
`fn_cpu_summary` and `line_cpu_summary` (9), `codegen_remark` (10),
`peak_snapshot`, `peak_callsite`, `mem_alloc_agg` and `budget_scope_summary`
(11), `task`, `task_slice`, `causal_edge`, `host_stack_interval` and `io_op`
(12), and `stage_interval`, `entity_link`, `unit_state_slice`, `unit_time`,
`runtime_counter`, `runtime_gap`, `runtime_loss_footer` and `producer_event`
(13), the machine code of sampled functions (14) and, with [`--branches`](#branches),
`branch_jump` and `branch_run` (15).
`host_stack_interval` records when a task ran host code, so a
host-stack sample in `cpu_sample` names the task and source site that called it.
`io_op` records each I/O operation, its callback time and its wait time.

`run_meta` has the keys `hprof_version` (query/metadata schema version `1`, distinct from
the binary archive header version `8`), `capture_mode`, `target`, `cmdline`,
`build_id`, `image_digest`, `symbol_tier`, `clock`, `primary_event`,
`primary_unit`, `freq_hz`, `fallback_reason`, `start_ns`, `duration_ns`,
`samples_total`, `samples_lost`, `stacks_truncated`, `unwind_failed`,
`unresolved_samples`, `host_root_samples`, `hirsel_entry_samples`, `fiber_root_samples` and
`kernel_samples`. A capture with CPU sampling adds `cpu_scope_requested` and
`cpu_scope_achieved`. On Linux it also adds, for each sampled `EVENT`,
`cpu_period_sampled.EVENT`, `cpu_throttled.EVENT`, and either
`cpu_period_counted.EVENT` or, with the reason there is no count,
`cpu_period_uncounted.EVENT`. `cpu_period_estimated.EVENT` is 1 when the count is
an estimate. A Linux `prof exec` or `prof attach` of a Hirsel program adds
`compiler_remarks` = `missing` when the profile holds no compiler remarks.

Durable workflow and benchmark captures may also carry optional run-context
metadata in `run_meta` without adding a new binary section: `prof.revision`
(source revision), `prof.workload` (workload or benchmark row identifier),
`prof.config` (run configuration, settings or build profile), `prof.work_units`
(verified work count), `prof.work_unit_name` (unit label for per-work comparisons,
such as `requests` or `ops`), and optional compiler/kit, input/scenario,
replicate and build-report digest keys. Absent context keys remain absent rather
than defaulting to empty strings or zero.

Addresses, timestamps, run times and sample periods are stored as exact
unsigned 64-bit little-endian integers (`u64`) in nanoseconds or event units.
When emitted in JSON, unsigned values above `2^53` (`9007199254740992`) are
formatted as exact decimal strings so IEEE-754 parsers preserve precision.
An unresolved sample has no named function for its leaf frame.

A callsite identifies a frame in its caller chain. A self total counts the
event periods attributed to the leaf frame. An inclusive total counts each
sample's event period once per function on that chain, even when recursion
or inlining repeats the function. The function sample count uses that same
membership rule. Line summaries attribute self totals only.

Reports check a file before they use it and refuse one that fails:

- Each of sections 1 through 14 occurs once. Section 15 is optional and occurs at most once. A macOS snapshot, which states no `target`, has only
  sections 1 and 3 to 7, and of its sample counts only `samples_total` is compared.
- Rows are numbered from 1 in order, and each row that another names is there.
- The stated sample counts, writer totals and CPU summaries are those of the rows. So
  are the bytes of each memory peak and, in an exact replay, the number of allocations.
- Samples lie within the capture, and no span ends before it starts.
- The recorded figures add up to less than 2^62, so no report's sum can overflow.

Wakes, I/O operations, host-stack intervals, stages, links, unit states and runtime
counters have no second record of how many there were. A file that lost such a row
before its checksum was made is not detected.

## Linux sampling

### Existing executable

`hirsel prof exec BINARY --out FILE.hprof` starts the binary in the current
directory. Put the program's arguments after `--`. For example, to profile a
program with libraries and a Vulkan driver unpacked beside it, run

```sh
hirsel prof exec ./app --out app.hprof \
  --library-path "$PWD/local libs" \
  --vulkan-icd "$PWD/drivers/lvp_icd.json" \
  --library-path "$PWD/drivers/lib" -- --headless
```

On Linux, `hirsel prof exec` filters the caller's environment. If the program
or its host commands need shell variables such as `PATH` or `LogFile`, invoke
the profiler directly. Set `KIT` to the directory containing `hirsel`.

```sh
"$KIT/toolchain/libexec/hirsel/prof" exec ./app --out app.hprof -- arg
```

Each `--library-path DIR` adds one directory to `LD_LIBRARY_PATH`. Each
`--vulkan-icd FILE` adds one driver manifest to `VK_DRIVER_FILES`. The profiler
joins each list with colons in command-line order, even when the options are
interleaved. It sets these variables only for the executable and ignores the
caller's values. An omitted list leaves that variable unset.

Quote paths with spaces. Supply one nonempty path per option, without `:`
or `;`. Prefix a name beginning with `-` with `./`. These options require
native Linux execution and cannot be used with `--runner`, `prof run` or
`prof attach`.

### Run

`hirsel prof run PACKAGE` builds a package and forwards arguments after
`--` to the executable. Use `--out FILE.hprof` for the profile. The profiler
passes `--package-store DIR`, `--frozen`, `--entry DEFINITION`
and each `--grant KIND` to `hirsel build`. With `--frozen`, the build requires
a current lock, leaves it unchanged and fetches no packages.
The build passes `--no-remote-cache`: it reuses the disk caches but never waits
for a [remote cache](cli.md#remote-cache) before the program starts.
The native profiler accepts capture options (`--out`, `--tasks`, `--mem`, `--pmu`, `--branches`,
`--kernel`, `--debug`, `--json`, and `--set` for `host.prof.cpu_hz`,
`host.prof.stack_bytes`, `host.prof.mem_rate`, `host.prof.recorder_bytes` and
`host.prof.snapshot_after_ns`). The last two belong to a [rolling capture](#rolling-capture).
It refuses `--record` as an unknown option, and any other `--set` key (exit 2
with `unsupported profiling setting KEY=VALUE`).
The executable must run natively on the profiling host.

For a package that declares `HostExec`, pass `--grant Exec=host` to authorize
the build. For example, to profile a locked build, run

```sh
hirsel prof run PACKAGE --frozen --grant Exec=host --out FILE.hprof
```

With `prof run`, the executable gets the environment that [`hirsel run`](launch.md#child-environments) would
give it, plus [`HIRSEL_PROFILE_EVENTS`](#producer-events-and-slow-event-alarms), which the
profiler sets. The caller's variable of that name never reaches it.
The build gets only `HIRSEL_CACHE_DIR`, `XDG_CACHE_HOME` and `HOME`, which
select the user cache root. No variable's value is written to the profile or a report.

The guest inherits standard streams by default, and the command returns the
guest's exit code. `prof run --json` uses
[structured execution](cli.md#structured-execution): guest output goes to file
descriptors 3 and 4, and standard output carries one document whose `result` has
the `build` report and the `guest` exit code or signal. An unsuccessful guest
exit then gives command status 1, and an invalid request gives status 2. When
`--budget` or `--budget-file` is given, the command always returns only `0`, `1`,
`2` or `3` as described in [budget gates](#budget-gates), and reports the guest's
own exit code or signal in the report. The command writes the profile after the
guest exits.

The profiler opens perf events before releasing the child to exec.
Linux enables the events at exec.

### Sampling and unwinding

Sampling uses `CLOCK_MONOTONIC`, per-CPU mmap rings and a timestamp merge across CPUs. An
attached program has a ring per thread instead, and its records are imported in time order, so
a library one thread loads names the later samples of every thread. The
capture records kernel-reported losses. The observer binds [CPU frequency](../operator-settings.md#host-prof-cpu-hz) and [Linux stack bytes](../operator-settings.md#host-prof-stack-bytes) at capture start. Linux
refuses a rate above `/proc/sys/kernel/perf_event_max_sample_rate` before it builds
or starts the program, naming the setting and the ceiling.

The kernel throttles the sampler by stopping the event until the next timer
tick, and the time in between leaves no sample. It allows each event the
ceiling divided by its clock rate, rounded up, in samples per tick. So the default rate is
997 Hz only when the ceiling is at least 4000. Below that it is one below a
tenth of the ceiling, 99 Hz for a ceiling of 1000. A lower rate loses less, but
it does not avoid throttling. When the ceiling is no higher than the clock
rate, as with a ceiling of 1000 and a 1000 Hz clock, each tick allows one
sample, so every sample stops the event for the rest of its tick. At 99 Hz that
is about 5% of the time.

Linux captures save the ceiling and the resolution of `CLOCK_MONOTONIC_COARSE`
when available. The resolution gives the kernel tick interval. If the event was
throttled and the ceiling allows only one sample per tick, the report names the
minimum ceiling for two. For a 1000 Hz kernel this is 1001. Changing
`host.prof.cpu_hz` alone cannot raise that limit. Check [coverage](#coverage)
again on a host with a higher ceiling. Other causes of loss can still apply.

Beside each sampled event, the profiler opens the same event as a plain
counter, which throttling does not stop. On a machine with two types of core it
opens one counter for each type. A hardware event that follows a thread counts on one
type only, so an attach also opens a second sampling ring per thread and hardware event.

Counters and samplers use the same few hardware counters. If they do not all
fit, the kernel makes them take turns, and the samples would suffer. So before
it starts the program, the profiler asks the kernel which counters fit beside
all of the samplers and the kernel's own lockup detector. It adds them in the
order of the events and leaves the others out. Their events have no count, and
the reports say so. A counter that still took turns, because another program
used the hardware, has its count scaled up, and the reports call it an
estimate.

`cpu_period_sampled.EVENT` is the sum of the sampled periods, `cpu_period_counted.EVENT` is the counter's
total, and `cpu_throttled.EVENT` is how often the kernel throttled the sampler. For `cpu-clock`
without `--kernel`, the count is at most the user time of the exited program,
because that counter includes kernel time. [Coverage](#coverage) compares the totals.

`cpu_period_sampled.EVENT` must be the sum of that event's periods in the kernel's sample file, or at least
that sum when a rolling window has evicted samples. Any other total refuses the capture. A
hardware count below half the sampled total is not used as a count, and
`cpu_period_uncounted.EVENT` says so. A finished program must also have a valid exit code or signal,
and its image must be for the processor the capture names.

Full Linux captures choose power-of-two data pages per ring from the stack
copy size and frequency. Growth above 64 data pages accounts for all CPU
and event mappings, including their metadata pages, available memory and
the estimated perf locked-memory allowance. Attach reserves room for new
threads up to the descriptor limit. If a larger mapping cannot be funded,
the profiler tries smaller rings down to 64 pages before sampling, keeping
the same stacks, frequency and event selection. Rolling captures size their
rings the same way.

A burst can fill a small ring during the first millisecond on a CPU. Linux
wakes the profiler when any ring reaches its quarter-full watermark. The
profiler uses a 10 ms poll timeout while sampling. It drains
the rings into staging memory twice the size of each ring and holds the last
millisecond until every CPU has published. It requests a 0.1 ms time slice
so Linux 6.12 and later can schedule it promptly on busy CPUs.

When present, the `perf_buffers` JSON value in `run_meta` appears as an
object in summary quality. It reports the data bytes per ring, peak
simultaneous rings and mapped bytes, the highest pending byte count observed
at a drain, and `limited_by`: what kept the rings smaller than planned, or
null when they had their full size. A burst can fill a ring between observations. The `perf_loss`
section and `prof losses` (`perf` table) group kernel-reported lost records by ring CPU, and
`quality.perf_losses_by_cpu`, capture output, and `prof summary` report that per-CPU breakdown.
A migrating thread's ring has a null (`unknown`) CPU because the reporting CPU can differ from
the CPU that lost records. A ring may also carry metadata.
`samples_lost` remains the sum. A window shorter than the run, as `--duration` and
`--delay` make, counts the losses inside it. It is null if a loss may lie across an edge
of the window. When there is loss, `perf_loss_advice`
suggests a lower sampling rate and names any recorded limit on ring size.
Full-sized rings alone cannot tell why records were lost.

The default event is `cycles`. Without `--branches`, the profiler uses `cpu-clock` if the PMU lacks
hardware cycles and records the reason in `fallback_reason`. Each `--pmu`
event contributes its own samples. Each `cpu_sample` row stores one
event and one exact unsigned 64-bit (`u64`) period. CPU rollups and pprof
weights use that row's event and period. Instruction profiles use the
`instructions` event directly.

Linux sampling events default to user execution. Pass `--kernel` to
`prof run` or `prof attach` to include kernel execution. The host's
`perf_event_paranoid` setting or profiler capabilities such as
`CAP_PERFMON` determine access. `cpu_scope_requested` records what the
events were opened to count, `user_only` or `user_and_kernel`.
`cpu_scope_achieved` records the classes the samples turned out to hold:
`user_only`, `user_and_kernel`, `kernel_only` or `none`. When a capture
asked for kernel samples and has none, the summary warns with
`no_kernel_samples`.

A plain sample names the instruction that the processor had reached when the
interrupt arrived, not the one that was counted. This skid gives the samples of
functions that take turns quickly to the one that waits. Three functions of one
round each ran 61%, 23% and 16% of the instructions. The last one, which waits for
memory, got 93% to 95% of the `instructions` samples on an AMD Ryzen 9 5950X and 96% to 100%
on an Intel i9-13900. With 64 rounds a turn the Intel shares were right. The AMD ones were
still wrong with 512. The `note` of an event that does not count time therefore says that
the shares of functions that take turns quickly are uncertain, and the summary warns with
`uncertain_cpu_shares`.

`cycles` follow the time, so the function that waits is the right one to name. Removing it
saved 73% to 78% of the cycles on AMD, where it had 78% to 94% of the samples, and 96% to 97%
on Intel, where it had 94% to 100%. `cycles`, `ref-cycles`, `bus-cycles` and `cpu-clock` carry
no warning.

Every event is sampled at `precise_ip` 0, which `run_meta` records. Intel's PEBS corrects the
shares at level 3, to 11% to 23% for that function. But its registers are those after the
sampled instruction, so a sample of a `call`, `push`, `pop` or `ret` cannot be unwound, and
after a `ret` the return address is no longer in the captured stack. In a program that mostly
calls small functions 44% to 49% of the `instructions` samples lost their callers. AMD's core
events have no precise samples. Its separate `ibs_op` sampler names what waits to be
dispatched behind a slow load, and gave the same function 1% to 30% of the cycles.

The unwinder reads DWARF CFI (`.eh_frame`, `.debug_frame`) with gimli and
uses the captured stack and registers. The code of a native archive has its rows in
`.debug_frame`, which [FFI-3](foreign.md) describes. A Mach-O image's linker keeps an
`__eh_frame` FDE only where compact unwind cannot state the rules, so for
arm64 Mach-O images the unwinder also reads `__TEXT,__unwind_info`: a frame
encoding recovers the caller from the frame record at X29, a frameless
encoding from LR and its stack size, and a function without an encoding
falls back to frame pointers as missing CFI does. It leaves the sampled
instruction pointer intact and subtracts one byte once from caller return
addresses. x86-64 captures IP, SP and BP. AArch64 captures PC, LR, SP and
X29. Linux also samples R11 on x86-64 and X9 on AArch64 so CFI can recover
the caller while the interrupted frame probes its stack. The probe register
value applies only to the interrupted frame.

`stack_root` is `fiber`, `host`, `hirsel_entry`, `truncated`, `failed`, `kernel`,
`contradictory` or `unknown`. A host stack
can contain a Foreign or OS operation whose calling fiber is unreachable.
A task's own stack ends at the runtime routine that entered the task, with
the root `fiber` and the status `fiber_root`. The stack of a task that runs below its joiner continues
with the joiner's frames and ends where the first task on that stack does. The sample is the
running task's. The runtime calls a C function on another stack than
its caller's. In a program that `prof run` or `prof exec` started, it also copies up to 16
addresses from above the call to that stack, and the sample continues with those callers after
`enter_foreign`. The start of the caller's stack takes one of the 16, so a stack with more than 15
other addresses to copy leaves the sample `truncated`, with the 16 shown. A sample still ends at
`enter_foreign` if it was taken inside that function, or if it recorded too little of the stack to
hold all the copied addresses. A sample of any other program ends there too, and one of guest code
always ends at `enter_guest`. All of these end like a task's own stack, but they do not show the
[functions that made the call](#top-callers-and-callees) and count as incomplete.

On Linux x86-64 a large frame can put the program entry beyond the bytes copied
by perf. The kernel's frame-pointer chain can still reach it. A `hirsel_entry`
root records a complete Hirsel stack through the generated startup function.
The reader checks the executable's entry jump and prefix, the startup unwind
range and initial undefined return address, and the direct call to the unwound
callee at the end of a null-terminated chain. This case has status `ok` and
counts toward `hirsel_entry_samples`. Earlier libc startup frames are outside
that boundary and `host_root_samples` excludes these samples.

`unwind_status` is `ok`, `fiber_root`, `truncated_stack`, `missing_cfi`,
`unknown_mapping`, `eval_error` or `not_attempted`. An undefined return address ends the
walk. On Mach-O, a step out of the main image's `LC_MAIN` entry function to
an address with no image file ends the walk with a `host` root and `ok`:
dyld calls the entry from the shared cache, which has no file to unwind.
Missing CFI may permit frame-pointer recovery, but the sample retains
`missing_cfi` and a `failed` root. An x86-64 ELF `.iplt` jump through an
IFUNC relocation leaves the return address at RSP. The unwinder uses that
rule for the jump instruction and names it after the resolver when its
symbol is available. On x86-64 ELF, CFI can still name the saved RBP slot
at CFA−16 after `pop rbp` has moved that slot below the sampled stack copy.
At a sampled return or direct jump immediately after the pop, the unwinder
checks the instruction bytes and the CFI transition and recovers RBP from
the sampled register. The return address still comes from CFI. Expression
rules for the return address or frame pointer and CFA rules that require
uncaptured registers produce `eval_error` with a `failed` root.
Rules for other registers do not affect the walk, except that AArch64's
`RA_SIGN_STATE` must be the literal zero the native backend emits (an unsigned return
address).

Linux also records the user frame-pointer callchain at the sample interrupt.
As DWARF restores each frame pointer from the stack copy, the importer checks
its saved pointer and return address against the frame record and the perf
callchain. If the stack copy ends, the importer can follow the remaining
return addresses where CFI places both saved words in the frame record.
Reaching the end of the callchain before a CFI root leaves the stack truncated.

The runtime calls a program through runtime entries, short pieces of code that stand inside the
function they lead to. One starts the program and each task, and one leads to each callback that a
program hands the runtime. The importer finds them in an ELF image by the instructions the compiler
opens and closes them with and by what stands before them. It needs no symbols or debug information
for that. On AArch64 the unwind tables describe the function around an entry and not the entry, so
the importer steps it by its fixed frame.

An entry keeps no frame record. If the stack copy ends below one, the callchain lacks the runtime
function that called it, such as `run_body` or `binding_invoke`, and goes on with that function's
caller. The stack then has a frame named `[missing runtime frame]` in that place. It stands for one
runtime function that the capture can't name, never for a function of the program. The frames above
it are held to the same rules as before it, and only a stack that reaches its normal end is
complete. A stack can have several gaps, one for each entry. If the callchain ends at the entry or
goes on in no known image, the stack is truncated there, without a gap.

Two kinds of stack stay truncated if the copy ends too early:

- A callback stack that goes on through a runtime function without a frame record, such as
  `task_tables_io`. The callchain also lacks that function's caller, which can be the program's.
- A stack of the program's own start if the function missing from the callchain is `enter_root`, the
  last one. Nothing is listed after it.

A larger `host.prof.stack_bytes` can help when the stack copy runs out. Truncation alone does
not tell how many bytes the profiler copied or whether a larger copy would reach the root.

Each `cpu_sample` row has a `class` and the `evidence` that decided it. The
processor mode perf recorded decides first (`perf_mode`). Without a recorded mode,
the sampled address decides (`address`): an address in a mapping is user, and
one in the kernel range outside every mapping is kernel. A sample that neither
settles, or that ran in a guest, is `unknown`.

A user-only event stops counting in the kernel, but the interrupt that
reports its overflow can arrive after the processor has entered the kernel.
Perf then records kernel mode and a kernel address for a period that counted
user execution. That skid, and any other sample whose mode, address and
requested scope disagree, is `contradictory`. Its period was spent, but its
address does not say where. A higher `precise_ip` narrows skid. It
does not rule it out, and many hosts grant only 0.

A kernel sample has a kernel leaf above the user stack that entered the
kernel, unwound from the saved user registers. When perf saved none, or they
point outside every mapping, the kernel leaf stands alone with `unwind_status =
'not_attempted'`. It contributes to `kernel_samples` without contributing to
unknown user mappings or unwind failures. Hotspots show `[kernel] SYMBOL` when
the current boot's `/proc/kallsyms` can resolve the address and `[kernel]`
otherwise. A contradictory sample has a single `[contradictory]` leaf, and is
in neither `kernel_samples` nor any hotspot. Every sample keeps its original
event and period.

`symbol_tier` is `full_dwarf` for matched detached or embedded DWARF,
`symtab_only` for ELF symbols, or `offsets_only` if only mapping-relative
addresses are available. A function's `module_kind` is `hirsel`, `runtime`,
`foreign`, `kernel` or `unknown`.
If the linked image contains native DWARF, the detached debug file preserves
its inline frames alongside Hirsel's generated source positions.
On Linux, the profiler uses a shared library's build ID to find debug data
under `/usr/lib/debug/.build-id`. It also looks for its GNU debuglink file
next to the library, under its `.debug` directory, or under the mirrored
directory in `/usr/lib/debug`. The build ID or debuglink CRC must match.

### Attach

`hirsel prof attach` samples a running process without stopping it.
Linux checks access to the process separately from permission to sample CPU events.
If ptrace restrictions prevent reading the target, launch it with
`hirsel prof exec BINARY --out FILE.hprof` or `hirsel prof run PACKAGE`.

Sampling ends after `--duration`, at process exit or, on Linux, on Ctrl+C. macOS refuses
`prof attach` unless the profiler has the `com.apple.security.cs.debugger`
entitlement or the target has `com.apple.security.get-task-allow`. For an
executable without embedded DWARF, `--debug` selects a detached native debug
file, a [debug bundle](../debug-bundle.md) with a `native-dwarf` section, or a
directory containing native debug
files. A directory can contain a `.build-id` tree or files named for the
image's build ID or digest. Attach checks the selected file against the
[image identity](#dwarf-and-symbol-resolution). A bundle file can travel
without the directory.

If the program ends before `--duration`, the capture holds the samples taken until
then and the command succeeds. On macOS a program that ends before its first sample
leaves no capture, and the command says so and exits 2.

On macOS the commands that read a profile open only files under the folder that they run
in, named by a relative path without `..`. The same restriction applies when running the
standalone reader directly, including on Linux.

Compiler remarks are only in the detached debug file, so a `full_dwarf` program can
lack them. Without `--debug`, a Linux attach looks for that file beside the running
executable, where `hirsel build` puts it, and uses it only if it matches the image
identity. If a `prof exec` or `prof attach` capture of a Hirsel program still has no
remarks, the report says `compiler_remarks=missing` and how to get them: rerun with
`hirsel prof run`, or build with `hirsel build --report-frames`, which writes the file
without changing the program, and pass that build's output directory to `--debug`.

The profiler enables mapping, command and task records before it
reads the target's thread list or mappings. It snapshots the vDSO build ID
and enables CPU sampling after recording the initial mappings.
The profiler opens per-CPU events until the CPU count times the target's
thread count plus one reaches 1000, when it uses one set of events per thread
that follows the thread across CPUs.

With per-CPU events, Linux counts a thread's sampling period on each CPU
separately. A thread that runs briefly and moves between CPUs can leave fewer
samples than its CPU time suggests, or none.

### Rolling capture

A rolling capture keeps recent CPU stacks in a bounded window and saves that window once a
second while the program runs. Start one on x86-64 Linux with `prof run` or `prof exec`:

```sh
hirsel prof run PACKAGE --tasks --set host.prof.recorder_bytes=67108864 \
    --set host.prof.cpu_hz=199 --out FILE.hprof
hirsel prof exec ./APP --tasks --debug APP.debug --set host.prof.recorder_bytes=67108864 \
    --set host.prof.cpu_hz=199 --out FILE.hprof
```

`host.prof.recorder_bytes` selects rolling capture and must be at least 1048576. It needs
`--tasks`, so `prof exec` needs a program built with `--runtime @prof-tasks`. Rolling capture
refuses `--mem`, `--pmu`, `--branches`, `--kernel`, `--count`, `--delay`, `--duration` and `prof attach`.
`--debug` names functions as in any other capture, so a stripped program keeps its names.

Without `--set host.prof.cpu_hz=HZ` a rolling capture takes no CPU samples, and it refuses
`host.prof.stack_bytes`. With it, half of the recorder's bytes hold the CPU window, so the
setting must be at least 2097151. The window holds the `cpu-clock` samples and
the thread and mapping records that they need. When it is full, new samples replace the
oldest. A program with too many threads and mappings for it ends the capture with
`host.prof.recorder_bytes cannot hold the program's thread and map records`.

The setting does not bound the kernel's sampling rings or the task recording. The recording is
the [same 100 MiB file](#rolling-evidence) as in any other `--tasks` capture.

The first save is `FILE.hprof.1`, the next `FILE.hprof.2` and so on. `--snapshot-ms` changes the
interval, and SIGUSR1 to the profiler saves one at once. These hold the CPU window and
the [producer events](#producer-events-and-slow-event-alarms), with
`runtime_trace_complete=0` because the task recording is read only after the program ends.
`FILE.hprof` is written then, with the last CPU window and the whole task recording.
`hirsel prof snapshot FILE.hprof.1` prints one save as JSON, and the usual queries read each file.
`prof top` withholds its ranking once samples were replaced, because the window cannot rank
functions for the whole run. `prof export --format folded` gives the window's stacks.

`host.prof.snapshot_after_ns` is accepted with `host.prof.recorder_bytes` and kept in the
profile, but it saves nothing: the task runtime does not watch open requests. The profiler
says so on stderr when the program ends.

After each rolling profile, a line on stderr gives `snapshot_trigger`, `snapshot_ns`,
`trigger_request`, `retained_first_ns`, `retained_last_ns`, the attempted
runtime events and their disjoint fates (`runtime_events_retained`,
`runtime_events_evicted`, `runtime_events_dropped`,
`runtime_events_omitted`), `runtime_workers_active`,
`runtime_workers_pooled`, `trigger_tracking_gaps` and `verdict`. It uses
the names in `quality`. A null value is unavailable. `prof losses` reports
what the retained history cannot support.

### Producer events and slow-event alarms

A native UI host or a local tool can report timed operations to a Linux
capture. `prof run` and `prof exec`, including rolling mode, each open a private
Unix stream socket in a mode-0700 directory, with or without `--tasks`. They set
`HIRSEL_PROFILE_EVENTS` in the environment of the program they start to its path,
which is relative to the directory that the program starts in. A Hirsel program
reads it through an `Env` grant that names `HIRSEL_PROFILE_EVENTS`. The client runs with the operator's own
authority. No network listener, application grant, UI library or runtime
marker is required. Treat other clients with access to that account as
trusted reporters. The target PID identifies the observed process. It
does not authenticate the reporter or prove a causal link. Each event
keeps `reporter_pid`, the process that opened the connection, which the
kernel names. Everything else in an event is the reporter's claim. Only an
event whose `reporter_pid` is the observed process joins that process's
tasks. The report names the process that sent any other event.

`reporter_pid` names who connected, not who wrote each line. A process that
is handed an open connection reports as the one that opened it. The kernel
can reuse a process ID, so once a reporter has ended, the same number can
belong to another process. The observed process keeps its ID for the whole
recording. An event whose reporter has no visible process ID has a null
`reporter_pid` and joins no task.

The socket exists only on Linux. The macOS profiler takes no producer events.

Use a separate producer worker with a bounded queue and nonblocking
enqueue from rendering. Count enqueue failures locally. The observer
cannot count messages it never received. Serialize one request per line,
UTF-8 JSON, at most 2048 bytes including LF. Read one line in response
per request. Use exact unsigned JSON integers on the socket. Each
connection starts with `{"op":"hello","version":1}`. The observer returns
`ok`, `version`, `session` (random 128-bit hexadecimal string), `pid`,
`source` (connection lifetime), `rolling`, `clock`, `start_ns` (capture
origin) and `now_ns`. The `clock` is `CLOCK_MONOTONIC`, and all times are
absolute nanoseconds in it.
Refuse alignment if the recorder cannot read the same clock. A callback
arrival or a different clock's zero point cannot supply a missing time.

All other requests carry `op`, `session`, `pid`, `source`, `window` and
`sequence`. The last two are u64. Give every new window lifetime a fresh
number even when the OS reuses its handle. Use zero for a windowless
stream. Begin sequences increase strictly within the window. An end or
callback repeats its begin's identity. A reconnect always gets a new
source. A successful write returns `{"ok":true}`. A refusal returns
`{"ok":false,"error":"..."}`. Oversized lines and connections over capacity
can be closed. An unanswered request has unknown delivery. Whole lines that
arrived before a sender closed or the program ended are still taken. Every
other line that arrived counts as rejected: one cut short, one too long and
any after it, and those on a connection over capacity.

| Operation | Additional fields |
| --- | --- |
| `begin` | `kind` is `frame`, `input`, `layout`, `paint`, `gpu`, `work` or `wait`. Supply `start_ns`, `tid` and `thread_start_ns`. Optional fields are `correlation`, paired `unit_id` and `runtime_id`, boolean `clipped`, frame `expected_ns` and, outside rolling mode, `threshold_ns`. |
| `end` | `end_ns` records application completion. A frame can also carry `submitted_ns`, the time of actual submission on the reported thread. |
| `present` | After submission send `callback_ns` and `presentation`. Use `presented` with a positive `presented_ns` between submission and callback, `missing` for a callback without a usable timestamp, or `unavailable` for an explicit lack of presentation evidence. |

The producer's `thread_start_ns` is the thread's birth in this clock or a
conservative first observation of this lifetime. Keep it constant for the
lifetime. No observation applies backward beyond it. Use a new lifetime
for a recycled thread number. A frame starts pending. An open end with
no submission is still in progress. A submitted frame stays pending until
a callback. Ending without a submission leaves presentation unavailable.
`expected_ns` is an explicit target, independent of actual display.
`clipped` declares incomplete producer timing. Neither overlap nor a
nominal refresh interval establishes a missed presentation or its cause.

A positive `threshold_ns` sets an alarm for the event. When its `end` shows
that it lasted at least that long, the profiler requests an incident
snapshot, and collection goes on. The check runs only at the `end`, so an
event that never ends raises no alarm. The time from the end to a
presentation callback does not count. A window can have one event with an
alarm open at a time. Rolling mode has no alarms, and a `begin` with
`threshold_ns` is refused there.

A snapshot is a profile of everything recorded up to its time. The first is
`FILE.hprof.1`, the next `FILE.hprof.2` and so on, and `FILE.hprof` itself is
written at the end. Nothing deletes them or limits their number. Alarms that
arrive while a snapshot is being written get theirs afterwards.

There are at most 16 simultaneous clients and 128 window lifetimes per
connection. The observer keeps at most 1024 recent events. It drops the
oldest one without an open alarm first, and refuses a new `begin` if every
event has one.

Here is a minimal producer for a worker in the observed host.
The sleep stands in for an operation. In a UI, enqueue the begin before
starting the work and send updates from the producer worker. The render
thread never waits for a socket or disk write.

```sh
python3 - <<'PY'
import json, os, socket, threading, time

with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
    sock.settimeout(1)
    sock.connect(os.environ["HIRSEL_PROFILE_EVENTS"])
    with sock.makefile("rb") as reader:
        def send(**request):
            sock.sendall(json.dumps(request).encode() + b"\n")
            reply = json.loads(reader.readline(2048))
            if not reply["ok"]:
                raise RuntimeError(reply["error"])
            return reply

        h = send(op="hello", version=1)
        if h["pid"] != os.getpid() or h["clock"] != "CLOCK_MONOTONIC":
            raise RuntimeError("unmatched process or clock")
        key = dict(session=h["session"], pid=h["pid"], source=h["source"],
                   window=1, sequence=1)
        now = time.monotonic_ns
        first = now()
        watch = {} if h["rolling"] else dict(threshold_ns=50_000_000)
        send(**key, op="begin", kind="work", start_ns=first,
             tid=threading.get_native_id(), thread_start_ns=first, **watch)
        time.sleep(0.080)
        send(**key, op="end", end_ns=now())
PY
```

### Find one resident build in a CPU capture

Start with a package build and note the resident PID printed on standard
error. Replace `417` below with that number. Keep both terminals in the
same directory.

```sh
HIRSEL_RESIDENT_TRACE=1 hirsel build . --metrics warm.json -o program
hirsel prof attach 417 --duration 30 --out resident-417.hprof
```

During the capture, edit the source and run `hirsel build . --metrics edit.json -o program`
in the other terminal. After capture, run `hirsel prof builds edit.json`.
Use its `prof timeline` and `prof top` commands with a capture of that same
process on the same host and boot. Check that the timeline's clock matches
and that `coverage.capture_start_ns` and `coverage.capture_end_ns` cover the
entire call. The timeline echoes the requested bounds even if some of the
call fell outside the capture. If the resident changed or the capture
missed the call, capture again.

The `resident_call` row of `resident_request` can include a `window` with
the resident PID, clock and decimal strings `start_ns` and `end_ns`.
They bracket the compiler call on `CLOCK_MONOTONIC` on Linux or `CLOCK_UPTIME_RAW`
on macOS. This half-open range measures elapsed time, excluding planning,
setup and output delivery. CPU samples from the process can include other
threads and miss short calls. A zero-duration call, a direct build or a
report without these bounds gives no profile commands.

### Offline timeline

```text
hirsel prof timeline FILE.hprof
hirsel prof timeline FILE.hprof --start-ns LO --end-ns HI --limit 512 --json
hirsel prof view FILE.hprof.1 -o slow-event.html
```

`hirsel prof timeline FILE.hprof` emits the plain version-3 timeline JSON
object (`{"version":3,...}`). Passing `--json` wraps that same object in an
`{"exit_class":"ok","result":...}` envelope. `hirsel prof view` embeds a
version-3 timeline with caller selectors in the self-contained offline HTML
report. Open the local HTML directly, or drag either the plain timeline
object or the `--json` envelope onto
[hirsel.ai/profiler/](https://hirsel.ai/profiler/); the viewer handles both
locally without uploading the file.

The [Linux profiler gate](../../tools/tests/prof-gate/README.md) checks
timeline output and HTML generation, and its Mac check runs every command there. To inspect a slow event in a browser,
open the HTML and compare it with the JSON from the same selection.

Drag across the ruler or Shift-drag a track to select a range. The drawer
shows the absolute `[start, end)` in nanoseconds on the capture clock.
Copy the self or inclusive `prof top` command and replace `capture.hprof`
with the matching profile. The commands use the primary event by default.
When the selection names sampled events, choose one to add `--event`.
A `#range=9007199254740993..9007199254740995` link on an offline report
selects those exact bounds, including the first nanosecond and excluding the last.

Open **Find direct callers or annotate** in the range drawer. Filter the
displayed primary-event frames by function or package, then select a function.
A linked name under **Leaf observations** opens the same two commands. Both use
the exact function and half-open range. Replace `capture.hprof` with the matching
profile. The event picker for `prof top` leaves both commands unchanged.

- `prof callers` uses the primary event and `--depth 1`. Inspect
  [`direct_sites`](#top-callers-and-callees) for the sampled positions.
- [`prof annotate`](#annotate) groups leaf samples by source line and event.
  A function seen only as a caller can have no leaf samples. The range excludes
  allocation totals and machine code.

The HTML report can include qualified package and function names for these
frames. It checks each selector against every recorded function name, instance
label and definition path, including those outside the displayed window.
Only the organization in a qualified selector can contain dots, as in
`hirsel.ai/source@1/syntax/expr_row`. Each part of the organization starts with
an ASCII letter, digit or underscore. Later characters can also be hyphens.
Leading, trailing and repeated dots are invalid. The selector limit is 192
ASCII bytes. Ambiguous selectors, missing names and unsupported spellings have
no action. Two functions with the same short label can still be
chosen by their distinct qualified paths. The inline and physical labels describe
the displayed frames. The plain timeline JSON omits these selector checks and
paths, so opening a JSON file cannot enable these two commands.

To [compare two ranges](#diff), select a range in the base report and
expand **Compare two ranges**. Copy the base range. In the head report,
select the corresponding work, expand the same section and paste the
base range into the field. Copy the self or inclusive command. Replace
`base.hprof` with the file behind the pasted range and `head.hprof` with
the file behind the current selection. Each interval keeps its own absolute
timestamps. The two captures must use the same clock kind.

The event choice for `prof top` applies only to that command. `prof diff`
uses the primary event and checks capture compatibility and coverage on
both sides. A copied command can still produce a refusal or a withheld
ranking. Changing the selection clears the pasted range.

The drawer counts each displayed observation once across all events. The
most frequent leaf may differ from the one with the greatest cost.
`prof top` weights retained samples of one event by their recorded periods
and can withhold a ranking when the evidence is insufficient. Omission
and clipping totals describe the exported window. They cannot tell you
how many omitted samples fell inside a smaller range.

Each task's `start_line` is the program line that started it, or null when it is not known.

`prof timeline`, `prof view`, [`prof top`, `prof callers` and `prof callees`](#top-callers-and-callees)
and [`prof annotate`](#annotate) accept the same half-open range.
An alarm's snapshot holds the slow event like any other.
An interval is selected when any of it lies in the range: it starts before
the range ends and ends after the range starts. One that ends exactly where
the range starts, or starts exactly where the range ends, is left out. An
interval of no length counts as an instant. An instant, such as a sample, is
selected at the range's start and left out at its end. A gap covers the last
instant it names, and a writer the instant it was last observed, so each is
still selected when the range starts there. A row without an end is selected
in every range that ends after its start. A producer event without one is
selected only up to the last time its producer was observed. A callback, or a
presentation still pending when the producer was last observed, extends a
producer event to that time.
Intervals crossing an edge retain their original bounds. All
integers except the version are decimal strings, missing values are null
and `clipped` lists out-of-range fields plus `producer` when reported.
The default cap is 1024 rows per track, configurable from 1 to 4096.
Stacks are leaf first, up to 64 frames. Either limit can set `coverage.truncated`
and add `selection_truncated` to `coverage.warnings`.

- `coverage.omitted_rows` counts matching rows left out of each track.
  When `omitted_rows.samples` is `"0"`, every recorded sample in the window
  is present, even if another track reached its limit. Narrow the window or
  increase `--limit` to see more rows.
- `coverage.display_clipped_stacks` counts the returned samples whose
  `stack_clipped` is true. Each has more recorded callers beyond the
  `stack_frame_limit` of 64. A stack of exactly 64 frames is complete for
  display. Increasing the row limit leaves this depth unchanged.
- `sample.event` names one of `cycles`, `instructions`, `cache-references`,
  `cache-misses`, `branches`, `branch-misses`, `bus-cycles`, `ref-cycles` or
  `cpu-clock`. Other names become null. `sample.period` gives the raw recorded
  period as a decimal string. Older version-3 reports may omit both fields.
- `sample.leaf_attributable` is true when the sample is classified as user
  or kernel execution and the timeline can name `stack[0]` after redaction.
  A partial stack can still identify its leaf. Check `status` and the
  capture-wide `coverage.stacks_truncated` for truncation during unwinding.

For example, count the named leaves in the returned samples alongside the
two limits, then inspect the same window in the offline viewer.

```sh
hirsel prof timeline FILE.hprof --limit 1024 | jq '{
  shown: (.samples | length),
  omitted: .coverage.omitted_rows.samples,
  clipped: .coverage.display_clipped_stacks,
  named: ([.samples[] | select(.leaf_attributable)] | length)
}'
hirsel prof view FILE.hprof --limit 1024 -o timeline.html
```

Compare the per-worker retained bounds and `coverage` before drawing
conclusions. A runtime writer's registration
and an OS thread observed by sampling have distinct worker IDs even with
the same TID. Writer bounds begin at the first retained event, possibly
unknown. An active writer or unfinished task has a null end. A slice's
`pool_index` is local to the scheduler. A producer task link names an
explicit scheduler and runtime ID and is labeled `producer`. The query
resolves only an observed compatible lifetime, and only for an event that
the observed process sent itself. A wait's `on_task_id`
requires a witnessed wake without a boundary. No task, sample or worker
is linked to an event by temporal proximity. Correlation values belong
to the producer. Unrelated producers can reuse them.

The selection includes task lifetimes, slices, waits, I/O operations
(`io`), host-stack intervals (`host_stacks`), located gaps, sample stacks
and coverage counters. An I/O row carries its task, numeric site and
operation, its outcome's `written` word as `bytes`, error tag and code, status,
pending and callback time. It excludes command lines, source, paths, raw PCs, window
titles, input payloads and thread names. Symbols
outside the short identifier vocabulary become frame IDs. The full
profile can contain sensitive source and command information. Share the
selection only after reviewing its identifiers and symbols.

## Memory and budgets

A bare `--mem` selects sampled mode. `--mem=sampled` samples
backing allocations with a geometric byte interval whose mean is the
[memory sampling rate](../operator-settings.md#host-prof-mem-rate), 512 KiB by
default. Set it with `--set host.prof.mem_rate=BYTES`. An allocation of `n > 0`
bytes is included with probability `1 - (1 - 1/rate)^n`, and `run_meta`
records the rate as `host.prof.mem_rate`. The estimate weights its count and
bytes by the inverse of that probability, and its freed count and lifetimes
likewise. `--mem=exact` records every backing lifetime at rate one.

On Linux the launcher gives the target a shared heap file and the requested
rate. The first two 64-bit words hold the seed and the published byte offset.
An offset of zero tells the reader to use the descriptor's file position.
Each 40-byte record holds a timestamp, address, size, class and value. For
rates above one, the first record is class 272 with address 1, size equal to
the rate and value 0. The target draws a geometric byte interval before
walking callers. It records only selected allocations, their callers,
matching frees and release frames. The importer weights each selected
allocation once. Without class 272 the importer samples a complete stream.
Rate one keeps every allocation in either mode.

On Linux x86-64, ordinary empty-shell executables use the same byte sampling
rule when launched with `prof exec`. The launcher puts `HIRSEL_PROF_ALLOC_FD=198`
and `HIRSEL_PROF_ALLOC_RATE=BYTES` first in the target environment, in that order.
The native heap reads the seed from the file and writes one record per selected
allocation with a text-relative caller, then one per matching free. Zero-byte
allocations are always included and leave the byte interval unchanged. This
metric version 1 stream uses the file position and has no process totals or
residency observations.

The runtime publishes a complete allocation and its callers together after
writing them to shared memory. A live cut records the published offset and
reads only that prefix, even as the file grows. A signal can interrupt an
unpublished record. Earlier publications survive termination without a
final flush. Where the target cannot map the stream it writes to the
descriptor directly. Measure CPU and elapsed time separately when allocation
instrumentation would affect the workload.

The diagnostic runtime uses metric version 2. `charged_bytes` counts MEM-19 reservations
from the root, including bounds, tasks, grants and startup. `retained_bytes`
counts live backing requests. `slack_bytes` counts unassigned region chunk
tails. The metrics have separate snapshots because their peaks can occur
at different times. Bytes that cannot be assigned to an allocation site,
including root reservations, appear under an unattributed callsite.

Before any runtime credit increases a payer's available balance, the
observer samples the balance. It also samples at scope exit. This captures
the peak after inline debits without emitting `observe_charge`. Attribution
of those debits is at refill or scope granularity. An elided bound shares
the Capacity raise with other operations. Such raises can appear as
`capacity_unattributed`, with a raise stack and null parent and limit.

The capture keeps a budget row for the root and for every bound the observer
saw open, however little of its limit it used, and marks each one that refused
an admission. Reports list refused scopes first, then those that came closest
to their limit, up to `--limit`. A still-open scope has a null exit timestamp.

On Linux x86-64, `prof run --mem` selects a diagnostic runtime. Its final
class 266 and 267 records give process-wide allocation, free and release
worklist totals, including activity omitted by sampling. Intentional
omissions do not count as `mem_records_lost`. The importer checks exact
release traces against those totals only when every lifetime was recorded.
For a target-sampled stream it uses the process totals when available.

At rate one, `prof peak-mem` gives the live bytes of each source position
at the peak and at the end. Exact mode refuses any other rate and sets
`callsites_exact` when no record was lost and the capture covers the
whole run. With class 272, `mem_target_sampled`, `live_bytes_estimated`
and `peak_live_bytes_estimated` are 1. Live and peak bytes sum the
inverse-probability estimates of retained allocations. The estimated peak
can occur at a different time from the actual peak. Counts in the sampled
lifetime stream describe observed blocks. `mem_process_allocations` and
`mem_process_frees` give the totals when the footer is present.

A position is the innermost frame that has a file and line. Storage that a
list, map or text operation allocates counts at the line that called it. An
allocation the runtime makes for itself has no position. `peak_live_bytes` and
`live_bytes` give the maximum and final live payload. When the maximum is
reached more than once, the peak is the first time. At rate one the
allocation rows sum to `mem_stacks`,
`mem_allocated_bytes` and `mem_frees`. Freed bytes plus live bytes equal
allocated bytes. `mem_attributed_ppm` is the share of allocated bytes with
at least one resolved function, in parts per million. It is absent for
zero traffic. Return addresses name a function only with the address the program
was loaded at. CPU samples carry it. Without them the profiler reads it before
the program's first instruction, except when an emulator runs the program or the
system refuses. If no allocated byte has a function,
`warnings` has `unnamed_allocation_sites`. Stack truncations and unavailable walks are separate counters.

In `prof peak-mem FILE.hprof --json`, `copy_trails` ranks backing allocations
made under compiler-generated copy helpers. It examines up to 64 recorded
frames from each allocation site toward its callers. Its `groups` table combines allocation
kinds and callsites with the same visible chain of `{copy:TYPE}` labels and the
same nearest enclosing Hirsel source line. Labels run from outermost to innermost.
Each allocation contributes once, including when one helper calls another.
Grouping and totals precede `--limit`. The largest contributing allocation row
gives a callsite ID, kind and estimated bytes to look up in `allocations`.

`estimated_helper_bytes` includes every group and `estimated_all_bytes` covers
every allocation row. Sampling weights apply to estimates, frees and the mean
lifetime of freed blocks. The mean is null if no free was recorded.
`live_at_peak_bytes` adds matching rows of the process's retained peak once per
callsite across all kinds. Null means no matching row. Missing callers stay
null. Lost or unmatched records withhold the ranking. An empty table on a
complete capture means no copy helper was visible in the frames examined.

The same helper label can name distinct types. No allocation stack establishes
payload identity, bytes copied or which copies were avoidable. For a caller
lead, pass a label to `hirsel prof callers CPU.hprof '{copy:Body}'` on a CPU
capture of the same image. Caller samples cannot apportion the allocated bytes.

The observer reads the runtime's root charge high water, records region
tail changes and tracks explicit bounds. Budget rows give the observed
limit, peak and refusal status. `budget_refusals` counts failed admissions,
with the requested and available bytes of the last one. Inline operations
without a runtime admission have no individual observation.
`release_worklist_pushes` includes the root of each drain. A suspension
pushes a child. Each live frame requests 48 bytes. Native drops that
resume through dead child slots or private rows use no heap frames.
Graph depth therefore does not predict the peak.
A snapshot taken during a drain can have live frames. A finished drain
has none. `mem_complete` indicates receipt of the final totals,
`mem_records_lost` counts missing lifetime records and `mem_state_lost`
counts missed insertions in the bounded residency index.

The runtime samples on allocation or free after ten milliseconds, at
allocation and before release of payloads of at least 256 KiB, and at
teardown. Linux `mincore` measures the overlap of live payloads with
resident pages. The index tracks up to 65,536 blocks. A failed read or
lost index entry leaves that sample's resident bytes unavailable.
`peak_resident_bytes` is the highest successful payload sample.
`prof peak-mem` pairs the peak and last successful process RSS reads
from `/proc/self/statm` with contemporaneous payload snapshots.
`process_max_rss_bytes` is the separate process high water reported by
`getrusage`. These peaks need not coincide. No difference between them
measures allocator overhead. With no successful reads the corresponding
`resident_status` or `rss_status` is `unavailable`.

Allocation-only executables, including those the standalone profiler captures
without the diagnostic runtime, report metric version 1 and name the
unavailable metrics in `mem_absent_metrics`. Their budget table is null.

`hirsel prof attach` refuses memory sampling. Retained bytes can only be attributed to
allocations that were sampled when they were made, so an attached capture
would miss everything the process allocated before it.

### Budget gates

`hirsel prof` enforces machine-checked allocation, memory and hidden-copy
budgets as a CI gate:

```sh
hirsel prof run PACKAGE --budget RULE [--budget RULE ...] [--budget-file FILE.hdata] [--json] [-- ARGS...]
hirsel prof exec BINARY --budget RULE [--budget RULE ...] [--budget-file FILE.hdata] [--json] [-- ARGS...]
hirsel prof budget FILE.hprof|BINARY --budget RULE [--budget RULE ...] [--budget-file FILE.hdata] [--json]
```

Each rule has the form `[scope=DEF_GLOB:]METRIC=MAX`. `=` means "at most" (no
`<=` form, because `<` is a shell redirect). Byte limits accept 1024-based `K`,
`M` and `G` suffixes; numeric overflow is an invalid rule. `DEF_GLOB` matches
definition paths as `prof top` prints them, splitting the rule at its last `:`.
A scope glob that matches no function is an invalid rule (exit `2`), so a typo
cannot pass silently.

`--budget-file` reads a `prof_budget_v1.BudgetFile` `.hdata` document:

```hdata
prof_budget_v1.BudgetFile(
    rules: [
        "scope=pkg@1/mod/hot_*:allocs=0",
        "avoidable-copies=0",
    ],
)
```

Supported metrics:

| Metric | Source | Notes |
|---|---|---|
| `allocs` | Exact `MemAllocAggRow` / process totals | Auto-enables `--mem=exact` on `prof run`/`prof exec`. |
| `alloc-bytes` | Exact allocated bytes | Auto-enables `--mem=exact`. |
| `peak-bytes` | Peak `retained_bytes` from `PeakSnapshotRow` | Whole-program only; scoped `peak-bytes` is refused as invalid because the capture records per-callsite live bytes only at the whole program's peak. |
| `live-end-bytes` | Unfreed bytes at exit (`PeakCallsiteRow`) | Auto-enables `--mem=exact`. |
| `avoidable-copies` | `direct_copy`, `direct_value`, `direct_result` with outcome `avoidable`, `oversized`, or `missed` | On `.hprof`, counts sites observed while running (`basis: "sampled"` or `"counted"`); on a binary or remarks JSON, counts matching static sites (`basis: "static"`). |
| `copy-bytes` | Sum of `copied_bytes` across matching non-`required` copy rows | Weighted by execution counts when `--count` observations exist, otherwise summed across observed (`.hprof`) or static (`BINARY`) sites. |
| `refused-bounds` | `BudgetScopeRow` refusals | Checked only when a rule names it; requires diagnostic runtime budget rows. |

When any budget rule is given, the command's exit status is one of:

- `0`: target succeeded (`exit 0`) and all budget rules passed.
- `1`: target process exited non-zero or was killed by a signal. The budget is still evaluated and printed, with the guest's own exit code or signal in the report.
- `2`: invalid rule, conflicting `--mem` or `--tasks`, unmatched scope, missing compiler remarks, missing or inexact memory capture, lost/denied/empty CPU sampling on copy rules, or unsupported platform/runtime. Every error names what is missing and what to do next.
- `3`: target succeeded (`exit 0`), one or more budgets were exceeded; the report lists failing rules and the top offending source sites.

Exactness and soundness guarantees:

- Any memory metric (`allocs`, `alloc-bytes`, `peak-bytes`, `live-end-bytes`, `refused-bounds`) automatically enables `--mem=exact` on `prof run` and `prof exec`. An explicit conflicting `--mem` (`--mem`, `--mem=sampled`, `--set host.prof.mem_rate=N` with `N > 1`, or `--tasks`) is refused (exit `2`) instead of being overridden silently.
- Offline `prof budget FILE.hprof` refuses sampled memory captures (`host.prof.mem_rate > 1`), captures with `mem_records_lost > 0` or `mem_complete != 1`, and captures missing `compiler_remarks` when a copy metric is requested (exit `2`).
- Allocation stacks stop at 64 frames, and foreign/guest boundaries or missing callsites can drop enclosing frames. For scoped `allocs`, `alloc-bytes` and `live-end-bytes`, if attributed allocations already exceed the limit, the gate fails with exit `3`. If attributed allocations fit within the limit but adding in-doubt allocations (64-frame-capped, boundary-cut, unattributed, or truncated/failed unwinds) could exceed the limit, the gate exits `2` (`InexactCapture`) and reports how many allocations are in doubt rather than passing.
- Copy verdicts on a capture always report their `basis` (`"static"`, `"sampled"`, or `"counted"`) and `unobserved_sites` (matching avoidable copy sites in scope that had no dynamic observation). A sampled value is never called `"exact"`. If CPU sampling had no samples, was denied or disabled, or lost/evicted samples (and the sites were not counted with `--count`), the gate exits `2` rather than passing.

### Memory points

An ordinary native build can report its own memory while it runs. Start it
with `HIRSEL_MEMORY_REPORT=FILE` and it appends one record to `FILE` at each
memory point. The program needs no profiling build, and its own output is
unchanged.

```sh
HIRSEL_MEMORY_REPORT=/tmp/app.points ./app
hirsel prof memory /tmp/app.points
```

A record holds raw figures, and `hirsel prof memory` prints each as one JSON
object per line. It can read the file while the program runs, and also on another
machine.

In a program that holds `Tasks` the runtime writes the points `run_start`,
`startup`, `main` and `exit`. A program adds its own with two calls from
`core.prof`:

- `prof.memory_point(name, count)` writes a record. `count` is any number the
  program wants beside the figures, such as a cycle count.
- `prof.memory_cache(name, held, cap)` states what one of the program's
  caches holds now, and its cap or `None`. Later records repeat it until the
  next call with that name.

Both calls are `noalloc`, take no step and never fail. Without the variable
they only evaluate their arguments, as they always do in a Compute module. A
program built from a recipe also leaves its own points out. Give names as
literals, since they are written to the file. A record keeps 64 bytes of a
point's name. A run keeps 16 cache names of up to 32 bytes.

The file is created with mode 0600 or appended to, and a symbolic link is not
followed. If it cannot be opened, the program does not start and exits 103.
A program that holds no `Tasks` and makes neither call ignores the variable.
A [recording build](../recording.md#recording-builds) refuses it: the program does not
start, writes `not started: a recording build takes no HIRSEL_MEMORY_REPORT` to standard
error and exits 103, before a tape exists.
The runtime removes the variable before the program runs, so a child process
does not inherit it. A process with raised privileges ignores it. Start the built
executable itself: `hirsel run` and `hirsel dev` keep every `HIRSEL_` name from
the program, and a launcher starts Places and other served programs with an
[environment of its own](launch.md#child-environments). A failed
write loses that record and does not stop the program.

A file can hold the reports of several runs, one after another. If a record is
missing, cut short or damaged, `hirsel prof memory` prints the points before
it, says that the report is incomplete, and exits 2. It also refuses a file
whose record version it does not know, and a file of JSON lines, which an older
toolchain wrote and which needs no reader. A report whose last point is not
`exit` is of a program that is still running, was stopped, or could not write
its end. A program without `Tasks` writes no `exit`.

Every line has `kind` `"memory_point"`, `metric_version` 3, a `sequence` from
0, the `point`'s name and its `count`. The figures are unsigned integers, in
bytes unless stated:

| Key | Meaning |
| --- | --- |
| `charged_bytes` | Reserved against the root limit (MEM-19). A running task or an open bound scope counts its whole limit, used or not |
| `live_bytes` | Requested sizes of the blocks allocated and not yet freed |
| `retained_bytes` | The part of `live_bytes` allocated since the previous point. If that interval's work has ended, this is what it left behind |
| `allocations`, `allocated_bytes`, `frees`, `freed_bytes` | Churn since the start, as counts and bytes |
| `region_slack_bytes` | Unassigned tails of region chunks |
| `allocator_slack_bytes` | Held for live blocks beyond their requested sizes: headers, rounding, free slots and the unused end of a reused mapping |
| `caches` | A list of `name`, `owner` (`runtime` or `program`), `bytes` and `cap_bytes`, which is absent if there is no cap |
| `held_bytes` | Address space the runtime has mapped and not returned |
| `unattributed_bytes` | The rest of `held_bytes`: stacks in use, task contexts and the runtime's own tables |
| `resident_bytes` | Resident memory of the process, from the operating system |
| `peak_charged_bytes`, `peak_live_bytes` | Highest value since the previous point |
| `unavailable` | An object that gives the reason for each figure that is unavailable |

A measured zero is always written. An unavailable figure has no key of its own
and is named in `unavailable`.
`retained_bytes` is unavailable while 64 earlier intervals still hold live
blocks.

These figures add up:

- `allocated_bytes - freed_bytes = live_bytes`
- `held_bytes = live_bytes + allocator_slack_bytes + unattributed_bytes` plus
  the `bytes` of every cache whose `owner` is `runtime`
- `region_slack_bytes`, `retained_bytes` and the program's caches are parts of
  `live_bytes`

`charged_bytes` and `resident_bytes` add up with nothing. A charge is an upper
bound that includes logical costs, and a held page may never have been touched.
The mapped totals are read just after the others, so with several workers a line
can miss a mapping made in between.

A program that gives a task nearly all of a large root limit reports a
`peak_charged_bytes` near that limit, however little the task allocates. That
peak says how much of the root limit was taken. For the memory that blocks used,
read `peak_live_bytes`.

On Linux a block of 8 MiB or more asks for 2 MiB pages while `/proc/buddyinfo` shows at
least four times as many free as it needs, so `resident_bytes` can rise 2 MiB at a time
as such a block fills. A program that can't read that file never asks.

The `free_pages` cache includes freed blocks over 128 KiB. A run keeps no more bytes of
them than it has freed and then asked for again. It keeps at most 64 of them, and at most
an eighth of its root limit or 8 MiB, whichever is more. So a block that is used once
is not kept. After a second in which the run kept no further block, a worker with
nothing to do unmaps them all.

A program without `Tasks` counts less, and its report leaves out what it does not
count. It has `charged_bytes`, `region_slack_bytes`, `resident_bytes`, the
program's caches and two caches of the runtime: `free_blocks`, the freed blocks
that wait for reuse with their headers and their number in `blocks`, without the
pages already given back to the system, and `kept_mappings`, the freed mappings of
large blocks. Only the first thread writes points. If another thread called `prof.memory_point`, `unavailable` has
`other_threads_points`. Each thread has a heap of its own, so while others have
one, the heap's figures are unavailable and the reason tells how many there are.

A cache grew by the difference of its `bytes` between two lines. Memory points
do not name allocation sites. Use `hirsel prof run --mem=exact` for those.

## Query results

`--limit` sets the row limit. It defaults to 20 rows (or 1024 per timeline track).
Except for `prof costs`, `prof inline`, `prof instructions` and `prof stages` (which print text) and `prof timeline` (which emits a plain
version-3 timeline object), every profile query emits a JSON object with `quality` and
`result`. Passing `--json` to any profile query wraps that payload in an
`{"exit_class":"ok","result":...}` envelope. `quality` contains the
`run_meta` fields, an `unresolved_pct`, a `host_stack_share` between zero
and one, a `verdict` and `warnings`. A capture made by `prof run`, `prof attach`
or `prof replay` records `profiler_cpu_ns`. That value is the CPU time the profiler
process itself spent from the target's start through its final perf drain,
including perf reads, the task-event receiver and staging. Quality divides it
by `duration_ns` and reports the result as `profiler_cpu_pct`. The value
excludes the in-process runtime recorder and the kernel's PMU interrupt
cost, which the target pays. A host-root stack is a successful
unwind, whether it ends at a native thread's root or at a host stack
boundary. Its share describes how much of the capture reached host roots.
A share is null when no samples were captured.

`exit_status` is the program's exit status, an integer, and `exit_signal` the number of the
signal that killed it. At most one has a value. Both are null when the end was not seen, as in
an attach, a rolling snapshot or a macOS capture. The summary's text says when a program failed
and when its end is unknown.

On Linux SIGHUP, SIGINT, SIGQUIT or SIGTERM to `prof` does not discard the capture. `prof run`
and `prof exec` pass the first one to the program, wait for it to end and write the profile. A
second kills the program with SIGKILL, and the profile is still written. A second SIGHUP does
not count, nor does one signal that arrives both directly and through `hirsel`. The death of the
process that started `prof` counts as a SIGINT. Under `prof attach` such a signal ends the
capture and the program is not signalled, on macOS too.

Ctrl+C in a terminal reaches `hirsel` and not the `prof` it started. `hirsel` forwards each of
these signals to `prof` and returns with its status once the profile is written. A third signal
kills `prof`, everything in its process group and any unwritten profile. Under `prof run` that
holds once the package is built. A signal during the build ends the command. A signal that arrives
before `prof` is ready ends it with exit 130 and no capture. On macOS SIGKILL to `hirsel` leaves
`prof` running.

Query results encode
unsigned integers above 2^53 as decimal strings.
The `truncated_stacks` warning applies when more than 0.5% of received CPU
samples have truncated stacks (`stacks_truncated` divided by `samples_total`).
Every truncated stack remains in the count. The `unresolved_symbols` and
`unwind_failures` warnings apply when more than 1% of samples, and more than one,
have no name or a stack whose unwind failed. Any quality warning makes the verdict
`degraded`.

`quality.cpu_classes` gives, for each event, the samples and the summed period
of the `total` and of each `class`: `user`, `kernel`, `contradictory` and
`unknown`. The four classes add up to the total. `evidence` splits the same
total into `perf_mode`, `address` and `none`. No period is dropped or
rescaled. On Linux `sampling` holds the event's sampled total beside its
[counted](#coverage) one. Contradictory samples by themselves leave the verdict alone, since
skid makes a few of them normal in a user-only capture.

Application events that the recorder refused, received too late or evicted have a warning each:
`rejected_application_events`, `late_application_events` and `evicted_application_events`.

### Missing values and post-exit reopen

Query results and downstream capture admissions distinguish disabled,
unknown/missing, minimum (lower-bound), estimated, and measured zero separately.
An absent or disabled counter—such as CPU sample counts when CPU sampling is off,
memory loss counts when memory profiling is off, or stage percentiles (`p50_ns`,
`p95_ns`, `p99_ns`) made unknowable by open or boundary intervals—is omitted or
emitted as JSON `null` rather than `0`. Consumers decode optional counters as
unknown (`None`) and never coerce absent fields to zero. Writer coverage tables
expose `evicted`, `omitted`, `dropped`, and `unlocated` alongside `lost` and
`attempted`; any `unlocated` loss is unattributed, and evictions, omissions and
drops are bounded and carried into the result rather than dropped.

A published `.hprof` archive is self-contained and survives process exit.
Diagnostic reports and capture admissions retain the archive's durable path and
emit one exact shell-quoted reopen command—for example
`hirsel prof summary '/path/to/capture.hprof'`—so an operator or tool can
reopen and inspect the capture after exit without the original executable or
live process.

### Coverage

A period is attributable when its sample is user or kernel and its leaf frame
has a name. `prof summary` and `prof top` give the `coverage` of each event
they rank: the `total` and `attributable` samples and periods, the
`attributable_fraction`, the `required_fraction`, and whether the `ranking`
is `shown`, `withheld`, or `empty` because the event has no sample.

A ranking needs the evidence of at least 20 samples of equal period. With unequal periods, that
is the square of their sum divided by the sum of their squares, so the tiny samples at the
start of a capture add almost nothing. With fewer, chance often puts the wrong function first.
`reason` says how many samples there were, and the summary warns with `few_cpu_samples`. If a
count shows that the program did more work than the samples stand for, `reason` gives both. An
event with no sample is `empty`. It has no warning unless the count shows that the program ran for
at least one sampling interval, which gives `cpu_sampling_shortfall`. A program that sleeps or
ends at once is such
a program, not a faulty capture. `prof top` and `prof summary` use the same rules. Task records
let the summary rank waits with fewer samples.

A ranking also needs at least half of the event's period to be attributable. Below
half, the period that has no name outweighs every listed row together, so one
hidden function could outrank the whole table and no order among the rows can
be trusted. The rows are then empty, `reason` says why, and the summary warns
with `low_cpu_coverage`. At half and above, the coverage figure shows how much
can still be hidden.

For each event of a Linux capture, whole-capture `coverage` and `quality.cpu_classes` also have a
`sampling` object: `sampled_period`, `counted_period`, `uncounted`, `estimated`,
`sampled_fraction`, `required_fraction`, `throttled` and `note`. The text of `prof summary`
gives the same totals for each event. When the samples stand for less than 99% of
the count, `note` says that the total comes from the counter and that the
sampled total is low. It also says when a count is an estimate or is absent.
For [one sample per tick](#sampling-and-unwinding) with recorded throttling,
`sampling` includes `perf_event_max_sample_rate`, `inferred_kernel_hz` and
`minimum_rate_for_two_samples_per_tick`.

The part that is missing can also shift the percentages of functions. A
sampler stopped for the rest of a tick misses more instructions in code that
runs many per cycle than in code that waits for memory. With a ceiling of 1000 and
functions that each run for longer than a tick, a function that ran 72% of the
instructions got 57% to 64% at 99 Hz, from samples of two thirds of them. That ranking
is withheld. Shares of cycles stayed within about a point. Rank functions by `cycles`, and do not compare percentages of other
events when `sampled_fraction` is low.

A ranking needs samples for at least 75% of
the counted period. Below that it is withheld, because the missing time does not
fall evenly on every function. `reason` states the share and what took the rest, as far as the
capture shows. For `cpu-clock` that is the least time in whole sample periods without a sample, in
what followed a throttle and in unfinished periods at the ends of threads. The remainder is called
unexplained. A capture holds no CPU time per thread and no time of a throttle, so these are zero for
threads that mostly wait. When the kernel permits one sample per tick and
throttling was recorded, `reason` names the required ceiling. Otherwise it
suggests lowering `host.prof.cpu_hz` or raising the ceiling only if
throttling took most of the missing time, or, for another event, if it stopped at least half of the
samples. If most samples are of threads with only one or two, it says to raise the rate. Below 90% the
ranking is shown and the summary warns with `cpu_sampling_shortfall`. Without a
counted total, `uncounted` says why there is none, and for the primary event the summary warns
with `uncounted_cpu_total`. The share is then the samples kept out of those kept and lost, and
null when none was lost. Every other event is sampled at the same rate into the same buffers, so one
without a count is held to the primary event's share.

The folded, pprof and timeline exports accept samples at any coverage. The timeline applies its
[window and row limits](#offline-timeline) even when a ranking is withheld. It lists every
warning of `quality` in `coverage.warnings`, with those of the selection after them. The pprof
export carries each as a comment, `hirsel warning: NAME`, which `go tool pprof -comments` prints. One
more comment gives the share of each event that is in [incomplete stacks](#top-callers-and-callees),
since every cumulative total is then a minimum. The folded format has no place for either. In it, an
incomplete stack starts at the function where its unwind stopped, or at the runtime routine that
runs the C or guest code.

### Summary and schema

`prof schema` lists the profile's tables and columns. `prof summary` prints the
[largest removable cause](#the-largest-removable-cause) as text. `--json` gives the same as
data, under `causes`, with the hotspots of each event beside it, at most five rows for each. It
reports lost samples, truncated stacks and samples ending at
a fiber root separately in `samples_lost`, `stacks_truncated` and
`fiber_root_samples`. Function grouping deduplicates the definition across all
instances in a stack. A frame with a source location and no function name
appears as `<file>:<line>` in hotspots.

### The largest removable cause

`hirsel prof summary FILE` joins the CPU samples, task records, stage intervals, allocations,
I/O and compiler remarks of one capture. It names the source line, wait or operation that
decides most of the elapsed time.

**The time explained.** When the capture has closed `request` stages, the report covers those
requests and gives the average of each. Otherwise it covers the whole run. With task records it
starts at the end of the request and walks back. While the task runs, the time is its own. When
the task waited and another task woke it, the wait is replaced by what the waking task was doing.
A wait that something outside the program ended, such as a timer, stays a wait. So does one
whose waker is `ambiguous` because several wakes were recorded at the instant it ended, one
still open when the capture ended, and one whose end has no recorded cause. Each says which it is.
A wait that reached its deadline says "the timer ended this wait", and one that a cancellation
ended says "cancelled". When a wake arrives as the deadline passes, the one that made the task
ready is the only end recorded. In a
simulated or replayed run, and for a deadline on a receive outside any task, the timer is not
recorded. So every nanosecond of the request has one owner, waits that overlap
are counted once, and work that ran beside the path has no share, because ending it sooner would
save nothing. The parts always add up to the elapsed time.

**Off the CPU.** A task that holds its worker is not always on the CPU. It can be blocked in a
system call or a page fault, or the system can run something else in its place. The task's
[running totals](#joins-stage-intervals-and-unit-states) at each stage mark say how long it ran, how long it was off the CPU and
how often it was switched out, so the time between two marks of a task is split, its start
counting as a mark:

- `blocked_ns` when every switch in between was the task's own. It includes the delay until the
  task ran again.
- `preempted_ns` when the system made every switch.
- `off_cpu_unknown_ns` when there were both kinds, when none was counted, or when the counts are
  missing.

The totals do not say when in between the task was off the CPU. When the path has only part of
that time, a part counts as off the CPU only if the rest could not have held it. What may have been
off the CPU stays in `on_cpu_ns` and is reported as `unsplit_ns`, as is the time that is not
between two marks. A capture without marks therefore says nothing about blocking. Requests that
wait for the same blocked task each have that time, so the average can exceed the time that task
was blocked.

A blocked operation is charged to a line only when the capture shows which one it was. The samples
taken in the kernel between the same marks must number at least 5, with nine tenths of them at one
line. That line's row then has the blocked time in `blocked_ns` and says in `blocked` which stage it
was in. Otherwise the row names only the task and the stage. Preempted and unknown time is listed in
`outside` and never ranked, since no line of the program caused the one and the cause of the other
is unknown.

**One slow request beside an ordinary one.** With two or more closed requests and task records,
`requests` walks two of them alone: the one at the nearest-rank median duration and the one at
the 99th percentile. Each has the same parts, which add up to its elapsed time, and its longest
`waits` in the order they began: the task that waited, the reason, how long, and what ended it.
Time off the CPU is listed with them, at the mark before it. A wait that another task ended
names that task as `waker_id` and `waker` and overlaps what the waker did until then, including
the waker's own waits, so the waits do not add up. Requests with only one end recorded are
counted in `requests_without_ends` and are in no figure, and lost records are stated beside the
two.

**Observed and estimated.** Running, off-CPU, ready, waiting and I/O times come from task records
and are `observed`. CPU time on a line is `estimated`: the observed running time is split by the samples
taken in it, and each row has the half-width of its 95% interval. A ready, waiting or blocked row has no
error, and the error of a line that also blocked is that of its CPU time. The time a task ran without a sample is reported apart and charged to nobody. So are samples
with no name in their stack, listed in `unnamed` by the image the code was in. A `contradictory`
sample is listed there as `entering or leaving the kernel`. Allocation counts and bytes are observed
in an exact capture and estimated in a sampled one.

Without task records the run is divided into slices of 20 sampling periods. Threads seen in one
slice share it, and a slice without a sample has no known cause.

**Who pays.** A sample is charged to one line. The search starts at the innermost frame and
passes over the runtime, foreign code, the `core` library and the code the compiler
generates, such as a release. The first frame left pays, so an allocation or a map lookup costs
the line that asked for it. The compiler carries the `core` library as text and records no source
line for it. A `core` frame with a source line is therefore the profiled program's own code and
pays, as in a profile of the compiler, whose modules are in package `core`. Any other library, `std` included, pays at its own line. The time a
line spent in what it called is listed apart from its own instructions, under the operation it
called directly. Operations have CPU time only. All releases count as one operation, `{release}`. A frame without a name
ends the search and the sample is charged to nobody, since the owner of that frame is unknown.
Allocations and the compiler's remarks join by the same line. The profiler's own routines have a
total of their own and are never ranked.

**Costs spread over helpers.** `functions` ranks functions by the time of the samples with the
function anywhere on the stack and of the lines that blocked under it, so it includes what its helpers did for it. A sample counts once for a
function however often the function is on its stack. A function is listed only when not calling it
could save that time as one piece:

- A line of the program calls it. Nobody can stop calling the outermost function.
- At least a fifth of the time is in its own lines, with the runtime and `core` operations they
  called. A function below that hands out work, and each part of the work is ranked by itself.
- Its own samples and its helpers' alternate at least half as often as they would in random order.
  Otherwise it did its own work first and then other jobs, which are ranked by themselves.
- No line holds four fifths of the time. Such a line says more than the function's name.

Each function has the part spent in its `own_ns`, the `lines` that took the most under it and the
`callers`, the lines that called it. Functions contain each other, so their times do not add up.

**The headline.** The report names the largest row, or the largest operation when more than one
line calls it and it costs more than any row, or the largest function when it costs more than
both. When a function within the error of the largest holds more than half of the largest one's
time, the caller is named, since calling the helper less often is a change to the caller. `largest`
says which list the headline is first in. Each row has the most frequent stack, the hottest
instruction, the operations called, the allocations with their mean lifetime and the bytes live
at the peak, and the compiler's remarks. A ready row names the task that waited for a worker.
Handoffs list who woke whom. Their time is already in the waker's rows.

A task is named by the outermost program function in its samples. A task without samples is
named by its number and by the task that started it. The report adds the program line that started
a task when the image has line information and the capture recorded where the image was mapped. In
`handoffs`, tasks without samples that one task started are one row, and `waker_id` is null when a
row holds several tasks.

The saving is an upper limit, "at most". Work beside the path may become the path when a cause is
removed, and the code that replaces it has a cost.

A cause may also have time in stacks that are [incomplete](#top-callers-and-callees) and do not show
it. The text then adds that time to the saving, and says above each list that its times are
minimums. In the data, `incomplete_stacks_ns` is the time of all incomplete stacks.
`callers_elsewhere_ns` covers missing callers on another stack. The remaining estimate,
`unwind_failed_ns`, includes both truncated and failed walks. `largest_may_add_ns`
is the part that may belong to the headline. In `causes` and `operations`,
`may_add_ns` is the time of the incomplete stacks that no line is charged for, which may be the
row's too. It is absent when there is none. `ns_is_minimum` is true for each function that some
incomplete stack does not show. Every `saving_at_most_ns_per_window` includes this time.

Allocations follow the same rule. The capture counts the allocations with failed unwinds and does
not say which they are. In the `memory` of a cause, `may_add_allocations` and `may_add_bytes` are the
most that such allocations could add to the line. They are absent when every allocation shows a line
or has a complete stack.

**When nothing is ranked.** `coverage` is the part of the elapsed time whose cause is known. The
rows are empty and `withheld` says why when it is below one half, when no request or sample was
recorded, when more samples were lost than kept, when a recorded run lost any
task, or when the event itself [cannot be ranked](#coverage). `confidence` is about the order, not the size:

| `confidence` | Meaning |
|---|---|
| `high` | The first leads the second by more than the error of both, and nothing was lost. |
| `medium` | It leads, but records were lost, less than 80% of the time has a known cause, a helper inside it costs about as much in all, samples and not a record show which line was blocked, or incomplete stacks could make a cost that is mostly inside it as large. |
| `low` | The two are within the error of both, fewer than 10 samples hit the first, or a function holds more and too few samples show whether a fifth of that is its own. Also when more time than the first has was off the CPU for an unknown reason, or when the time in incomplete stacks could make another cost larger. |
| `none` | Nothing is ranked. |

The second is the largest row, operation or function that is not mostly part of the first. For
incomplete stacks, every other one counts with its error and all the time that they could add to it,
against the first without its own error or any addition. So does a cost that no stack shows.
Lost queue counters are reported and do not lower it, since no cause is read from them.

### Top, callers and callees

`prof top` defaults to self cost and groups by definition path. Its result
holds `event`, its `coverage`, the sorted `rows` and `truncated`, which is true when `--limit`
dropped matching functions. `prof callers`
and `prof callees` follow sampled stacks up to the depth selected with
`--depth`, which defaults to 5. A selector that names no function in the capture
is an error. A function without samples has no rows.

**Which functions ran during one part of the capture?** Use the absolute nanosecond
timestamps from the [timeline](#offline-timeline) on the same profile.

```sh
hirsel prof top FILE.hprof --start-ns LO --end-ns HI --by inclusive --json
hirsel prof callers FILE.hprof FUNCTION --start-ns LO --end-ns HI --depth 2 --json
hirsel prof callees FILE.hprof FUNCTION --start-ns LO --end-ns HI --depth 2 --json
```

Either bound selects a window. `result.window` gives the capture clock and the resolved
`start_ns` and `end_ns` as decimal strings. The start defaults to the capture start.
The end defaults to one nanosecond after the capture finish, capped at the largest
unsigned 64-bit timestamp. The start must precede the end. With neither flag, the
query uses every recorded sample of the event and omits `window`.

A sample at the start counts. One at the end does not. Each selected sample carries
its entire recorded period. The event's `coverage`, incomplete stacks, task split
and function rows all use those samples. The query checks task membership against
the original slices, including ones crossing a bound. Timeline display limits do
not limit this query. The filter and row cap affect the function and unwind
tables independently. They leave the event totals and task split unchanged.

`quality` still describes the whole capture. Its `cpu_classes` keeps the event's
sampling counters when available. They cannot be divided by time, so a window
omits `coverage.sampling`. The ranking must qualify both for the capture and for
the selected samples. A capture-wide refusal remains in `coverage.reason`. A valid
window with no retained sample of the event reports `ranking: "empty"` and no rows.
That tells you what was recorded. Work may have gone unsampled or been lost.

`prof callers` and `prof callees` use the primary event. With either time bound they
give the same `event`, `window` and `coverage` as `prof top` for that event. A withheld
or empty ranking gives no rows. A known function can also have no matching stack
in a window whose ranking is shown. The selector still has to name a function in
the capture. Without time bounds the commands list the recorded relationships
even when the event has too little evidence for a ranking.

Depth 1 is the direct caller or callee. Each row counts the sample and its period
once for a given distance and function identity, even when recursion repeats
the pair. Distinct instances of one definition can have their own rows. A sample
can contribute at several distances, so adding the rows can overcount the event.
`total_is_minimum` and `incomplete_stacks` use the selected samples before row limits.

**Where did the direct caller call this function?** In `prof callers`, inspect
`result.direct_sites` for depth 1 even when asking for deeper callers. A withheld or
empty window omits this table. The usual function rows keep their representative
locations. Each site instead uses the frame immediately outside a matching target.

| `evidence` | What the capture identifies |
|---|---|
| `caller_pc` | The caller's `mapping_id` and `rel_pc`. The CPU recorder already subtracted one from ordinary return addresses. The result can lie inside a multi-byte instruction. |
| `frame_source` | Only a reported file and line. An inlined target shares its caller's physical PC, so `target_inlined` excludes a separate call instruction. |
| `unresolved` | No usable location or no recorded parent. The caller identity remains when available. |

`frame_file`, `frame_line` and `frame_col` are symbolizer reports. They can come
from a declaration fallback. The capture does not distinguish it from a line
record. A mapped PC groups by caller identity, mapping and offset. Conflicting
reports for that PC leave the coordinates null. Without a PC the key uses the
reported coordinates and inline status. No source file is opened.

`matched` counts selected noncontradictory samples containing the target. Each
site's `inclusive` counts a sample once, even if recursion repeats that site.
Different sites can overlap. Only the innermost matching target contributes to
`nearest`. The displayed `nearest` weights plus `other_nearest` equal `matched`
for both samples and period. `unresolved` counts samples with any unlocated
occurrence, including hidden rows. Sites rank by descending inclusive period,
then by caller ID, mapping, offset, source coordinates and inline status. The
same `--limit` caps the two tables independently. `complete` requires a match,
a mapped caller PC for every occurrence, no incomplete or contradictory stacks
in the selection, no runtime gap marker and no omitted sites. It describes the
recorded stacks only.

**Which work ran in a task?** Run `hirsel prof top FILE.hprof --by self --json`.
Each of the three groups in `result.task_scope` reports `samples` and `period`.
Their sums equal `coverage.total` for the event, including unnamed and contradictory
samples, even when the ranking is withheld or a filter or limit hides rows.

| Group | Evidence at the sample timestamp |
|---|---|
| `in_task` | The sample's task ID agrees with a closed, unclipped running slice on its live OS thread. The start counts and the end does not. |
| `outside_task` | No running slice covers the sample on that thread and it has no task ID. This requires complete task and worker records with observed running slices. |
| `unknown` | The records cannot establish either case. Examples include an expired thread, overlapping or unordered slices on the thread, and a host call with no matching running slice. |

An open or clipped running slice, a gap in task records or an incomplete stream makes
unassigned samples unknown. Other closed slices can still identify work in a task.
A stack root alone cannot establish task membership.

Each row's `self_task_scope` uses the same groups for samples that stopped in that
function. A truncated stack can still identify its leaf. The periods add up to
`self_total` even with `--by inclusive`. The row's `sample_count` also includes samples
where this function appears only as a caller. Periods use the sampled event's unit
and do not measure task duration.

**Totals that are minimums.** A stack is incomplete for one of three reasons.

- The stack was truncated. The walk recorded `truncated_stack` before it reached the root.
- The unwind failed or could not be attempted. This includes contradictory samples regardless
  of their recorded status. In both of these cases any function may be missing above the last frame.
- Its callers are elsewhere. The runtime runs that code on another
  stack than its caller's. This is so for guest code (`enter_guest`), for a C function that the
  runtime calls on a helper thread (`invoke_foreign`), and for one on the thread of the task
  (`enter_foreign`) where the sample lacks some or all of the [copied callers](#sampling-and-unwinding).
  A partial copy of those callers counts here even with status `truncated_stack`. A helper
  thread's own work, such as waiting for a call, has no caller elsewhere, so its stack is complete.

The time of a function in such a stack may be missing from its inclusive total.
`inclusive_total_is_minimum` in `prof top` and in the hotspots of `prof summary` is then true, and so
is `total_is_minimum` in `prof callers` and `prof callees`. A function, or a pair of functions, that
is in every incomplete stack of the event is missing from none, so its total is exact. A function
seen running in a C call cannot be a caller that is elsewhere, because C code does not call back
into the program. A truncated or failed walk can still make its total a minimum.

`incomplete_stacks` gives the `samples` and `period` of these stacks and their `fraction` of the
event's sampled period. Its `truncated`, `unwind_failed` and `callers_elsewhere` give disjoint sample
counts and periods. A true total is at most the listed one plus the incomplete period.
The object is in the `coverage` of `prof top` and `prof summary`, and at the top
of the result of `prof callers`, `prof callees` and `prof costs`, whose `with_callees` figures are
minimums in the same way. It is absent when every stack is complete.

`truncated.fraction` also uses the event's entire sampled period and is null when that period
is zero. When `truncated.samples` is positive, `truncated.advice` and the text summary use
the capture's loss and throttling counters. If the report names a one-sample
limit, try a host with the indicated ceiling. For other loss or throttling, try a lower
`host.prof.cpu_hz` first. Keep `host.prof.stack_bytes` unchanged and compare loss,
throttling and truncation. Otherwise, a larger copy may recover callers if the copy ran
out and the setting is below 65408 bytes. The profile does not record that setting.
The capture-wide `truncated_stacks` and `unwind_failures` warnings
still use the recorded root counts. In a function row, `incomplete.truncated` counts truncated
stacks containing that function and is absent when zero.

**Where were samples taken when callers were missing?** Run
`hirsel prof top FILE.hprof --event instructions --json` for an instruction
capture. Omit `--event` for the primary event. The optional time bounds above
also apply. The standalone reader gives `result.unwind.rows`. The CLI adds
an outer `result`, so look under `result.result.unwind.rows`. A row looks like this.

```json
{"unwind_status":"missing_cfi","sampled_leaf":"app/reserve","reason":"unwind_failed","samples":20,"period":"60000000000000000","fraction":0.25}
```

Each incomplete sample contributes once, even with `--by inclusive`.
`sampled_leaf` identifies where the sample landed. An unwind can fail higher
up the stack. The row cannot identify a failing caller or instruction.
An unnamed leaf, an unavailable frame marker or a sample whose execution class
is unknown or contradictory gives a null leaf. No caller replaces it.

`unwind_status` is the recorded status, including `not_attempted` when no
walk was made. `reason` gives the corresponding coverage group above. For
example, a walk with status `ok` can still have `callers_elsewhere`.
The table is absent when all selected stacks are complete or the ranking is
empty or withheld. Check `coverage.ranking` and `coverage.incomplete_stacks`.

`--group` and `--filter` apply to sampled leaf labels. Only the unrestricted
filter includes null leaves. Rows are ordered by descending period, then status,
leaf and reason. At most 20 rows appear, or fewer with a smaller `--limit`.
`unwind.truncated` means the row limit hid matching groups. A recorded
`truncated_stack` describes a walk that stopped early.
The rows and `unwind.other` add up to `coverage.incomplete_stacks` in both
samples and periods. `other` includes filtered and omitted groups. Each
`fraction` uses the selected event's entire sampled period, as in coverage.

The `allocations` of `prof costs` also include those of callees. `incomplete_allocation_stacks`, beside
`incomplete_stacks`, is how many allocations may be missing from them. The capture does not record
how many bytes those had. It is absent when there are none.

A complete stack may still have a `[missing runtime frame]`. The time of that stack is missing from
the inclusive total of the function that the gap stands for, so the same fields are true for each
runtime function that can stand in a gap, or where such a function is the caller.

Self totals are never affected.

### Diff

`prof diff` uses the same cost and grouping defaults as `prof top`. The two
captures must share the same target, clock, primary event and primary unit,
and must both be live or both be replay captures. A default `cycles`
capture and its `cpu-clock` fallback have different primary events.

`cpu_scope_requested` must also match, and a capture without one compares only
with another without one. Captures whose `cpu_scope_achieved` differs compare
with a warning.

To compare the same work at different times, read each pair of bounds from
its own [timeline](#offline-timeline).

```sh
hirsel prof diff BASE.hprof HEAD.hprof \
  --base-start-ns BASE_LO --base-end-ns BASE_HI \
  --head-start-ns HEAD_LO --head-end-ns HEAD_HI --by inclusive --json
```

Supply all four bounds once or omit them all. Each pair selects `[start, end)`
in absolute nanoseconds on that capture's clock. The start must precede the end.
The two windows can have different origins and lengths. Each sample contributes
its full recorded period. The single-profile flags `--start-ns` and `--end-ns`
do not apply to a diff.

With bounds, `result.base_selection` and `result.head_selection` each give the
primary `event`, `window` and `coverage` that [top](#top-callers-and-callees)
would show for that side. The two quality reports still describe whole captures.
Both captures and both windows must qualify for ranking. An empty or withheld
side leaves the CPU rows and both regression lists empty, with a reason in
`withheld` and null `statistical_noise`. The two selections retain their own reasons.

Windowed comparisons cover CPU samples only. They omit the capture-wide
`deltas`, `missed_optimizations` and `allocations`. To normalize by work in
the selected windows, pass both `--work-units-base` and `--work-units-head`.
Whole-capture work counts cannot describe the windows. The reopen command
retains both intervals. A row links to callers in the head window, or the
base window for a function found only there.

Each row reports base and head sums of raw sample periods and their
difference, head minus base. The result identifies functions found in only
one capture. `--min-delta-pct` defaults to 1.0 and filters matched functions
by absolute percent change. Each row also reports `p_value` and
`significant`. The p-value comes from a two-sided pooled two-proportion
z-test. The test compares the function's share of the event's samples in
each capture, counting leaf samples for self cost and samples anywhere in
the stack for inclusive cost. With bounds, the sample counts and shares
come from each side's selected samples. Before the percentage filter and row
cap, a Holm correction over every compared function holds the family-wise
error rate at 0.05. A row is `significant` when it
survives that correction. `statistical_noise` is true when no function
does, so a self-diff or a difference within sampling noise reports it for
every event, including `instructions`. The result includes
`head_quality` alongside the outer `quality` for the base capture.
`comparison_warnings` names differences in capture mode, command line,
sampling frequency, duration, enabled collections and memory mode. It includes `capture_quality`
if either verdict differs from `healthy`, and `inclusive_minimums` if inclusive costs are compared
and either capture has [incomplete stacks or a missing runtime frame](#top-callers-and-callees).
`base_incomplete_stacks` and `head_incomplete_stacks` then give the weight of the incomplete stacks
on each side, restricted to the selected samples when bounds are given.
An empty warning list cannot establish
that the workload or the environment matched.

Both captures must pass the [coverage](#coverage) rules that `prof top` applies to one. If
either doesn't, `rows` is empty, `statistical_noise` is null and `withheld` names the capture and
the reason. `withheld` is null otherwise. For a full diff, `allocations` is
still given because it does not depend on CPU samples.

In a full diff of two captures that recorded memory, `allocations` compares them by definition, file and line,
because callsite IDs are local to a capture. It is null when either has no memory data.

- `exact` is true when both captures counted every allocation, so that every difference was
  observed. Otherwise the figures are weighted estimates or incomplete, and `inexact_because`
  names each capture that is not exact and why: it is sampled, lost records or track of
  allocations, has events without a partner, or stops before the end of the program's records. So
  is one with incomplete allocation stacks when some allocation shows no line, since a line may then
  have more.
- `withheld` is null when differences are given. When a capture lost memory records, has events
  without a partner or lost track of allocations, any number of bytes may be missing at any site.
  `withheld` then names each such capture and what is missing, and both tables are empty. A
  sampled capture, or one that stops early, keeps its rows.
- `sites` compares all allocation traffic, also by allocation kind. Rows report `match`, then
  base, head and delta of the bytes, the count and the freed count, and the mean lifetime of the
  freed allocations on each side. In a sampled capture, freed counts and lifetimes are weighted
  like the other figures.
- `live_at_peak` compares the bytes and allocations live at the moment each program held the most.

Rows are sorted by absolute byte delta. A matched site is left out when none of its bytes, count
and freed count changed by at least `--min-delta-pct` of the base. A changed lifetime alone adds
no row, because lifetimes vary between runs of the same program.

### Branches

```sh
hirsel prof run . --branches --out jumps.hprof
hirsel prof branches jumps.hprof --limit 10
hirsel prof branches jumps.hprof --by missed --filter '*parse*' --json
```

On Linux, `prof run`, `exec` and `attach` accept `--branches` with hardware
events. Each sample includes the processor's recent taken branches in user
space, even with `--kernel`. Linux must support `PERF_SAMPLE_BRANCH_STACK`
with user, any-branch and type recording. There is no software-clock fallback.
On hybrid x86 processors use a performance core from
`/sys/bus/event_source/devices/cpu_core/cpus`. If a recording gets no samples,
check that the program ran long enough on those cores and that other recordings
by the same user have left enough locked memory for the perf buffers.

The report counts observations, one per branch stack entry, without weighting
by the CPU sample period. It totals forward and backward conditionals, direct
jumps and calls, returns, indirect jumps and calls together, and unknown types.
The rows rank individual source and target pairs by times taken (default
`--by taken`) or mispredicted (`--by missed`). `--filter` matches the source
function as in `prof top`. Filtering and `--limit` leave the totals and each
jump's share of all recorded jumps unchanged. The miss rate divides
mispredictions by times taken. A star (`hot_forward` in JSON) marks a forward
conditional taken at least ten times with at least nine takes per observed
fall-through. Inspect the skipped code with `prof annotate --code`.

Section 15 stores one `branch_jump` per pair of frame IDs with `taken`, `missed`
and `kind`. Endpoints use the same mapping and relative PC as CPU samples.
A `branch_run` counts the straight stretch from the older jump's target to
the next jump's source, both inclusive. For block visits sum counts of runs
covering the block's first instruction. A conditional at PC `x` fell through
once for each run with `start <= x < end`. The oldest and newest entries
leave the stretches outside their stack unknown. Never join separate samples.
The loss ledger records unmapped jumps and drops runs whose endpoints are
unmapped, go backward, cross mappings or lack a common physical function.
These losses are separate from lost CPU samples.

### Instructions

```sh
hirsel prof exec BINARY --pmu instructions --out run.hprof
hirsel prof instructions run.hprof --limit 12
hirsel prof instructions run.hprof --debug PATH --json
```

`prof instructions` needs the `instructions` event. It assigns each sampled
period once, at the recorded leaf address. The address can lag the event.
Periods measure instructions and give no time estimate. The line comes from
the stored machine code's line table or, if absent, from the leaf frame.
Use `--debug` with the matching debug image to resolve lines for captured code.

Compiler ranges for reloads, spills and register copies take precedence.
The reader infers other purposes from the decoded instruction, including
frame accesses and register moves. It identifies comparisons and branches
within compiler check ranges, and recognizes Hirsel failure paths and step
accounting on x86-64. `work` is the decoded remainder and can include missed
checks. Missing or undecodable instructions without a compiler range are
`unknown`. Use [annotate](#annotate) with `--code` to inspect a line.

In JSON, `result.result` gives `samples` and `period` for the whole capture
and for each source line. The entries in `purposes` sum to `total`.
`compiler_moves` is the subset backed by compiler ranges.
`compiler_remarks_available` says whether the capture contains remarks.
The sum of the displayed `lines`, `unlocated.total` (no source line) and
`omitted_lines` equals the whole total, even when `--limit` cuts the table.
The line ranking follows the [coverage](#coverage) rules of `prof top` and
also requires source lines for at least half the sampled period. When it
is withheld, `lines` is empty and `coverage.reason` explains why.

### Annotate

`annotate FILE:LINE` uses an exact stored path if present. Otherwise it accepts
a unique path suffix on component boundaries. An ambiguous suffix reports the
matching paths, even if only one contains observations for the requested line.

Code of the core library and code the compiler wrote have a file but no line, so their row
has the name of the function in `function` and no `line`.

`annotate` returns one row per source line with saved source text and separate
`cpu`, `remarks` and `allocations` arrays. It sums CPU periods and sample counts
across the selected functions by source line and event. It aggregates
compiler remarks by source line, kind, outcome and evidence level. Historical
LLVM remarks also group by pass details and compiled function instance. It
aggregates backing allocation totals by source line and allocation kind.
The join reports each CPU sample period once even when the line has several
remarks or kinds of allocation. Lines with no CPU observations have an empty
`cpu` array. A selector that names no function, source line or captured code
in the file is an error.

To inspect one request, use absolute timestamps from the same capture.

```sh
hirsel prof annotate FILE.hprof FUNCTION --start-ns LO --end-ns HI --json
hirsel prof annotate FILE.hprof src/app.hirsel:30 --start-ns LO --end-ns HI --json
```

Either bound selects the [same window as top](#top-callers-and-callees).
The start counts and the end does not. The source paths, matched functions,
saved lines, compiler remarks and row order still come from the whole capture.
A row can have an empty `cpu` array even when samples hit that line at other times.

Each retained sample in the window credits its full period once to its leaf
frame, including an inline leaf. The events stay separate. For each event,
`line_coverage` accounts for samples and periods missing from the displayed
rows. `unplaced` includes contradictory samples and leaves missing a function,
file or line. `outside_target` belongs to other lines or functions, and
`omitted_by_limit` belongs to matching rows beyond the cap. These three weights
and the displayed CPU weights sum to the event's selected total.

`event`, `window` and `coverage` describe the primary event as in `prof top`.
Other events have their own `coverage` in `line_coverage`. Source order lets
you inspect sparse observations even when coverage rules withhold a function
ranking. Measured costs of missed optimizations use only selected samples of
the primary event. They can describe the same samples as the source rows.

`scope` marks `quality` and loss counters as capture-wide. The capture cannot
locate unsampled work or divide allocation totals by time. Windowed rows have
empty `allocations` arrays and `scope.allocations` is `unavailable_in_window`.
Omit both bounds to see allocation totals or use `--code`.

`--code` adds a `code` object with the machine code of the named functions, as
the sampled image holds it. A function is named when it holds code inlined from
the target, and prints whole. Each instruction has its address, its text and the
source position of its innermost inlined definition. Its `cpu` array has only
the samples taken at that exact address. A sample whose address was not recorded
is never spread over a function's instructions. Sampling skid can place
a sample a few instructions after the slow one.

A finalized capture stores the bytes and source lines of the executable's
sampled functions, up to 1 MiB, with the most sampled functions first.
`omitted_functions` counts those left out. Shared libraries, the kernel and
rolling captures without the executable's bytes have none, and `unavailable`
says so. Treat a profile as carefully as the executable it samples, since it
holds part of that program's code. x86-64 and AArch64 are decoded. x86-64
decoding stops at an encoding the reader does not know, so `decoded` can be less
than `size`. AArch64 prints such a word as `.inst`. Each function's
`decode_status` is `complete`, `unknown_instruction` or `truncated_instruction`.
`stopped_at` is the address of the first undecoded byte, or `null` for a
complete listing. The separate `code.truncated` flag records whether the
function count exceeded `--limit`.

`--debug PATH` reads the source positions again from detached debug data. The
file must carry the build ID the capture recorded. Any other file is refused.

For historical LLVM release images, stored source remarks can show where `CounterRangePass` folds a
proven overflow flag or a branch to a known Bounds cause, or when the cold
step-sync pass coalesces a flush, refill and reload. LLVM's loop vectorizer
and SLP vectorizer supply source-positioned `llvm_vectorization` remarks
with `passed`, `missed` or `analysis` outcomes. Their `llvm` object gives the release pipeline,
compiled function instance, emitting pass and LLVM's reason. Vector width
and interleave count are present when LLVM supplies them. The
`llvm_pipeline` remark identifies a function compiled with the
`large_partition` pipeline, which skips both vectorizers.

The rows use `evidence_level = 'source_remark'`. They describe the pipeline
and the decisions its passes reported.
Counts can include multiple compiled instances at one source position.
The linked image's debug product binds the remarks to the current source
coordinates and carries them into the profile even when the line gets no
CPU samples.

A native `hirsel build --report-frames` or `--prof-markers` on Linux also writes the image's
detached debug file at `.build-id/XX/REST.debug` in the output directory. Writing
it does not change the executable. `.debug_hirsel_remarks` in it holds the
[source costs](#source-costs) and, at each definition's declaration, rows about the whole
definition. `direct_forwarding` records each forwarding decision as `applied` or `missed`,
with a reason when it was missed. `direct_cost` counts `spill`, `reload` and `register_copy`
instructions, and `compare_chain` for each switch of at least 8 arms, which the compiler lowers to
sequential compares. Every row's details carry `"evidence": "static"`: these count emitted
sites, not executions. The profiler takes the rows only from a file whose GNU build ID
matches the sampled image. `hirsel prof run` on a package makes the file itself.

### Missed optimizations

A native remark is the nine-element array
`[def_path, instance, file, line, col, kind, outcome, count, details]`.
The compiler records decisions with outcomes `missed`, `applied`, `unknown`
or `required`. The reader also accepts existing source cost outcomes.
Kinds include `direct_check`, `direct_inlining`, `direct_specialization`,
`direct_copy`, `direct_spill`, `direct_reload`, `direct_register_copy`,
`direct_store`, `direct_value`, `direct_result`, `direct_allocation`,
`direct_reference_count`, `direct_release`, `direct_forwarding`,
`direct_cse`, `direct_licm`, `direct_address_fold`, `direct_const_mat`,
`direct_unroll` and `direct_vectorize`.

The v7 archive keeps the original details object. Its scope and evidence stay
`static`. The following optional fields describe the pass that made the decision.

| Field | Meaning |
| --- | --- |
| `pass` | Compiler pass name. |
| `reason_kind` | One of `safety_limit`, `profitability`, `unsupported` or `unavailable_data`. An absent classification stays null, even when `reason` is present. |
| `decision_evidence` | JSON object of pass facts or thresholds, stored in the query as compact canonical JSON alongside `fact`, `cost` and `residual_cost`. |
| `estimated_upside` | Potential savings in static instructions, spills and calls. Like `residual_cost`, requires nonnegative integer `insns`, `spills` and `calls`. |
| `next_step` | Suggested action. Missing advice and missing estimates are null. |
| `decision_id` | Compiler decision identifier such as `reuse.impure_call`. It can recur at different source sites. |

Summary, causes, costs, remarks and annotation show `missed_optimizations`
ordered by measured period and then static count. Each row identifies the
function, source, inline path and command to annotate its code. A standalone
query without a supplied archive path prints `<archive>` in the command.
The reader merges copies with the same instance, kind, file, line, column and
decision ID. When the ID is absent, pass and reason take its place.
`deduped_sites` counts copies removed.
The decision count precedes the display limit. Missing compiler remarks give
`status: "unavailable"` and a null count. An observed census with no misses has count zero.

`actual_measured_cost` reports samples and period of the primary CPU event.
Each stack contributes once, at the nearest matching frame. The narrowest
half-open `emitted` range wins, then compiler order. Both arrays of address
pairs and flattened pairs are accepted. Without a PC match the reader uses
the nearest matching function and source line. It uses line totals only when
the event has no raw samples. `measured_cost_deduped` records this exclusive
assignment. Disabled sampling or absent attribution yields null. A sample
locates work at the decision site. It cannot establish how much work a change
would save. Estimates never enter the measured total.

Diff uses the same key with the definition path in place of the instance.
`resolved_misses` pairs a base miss
with an applied decision or a null head when it disappeared. `new_misses`
has a null base. `changed_misses` shows both versions of a continuing miss.
Period deltas are head minus base and stay null if either observation is
absent. The five `by_reason_kind` totals include `unclassified` for omitted
classifications. They cover all decisions before the per-group display limit.
If either profile lacks compiler remarks the comparison is unavailable.

### Comparing two builds

`hirsel prof remarks HEAD --since BASE` compares compiler decisions without
running either program. On Linux, save each build in its own output directory.

```sh
mkdir -p before after
hirsel build . --report-frames -o before/app
# Edit the program, then rebuild with the same options.
hirsel build . --report-frames -o after/app
hirsel prof remarks after/.build-id/*/*.debug --since before/.build-id/*/*.debug
```

Give one detached debug file or one JSON array of native remarks per side.
Use `prof diff` for two sampled captures. The comparison rejects captures and
conflicting target architectures. An empty set means missing evidence. With
`--json` this gives `status: "unavailable"` and null counts. Two nonempty sets
with no changes give `status: "compared"` and `count: 0`.

The comparison matches a definition, source position, inline path, kind and
decision ID (or pass and reason when the ID is absent). Copies with the
same outcome count once. A miss (`loops.lane_work`) and a vectorized loop
at the same loop head describe one decision. This includes ordinary vector
prefixes, masked iterations (`loops.iteration_prefix`), appends, blocks
and column folds. A wide-move refusal belongs to a store and stays separate.
A transition from missed to applied is a gain and
the reverse is a loss. Other changes include the size of a static copy,
the compiler's reason and its pass facts. A site with conflicting outcomes
can only match an equal outcome. Unmatched sites appear or disappear.
Moving a loop to another line can cause both. A disappearance alone cannot
prove that a check or copy went away.

`--limit` caps displayed changes, with gains and losses first. The JSON
counts and `by_kind` cover all changes. Each row has a `base` and a `head`,
with null for an absent side. `actual_measured_cost` stays null throughout.

### Inlining by callee

`hirsel prof inline FILE '*/mix'` shows where the compiler embedded `mix` and
where it kept a direct call. Give it a capture, a remarks JSON file or the
detached `.debug` file from `hirsel build --report-frames`. The glob matches
the callee's definition path. Use `--json` for the decision IDs and pass facts.

Each row names the compiled caller instance and follows the enclosing calls to
one source position. A remark from an embedded body (`cost.body` with
`inlined_at`) witnesses an inlining even if the optimization *inside* that body
failed. A missed `direct_inlining` remark naming `cost.callee` reports a
refusal, including its reason, any recorded budget and `refused_at` expression.
A zero growth cap can skip pricing the callee entirely.

Counts cover distinct paths with evidence before `--limit` (default 20).
Refusals and conflicting records (`mixed`) precede inlinings. The query skips
records without a full call position and counts them in `unplaced_records`.
A successful inlining can leave no cost remark. A missing row therefore says
nothing about that call. Counts are null for `no_evidence` (no matching sites)
and `unavailable` (missing compiler remarks). All evidence is static, including
when the input is a capture.

### Source costs

`hirsel prof costs FILE` lists the expressions that made a program copy, allocate, count
references, call, or write bytes nobody read, why each cost is there, and what a capture observed at its
instructions. `FILE` is a capture, an executable with its debug file, or a remarks file.
The report is text. `--json` gives the same rows as data.
Use `--filter GLOB` to match a cost kind such as `direct_release` or a
definition path. The filter applies after sample attribution and before
the row limit. The glob does not restrict the separate missed-optimization table.

Use `hirsel prof costs app.hprof --observed --limit 100000 --json` to mine a large
capture. Attribution still runs over all costs. The cost table keeps a row if
the primary event sampled the expression or a callee, an observed allocation
crossed it, or a counter recorded an execution count at any site, including zero.
It also keeps rows with any unmapped site. Without the image load addresses,
all matching rows remain. Missing attribution cannot establish a cold site.
In both the full and observed views, rows with samples, allocations or recorded
counts come first. By default, avoidable, oversized and missed costs in each group
precede unknown outcomes, then required work. Within a tier, larger sample
periods come first (including callees except for direct results), then larger
static weights. Rows without measurements retain their static order.
The missed-optimization table keeps decisions with exclusive samples.
Static outcome totals, capture denominators and unclaimed weights retain their
usual scope. Executables and static remarks files reject `--observed`.

With `--observed` the result contains `selection.mode = "observed"`.
`selection.omitted_cost_rows` and `selection.omitted_missed_optimizations`
count rows excluded before each table's display limit. The table counts and
`truncated` flags refer to the selected rows. Check both the cost table and
`unclaimed_by_function_truncated` before using the result for accounting.
Only exclusive periods are additive. A row without samples may still be costly.

Use `hirsel prof costs app.hprof --by self --limit 20` to find expressions
charged for samples that stopped in their own instructions. Several expressions
can cover the same instruction, so their `own` counts overlap. Only the
expression that wins the exclusive sample gets credit in this order.

Use `--by exclusive` to include work charged to a caller while a callee ran.
For example, a call that receives a large result can have hundreds of samples
charged to it without a single one stopping at the call itself. Neither figure
estimates how much time a change would save.

Both orders rank measured costs by descending period across all outcomes,
using the outcome tier, static weight and source position to break ties.
The text shows the exclusive total and its two parts. JSON adds `by` with
the requested order and two fields under each measured row's `dynamic`.
`exclusive_self` counts samples claimed at the leaf. `exclusive_callees`
counts samples claimed farther up the stack. Their samples and periods add
up to `exclusive`, and all three shares use the capture's primary event total.
Missing mappings stay unknown. Both orders require a capture and work with
or without `--observed`. Neither the filter nor the order reassigns samples
or changes the separate missed decisions.

```console
$ hirsel prof run app --out app.hprof
$ hirsel prof costs app.hprof
```

This function reads one element of a row that holds fifty:

```hirsel
type Row: shareable + cross { id: u64, data: Inline[u64, 50] }

fn part(mut rows: List[Row], i: u64) -> u64 {
    let r = rows[i]
    let mut n = 0u64
    if i < 9 {
        n = r.data[3]
        rows[i].id = n
    }
    n
}
```

Its row names `rows[i]`, with 400 bytes copied, 8 needed, and
`source_unchanged_while_used`: a borrow would have done. The compiler reads an immutable
`r` in place when no statement up to its last read changes what `r` holds. Here the `if` both
reads `r` and changes that row, so it copies. When a loop picks the element, `needed_bytes` is null
and the row is still `avoidable` if nothing changed the source. A function that returns `rows[i]` must write those bytes for its caller, so its
copy is `required` and is not a warning.

| `kind` | One row for each expression that |
|---|---|
| `direct_copy` | copies at least 64 bytes, through a runtime call or inline moves |
| `direct_result` | calls a function that writes a result of at least 64 bytes to memory |
| `direct_value` | writes a value of at least 64 bytes to the frame, to pass or keep it |
| `direct_allocation` | asks for memory |
| `direct_reference_count` | takes another reference to a shared value |
| `direct_release` | releases a value, at the end of its use or while cleaning up a failure |
| `direct_inlining` | calls a function that could not be written into the caller |
| `direct_specialization` | calls through a function value with more than one possible target |
| `direct_check` | tests an index, a divisor, a shift or an overflow |
| `direct_store` | writes a list's pointer, length or capacity back to memory on each pass of a loop |
| `direct_spill` | computes a value that is stored to the frame, on x86-64 |
| `direct_reload` | computes a value that is loaded from the frame again, on x86-64 |
| `direct_register_copy` | computes a value that a loop moves from one register to another, on x86-64 |

A shorter copy travels in registers or a few moves by design and has no row. An update outside
every loop has none either.

Functions of the core library and functions the compiler writes, such as a type's decoder,
have rows too. Where the compiler supplies their text itself, `line` and `col` are 0, because
no file has those lines. The row still names the function and quotes the expression. Reports
leave the position out, and keep the same expression in two such functions apart.

| `outcome` | Meaning |
|---|---|
| `avoidable` | Nothing changes or keeps the duplicate, so a borrow or a move would do. |
| `oversized` | Something is needed, but at least 64 bytes less than was copied or written. |
| `missed` | The call was left as it is, for the given `reason`. |
| `unknown` | The compiler could not follow the value. `known_until` is the expression where it lost it. |
| `required` | The program needs this cost as written. |

For `direct_result` and `direct_value`, `copied_bytes` is what was written and `needed_bytes`
what was read of it afterwards: by the expression's own function, by the functions it passes
the value to, and by closures that capture it. This caller reads a tag:

```hirsel
type Found = Hit(Inline[u64, 20]) | Miss(u64)

fn seen(n: u64) -> bool {
    match look(n) {
        Hit(_) => true,
        Miss(_) => false,
    }
}
```

When `look` stays a call, its row has 168 bytes written, 8 read, and `partly_read`. A
function that returns `look(n)` writes the bytes for its own caller, so its row is
`required`, with `written_for_caller`.

A `direct_copy` out of a temporary that a call's result was written to is `missed` when it
stores the bytes outside the frame, and `opportunity` is `build_in_place`. A
`direct_allocation` that the function itself releases is `missed` with `keep_in_frame` when
its size is known, and `unknown` when it is not.

`callee` is the function called, or for a copy or a value the one function that reads it.
`callee_package` is that function's package when the expression is written in another.

A `direct_release` row says whether the paths that reach the release leave anything to release.
`callee` names the released type where a function made for that type does it.

| `outcome` | `reason` | What reaches the release |
|---|---|---|
| `avoidable` | `holds_nothing` | On every path the value was moved away or never filled, so its words are all zero. |
| `unknown` | `holds_nothing_on_some_paths` | On some paths that is so. On others the value may own something. |
| `required` | `end_of_use` | No path was found that leaves it empty, or the search could not follow one. |
| `required` | `failure_cleanup` | The same, while cleaning up a failure. Other failures that share the cleanup may leave it empty. |

For the first two `fact.needed` is `owns_nothing`, and `pass` and `why` are null: no pass
follows a move along the paths to a release.

`in_loop` is true for a copy, an allocation or a release inside a loop. It describes the
code, does not say how often the loop runs, and has no part in the order of the rows.

The rows of a loop say what keeps the cost in it. `mechanism` is `bounds`, `overflow`, `divisor`,
`shift` or `conversion` for a check, and `word_update` for an update. `opportunity` is the change that would
take the cost out of the loop: `check_before_loop`, `store_after_loop` or `reserve_before_loop`.

| `kind` | `outcome` | `reason` | What keeps it |
|---|---|---|---|
| `direct_store` | `missed` | `stored_each_pass` | Only this update changes the word, so the last one would do. |
| `direct_store` | `missed` | `growth_rewrites_it` | Only growing the list also changes the word. |
| `direct_store` | `required` | `changed_elsewhere_in_loop` | Something else in the loop changes the word. |
| `direct_allocation` | `missed` | `grows_in_counted_loop` | The number of passes is known before the loop, and the list grows in it. |
| `direct_allocation` | `missed` | `room_already_asked_for` | The program asked for the room, and each pass tests for it again. |

An update is also `unknown` where a write or a call in the loop may reach the memory it reads.
The reason then names that, as in `source_may_alias_a_write`, and `known_until` is the
expression that does it. An append is an update of the length and may be a growth, so one
expression can have a row of each.

A `direct_check` row is a check that no pass could remove. It has a `fact`, which says what was
missing, in the words of the pass that refused the check. `needed` is `index_below_length`,
`result_fits`, `shift_below_width` or `divisor_not_zero`. `pass` is a name from
`hirsel build --report-phases`, and `why` is that pass's reason.

| `state` | What happened to the fact |
|---|---|
| `never_proven` | Nothing in the function proves it. |
| `dropped` | A test proves it, but the pass forgot it before the check. `known_until` is where. |
| `not_used` | The pass proved it and used it, and this check is in the copy of the loop for the other case. |

Two passes look at checks. `reuse` follows the tests on the way to the check:

| `why` | |
|---|---|
| `call_may_change_it`, `store_may_reach_it`, `release_may_change_it`, `other_task_may_change_it` | The tested word was read again, because this may have changed it. |
| `too_many_words_held` | The tested word was read again, because the pass had stopped keeping it. |
| `changed_since_test` | The program changed the word after the test, so the check is `required`. |
| `tested_against_another_word` | The index was tested, but against something else than this length. |
| `moved_since_test` | A word at some distance from the tested one was used. |
| `bound_too_wide` | A test bounds the word, but not far enough for this operation. |
| `may_be_negative` | A signed value may be below zero. |
| `nothing_tests_it` | No test bounds the word. `reason` is then where it comes from: `passed_in`, `carried_around_loop`, `read_from_memory`, `returned_by_call`, `one_of_several_values`, `computed` or `constant`. |
| `word_written_twice`, `shared_edge` | The function has a shape that the pass does not read. |
| `search_limit` | The pass gave up. |

`loops` tests a whole range before a loop and gives the loop a copy without the checks:

| `why` | |
|---|---|
| `copy_for_refused_range` | This is the loop that runs when the range does not fit. |
| `task_steps_not_counted` | The loop is in code that can wait, and its count does not say how many steps the task took. |
| `loop_may_change_memory`, `holds_inner_loop`, `loop_too_large`, `result_used_after_early_exit`, `packed_numbers_in_body`, `loop_kept` | A test before the loop would do, but the pass does not copy such a loop. |
| `range_not_known_before_loop`, `first_turn_leaves`, `no_comparison_to_save` | A copy would not start, or would save nothing. |
| `loop_not_counted`, `index_not_counted`, `operand_not_counted` | The loop has no count, or the word does not follow it. |
| `limit_changes_in_loop`, `limit_may_change_in_loop` | The loop changes the length it tests against, or may do so at `known_until`. |

When both passes refused a check, the row has the reason of `loops`, unless `reuse` dropped a
fact. `reason` is `no_pass_looks`, and `pass` and `why` are null, where no pass asks for the
fact, as for every divisor. `in_loop` under `cost` is true for a check that runs on each pass
of a loop. None of this says how often a check ran.

A `direct_spill`, `direct_reload` or `direct_register_copy` row stands at the expression that
computed the value, not where the value is moved. No fact is missing, so it has no `fact`: the
reason is what register allocation recorded when it gave the value no register. `count` is the
number of instructions in the code, not how often they ran, and `emitted` covers just those.

| `outcome` | `reason` | Why the value moves |
|---|---|---|
| `missed` | `registers_full` | Every register it could have holds another value needed at the same time. |
| `missed` | `registers_full_across_call` | The same, among the few registers that keep their value across the call at `known_until`. |
| `required` | `call_takes_register` | It has a register, which the call at `known_until` may change. |
| `required` | `release_or_handler_takes_registers` | A release, or a call that opens a handler, keeps no register. |
| `required` | `growth_takes_vector_registers` | A list may grow at `known_until`, which changes the vector registers. |
| `required` | `task_may_pause` | The task may pause, and its registers go to another. |
| `required` | `saving_a_register_costs_more` | The function would have to save a register for its caller first. |
| `required` | `paths_use_different_registers` | The loop's next pass expects the value in another register. |
| `required` | `operation_needs_another_register` | The instruction takes its operand in a fixed register or overwrites it. |
| `required` | `moves_between_register_files` | The value goes between a general and a vector register. |
| `avoidable` | `register_already_holds_it` | The target register already holds the value. |

A load that an instruction makes as one of its operands counts as a reload. Moves that put
arguments and results where a call expects them, and the registers a function saves for its
caller, have no row. `direct_cost` counts them for the whole function.

`fact` is what the compiler would have had to know to remove the cost, when the build says so.
`needed` names it. `state` is `never_proven`, `dropped` when the compiler knew it and `pass` lost
it, or `not_used` when it was known to the end and `why` says what kept it from being used.
When `pass` is null, no pass asked the question: the report found it by following the value
through the finished code. A `required` row has no `fact`, except a check's.

| `needed` | The cost goes away if |
|---|---|
| `built_in_place` | the call writes its result where it is stored, not in a temporary first |
| `source_not_used_again` | the original can be moved |
| `source_unchanged` | nothing changes the original while the copy is in use |
| `bytes_read` | only the bytes that are read are written |
| `stays_in_body` | the memory never leaves the function, so its frame can hold it |
| `largest_size` | the most the memory will ever hold is known, so the frame can hold it |
| `length_before_growth` | the final length is known before the list grows |
| `room_left` | the list is known to have the room that was reserved |
| `owns_nothing` | the value is empty when its release is reached |

`built_in_place` is the question of the `forward` pass, and `why` is its answer:

| `why` | What kept the temporary |
|---|---|
| `shared_temporary` | Something else uses the temporary. |
| `short_reload` | It is shorter than three words, or some of it is not read back right after the call. |
| `reused_reload` | A word read back from it is used more than once. |
| `store_shape` | The words are not stored one after another in the frame or in the caller's result. |
| `no_single_store` | The words do not reach one store on every path. |
| `observed_output` | Code after the store may still see the destination. |
| `slot_overlap` | The destination may overlap the temporary or another argument. |
| `clobbered_destination` | Code between the call and the store uses the destination. |
| `unsafe_failure_path` | A failure in between would show a half-written destination. |
| `conflicting` | It would have worked, but another call took the same place. |
| `isolated` | The build asked for this call to be left alone. |

`reason` gives the decision in one word. For a refused call, `refused_at` is the expression
in the callee that stopped it. `inlined_at` is the chain of calls that a function was
written into, outermost first.

Each JSON row keeps two objects apart. `static` is the compiler's estimate, with
`copied_bytes`, `needed_bytes` and `requested_bytes` for one execution, and `count` places
in the code. `dynamic` is what the capture saw at the addresses in `emitted`: samples in
those instructions, samples with their callees, and sampled allocations. A null is
unknown, never zero. `dynamic` is null when nothing was captured, and `emitted` is null
when the file cannot place the instructions: for a row about a whole definition, and for an
expression with no instruction of its own in the finished code. A size that the kind does not have is absent.
Two rows at one expression share its instructions, so `own` and `with_callees` do not add up
over rows. `exclusive` does. It gives each sample to one row at most, the first that the
stack meets from its leaf. Where rows overlap, the one with the fewest instructions gets the
sample, then one that is all of the expression's work, then the one the program could avoid.
A check or an update is a few of its expression's instructions, so it gets a sample only where
no other row has the same ones. Those rows and a call that was not inlined or resolved get
only samples in their own instructions, because the callees would run either way.
Samples multiplied by a static size are not traffic.

`prof costs --json` also reports `/result/result/unclaimed_by_function`. Each row gives
`function`, `samples` and `period` for primary-event samples whose stack has no
`exclusive` claimant or whose claimant has outcome `required`. This is the remainder
when the cost miner sets required work aside. A required row keeps its own `exclusive`
counts. Add these function totals only to the exclusive totals of **non-required**
rows. A caller that claims a sample counts exactly once, even if a filter or the row
limit hides it.

The function is the sampled leaf's definition path, falling back to its instance label
and then its symbol name. An unnamed or missing leaf, an incomplete stack or a stack
the query cannot finish walking contributes no function row. Its weight stays in the
capture totals. Neither a caller nor a file and line can supply a missing name. Static
inputs and summaries without raw samples give an empty array.

The array covers the capture before `--filter`, ordered by descending period and then
ascending function name. It has its own `--limit`. `unclaimed_by_function_truncated`
says whether more functions were left out. Their weight stays in the remainder.

`hirsel prof run` and native Linux `hirsel prof exec` accept up to four
`--count FILE:LINE[:COL]` positions. With `exec`, supply the matching
`--debug PATH` from a build with `--prof-markers`. Hardware breakpoints
count visits to the first emitted instruction. Several costs may share
that instruction. Adding those counts would count the same visit more
than once. A copy of known
size then also has `copied_bytes` under `dynamic`. Each execution stops the thread, so do not
compare the times of a counting run. Without `--count` nothing is counted, and a host that
cannot count says so in `warnings` and leaves `executions` null.

### Export

`prof export --format pprof` writes an uncompressed pprof protobuf to the
requested path. It preserves mapping addresses, inline frame order and one
value per event. Values that exceed the signed
64-bit fields in pprof are refused.

`prof export --format folded` writes folded stack text for flame graph
tools. It emits one `root;...;leaf weight` line per distinct stack of the
primary event. The weight is the stack's summed sample period, and lines
are sorted by stack. Frame labels match `prof top`. Inside a label, `;`
becomes `:` and line breaks become spaces. With `--mem` the weight is the bytes
observed in allocations made by the stack, and the capture must have recorded memory. As with CPU
stacks, an incomplete one starts where its unwind stopped, and the format has no place to say so.
The counters `mem_stacks_truncated` and `mem_unwind_failed` of `prof summary` tell how many there are.

## Runtime archives

The default runtime archive compiles out runtime profiling.
`core-product --install` and `std-product --install` take `--prof-runtime ARCHIVE`
and `--prof-recording-runtime ARCHIVE` to register the profiling and combined
profiling/recording archives for each target. `hirsel env` lists both paths and
`hirsel --version` reports their content identities.

The recording entry reads and clears recording environment variables
even when there is no recording destination. Live profiling can use the
profiling archive without paying for that startup path.

The chosen archive's content identity participates in native object, release
part, release std and executable assembly cache keys. Runtime archive
selection preserves semantic code addresses and `hirsel_code_revision`.

## Task, host-stack and I/O observations

On Linux x86-64, `hirsel prof run --tasks PACKAGE` records tasks with a separate
runtime from the installed kit. To record the same program in several runs, build it
once with `hirsel build PACKAGE --prof-markers -o app` and run
`hirsel prof exec ./app --tasks --out run.hprof` with a new output file each time.
`prof summary`, `prof tail`, `prof units` and `prof stages` read the records. The
recorder stays idle without `--tasks`. The package's entry must take `Tasks`.
`prof run --tasks` refuses before the program starts when

- the kit has no such runtime, as on ARM64 Linux, or its file is missing or changed.
  The ARM64 recorder is built from the same source and was tested only in an emulator.
  macOS has no `prof run`: it refuses `--tasks` by name and says what works there.
- the entry takes no `Tasks`, or takes `Exec`.
- `--mem` is also given, because it links a different runtime.

The program's arguments, output and exit status are its own. Records lost during a
run are counted and reported as lost.

Task profiling records task lifetimes, state and dispatch intervals, measured wakes,
host-stack intervals and provider I/O operations. A task row has a
scheduler-local runtime ID and a profile-wide ID. A causal edge records
the witnessed source, destination and object. Timer, external and unresolved
wakes end the measured chain. Latest reads and publishes do not park.

A `--tasks` program writes its runtime records into shared memory that `prof` makes
before it starts the program. All 104,832,144 bytes (about 100 MiB) are present from
the start, on top of what the program itself uses. The size is fixed. When the machine or
its container cannot give that much, `prof` says so and does not start the program. The
memory outlives the program, so a run that crashes or is killed still gives a profile
of everything up to its end.

The memory holds:

- rows for 8,192 tasks. When a later task needs a row, it takes the one of the task that
  ended first, whose times and counts are added to the
  totals of all such tasks. A task that has not ended keeps its row, and a task that
  finds every row in use is counted as a lost task record.
- the latest 1,044,480 queue posts and claims, in 4,096 blocks of 255. A worker fills
  one block at a time, so the oldest of a busy worker can go first.
- the totals of 1,024 workers, the most that `build.workers` can ask for. A machine with
  more CPUs can start more by default. Their totals and the rows of their queues are
  counted as lost.
- a 4,096-byte tail for each of 256 threads. Every complete event becomes visible in
  shared memory before the writer returns. Further threads count their attempts as lost.
- 1,024 segments of 65,536 bytes each. Writers move whole batches from their tails to
  the newest segment. A new segment replaces the oldest whole one.

A long run keeps its newest batches and counts exactly how many older records it
replaced as `evicted`. Recording goes on after the memory is full.
Compared with a recorder that stops there, each further request of a small HTTP-like
load cost 2.9% more instructions.

Each thread that records has a sequence number, from zero, and counts what it tried to
record. The reader subtracts the events in both the ring and the tails from that count.
An interrupted write is lost at its own timestamp, even after the ring wraps.
`runtime_loss_footer` holds the result for each thread, including zeroes, keyed by
stream ID and file ordinal.
`worker_coverage` separates losses by writer sequence and category even
when a thread ID recurs.

`runtime_trace_complete` is 1 when the program ended by itself and no task was lost.
It is 0 after a crash or a kill, and the counts of missing records are exact then too:
at most the one record that each thread was writing is counted as lost. Compare
`runtime_workers_expected` with `runtime_workers_observed` for coverage and
`runtime_workers_retired` for retirement. When a capture does not say how many records
it lost, those totals have no `run_meta` key, and
JSON quality gives them as null. Without a runtime stream, task, join and memory collection
are disabled. `run_meta` and JSON quality expose `cpu_enabled`, `tasks_enabled`,
`joins_enabled` and `memory_enabled`. CPU refers to the sampling event
actually selected. An absent key means unknown.

Two different things can happen to tasks when a run has more than 8,192.

`earlier_tasks_missing` is true when newer tasks took the rows of ended ones. JSON
quality, `summary` and `tail` say so. `prof units` gives the totals of the replaced
tasks in `replaced_tasks`: how many, their CPU, ready and waiting time, allocations and
bytes. `tail` withholds its percentiles, because a replaced task has no single time.

A program that stops while a row changes hands can leave part of that one task out of
the totals. `totals_is_minimum` in `replaced_tasks` is then true, and `summary` says so
in its text and in `replaced_tasks_is_minimum`. Both are true whenever tasks were replaced
and the program stopped before it finished its recording: `runtime_finished` is 0. That is
so after a crash, a kill or an exit from foreign code, whatever the exit status. A program
that returns from its root has joined its other threads by then, so its totals are exact.
The count of replaced tasks is exact in every case.

`later_tasks_missing` is true when a task found every row in use by tasks that had not
ended. What it did later is not counted. So:

- Every count of lost records is a minimum. Beside each count, a field named after
  it with `_is_minimum` is true, or null when the count is unknown. Counts of
  omitted and evicted records and of lost CPU samples stay exact.
- The timeline and the results of `summary`, `stages`, `units`, `losses` and `tail`
  carry the same field. The text forms say so too. The tables cover only the recorded
  tasks.
- What the missing tasks could change is withheld: the ranking of `prof summary`,
  the percentiles, minimum and maximum of `tail`, `durations`, `request_latency`
  and `task_waits`, and the `rank` in `limits`.

[Rolling evidence](#rolling-evidence) counts each lost record, so its counts are exact.

`runtime_events_lost` sums received footer totals. The located counts
`runtime_tasks_lost`, `runtime_joins_lost`, `runtime_memory_lost` and
`runtime_cpu_lost` come from gaps. The loss ledger keeps the gaps received
before a truncated end. With all workers accounted for, `mem_records_emitted`
sums producer attempts and `mem_records_lost` subtracts received records
from that sum. Otherwise only observed memory drops are reported and
the attempt count is absent. Observations take no scheduler turn and add
no tape event.

### Rolling evidence

A rolling capture records tasks as any other `--tasks` capture does, in the file described
below. The profiler reads that file after the program ends, so only the final profile has tasks.

With sampling, each save includes only CPU samples through `snapshot_ns`.
The profiler resolves stacks into the same thread, mapping, callsite and
`cpu_sample` tables as a full run.

Linux arms per-CPU user `cpu-clock` events at exec. Samples wrap independently of the thread and
mapping records, which are never replaced. One perf ring per CPU carries
samples, mappings and thread records, so a loss the kernel reports counts in
`samples_lost`, as in `prof run`.

`cpu_status` is `disabled`, `unavailable`, `empty`, `sampled` or `partial`.
For a requested sampler, `cpu_requested_hz` and `cpu_recorder_bytes` record
the requested frequency and reserved bytes. `cpu_pin_ns` records when the
profiler froze the CPU evidence. `cpu_first_ns` and `cpu_last_ns` bound
retained samples when present. `cpu_samples_evicted` counts overwritten
samples through the pin and `cpu_evicted_through_ns` bounds their latest
timestamp. `cpu_samples_dropped` counts reported perf losses.
`stacks_truncated` counts truncated retained stacks.
Neither an empty interval nor a gap establishes a wait.

`snapshot_trigger` is `periodic`, `manual` or `incident` for a save and `exit` for the final
profile. A program that a signal killed leaves the final profile with `runtime_trace_complete=0`.

Sequence −1 pools the writers that got no row of their own, and `runtime_workers_pooled` counts
them. Gap bounds are conservative extrema over each cause and category.
With all writers observed, `runtime_events_attempted` equals retained plus
evicted plus dropped plus omitted. A missing footer leaves attempts unknown. `runtime_events_lost`
sums dropped and omitted. Unit totals remain cumulative since capture start.

The task recording is one file of fixed places, all values little-endian. A launched
program, including one in a rolling capture, finds it through `HIRSEL_PROFILE`.

| Part | Place | Content |
| --- | --- | --- |
| Header | 0 | The magic `HIRSOBS8`, the file's size, how many task rows, queue blocks and event segments it has room for, then the times of the start and end and the counts, 568 bytes in all |
| Threads | 568 | 256 rows of thread ID, records tried and counters tried (u64 each). A further row holds the observer installation failure flag and the two counts for all other threads |
| Workers | 6,736 | 1,024 of 224 bytes: queue rows tried, thread ID, worker totals. One more counts the queue rows of all further workers and, 16 bytes in, those workers |
| Tasks | 236,336 | Rows of 352 bytes, then one more with the totals of the replaced tasks |
| Queues | after the tasks | Blocks of 8,192 bytes: open, rows, queue, number of the first row, then rows of 32 bytes |
| Writer tails | after the queues | 256 slots of 4,096 bytes. Each holds the latest attempt time, a publication word and up to 4,080 bytes of events |
| Events | after the tails | Segments of 65,536 bytes holding the segment number, bytes used and records |

An event record has a 28-byte header of timestamp (u64), thread ID (u32), kind and
word count (u16 each), byte count (u32) and thread sequence (u64). The all-ones
sequence denotes stream metadata or pooled evidence. Segment `n` is at place `n`
modulo the number of segments, and the first is number 1.

The tail publication word changes atomically. Bits 2 through 31 hold the published
byte length, a multiple of four. Bits 0 and 1 hold the parity of the number of events
and counters published by this writer since startup. Only one attempt can be in
progress per writer. A parity difference from the thread totals identifies its class.

During a flush the high 32 bits hold the intended end offset in the newest segment.
The writer holds the ring lock until it clears both the offset and the tail length.
If the program stops before the segment length reaches that offset, the reader takes
the tail. Once the length reaches the offset, the reader checks that the bytes match
and counts only the segment copy. During rotation an old segment remains readable
until the writer clears its length.

Before it runs any of its own code, the program checks that the file has this size and
layout, that no other program has used it, and that it is sealed against
shrinking, growing and further sealing. Otherwise it prints
`not started: HIRSEL_PROFILE=` with the path and the cause, and exits with 103. Without
the seals, another process could cut the file short, and the program's next record
would end it with a bus error.

The recording belongs to one process. C code can fork without starting another program, and
the child has no copy of that memory. It can run C code and exit, but it ends with a
segmentation fault if it returns into Hirsel code that records something.

Import refuses any record kind outside this table:

| Kinds | Records |
| --- | --- |
| 1–5 | Task (unit, task, parent unit, parent task, return address of the call that started it), State, DispatchBegin, DispatchEnd, Wake |
| 6–7 | HostBegin, HostEnd |
| 8–11 | IoBegin, IoCallback, IoPending, IoEnd |
| 12 | Mapping |
| 13 | CpuSample |
| 16–23 | Alloc, Peak, BudgetScope, ScopeStack, MemoryMeta, SlackMember, ResidentSnapshot, ResidentMember |
| 24–29 | Mark, Link, UnitState, Counter, Gap, UnitTime |
| 31 | Snapshot (trigger, request, begin, threshold, budget, charge, pooled count, active pooled count, missed watches) |

Import refuses every unassigned kind. A new record kind needs a new layout
version, because an older reader refuses it. There is no reader for older layouts.

A capture file is untrusted input. A damaged one is refused, or read as far as
it goes and marked: `quality.verdict` is not `healthy` and a warning says what
is missing. Reading never crashes, and its memory stays in proportion to the
size of the file. Import refuses:

- a record whose word count or payload does not fit its kind, and a `Snapshot`
  outside a rolling stream;
- a runtime or kernel record timed before the capture began, and in a finished
  `prof run` a kernel record timed after the program ended;
- a recording whose size is not the one its header states, a segment or block used
  beyond its end, a segment out of its order, a task or queue row numbered beyond the
  count, and a thread that kept more records than it tried;
- a gap timed after the program's end, and a span that ends before it starts;
- a kernel sample that disagrees with its frame about time or thread, or that
  leaves bytes over;
- a kernel sample file or allocation record file longer or shorter than its
  recorder left it, so none can lose, gain or repeat a record. The recorder
  states each length when it finishes the capture or publishes a live snapshot;
- sample weights, spans, IO, gap, thread or allocation figures too large to add
  up. Stage, counter and Unit totals too large to add are an error of the query
  that adds them.

An end without a beginning, a second beginning before the end, a reused open
IO token and, when no gap explains it, a named task without a Task record each
count in `runtime_unpaired_events` and warn `unpaired_runtime_events`.
A changed value that is still possible, such as another sample weight, is not
detected: the streams carry no checksum. For the same reason a kernel record
replaced by another valid one of the same size is not detected.

For a host-stack sample, import pairs the thread ID and monotonic timestamp
with the calling task and source site in `host_stack_interval`. Every other
sample takes the task of the unique closed `running` `task_slice` that covers its
timestamp on the same thread, so a task that moves between workers is
attributed on each worker it ran on. A sample outside every closed running
slice keeps a null `task_id`. The launch
records executable mappings from `/proc/self/maps` before program operations.
Live profiles use perf mapping records for libraries loaded by audited C.
If sampling fails, the profiler tries a mapping-only perf event. If that also
fails, only the startup mappings are available. A user PC outside the known
mappings has status `unknown_mapping`.

`io_op` records the request's site, delivered byte count and error. Time spent
in the wait, issue, resume, deliver and abort callbacks contributes to
`callback_ns`. Time waiting for readiness or a deadline contributes to
`pending_ns`. The total operation interval can also include scheduler delay.
A begin whose token belongs to an operation still open starts a new one. The
earlier operation stays open with the time recorded for it so far.

## Joins, stage intervals and Unit states

The profiling runtime ties work to bounded numeric IDs. An ID names a
request, Unit, task, batch, journal group, sync, durable prefix or reply and
carries no arguments, keys or labels. The vocabularies of entities, stages,
Unit states and causes, counters, outcomes and drop causes are fixed, and
import refuses any other code. The default runtime archive compiles out every emitter, so an
ordinary build pays no allocation, wake, timer or wire field for them.

| Record | Words |
| --- | --- |
| Mark | stage, edge (`point`, `begin`, `end`), entity kind, entity ID, width, bytes, outcome, optionally followed by the marking task's ID and 21 running totals |
| Link | member kind and ID, container kind and ID |
| UnitState | Unit, state, cause, pending eligible work |
| Counter | counter, entity kind, entity ID, value |
| Gap | cause, count, first and last affected times, category |
| UnitTime | Unit, state, cause, nanoseconds and entries since the capture began |

Runner HTTP relay counters on a batch are `http_relay_depth` (55, pending positions),
`http_relay_wait_ns` (56, age of the oldest pending position at the offer),
`http_relay_batch` (57, positions posted) and `http_relay_refused` (58, overload
refusals). A held offer reports zero posted. Depth and age are samples. A refusal
before the relay takes the Ask has no batch and reports zero depth and age.

A begin and the next end of the same stage and entity form one
`stage_interval`, whichever workers recorded them; `begin_tid` and
`end_tid` keep both. The end's width, bytes and outcome describe the
interval. A point is an interval of zero length. A begin without an end is
`open`, a second begin before an end leaves the first `reopened`, and an end
without an earlier begin is `missing_begin`. An interval spanning a window
in which a writer missed or evicted timing marks is `gap`, because its edges may belong to
different intervals. Such rows have no duration and contribute to no
summary. Import orders records by the per-process
monotonic clock, so an end stamped before its begin on another worker is
reported as `missing_begin` followed by `open`, never as an interval.

`entity_link` records membership: a request in a batch or journal group, a
group in the sync that made it durable, a sync in the durable prefix it
released, a reply in its request. A request can join several groups, for
example after a rollback, and one sync can release many groups.

Three wait stages cover the time a request spends between its own stages.
`seal_wait` on a batch runs from the flush of the batch, or from the start
of a turn outside a batch, until a sealed journal group takes it. While a
cut runs on the Head, `cut_wait` covers each batch staged since the last
seal other than the batch whose commit owns the cut, so a request held back
by another commit's cut joins that cut explicitly rather than by
overlapping it. `log_issue` starts before the Head publishes the final group
message and ends when the Log Unit takes it. `release_wait` runs from the
Log Unit's acknowledgement until the Head takes it. For a single group the
wait belongs to the sync. When groups share a sync, each group links to
that sync and directly to its own durable prefix. Each acknowledgement's
wait belongs to its prefix so the other group cannot inherit its release.

`limits` ranks the stages by `busy_ns`, the time with at least one interval of
the stage in progress. Overlapping intervals count once there, and `summed_ns`
adds their lengths up instead; the two are never added together. A sync of
width 40 adds its time once. An `open` interval counts in both through the end
of the capture, and in `open_intervals`. It does not when task or timing
records were lost after it began, because its end may be among them. Such an
interval, like an `unopened`, `reopened` or `gap` one, is in
`unsure_intervals` and enters neither time. At its widest it would raise the
busy time to `most_busy_ns`. `rank` is null when that could move a stage past
another. `occupancy` is over `join_window_ns`, the length of the capture. The
costs per item and per interval are null for a stage with any interval that is
not closed.

`durations` summarizes each `(stage, entity_kind)` pair's closed intervals, with
their lengths added up in `total_ns`, and counts the rest in
`boundary_intervals`. The minimum, the nearest-rank percentiles and the maximum
here and in `request_latency` rank every interval. One that is not closed
counts as at least its time so far when it is `open`, and otherwise as of any
length. A value that such a length could change is null.

`request_stage_span` splits each closed `request` interval among the closed
intervals of the request, its members and the transitive containers of
both, clipped to the request. At each instant the covering interval that
started last owns the time, then the one that ended first, then the stage
whose name sorts first. Time no interval covers is `unattributed`;
attribution never crosses a missing boundary. `request_latency` ranks the
requests by duration, and `tail_stage` sums the spans of the requests at or
above the nearest-rank p99 by stage. A faster request with the same ID is not
one of them. One sync appears in the latency of
every request it released and once in `limits`.

The `observation` that opens the result says whether the capture recorded
marks, links and counters at all. Its `status` is `observed`, `partial` or
`not_observed`. Records known to be lost are counted in `missing_records`
before anything is attributed, and make the status `partial` and every total a
lower bound. `stream_complete` is false when the record stream ends early,
lacks a worker's footer or lost a task. More records than that may then be missing, and
`missing_records_is_minimum` is true. When the status is `not_observed`,
`missing_records`, `missing_records_is_minimum`, `stream_complete` and every
stage, join and counter table are null. An empty table therefore always means an observed
zero. The text output says the same in words.

`prof stages` also returns seven derived tables computed from the profile:

- `linked_waits` follows membership from each request and its members to
  their containers. A wait reached through several paths appears once per
  request. `overlap_ns` clips a closed wait to the request. Concurrent waits
  can overlap. Use `request_stage_span` for an exclusive split. Within each
  request and wait stage, `slack_ns` measures how much earlier the wait
  ended than the last observed end and `latest_count` includes every tie.
  Membership alone cannot establish that the request needed every branch.
  Missing boundaries, reused request IDs, possible missing links and
  unknown coverage qualify the request and withhold the comparison. A
  later located gap leaves earlier closed requests observable. Loss in
  a different category leaves the wait comparison intact. A null
  interval ID means no linked wait was observed. This table requires
  a runtime stream with writer coverage metadata.
- [`interval_costs`](../../core/hosts/prof_image/prof_query_joins.hirsel)
  gives each service or wait interval once. `attributed_requests` and
  `attributed_ns` report the exclusive spans assigned to it. An interval
  without an attributed span keeps both fields null.
- [`resource_totals`](../../core/hosts/prof_image/prof_query_joins.hirsel)
  sums observed CPU sample periods by event, allocation counts and bytes
  by kind, counter deltas by name, closed wall durations by stage and
  exclusive wait exposure by stage. The observation count counts input
  rows, including aggregate rows for memory. Missing groups supply no
  measurement. The totals cover recorded rows only. Consult the loss
  ledger before comparing them. CPU samples and callsite allocation
  summaries carry no request membership. Separate totals can describe
  the same work and must not be added together.
- [`interval_allocations`](../../core/hosts/prof_image/prof_query_joins.hirsel)
  gives the blocks and requested bytes that the marking task allocated
  between the begin and end mark of one interval. Work on other tasks never
  enters the count, including tasks that the interval messages or waits
  for. `status` qualifies each row:

  | Status | Amounts | Meaning |
  | --- | --- | --- |
  | `exact` | counted | One task marked both ends. Zero means it allocated nothing |
  | `spawned` | counted | It also created `spawned_tasks` direct children, whose own allocations are excluded |
  | `spawn_unknown` | counted | Records lost during the interval may include a task creation |
  | `cross_task` | null | Different tasks marked the two ends |
  | `ambiguous` | null | A total ran backwards, or the task's times exceed the interval |
  | `event_loss` | null | No totals at a mark in a capture that lost records |
  | `unavailable` | null | No totals at a mark, as from a producer that does not sample them |
  | `open`, `unopened`, `reopened` | null | The interval lacks a boundary |

  Frees do not reduce the counts, which measure traffic rather than retention.
  Allocation records from `--mem` carry no task and stay separate.
- [`stage_allocations`](../../core/hosts/prof_image/prof_query_joins.hirsel)
  summarizes `interval_allocations` by stage and entity kind before the row
  limit. Totals, minimum, nearest-rank median and maximum cover the `exact`
  intervals only. `zero` counts those without an allocation, `qualified` the
  `spawned` and `spawn_unknown` ones and `withheld` every interval with null
  amounts.
- [`interval_usage`](../../core/hosts/prof_image/prof_query_joins.hirsel)
  splits the wall time of the same intervals by what the marking task was
  doing, longest first, under the same `status`:

  | Column | Time |
  | --- | --- |
  | `running_ns` | Thread CPU while the task was dispatched |
  | `off_cpu_ns` | Dispatched without CPU: preemption, a blocking system call, a page fault or the profiler's own lock |
  | `ready_ns` | Runnable, from creation, yield or wake until dispatch |
  | `receive_wait_ns`, `send_wait_ns`, `join_wait_ns`, `io_wait_ns`, `predicate_wait_ns` | Suspended for that reason until the wake. A joiner may be dispatched to look again before the joined task finishes, and `join_wait_ns` covers each of those spans |
  | `timer_wait_ns` | Suspended on a deadline until dispatch. Its end is recorded when the task runs again, so this includes any delay after the deadline |
  | `unsplit_wait_ns` | Suspended for another reason without an observed wake |

  The times are disjoint. `unaccounted_ns` is what they leave of
  `duration_ns`, so zero proves the split complete. `dispatches`, `wakes`,
  `socket_calls` and `socket_would_block` count the task's own events.
  `minor_faults`, `major_faults`, `voluntary_switches` and
  `involuntary_switches` come from the kernel's per-thread accounting while
  the task was dispatched, including faults the profiler causes. They are null
  when the kernel refused a reading. `retained_before_bytes` and
  `retained_after_bytes` give the live bytes the task had allocated at each
  mark, whichever task frees them, and are null after a lost retention lookup.
- [`stage_usage`](../../core/hosts/prof_image/prof_query_joins.hirsel)
  sums `interval_usage` by stage and entity kind before the row limit.
  `counted` intervals enter the sums and `withheld` ones do not. A column
  missing from any counted interval has no sum. Overlapping intervals of one
  task each count the shared time, so the sums can exceed elapsed time.

`prof stages` also computes `post_release` from existing tables without
changing `request` or `request_stage_span`. Each closed `request` joins its
reply unit through an explicit `entity_link` from `request` to `reply` (and
optional transitive `reply` to `reply` write-batch containers), then measures
post-release time from the end of `request` through the unique closed `output`
interval on that `reply` whose outcome is `commit`. Multiple requests may share
one batched `reply`, and a `reply` may span multiple `socket_write` intervals
across partial writes; each request's post-release window clips linked intervals
to `[request.end_ns, output.end_ns]` and partitions time disjointly across
in-request stages, post-release `serve`, `output` queue, `socket_write`,
inter-chunk write wait and residual time, alongside optional pre-Head arrival
markers. Missing, open, gapped, reused, ambiguous, inverted, abandoned, refused
or incomplete-coverage records stay unknown and withhold affected percentiles.

For each sent request, `arrival_ns` starts at the earliest observed pre-Head
mark. Each row in `requests` carries `status` and `arrival_status` (`observed`,
`unobserved`, or `unknown`), and splits `arrival_ns` into `socket_read_ns`,
`front_admit_ns`, `arrival_serve_ns` and `arrival_residual_ns`. A missing
stage is null. A marked stage with no exclusive time is zero. An incomplete
arrival leaves all four fields null without discarding a known Head-to-Sent
duration. At the report top level, `unknown_requests` and `unknown_by_reason`
summarize requests whose post-release window could not be closed;
`observed_with_arrival`, `arrival_unobserved`, `arrival_unknown`,
`observed_socket_read`, `observed_front_admit` and `observed_arrival_serve`
count arrival coverage across the full selected population (even when the
request table is truncated). `arrival_totals_ns` sums the observed arrival
stages under keys `socket_read_ns`, `front_admit_ns`, `serve_ns`, `residual_ns`,
`arrival_ns`, `request_ns`, `post_release_ns`, and `total_server_ns` (note
that the request row uses `arrival_serve_ns` and `arrival_residual_ns`). A zero
count leaves the stage unobserved. Without a socket read, `total_server_ns`
covers only the time from the first available arrival mark through Sent.

The scheduler keeps each Unit's time per state and cause in cycle-counter
ticks on the Unit and stores the totals as UnitTime records when the Unit
ends and at most once a millisecond before, so a capture writes no record
per turn. Each record holds the total since the capture began, converted to
nanoseconds against the monotonic clock; a later record replaces an earlier
one, so a lost record costs nothing once a later one arrives. `unit_time` keeps the last total of each Unit, state and cause and an `ended`
row when the Unit ended. `unit_time_breakdown` gives each state's time,
entries and share of the Unit's time. `unit_state_summary` pivots each Unit's
`unit_time` totals (`entries`, `total_ns`, `running_ns`, `runnable_ns`,
`blocked_ns`, `blocked_wake_ns`, `blocked_timer_ns`, `blocked_vacate_ns`,
`ended`). A Unit with no `ended` row is `unit_time` `open` in `loss_ledger`:
its time after its last record is unknown. `HIRSEL_PROFILE_TASKS=0` turns
UnitTime off with the task records.

`unit_state_slice` records the `running`, `runnable`, `blocked` and `idle`
slices Hirsel code reports through the `unit_state` marker, with their cause
and pending eligible work. UnitTime counts `runnable` from when a Unit is
queued, `running` from when a worker enters it,
`blocked` when it parks (cause `timer` with a deadline, `vacate` when its
stack was given back, `wake` otherwise) and ends the last slice when it is
done. The Unit ID is its pool key; a task's `unit_id` is its scheduler.
`task_waits` in `prof units` groups task spans by state and cause.
`ready` spans are caused by `spawn`, `wake`, `yield` or `unknown`, `waiting`
spans by the wait reason, and `queued` spans run from a post to its claim
under the name of the queue. `woken` counts the waits that one observed wake
ended. Several wakes at the instant a wait ended make it `ambiguous`; any other
wait ran until dispatch. `elapsed_ns` is the time with at least one span of the
group in progress, including `open` ones through the end of the capture.
`total_ns` adds up the closed spans' lengths and `open_ns` how long the open
ones had lasted. A `gap` span has no trustworthy end and enters no time.
Percentiles and the maximum rank every span and are null when an open or `gap`
span could change them. The groups cover the whole capture before the row
limit, longest `elapsed_ns` first.
`unit_state_breakdown` sums each state and cause and reports `pending_ns`,
the time spent with eligible work pending. `counter_rate` gives each counter
per second of the join window and per completed request.

A gap window counts the records one writer lost for one cause in one category. The
causes are `lost`, `omitted` and `evicted`. In a `--tasks` run, `evicted` means that a
newer record or task took the place. `lost` means that the record found no place: every
task row was in use, the record came from a thread past the 256th, or a kill came while
it was written. The category is `start` for tasks, `counter` for counters, which include
queue turns, `memory` for allocations and `events` for all other records, which are
counted together. A gap in `events` can hide any of them. A missing Link can
withhold attribution while leaving elapsed time intact.
`runtime_gap` holds the windows.
`loss_ledger` lists located gaps, interval boundaries, open waits and Unit observations, `unlocated` drops per footer,
`missing_worker` counts and `truncated` streams. Any non-empty `loss_ledger`
degrades `quality.verdict` with explicit warnings and surfaces in `prof summary`, `prof stages`,
`prof units` and `prof losses`.

Hirsel code can emit join records through `core.prof::{mark, link,
unit_state, count}` (`hirsel_core_prof_mark`, `hirsel_core_prof_link`,
`hirsel_core_prof_unit_state`, `hirsel_core_prof_count`). Each call is
`noalloc` and takes no step. Builds without runtime observation omit marker
calls and imports in every optimization mode. Unguarded arguments still
evaluate normally. Use a direct `if prof.enabled() { ... }` around work that
exists only for these records, including loops, counter updates and argument
preparation. Both arms are checked. Only the selected arm reaches native code.
Task or memory observation and profiling replay select the profiling runtime.
`hirsel prof run` builds with `--prof-markers`, which is part of the native
build identity. In that build the guarded arm runs, and with `--tasks` the
runtime records each marker. Elsewhere the else arm, or nothing, is selected.
The guarded arm cannot return, leave through `?`, break or continue past the
guard, wait, call `task`, or open a step bound. Without an else arm it cannot
move a value. Its steps are not charged to the task's step account.

For frame-pointer sampling with an external profiler, build with
`hirsel build PACKAGE --prof-markers -o app`. The diagnostic
build keeps a frame while `move_bytes` runs on x86-64 Linux and AArch64,
and while `fill_bytes` runs on x86-64 Linux. The next frame identifies
the calling function. Ordinary builds keep frames for Hirsel functions
while leaving these low-level memory helpers frameless.
For an existing Linux binary, use `hirsel prof exec` and
`hirsel prof callers FILE.hprof move_bytes` to inspect the call sites.

For transient IDs use `prof.Word` in a field or variant payload. Initialize it
with `prof.word(id)` and read it with `prof.value(word)`. It holds one `u64`
when observed and occupies zero bytes otherwise, when reads return zero.
Keep this representation out of persistent data and external interfaces.

## Tape replay

`hirsel prof replay --tape TAPE --out FILE.hprof` replays a `hirsel run --record` tape
once and writes an ordinary profile of that replay. It runs the image retained with the
tape, as [desk replay](../recording.md#desk-replay) does, with the same admission,
verdicts and exit statuses, on one worker and with no program grants or live providers.
`--state DIR` names the release store and `--entry DEFINITION` checks the recorded entry.

The profile holds the replay's [task observations](#task-host-stack-and-io-observations)
and one I/O row for each recorded clock operation. A row's length is the time the tape took
to answer, and it has no pending or callback time. All times are the replay's own, not the
recorded run's: a replayed sleep does not wait. The output says so, and the profile records
`timing_source` as `sealed_replay`. Replay observes no memory.

On Linux, replay samples user CPU time in the retained image with `cpu-clock` at the
normal default rate subject to the kernel ceiling. Run `hirsel prof top FILE.hprof` to
find the functions that spent CPU during replay and `hirsel prof annotate FILE.hprof DEF_PATH`
to see which lines ran. Sample periods are in nanoseconds. A short replay can end before
the first sample. If Linux refuses the event, the profile still holds the task and clock
observations and reports `cpu_status` as `unavailable`.

For a replay with truncated stacks and no loss or throttling, you can try a larger copy.
For example, if you used the default stack size, run

```sh
hirsel prof replay --tape TAPE --out deep.hprof \
    --set host.prof.stack_bytes=32768 --set host.prof.cpu_hz=99
```

These are the only two replay settings. Stack size defaults to 8192 bytes and must be a
multiple of eight from 8 through 65408. An explicit frequency must be positive and within
the kernel sampling ceiling. A larger stack copy puts more pressure on the perf buffers.
Check `samples_lost`, `stacks_truncated` and `unwind_failed` in the new profile. Neither
setting changes the arguments or grants of the replayed program.

Only a `Sealed` replay writes `FILE`. Any other verdict, and a tape that is refused, leaves
no profile. Neither the output nor the profile holds a recorded answer.

## Task latency

`hirsel prof tail` counts completed tasks and tasks censored by a missing
start or end. The p50, p95 and p99 are nearest-rank percentiles in
nanoseconds over the lifetimes of every task whose start was seen. A lifetime
runs from task creation through its end. A task without an end counts with the
time it is known to have lived: to the end of the capture, or to its last record
when records were lost. `at_least` names the percentiles such a task could
raise. With no known start, the percentiles are null. They are also null when later
tasks are missing, and `withheld` then says why.
The result includes measured causal edges, the count of wakes whose source
does not identify an observed task and any truncation from `--limit`.

For the task with the latest observed completion, `critical_wait` explains its longest
closed waiting or provider slice. Equal waits prefer the earlier start. A tie for last
completion, missing tasks, conflicting slices on that task or no eligible wait gives
`withheld`. This is one stall on the way to completion. The duration says nothing about
how much faster a change would make the program.

Each row in `links` names a wait and its measured wake. Follow `parent_slice_id` to see
which outer wait it belongs to. The same evidence rules as the timeline apply. Only a
unique task wake at the wait end lets the query examine the waker's activity in that
window. A nested wait must end strictly before the outer wake. The query clips each
nested wait to its parent and counts its time there alone. The `exclusive` figures
across links sum to `wait_ns`. The top-level totals cover even links hidden by `--limit`.

`running_ns` is elapsed time in a running slice and can include time off the CPU.
`ready_ns` is time ready for dispatch. `external_ns` covers waits ended by a timer,
cancellation or network event. Gaps, unresolved wakes and conflicting records contribute
to `unknown_ns`. Use the slice and wake IDs to check the chain in `prof timeline`.

`io_sites` groups `io_op` rows by runtime site and provider operation.
Each row counts operations, open operations without an end, ended operations
whose interval crosses a task gap (`incomplete`), errors, cancellations
before issue and the sum of the outcomes' `written` words (bytes for writes,
an operation-defined word otherwise; null once the sum exceeds u64). It sums
`pending_ns`, `callback_ns` and the begin-to-end time of ended operations as
`total_ns`, and names the
longest ended operation's duration and task. An operation with a nonzero status
was cancelled. Any other with a nonzero error tag or code failed. `host_sites` groups
`host_stack_interval` rows by site with interval, open, incomplete and
distinct task counts and the same total and longest-interval columns. Both
tables sort by `total_ns` descending, then by site, and are capped by
`--limit`. A site is the runtime's numeric source-site word.

[The timeline](#offline-timeline) pairs a waiting or provider slice with the unique wake for its
task, time interval and object. The wake that ends a wait has the same time as the end of the wait
and the start of the ready time, and that is not a tie. Missing or ambiguous wakes, timestamp ties,
external wakes and capture loss appear in `boundary`. An open wait has a null end and
`open_wait`. Task gaps intersecting the slice through its next state yield `event_loss` or
`evicted` and withhold the wait duration. The `boundary` on task slices,
host intervals and I/O operations qualifies the observed endpoints.
A wake can come from any worker. Missing retirement evidence or unlocated loss
yields `incomplete_trace`.

`hirsel prof summary` follows the wakes from task to task to find
[what decided the elapsed time](#the-largest-removable-cause). Replay profiles report
replay timings. Inspect bounded windows with `hirsel prof timeline`,
`hirsel prof tail`, `hirsel prof stages` and `hirsel prof view`.

## Offline symbolization and check-removal residue

Three `hirsel prof` subcommands work offline without reading a `.hprof`
file. `hirsel prof builds REPORT.json...` reads saved `hirsel build
--json --report-phases` responses and the JSON files that `--metrics` writes.
For a [GPU check or build](gpu.md#source-cache-and-profiling), the report
identifies the product, stage, entry and origin. Compare the same entry and
product across requests. A disk hit skips the backend. A signed remote hit
still includes the lookup and transport and may populate the disk cache.
Use either `gpu_backend` or its child times when totaling the work.
Measure device submission and completion separately from compiler work.

To compare checks before and after an edit, run
`hirsel check --self-profile --metrics before.json`, make the edit, then run
`hirsel check --self-profile --metrics after.json` and
`hirsel prof builds before.json after.json`.

For a resident build, the request line shows dispatch, the wait for the
compile offer, setup and the inclusive resident call, even on an executable
restore. A separate planning line shows how long the resident spent preparing
the offer and whether it recorded fresh inputs or replayed a retained plan.
Replay can refresh edited files. Older reports omit this line. Planning
overlaps the wait, and the call includes compiler stages. Keep these times
separate. Subtracting planning from the wait cannot identify a queue or save.

Disk reads show the deferred index and saved lowering separately. A guard
change can prevent either read even when the member cache has the machine
code. Member hits split into the entry, hits without lowering and hits after
lowering. The last group includes members prepared ahead. Lowering calls and
direct encodes can occur even when every member was reused. Older reports
could put an encode count in `hir_lower`. Without the member-hit rows, the
command leaves the lowering call count unreported.

To investigate a slow edit, find its back-end process CPU time. The reader
uses the top-level `lowering_codegen` stage or adds the two top-level stages
`lowering_passes` and `codegen`. Mixed layouts, missing CPU readings, overflow,
lost trace events or lost waves leave the total unreported. The nested
`hir_lower` and `ir_optimize` clocks show elapsed time or summed worker time.

Look below these stages for the most expensive passes. The reader ranks
`passes[].ns` by elapsed time accumulated across visits and workers. A pass
can visit a body more than once. Its IR instruction counts cover those
visits. Rows without a clock follow the measured rows. Reports without any
pass clocks keep the visit summary. Clocks can overlap, workers can run in
parallel, and some work has no pass name. Adding pass times or subtracting
them from process CPU time cannot tell you how much work went unmeasured.

When reports include stages, `Stage changes` compares each build with the
previous one for the same program in argument order. It ranks the largest
absolute changes in each direction, up to three in user instructions and two
each in summed worker time, self time and inclusive elapsed time. The sign
shows the direction. Percentages use the previous reading. A rise from zero
says `from 0`. A change in measurement coverage, a new stage or a removed
stage appears separately from measured changes.

For example, `hirsel prof builds resume_edit.metrics.json edit.metrics.json`
can show the following change in user instructions.

```text
    source_parse/parse_serial  -3800400839 (-99.68%)  count 760 -> 1  instructions/item 5016120.60 -> 11850818
```

Here the stage did less work overall, even though each item cost more on
average. An item means one unit of this stage's `count`. For a nested stage
with two positive, comparable counts, the reader gives instructions or
nanoseconds per item. It skips rates for two single items and for `hir_lower`,
whose count changed meaning.

The instruction total uses only matching top-level stages with complete
readings and a representable sum. For inclusive measures, a changing detail
takes precedence over its identifiable parent. An elapsed interval that
repeats self time and a gap that repeats its parent's self time appear only
once. Worker time can overlap across threads. Keep these measures separate.

The stage tables show up to eight stages per measure, ranked by the largest
reading across the reports. Each column follows the argument order. The
parent and stage name together identify a row. Elapsed time, time summed
across workers, and user instructions have separate tables. A parent includes
its children, so adding rows can count the same work twice. A missing reading
prints as `unreported`. The report also shows any lost trace events, worker
waves and per-body rows.

A top-level `artifact_hit` stage can mean a saved check or a finished executable.
The metrics reader identifies an executable by a positive hit in the executable
cache. For a saved check it shows the reused bodies, zero rechecks, and the
counts for each named check when available. Named checks can share bodies,
so their counts need not add up to the total. If the evidence is missing or
conflicts, it leaves the kind unreported and keeps the measured counts.

For each build response the command prints the reachable bodies, the
declarations outside the standard library and the bodies it rechecked, in every package. Then each layer that reuses work has a line of its own, because no two count
the same things: the bodies the check rechecked out of all it rechecked or reused, with the
reasons and how many times it ran over a body; the call discoveries and probes lowering
replayed; the functions compiled out of all compiled or reused; and the bodies each compiler
pass visited and changed. Each reuse percentage is a share of one such whole. A number the
report lacks prints as `unreported`, never as 0, and a build that restored its executable says
so and has no such lines. The time of each phase and each kind of work inside the phases
follows, in total and per reachable body. When two
builds that reused no compiled body differ in reachable bodies, a last line gives each
phase's growth from the smallest to the largest, relative to the growth in reachable
bodies: 1.00 is linear, more is worse. Builds are numbered in
argument order. Each program in the report of an [App](app.md) build is one of them, named by
its key, and so is each program it bundles, named `KEY helper NAME`. `hirsel prof symbolize PANIC-LOG IMAGE` symbolizes a runtime panic log
against its exact executable (and detached debug data), and
`hirsel prof residue MODULE --inputs MANIFEST -o FILE -- FUNCTION...`
writes a tab-separated report of the runtime checks in the named functions and all they
call: whether planning `removed` or `kept` each one, and whether it is `implied` or `open`.
See the [CLI profiling reference](cli.md#cpu-profiles) for full option syntax and
outcome tables.
