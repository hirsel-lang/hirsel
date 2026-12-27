# Dir

[API overview](../API.md). [Operations and contracts](../dir.hirsel).

Paths resolve below the supplied Dir capability and cannot leave its tree.
`create_dir`, `create_dir_all`, `remove_all` and `create_temp` use host primitives with replay points
at issue and delivery. Their source contracts state which host effects remain
when cancellation arrives at delivery.

## Byte components

A `dir.Component` is one owned name, not a path or a handle. `dir.component(take bytes)`
checks it without consulting a directory: empty names give `Empty`, `.` and `..` give
`Dot`, and names longer than 1023 bytes give `TooLong`. A slash or NUL gives
`Separator(offset)` or `Nul(offset)` at the first such byte. POSIX backslash is an ordinary
byte. There is no decoding or normalization. `dir.name_bytes(c)` borrows the bytes;
`dir.name_text(c)` borrows them as text only if they are valid UTF-8.

`dir.list_components(d, mut out)` lists `d` itself. It appends `ByteEntry { name, kind }`
in unsigned byte order, keeping previous entries in place. It checks record counts, kind
bytes, lengths and names; a malformed record or duplicate name gives `Io(Other(22))`.
An error leaves `out` unchanged. Use this listing instead of text `list` when names may
not be UTF-8.

`dir.stat_component(d, c)` reports the entry itself, including a final symbolic link.
`dir.narrow_component(d, c)` opens an existing directory, never a final link, and retains
read-only rights. Use the child `Dir` to address another component. `dir.rename_component`
renames a directory within `d` under the same rules as `host.rename_dir`. `dir.rename_dir_bytes`
provides the same operation for raw byte paths across parents. Both forms reject empty, `.`
`..`, NUL and leading-slash components, never follow links, and never overwrite. A name may come
from any source: each operation resolves it under the supplied live `Dir` when issued.

## Directory views

A program receives a [directory view](../../../docs/spec/capabilities.md#cap-4-entry-grants)
from `ReadOnlyDirView("path")` in its manifest or `--grant ReadOnlyDirView=path`. The view is
read-only and holds `host.ReadLinkData` and `host.ClassifyExecutable`. A manifest
`DirView(path: "out", read_only: false, rights: [CreateExecutable, CreateLink])` grants a
writable view with the listed rights. No command-line grant carries a create right.
An ordinary granted root starts with only `host.DiscoverCwd`, and a served root with none. Descending preserves the
effective rights. `host.read_only(d)` removes both create rights, `host.SetMode` and `host.DiscoverCwd`.
`dir.restrict(d, rights)` returns a fresh view of the same directory. It gives
`Denied` for repeated choices or a request that exceeds the parent. Two views of
one directory keep separate rights, even across a rename.

| Operation | Required extra right | Result |
|---|---|---|
| `dir.open_regular(d, name)` | None | A read-only file pinned without following a link or opening a special file for data. |
| `dir.open_regular_at(d, path)` | None | The same file as `open_regular`, at a `Bytes` path below `d`. |
| `dir.classify_executable(mut f)` | `host.ClassifyExecutable` on the opening view | Whether any execute bit is set on that same file. A file from `open_regular`, `open_regular_at` or `open_regular_in` qualifies. |
| `dir.read_link(d, name, mut out)` | `host.ReadLinkData` | Appends the entire target and returns its byte count. Insufficient room gives `NoSpace` and leaves `out` unchanged. |
| `dir.create_executable(d, name)` | `host.CreateExecutable` | A new write-only file with mode 0777 less the process umask. Its owner execute bit is verified on the descriptor. |
| `dir.create_link(d, name, target)` | `host.CreateLink` | A new symbolic link containing the supplied bytes. |
| `dir.root(d)` | `host.ReadRoot` | The absolute path that granted `d`, as written. |
| `dir.posix_metadata(d, path)` | `host.ReadPosixMetadata` and `host.ClassifyExecutable` | A `PosixMetadata` for the entry at a `String` path below `d`. |
| `dir.posix_metadata_component(d, name)` | The same two | The same for an entry of `d` itself. |
| `dir.effective_uid(d)` | `host.ReadEffectiveUid` | The process's effective user ID as a `u32`, to compare with an entry's `uid`. |
| `file.create_mode(d, name, mode)` | `host.SetMode` | A new file with chosen permission bits, open for writing ([file](file.md)). An execute bit also needs `host.CreateExecutable`. |
| `dir.cwd_relative(d)` | `host.DiscoverCwd` | The working directory's names below `d`, outermost first, or `[]` when it is `d`. |

Each name is one `Component`. The path of `dir.open_regular_at` is one or more components
joined by `/`, as raw bytes, so a name need not be UTF-8. No component may be a symbolic link,
even one that stays below `d`, and only the returned file stays open. A scanner can therefore
open any number of nested files from one `Dir`, where narrowing to each folder would keep
every child `Dir` open until the run ends. An invalid path, a link, a folder or a special file
gives `Denied`, and a missing component gives `NotFound`. A path of 4096 bytes or more gives
`Other(36)`.

Both creates are exclusive and give `Exists` for
any occupied name. For `create_executable`, a `WriteError` with `written == 1`
means the check failed after creation, for example because the umask clears the
owner execute bit. An empty file may remain. Other errors have `written == 0`.

A target may contain non-UTF-8 bytes, start with a slash, point upward or name a
missing object. An empty target, a NUL or a length above the platform limit
(4095 bytes on Linux, 1023 on Darwin) gives `Denied` before creation. The host
never follows the target. No right authorizes starting a program.

`dir.cwd_relative` keeps every name's bytes, so a name need not be UTF-8. It gives
`Denied` when the working directory is outside `d`. To find it anywhere, a command-line
program declares `Dir("/")`, which grants the whole filesystem and is
[marked in its policy](../../../docs/spec/cli.md#embedded-policy). The call needs the
launcher's registry, so a build refuses it beside an `Exec` or `InstalledDir` grant.

`dir.root` gives the text of the grant: the path in the manifest, or the one that
`--rebind-dir` put in its place. If a symbolic link is part of that path, it names the
link and not its target. The last part can't be a link, because a launch refuses such a
grant. Only a [`DirView`](../../../docs/spec/capabilities.md) that lists `ReadRoot` has the
right. `Denied` answers a call on any other directory, on one opened below it and in a test. The text gives no access: a program still opens everything
through `d`.

`PosixMetadata` holds `kind`, `size`, `modified_ns`, `changed_ns`, `uid`, `mode`, `inode`,
`dev` and `gid` from one look at the entry. The pair `(dev, inode)` identifies the file
even when another file has the same size and times. `uid` and `gid` identify its owner and
group. `changed_ns` is the time its inode last changed, which a program can't
set, so it moves even when a rewrite keeps the size and puts the modification time back. It
is not the creation time. `mode` holds the permission bits with setuid, setgid and sticky, and
no file type. A symbolic link is described itself, also when it points nowhere. A link earlier in the path is followed
while it stays below `d`, as in `dir.stat`. Without both rights the answer is `Denied`, never a
mode with bits left out. A simulated root from `provide.dir` or `sim.fs.mount` holds no rights and
answers `Denied`; `provide.dir_with_rights` and `sim.fs.mount_with_rights` grant the selected rights
with deterministic metadata ([simulator](sim/fs.md)). The simulator uses device 1, group
1000 and the same inode as `stat`. `dir.stat` needs no
right and has none of the owner, mode or change time. [`file.posix_metadata`](file.md) gives
the same record for an open file.

`dir.effective_uid` answers `Denied` without its right, and on a simulated root without `host.ReadEffectiveUid`.

These operations require live execution. Recording and replay refuse them.
Standalone native objects without a directory view grant lack a view registry and refuse emission. Darwin
refuses regular capture until it can guarantee the same pinned object.

## Scoped directories

Use `ScopedDir` for a walk that can visit more directories than a run can retain as
grants. Each open pins one directory. Drop the handle or call `dir.close(take h)` to
release its descriptor immediately. Children, open files and listings own independent
descriptors and survive closing or renaming their parent. Use [narrow](#narrowing)
when a copyable, run-owned `Dir` is needed.

```
pub type ScopedDir = HostDir
pub fn dir.open_dir(d: Dir, p: String) -> Result[HostDir, IoError] waits
pub fn dir.open_dir_component(d: Dir, name: Component) -> Result[HostDir, IoError] waits
pub fn dir.open_child(d: HostDir, p: String) -> Result[HostDir, IoError] waits
pub fn dir.open_child_component(d: HostDir, name: Component) -> Result[HostDir, IoError] waits
pub fn dir.open_regular_in(d: HostDir, name: Component) -> Result[HostFile, IoError] waits
pub fn dir.entries_in(d: HostDir, at: Option[String]) -> Result[HostEntries, IoError] waits
pub fn dir.close(take d: HostDir)
```

All paths start at the supplied handle. A path has one or more nonempty components,
with no leading slash, NUL, `.` or `..`. No step follows symbolic links, even within
the tree. Invalid paths, links and wrong kinds give `Denied`, absent names give
`NotFound`. `entries_in(h, None)` lists the pinned directory itself. `Some(p)` lists
the directory at `p`. A child inherits the parent's restrictions. `open_regular_in`
opens only a regular file for reading and preserves the opening view's inspection
rights. A scoped handle cannot mint a grant or recover the granted root path.

Scoped operations and the extended metadata calls below require live local handles.
Served directories and listings refuse them with `Denied`. Recording and replay do
not support these operations.

## Narrowing

```
pub fn host.open_dir(d: Dir, p: String) -> Result[Dir, IoError] waits
pub fn dir.narrow(d: Dir, p: String) -> Result[Dir, IoError] waits
```

`dir.narrow(d, p)` returns a `Dir` rooted at the existing directory `p` below `d`
([capability attenuation](../../../docs/spec/capabilities.md#cap-7-attenuation)). It is `host.open_dir`, with
the same confinement as every Dir: every path through the child resolves beneath it,
symbolic links included, so the child never permits more than `d`. This is how a caller
hands a store or another library exactly one subtree (disk stores take
a caller-narrowed Dir). It matches Rust cap-std's `Dir::open_dir` and WASI's
`path_open` with `O_DIRECTORY`.

- **Authority.** `d` alone. The child is a plain, `send` capability like any Dir.
  Copying it copies the designation.
- **Failures.** `NotFound` when `p` is absent. `Denied` when `p` is not a valid path,
  leaves `d`, or names something other than a directory (a final symbolic link is not
  followed). `Other(errno)` for any other host error, for example `EMFILE`. On every
  failure nothing is opened.
- **Charging.** Nothing is admitted. The child's descriptor is run-owned, like the Dir that
  `create_temp` returns, and stays open until the run ends.
- **Replay.** The operation passes the replay point at issue (`d`'s ordinal and `p`) and at
  delivery (the new Dir's ordinal, or the error). On replay the child's operations are
  checked and supplied through that ordinal. A cancellation observed at delivery leaves
  nothing on the host to undo.

### Creating parents

```
pub fn dir.create_dir_all(d: Dir, p: String) -> Result[Dir, IoError] waits
```

`dir.create_dir_all(d, p)` creates `p` and every missing directory above it below `d`,
then returns `dir.narrow(d, p)`. A directory that already exists is kept. It is the
capability-scoped form of Rust's `fs::create_dir_all` and Go's `os.MkdirAll` (cap-std's
`Dir::create_dir_all`), and it also returns the narrowed `Dir`, so a save into a nested
directory takes one call before `file.replace`:

```hirsel
let state = std.dir.create_dir_all(d, "app/state") ?=> NotReplaced   // once, at startup
std.file.replace(state, "cursor.json", payload)?                     // each save
```

It calls `host.mkdir(d, prefix)` for each leading prefix of `p` in turn, then the whole of
`p`, treating `Exists` as done, and then `host.open_dir(d, p)`. Every call resolves from `d`
with the host's confinement, so no component ever leaves `d`.

- **Authority.** `d` alone, writable to create anything. The returned `Dir` has `d`'s rights.
- **Failures.** `Denied` before any host call when `p` is not a valid path: empty, absolute,
  an empty, `.` or `..` component, or a NUL byte. Nothing is created then, not even a valid
  leading component. `Denied` from the host for a read-only `d`, for a symbolic link that
  leaves `d` at any component, and when `p` itself is a symbolic link (the final open does
  not follow it). A non-directory in the chain fails with the host's error for the next
  step, `Denied`, `NotFound` or `Other(errno)`. `Other(errno)` for any other host error.
- **Prefix.** Directories created before a failure stay created. A cancellation observed at
  the delivery of a `mkdir` leaves that directory created.
- **Charging.** Nothing is admitted: each prefix is a view of `p`. The returned `Dir`'s
  descriptor is run-owned and stays open until the run ends, as for `dir.narrow`. A program
  creates the chain once and keeps the `Dir`.
- **Replay.** Each `host.mkdir` and the final `host.open_dir` pass their own replay points.

## Listing

```
pub type Kind = File | Directory | Symlink | Other
pub fn host.entries(d: Dir, at: Option[String]) -> Result[HostEntries, IoError] waits
pub fn host.next_entries(mut h: HostEntries, mut buf: Bytes) -> Result[u64, IoError] waits
pub type Entry: send { name: String, kind: Kind }
pub fn dir.entries(d: Dir, at: Option[String]) -> Result[HostEntries, IoError] waits
pub fn dir.next_entries(mut h: HostEntries, mut buf: Bytes) -> Result[u64, IoError] waits
pub fn dir.list(d: Dir, mut out: List[Entry], at: Option[String]) -> Result[(), file.Error] waits
```

A listing reads the selected directory. `None` lists the root of `d` and `Some(p)`
lists the directory at `p`. See [Listing below a path](#listing-below-a-path).
`HostEntries` is a `send` mechanical resource, like
`HostFile` ([logical charges](../../../docs/spec/budgets.md#mem-24-logical-charges)). Making one
admits nothing, and its finalizer closes it.

`host.next_entries` appends whole records to `buf`: a kind byte (File 0, Directory 1,
Symlink 2, Other 3), the name length as a little-endian `u16`, then the name bytes. It
returns the number of records appended, and `Ok(0)` once the listing is exhausted.
`.` and `..` are never listed. A record that does not fit stays for the next call. The
call fails with `Bounds` (a failure, checked before issue, changing nothing) when `buf`
has less than `host.ENTRY_RECORD_BYTES` (1026) bytes of spare capacity, which is one record
with a 1023-byte name. That is the longest name any host lists: APFS counts 255 UTF-8
characters, so its names reach 1,020 bytes, and every host lists every name it returns. Kinds come from the directory entry, and symbolic links are not
followed, as Go's `DirEntry.Type` does. The provider asks for a kind only when the host
reports it unknown. Entries are in host order. An entry created or removed during the
listing may or may not appear, as POSIX `readdir` allows.

`dir.list` reads every record and appends the entries to `out` sorted bytewise by name, as
Go's `os.ReadDir` does, so the result does not depend on the host's order. A name that is not
UTF-8 gives `Error(NotUtf8)`, because no `String` path can name it. The listing is not
silently shortened: any error leaves `out` at its entry length.

- **Authority.** `d` alone. A listing reveals the names directly in the selected directory.
- **Failures.** `host.entries`: `Denied` when the root can no longer be read, and
  `Other(errno)`. `host.next_entries`: `Other(errno)`, after which `buf` is unchanged.
  `dir.list` also returns `NotUtf8` for an invalid name. A refused allocation
  raises `Capacity`. Cleanup closes the listing and refunds its allocations.
- **Charging.** The host operations admit nothing. Their bytes land in capacity the caller
  already holds. `dir.list` admits its record buffer (4096 bytes), its sorting list, the
  growth of `out` and each name under the current limit, and refunds the buffer and the
  sorting list before it returns.
- **Replay.** `host.entries` passes the replay point at issue (`d`'s ordinal and the optional path) and at
  delivery (the handle's ordinal). Each `host.next_entries` passes it at issue (the handle's
  ordinal and the spare capacity) and at delivery (the appended records). A replay
  supplies the recorded records, so it sees the recorded host order, and a replayed
  `dir.list` sorts them to the same result.

None of these operations waits after issue
([cancellation points](../../../docs/spec/tasks.md#conc-7-cancellation-points)).

## Entry metadata

```
pub type EntryMetadata { kind: Kind, size: u64, blocks: u64, inode: u64, dev: u64, modified_ns: i64 }
pub fn dir.stat_meta(d: Dir, p: String) -> Result[EntryMetadata, IoError] waits
pub fn dir.stat_meta_component(d: Dir, name: Component) -> Result[EntryMetadata, IoError] waits
pub fn dir.stat_in(d: HostDir, p: String) -> Result[EntryMetadata, IoError] waits
pub fn dir.stat_component_in(d: HostDir, name: Component) -> Result[EntryMetadata, IoError] waits
pub fn dir.next_entries_meta(mut h: HostEntries, mut buf: Bytes) -> Result[u64, IoError] waits
pub fn dir.entry_meta(buf: Bytes, at: u64) -> EntryMetadata noalloc
```

These calls observe a final symlink itself. The single-entry calls use the scoped
path rules for all parents. `size` counts logical bytes and `blocks` counts allocated
512-byte units (`st_blocks`). Use the pair `(dev, inode)` to count hard links once.
`modified_ns` is the signed modification time in nanoseconds since the Unix epoch.

`next_entries_meta` uses the same cursor as `next_entries` and returns a record
count, zero at EOF. Each batch crosses the host boundary once. The runtime calls
`fstatat` once per name on the listing descriptor, without following links.
Names-only reads keep their original three-byte header and do no additional stats.

| Offset | Field | Encoding |
| --- | --- | --- |
| 0 | kind | As in [Listing](#listing), from the stat result |
| 1 | name length | u16 little-endian |
| 3, 11, 19, 27 | size, blocks, inode, dev | Four u64 little-endian words |
| 35 | modified_ns | i64 little-endian |
| 43 | name | Raw bytes without a terminator |

Start at the old length of `buf`. Decode the fixed fields with `dir.entry_meta(buf, at)`
and advance by 43 plus the name length. Pass only complete records to the decoder.
Less than `host.ENTRY_META_RECORD_BYTES` (1066) spare bytes fails with `Bounds`
before issue. A read or stat error leaves the buffer length unchanged. The listing
may have advanced, for instance if a name vanished during the batch.

## POSIX entry metadata

```
pub fn dir.posix_metadata_in(d: HostDir, name: Component) -> Result[PosixMetadata, IoError] waits
pub fn dir.next_entries_posix_meta(mut h: HostEntries, mut buf: Bytes) -> Result[u64, IoError] waits
pub fn dir.entry_posix_meta(buf: Bytes, at: u64) -> PosixMetadata noalloc
```

The two host calls need both `ReadPosixMetadata` and `ClassifyExecutable` on the
directory when the handle or listing was opened. Otherwise they return `Denied`.
A child or a listing opened from a restricted directory keeps its restrictions.
Both calls describe a final symlink itself. These operations require a live local handle.

`next_entries_posix_meta` shares the listing cursor with `next_entries` and
`next_entries_meta`. It appends whole records in host order and returns their count,
zero at EOF. Less than `host.ENTRY_POSIX_META_RECORD_BYTES` (1076) spare bytes
fails with `Bounds` before issue. Errors leave the buffer length unchanged but can
advance the cursor. Every multibyte field is little-endian.

| Offset | Field | Encoding |
| --- | --- | --- |
| 0 | kind | u8 as in [Listing](#listing) |
| 1 | name length | u16 |
| 3, 11, 19 | size, inode, dev | u64 |
| 27, 35 | modified_ns, changed_ns | i64 |
| 43, 47 | uid, gid | u32 |
| 51 | mode | u16 |
| 53 | name | Raw bytes without a terminator |

Decode each complete record at the previous buffer length with `dir.entry_posix_meta(buf, at)`.
Advance by 53 plus the name length.

## Metadata

```
pub type Stat { kind: Kind, size: u64, modified_ns: i64, inode: u64 }
pub fn host.stat(d: Dir, p: String) -> Result[Stat, IoError] waits
pub fn host.stat_file(mut f: HostFile) -> Result[Stat, IoError] waits
pub fn dir.stat(d: Dir, p: String) -> Result[Stat, IoError] waits
pub fn file.stat(mut f: HostFile) -> Result[Stat, IoError] waits
```

`stat` reports the kind, size in bytes, modification time in nanoseconds since 1970, and
filesystem inode of the named entry. A final symbolic link is reported by its own kind, size,
modification time and inode. `host.stat_file` reports the open file. Use the inode to detect
replacement within a filesystem. A filesystem may reuse an inode after deletion.

- **Authority.** `d`, or the open file.
- **Failures.** `NotFound` when `p` is absent. `Denied` when `p` is not a valid path or
  leaves `d`. `Closed` for a closed handle. `Other(errno)`.
- **Charging.** Nothing is admitted.
- **Replay.** Issue: `d`'s or the file's ordinal, and `p`. Delivery: the four fields or
  the error. A replay supplies the recorded modification time and inode.

## Listing below a path

`None` lists `d`'s root. `Some(p)` lists the existing directory `p` below `d`, with
`host.open_dir`'s confinement and refusals: `NotFound` when `p` is absent, and `Denied` when
`p` is not a valid path, leaves `d`, or names something other than a directory (a final
symbolic link is not followed). The listing's descriptor belongs to the `HostEntries` and
closes with it. That is the reason for the change. Narrowing to each directory first
would leave one run-owned descriptor open per directory (Narrowing, above), and a walk of
a large tree would exhaust the process's descriptors. Authority, charging and replay are
the listing's. Replay adds `p` to the issue record, and the provider's `DirOp` carries
`Entries(dir: u64, path: u64)`, where a path length of 0 means `None`, because a valid path
is never empty.

## Walk

```
pub opaque type Walker: send
pub type WalkError { path: String, error: file.Error }
pub fn dir.walk(d: Dir, at: Option[String]) -> Walker
pub fn dir.next(mut w: Walker) -> Result[Option[Entry], WalkError] waits
pub fn dir.skip(mut w: Walker)
```

```hirsel
fn visit_sources(d: Dir) waits {
    let mut w = std.dir.walk(d, Some("src"))
    loop {
        match std.dir.next(mut w) {
            Ok(Some(e)) => match e.kind {
                Directory if std.path.name(e.name) == ".git" => std.dir.skip(mut w),
                _ => visit(e),
            },
            Ok(None) => break,
            Error(problem) => report(problem),
        }
    }
}
```

A walk visits every entry below `at` (or below `d`'s root), depth first and in preorder:
a directory is returned before its contents. The entries of each directory come sorted
bytewise by name, as `dir.list` returns them. This is Go's `fs.WalkDir` order: `a`,
`a/x`, `a.txt`. It is a total order fixed by the tree's names, so it does not depend on the
host's listing order. `Entry.name` is the path relative to `d`, with `at` as its first
components, so it can be passed straight to `file.open(d, e.name, ..)`. The starting
directory itself is not returned.

- **Pull, not callback.** `next` returns one entry per call, like `next_entries`, so the
  caller's loop body may wait, return early or keep state with no callback rules.
  `walk` makes no host call. The first `next` lists the start.
- **Descending.** When `next` returns a `Directory`, the following `next` lists it and
  continues inside it, unless the caller called `skip` in between. `skip` after any other
  kind, or twice, changes nothing. `skip` makes no host call, takes O(1) steps, and refunds
  the skipped directory's buffered entries, if any were listed.
- **Symbolic links.** A walk never follows one. A link is returned with kind `Symlink`
  and never descended, whatever it points to, so a walk cannot loop and cannot leave `d`.
  (A listing's kinds do not follow links, Listing above.) A directory replaced by a link
  between being returned and being listed gives `WalkError(path, Io(Denied))`, because
  `host.entries` does not follow a final link.
- **Errors.** A directory whose listing fails returns `Error(WalkError(path, e))`, where
  `path` is that directory's name relative to `d` and `e` is the listing's error,
  including `NotUtf8` for a name that is not UTF-8. None of its entries is returned, and
  the next `next` goes on with its next sibling. So one unreadable directory is reported
  and the rest of the tree is still walked, as with Go's `WalkDir` given a callback that
  returns nil. A failure of the start itself is returned once, and then `next` returns
  `Ok(None)`. Nothing is skipped silently.
- **Concurrent change.** The tree is not a snapshot. An entry created or removed while the
  walk runs may or may not appear. A directory removed after it was returned gives
  `WalkError(path, Io(NotFound))` when its turn comes.

- **Authority.** `d` alone. A walk reveals names below `at` and nothing outside `d`.
- **Failures.** As above. A refused allocation raises `Capacity`, and cleanup closes any
  open listing and refunds the walker's storage.
- **Charging.** The walker holds the path of the directory it is in and, for each
  directory on that path, the sorted entries not yet returned. Each directory is listed
  whole (as `dir.list` does) and its listing closed before any entry is returned, so at
  most one `HostEntries` and one 4096-byte record buffer are live at a time. Memory is
  admitted under the limit current at each `next` call, and is at most the sum, over the
  directories on the current path, of the bytes of their entries. It is refunded as each
  directory is finished. Steps: listing a directory of k entries and b name bytes takes
  O(b + k log k) (the sort), and each `next` takes O(1) more, so a whole walk of n entries
  takes O(total name bytes + n log n), plus one step per host call
  ([step bounds](../../../docs/spec/budgets.md#mem-30-step-bounds)).
- **Replay.** Each listing's host calls pass their replay points. A replay supplies the
  recorded records, and the sort gives the same order.

## Copying a tree

```
pub type CopyLimits { entries: u64, bytes: u64 }
pub type Copied { entries: u64, bytes: u64 }
pub type CopyTreeError = Walk(WalkError) | Link(String) | Special(String) | TooManyEntries(u64) | TooManyBytes(u64) | Source(String, IoError) | Target(String, IoError) | Copy(String, io.CopyError)
pub fn dir.copy_tree(from: Dir, to: Dir, limits: CopyLimits, mut scratch: Bytes) -> Result[Copied, CopyTreeError] waits
```

```hirsel
fn replicate(snapshot: Dir, replica: Dir) -> Result[std.dir.Copied, std.dir.CopyTreeError] waits {
    let mut scratch: Bytes = list.with_capacity(1048576)
    let limits = std.dir.CopyLimits(entries: 100000, bytes: 1 << 34)
    std.dir.copy_tree(snapshot, replica, limits, mut scratch)
}
```

`copy_tree` copies every directory and regular file below `from` to the same relative
paths below `to`, in walk order, and returns how many entries it created and how many
file bytes it wrote. It works in two passes.

- **Plan.** The first pass walks `from` (Walk, above) and stats each file. It refuses a
  symbolic link (`Link(path)`), a device, FIFO or socket (`Special(path)`), more than
  `limits.entries` entries (`TooManyEntries`) and more than `limits.bytes` file bytes
  (`TooManyBytes`), and a listing error is `Walk`. Every first-pass refusal comes before
  anything is created below `to`. The limits are inclusive: a tree of exactly
  `limits.entries` entries and `limits.bytes` bytes copies.
- **Copy.** The second pass creates each directory with `create_dir` and each file with
  `file.open(.., CreateNew)`, and copies its bytes between the two files through `scratch`.
  As in `io.copy_all`, an empty allocation triggers a single 8192-byte reserve.
  A file that grew since the plan cannot take the total past `limits.bytes`: the copy stops
  at the limit with `TooManyBytes`.
- **No overwrite, no links.** An existing directory, file or link at a target path is
  `Target(path, Exists)`, so a copy never merges into or replaces what `to` holds, and a
  link in `to` is never followed. Links in `from` are refused, never followed or
  recreated, so the copy cannot loop or read outside `from`.
- **Errors.** `Source(path, e)` when a source file cannot be opened or read, `Target(path,
  e)` when a target path cannot be created or closed (`Denied` for a read-only `to`), and
  `Copy(path, e)` when copying its bytes fails, with `io.CopyError`'s committed prefix.
- **Prefix.** A first-pass error creates nothing. A later error leaves what was created
  before it, the file it names possibly partial. The copy is not atomic; `remove_all`
  undoes it.
- **Authority.** `from` for reading and `to` for creating, nothing else. Paths come from
  `from`'s own listings, so each is a run of valid components, and each resolves below
  `to` with `to`'s confinement. **Charging.** The walk's storage, one path per entry (at
  most `limits.entries`), and `scratch`. **Cost.** O(entries + bytes) host work.

## Glob

```
pub type GlobError = Pattern(path.PatternError) | Walk(WalkError)
pub fn dir.glob(d: Dir, mut out: List[String], pattern: String) -> Result[(), GlobError] waits
```

`dir.glob(d, mut out, pattern)` appends the paths below `d` that `path.matches(pattern, p)` accepts
([Path, Patterns](path.md#patterns)), in walk order. It matches files, directories and
symbolic links alike, as Go's `filepath.Glob` does.

- **Pattern first.** The pattern is checked whole before any host call, and a bad one is
  `Pattern(e)`.
- **Where it walks.** The leading components with no metacharacter form the base. A
  pattern with no metacharacter at all is a `dir.stat` of that path, appending `pattern`
  or nothing. Otherwise glob walks from the base and skips (with `skip`) every directory
  below which no path can match. Without `**`, that is any directory as deep as the
  pattern has components. With `**`, it is any directory whose path cannot match a prefix
  of the pattern's components. So `src/*.rs` lists one directory, and `**/x` walks the
  whole tree.
- **Errors.** A base that does not exist gives `Ok(())` and appends nothing. Any other walk
  error ends the glob with `Walk(e)` and leaves `out` at its entry length, so a partial
  list is never returned as if complete.

- **Authority.** `d` alone.
- **Charging.** The compiled pattern, the growth of `out` and the paths it gains are
  admitted under the current limit, plus the walk's own storage. A path that does not match
  is not copied, and matching admits nothing. Steps: the walk's, plus one match per entry
  visited, which takes O(len(pattern) × len(entry path)) (Path, Patterns).
- **Replay.** The walk's.

### Prior art

- Go `io/fs.WalkDir` (`/tmp/ref-go`, go 8eaf19e, `src/io/fs/walk.go`) walks in lexical
  order and has `SkipDir` (`walk.go:15`). ADOPTED: the order, preorder, not following
  links, and per-directory errors that do not stop the walk. REPLACED: the callback with
  a pull iterator, and `SkipDir` as a returned sentinel with `skip`.
- Rust `walkdir` (`/tmp/ref-walkdir`, walkdir c00aa73, `src/lib.rs`): `follow_links`
  (`lib.rs:348`), `sort_by` (`lib.rs:419`), `contents_first` (`lib.rs:519`) and
  `skip_current_dir` (`lib.rs:820`). ADOPTED: the iterator with `skip_current_dir`.
  NOT TAKEN: following links, `max_depth` (a caller calls `skip`) and caller-chosen sort
  orders. The order is fixed, so every program walks a tree the same way.
- Python `os.walk` (`/tmp/ref-cpython`, cpython 32b51e3, `Lib/os.py:318`) yields per
  directory, in host order unless the caller sorts. REPLACED: entries come one at a time
  and in a fixed order.
- Python `glob.glob` (`Lib/glob.py:16`) and Rust `glob` (`/tmp/ref-rustglob`, glob
  057cef2): see [Path, Patterns](path.md#patterns) for the pattern language. Go's
  `filepath.Glob` ignores I/O errors. REPLACED: an error here ends the glob, because a
  silently shortened list is a wrong answer.
- Goose (`/tmp/ref-goose`, goose d5ae5bb, `stdlib/os.goose`) has `list_dir`, sorted
  bytewise, and no walk or glob. ADOPTED: the bytewise order.

### Open

- **`host.entries` takes a path.** This changes a core primitive and its four callers,
  plus `dir.list`'s five. The alternative was a closeable narrowed `Dir`. A `Dir` is
  plain and copyable, so it has no single owner to close it, and the change would affect
  [capability attenuation](../../../docs/spec/capabilities.md#cap-7-attenuation). The change is reversible until a release pins the signature.
