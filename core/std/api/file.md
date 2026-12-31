# File

[API overview](../API.md). [Operations and contracts](../file.hirsel). [Dir](dir.md).

Files use core's `HostFile` resource directly. An open file owns its position;
its finalizer closes it and discards the close error, while `close` exposes it.
Read, Write, Append, CreateNew and ReadWrite retain the host modes' distinct effects.
`file.Error` has the variants `Io(IoError)`, `NotUtf8` and `WrongKind(Kind)`.
When `file.read`, `file.read_string`, `file.read_bounded` or `file.read_string_bounded`
fails with `Denied` or `Other(21)`, it inspects the path with `host.stat` and reports
`WrongKind(kind)` when the entry is not a regular file (`Directory`, `Symlink` or `Other`).
A real permission failure on a regular file stays `Io(Denied)`, and a successful read makes
no extra call. The reported kind describes the path at the moment of the lookup.
`file.obstacle(d, p)` inspects `p` and, on `Denied` or `Other(20)`, its ancestor prefixes up
to `d`, returning `Some((at, kind))` for a non-regular entry at `p` or a non-directory
ancestor `at` at the moment of the lookup, or `None` otherwise. A refused buffer
growth raises `Capacity`. Cleanup closes the file and refunds the buffer.

`file.open_raw(d, c, mode)`, `file.remove_raw(d, c)` and
`file.rename_raw(d, from, to)` take [validated raw paths](dir.md#raw-paths).
They use the same open modes, confinement, removal and regular-file rename rules as
the text operations. Both rename operands can name nested paths below `d`. Replay compares
the same operation, directory identity and exact name bytes as for an equivalent text path.

Each operation's `Prefix:` clause names effects that survive error or cancellation.
`file.stat(mut f)` reports the open file's kind, size and modification time
([Dir, Metadata](dir.md#metadata)).
`file.posix_metadata(f)` gives the open file's `PosixMetadata`, including its inode, device, owner,
group and permission bits ([directory rights](dir.md)). It describes that file even after its name was replaced or
removed. The `Dir` that opened `f` must have held `host.ReadPosixMetadata` at the open.
Otherwise, and for any file from another source, the answer is `Denied`.

`file.create_mode(d, name, mode)` creates a regular file and opens it for writing. Its permission
bits are `mode` less the process umask. Creation is exclusive: any occupied name, also a link
that points nowhere, gives `Exists`. `file.set_mode(mut f, mode)` gives an open file exactly the
bits in `mode`, whatever the umask is, and reads them back. Both need `host.SetMode` on the
`Dir`, and `host.CreateExecutable` for any execute bit ([directory rights](dir.md)). A mode above
`0o777` gives `Denied`.

`file.set_mode` takes only a file that this program created exclusively and has open from that
creation, by `file.create_mode`, `file.create_temp`, `CreateNew` or `dir.create_executable`.
The rights that count are those the `Dir` held then. A file opened by name gives `Denied`.
Temporary files start at `0o600`. To replace a file and keep its mode, read the
mode with `file.posix_metadata`, create the new file under another name, write it, give it that mode and
rename it.

`file.read_into` and `host.read` append to the existing prefix and return the count.
`Ok(0)` means EOF. A full buffer, including one with capacity zero, gives
`Error(NoSpace)` before issue, even at EOF, and leaves the cursor and buffer unchanged.
Clear the buffer before reading the next chunk, or reserve space to keep the prefix.

## Bounded reads

```
pub type BoundedReadError = ReadError(Error) | TooLarge(u64)
pub fn file.read_bounded(d: Dir, mut out: Bytes, p: String, max_bytes: u64) -> Result[(), BoundedReadError] waits
pub fn file.read_string_bounded(d: Dir, mut out: String, p: String, max_bytes: u64) -> Result[(), BoundedReadError] waits
```

The readers append to `out` and reserve the open regular file’s reported size first when it
fits the limit. They read to EOF and grow `out` if the file grows. They append the whole file
through `max_bytes` bytes, inclusive, and any error leaves `out` at its entry length. The first excess byte causes
`Error(TooLarge(max_bytes))`. Other errors wrap the existing `file.Error` in
`ReadError`. The string reader checks the byte limit before decoding. Invalid
text within the limit gives `ReadError(NotUtf8)`. A refused allocation raises
`Capacity`.

## ReadWrite

`OpenMode` gains `ReadWrite`. It opens a file for reading and writing, creates it when it
is absent, and never empties it (`O_RDWR | O_CREAT`, Go's `os.OpenFile(name,
os.O_RDWR|os.O_CREATE, 0o666)`, Rust's `read(true).write(true).create(true)`). It is the
one mode in which a program reads back what it wrote through one handle, and it is the
mode a store opens its files with. The failures and replay of `open` are unchanged:
`NotFound` when a parent is missing, `Denied`, `Other(errno)`, and on failure nothing is
created. A cancellation at delivery closes the handle and may leave the file created.

## Positioned I/O

```
pub fn host.read_at(mut f: HostFile, at: u64, mut buf: Bytes) -> Result[u64, IoError] waits
pub fn host.write_at(mut f: HostFile, at: u64, b: Bytes) -> Result[(), WriteError] waits
pub fn file.read_at(mut f: HostFile, at: u64, mut buf: Bytes) -> Result[u64, IoError] waits
pub fn file.write_at(mut f: HostFile, at: u64, data: Bytes) -> Result[(), WriteError] waits
```

`read_at` reads from offset `at` and `write_at` writes at offset `at` (`pread` and
`pwrite`, Go's `ReadAt` and `WriteAt`, Rust's `FileExt::read_at` and `write_all_at`).
Neither moves the file's position.

- **Reading.** `read_at` appends at most the spare capacity of `buf` and returns the count.
  `Ok(0)` means `at` is at or past EOF. Zero spare capacity gives `Error(NoSpace)`. A
  shorter count than requested is a partial read, as with `host.read`. A failed read has
  appended nothing.
- **Writing.** `write_at` writes all of `b`, extending the file when the range passes its
  end. Bytes skipped over by a write past the end read back as zeros. A `WriteError`'s
  `written` bytes, from `at` onward, stay written.
- **Modes.** `read_at` needs a Read or ReadWrite handle, and `write_at` needs a Write,
  CreateNew or ReadWrite handle. Any other handle gives `Denied` before issue, with no host
  effect. `write_at` on an Append handle gives `Denied`, because Linux `pwrite` would append
  instead of writing at `at`, which Go also rejects.
- **Failures.** `Denied` as above. `Closed` for a closed handle. `Other(errno)`, for example
  `EFBIG` or `ENOSPC`. `at + len(b)` overflowing `u64` is `Bounds`, a failure checked before
  issue.
- **Charging.** Nothing is admitted, and the bytes land in capacity the caller already
  holds.
- **Replay.** Issue: the handle's ordinal, `at`, and the spare capacity or the canonical
  bytes. Delivery: the bytes read, or the committed count. Neither waits after issue, and
  each is a cancellation point at issue only. A write cancelled at delivery leaves its
  bytes written. Durability is still `host.sync`'s alone (`host.write_behind` only paces writeback)
  ([core](../../../docs/spec/core.md#contracts-the-signatures-do-not-state)).

## File locks

```
pub opaque resource type Lock: send
pub type LockError = Held(HostFile) | Io(IoError, HostFile) | Capacity(Capacity, HostFile)
pub fn file.try_lock(take f: HostFile) -> Result[Lock, LockError] waits
pub fn file.unlock(take l: Lock) -> Result[HostFile, (IoError, HostFile)] waits
```

`file.try_lock(take f)` acquires an exclusive non-blocking lock (`host.try_lock`) and
wraps `f` in an opaque `Lock` resource whose finalizer calls `host.unlock`. It reserves
the 40-byte `Lock` before asking the host, so `Error(Capacity(c, f))` leaves the file
untouched and returns it open and unlocked. `Error(Held(f))` and `Error(Io(e, f))`
refund the `Lock` and return `f` unlocked. `file.unlock(take l)` unlocks the handle and
returns `f` still open (or `Error((e, f))` on an unlock failure), ending `l` once.

## Replace

```
pub fn host.mkstemp(d: Dir, mut name: String) -> Result[HostFile, IoError] waits
pub fn file.create_temp(d: Dir, mut name: String) -> Result[HostFile, IoError] waits
pub type ReplaceError = NotReplaced(IoError) | Unsynced(IoError)
pub type ReplaceSync = NoSync | FileOnly | FileAndDir
pub fn file.replace_with(
    d: Dir,
    name: String,
    data: Bytes,
    sync: ReplaceSync,
) -> Result[(), failure.Failure[ReplaceError]] waits
pub fn file.replace(d: Dir, name: String, data: Bytes) -> Result[(), failure.Failure[ReplaceError]] waits
```

`file.replace_with` makes the replacement atomic to readers in every mode. `NoSync` writes the
temporary file and renames it without a sync. `FileOnly` syncs the temporary file before the
rename. `FileAndDir` also syncs the directory after the rename. `NoSync` can leave the new name
with missing or partial contents after a crash or power cut. `FileOnly` can bring back the old
file. `FileAndDir` gives the old-or-new complete-file result across the two sync barriers.
`Unsynced` can only report a failed directory sync. `file.replace` is the same operation with
`FileAndDir`.

```hirsel
let state_dir = std.dir.narrow(d, "state")?                   // once, at startup
std.file.replace(state_dir, "cursor.json", payload) ?=> |f| f.primary   // each save
```

`name` is one component, so the file is directly in `d`'s root. A program that saves into
a subdirectory narrows to it once (`dir.narrow`, or `dir.create_dir_all` when the
directories may not exist yet, [Dir, Creating parents](dir.md#creating-parents)) and keeps that `Dir`. The directory sync
covers only the names in a `Dir`'s root (core.md, `host.sync_dir`), and a narrowed `Dir`'s
descriptor stays open until the run ends (dir.md, Narrowing), so narrowing inside every
call would cost one descriptor per call.

**Temporary files.** `host.mkstemp(d, mut name)` is `host.mkdtemp` for a file. It checks
before issue that `name` has at least `host.TEMP_NAME_SPARE_BYTES` of spare capacity, failing with `Bounds`
otherwise. It creates a new, empty regular file in `d` named `name`'s bytes followed by a
fresh suffix of 1 to `host.TEMP_NAME_SPARE_BYTES` ASCII letters and digits, as one exclusive create (`O_CREAT |
O_EXCL`, never an existing file). It appends only the suffix to `name` and returns the file
open for writing, as the `CreateNew` mode does. The prefix rules are `mkdtemp`'s: a prefix
with which the name is not one valid component gives `Denied`, and on an error nothing is
created or appended. A Unix host creates the file with mode 0600, whatever the umask. It is not removed automatically. `file.create_temp` is the std name, as
`dir.create_temp` is for `mkdtemp`.

**The sequence.** `replace_with` does, in order:

1. Refuse before issue, with `NotReplaced(Denied)` and no host effect, a `name` that is not
   a valid path of exactly one component (`path.is_valid` and no `/`).
2. `host.mkstemp(d, mut tmp)` with the prefix `.hirsel-tmp-1` if `name` begins with
   `.hirsel-tmp-0`, or `.hirsel-tmp-0` otherwise. Neither choice can create the target
   itself, even when the target is absent and the suffix is predictable. The native host
   appends 32 hex digits, for a 45-byte name. The same capacity covers every allowed
   provider suffix.
3. `host.write` all of `data`, then `host.sync` the file for `FileOnly` or `FileAndDir`, then
   `host.close` it.
4. `host.rename(d, tmp, name)`.
5. `host.sync_dir(d)` for `FileAndDir`.

The error is a `std.failure.Failure` whose `primary` is the
`ReplaceError`. A failure in steps 2 to 4 returns `NotReplaced(e)` with effect `Unchanged`.
Before it returns, `replace_with` removes the temp file (`host.remove`) if step 2 created it. If
that removal fails, the failure's `cleanup` records step `remove temp`, the temp file's
name as the resource and the removal's error as the reason. `name` still holds its old
contents, or is still absent. A failure in step 5 returns `Unsynced(e)` with effect
`Committed`. Readers already see the new contents, but whether `name` survives a host
crash with them is an unknown outcome (core.md, sync barriers). The caller may call
`host.sync_dir(d)` again, but a later success says nothing about this rename. Every error
passes through from the host primitive that failed:

- `NotReplaced(Denied)` when `d` is read-only (`host.read_only`) or when `name` exists and is
  not a regular file or symbolic link. `host.rename` moves or replaces the final link itself,
  never its target. Moving a symbolic-link source requires `host.CreateLink`; replacing a
  symbolic link at the destination with a regular file does not. A directory or other kind
  at either final component is refused.
- `NotReplaced(NotFound)` cannot come from `name` itself, because replace creates it when
  it is absent.
- `NotReplaced(Other(errno))` for, for example, `ENOSPC` or `EDQUOT` from the write or the
  sync, or `EMFILE` from the create.

`Prefix:` (what a failure, a cancellation or a crash leaves):

- After a `NotReplaced` return, `name` is unchanged and the temp file is gone, unless its
  removal failed, which `cleanup` then names.
- A cancellation at any wait point from step 2 to step 4 (each is a
  [cancellation point](../../../docs/spec/tasks.md#conc-7-cancellation-points) at
  issue) stops `replace` without its removal step. Cleanup closes the temp file,
  and the file stays in `d` under a `.hirsel-tmp-` name. `name` is unchanged.
- A cancellation observed at the delivery of step 4 leaves `name` holding the new contents
  for readers. A cancellation at step 5 is `Unsynced`.
- A host crash before the selected barriers complete has the mode-specific results above. It
  may also leave one `.hirsel-tmp-` file. Nothing removes stale temp files automatically (Open,
  below).

The [`save_draft` package](https://github.com/hirsel-lang/hirsel/blob/main/core/programs/save_draft)
is a runnable example. Its editor keeps the latest edit until a save succeeds and tells
`NotReplaced` (readers still see the old draft) apart from `Unsynced` (readers see the new
one, which a crash may undo). Its tests serve the editor a `provide.dir` over a
`std.sim.fs` disk that stays full across retries, then refuse a file sync and a directory
sync, and crash one image both ways.

- **Authority.** `d` alone, writable.
- **Failures.** As above. A refused allocation raises `Capacity` before any host call, and
  cleanup refunds it.
- **Charging.** `replace` admits the 45-byte temp-name `String` under the current limit and
  refunds it before it returns. The data is written from the caller's `Bytes`. No copy is
  made. `mkstemp` admits nothing, and its name bytes land in capacity the caller holds.
  Steps: `replace` makes at most seven host calls, each one step
  ([step bounds](../../../docs/spec/budgets.md#mem-30-step-bounds)), plus O(1) of its
  own, whatever `data`'s length. The host's write time is a wait, not steps.
- **Replay.** Every host call passes its own replay point. `mkstemp`'s issue records
  `d`'s ordinal, the prefix and the spare capacity, and its delivery records the new
  file's ordinal and the suffix, so a replay sees the same temp name.

### Prior art

- Go has no std atomic write. `os.CreateTemp` (`/tmp/ref-go`, go 8eaf19e,
  `src/os/tempfile.go:35`) is the temp-file half. ADOPTED: the exclusive create with a fresh
  random suffix, which is `mkstemp` here. ADOPTED too: its 0600 mode, so a file
  that `replace` writes is private to its owner.
- Rust `tempfile` (`/tmp/ref-tempfile`, tempfile 57a1a34, `src/file/mod.rs:767` `persist`)
  renames a temp file over a path but leaves both syncs to the caller. REPLACED: here both
  syncs are part of the one call, so the durable form is the default one.
- Goose's `write_file_atomic` (`/tmp/ref-goose`, goose d5ae5bb, `stdlib/os.goose:17`,
  `src/runtime_inline.h:4475`) is the same sequence: an exclusive create beside the
  target, write, fsync, close, rename, then a sync of the directory. ADOPTED: the order of
  steps and the removal of the temp file on failure. REPLACED: Goose ignores the directory
  sync's result (`gs_os_sync_dir(p)`), and here it is `Unsynced`. Goose returns one bool,
  and here the error separates not replaced from replaced with unknown durability. NOT
  TAKEN: Goose copies the old file's permission bits (`fchmod`). `replace` needs no right for
  permission bits, so a replaced file has the temp file's mode, 0600.

## Deferred opens

```hirsel
pub opaque resource type PendingOpen: send
pub type PendingOpenError = Invalid(host.NameError) | Capacity(Capacity, Dir, host.RawPath, OpenMode)
pub fn file.pending_open(d: Dir, p: String, mode: OpenMode) -> Result[PendingOpen, PendingOpenError]
pub fn file.pending_open_raw(d: Dir, take p: host.RawPath, mode: OpenMode) -> Result[PendingOpen, PendingOpenError]
pub fn file.open_pending(take p: PendingOpen) -> Result[HostFile, IoError] waits
```

`pending_open` validates `p` with `host.raw_path` before it allocates anything or
packages an operation. The accepted path is one valid relative path below `d`, including
nested components. `pending_open_raw` takes the equivalent already-validated byte path.
Both constructors package exactly `d`, that path and `mode` in one opaque, sendable,
one-shot resource. They perform no host open and create no file. An invalid path gives
`Invalid` with no host effect. A refused resource allocation gives `Capacity` and returns
the original directory, path and mode so the caller can retry or choose another action.

`open_pending` consumes the resource and invokes the same host open operation as
`file.open_raw`. It preserves every `OpenMode` effect and the directory's rights at the
moment of execution. A read-only directory therefore still refuses `Write`, `CreateNew`
and other writes, while `Read` remains allowed. Missing paths, `Exists`, cancellation,
creation and truncation follow the ordinary `open_raw` contract. The pending value cannot
be copied or used a second time because it is an owning resource, and moving it to another
task moves only this exact operation. It grants no directory listing, narrowing or other
file operation.

This is a standard-library operation pattern for handing a preselected action to a worker.
It adds no language syntax, compiler rule or generic authorization type. Hirsel has no
generic `credits` concept. A provider may expose an explicit `max_in_flight` or `max_uses`
field when that provider needs one. `PendingOpen` is one-shot because its resource is
consumed, while `Places.Ref.credits` remains the Places provider's limit on unanswered
concurrent calls. Names ending in `_via`, including Runner's `transact_via` and
`query_as_via`, are adapter APIs in libraries. `_via` is not a language feature and has no
special compiler meaning.

### Open

- **Permissions are not kept.** A replaced file gets a new file's permissions, because
  `replace` works without the rights that copying them needs. A program that keeps a file private would see
  `replace` reset it. With `file.create_mode` and `file.set_mode` a program can do the steps itself and keep the mode. If `replace` used them, it would copy the
  old bits, as Goose does. That change is additive.
- **Stale temporary files.** A crash between `mkstemp` and `rename` leaves a
  `.hirsel-tmp-` file that nothing removes. The prefix does not say which writer owns
  the file: another process may be mid-replace in the same directory, and a removal can
  itself fail. Only a program with exclusive access to the directory can remove a
  leftover it knows it created.
