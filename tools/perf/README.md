# Fleet transport on Boat

Run the private transport check before starting Fleet services. Use a clean
development checkout and a native `hirsel-perf` built from that checkout. Its
`boat` Exec profile must pin a read-only Boat CLI image and use the shared
ledger's data directory. Pass only that profile. Set `data` to that directory
and `perf` to the absolute path of the operator binary.

```sh
export HIRSEL_MAX_JOBS=2
revision=$(git rev-parse HEAD)
hirsel build tools/perf/clients --release --frozen \
  --entry local/perf_clients@1/probe/main \
  --grant Args --grant Stdout --grant Clock --grant Random --grant Tasks \
  --grant 'Net=UdpBind 10.0.0.0/8 38221-38222;UdpSend 10.0.0.0/8 38221-38222;UdpBind 172.16.0.0/12 38221-38222;UdpSend 172.16.0.0/12 38221-38222;UdpBind 192.168.0.0/16 38221-38222;UdpSend 192.168.0.0/16 38221-38222' \
  -o target/fleet-probe
digest=$(sha256sum target/fleet-probe | cut -d' ' -f1)
install -m 500 target/fleet-probe "$data/fleet-probe-$digest"
(cd "$data" && "$perf" "--hirsel-exec=exec.policy boat" \
  --executor boat fleet-transport direct "$revision" "$digest")
```

The operator reserves two included default machines through the live ledger.
Each has a 300-second TTL, no injected environment, no snapshots, monitoring
disabled and Boat-only ingress. It checks the probe digest locally and on
both guests, then records distinct boot IDs, the sender route and endpoint
observations. The probe sends a random 32-byte challenge directly between
private IPv4 addresses. Only supervision and evidence use the Boat API.
The receiver waits up to 16 seconds and each sender waits up to 3 seconds.
Use `overlay` instead of `direct` for a separate WireGuard probe. Both
directions must use the requested interface. No other transport can turn a
failed direct probe into a pass.

Success requires matching challenge digests at both endpoints and a failed
second exchange after the only listener exits. Exit 75 indicates unavailable
capacity or transport. A failed launch, incomplete observation or unconfirmed
deletion cannot pass. For a pending erasure, check the operation with
`boat --no-update --json deletion status OPERATION_ID`. A completed operation
must match the guest ID. Reservations without confirmed cleanup remain
charged until expiry.

Direct UDP remains blocked until a fresh direct exchange and withdrawal
pass. The `relay`, `mixed`, `degraded` and `shared` admissions report their
own missing private carrier or fixture before reserving any machines.
No topology inherits another's result. A transport check gives no verdict
on enrollment, recovery, co-located placement or installer qualification.

# Page-cold starts on Boat

Use the shared operator data directory and its pinned `boat` profile as
above. Build the opt-in entry in a clean checkout. Only this entry takes
the Process grant so that it can handle a stop while it owns a VM.

```sh
mkdir -p target
stage=$(mktemp -d "$PWD/target/page-cold.XXXXXXXX")
perf=$stage/hirsel-perf
cp -a --parents tools/perf core/vendor "$stage"
install -m 600 "$data/exec.policy" "$stage/exec.policy"
(cd "$stage" && hirsel build tools/perf/cli --package-store core/vendor \
  --frozen --release --entry local/perf_cli@1/main/interruptible \
  --dir "$data" --grant Args --grant Stdout --grant Stderr --grant Clock \
  --grant Tasks --grant Process --grant "Exec=exec.policy boat" -o "$perf")
(cd "$data" && "$perf" "--hirsel-exec=exec.policy boat" \
  --executor boat page-cold "$parent" "$change")
```

Each argument is a full source commit. Omit the second for one installation
or repeat the first to measure variation between identical builds. In
`$data/page-cold/COMMIT/` stage the release-built Linux x86-64 `hirsel`
and its `revision` file. Use only public kit inputs. For `docs search`
include the matching `hirsel-core-toolchain.json`, `hirsel-build.json`
and signed docs files `share/hirsel/docs/{manifest.v1,index.zst}`.
A missing set leaves the other results visible and exits 75. If every
kit has `toolchain/tasks-shell`, each also builds a tiny TLS program
before timing its start. It prints `ok` without opening a connection.

One new included VM uses the live perf ledger and Boat-only ingress.
The operator checks its inventory ID and boot ID, verifies file digests
and requires a disk filesystem under `/var/tmp` with 4 KiB pages.
It uses Perl with Time::HiRes and syscall.ph, taskset and binutils.
The runner pins CPU 0 and alternates arm and page order for 20 rounds.
Each start has a fresh compiler cache, working directory and output file.

| Case | Page counts in order |
| --- | --- |
| `version` | CLI, revision and any installation records |
| `compile-run` | Same, then package manifest and source for a program that prints 42 |
| `docs` | Same as version, then signed manifest and index for the query `spec/cli` |
| `tasks-start` | Linked program only, with system libraries inventoried separately |

Warm starts read every listed file. Cold starts sync those private files
and request eviction with `POSIX_FADV_DONTNEED`. Before starting the child,
`mincore` must show all pages resident for warm or none for page-cold.
A warmed image deliberately marked cold must fail before producing output.
The guest never clears the system page cache.

Keep stdout for the raw pairs, executable and dependency sizes, ELF layout,
major and minor faults, wall time and summaries. Disk bytes count Linux
child input blocks in 512-byte units. Unavailable accounting or a cold
zero is reported as `missing`. Treat noisy differences as inconclusive.
On completion, failure or a handled stop, check for the deletion receipt
and confirmed absence. An unverified deletion fails the command. The VM
has a 900-second TTL in case the operator itself is lost.

# Work the worker pool has no room for

`hirsel-perf boat overflow REQUEST [--machine default|large] [--now]` runs test work on one new
Boat guest when the worker pool stays full. `REQUEST` is the JSON itself:

```json
{"lane": "direct-pr", "root": "/abs/checkout", "files": "/abs/inputs.txt",
 "names": "SHA256_OF_FILES", "kit": "/abs/kit",
 "image": "SHA256_OF_KIT/hirsel", "seconds": 600,
 "parts": [{"cwd": ".", "argv": ["test", "compiler", "--exact", "PKG@1/MODULE/TEST"]}]}
```

`files` lists checkout paths, one a line. The caller first checks that each is a plain file below plain
folders of the checkout, because `tar` would follow a linked folder out of it. `names` is the SHA-256 of
the list it checked. The command refuses an archive with any other names, and any name that leaves the
checkout or belongs on this host. The guest checks both archives and the compiler image before
it runs a part. Every guest starts fresh, never from a saved snapshot.
`hirsel-perf boat overflow REQUEST --now` does not look at the pool. It is for measuring what a guest
costs, not for work.

It first looks at the test slot of every machine in the deployment's `pool`, each a `destination` and
a `known_hosts` path. With a free slot, or no machine that answers, it sends the caller to the pool.
It waits for a full pool as long as recent overflows took to pack, send, start and delete a guest, or
60 seconds before the first one. It sends the pool nothing itself, because a refusal from the pool
can also come after the work has begun.

The answer is JSON. With `parts`, the work ran, and each part has its exit code and output. Without
them nothing ran, `limit` says why, and the caller uses the pool. If there is an `id` too, the pool was
full and Boat had no room: call `boat resumed ID` when the pool has finished the work, so the ledger
keeps the delay. A failure after a part was sent is final. Never run that work again unasked.

A part must be a `hirsel test` run whose grants are only Clock, Random, Tasks and `Dir=.`. Tests that
need the network, host programs, secrets or another directory stay on their own host.

Before the start the whole time limit is reserved in the ledger, and what is left comes back when the
guest is gone. An overflow is refused when the included time is used up or reserved, at Boat's own
start and machine limits, and when it would take time or starts from the nightly windows.
`hirsel-perf boat spend` shows the included time left, what is held, an even daily use, and each
recent overflow with its times or the limit it hit. The even daily use refuses nothing.

# Comparing two commits

`hirsel-perf change PARENT CHANGE --host HOST` compares the compilers of two landed commits on real
programs: the Git client, the compiler, Store and the fleet simulator. It also has each kit's
sealed library checker check a small library, whose peak memory a published library's limit must
cover. It takes each commit's compile kit, building one that is not there yet, and needs full
commit names.

On its own the command measures what needs no quiet host: the compiler's own work counts,
instructions, program sizes and memory, for a cold build, a build after one edit and a run of the
program. `hirsel-perf change PARENT CHANGE --host HOST --timed` instead holds the box lease and
measures times, eight rounds for each program.
`hirsel-perf change PARENT CHANGE --host HOST --window WINDOW` runs one window alone, by the name
the report gives it. With no host named, each form reads the windows that have already run again.

Both compilers build the same sources with the same arguments on the same host: the parent's own
tree, and the Git client as it stood when the parent landed. Each side starts from its own new, empty
cache, and an edit goes on from the finished build of the same side. Every window is a comparison as
described below and keeps its own directory, `changes/PARENT-CHANGE/WINDOW-TIME`. `report.txt`
beside them joins the newest window of each kind.

Each row has one verdict:

| Verdict | Meaning |
| --- | --- |
| better, worse, same | both compilers were measured |
| noisy | the change lies within what the parent does by itself; run the window again |
| no verdict | a value is missing or refused, and the row says why |

The report opens with `CLEAN` only when every row is better or same. It then ranks what changed by the
least each figure can have moved, less all that a second copy of the parent moved. Time, memory and
size come before instructions and work counts, which only stand in for time. Noisy, refused,
incomparable and missing figures follow in lists of their own, each with its reason, and are never
ranked. A compile that takes more time or instructions names the phase that slowed most, a worse
size the packages that grew most, and memory that rose the interval and the cache that hold more.
The rest of the page shows where the change's compiler spends its time, which programs answer for
which use and what none of them covers, the commands that take the figures again, and each case with
its arguments, runs, stages and the functions that grew or shrank.

When the change refuses a program of its parent's, the window `own-PROGRAM` has it build and run that
program as its own commit has it. That tells a language that moved from a compiler that broke.

Every run of the command first runs its controls, five builds of one small program by the parent's
compiler. An identical one must come out as the same, and a slower, a larger and a hungrier one
each as worse. When one does not, the report opens with `UNPROVEN` and its other rows show nothing.

## The automatic comparisons

The controller's tick runs these comparisons by itself, a step at a time, from its `change` job.
`hirsel-perf change --next` takes the next steps by hand. Only revisions listed in the data root's
`qualified` file are ever compared, one to a line and in any order:

```text
# COMMIT timed, or COMMIT counted WHY
3feb8927775e202f71705945c2caf29f9d77a858 timed
4ff7624ddba2752a93030695fd4d831fa29a6a17 counted its times do not compare with later ones
```

Whoever clears a revision's kit adds its line. One that is `counted` gives work counts, instructions,
sizes and memory. It is never timed and never becomes the parent of what follows. Without the file,
or with nothing on main to compare the newest line with, the job says so and runs nothing.

The newest listed commit is compared with the last qualified one, and the report lists every
commit that lies between. The first parent is the newest `timed` one before it. A parent that is
taken off the list is replaced the same way.

Each window has three sides: the parent, the change and a second copy of the parent. A difference
that is no larger than what the second copy shows is `noisy`, never better or worse. The programs
are a Git client, the compiler, the store, a simulated fleet, a library check, and `service`, whose
WebSocket sessions write to one store and read it back for 4,000 cycles in one process. The host's
own Git must agree with the tree the client writes, and `service` must report every byte it wrote.

A window is read only as the one the comparison asked for. One that ran another commit, program,
input or setting, or used another compiler than an earlier window did, is `incomparable`, and so is
a program that printed something else. The report gives the reason, and such a window runs again.
`missing` is a figure nobody took, and `refused` one a side failed to give.

1. The windows that need no quiet host run on the build host, one program at a time. When both compilers wrote the same
   programs and no figure moved, the comparison ends there as `alike`.
2. The timed windows follow on the timing host, one program at a time under the box lease. None
   starts that could run into the nightly flight. A window that leaves a figure noisy runs up to
   three times.
3. When a figure is worse, the listed commits of the range are halved with the windows that showed it
   until none is left between. The `regression` came after the one commit named and by the other.
   What landed after the named commit is then compared with that commit, so a second regression in
   the range is named too.
4. A qualified commit is also compared with an older commit that stays, the anchor, in the windows
   that need no quiet host. Steps that each passed and together are worse end as `drift`. The anchor
   moves on after a drift or a named regression, and when its programs no longer build. Times are not
   added up here: the edit loop does that for its own.

| Ending | Meaning | The next parent |
| --- | --- | --- |
| alike | both compilers write the same programs for the same work | the change |
| qualified | every figure was measured and none is worse | the change |
| regression | the named figures got worse between two listed commits | the commit named, then the change, if their times count |
| drift | the named figures got worse in steps that each passed | the same, with a new anchor |
| unresolved | figures stayed noisy or missing, times prove nothing, or the change does not build the programs | the same parent |
| rebased | only the change gives a figure, or it builds its own programs and not the parent's | the change |

No comparison is made twice. The next one starts when a newer commit is listed, or when the line of
the last one changes. The board's "Compiler
changes" section shows the comparison under way and how the last ones ended, and
`changes/state.json` holds the same.

## The edit loop

For a single-kit measurement through executable output, see
[edit-loop](edit-loop/README.md). It pairs no-op builds with real source edits in
hjq, Codebase and Ramshoot and checks each answer byte for byte.

The `edits` job times what a developer waits for: the first answer of a check, one selected test and,
for the compiler's own source, a candidate that is ready to land. It compares an earlier commit with
the last qualified one, on the same sources, with `suites/workflow/compiler.json` and
`git.json`. It takes at most one window every two hours on the timing host, and none that could run
into the nightly flight. `hirsel-perf edits` takes the next step by hand.

A time starts at the edit, or at the rebase, and ends with the answer. The windows of two commits
are pooled. A median takes 20 pairs, each one run of the later compiler between two of the parent's,
and a 95th percentile takes 59 runs. A command that did something wrong gives no time, and one
whose test came from another source than expected does. The board's section gives each figure, or
says what it still lacks.

A figure is `slower`, `faster`, or has `no slowdown above` a size that is at most 5%. When a larger
slowdown would not show, the figure is `inconclusive` with that size, and windows are added up to 60
pairs or 30 windows. The earlier commit stays until a figure moves or a workload gives no pair, so
steps too small to show one by one add up.

Each window also runs every compiler command once more with its stages. `PARENT-CHANGE-stages.txt`
beside the report matches the two compilers' runs stage by stage: the main thread's time in each
stage without the stages in it, what no stage accounts for, the time of threads, and the work and
cache misses behind them. These times are never set beside the timed ones. A run that lacks a stage
it should have gives no pair, and a stage only one compiler has is not counted as zero. Which
compiler runs first alternates between windows. A difference takes 20 pairs, ten of each order, and
must be larger than what one compiler shows between first and second place. It says where to look;
the timed figures decide. Under each table are the runs it
comes from, and the file on the site that holds every command of their window.

## Compiler scaling diagnostics

Run from the source checkout with the same data directory the perf CLI uses.
The arguments after the data directory select the mode, repetitions (2–99), Linux CPU list
and store. The last argument defaults to `default`. Use `explicit` with cold or hit to require
an isolated `--code-store` and synchronous publication. The two configurations cannot be compared.

```sh
run=$(hirsel-perf edits --scale-script | bash -s -- "$KIT" "$(git rev-parse HEAD)" "$DATA" cold 3 0,2,4,6)
hirsel-perf edits --scale "$run"
```

`cold` builds the compiler with a new writable store each time. `no-write` reads a
formatted store containing no prior results. `hit` must restore the reference executable.
All three use the same output name, compare each image with an unprofiled release build
and run the image on the ordered-map source. The default `edit` workload measures no-op,
body and dependency changes across four generated package sizes. Parse reads alone count
as attempted reuse. An absent store that forced one-shot compilation is a failed comparison.

For a locally staged kit without a revision stamp, the report shows an unknown revision
and records the digest of its input manifest. A kit missing both identities is refused.
The report gives command wall and CPU time and the min, median, max and spread of wall
time. The compiler interval ends after foreground save work. Its time to link and post-link
drain partition that interval. Worker times can overlap, and a background save with no
observed end has unknown overlap. Wave skew is the difference between the longest and
shortest worker totals. Start spread uses the four longest recorded functions and is unknown
after dropped events. The trace keeps these measurements under `otherData`. The reader
rejects differences in workload, source, toolchain, jobs, CPU affinity or execution mode.

# Comparing variants with a parent

`hirsel-perf bracket DIR --host HOST` compares one to four variants with their
common parent on one benchmark host, in one window of at most 40 minutes. `HOST` is the id or SSH
destination of an enabled host in `deployment.json` that has a `remote`. `DIR` is below the ledger's data directory and holds:

```text
plan.json
bundle/arms/ARM/EXE         the executables, the same names in every arm
bundle/arms/ARM/EXE.json    what `hirsel build --release --json` printed for EXE
bundle/kits/KIT             compiler kits, which need no build response
bundle/inputs/              files the cases read
```

```json
{"id": "dispatch-1", "stdout_sink": "fresh-file", "cpus": "2", "rounds": 8, "budget_s": 1200, "owner": "runtime",
 "arms": [
  {"name": "parent", "commit": "FULL_SHA", "landed": 1797938222},
  {"name": "variant", "commit": "FULL_SHA"}],
 "cases": [
  {"name": "records", "exe": "reader", "args": ["-"], "stdin": "records.txt",
   "want": "SHA256_OF_EXPECTED_STDOUT", "metric": "cycles", "limit_s": 60}]}
```

Every plan chooses one `stdout_sink`. Use `fresh-file` for a new regular file each run,
`reused-file` to truncate the same file, or `tmpfs` for fresh files in memory. Creation
and truncation happen before timing. Output filters write elsewhere. Each run records the
destination, filesystem type (`stdout_fs`, from `findmnt`) and file identity. Regular
files require disk storage. A window with mixed destinations, mixed filesystems or
unexpected file reuse is void.

With `discard`, each invocation first runs separately on a copy of the same working
directory with the same command, environment and input. Only after the complete nonempty
output matches `want` does the measured process write to the null device. The reported
output size comes from the check. The transcript pairs each check with the plan digest,
arm and run number. Use a file destination for `report` or `words` cases.

The first arm is the parent. `landed` is a Unix time and is left out for a commit
that has not landed. `want` comes from an independent answer, not from an arm. Without it every
run must print what the parent's first run printed. These cases are exploratory.
They retain timings but earn no correctness credit. An entirely exploratory window
cannot qualify a feature. `words` limits the check to the first words of
each line, for a program that also prints times.
`metric` is `cycles` or `wall`. `copy` lists files and directories of `inputs` that each run gets a
fresh copy of. Set `library_change` when the arms are meant to differ in source as well as compiler.
With `rounds` 0, or for a case marked `once`, only the untimed first round runs.

An arm with a `kit` runs that compiler as `kit/hirsel`. A case names the program it writes as its
`product`, whose size is then compared. A later case goes on in the same work directory with
`after`, and can run the product or change a file first:

```json
{"name": "cold", "exe": "kit/hirsel", "copy": ["app"], "report": true, "product": "out",
 "args": ["build", "app", "--release", "--json", "-o", "out"], "metric": "wall", "limit_s": 120},
{"name": "run", "exe": "out", "after": "cold", "metric": "cycles", "limit_s": 60},
{"name": "edit", "exe": "kit/hirsel", "after": "cold", "report": true, "product": "out2",
 "edit": {"file": "app/main.hirsel", "from": "hello", "to": "goodbye"},
 "args": ["build", "app", "--release", "--json", "-o", "out2"], "metric": "wall", "limit_s": 120}
```

`cpus` is a CPU list without repeats. Each run first records the CPUs it is allowed, and the window is
refused when any of the list is missing, as in a session that may use only some of them.

`edit` replaces every occurrence of `from`. When a case fails, the cases after it have no result
and the others keep theirs.

A `workflow.json` beside `plan.json` writes the plan's cases itself, so leave `cases` out and set
`rounds` to 0, and name one arm or more. It names one package and its edits, and every arm goes through check, two selected
tests, a dev build and a release build after each edit and again after its reversal, running both
programs. One pass checks first and the other tests first. Each state is also built in an empty
cache, and its results must agree with that cold reference. Start from `suites/workflow/small.json`,
whose package goes in `bundle/inputs/small`, or `suites/workflow/git.json`, which the host fetches:

```sh
cp tools/perf/suites/workflow/git.json DIR/workflow.json
hirsel-perf bracket DIR --host HOST
```

`git-987c40f886.json` is the same work on a later Git client. Each file keeps its commit, so a result
always names the source it came from, and results from the two are never compared. `jobs` is the
number of workers: for one worker, set it to 1 in the copy and measure that as a window of its own.

`selected` and `control` are exact test names. An edit says whether each is `executed` or `cached`
after it, and leaves one out when either is right. `unchanged` says it for a source already
tested. Leave these out for a package whose tests the compiler never reuses:
their source is then reported and not judged. `prints` is the program's whole output.
`orders` keeps one pass, `check-first` or `test-first`, when both do not fit in a window. `"apart": true`
runs the cold references and the diagnostic pass in the first round only, and the timed passes in
every other, which leaves more of the window for them. The command
fails when any output, diagnostic or test source is wrong.

`suites/workflow/compiler-build.json` checks, tests and builds the compiler's own program, and each
build then compiles one library file. `run_stdin` names that file below the bundle's inputs, where no
edit reaches it. The source does not have to be the kit's: keep its commit to compare two kits.

`suites/workflow/compiler.json` is a day's work on the compiler itself. Its `landing` moves the edits
to a linked worktree, commits the edit named `topic` there, commits `unrelated` on main, rebases,
and then, in the first order only, asks whether the topic could land: the candidate builds its own
kit with `tools/compiler-cycle kit`, without the remote cache, and that kit writes its generated
units and runs `hirsel_ci dev plan` and `dev run`. Nothing is pushed. A part the plan leaves
uncovered, a required test without a result, or a plan made with another kit than the candidate's
makes it not ready. The kit's compiler must also be the one a plain `self-host stage` makes of the
same source in an empty cache. `limit_s` in `landing` bounds those two builds and `dev run`. The
source needs `"history": true`, and its commit should be the kit's.
`ready` can take longer than all the rest, and no step starts after it that its length would not
allow, so give `plan.json` a `seed` that puts the chain with it last.

`workflow.txt` and `workflow.report.json` give one row per command, and `unknown` or null is a count
nobody measured, which is not 0. `workflow.txt` also adds up each place of a pass: `first_result_ns`
is up to its first answer, and `all_ns` until everything there was done. Elapsed time is one run
and decides nothing.

`rechecked` is what the command itself rechecked: 0 when `restored` says it took a whole earlier
result. `outcome` has the test totals, or those of the landing plan and its run. `beside an empty
cache` puts every timed command next to the same command on the same source in an empty cache, and
says for each thing both told whether it is the same: diagnostics, files and definitions covered,
the test's result, the program's bytes, the kit's compiler. `unknown` there means that one of the two
did not tell it. The compiler tells nothing about its proofs, so those are not compared. `not
reported` counts, for each command, how many of its runs or stages came without a counter.
Arms with the same compiler are repeats, and `same_compiler_as` names the first of them: what
differs between those is noise. Only arms with different compilers show a change.

Timed commands never pass `--report-phases`. Every plan ends with a pass of its own, `diagnostic`,
that repeats the first pass's compiler commands with it from an empty cache, and each of its rows names the
timed case it `diagnoses`. Its `drill` has:

| Field | Meaning |
|---|---|
| `complete`, `missing`, `error` | whether every expected stage was reported, the ones that were not, and why nothing could be read |
| `restored` | whether a cache held the whole program; a build then has only the stages that read it, if any |
| `wall_ns`, `unattributed_ns` | the command's time, and what no stage accounts for |
| `stages[].path` | the stage's name after those of every stage it is within |
| `elapsed_ns`, `exclusive_ns` | the main thread's time, and that without the stages within |
| `children_overlap` | whether the stages within share the clock; when true or null, `exclusive_ns` is null |
| `worker_work_ns`, `queue_ns`, `cpu_ns` | threads' elapsed time added up, waits included; their waiting; processor time |
| `bytes_read`, `bytes_written` | what the stage read from or wrote to a cache or source file, each byte in one row |
| `bytes_unclassified` | the size of what a stage handled when it has neither, as for proofs that another stage writes |
| `count` | how many things the stage went through, such as files or definitions |
| `heap_change_bytes` | how much more the main thread held after the stage, not its peak |
| `cache[].lookup` | `hit`, `miss`, `mixed`, `none` for no lookups, or `not_asked` |
| `cache[].misses_unexplained`, `reasons_unknown` | misses and rechecked bodies without a reason |

`sources` names public repositories the host fetches to `inputs/NAME` for every arm: `repo`, the
`commit` or `by`, a Unix time whose newest commit on main is taken, the `paths` to fetch, and
`packages`, a directory for what the lock names.

A case that times the compiler sets `jobs`, how many jobs it may run (2 when left out), and
picks the profile with its own arguments: `build`, `build --release`, `check` or `test`.
`"report": true` says the command prints a compiler's `--json` response. Its work counts, and its
phase times when a build passes `--report-phases`, are then compared too, and its diagnostics are the output
checked. The compiler never uses a resident process, and every arm builds under one
`HIRSEL_FORCE_BUILD_ID`, so arms that generate the same code do the same cache work.
`"memory": true` records in the first round what the program says of its own memory. The arm needs
a `kit` to read it with.

`owner` is optional and names who follows an inconclusive result up. `seed` is optional and fixes
the order of the runs, so the same plan always runs in the same order.

The host needs `perf`, for a user who may count their own processes, and `systemd-run --user`.
Nothing runs as root. The window takes no lock and stops no
service, so other work may share the host. It runs each case as `P V1 P V2 P` with the
variants and cases in a new random order every round, which lets the parent runs show what the
host did to the numbers. Each run has a cgroup of its own, whose peak memory covers every process
it starts. Swap is off in that cgroup, because `memory.peak` leaves out swapped pages, and a host
that cannot turn it off is refused. It removes its files on every exit. A block that no longer
fits the budget does not start.

`report.txt` gives the plan, executables, commands and evidence, then each variant's
change with a confidence interval corrected for the number of variants. `faster` and
`slower` are changes larger than the parent's own spread and drift. Everything else is
`inconclusive`, which is not a loss, a pass or a sign that the variant changes nothing.
The report says why and what to retry:

| Outcome | Exit | Reason |
| --- | --- | --- |
| interval includes zero | 0 | the paired runs disagree on the direction |
| parent drifted | 0 | the parent moved as much across the window |
| parent differs from itself | 0 | the parent moved as much within a block |
| too few rounds | 0 | one variant needs six, two or three need seven, four need eight |
| same executable | 0 | the variant is a byte copy, which checks the host |
| timed out | 75 | a run passed `limit_s`, or the window its own limit |
| data missing | 75 | no build record or kit, or a lost run, count or end record |
| host refused | 75 | the host lacks a tool or gave no answer |

Each arm's own runs come first: how many there were, and for instructions, cycles, wall time and
peak memory the median (`p50`) and the distance between the quartiles as a share of it (`spread`).
A 95th percentile (`p95`) needs 59 runs, the fewest whose largest lies above it with 95%
confidence. The parent runs `V + 1` times a round and a variant once. These levels describe the
host and the window; only the paired changes compare arms. Compile cost is a case with `report`.
`report.json` has the levels in `arms`, and each executable's source root and build settings.

Each variant's change comes with its instructions, peak memory and code size. With more than one
variant the report also compares them with each other, by their changes from the parent runs of
their own block, and holds that to the same standard. A variant that is ahead of the parent and
`inconclusive` against another variant is not the better of the two.

`report.json` holds the same results as data: for each variant and case the verdict, and for an
`inconclusive` one its reason, what to retry, the owner, the commit, the command and where the
runs are.

A comparison is void, with exit 65, when an arm is not the file its build recorded or a
run fails or gives a wrong answer. `raw.tsv` keeps every run. With no host named, the
command scores that file again. Use a new `DIR` for each window.

## Recalling a result

`hirsel-perf recall --reason TEXT ATTEMPT...` withdraws the results of finished attempts, for
example after a fault in the build that produced them. The samples stay in the ledger with the
reason. Nothing is judged against them again: they are never a base, a first cell or a displayed
value, and an admission that used one of their windows is dropped. A night whose head has only
recalled results stops being the base, and the one before it takes over. The same commit can be
measured again. A recall cannot be undone.

## Qualifying a library feature

Use the bracket layout above. Build each arm with `hirsel build --release --json`, save
its response beside the executable and set `rounds` to at least 20. Add one named case
per state, with `want` computed from the complete, nonempty answer independently.
For example, add `"state":"cold"` to the reader case. Run `hirsel-perf bracket DIR --host HOST`
on the assigned host. Keep the plan, bundle, raw transcript and both reports together.

Write one compact line to stderr per invocation, with no tabs. Keep stdout for the answer.

```text
hirsel-perf {"helpers":[],"cache_hit":false,"prior_ops":0,"visited_bytes":62,"returned_bytes":28,"first_ns":30268}
```

Report the actual cache hit and number of prior operations in this process. Count input
visited and output returned separately. Measure `first_ns` from operation start to the
first useful output. Omit any of those three work figures you did not measure. The
report keeps individual samples, including round 0 (untimed).

| State | Evidence |
| --- | --- |
| `cold` | Fresh process, inputs and home, zero prior operations and a cache miss. OS pages may be warm. |
| `warm` | Prime the same process, then measure a miss. Use `metric: "wall"` and report `elapsed_ns` for the measured operation alone. |
| `cached` | As for warm, with a cache hit. |
| `reopened` | Set `after` to the immediately preceding writer case. It must leave a nonempty file named `job`. Read it in the new process and report `read_sha256` for the bytes read, zero prior operations and a miss. |

List each arm's `helpers` and `libraries` as arrays of installed file paths under that arm.
The program must report the same ordered helper list, even when empty. Ship real files,
with execute permission for helpers. The report separates their sizes from the executable
and libraries. The host checks a 64 MiB process tree with up to 16 MiB overhead and
refuses a surviving helper. A variant can replace `commit` and the build response with
`"external":{"version":"1.2.3","sha256":"FULL_EXECUTABLE_DIGEST"}` for one pinned executable.
Keep the plan and the external program outside the repository.

Keep excluded cases in the plan with `"exclude":"reason"`. Check `coverage` in
`report.json`. Passed plus failed equals run. Run plus refused plus excluded equals
eligible. Zero executed cases or an incomplete result fails. A correct answer can
still have inconclusive timing. Keep it for another window.

# Frame traffic

`hirsel-perf codegen-census traffic BEFORE AFTER` compares the spills, reloads and frame accesses of
two builds, with those through vector registers in rows of their own. Each file is what `hirsel build --report-frames --json` printed for a Linux target,
x86-64 or Arm64. A report without them and two reports of different architectures are refused. The
moves are counted in the code and not by execution, so an Arm64 build from an x86-64 host counts too.

# Ranking avoidable work

`hirsel-perf codegen-census costliest --observed FILE...` ranks the work that captured programs
could avoid. Each `FILE` is what `prof costs --json` printed for one capture:

```sh
hirsel prof run APP --release --out app.hprof
hirsel prof costs app.hprof --limit 100000 --json > "$data/app.json"
hirsel-perf codegen-census costliest --observed app.json other.json
```

An operation's rank is its percent of each capture's samples, added over the captures. Each
sample counts for one operation at most. Every capture weighs the same, so a long run does not
hide a short one. `--json` gives the same ranking as data.

The report keeps three kinds of number apart:

- `sampled` is a share of samples. It estimates the time the operation takes, and is the most
  that removing it could save.
- `executions` is an exact count, from a capture made with `prof run --count FILE:LINE`. Counting
  slows a program, so that capture's samples are not used. Add it beside an ordinary capture.
- `estimate` is the compiler's, for places in the code and for one execution.

A value nobody measured is `unknown` or `not counted`, or null as data. The line for each capture
says how much of it is avoidable, undecided by the compiler, required, or in no row, and why its
samples may be incomplete. The command refuses a result with rows left out, samples that do not add
up, two captures with different events, and the same capture twice.

With no observed files, `costliest` ranks remarks from builds by the instructions left at each site.
Nothing in that ranking was run.

# Long-lived memory

A long-lived row repeats a cycle in one process, for example 4,000 times, and
says whether its memory is `bounded`, `growing` or `inconclusive`. The program
closes everything a cycle opened, then calls `prof.memory_point("cycle", count)`
at each count in its arguments. Set `HIRSEL_MEMORY_REPORT` to the file that gets
the points, and print them with `hirsel prof memory FILE`. A row does this with
the toolchain of its kit.

`suites/longlived.hirsel` holds every row with its bound. Write the bound from
what the program is meant to keep, before reading a result:

- `keeps` names each cache and its cap. A cache the program reports with
  `prof.memory_cache` may fill to its cap. If it is not reported, growth within
  its cap is inconclusive.
- `warm` is the count by which all of them are full. Sample at that count and at
  two and four times it, or at more counts. A leak into storage that doubles can
  look level between two samples, but not across all three.
- `jitter_bytes` is how far two quiet points may differ, for a reason you can name.
- `resident_bytes` is the most resident memory may gain after warm-up. Every row
  states it, since memory the runtime does not count is in no other figure.
- `disk_bytes` limits a cache on disk the same way.

Live and charged bytes are judged first. If they are level, resident memory past
its limit is `growing` too, and a gain within the limit is shown as
`slack_bytes`. A figure read from outside the process has no live bytes: it needs
a level charge and a `resident_bytes` limit that would show the leak, or the run
is inconclusive.

Two leaks can still pass:

- One that only resident memory shows, while it stays within the limit. At
  262,144 bytes over 3,000 cycles that is 87 bytes a cycle.
- A rise at the last sample alone, which may be a peak. A rise that the last two
  samples or more hold is inconclusive.

Memory a program keeps by design until a limit ends is `growing` too. Such a row
states a price: each cycle must charge exactly that many bytes, and live bytes
may not gain more than the charge did.

A `Peaks` row covers a program assembled from a recipe. It is run once per count,
and its peak resident memory is compared between the runs. That sees only a leak
that passes `resident_bytes` in the longest run. The runner checks the answer each
run prints, not the program.

An editor row states the digest and the number of definitions of the program it
edits. A run that starts from another program is refused, with both named.

The `longlived/control` rows have a known answer: two leaks, a cache that fills,
heavy churn, and growth that only resident memory shows. If one of them gets a different verdict, every other row
of that run is refused as unproven.

The nightly run builds each package once and runs every row on one box, controls
first. `hirsel-perf run longlived` does the same by hand. Run the whole suite:
rows measured without the controls are refused. A row whose verdict is not the
one it states is refused with the reason, and so is a row whose package does not
build. The others are recorded. Only `churn_bytes` is compared with the base.
`leaked_bytes_per_1000` and `slack_bytes` are shown, and the bound judges them:
`bounds_missed` is 0 on every run that is recorded.

# Batch record readers

The [short and wide batch probes](batch/README.md) measure a scoped fold over
complete and truncated records. The wide probe also measures validation without
a callback. Compiler laws lower these same sources and check their loop shapes.

## UI measurements

The `suites/ui` route stages the pinned hirsel-ui checkout under the perf data
directory. Nightly and `hirsel-perf run ui --commit SHA` build
`examples/bench` in release mode and run the 51 CPU draw-list workloads.
For one workload, add `--rows ui/cpu/rune.editor_typing`<!-- doc-ref: external -->. The 12 submitted
Vulkan rows and nine chat rows accept receipts. Neither a GPU nor system
fonts are needed for the scheduled run.

For a local run, put the following files under a directory in the data grant.
Use `hirsel-perf inspect ui DIR` to check the records and print medians and
ratios. A single bench JSONL file also works for inspection. Use
`hirsel-perf run ui --evidence DIR --host HOST --commit SHA` to record the
CPU suite plus any supplied optional rows. Add `--rows ui/chat`<!-- doc-ref: external -->,
`--rows ui/gpu`<!-- doc-ref: external --> or a complete row ID to record only those rows. Recording
checks the host's `cpuinfo` against the deployment and requires the pinned UI
revision and the compiler commit being measured.

* Save `/proc/cpuinfo` as `cpuinfo`. Run the pinned `examples/bench` with
  `run all to=ui.jsonl profile=release host=HOST rev=UI_SHA toolchain=SHA`.
  Copy the file from `out/`. For Vulkan, run `examples/bench_gpu` with the
  same arguments on a host with a working ICD and render node. Append its
  records to the same file or supply them alone for a GPU selection.
  Submission time excludes GPU completion. GPU timestamps and frames held
  back are separate metrics.
* For Rune and GPUI, use the UI harness's `import` command to prepare
  `peers.jsonl`. Run both sides for at least three rounds with matching
  fonts, inputs, host, clock and renderer. GPUI refresh pairs with submitted
  repaint. The CPU dashboard and the submitted refresh control have no peer.
  `hirsel_over_peer` divides the median Hirsel time by the peer median.
* For chat, save stdout of `chat_bench mount N` as `mount-N.txt` for 1,
  1000 and 10000 turns and `chat_bench frames N` as `frames-N.txt` for
  1000 and 10000. Use the accessibility-enabled idle and wheel measurements.
  On hosts without system fonts, build with `--rebind-dir fonts_root=ABS_PATH`
  pointing to the same font tree. Supply `chat.json` with string fields
  `host`, `revision`, `toolchain`, `profile` (`release`) and `fonts_sha256`
  (SHA-256 of the font files concatenated in relative path order).
  For comparisons add JSON lines from GPUIX's `baseline-scroll.tsx` as
  `gpuix.jsonl` and set `gpuix_revision` to `162e372`, `gpuix_host` and
  `gpuix_fonts_sha256` to the matched peer's values. Keep the same four
  cores, scale 2, 1280 × 800 scene, Markdown content and font files.

## Package registry measurements

The `suites/pkg-registry` route drives the pinned `pkg-registry` harness from
`hirsel-lang/benchmarks` (`b39577c8`) and the pinned `hirsel-lang/registry`
loopback servers (`local_front` and `local_writer`, `c6637b15`) without
duplicating harness source into this repository. Nightly and
`hirsel-perf run pkg-registry --commit SHA` stage the kit (`pkg-registry-bench`,
`local_front`, `local_writer`, the commit's `toolchain.tar.gz`, and the
pure-Hirsel `pkg-registry-driver`) and measure all 13 scheduled rows:

* Client cold lock (`hirsel lock`) and warm offline verify
  (`hirsel lock --locked --offline`) across 50, 200, and 500-package
  deterministic diamond DAG workspaces (`median_ns` and `peak_rss_bytes`).
* Scoped package packing (`hirsel pack`) latency and peak RSS.
* Live loopback registry throughput (`qps`) and latency (`p99_ns`, optional
  `p50_ns`) for `GET /log/checkpoint`, `GET /status/checkpoint`,
  `GET /c/<root>.zst`, and the mixed 60% 200 / 25% 304 / 15% 404 workload,
  plus `local_front` and `local_writer` peak RSS (`VmHWM` from `/proc`).

Use `hirsel-perf inspect pkg-registry DIR_OR_JSONL` to validate and summarize
a run, and `hirsel-perf run pkg-registry --evidence DIR --host HOST --commit SHA`
to record verified evidence (containing `pkg-registry.jsonl` and `cpuinfo`).

## Verify published claims

`hirsel run tools/perf/verify --dir BASE -- LEDGER SITE [--claim SUBMISSION]...` reads a state root
and a published site and changes neither. It replays every segment from the base, checks each raw
sample against its recorded digest, ticket, catalog, arms and finish, then regenerates the site's
current generation and requires the same bytes. Each `--claim`<!-- doc-ref: external --> is a planner submission whose
compiler, runtime, source and workload digests must match the recorded attempt. It prints one JSON
report and exits 1 with the differing cells or digests on any mismatch.

Unit failures, inbox sections and "no runner" reasons are not in the ledger. The report counts them
as declared. A board published by a build with other rows does not regenerate.
