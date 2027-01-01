# Capabilities

### CAP-1: Authority is explicit

Files, directories, network, processes, clocks, randomness, standard streams, environment
variables, tasks, credentials ([`Secret[Bytes]`](tls.md#tls-5-secrets)), credential sources
([`Cred`](tls.md#tls-7-credential-grants)), native code
([`Foreign[I]`](foreign.md#ffi-4-the-foreign-capability)) and child processes
([`Exec`](exec.md#exec-2-launch-profiles-and-narrowing)) are reached only
through operations that take a capability argument.
These capability values are the only way a program affects or observes the world outside
its values. A function holds authority only through its parameters (CAP-3). Top-level `const` values cannot hold capabilities.
These bounds bind the run's own code. A child process that an `Exec` grant starts is not
bound by them, and the grant confers what its programs can do
([EXEC-1](exec.md#exec-1-an-exec-grant-confers-what-its-programs-can-do-and-hirsel-does-not-confine-them)).

```hirsel
fn stamp(c: Clock) -> u64 { host.mono_ns(c) }
```
```hirsel
fn stamp() -> u64 { host.mono_ns() }                     // refused: CAP-1, no Clock argument
```

### CAP-2: Capabilities are opaque

A capability type is an opaque type ([PROG-2](programs.md#prog-2-visibility)) declared by core. Its values are made only by its own module, from entry grants (CAP-4) or
by attenuation (CAP-7), so no program can forge one. `Foreign[I]` is made only from an
entry grant ([FFI-4](foreign.md#ffi-4-the-foreign-capability)).
A `Secret[Bytes]` can also be sealed from bytes the program already holds
([TLS-5](tls.md#tls-5-secrets)). Sealing gives the program no authority it did not have
before, because it already held those bytes. A capability is also made by **virtual
construction**: `provide.dir`, `provide.net`, `provide.stdout`, `provide.stderr`,
`provide.clock`, `provide.random`, `provide.process` and `provide.exec`
([EXEC-8](exec.md#exec-8-exec-at-the-replay-point-and-served-exec)) ([core](core.md#provide)) each make
a fresh capability whose provider is local state of the run, with the endpoint that answers
it (a `Served` port, a `ClockHand` or a `StopTrigger`). Virtual construction grants no host
authority: what such a capability reaches is only what the program that answers it already
reaches (CAP-1), and a virtual `Net` never authorizes a granted `Secret[Bytes]`
([TLS-5](tls.md#tls-5-secrets)). A capability that holds state is a
resource ([OWN-3](ownership.md#own-3-kinds)); one that only designates authority is plain,
and copying it copies the designation, never the thing designated. A `Secret[T]` is a
resource: each holder keeps its bytes and charges until it is dropped
([TLS-5](tls.md#tls-5-secrets)). Each capability type
declares whether it is `send` ([CONC-2](tasks.md#conc-2-the-send-bound)).

```hirsel
fn forge() -> Dir { Dir(fd: 3) }                         // refused: PROG-2, Dir is opaque
```

### CAP-3: Authority is received

A function's authority is exactly the capability values it receives as arguments, directly
or inside argument values (fields, collections, counted payloads). There are no authority
summaries in v1: no declaration lists the capabilities a type or a function may hold, and a
generic `T` may carry any. An owning closure captures no capability
([LANG-14](language.md#lang-14-captures)), so a callable value holds no authority of its own
and reaches the world only through the arguments of each call; a scoped callback uses the
receiving call's capabilities for that call. A later authority facade is reserved
([reserved](reserved.md), R19).

```hirsel
fn load(d: Dir, p: String, f: fn(Dir, String) -> Result[u64, IoError]) -> Result[u64, IoError] {
  f(d, p)
}
```
```hirsel
fn opener(d: Dir) -> own fn(String) -> Result[HostFile, IoError] {
  fn(p: String) -> Result[HostFile, IoError] { host.open(d, p, Read) }   // refused: LANG-14, captures Dir
}
```

### CAP-4: Entry grants

The only capabilities a run starts with are the arguments of `main`
([PROG-3](programs.md#prog-3-entry)). The run's configuration grants each parameter. A
`Secret[Bytes]` parameter is granted from an environment variable or a file that the launcher
reads before the run starts ([TLS-5](tls.md#tls-5-secrets)), and a `Cred` parameter from a
credential source that only the provider contacts ([TLS-7](tls.md#tls-7-credential-grants)); a run
whose configuration does not grant one of them, or whose provider cannot give one on this
host (a `Dir`'s minimum host, [core](core.md#contracts-the-signatures-do-not-state)), or that needs a
service only its launcher supplies and was not given it ([launcher services](launch.md#launcher-services)), does not start: it runs no
program code and has no host effect, and reports as
[PROG-3](programs.md#prog-3-entry) says. Nothing else in a program receives authority from
the host. A configuration is refused if it supplies a grant with no matching entry parameter.
An `Exec` parameter is granted by the program's manifest or configuration, or by the launching
command when the manifest declares no grants. A `Foreign` parameter is granted only by the explicit approval on the launching
command or by its [operator's approval](cli.md#approving-what-an-app-asks-for) ([EXEC-1](exec.md#exec-1-an-exec-grant-confers-what-its-programs-can-do-and-hirsel-does-not-confine-them),
[FFI-4](foreign.md#ffi-4-the-foreign-capability)). A package, recipe or binding, an
installation's install record, or the presence of a helper on the host adds no authority to
it ([installed profiles](exec.md#installed-profiles)). A `HostExec` parameter is granted only
by the application root's declaration, in a standalone executable, `hirsel run` or `hirsel dev`
([EXEC-10](exec.md#exec-10-a-host-command-runs-a-program-the-user-chose)). No capability alone
permits writing a secret in plaintext, which needs a rule of the application root ([SECRET-7](secret.md#secret-7-plaintext-delivery)).

A `Handover` grant lets a dedicated process participate in its launcher's
[live TCP handover](net.md#net-21-live-tcp-handover). It grants no address rules.
The recipient must supply its own live `Net` and, for receive timestamps, a live
`Clock`. A `Net` alone cannot request, offer or claim a batch. All Units in a
process share one claim and one outstanding request. Recording applies to the
entire process, including calls from an opaque Unit.

A `Places` parameter binds a program to one [Place class](launch.md#place-classes).
The operator approves the class and its grant ceiling in the deploy decision.
[App declarations](app.md#places-authority-at-run-time) give each holder separate
rights to register Places, manage them and publish code. All holders share the
registration limit. A Pinned class names an attested recipe. A Published class
lets a publisher submit source under approved package roots. A holder with
creation rights can select an admitted template when starting a Place. Its verified
grants must fit the ceiling, which defaults to empty. The Place's startup bindings
must fit the template's grants.

The host supplies `places.Seed` at every start of a Place registered by `ensure`.
It carries the seed bytes of the first `ensure`, the application key and the
`PlaceKey`. A manifest cannot grant a seed. A program that requires one cannot
start without a registration. Under `hirsel test` and `hirsel dev` the harness
provides the registration. Both `Seed` and `Places` use the launcher's
[`places` service](launch.md#launcher-services).

A `Telemetry` parameter is granted like a `Clock`: the configuration names it and the host
gives the run its unit's sink ([CAP-11](#cap-11-the-telemetry-sink)). No configuration
grants a `TelemetrySource`. The host supplies one to the entry of the toolchain's
Telemetry Unit, and any other entry that declares one is refused (PROG-3).

A `Cores` parameter is an owned, non-`cross`, non-`shareable` resource grant
([CONC-15](tasks.md#conc-15-units)) received as an unmarked `view` parameter of `main` or
`@test`. The run's configuration grants it with an explicit non-negative count (`Cores=N`,
default `0` when a host supplies a zero budget): a run whose configuration omits the grant
for a declared `Cores` parameter does not start, while `Cores=0` is legal and starts with
`cores.available(c) == 0`. Nothing in a program forges a `Cores` handle; additional handles
come only from `cores.split` (CAP-7).

A `Dir` parameter is granted a writable path (`Dir`), a read-only path
(`ReadOnlyDir`), a read-only directory beneath the installation root of the running
image (`InstalledDir`, [launch](launch.md#installed-directories)), or a writable
directory relative to an XDG base (`ScopedDir`).
The launcher creates missing writable directories after checking the other entry
grants. A missing read-only directory refuses startup and tells the invoker to
create it. A grant whose XDG form has no base or whose path names a non-directory
also refuses startup. [Launch](launch.md#launcher-resolved-directories) specifies
how the launcher resolves and creates directory grants.

`ReadOnlyDirView(path)`, or `--grant ReadOnlyDirView=path`, grants a read-only path
whose view holds `ReadLinkData` and `ClassifyExecutable`, so the program may call
`host.read_link` and `host.classify_executable` through it. It never holds a create
right. Programs and tests can take views alongside `Exec` and `InstalledDir`.
The launcher binds each directory separately, including the read-only installation anchor.

`DirView(path: "out", read_only: false, rights: [CreateLink])` in a manifest grants a
view that holds exactly the listed rights. The choices are `ReadLinkData`,
`ClassifyExecutable`, `CreateExecutable`, `CreateLink`, `DiscoverCwd`, `ReadRoot`,
`ReadPosixMetadata`, `ReadEffectiveUid`, `SetMode`, `ReadVolume` and `ReadHostProcesses`. An unknown or repeated
choice fails checking. A read-only view rejects `SetMode` and either create right. No
command-line grant carries a create right. Any holder of a directory can make a view
with `dir.restrict`. It keeps the same root and access mode. A request for a right
absent from the parent returns `Denied`. Descending never exposes a parent directory.

`InstalledDirView(up: 0, read_only: true, rights: [ReadRoot])` anchors the view at the
directory containing the running executable. Each step of `up` selects its parent.
The launcher resolves this directory at startup. The same access and rights rules as
for `DirView` apply. A build cannot rebind the anchor to a path.

Each view binds one directory parameter by position. It may share its path with
another view or with one plain directory grant, and each parameter keeps its own
access and rights. Two plain grants of one path fail checking.

A plain `Dir` grant holds `DiscoverCwd` and no other extra right. With it,
`dir.cwd_relative` reports where the program's working directory lies below the
directory, and answers `Denied` when it lies outside. `host.read_only` removes the
right. A read-only grant holds it only when a `DirView` lists it. A served directory answers `Denied`.

A view with `ReadRoot` lets `dir.root` read the absolute path of the granted directory, so that
one program serves several installations or learns the real directory behind a relative grant
such as `.`. An absolute path must be spelled one way: without `.`, `..`, `//` or a trailing
`/` (`/` itself is allowed), and `dir.root` returns that text as written. For a relative grant,
the launcher resolves the real physical path once at start from the open directory descriptor
(not from the grant text or `PWD`), and `dir.root` returns that path; it reflects the path at
start and can go stale if the directory is moved afterwards. A non-UTF-8 resolved path is never
altered: `dir.root` fails with `Other(22)`. `--rebind-dir` changes the grant and the path
`dir.root` returns. No other directory grant has the right, nothing opened below the view gets
it, and a served directory or an ordinary test directory answers `Denied`. `dir.restrict` keeps
it only when listed.

A view with `ReadPosixMetadata` lets `dir.posix_metadata` and
`dir.posix_metadata_raw` read an entry's owner, group, device, inode, permission bits and the time its
inode last changed. The mode includes execute bits. `ClassifyExecutable` independently allows
`host.classify_executable`. Neither right implies the other. A directory opened
below the view inherits each right, and `dir.restrict` keeps only the listed rights. A
served directory needs `ReadPosixMetadata` from `provide.dir_with_rights`.
`dir.posix_metadata_in` and `dir.next_entries_posix_meta` require live local handles with
`ReadPosixMetadata`. A scoped directory and a listing inherit only the rights their parent held
at open. The ordinary `EntryMetadata` never includes mode, uid, gid or change time.

A file opened from such a view keeps `ReadPosixMetadata`, and `file.posix_metadata`
then describes that open file, whatever its name says by then. Narrowing the directory
afterwards doesn't change a file that is already open. Any other file answers `Denied`.

On a local directory with `ReadEffectiveUid`, `dir.effective_uid` returns the process's
effective user ID for comparison with an entry's `uid`. On a served directory granted
`ReadEffectiveUid` through `provide.dir_with_rights`, the provider supplies the ID.
For example, `std.sim.fs.mount_with_rights` uses the simulated file system's effective
user ID, configurable with `std.sim.fs.set_effective_uid`. The right passes to directories
opened below the view, and `dir.restrict` keeps it only when listed. Without the right,
including on an ordinary test directory, `dir.effective_uid` returns `Denied`.

A view with `ReadVolume` lets `dir.volume` query the filesystem holding the directory for
its total bytes, bytes available to the caller, and whether the mount is `read_only` or
`no_exec`. No other directory grant has the right. It passes to directories opened below the
view and survives `host.read_only`; `dir.restrict` keeps it only when listed. A served
directory or a directory in a test answers `Denied`.

A view with `ReadHostProcesses` allows two observations, including on a read-only view.
Grant it explicitly with `DirView(path: ".", read_only: true, rights: [ReadHostProcesses])`.
The shorthand `ReadOnlyDirView` leaves it out. A restricted view keeps it only when listed.
Without it both operations return `Denied`.

* `host.host_name(d: Dir) -> Result[String, IoError]` returns the host name. Invalid UTF-8
  returns `Other(92)`. Never use the host name to guess a commit identity.
* `host.process_runs(d: Dir, id: u32) -> Result[bool, IoError]` checks for a process with
  signal zero. Permission denied counts as running. A missing process returns `false`.
  Zero and IDs greater than 2147483647 return `Denied` before any system call. An ID can be
  reused, so `true` does not prove that the same program is still running.

A served directory answers `HostName` by filling its buffer and replying `Count`, and
`ProcessRuns` with `Running`. A simulated mount defaults to the name `sim` with ID 1 running.
Use `std.sim.fs.set_host_processes` to supply other bytes and IDs before mounting.
The Windows file provider denies both operations.

A writable view with `SetMode` lets a program choose permission bits from 0 to 0777.
`file.create_mode` creates a file exclusively with the given bits, less the process umask, and
`file.set_mode` gives an open file exactly the given bits. Any execute bit also needs
`CreateExecutable`, and the setuid, setgid and sticky bits are always refused. No other
directory grant has the right. It passes to directories opened below the view, and
`dir.restrict` keeps it only when listed.

`file.set_mode` is not a `chmod` of a path. It takes only a file that this program created
exclusively and still has open from that creation, and the rights count that the directory held
then. A file opened by name answers `Denied`, even when the program created it earlier. A
temporary file starts at 0600 and its creator can change that mode on the original handle.
A served directory needs the same rights. An ordinary test directory lacks them.

A `Dir("/")` grant covers the whole filesystem. No program has it by default. The
build and `hirsel inspect --binary` [mark it](cli.md#embedded-policy). No directory right allows starting a process.
Recording and replay cannot accept a directory view.

Native launches resolve relative directory grants and Secret source files against the
program's working directory. When a startup refusal concerns a path the host could
resolve, the diagnostic includes its absolute path.

At native Unix launch, a standard stream may be absent. `EBADF` while acquiring its
corresponding inherited descriptor (0 for `Stdin`, 1 for `Stdout`, 2 for `Stderr`)
still allows the grant, with a false terminal bit. A read that needs input reports
`StdinError.Other(EBADF)`. A nonempty write reports `WriteError(written: 0, error: Closed)`.
`EBADF` while acquiring a descriptor explicitly supplied in place of the inherited
one is a startup error. Once the provider owns a descriptor, `EBADF` from an
operation on it is an error under that operation's contract.

A write to a standard stream whose reader has gone (`EPIPE`) reports
`Closed` with the bytes written before it, as a write to a sealed virtual stream does
([core](core.md#provide)). `Closed` therefore means the other end is gone,
whether it was absent at launch or closed later; no write reports `Other(EPIPE)`. The process
ignores `SIGPIPE`, so the write returns rather than ending the run. A recording made before
this rule replays its recorded `Other(32)`. A socket's or child pipe's `EPIPE` is not an
`IoError`: those halves report `Reset` ([net](net.md), [exec](exec.md)).

#### The private directory of a test

`.` means each test's private directory in `hirsel test`, but the working directory in `hirsel run`.

In a `tests` list, `Dir(".")` grants a new, empty directory that belongs to one test. It never
holds the package or the files of the directory `hirsel` was started from, and no other test can
reach it. `--grant Fs` approves it with every other declared directory; `--grant Dir=.` approves it
alone. `hirsel test --remote` gives a test the same directory.

A manifest must write it `Dir(".")`. Any other path that leads back to `.`, such as `./` or `x/..`,
is refused in a `tests` list. `--grant Dir=.` has no other spelling either.

The directories of one run are under `tests` in the
[user cache root](cli.md#portable-compilation-cache), or under `target/hirsel-tests` in the working directory
when there is none. They may be on another file system than the package. `hirsel` removes each one
when its test ends, however it ends. A run that cannot remove its directories fails. If `hirsel`
itself is killed, a later `hirsel test` removes what it left. It follows no link, and leaves alone
a directory that another file system is mounted in.

The tests of a run share the space of that file system. While it has less than 1 MiB left, a test
that fails is reported as `incomplete` with the cause `space_full`, since another test may have
filled it.

A Compute job can bring one file system per test, mounted at `/tests/0`, `/tests/1` and so on
([compute](compute.md)). Then each running test has one to itself, and `hirsel test` runs at most as
many tests at once as there are. It empties a file system before the next test gets it. A test
that fails with less than 1 MiB left in its own is also `incomplete` with the cause `space_full`,
and the report names the limit. A file system that another `hirsel test` in the same job holds is
not used again.

#### Host phases of a driver

A driver release with a host protocol has no `main` to grant. Its typed inventory
(`hirsel_core_layout::driver_abi::inventory`) carries one grant binding plan: CAP-4
applied once to the primary Host export's own inputs followed by its producer's
inputs, excluding the moved value. The installed provider selects one admitted Host
export by private transport before any program code runs, and acquires only that
export's slots, in slot order:

| Selected export | Slots acquired |
|---|---|
| The primary (`Entry::Hosted`) | Every slot: the primary's inputs, then the producer's |
| Another Host export with a grant projection | The primary slots its projection names, in the primary's order |
| A Host export without a projection | None: no CAP-4 grant and no serving credential |

In a primary paired with a producer, a plain `Process` or `Stderr` primary input
is private to the execution. The host must admit the exact core type and supply
the execution's stop channel or diagnostic stream. Each occurs at most once.
Neither can be projected to another phase or shared with the producer. A
producer-only parameter of either type still requires its own caller grant.
The driver ceiling covers all operations on these inputs. The caller's CAP-4
binding skips these private slots and preserves all directory ordinals across
the pair. A missing directory never binds to the host's scratch directory.

A slot's type is either a primitive grant of this host or an input declared by the
installed provider (CAP-2 provider inputs); any other type refuses admission. A
`Singleton` or `HostOnly` provider input occupies at most one slot. When a slot's
source is absent, for example a declared `Secret[Bytes]` that is not set, the start reports
status 103 under PROG-3 before either call of the pair, and every input already
acquired for it is released. An absent serving input never blocks an export that
does not acquire it. Program code never selects a phase.

### CAP-5: Provider operations

The **provider operations** are exactly the host primitives listed in [core](core.md). A
foreign call ([foreign](foreign.md)) is not one: it has no provider, no virtual form and no
replay point. The standard library's capability modules are ordinary code over them, and a program cannot
declare another. Each is carried out by a **provider**: the implementation behind the
capability, chosen by the run's configuration: the host, or a controlled provider such as
a simulation that a test configures. A program may also select a provider itself, by
calling the operations on a capability of virtual construction (CAP-2): the program's own
code answers them through `provide` ([core](core.md#provide)). This selects a provider for
the existing operations; it declares no new one. The caller pays the same charges and
admissions against a virtual provider as against the host for the same operations
([MEM-24](budgets.md#mem-24-logical-charges)). Programs cannot tell providers apart except by the
values the operations return. An engine may call a provider in more than one
form, never with different behaviour: a provider that forwards every operation to another
is indistinguishable from it. A provider operation that may wait is a cancellation point
at its issue ([CONC-7](tasks.md#conc-7-cancellation-points)). Provider operations state
their allocation in their result types as every operation does
([MEM-21](budgets.md#mem-21-admission)); host memory behind them is not charged, except a
`UdpSocket`'s receive pool and a group's queues ([MEM-19](budgets.md#mem-19-limits)), whose
refund waits for their recorded retirement. Core task,
channel and `Arc` operations are not provider operations; their choices are events
([CONC-10](tasks.md#conc-10-event-order)).

A write that commits part of its bytes returns how many ([core](core.md)), and the rest is
sent from there. When `stdout` takes only `C3` of `C3 A9 78` and returns `written` 1, the
next call sends `A9 78`, each byte exactly once:

```hirsel
fn write_all(out: Stdout, b: Bytes) -> Result[(), WriteError] {
  let mut done: u64 = 0
  while done < list.len(b) {
    match stdout.write_bytes(out, list.slice(b, done, list.len(b))) {
      Ok(()) => { done = list.len(b) },
      Error(e) => { if e.written == 0 { return Error(e) }; done += e.written },
    }
  }
  Ok(())
}
```

A temporary directory's name starts with the bytes already in `name`. Here it is `t-`
followed by the suffix, and `name` ends as that whole name; a prefix holding `/` or a NUL
gives `Denied` and creates nothing:

```hirsel
fn scratch(d: Dir) -> Result[(Dir, String), IoError] {
  let mut name = string.new()
  string.reserve(mut name, 2 + host.TEMP_NAME_SPARE_BYTES)
  string.push(mut name, "t-")
  let dir = host.mkdtemp(d, mut name)?
  Ok((dir, take name))
}
```

A file replaces another durably when its bytes are synced before the rename and the
directory after it ([core](core.md)); a crash at any point leaves `snap` holding the old
bytes or the new, and the new once `sync_dir` has returned `Ok(())`:

```hirsel
fn replace(d: Dir, b: Bytes) -> Result[(), IoError] {
  let mut f = host.open(d, "snap.tmp", Write)?
  match host.write(mut f, b) { Ok(()) => {}, Error(e) => return Error(e.error) }
  host.sync(mut f)?
  host.close(take f)?
  host.rename(d, "snap.tmp", "snap")?
  host.sync_dir(d)
}
```

`host.random(r, mut b)` fills the entire writable capacity starting at byte zero and sets
the length to that capacity. A reserved, partially filled or full 16-byte buffer receives
16 fresh bytes. Zero writable capacity raises `Bounds` before issue. The draw admits
nothing. CAP-8 records the requested length and the delivered bytes.

```hirsel
fn store_id(r: Random) -> Bytes {
  let mut b: Bytes = list.with_capacity(16)
  host.random(r, mut b)
  b
}
```

File reads preserve the existing prefix. `host.read` and `host.read_at` append into spare
capacity and return the count. With no spare capacity they return `Error(NoSpace)`
before issue, even at EOF, and the cursor and buffer are unchanged. With room available, `Ok(0)` means EOF. Clear the buffer to reuse
its storage, or reserve more space to continue appending.

`host.process_id(p: Process) -> u32` returns the calling process's ID. A provided
`Process` has the virtual ID 1. Looking up another ID requires `ReadHostProcesses`.
Recording captures the own ID, host name and process query results. Replay uses those
answers even if the host or the running processes have changed.

A live `Process` allows `host.stops(p) -> Stops`. Before the first call,
a program granted Process catches one SIGINT or SIGTERM at startup. A second
takes its default action. The first subscription inherits any such pending
signal and starts handling SIGHUP and SIGQUIT as well. Without the grant
the runtime leaves these dispositions alone except as Linux PID 1.
Ignored signals remain ignored. When the
launcher reserves SIGHUP for the reload Stdin stream, only that stream
receives SIGHUP. Each other handled signal queues one pending occurrence,
including between calls. Further occurrences of the same kind coalesce
until consumed. Additional subscriptions share the queue. Dropping the
last subscription discards unread signals and restores the dispositions
in effect before the run. Linux PID 1 retains the runtime's
default exit with status 130 for SIGINT and 143 for SIGTERM.

`host.next_stop(mut s) -> StopSignal` removes one pending signal in
declaration order (`Interrupt`, `Terminate`, `HangUp`, `Quit` respectively),
waiting if necessary. It observes cancellation at entry and while waiting.
Issue and delivery pass the replay point ([CAP-8](#cap-8-the-replay-point)).
On Windows Ctrl-C, console close and Ctrl-Break supply `Interrupt`,
`Terminate` and `Quit` respectively. Console close allows only the Windows
grace period for cleanup. There is no Windows event for `HangUp`.

`host.end_by(take stops, signal) -> Never` consumes a live subscription.
After application cleanup it restores the default disposition, unblocks
the signal and sends it to the process. For SIGQUIT it first lowers both
core size limits to zero. PID 1, an ignored or reserved signal and Windows
exit with status 128 plus the POSIX signal number. A virtual subscription
raises `Bounds`. Recipes refuse this call before launch.

`places.ensure`, `places.ensure_from`, `places.remove` and `places.list` are provider
operations of a `Places` grant. Forking through `ensure_from` additionally requires
[explicit class approval](launch.md#ensure_from); it confers no Store or backup grant. Their provider is the platform host that granted the class, reached
through the launcher's `places` service. Each waits, and its issue and delivery pass the
replay point ([CAP-8](#cap-8-the-replay-point)). [Place classes](launch.md#place-classes)
states what each one answers. A Published class adds `places.publish`, `places.publication`
and `places.upgrade`, which are provider operations of the same grant
([Published classes](launch.md#published-classes)). `publish` takes source and `upgrade`
takes the hash of a recipe the host admitted itself, so the sentence below still holds: no
operation takes a recipe or a grant the host did not check.

`places.ref` makes a `Ref[A, R]` from a grant that allows `Refer`. A `Ref` parameter is
granted one directly. `call`, `revoke`, `delegate` and `withdraw` are provider operations
of the `Ref` ([Place references](launch.md#place-references)).

```hirsel signatures core/places
pub opaque type Places
pub opaque type Seed
pub opaque type PlaceKey: codec + key + send
pub opaque type Ref[A: codec, R: codec]: send
pub type CallStart: codec + send = RunningOnly | Wake
pub type Right: key + send = Call | Wake | Delegate
pub type CallError: codec + send = Denied | Gone | Busy | Deadline | TooLarge | Malformed | Unavailable | Failed | InDoubt | DelegationDepth | HostFull | TenantFull
pub type Room: codec + key + send = Process | Packed
pub type Intent: codec + send { generation: u64, operation: Inline[u8, 16] }
pub type Reach: codec + send { place: PlaceKey, base: String }
pub type Child: codec + send { key: Bytes, reach: Reach, template: Option[Template] }
pub type Inspection: codec + send { place: PlaceKey, activation: u64, template: Option[Template] }
pub type Ensured: codec + send = Created(Reach) | Exists(Reach)
pub type Limit: codec + send = Class(u32) | Tenant(u64) | KeyBytes(u32) | SeedBytes(u32) | Templates(u32) | SourceBytes(u64) | ImageBytes(u64) | Memory(u64) | BuildMemory(u64) | TenantBytes(u64) | Cpu | Wall | Rate | Pools(u32) | AssetBytes(u64)
pub type Refused: codec + send = Full(Limit) | Conflict | Gone | Denied | Unavailable | Unpublished | Busy | InDoubt | RequestTooLarge | Waited(String) | Exposed(String) | Unserved(String) | HostFull
pub type CutBoundary: codec + key + shareable + send { source_kind: u8, base_ordinal: u64, base_digest: u64, unit: u64, epoch: u64, unit_digest: u64, frame_end: u64 }
pub type CutId: codec + key + shareable + send { store_hi: u64, store_lo: u64, branch: u32, boundary: CutBoundary, root: Inline[u8, 32] }
pub type Forked: codec + send { ensured: Ensured, cut: CutId }
pub type CutMode: codec + send = EvaluateOnly | Promotable(u64, u64)
pub type ForkAt: codec + send = Latest | Version(u64) | At(u64) | Cut(CutId)
pub type TargetMiss: codec + send = Past | Future | NoData | InGap | BelowFloor | VersionAbsent
pub type ForkLimit: codec + send = Limit(Limit) | ForkPhysicalBytes | CutBudget
pub type ForkRefused: codec + send = Full(ForkLimit) | Conflict | Gone | Denied | Unpublished | Busy | Unavailable | SourceMissing | NoHistory | Target(TargetMiss) | Unverified | Damaged | Unsupported | CutMismatch | CutExpired | UnheldGeneration | UnheldBinding | InDoubt | SourceStopped | Waited(String)
pub opaque type Template: codec + key + send
pub type Tree: codec + send { package: String, grants: List[String], files: List[TreeFile], assets: Option[AssetSet] = None }
pub type TreeFile: codec + send { path: String, content: Bytes }
pub type PinUse: codec + send = NeedsApproval | SuppliedPure
pub type PinRow: codec + send { id: String, root: Inline[u8, 32], usage: PinUse }
pub type Published: codec + send { template: Template, describe: Bytes, pins: List[PinRow] }
pub type PublicationGuard: codec + send = None | Installed(Bytes)
pub type PublishRefused: codec + send = Uncompiled(String) | BuildUnavailable(String) | Conflict | Gone | InDoubt | Red(List[String]) | Denied(String) | Invalid(String) | Full(Limit) | Busy | Unavailable | Waited(String)
pub type Moved: codec + send = Moved | Current
pub type MoveRefused: codec + send = Unpublished | Unsettled(Bytes) | Failed(String) | Gone | Denied | Full(Limit) | Busy | Unavailable | Conflict | InDoubt | Waited(String)
pub type HeldFate: codec + key + send = Release | Cancel
pub type EntryFate: codec + send { path: Bytes, fate: HeldFate }
pub type Fates: codec + send { all: Option[HeldFate], entries: List[EntryFate] }
```

```hirsel signatures core/places
pub fn ref[A: codec, R: codec](p: Places, generation: u64, birth: PlaceKey, entry: String) -> Result[Ref[A, R], CallError]
pub fn call[A: codec, R: codec](r: Ref[A, R], start: CallStart, take arg: A, timeout_ms: u32) -> Result[R, CallError]
pub fn attenuate[A: codec, R: codec](r: Ref[A, R], rights: List[Right], validity_ms: u32, credits: u32) -> Result[Ref[A, R], CallError]
pub fn revoke[A: codec, R: codec](r: Ref[A, R], timeout_ms: u32) -> Result[(), CallError]
pub fn delegate[A: codec, R: codec](r: Ref[A, R], generation: u64, birth: PlaceKey, rights: List[Right], validity_ms: u32, credits: u32, request: Inline[u8, 16], timeout_ms: u32) -> Result[u64, CallError]
pub fn withdraw[A: codec, R: codec](r: Ref[A, R], grant: u64, timeout_ms: u32) -> Result[(), CallError]
pub fn ensure(p: Places, key: Bytes, seed: Bytes, template: Option[Template], intent: Intent) -> Result[Ensured, Refused]
pub fn inspect(p: Places, generation: u64, key: Bytes, expected: Option[PlaceKey]) -> Result[Inspection, Refused]
pub fn ensure_from(p: Places, key: Bytes, seed: Bytes, parent_key: Bytes, expected_source: PlaceKey, at: ForkAt, intent: Intent) -> Result[Forked, ForkRefused]
pub fn resolve_cut(p: Places, parent_key: Bytes, expected_source: PlaceKey, at: ForkAt, mode: CutMode, intent: Intent) -> Result[CutId, ForkRefused]
pub fn append_cut_id_prefix(mut out: Bytes, store_hi: u64, store_lo: u64, branch: u32, boundary: CutBoundary) -> bool noalloc
pub fn cut_id_bytes(id: CutId) -> Bytes
pub fn cut_id_of_bytes(raw: Bytes) -> Result[CutId, ForkRefused]
pub fn remove(p: Places, key: Bytes, expected: PlaceKey, intent: Intent) -> Result[(), Refused]
pub fn list(p: Places, generation: u64, after: Option[Bytes], limit: u32) -> Result[List[Child], Refused]
pub fn publish(p: Places, tree: Tree, guard: PublicationGuard, intent: Intent) -> Result[Published, PublishRefused]
pub fn publication(p: Places, intent: Intent) -> Result[Published, PublishRefused]
pub fn upgrade(p: Places, key: Bytes, expected: PlaceKey, template: Template, activation: u64, fates: Fates, intent: Intent) -> Result[Moved, MoveRefused]

pub fn seed_bytes(s: Seed) -> Bytes
pub fn seed_key(s: Seed) -> Bytes
pub fn seed_place(s: Seed) -> PlaceKey
pub fn seed_hosted_exchange(s: Seed, request: Bytes) -> Option[Bytes]
```

`append_cut_id_prefix` appends the first 69 bytes of the 101-byte little-endian
`cut_id_bytes` encoding, through `frame_end`. It returns `false` without changing
`out` if fewer than 69 bytes of spare capacity remain. The full ID ends in its
32-byte root. The root commitment uses the same prefix followed by the 48-byte
base manifest digest.

`Places` and `Seed` are plain and `send`. `PlaceKey` is `codec + key + send` and has no
constructor: a program gets one only inside a `Reach` or from its own `Seed`
([CAP-2](#cap-2-capabilities-are-opaque)). No operation takes a group name, a recipe, a
grant, a store path, a listener, a tenant or a memory size, so a `Places` reaches only
Places registered under its class. `Ref` is plain and `send`. It has no codec, so a program cannot
store one or send one to another Place: `delegate` is the only way to give another birth a grant. `Denied` means the grant was narrowed past this call
([CAP-7](#cap-7-attenuation)). `Unavailable` means the host gave no answer. The call changed
the catalog or it did not, and calling again with the same arguments is safe. `InDoubt`
means that the request was sent and its answer was lost. Repeat it with the same `Intent`.
`SourceStopped` ends a fork whose source stopped during each of 3 captures. `Busy` means the host
refused the call for now, and `RequestTooLarge` that the request exceeds the frame the
`places` stream carries. `Waited(text)` means that the call waited 10 seconds in vain and did
nothing, and says for what ([order](launch.md#places-operations)). `Exposed(text)` answers an
`expose` that differs from the birth's open exposure, and names the difference.
`Unserved(text)` answers an `expose` for a protocol that the version the Place runs
[does not serve](launch.md#front-route), and names the protocol.
`HostFull` answers an `expose` when the host keeps as many open publications as it may.

The `PublicationGuard` of `publish` says what the caller expects of the App's installation.
`None` expects nothing, whether the App runs from source or from an installed release.
`Installed(revision)` requires that installation revision, and publishes the member that
the operator reviewed in it ([launch](launch.md#places-operations)).

For `publish`, `Uncompiled(report)` means the source or its compiled recipe failed a check.
`BuildUnavailable(report)` means the host could not complete the build. Retry the same
tree and `Intent`. Both reports carry up to 4096 bytes of UTF-8.

### CAP-6: No ambient input

No operation without a capability argument observes anything outside its arguments: there
is no ambient clock, randomness, environment, input, thread identity or address, and no
observable hash seed. No value depends on where a block is placed in memory, and no
operation reveals the order in which `Unique` values were made
([MEM-18](memory.md#mem-18-pools-are-library-code)). The `Map` hash seed enters at the
replay point and no value depends on it or on the placement salts and strong placement key derived from it
([SEM-5](semantics.md#sem-5-maps)).

### CAP-7: Attenuation

A capability can be narrowed by its module's functions: a `Dir` to a subdirectory or to
read-only access, a `Net` to a subset of its rules (including its `Tls` rules,
[TLS-3](tls.md#tls-3-authority)), a `Secret[Bytes]` to fewer destination names, an `Env` to fewer
variable names ([env](../../core/std/api/env.md)), an `Exec` to fewer profiles,
argument forms, environment keys or cwd labels
([EXEC-2](exec.md#exec-2-launch-profiles-and-narrowing)). A narrowed
capability never permits more than its source. No operation widens a capability or
combines two into more than either.

`host.read_only(d: Dir) -> Dir` narrows a directory to read-only access without a host effect.

`Tasks` authorizes `task.spawn`, `task.spawn_unit`, `task.spawn_unit_on` and their
`try_` forms. Each call takes `bytes n`, zero or more inputs and a final plain worker. Spawn charges the reservation
and task overhead against the spawner's current limit and sets the child's root byte limit
to `n`. The unused reservation returns when the child ends. All three raise `Capacity` on
refusal. `try_spawn`, `try_spawn_unit` and `try_spawn_unit_on` return the capacity error with the
inputs as unit, one value or an ordered tuple. These limits apply at each spawn. The `task` module has no operation to
narrow a `Tasks` value by child count.
A task set holds only handles its owner already has. Set operations and timed
joins reach `Tasks` under CAP-10 like ordinary joins. They take no extra grant
argument and cannot spawn. A deadline uses the supplied `Clock`.
The scoped callback passed to `task.map`, `task.map_ranges` or `task.all` chooses how to start each
child. Each spawn checks its own grants and budget.
See [CONC-3](tasks.md#conc-3-spawn) and [CONC-15](tasks.md#conc-15-units).

`cores.split(c: Cores, n: u32) -> Result[Cores, Capacity]` attenuates `c` by moving `n`
unlent cores into a new owned `Cores` resource within the same unit, charging
`charge::CORES_HANDLE` (64) bytes against the current limit ([MEM-24](budgets.md#mem-24-logical-charges))
uniformly for every split including `n == 0`. Dropping a split refunds its 64-byte charge
and returns its unlent remainder to its nearest live ancestor. Returning a lent core when a
helper spawned with `task.spawn_unit_on` is joined or cleaned is a refund of previously lent
capacity, never a widening.

`places.restrict` keeps only the listed operations of the ones a grant already allows.
`ensure_only` keeps `Ensure` and `List`. An excluded call answers `Error(Denied)` before any
frame is sent. `Refer` allows `places.ref`, `Link` allows `places.wire`, and `List` also
allows `inspect`.

`Hosted` allows [hosted App calls](app.md#calls-from-a-serving-place) on the serving Place's own
channel. Use `places.restrict(p, [places.Hosted])` to pass only that operation. A nonempty
key prefix or a missing `Hosted` bit returns the denial frame `Some(b"\x04")` locally.
A serving Place can also use `seed_hosted_exchange` with its own `Seed`.
It needs no `Places` operation bit and grants no list, creation or management rights.
Both exchanges accept only opcode 21 followed by one nonempty field with its exact
little-endian u64 length. Each returns the status byte followed by the answer body,
or `None` for invalid framing or a lost answer. The host checks live consent for the
sending birth on every request.

`within` keeps only application keys that start with `prefix`. This applies to both the
new and parent keys of `ensure_from`; it also applies to `inspect`, `resolve_cut`, `ensure`, `remove`, `upgrade`
and the Places returned by `list`. Narrowing twice keeps both prefixes and never
restores a dropped operation. Publication, staging and service operations name no key, so
they answer `Error(Denied)` through a grant narrowed by `within`, even by an empty prefix. A
grant that only `restrict` narrowed still publishes, stages and controls services with the
operations it keeps. The prefix is a byte prefix and the test knows nothing of how a
key was built, so a caller that builds composite keys must make them prefix-free: with
keys of the form tenant id followed by session id, `within(sessions, "ab")` also reaches
the sessions of tenant `abc`. In `hirsel.ai/tenants@1`, keys are built only by `keys.join`, which
writes each component length-prefixed, and `keys.prefix` returns the encoded leading
components to narrow by ([TEN-1](tenants.md#ten-1-keys)). A `Seed` has no narrowing.

`places.generation` reads the namespace generation the launch bound to a grant, without a
host effect. A narrowed grant has its parent's. A restore moves the namespace to a new
generation, so store a pending `Intent` whole: retrying it after a restore then fails
instead of acting on the restored namespace.

`places.attenuate` makes a weaker `Ref` with fewer rights, a shorter life or fewer
unanswered calls. A holder with `Delegate` may pass those same or narrower rights to another
Place, which may do the same if it received `Delegate`. Each call counts against every
ancestor’s credit limit. Revoking a `Ref` closes it and every `Ref` made from it, and leaves the
one it came from open ([Place references](launch.md#place-references)).

```hirsel signatures core/places
pub type Operation: key + send = Ensure | List | Remove | Publish | Upgrade | Fork | Expose | Grant | End | Status | Control | Link | Refer | Hosted
pub fn hosted_exchange(p: Places, request: Bytes) -> Option[Bytes]
pub fn restrict(p: Places, operations: List[Operation]) -> Places
pub fn ensure_only(p: Places) -> Places
pub fn within(p: Places, prefix: Bytes) -> Places nowait
pub fn generation(p: Places) -> u64
```

### CAP-7a: Scoped operation values

Libraries may package one already-authorized operation in an opaque resource and hand it
to another task. The resource is the proof that its constructor checked the operation's
shape. Its fields remain private, and its consuming operation reuses the original
capability and provider checks at execution. A resource can therefore move a narrowly
selected action without becoming a new authority or an ambient token.

The standard file library exposes this pattern as `file.PendingOpen`. Its constructor
checks a relative path, then stores that path, an `OpenMode` and the supplied `Dir` in a
sendable one-shot resource. `file.open_pending(take p)` consumes it and calls the same
host open primitive as `file.open_raw`. A refusal to allocate the resource returns all
three original fields. The value carries no permission to list, narrow or reopen the
directory, and dropping it performs no host operation. Since it is an owning resource,
the type system prevents a second use after the `take`.

This is a library pattern, not a language feature. Hirsel has no generic authorization
helper and no language-wide `credits` field. Providers that need quotas define their own
named state, such as `max_in_flight` or `max_uses`, and specify when it is charged and
refunded. `Places.Ref.credits` remains a Places-specific bound on unanswered concurrent
calls. Likewise, `_via` names adapter functions in libraries. `transact_via` and
`query_as_via` receive an app-owned adapter and keep the raw runner caller behind that
adapter. `_via` has no compiler or type-system meaning.

### CAP-8: The replay point

Every input the run did not compute passes one **replay point**: each provider operation's
result, each scheduler choice of [CONC-10](tasks.md#conc-10-event-order), and the entry's
arguments, which include its grants, its root limit and its launch metadata
([launch](launch.md)). The Map hash key is not among them: every run, a replay included,
draws its own from host entropy at entry, no recording holds it, and nothing observable
depends on it ([SEM-5](semantics.md#sem-5-maps), [PROG-11](programs.md#prog-11-map-index)). A provider operation passes the replay point twice: at issue, before any host
effect, and at delivery, before its result reaches the task. Each input enters the run once,
at its own point, and nothing outside the run reaches a value except through such a point,
or through a native foreign call, which is not a replay point and which no recording build reaches
(a Wasm call reads only values the run computed, [FFI-14](foreign.md#ffi-14-determinism-traps-and-replay))
([FFI-8](foreign.md#ffi-8-a-program-that-reaches-foreign-code-is-never-recorded-replayed-or-reused)).
A scheduler choice is an input; the result of an event is not, since the order and the
run's other inputs determine it, so the same choices give the same `receive`,
`try_receive`, `latest.read` and count. Once issued, an operation delivers exactly one
result ([CONC-7](tasks.md#conc-7-cancellation-points)). Given the same values at the
replay point in the same order, the run behaves identically
([SEM-8](semantics.md#sem-8-determinism)).

A read readiness wait ([NET-1](net.md#net-1-socket-operation-declarations)) is a provider
operation of its own, on the half it names. At issue it passes the half and its deadline;
at delivery it passes only its outcome (ready, `TimedOut`, `Aborted` or an error), with no
bytes, length or capacity. The receive that follows is a separate operation with its own
issue and delivery. Served, issue is the port's `Ready(socket)` call and delivery is its
reply. The wait adds no ordering beyond what these two points already give any receive on
the same half.

The replay point is a position in every run, not a mechanism: a build without recording
machinery has the same points and does nothing at them beyond the operation itself. They
are where a recording build observes each input once (CAP-9). Passing the replay point makes
nothing durable.

### CAP-9: Recording is outside the program

No program operation, type or cause takes, returns, names or reports a recording or a
replay. A **recording** is a trace of a run made without altering the code: the launcher or
the test runner makes it from a **recording build** of the unmodified program, and replay
is a tool run against a recording. Both are specified with the tools
([recording and replay](../recording.md)), with the recording's format, which recordings a
replay accepts, how a replay compares what the run does with what was recorded, and its
verdicts.

Recording is an optional switch, off by default, and independent of every other build
choice. A build without the switch contains no recording machinery. A recording build is
the same program, for the same target and engine at the same optimisation, with that
machinery added; it runs with recording off or on. Coverage is a second such switch, with
the same guarantee ([coverage](../coverage.md)): a coverage build is the same program with
records of the reached functions and arms added that no program operation reads, and it
makes the same observations as the build without it. There is no other build split: no build mode, optimisation level or
debug setting turns recording or coverage on or off, or changes what a program means
([PROG-6](programs.md#prog-6-one-meaning)). For recording, in all three (no switch, the
switch with recording off, and with it on), a run given the same values at the replay point
(CAP-8) in the same order makes the same observations
([SEM-8](semantics.md#sem-8-determinism)): its values, output and outcome, its causes and
their sites, its charges and `Capacity` refusals, its steps and slice ends, its events, and
its provider operations and their arguments. A recording observes the run and decides
nothing in it: it charges no limit, takes no step, adds no event, poll or provider
operation, and changes no delivery. When a recording fails, the run goes on unchanged and
the tool reports it; when a replay diverges, the tool ends that replay and reports where.
Neither reaches the program.

A replay compares the program against the recording it is given, and does not establish
which execution produced it. A recording is a file of the recording user, so any process of
that user can rewrite it, including a child of a run granted `Exec`
([EXEC-8](exec.md#exec-8-exec-at-the-replay-point-and-served-exec)). A deployment that
needs recording integrity against such a child keeps the recording where the child cannot write
it, or does not record that run.

A recording is for diagnosis and testing and makes no durability promise: nothing resumes
from one, and a crash ends it where it falls. The store is the one durability contract: a
commit to a disk store survives any crash once `store.durable` has returned for it
([store](../../core/std/api/store.md)), and nothing else promises that work survives a
crash. `host.sync` and `host.sync_dir` are the host barriers beneath it
([core](core.md#contracts-the-signatures-do-not-state)); `host.write_behind` is not one. A program whose work must survive
a crash without repeating an outside effect wraps each such effect in the store's step
library, which commits a started row before the effect and its result before the result is
used ([runner](../../core/std/api/runner.md#store-triggers)).

**Simulation.** `hirsel test` runs native code against the host
([test engines](cli.md#test-engines)), and a selected test whose parameters need a grant the
command does not give is refused before anything runs. A test that needs controlled inputs
makes them itself with `provide` ([core](core.md#provide)): a virtual `Clock`, a seeded
`Random`, or a `Stdout`, `Stderr`, `Dir`, `Net` or `Exec` that the test's own code answers.
[`std.sim.net`](../../core/std/api/sim/net.md) serves a simulated network this way.
Wire cause number 9 stays retired. Choose a testing or recording tool by what the run needs:

| need | tool |
|---|---|
| a substitute `Clock`, `Stdout`, `Stderr` or `Dir` for a test | `provide.clock`, `provide.stdout`, `provide.stderr` or `provide.dir`; for a `Dir`, also a granted scratch directory |
| controlled network input and time | a `std.sim.net` network served with `provide.net`, and a virtual clock |
| recording a run and its scheduling, then replaying it with no host | a recording build and replay (above) |
| a program's own record of its calls, for re-execution | ordinary code over the store, as the replay corpus (`core/corpus/m2b/replay`, `m2b.journal`) and the runner's durable replies do |

### CAP-10: Reachability

A value of capability type is reachable by a run's code only:
- from `main`'s parameters, which the run's configuration grants (CAP-4);
- from a `provide.*` call in code that runs at run time, which makes a capability of virtual
  construction (CAP-2, [core](core.md#provide); `core/core/provide.hirsel`);
- by attenuating a capability already reachable (CAP-7), which never permits more than its
  source.

Every other way a value reaches code, through a constant, a closure's environment, decoded
bytes, a type argument or a constant's initialiser, carries no capability that did not come
from one of these three. So a function's authority is what its arguments hold (CAP-3).

With the `Refer` right, `places.ref` attenuates `Places` to a `Ref[A, R]` for one entry
of one birth. A [dependency ceiling](packages.md#11-dependency-authority) that permits
`Places` therefore covers `Ref` operations. A `Ref` ceiling alone cannot authorize `Places`.

Each rule below closes one path by which a capability could appear anywhere else. Each is
checked before any code runs.

| rule | the path it closes |
|---|---|
| [CAP-2](#cap-2-capabilities-are-opaque), [PROG-2](programs.md#prog-2-visibility) | building or opening a capability outside its module: a capability type is opaque |
| [CAP-1](#cap-1-authority-is-explicit), calls | reaching the world without a capability: a call that leaves its capability argument out is refused |
| CAP-1, constants | a capability in a top-level constant, which code could read without receiving it: a constant whose type holds a capability at any depth, `Option[Dir]` included, is refused at its type |
| [PROG-3](programs.md#prog-3-entry) | authority entering at the entry other than by grant: `main`'s parameters are unmarked capability types, `Args` or `RawArgs` |
| [LANG-14](language.md#lang-14-captures) | a callable value holding authority of its own: an owning closure that captures a value holding a capability is refused |
| [OWN-4](ownership.md#own-4-bounds) with OWN-2's holds sets | a capability hidden inside a type from the rules here: each type's holds set is computed from its fields, and a type parameter holds what its bounds allow, so a `T` without `inert` or `codec` may hold one and every check above sees it |
| the `codec` and `inert` bounds (OWN-4, [SEM-10](semantics.md#sem-10-codecs)) | a capability built from bytes: `codec` implies `inert`, an empty holds set, so no capability and no type holding one has a codec, a codec type's field that holds one is refused, and no decode (store, wire, tape or `via`) builds authority |
| LANG-20's closed list ([language](language.md#lang-20-constants)) | a capability made at compile time: an initialiser has no parameter, so a call that needs a capability is refused by CAP-1, and reaching a `provide` function, or any other function on the closed list, stops the constant's run and refuses it |

`runtime.root_limit` (`core/core/runtime.hirsel:2`) is the named exception to CAP-6: it takes
no capability and reads the run's root limit, a number the run's configuration sets. It
returns a `u64`, never a capability, so it confers no authority and leaves the invariant
whole. It is on the closed list, so no constant's value depends on it.

The invariant binds the run's own code. Code behind a `Foreign[I]`
([FFI-4](foreign.md#ffi-4-the-foreign-capability)) and a child an `Exec` grant starts
([EXEC-1](exec.md#exec-1-an-exec-grant-confers-what-its-programs-can-do-and-hirsel-does-not-confine-them))
are outside it: the grant confers what they can do.

### CAP-11: The telemetry sink

`Telemetry` is the capability to write to the telemetry sink of the unit that runs the
code. It is an entry grant (CAP-4), plain like `Clock`, and nothing in a program makes one:
it has no `provide` constructor and no attenuation. The four sink operations of core's
`telemetry` module take it:

```hirsel signatures core/telemetry
pub fn emit[E: plain](t: Telemetry, name: Name, e: E) nowait noalloc
pub fn open(t: Telemetry, span: SpanId) nowait noalloc
pub fn close[E: plain](t: Telemetry, span: SpanId, name: Name, e: E) nowait noalloc
pub fn add(t: Telemetry, c: Cell, n: u64) nowait noalloc
```

**Write-only.** Each operation returns `()` whatever the sink did. No operation reports
whether a record was kept, how full the sink is, a time or a count, and a run with no sink
behaves as a run with one. So a sink operation passes nothing through the replay point
(CAP-8) and is no observation (CAP-9): it charges no limit, admits nothing, takes no
scheduler turn, is no cancellation point and is no provider operation (CAP-5).

**Records.** A record is the held bytes of a `plain` value `e`, at most 240 of them. A call
of `emit` or `close` whose `E` holds more than 240 bytes is refused at the call, and so is
one whose `E` names a type parameter, whose size the call does not fix. A `plain` type
holds no `String`, `Bytes`, `Secret[T]` or other block, so a record cannot carry one
([OWN-4](ownership.md#own-4-bounds)).

```hirsel
fn under(t: Telemetry, n: telemetry.Name, e: Inline[u8, 240]) { telemetry.emit(t, n, e) }
fn over(t: Telemetry, n: telemetry.Name, e: Inline[u8, 241]) { telemetry.emit(t, n, e) }  // refused: CAP-11, 241 bytes
fn open_type[E: plain](t: Telemetry, n: telemetry.Name, e: E) { telemetry.emit(t, n, e) }  // refused: CAP-11, E is a type parameter
```

**Names and spans.** A `Name` is a `u32` id that the program numbers itself; an id is below
2^31, and bit 31 marks a record that reports a failed status. A `SpanId` is a span's eight
bytes read in network order as one word, and zero names no span. `open` stamps a span's
start and `close` appends one record for it; the times are the sink's and never program
values.

`std.telemetry` adds bounded structured events over that sink. `with_label` derives a
scope value with up to four inline key/value labels. Labels keep outer-to-inner order, and
a duplicate key overwrites in place. Distinct labels after the fourth are dropped and
counted. `event`, `debug`, `info`, `warn` and `error` keep positional fields in order,
truncate text only at a UTF-8 boundary, and report scope plus field overflow in the record.
`error` uses the same failed-name bit as an Error event. `publish_names` emits bounded
startup records for up to 256 static names (1 to 64 UTF-8 bytes each) and 256 counter
blocks, using the [event and startup layouts](../../core/std/api/telemetry.md#startup-records).
The Telemetry Unit keeps that dictionary
per `(slot, sink)`, so a missing publication or a dropped registration resolves as
`name.N` and never borrows a name from another source.

**Cells.** `add` adds `n`, wrapping, to the counter `cell` names, and an update is never
dropped. The program numbers its cells itself. A `Counter[D]` names a block of cells keyed
by `D`: `telemetry.dims(c)` is the number of cells it holds, the variant count of `D`, or 1
for a type with no variants, and reads only `c`'s type; `telemetry.dim(d)` is the ordinal,
in declaration order, of the outermost variant of `d`, or 0 for such a type. A variant's
payload enters neither.

```hirsel signatures core/telemetry
pub fn dims[D: key](c: Counter[D]) -> u64 nowait noalloc
pub fn dim[D: key](d: D) -> u64 nowait noalloc
```

**The read side.** `TelemetrySource` is the capability to read every unit's sink. It is a
separate type and no configuration grants one. The host supplies it to the entry of the
toolchain's Telemetry Unit, the `telemetry` package the toolchain ships; any other entry
that declares one is refused (PROG-3), and so is a test (PROG-4). No run started from a
person's configuration holds it.

A process's sinks are its sink region, which the launcher makes and the runtime maps
before any guest code runs; no program makes or attaches a sink
([launch](launch.md#the-telemetry-unit)). A process started without a region has no sink.
The Unit reads the regions the launcher hands it, each held in a region slot. A sink is
numbered: the units from 0, then the tied threads.

`drain` moves whole records out of one sink of the region in `slot`, oldest first, into
the bytes of `into`, and frees their ring space. A record is its two header words and
then its body, each word little-endian. The first header word is `kind | flags << 8 |
body_bytes << 16 | name << 32`. The second is the record's stamp. Event (kind 1) bodies
are the payload. Span (kind 2) bodies start with the start stamp and span id, then the
payload. Flag bit 0 means the start stamp is absent. Loss (kind 3) bodies hold ordinary
and failed drop counts and the first and last drop stamps. Records pad their bodies to
a whole word. A record that does not fit `into` whole stays in
the ring. The result is the number of bytes written, 0 for an empty or absent sink. The
region's writer may be foreign code: a backlog larger than the ring, or a record longer
than any record or than the backlog, ends the drain, and the backlog is discarded and
counted.

`cell` reads one word of a sink's cells and is 0 past their end or when absent. Eight
state words come first: `open_lost`, `cell_lost`, the ordinary and the failed records
dropped and not yet reported by a `Loss` record, the ring bytes in use, the ring bytes,
and the counter and histogram bounds. The counters follow, then 67 words for each
histogram: its sum, its zero count and 65 base-2 buckets. Sink 2^64-1 reads the region:
word 0 is the transfer it is held under (0 for an empty slot), word 1 its process kind,
word 2 its sinks, word 3 the records written with no sink and word 4 the backlogs
discarded. Slot 2^64-1 reads the Unit: word 0 is the number of region slots, word 1 the
present reading of the clock every record's stamp comes from, so a reader can place a
stamp in wall time, and word 2 the processes the launcher started with no region.

```hirsel signatures core/telemetry
pub fn drain[B: plain](s: TelemetrySource, slot: u64, sink: u64, mut into: B) -> u64 nowait noalloc
pub fn cell(s: TelemetrySource, slot: u64, sink: u64, at: u64) -> u64 nowait noalloc
```

