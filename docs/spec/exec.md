# Process creation

A program starts a native process only through an `Exec` or `HostExec` capability. An `Exec` grant names
**launch profiles** that its manifest, its configuration or the launching command names. Each profile names an
executable image by its path and lists the argument forms, environment and working
directories a child may receive. The program supplies literal argument bytes and owns the
child through a `Proc` handle, with pipes or a controlling terminal.

A standalone executable may instead carry a `HostExec` grant, which runs commands that its
user chooses (EXEC-10). The two grants are separate and neither stands in for the other.

The rules are EXEC-1 to EXEC-11. EXEC-1 to EXEC-9 govern `Exec` alone. The core declarations and source example are checked.
The laws describe the required runtime behavior.

## Trust

On iOS no `Exec` provider exists: a program that reaches one is refused at build for both iOS
targets, and an embedded start refuses an `Exec` grant ([EMB-7](embed.md#emb-7-capabilities-on-ios)).

### EXEC-1: An Exec grant confers what its programs can do, and Hirsel does not confine them

A child process is not contained. `Exec` does not isolate the program that it starts. An
`Exec` grant gives the run whatever each named program can do with the argument forms,
environment and working directories its profile allows. For a general program this is the
whole authority of the OS user the run runs as. Hirsel promises exactly these things about a
child, and nothing else:

1. **Image.** The main image that runs is the file at the profile's image path, checked at
   launch and again at each spawn (EXEC-4). The profile names a path, not bytes: whoever may
   replace the file at that path chooses what runs. Its loader, its shared libraries and any
   script it is given as an argument are host files that the profile does not name.
2. **Inputs.** The child starts with exactly the argv, environment, working directory and
   descriptors 0, 1 and 2 that EXEC-3 derives from the profile and the call. No other
   descriptor of the run survives into it.
3. **Run memory.** No child gains the access that tracing gates to the run's private memory
   and descriptor table: it cannot attach to the run, read or write that memory, or take
   those descriptors (EXEC-7). The run holds no OS privilege and stays non-dumpable, and
   each child starts with no new privileges, so no child holds the host's tracing privilege
   over the run. Public process metadata (the run's command line and status), memory that
   the run shares with a file or object the user can open, and the child's own executable
   stay readable by the child. A child that asks an outside service holding privilege (a
   service manager, `sudo`, a remote shell) to act for it is outside this promise. Where the
   run's user can reach such a service, it is trusted as the child is.
4. **Launch group.** Each successfully launched image leads a fresh session and process
   group. Its `Proc` owns that original group. Releasing it requests SIGKILL for eligible
   members, even after the leader exits. An orderly run reaps its direct child before it
   ends. Workers outside the group, including processes started by an outside service, may
   survive. EXEC-6 describes host death.

**Trust boundary.** An approved profile, together with every program and service it invokes,
is trusted with everything the run's OS user can reach. That includes the run's files, its
recording and every other process of that user. A child cannot itself reach run memory
(promise 3), but it can change anything the user can write, including a recording of this run or an
earlier one. What a child does reaches the program only through this chapter's operations
and through host state that later provider operations read, and each of these is a delivery
at the replay point ([CAP-8](capabilities.md#cap-8-the-replay-point)). EXEC-8 states what a
replay of such a run certifies.

A child's effects on the host are bounded only by the OS. The capability bounds of the run
bind the run's own code and not its children:

- a child may read and write files outside every granted `Dir`;
- it may reach the network outside every `Net` rule;
- it may read the source of a granted `Secret` ([TLS-5](tls.md#tls-5-secrets));
- it may signal other processes of the same user, including the run. A run holding a
  `Stops` subscription receives SIGINT, SIGTERM, SIGHUP and SIGQUIT through
  `host.next_stop` ([CAP-5](capabilities.md#cap-5-provider-operations)).
  Signals inherited as ignored remain ignored. Dropping the last subscription
  restores the prior actions. A run that a signal ends, SIGKILL included, ends as environmental
  termination ([FAIL-15](failure.md#fail-15-run-stops)). A run that ends this way leaves its
  recording ending at its last complete frame ([recording](../recording.md#recording-failures-and-truncated-recordings)).

The program can direct a child through its arguments and its stdin. So a run granted `Exec`
for a general program has, through that program, the authority of its OS user. Argument forms,
environment rules and cwd labels bound what reaches the image. They do not bound what the
image does with it.

Isolation is the operator's job. An operator who needs it starts the run inside a container or
other sandbox, or names a sandboxing program as the profile's image and fixes the helper in
its literal arguments. On Linux the optional
[isolating launcher](../../runtime/hirsel-confine/README.md#operating-it) is such a program.
Linux releases carry it at `libexec/hirsel/hirsel-confine`, and macOS releases do not. `Exec`
never looks for it.

A native CLI entry may take an `Exec` parameter. So may a served Place, a native
entry that reaches the toolchain Runner, including when assembled from a release
recipe. Both are granted `Exec` by the same launch rule below. A Place that holds an
`Exec` grant runs in its own OS process and is never packed with another Place: no
pack host's import mask admits the `exec` class
([PACK-7](packing.md#pack-7-the-import-mask)), and the launcher's serving executor
([launch](launch.md#the-launcher)) places it alone. A virtual provider
constructed within a run models child operations under EXEC-8.

**The grant.** An `Exec` grant that a package's manifest or test configuration declares is
enough. `hirsel run` and `hirsel test` use it without a `--grant`. A command line may narrow it
with `--grant 'Exec=FILE NAME[,NAME]'`: the same `FILE` and some of its declared profiles. Any
other file or profile is refused, so a command line never widens a declared grant. A program
whose manifest declares no grants takes its `Exec` grant from the command line. `FILE` is
resolved against the launch's working directory, as a `Dir` path is
([launch](launch.md#release-recipe-and-host-assembly)), and is read on the host that starts
the run. For `hirsel build`, `hirsel run` and `hirsel test`, an absolute `FILE` beneath that
directory is read, and matched with a manifest's grant, as its path from there. A `FILE` that
leaves the directory is refused. Every grant has a **policy digest** (EXEC-2), and the build
that the run launches carries it in its `Exec` binding
([launch](launch.md#release-recipe-and-host-assembly)).
`--grant 'InstalledExec=PATH NAME[,NAME]'` is the same grant with `PATH` named beneath the
installation root instead ([installed policies](#installed-policies)).

`Describe` and `Preview` of a Place bind no grant. They read no policy and no image.

**One policy for every start.** A build loads the policy from `FILE` once and seals the selected
profiles in the program with their digest. Every start of a program takes its profiles from those
sealed bytes, after it has checked them against the digest. It refuses bytes that differ. It does
not read `FILE` again, so an edit of `FILE` takes effect with the next build. `hirsel run` builds
again when the file changed. A profile with `pin_policy: true` adds a check of the file
([EXEC-2](#exec-2-launch-profiles-and-narrowing)).

- `hirsel test` gives a test the `Exec` grant that its configuration declares. With a
  `--grant 'Exec=...'` for other profiles or another file, that test is not started and is
  reported failed, and the other tests run.
- `hirsel deploy` takes no `--grant`. Whoever approves its plan approves the `Exec` grants in it.
- For a Process Place the host requires the same policy path and profiles in the
  deployment request and the recipe. A relative path begins at the App workspace root.
  The host checks the policy against the submitted file and the selected profiles against
  the policy digest. The recipe keeps the exact file bytes, so even a comment changes
  the recipe identity. A restart or a cached assembly uses that same policy. Describe
  and Preview run without the grant.
- An executable that `hirsel build` wrote and that a user starts directly takes
  `--hirsel-exec=FILE NAME[,NAME]`<!-- doc-ref: external --> as its first argument.

The digest binds the policy's contents, including each image's and each label's *path*. It
does not identify the file or directory found at that path, or an image's interpreter and
libraries, which are resolved at each exec (EXEC-4).

Before any process runs with the grant, the launcher writes one line to stderr for each profile
that does not start a [bundled helper](#bundled-helpers)
(for `hirsel deploy`, to the deploy's output):
`exec: NAME: image PATH, interpreter I, policy P`. `I` is the `PT_INTERP` path read
from the checked image, or `none` for a static image. On macOS it is `dyld`. `P` is the
grant's policy digest. The line shows no environment value. What Hirsel enforces is the grant of
the launch, the match between the sealed policy and its digest, and this emitted record. It
cannot establish that anyone read the record.

## Profiles and authority

### EXEC-2: Launch profiles and narrowing

`Exec` is a core capability. It is plain, `shareable` and `send`, and 8 bytes, and it
designates a set of launch profiles. A profile has these parts:

- a **name**;
- an image path. The path is absolute, or relative to an installation root for an
  **installed profile** (below);
- `argv0`;
- a list of **argument forms**;
- environment rules;
- a set of **cwd labels**, each mapping to a host directory, absolute or, for an installed
  profile, relative to the installation root;
- a `terminal` permission, which defaults to `false`. A `Terminal` launch requires this
  permission in the effective grant. A `Streams` launch works with either setting. A build
  refuses a `LaunchExec` profile with this permission;
- an optional `interpreter`, the absolute path of the program that runs an image that is a
  script ([EXEC-4](#exec-4-the-image-is-the-file-at-the-profiles-path));
- four optional checks, each `false` unless the profile sets it to `true`. A `LaunchExec` profile
  has none of them and no `interpreter`:

| Field | What it refuses |
|---|---|
| `no_symlink` | An image or interpreter whose path has a symbolic link in any component. |
| `no_shebang` | An image that is a script. It cannot stand beside `interpreter`. |
| `root_0755` | An image or interpreter that is not owned by root with mode 0755 exactly. |
| `pin_policy` | A policy file that is missing or whose bytes differ from the ones the build read. One profile that sets it pins the file for every start of the grant. |

A profile file is an `exec_v1.Policy` containing named `Profile` records.

```hdata
exec_v1.Policy(profiles: [
    ("git", Profile(
        image: "/usr/bin/git",
        argv0: "git",
        args: [[Lit("status"), Lit("--porcelain")], [Lit("log"), Lit("-n"), Any, Rest]],
        env: [("LANG", Fixed("C.UTF-8")), ("GIT_AUTHOR_NAME", Caller)],
        dirs: [("work", "/srv/repo")],
    )),
])
```

An argument form is a list of tokens. `Lit(s)` matches exactly the bytes of `s`.
`Any` matches one argument. `Rest` matches zero or more further arguments and is
valid only at the end of the form. The empty form admits only the empty argument
list. The profile always passes a `Fixed` environment value. A `Caller` key takes
the caller's value and is absent when the caller gives none. Keys are non-empty
and hold no `=` or NUL. `argv0`, literal arguments and fixed values hold no NUL.
Every profile has at least one cwd label.

No grant enforces the limits of a `confine` field. A selected profile that sets them is refused
by its name, and nothing starts it as an ordinary one. `confine: None` means the same as no field.
To limit a program on Linux, name `hirsel-confine` as the profile's image
instead ([how to operate it](../../runtime/hirsel-confine/README.md#operating-it)).

The launcher reads the profile file before the run starts. It reads only the selected profiles, so
a fault in another profile never stops the run. A missing file, a malformed path,
a non-absolute path in a profile that is not installed, a value with a NUL, a malformed
selected profile, an unknown name, an installation that the checks below refuse, or an image that
EXEC-4 refuses makes the run not start ([CAP-4](capabilities.md#cap-4-entry-grants)), and
its one line names the profile and the cause. A profile can also name an interpreter as its
image and a script path as a literal argument. EXEC-4 then checks only the interpreter.

When a selected profile has `pin_policy: true`, a built program checks at startup, and again at
each spawn, that the policy file still has the exact bytes it had at the build. If the file is
missing or differs in any byte at startup, the program exits 103 and prints one line that names
the profiles and the file and says that the policy is missing or differs from the one approved at
build time. The line never shows the policy's contents. A spawn gives `Denied`.

The **policy digest** of a grant is the SHA-256 of `"hirsel.exec-policy.v3"` followed by the
granted profiles in bytewise order of name. Each profile is encoded as its name, image path,
`argv0`, forms, fixed keys with their values, caller-settable keys and labels with their
directories, sorted where they are sets. Every variable field carries a `u32` little-endian
length, and every list carries a `u32` little-endian count. The count of granted profiles
follows the domain string. Each form token starts with a byte
(`0` for a literal, `1` for `Any`, `2` for `Rest`, `3` for a bundled helper's path, `4` for
a prefix followed by its SHA-256). A literal carries a length and bytes, token 3 carries the
helper's destination, and token 4 carries the prefix and then the destination. After the
directories of each selected profile comes one byte of flags: 1 for a profile that allows a
terminal, 2 for a bundled helper, whose fixed keys are the reserved name prefixes, 4 for
`no_symlink`, 8 for `no_shebang`, 16 for `root_0755`, 32 for `pin_policy` and 64 for a profile with
an `interpreter`, whose length and bytes follow the flags. A bundled helper has no other flag. On
macOS the bytes that a program carries, but not the digest, end in the bundled images and
their code hashes: a count, then each image path in bytewise order with 20 bytes. The
approval line of a profile that allows a terminal ends in `, terminal`.

A runtime refuses a record with any other domain string, so the child does not start. The
retired `"hirsel.exec-policy.v4"` recorded confined profiles.

The digest covers everything a spawn can depend on. Printing it in place of the
fixed values keeps those values off the approval line.

#### Installed profiles

A movable installation, such as a desktop bundle, carries its own helpers. Its policy file
lies at the installation's root and holds an **install record**: the target the files were
built for and each installed file's root-relative destination with the SHA-256 of its final
bytes, after any step such as signing that changes them. A profile with `installed: true`
names its image and cwd labels by root-relative paths. Its image must be a recorded file,
and each label is `.` (the root) or a directory that holds a
recorded file.

```hdata
exec_v1.Policy(
    install: Some(Install(target: "aarch64-apple-darwin", files: [
        ("bin/indexer", "<64 lowercase hex digits>"),
        ("assets/themes/default.css", "<64 lowercase hex digits>"),
    ])),
    profiles: [
        ("indexer", Profile(
            image: "bin/indexer",
            argv0: "indexer",
            args: [[Lit("--scan"), Any]],
            env: [],
            dirs: [("assets", "assets")],
            installed: true,
        )),
    ],
)
```

The installation root is the directory that holds the policy file, resolved once when the
launch reads it. Nothing else supplies the root: not the program, a recipe, the environment
or the build. A recorded path is `/`-separated, with no empty, `.` or `..` component, and is
never absolute. Two destinations that differ only in ASCII case, or a destination that is
also the directory of another, are duplicates. The policy refuses any of these, an installed
image that is absolute or unrecorded, and an installed profile without a record. A policy that the launch reads beneath a directory descriptor
rather than at a host path, such as a hosted group's, has no root and refuses an installed
profile.

A build refuses a record whose target is not its own. The launch of a grant that names an
installed profile makes two checks, both before `main`:

1. **Images.** EXEC-4 checks the image of every profile. An installed image is opened beneath
   the root without following a symbolic link. Each image that passes gets its approval line
   (EXEC-1).
2. **Installation.** The policy file is checked if a selected profile sets `pin_policy`, then
   each recorded file. A recorded file must be reached beneath the root without following a
   symbolic link, must be a regular file that no one may write, and must have the recorded
   SHA-256. The directory of a cwd label holds a recorded file, so it is reached the same way.

The first failure ends the launch with status 103 and one refusal line. Neither `main` nor a
child runs, so a damaged copy never runs. A failure in the second check follows the approval
lines of the first:

| Damage | Refusal line |
|---|---|
| The image is missing or reached through a link | `exec: NAME: image PATH refused: cannot open it as a file` |
| The image has no execute permission | `exec: NAME: image PATH refused: no execute permission` |
| The image is not a native executable | `exec: NAME: image PATH refused: not a native executable for this machine` |
| A pinned policy file is missing, linked or changed | ``not started: Exec[NAME] policy `PATH` is missing, linked or changed beneath the installation root`` |
| A recorded file is missing, linked or changed, or the image is another native executable | ``not started: Exec[NAME] installed file `FILE` is missing, linked or changed`` |
| A recorded file is writable | ``not started: Exec[NAME] installed file `FILE` is writable: run `chmod a-w PATH` in the program's directory`` |

EXEC-4 checks the image again at each spawn, as for any profile. The launch verifies the rest
of the installation once. A cwd label is opened by its resolved path at each spawn, so a label
directory replaced by a link after the launch is followed. Paths below it are still opened
beneath it (EXEC-3).

The digest binds an installed profile's written relative paths, never the root, so a moved
installation keeps its digest and its approval. A host profile's paths are absolute and an
installed one's relative, so the written paths tell the two apart. When the policy has an
install record, the digest continues after the profiles with the target and the count of
files, then each destination with its recorded 32-byte SHA-256 in bytewise order of destination, each
variable field and the count with the same `u32` encoding. A bundled helper's image is listed
without its SHA-256, so a rebuilt helper keeps the digest. Every start still checks the
recorded one. A policy without a record has
the same digest as before. The approval line names the resolved image path.

#### Bundled helpers

An install record can also name helper programs under `bundled`, each with its image, the
environment names that the helper's manifest declares and `any_env` for a manifest that
declares `Env` without a name. On macOS each also has `code`, the 40 lowercase hex digits of
the image's code directory hash. The build requires it there and refuses it elsewhere. A grant
selects a helper by that name. The runtime applies these rules at every start, and `exec.spawn`
returns `Denied` when one of them refuses it:

- Every argument reaches the helper unchanged. A bundled helper has no program options of its own,
  so an argument that starts with `--hirsel-`<!-- doc-ref: external --> is an ordinary one. What it may use and its rights
  travel separately from its arguments.
- Each variable is one that the helper declares, is given once, and does not start with
  `HIRSEL_`, `LISTEN_`, `LD_` or `DYLD_`. The build refuses a declaration of such a name. The helper
  receives nothing else, so it never inherits a variable.
- `dir` is `"."`, the working directory of the program that starts it. `path` names a directory
  beneath that one, as for any profile (EXEC-3).

A direct start passes only the [entry rights](launch.md#secret-rights-for-bundled-helpers)
the helper declares and its owner holds. They use a separate pipe, leaving standard input
and the selected streams available to the program.

Every start of a bundled helper runs the recorded bytes or nothing. The program keeps running
when a helper is refused, and `exec.spawn` returns one of these errors, none of which means
that the file is missing:

| Error | Meaning |
|---|---|
| `Other(74)` on Linux, `Other(94)` on macOS | The helper does not match its record. |
| `Other(26)`, Linux only | Something has the helper open for writing. |
| `Other(13)` | The helper's file is not executable or is not a regular file. This is checked before the file is hashed. |

- On Linux the runtime hashes the opened file under a read lease and executes that same open
  file. A process that opens the helper for writing meanwhile waits until the start is over, or
  the start is refused.
- On macOS the helper is created suspended. It runs only if the file then has the recorded
  SHA-256 and the process has the recorded code hash, and is killed otherwise.
- A start checks the helper, and on macOS also the recorded files that are not helpers, because
  its libraries are opened by path. The program's own start checks every recorded file.
- A Linux helper that Hirsel builds loads no shared library from the installation. It names only
  host libraries, without a search path, and its foreign code cannot
  [load one by name](foreign.md#ffi-3-archives-are-admitted-by-their-pin-before-linking).

What this does not cover:

- On Linux a file owned by a user other than the program's, or on a file system without leases,
  is hashed without a lease. A process that may write that file can change it between the hash and
  the start.
- The lease on an overlay file system does not see a writer that has the file of a lower layer
  open.
- A network file system that supports leases but does not give one, such as NFSv4 without a
  delegation or SMB without an oplock, refuses the start with `Other(26)`.
- On macOS a file changed after the check is stopped by the kernel, which kills the helper at the
  first changed page.

A host profile in the same policy can start a helper through a launcher. In its `args`,
`Bundled("name")` stands for the helper's absolute path and `BundledSha256("prefix", "name")`
for the prefix followed by the 64 hex digits of its recorded SHA-256. The caller passes
neither: its arguments are matched against the rest of the form, and the first form that
matches supplies them. Such a profile also passes no variable with a reserved name. The launcher opens the helper by its path after the runtime has checked it,
so a launcher that does not check the SHA-256 itself can start a file replaced in between.

A program whose every `Exec` profile starts a bundled helper needs no approval on its command
line, and one given anyway is an ordinary argument. A program that also has another profile
needs the approval, and its start line names only that other profile.

A program that starts a bundled helper holds no writable directory that is its installation
root, holds that root or lies beneath it, and neither does the helper. The start compares
each open directory with the installation, so a symbolic link to one is found:

- The program's start checks the directories granted to it, then those that its helpers
  declare, each resolved from the working directory. The helper's own start checks the
  helper's directories again, from its own image.
- An overlap ends the start with status 103 before `main`:
  ``not started: writable directory `PATH` of NAME overlaps the installation``. `NAME` is the
  entry function or the helper. When the two cannot be compared, for example because a parent
  directory cannot be searched, the line ends `cannot be compared with the installation`.
- A missing directory may be created before it is compared, so a refused start can leave an
  empty directory behind.
- The comparison follows parent directories. It does not find a directory of the installation,
  or one that holds the installation, that is also mounted at another place. A helper behind a
  launcher that shows it another file system checks what it sees there.
- A read-only directory is not checked.

On macOS a program that starts a bundled helper needs `Tasks` or a scoped grant.

**Under `hirsel run` and `hirsel dev`.** A run puts the helpers and `exec.hdata` in a new directory
that only the user can open, and the program's image names that directory. The rules above
apply to it as to a built installation. It lies beneath the user's runtime directory, or beneath
`/tmp/hirsel-UID` when programs cannot run from there. When neither works, or the directory
would lie inside the workspace, the command says why and starts nothing. A directory of the
workspace that is also mounted at another place is not recognised there.

- The program opens the directory without following links. When it is gone, changed or behind a
  link, the start ends with status 103 before `main`.
- The directory stays for as long as the program lives, also when `hirsel` is killed first, which
  on macOS leaves the program running. The command removes it at the end. The next App with helpers
  that starts removes one that a killed command left behind.
- A program or helper that may write there does not start, and the refusal names the directory
  to narrow.
- A second run of an unchanged App builds nothing and asks nothing.
- `hirsel build` never writes the path of such a directory. `hirsel test` does not read
  `app.hirsel`, so a tested program gets no helper.

#### Installed policies

For an anonymous native run image, use
`hirsel run DIR --install-root ABS_PATH --grant 'InstalledExec=PATH NAME[,NAME]'`.
The launcher opens the absolute installation directory without following links.
It reads the policy beneath that directory and resolves any installed files and cwd
labels relative to the policy's parent. The root grants no directory access to the
program. Omitting it, supplying a relative root, or naming it without an
`InstalledExec` grant refuses the run. The working directory never supplies a default.
The native run cache binds the source capture, toolchain, grants in order, root
and policy bytes. Every launch verifies the recorded files and checks the selected
images, including when it reuses a cached executable.

A movable installation also finds its policy wherever it is moved and whatever directory it
is started from. `InstalledExec("PATH", [NAME])` in a manifest, or
`--grant 'InstalledExec=PATH NAME[,NAME]'`, names the policy by a path beneath the
installation root: the directory that holds the running image, found as for
[installed directories](launch.md#installed-directories) (the kernel's executable or a
development slab's script, checked by device and inode, never argv, the environment or the
working directory). `PATH` follows the recorded-path rule above and names a file, never `.`;
the build and `--grant` refuse any other path, and startup refuses it again. The build reads
`PATH` from the CLI working directory to seal the digest, which binds no root, so the
staging directory is never baked in. The directory that holds `PATH` beneath the root is the
installation root of its installed profiles. The start reads the policy file only for a selected
profile with `pin_policy: true`, without following any symbolic link. A missing or changed policy
file, or a link on its path, then refuses the start before `main` with one line naming
`Exec[NAME] policy` and the path. A plain `Exec=FILE` keeps its working-directory
meaning. A start the launcher runs for a group and an in-process execution have no
installation and refuse the grant, a release recipe refuses it, and the
[law gate](launch.md#the-law-gate-and-the-settler) denies it.

An install record grants nothing. Declaring a helper in the record, or as a profile that
the grant does not name, neither starts it nor authorizes its execution. Only the grant names
the profiles a run may use, and EXEC-1 still holds:
an installed helper is not sandboxed, and the platform's own signing and execution policy
still applies to it. On iOS no `Exec` provider exists, installed or not.

```hirsel core
pub opaque type Exec
pub type ArgToken = Lit(Bytes) | Any | Rest
pub type ExecRule = Programs(names: String) | Form(program: String, form: List[ArgToken]) | EnvKeys(program: String, keys: String) | Dirs(program: String, labels: String) | NoTerminal(program: String)

pub fn narrow(e: Exec, r: ExecRule) -> Result[Exec, RuleError]
```

`exec.narrow` intersects each profile with `r`. Names, keys and labels are comma-separated.
A rule changes only the profile it names, and every other profile is kept unchanged. The one
exception is `Programs`, which keeps exactly the listed profiles.

- `Form` replaces the named profile's forms with their intersections with `form`, and drops
  each intersection that admits no argument list.
- `EnvKeys` intersects the named profile's caller-settable keys with the listed keys. Every
  fixed key and its value is kept unchanged, so a narrowed launch can never lose a value the
  operator fixed.
- `Dirs` keeps the named profile's listed labels.
- `NoTerminal(program)` clears the named profile's terminal permission. An empty name or a
  name containing comma or NUL gives `Invalid`. On a universal served grant this creates a
  streams-only exception for that name. Other names retain both modes. The permission fits
  in the fixed 8 bytes per profile, so `NoTerminal("git")` on a universal grant costs
  80 bytes after rounding. Repeating the rule gives the same logical grant and charge.

**Form intersection.** A form is a required prefix of literal and `Any` tokens and an optional
trailing `Rest`. It admits argument lists of exactly its prefix's length, or, with `Rest`, of
at least that length. Two forms `A` and `B` intersect in three steps:

1. Intersect the two sets of admitted lengths. If the result is empty, the intersection is
   empty.
2. The result's prefix length is the larger of the two prefix lengths. The result has `Rest`
   only when both forms have it, since only then is its length set unbounded.
3. At each prefix position, each form contributes its token there, or `Any` where that
   position falls in its `Rest`. Equal literals give that literal, unequal literals make the
   intersection empty, a literal and `Any` give the literal, and `Any` and `Any` give `Any`.

So `[a, Rest] ∩ [a, b, c]` is `[a, b, c]`, `[a] ∩ [a, b, Rest]` is empty, `[Any] ∩ [Any]` is
`[Any]`, and `[] ∩ [Rest]` is `[]`, which admits only the empty argument list.

A profile left with no form or no label is dropped. An empty list is a valid narrowing:
`Programs` with no names keeps no profile, `EnvKeys` with no keys leaves the profile only its
fixed keys, and `Dirs` with no labels drops the profile. A `Rest` anywhere but last, a literal
with a NUL, or a list with an empty or repeated name gives `Invalid` and changes nothing.

Rule storage is admitted at the narrowing and stays charged to its payer until the run ends
([NET-6](net.md#net-6-network-rules)). Its logical size is 32, plus for each kept profile 8
plus its name's bytes, plus per form 8 plus 8 per token plus each literal's bytes, plus per
caller-settable key and per label 8 plus its bytes, plus 8 per fixed key, rounded up to 8.
The fixed values, image paths and directory paths belong to the launch-time grant. Every
narrowing shares them, and no limit pays for them.

A served Exec (EXEC-8) starts universal, so its narrowings keep parts that no host grant
has. Its logical grant is a finite list of named profiles plus a **remainder**, which is
either absent or "every other name, unconstrained". In a named profile, the forms, the
caller-settable keys and the labels may each be universal, and a profile of a served grant
has no fixed key. So `Form("git", f)` on a universal grant gives a named profile `git`
with forms `[f]` and universal keys and labels, plus the universal remainder, and
`Programs` leaves no remainder. In the size above, a present remainder adds 8, and each
universal forms, keys or labels part counts 8 in place of its list. A host grant never has
a remainder or a universal part. For example, `Form("git", [Lit("status")])` on a universal
grant has size 32 + (8 + 3) + (8 + 8 + 6) + 8 + 8 + 8 = 89, rounded up to 96: the profile
`git`, its one form, its universal keys, its universal labels and the remainder.

When a narrowing drops a named profile and keeps the universal remainder, it retains the name
with empty forms, keys and labels. The remainder excludes that name. This entry adds only
8 plus the name's bytes to the formula. For example, `Dirs("git", "")` on a universal grant
keeps every other name and denies `git`. Its size is 32 + 8 + (8 + 3) = 51, rounded up to 56.

The size is
a function of the logical grant alone, so equal logical grants charge the same on the host,
on a served Exec and in a replay.

Laws:

- for every profile `P`, rule `R` and launch `L`, the narrowed profile admits `L` exactly
  when `P` admits `L` and `R` allows it ([CAP-7](capabilities.md#cap-7-attenuation));
- every successful spawn through a narrowed grant gives the child an image, argv, envp, cwd
  and stdio that its parent grant gives for the same launch;
- the form intersection admits exactly the argument lists that both forms admit, checked
  against the worked examples above and against enumeration over short lists;
- a narrowing charges exactly the size of the logical grant it yields, including a served
  grant's remainder and universal parts, so narrowings that yield equal logical grants
  charge the same on the host and on a served Exec, and a replay charges what the run did.

## Spawning

### EXEC-3: Spawn

```hirsel core
pub opaque resource type Proc
pub type Stdio = Discard | Piped | Delivery(String)

pub type ChildIo = Streams(stdin: Stdio, stdout: Stdio, stderr: Stdio) | Terminal(size: TermSize)
pub type Launch {
    program: String,
    args: List[Bytes],
    env: List[(String, Bytes)],
    dir: String,
    path: String,
    io: ChildIo
}
pub type Spawned = Spawned(Proc, Option[WriteHalf], Option[ReadHalf], Option[ReadHalf])
pub type ExecError = Denied | TimedOut | Aborted | Other(u32)

pub fn spawn(e: Exec, l: Launch) -> Result[Spawned, ExecError] waits
```

The standard library exposes this operation as `std.process.spawn(e, launch)`.
A denial returns `GrantDenied(program)` with the requested profile name. Other
provider errors return `Failed(error)`. The result uses the same owning
`Spawned` value and pipe halves. [Process API](../../core/std/api/process.md).

**Before issue.** `exec.spawn` first makes the checks that the logical grant and the
caller's data decide on their own. Each that fails gives `Denied` with no host effect:

- `program` names a profile of `e` and that profile permits the requested I/O;
- `args` matches one of its forms, and no argument holds a NUL;
- every `env` key is one the profile marks caller-settable, and no key appears twice;
- no value holds a NUL;
- `dir` is one of its labels;
- `path` is empty or a valid path ([core](core.md#contracts-the-signatures-do-not-state));
- each field's length and each list's count fits in a `u32`.

The spawn then admits every result handle's block
([MEM-24](budgets.md#mem-24-logical-charges)). A refused admission raises `Capacity` with no
host effect. So once the host has created a child, its result can always be delivered.

**At the host.** Each failure from here on depends on the host. It is a delivered result,
and a recording supplies it on replay, which consults no host state:

- the provider reserves the supervisor's record for the child in its own storage, outside
  every limit, before it creates the child. A failed reservation gives `Other(errno)`, and
  no child exists. So a created child's drop can always be handled;
- a `path` that does not resolve beneath the label's directory to a directory, through no
  symbolic link and no escape, gives `Denied`;
- a host that cannot create the child, or a child whose setup or exec fails, gives
  `Other(errno)` once that child has been reaped.

The child receives exactly:

- **argv** `argv0` followed by `args`. A script's interpreter receives its own path,
  `/proc/self/fd/4` and `args`.
- **envp** the profile's fixed values and the caller's values for caller-settable keys.
  Nothing is inherited from the run's environment, and the order is bytewise by key.
- **cwd** the directory that resolution found.
- **descriptors** 0, 1 and 2: `/dev/null` for `Discard`, or a new pipe for `Piped` and
  `Delivery`. For `Terminal`, all three refer to the slave of one fresh terminal at the requested size. No
  other descriptor survives exec, except descriptor 4 of a script (EXEC-4) and the
  [entry rights](launch.md#secret-rights-for-bundled-helpers) of a bundled helper.
- **session** the child leads a fresh session and its initial process group. A stream launch
  inherits no controlling terminal. Terminal signals directed at the caller's foreground
  group leave the child running. The caller can signal the launch group through its `Proc`.
- **limits** the run's own resource limits, except that the soft open-file limit is the one
  the run started with.
- **signals** every catchable signal at its default disposition, whatever the run had
  ignored, and an empty signal mask.
- **privileges** no-new-privileges, so exec gains no set-user-ID or file capability, and a
  parent-death signal of SIGKILL, armed during setup (EXEC-6).
- **search** no `PATH` search and no shell.

**Linux child setup.** The host creates the child with a pidfd in one step (EXEC-5), so the
child's identity is pinned before anything can reap it. The child then works only in
descriptor state of its own:

1. It places its standard descriptors on 0, 1 and 2. Every descriptor the setup still
   needs that sits on 0, 1 or 2 is first moved above 2: each standard source, the cwd, the
   verified image and an open script. Placing a descriptor on an occupied number would close that number's
   occupant.
2. It enters the resolved cwd by its descriptor.
3. It closes every descriptor except 0, 1, 2 and the verified image. The image
   stays close-on-exec and open until the child runs it from its descriptor. For a script, the
   image is the interpreter, and the open script stays on descriptor 4 for it to read.
4. It creates a new session before unblocking signals, discards any terminal
   interrupt, quit or suspend signal pending from that group, and restores the default dispositions and
   an empty mask. It sets no-new-privileges. It arms the
   parent-death signal, then checks that its parent is still the run, and exits without
   executing the image if the run has already died.
5. For a terminal launch it acquires descriptor 0 as its controlling terminal with
   `TIOCSCTTY`. The supervisor opens both ends with `O_NOCTTY` and closes its slave copies.
6. It executes the verified image from its open descriptor (EXEC-4).

On macOS a stream launch executes the checked image with `posix_spawn`. A terminal
launch starts the supervisor image in a new session, suspended. The supervisor checks
the kernel code identity before resuming the child and sending the target environment.
The child checks its parent and the peer on descriptor 3, marks that descriptor
close-on-exec, acquires the terminal, then executes the checked image with the same PID.
A setup error retains direct-child custody through reap.

On Linux the supervisor waits in `clone` until the child executes the image or exits.
A failed setup step writes its number and `errno` to a shared error word and exits.
The parent reaps that child before it delivers `Other(errno)`. A clear word returns
a `Proc`. It shows only that no setup step reported a failure. The child may have
ended before the image reached its own code. `wait` reports how the child actually ended.

For each `Piped` stream the result holds the run's end, a `WriteHalf` for stdin and a
`ReadHalf` for stdout and stderr, and `None` for each `Discard`. These are the halves of
[NET-7](net.md#net-7-owned-connections): `host.send_pair` and `host.recv_bounded` move their
bytes with the same partial commits, deadlines and cancellation, and dropping a `WriteHalf`
closes the pipe, so the child reads end of input. A write to a pipe whose reader has closed
gives `Reset`. `net.join` refuses a pipe's halves (NET-7 check 1), so no pipe reaches TLS.
A terminal returns one input half and one output half, with the stderr slot empty.
The output includes both stdout and stderr. Dropping one half leaves the terminal
open. Dropping both closes the master and hangs up the session. A read returns zero
permanently after the last slave closes and buffered output drains.
`exec.resize(mut p, size)` sets the size in cells. A changed size signals the foreground
group. A stream process or a closed master returns `Other(25)`.

`Delivery(role)` is a piped `stdin` that also takes `exec.send_secret` for that role
([SECRET-7](secret.md#secret-7-plaintext-delivery)). The policy decides which program runs, and
the application's `Disclose` rule decides which secrets it may receive. Neither check stands in
for the other. A start gives `Denied`, before any effect, for `Delivery` on `stdout` or
`stderr`, for a role without a rule, on a served Exec and on Windows.

`Proc` is a mechanical resource of logical size 8, `send`, move-only and never `shareable`.

`spawn` is a cancellation point at its issue only, and the host provider completes it at its
issue ([CONC-7](tasks.md#conc-7-cancellation-points)). `TimedOut` and `Aborted` come only
from a served Exec (EXEC-8).

```hirsel
fn status(e: Exec, out: Stdout, until: Until) -> Result[u64, ExecError] waits {
  let l = Launch(program: "git", args: list.new(), env: list.new(), dir: "work", path: "", io: Streams(stdin: Discard, stdout: Piped, stderr: Discard))
  let Spawned(p, _, o, _) = exec.spawn(e, l)?
  let mut buf: Bytes = list.with_capacity(4096)
  let mut read = option.unwrap(take o)
  let mut total: u64 = 0
  loop {
    match host.recv_bounded(mut read, mut buf, 4096, until) {
      Ok(0) => break,
      Ok(n) => { total += n; list.clear(mut buf) },
      Error(_) => return Error(Other(0)),
    }
  }
  let mut proc = take p
  match exec.wait(mut proc, until)? {
    Exited(0) => Ok(total),
    Exited(_) => Error(Other(1)),
    Signalled(_) => Error(Other(1)),
  }
}
```

Law: a child sees exactly the argv, envp, cwd, descriptors 0 to 2, signal state and
privileges listed above. This holds when the run itself has descriptors open on 0 to 2 or
closed there, and when it has signals ignored or blocked. A failure at each setup step is
delivered as `Other` only after that child has been reaped.

### EXEC-4: The image is the file at the profile's path

EXEC-4 executes each checked image in place on both Linux and macOS, with no copy, no clone
and no memfd.

At launch, for each granted profile, the launcher:

1. opens the profile path once, following symbolic links, and requires a regular file with an
   execute permission bit;
2. applies the profile's `no_symlink` and `root_0755` checks to that open file;
3. checks that it is a native executable of the host's architecture:
   - on Linux, a 64-bit ELF executable for the machine, reading the `PT_INTERP` path that the
     approval line shows;
   - on macOS, a 64-bit Mach-O executable for the machine, or a universal file with at least
     one image for the machine's CPU type, where each such image is a 64-bit Mach-O
     executable that lies inside the file (a universal file with no image for the machine is
     refused, even where a translator could run it).

If any step fails, the run does not start, and its line names the profile and the step.

Each spawn of that profile opens the path once more, makes the same checks on the open file and
starts that open file. A symbolic link that changes after the open has no effect on what runs. A
refusal gives `Other(errno)`: 40 for a link that `no_symlink` refuses on Linux and 62 on macOS, 13
for a file that is not regular or executable or that `root_0755` refuses, and 8 for a file of
another format. Linux executes the open file through `/proc/self/fd`, or with `execveat` where
`/proc` is not mounted. macOS has no call that starts an
open file, so a start there uses the path that the kernel gives for the open file. Whoever may
replace the file at that path can still do so before the kernel loads it. Only a bundled helper
has a check of the started code there.

**Scripts.** On Linux a profile whose image is a `#!` script names its interpreter in
`interpreter`. The first line of the script must be `#!`, optional blanks, exactly that path and a
newline, within the first 256 bytes. The path is absolute, has no blanks and is at most 253 bytes
long. A line with an argument, such as `#!/usr/bin/env python3`, is refused, as is a script
without a named `interpreter`, or an `interpreter` for an image that is no script. The
interpreter must itself be a native executable. It is opened once and passes the profile's
`no_symlink` and `root_0755` checks. The child runs that open interpreter with the open script as
descriptor 4, so the interpreter reads the script that was checked. The start line shows it as
`interpreter`. The script sees `/proc/self/fd/4` as its own name. macOS starts no scripts: name
the interpreter as the image there.

The profile binds the path, not the bytes. Replacing the file at that path mid-run (for
example, an in-place package upgrade) makes later spawns of that profile run the new file
when it passes the same checks, with no new approval. Whoever may replace the file or a
directory on its path is trusted as the image is (EXEC-1). An installed profile's image must also
have its recorded SHA-256 at launch and at each spawn ([installed profiles](#installed-profiles)).

On Linux an image run this way sees `/proc/self/fd/3` as its `AT_EXECFN`. It may not open that
path: the descriptor closes on exec. `argv[0]` is the profile's `argv0`, and `/proc/self/exe`
names the real file. A binary that holds many tools and picks one by its name, such as the one
behind `cat` on Ubuntu 26.04, therefore takes the name from `argv0`. Where `/proc` is not
mounted, `AT_EXECFN` is `/dev/fd/3`, which such a binary may refuse. The kernel takes the
process name from the last component of either path, `3`. Where `/proc` is mounted,
`/proc/PID/comm` shows this name and `/proc/PID/exe` identifies the executable.

Executing in place preserves `$ORIGIN` (Linux) and `@executable_path` (macOS) library
resolution and satisfies platform launch constraints on system binaries. A system tool works as
a profile image when its path leads to a regular file, and on Linux when that file is an ELF
executable. The image's dynamic loader and shared libraries are host files resolved at each exec.

Laws:

- each spawn executes the file at the profile's path in place, with no clone and no memfd,
  including a system tool that is a regular file and, on Linux, an ELF executable, and a tool that resolves `$ORIGIN` (Linux) or `@executable_path` (macOS);
- a profile path that is a directory or a file without an execute bit refuses the launch, and the
  same change after launch makes later spawns refuse with `Other(errno)`. `no_symlink`,
  `no_shebang` and `root_0755` each add their refusal only where the profile sets them;
- a symbolic link that changes between the check and the start does not change what runs;
- a script runs with the interpreter that the policy names and is refused when its first line names
  another;
- a bundled helper whose file differs from its record, or is open for writing on Linux, does not
  start, and the helper process survives a writer that arrives while it hashes.

## Owning a child

### EXEC-5: Wait and signal

```hirsel core
pub type Termination = Exited(u8) | Signalled(u8)
pub type Signal = SigInt | SigTerm | SigKill

pub fn wait(mut p: Proc, until: Until) -> Result[Termination, ExecError] waits
pub fn release(take p: Proc) -> u64 waits
pub fn signal(mut p: Proc, s: Signal) -> Result[(), ExecError] waits
pub fn resize(mut p: Proc, size: TermSize) -> Result[(), ExecError] waits
```

`std.process.wait_with_usage(take p, until)` waits and releases the group. It returns
`Result[std.process.ChildUsage, ExecError]`. Success carries `termination: Termination`
and `peak_rss_bytes: u64`. A timeout or error also releases the group. To keep the
group for retries or signals, use `wait` and finish with `exec.release(take p)`.

`release` performs the same cleanup as dropping the Proc. After a successful wait
it returns the peak resident size reported by the host for that child at reap
(`wait4`'s `ru_maxrss`, converted from KiB on Linux and already in bytes on macOS).
This is the host's high-water mark, not a sum across the group. Served children and
hosts without a measurement return zero.

`std.process.wait(mut p, until)` uses this wait, and `std.process.kill(mut p)`
requests `SigKill` through this signal operation. Both borrow the owning handle.

The supervisor exclusively owns the direct child's wait status. It clears an inherited
auto-reap disposition for SIGCHLD before creating the child. Linux identifies the child by
its creation pidfd. macOS uses the exact unreaped child PID. The unreaped session leader
reserves the numeric identity of the launch group through the last group syscall.

`exec.wait` observes and caches the direct child's status. It returns `Exited(code)` for a
normal exit and `Signalled(number)` for termination by signal. Every later successful wait
returns that value locally. Cancellation at issue or while waiting gives `Aborted`. A
passed deadline gives `TimedOut`. Both leave custody intact. The status describes the
leader alone.

`exec.signal` requests SIGINT, SIGTERM or SIGKILL for eligible members of the original
group, including after a successful wait. The caller supplies only the owning `Proc` and
the signal. Success acknowledges the request under the host's group delivery rules.
`ESRCH` for a retained group gives `Ok(())`. Other errors give `Other(errno)`, including
`EPERM` when the host refuses delivery to a group containing only its zombie leader.

A helper signal commits when admitted to the transport owner's ordered queue. Cancellation
before commitment can abort the call. After commitment the caller awaits the correlated
syscall result off the executor slot. A disconnect before the reply gives a transport error
with delivery unknown. The runtime never retries the committed signal.

Laws:

- repeated waits return the same observed leader status while its identity stays reserved;
- a resident eligible worker can receive a post-wait signal. Every group send completes
  before the supervisor consumes the leader status, including across handle and PID reuse.

### EXEC-6: Releasing a Proc kills its child's process group

Release transfers cleanup to the supervisor through the record reserved before spawn.
The finalizer marks the record and wakes its owner. The supervisor requests group SIGKILL
even for an observed leader, then reaps the direct child exactly once. If a group request
fails while the leader is alive, it also attempts a direct kill. A refused group request
against a zombie-only group leaves the observed status intact. An orderly end releases
every registered launch and drains its direct reaps and adopted-child obligations.

An installed profile (EXEC-2) changes none of this. Its helper leads its own group like any
image, so releasing its `Proc` on an ordinary cancellation ends the helper and every
descendant still in that group. The limits below hold for it unchanged: an abrupt death of
the run, a descendant that leaves the group, and a process that an outside service starts
for the helper are outside this cleanup.

A killed supervisor can leave the processes of its children running, as described below for a
killed run.

**Linux orphans.** The Linux supervisor is a child subreaper. Its scans exclude direct
launches, pending launches and runtime helpers. It opens a candidate pidfd and verifies
unreaped parental custody before querying the process group. A live, continuously resident
member of an owned group keeps that group's lifecycle. Its pidfd watches for an
independent exit. Release revisits deferred children. For other verified adopted children
the supervisor may request SIGKILL by pidfd and reap by pidfd. Adoption and group
membership can change during a scan. This best-effort cleanup gives no completion bound.

**When the host kills a Linux run**, no cleanup runs, and a direct child's death is best effort.
Setup arms a parent-death signal of SIGKILL and then checks that the run is still its parent
(EXEC-3), so a child whose run died before the signal was armed exits without executing the
image. The supervisor creates every child from a thread that does not exit while the run
lives, so the signal is not sent while the run lives. The kernel sends it when the run dies
only if the setting is still armed then. It is not if the image cleared it, or if the child
changed its effective or filesystem user or group ID, which the kernel answers by clearing
the setting. EXEC-7 does not forbid either. Deeper descendants may keep running. Processes
that an outside service starts on a child's request (a user service manager, a scheduler, a
remote shell) are not descendants at all.

On macOS the standalone run starts a second instance of its executable in a private
process group to supervise Exec children. The runtime verifies its mapped executable
before spawn. The two processes check their kernel code-signing hashes, and the helper
checks the socket peer against its parent before accepting requests. The helper owns
each child's PID through reap and observes the run's lifetime on the EMB-3 socket. When
the caller crashes, EOF transfers every held group to release and the surviving helper drains its direct reaps. The kernel closes
the socket even when the caller receives SIGKILL.

*Not yet built for macOS.* A macOS program that takes `Exec` and no `Tasks` or scoped grant
starts its children itself, without this second instance. If such a run crashes or is killed,
its children keep running and nobody reaps them. It spawns by the current path of the image
it opened at launch. A Linux program that takes `Exec` builds only on its own Linux target.

Group membership and signal permissions determine which workers receive a signal. A worker
that changes session or process group can survive. No group request certifies that all
workers have exited.

**In an embedded launch** the supervisor runs, unchanged, in the launch's helper process
([EMB-3](embed.md#emb-3-embedded-launch), "Exec in an embedded launch"). In this section
"the run" is then the helper. On Linux the helper is the child subreaper. Its scans list its own
children, its orderly end comes when the launch's grants close, and its death is the host
killing the run. On macOS no parent-death signal exists, so a child of a killed helper keeps
running. The host process is never a subreaper, and no scan lists the host's children.

Laws:

- after a drop, in an orderly run, the direct child is reaped before the run exits;
- at an orderly end, every registered `Exec` child is killed and reaped before the run exits;
- a Linux orphan that the supervisor signals was, at that moment, an unreaped child of the run
  outside the registry, as the kernel reported through the pidfd it is signalled through;
- the orphan pass excludes runtime helpers and pending launches.

### EXEC-7: A run granted Exec keeps its children out of its private state

Before any launch resource exists, a run granted `Exec` checks, on the supervisor thread
that will create every child, the credentials that its children will inherit. Its real, effective and saved user IDs must all be nonzero, and its permitted
and effective capability sets must be empty. An empty permitted set implies an empty ambient
set, so all three are empty. User ID 0 is refused in the run's own user namespace, so a root
user remapped in a container is refused too. A capability in the bounding set is not one the
run holds, and it is not checked. A run that fails the check does not start, and its one line
says `Exec requires an unprivileged run`. The run then makes itself non-dumpable.

Credentials belong to each thread, and a child inherits those of the thread that creates
it. The supervisor thread creates every child, and the runtime never changes any thread's
credentials or the run's dumpable setting. So every child starts from the checked
credentials. Native code reached through `Foreign` is trusted to keep this, as it is trusted
with the rest of the native contract ([FFI-1](foreign.md#ffi-1-hirsel-trusts-audited-native-code-and-does-not-contain-it)).

Each child starts with no-new-privileges and a nonzero user ID (EXEC-3), so it holds no
capability in the run's user namespace. A user namespace that a child creates gives it
capabilities only inside that namespace, never in the run's. While the run stays
non-dumpable, which it does until it exits, the kernel lets only a process holding the
tracing privilege in the run's user namespace attach to the run, read or write its memory
through `/proc` or `process_vm` calls, read its descriptor links, or take a descriptor by
`pidfd_getfd`. So no child gains any of these, whatever the host's tracing policy. With
EXEC-3's descriptor rule, this keeps `Secret` bytes held in the run's private memory and
every run descriptor out of the children's reach.

**In an embedded launch** the check, the non-dumpable setting and the supervisor thread
belong to the launch's helper process ([EMB-3](embed.md#emb-3-embedded-launch)). Every child
is created from the helper, starts from the helper's checked credentials, and cannot attach
to the helper. The host's dumpable setting is never changed. So the promise of the previous
paragraph covers the helper's memory and descriptors, not the host's. `Secret` bytes live in
the host, and a child can reach them only where the host's kernel policy lets a process of
the same user attach to an ancestor that is dumpable (on Linux, Yama `ptrace_scope` 0).

That is all the promise covers. The run's command line, status and other public process
metadata stay readable by every process of the user. Memory the run shares with a file the
user can open is readable through that file. A child can read its own executable, and the profile keeps
nothing about it confidential. A run granted
`Exec` writes no core dump. A run without an `Exec` grant does not change these settings.

On Linux the provider needs, in addition to `Dir`'s floor:

- `clone` with `CLONE_PIDFD` (Linux 5.2);
- `close_range` (Linux 5.9);
- no-new-privileges.

A run granted `Exec` probes them once before `main`. Where one is unavailable the run does not
start, and its one line names the cause, `Exec requires clone with CLONE_PIDFD and
close_range (Linux 5.9 or later)`. On Linux 5.9 or later a sandbox filter is the cause, and
the line is `Exec requires clone with CLONE_PIDFD and close_range, and one is blocked here, for
example by a container`.

`Exec` also needs a kernel whose `execveat` accepts a bare descriptor (`AT_EMPTY_PATH`), which
Debian's 5.10.0-32 does not.

Linux 5.9 is also the oldest kernel on which the `hirsel` command, its installer and a built
server start. `hirsel dev`, `hirsel prof`, the host that serves a Place, the job launcher and
the workers behind a `Compiler` grant need Linux 5.11 for `CLOSE_RANGE_CLOEXEC`.
Before Linux 6.3 the memory file a program starts from carries every seal except
`F_SEAL_EXEC`, which those kernels do not have.

Laws:

- a run whose real, effective or saved user ID is 0, or whose permitted or effective set
  holds any capability, does not start with an `Exec` grant;
- no child gains attach, memory or descriptor access to a running run granted `Exec`.

## Replay and simulation

### EXEC-8: Exec at the replay point and served Exec

**Recording.** A program that reaches `exec.spawn` may be recorded and replayed. Each effect
a child has on the program arrives as a recorded delivery (EXEC-1), unlike foreign code
([FFI-8](foreign.md#ffi-8-a-program-that-reaches-foreign-code-is-never-recorded-replayed-or-reused)).

- *The grant snapshot* holds each profile's name, `argv0`, its forms, its
  environment keys each marked fixed or caller-settable, its cwd labels and a terminal permission byte (0 or 1). It holds no
  fixed value, image path or label directory. A served Exec port is not a native profile
  grant: presenting it for this root snapshot stops with `Corrupt`, before a grant is written.
- *A spawn's issue* holds the `Exec` ordinal and the canonical launch as one argument.
  `program`, `dir` and `path` come first, each as a `u32` length and its bytes. Then come a
  `u32` argument count with each argument as a length and bytes, and a `u32` environment
  count with each key and value as lengths and bytes in bytewise key order. Last comes the I/O tag. Tag 0 precedes the three stream bytes (0 `Discard`, 1 `Piped`). Tag 1 precedes the columns and rows as little-endian `u16` values. The ordinary rule
  for canonical arguments then stores it literally or as a digest
  ([recording](../recording.md#what-a-recording-holds)).
- *Its delivery* holds the new `Proc` and pipe ordinals, or the error, including the `Denied`
  of a cwd that did not resolve and the `Other(errno)` of a failed supervisor reservation.
  A replay consults no host path and reserves no supervisor record.
- *A wait* holds the `Proc` ordinal and `until` at issue, and the termination or the error at
  delivery. A cached wait makes no host call and is not recorded.
- *A signal* holds the ordinal and signal at issue and the outcome at delivery, including
  a signal issued after a cached wait.
- *A resize* records the Proc ordinal, columns and rows at issue and the outcome at delivery.
- *Pipe I/O* uses the half rows ([recording](../recording.md#what-a-recording-holds)).
- *A release.* Dropping a host-issued `Proc` or pipe half issues the provider's `CLOSE`
  operation with its ordinal and part, as dropping any host handle does, and the recording
  holds it at its position in the run's order. It records only that the run asked for the
  kill or close, never that the child died or read end of input.
- *An impossible delivery*, one that its issue could not have produced, is `Corrupt`. That
  covers a pipe count above the room or the offer, a spawn result without exactly the piped
  ordinals, and an error a host spawn never returns, such as `TimedOut`. The replay finds it
  before it changes any buffer or ownership.

A replay starts no process. It creates local handles, and it checks each `CLOSE` at its
position: a drop that moved diverges there
([RL2](../recording.md#laws)). On a release it updates local ownership only, and it issues
no kill, close or reap.

**What replay certifies.** A replay compares the program against the tape it is given. A
`Sealed` verdict says that this program makes exactly the recorded issues and reaches the
recorded outcome against those deliveries. It does not say which execution produced the
tape, or that the tape is unchanged since it was recorded. Any process of the recording
user, including every child of a run granted `Exec`, can rewrite it. A deployment that needs
recording integrity against a child keeps the tape where the child cannot write it, or does
not record that run.

A tape holds no host root mapping, image path field, native process ID, native descriptor
number or fixed-value field. Logical labels, `argv0`, argument literals, the caller's bytes
and delivered payloads are recorded by the ordinary rules, and any of them can contain such
values: a child may print its cwd, its process ID or a fixed value on stdout. Processes,
pipes and sockets appear on tape as typed run-local ordinals.

**Served Exec.** `provide.exec(bytes n)` makes an `Exec` of virtual construction with its
`Served[ExecOp]` port ([core](core.md#provide)). It permits every program name, form, key and
label through internal universal rules. A universal rule intersected with a concrete rule
gives that concrete rule, and it has no external spelling and no tape tag. `exec.narrow`
narrows it, and EXEC-2 gives the logical grant and the rule-storage charge of each result,
its remainder and universal parts included.

```hirsel core
pub type ExecOp = Spawn(program: u64, args: u64, env: u64, dir: u64, path: u64, io: ChildIo) | Await(proc: u64) | Signal(proc: u64, signal: Signal) | Recv(pipe: u64, room: u64, max: u64) | Send(pipe: u64, prefix: u64, tail: u64) | Resize(proc: u64, size: TermSize) | Released(id: u64, part: Part)
pub type ExecReply = Done | Failed(ExecError) | IoFailed(NetError) | Count(u64) | Started(proc: u64, stdin: u64, stdout: u64, stderr: u64) | Ended(Termination)

pub fn exec(bytes n: u64) -> (Exec, Served[ExecOp])
pub fn exec_op(c: Call[ExecOp]) -> ExecOp
pub fn exec_reply(r: ExecReply) -> provide.Reply[ExecOp]
```

The served rules are Provide's: a port room, payload fields by declaration order, `fill`,
reply as the commit point, withdrawal, sealing to `Reset` (pipe I/O) or `Other(0)` (other
operations), fresh kind-checked ids issued only by a reply, and cross-provider handles
`Denied`.

- **Spawn's payloads.** `args` is each argument as a `u32` little-endian length followed by
  its bytes. `env` is each key and then its value in the same form, sorted by key.
- **Replies.** Each operation accepts only these replies. Any other reply, id or count fails
  the server with `Fail` before the caller changes:
  - `Spawn`: `Started` or `Failed`;
  - `Await`: `Ended` or `Failed`;
  - `Signal` and `Resize` accept `Done` or `Failed`.
  - `Recv` and `Send`: `Count` or `IoFailed`.
- **Started's ids.** A `Started` reply issues the `Proc` id and exactly one pipe id for each
  `Piped` stream, and 0 for each `Discard`. A terminal requires input and output ids and a zero
  stderr slot. The ids must be fresh and pairwise distinct. The server's room for all of them is reserved together, so the reply issues all of them or
  none.
- **Counts.** A `Recv` reply's count must equal the bytes the server staged with `fill`,
  which is at most `min(room, max)`. A `Send` reply's count is at most the bytes offered.
  A pipe read with no spare capacity or a zero `max` gives `NoSpace` before issue, so a
  served `Recv` always carries a positive `room` and `max`.
- **Error replies.** A `Failed` or `IoFailed` reply delivers no bytes. It discards whatever
  the server staged, so the caller's buffer is unchanged, and it issues no ids.
- **An observed Proc.** After a server answers `Ended`, later waits return the cached
  value locally, subject to cancellation and withdrawal. Each subsequent signal goes to
  the server and delivers its reply. The server receives one release when the Proc drops.
- **Released.** Dropping a served `Proc` queues `Released(id, Whole)`, and dropping a pipe
  half queues `Released(id, Read)` or `Released(id, Write)`. Each id's release notice is
  reserved when the reply issues it.
- **Waits after issue.** Every served operation, `spawn` included, waits after issue until its
  server replies ([CONC-7](tasks.md#conc-7-cancellation-points)). A served spawn that its
  caller's cancellation settles first gives `Aborted`. Its reply returns `Error(Withdrawn)`,
  and it issues no ids. A server commits a simulated child only after its reply returns
  `Ok(())`.

A served child models exit, signal responses, bounded pipe output and the input it expects,
on the caller's virtual `Clock`. A served Exec's results are computed by the run, so they are
not inputs of CAP-8.

Laws:

- a fixed client that does not narrow its grant charges the same against `provide.exec`
  and against the host, over a sweep of limits and step bounds (MEM-24). A narrowing of a
  served grant charges EXEC-2's size of the logical grant it yields. The sweep includes the exact admission boundary of a
  spawn with three pipes, and a server one byte short of room for a `Started` reply;
- a served spawn withdrawn by cancellation, or a served wait or pipe read withdrawn by its
  deadline or answered with an error reply, issues no ids and makes no staged bytes visible;
- every reply outside the accepted set above fails the server with the caller unchanged;
- end of input follows a closed stdin pipe;
- a sealed port answers queued waits with `Other(0)` and pipe I/O with `Reset`;
- a replay of a run edited to move a `Proc` drop, or a stdin half's drop, past another issue
  diverges at its `CLOSE`.

### EXEC-9: Running a freshly compiled program

An orchestrator can run a Hirsel package in the same run that builds it.
`std.exec.build_program(e, dir, package, grants, arguments, until)` returns an
opaque resource, `std.exec.BuiltProgram`. The compiler keeps the sealed native
image. The handle owns the compiler process and the private pipe ends needed
to approve that image. A byte string, digest, on-disk executable or pathname
cannot be converted to a handle.

The operator names the compiler itself in the `hirsel` profile of `e` under
EXEC-2 and EXEC-4. The profile must name a trusted compiler. The call uses the
cwd label `dir`, an empty relative path and no caller environment values.
For example, to allow package `child` to print to stdout, the operator can
authorize this argument form in that profile.

```hdata
[Lit("run"), Lit("--built-program"), Lit("child"), Lit("--grant"), Lit("Stdout"), Lit("--"), Rest]
```

Each grant takes a separate literal `--grant` and value before the literal
`--`. An empty grant list approves no capabilities. Keep `Rest` after that
separator. A wider form authorizes every matching compiler invocation, including
any additional grants it permits. The compiler checks the package entry against
the approved capabilities. It refuses program grants in the manifest, foreign
archives, installation roots, `InstalledExec` and child arguments beginning
with the reserved runtime prefix (two hyphens followed by `hirsel-`).
An explicit child `Exec` grant still requires its own approved
policy and image checks. The trust assumptions of EXEC-1 apply to the compiler
and to the code it builds.

The compiler accepts a workspace-relative package on the
`x86_64-unknown-linux-gnu` host target. After successful native compilation,
it seals the image, checks the sealed bytes against the compilation output
and retains the file identity. The grant bindings and argument list are fixed
before issuance. `std.exec.built_digest(program)` returns the 32 SHA-256 bytes
of that image. `std.exec.built_grants(program)` returns the requested grant
strings. The target is `std.exec.BUILT_TARGET`.

The compiler writes one line to stdout before starting the child. The line
contains `HBP1`, the target and the 64 lowercase hexadecimal digest digits,
separated by single spaces and terminated by LF. The compiler requires that
exact line on stdin followed by EOF. Any difference, truncation or trailing
byte refuses execution. The line has no authority on its own. Only the
compiler still holding that sealed image can issue the launch.

`std.exec.run_program(take program, until)` consumes the handle and sends
the approval. The launcher rechecks the held file identity and seals before
starting it. Dropping an unconsumed handle releases the compiler without
approving execution. The returned `Spawned` contains the compiler's `Proc`
and a stdout pipe carrying the child's output. The child sees EOF on stdin
and stderr is discarded. Drain stdout before waiting. The compiler forwards
the child's exit status or 128 plus its terminating signal number. A successful
send alone does not establish that the child succeeded. The existing spawn,
pipe, wait and release rules apply, including EXEC-8 for recording and replay.

## Host commands

### EXEC-10: A host command runs a program the user chose

`HostExec` is a capability type of its own. The grant is `Exec=host`, and the application root
must declare it. A standalone build, `hirsel run` and the foreground program in `hirsel dev`
use that declaration. With [`--review`](cli.md#approving-what-an-app-asks-for) a remembered
answer also covers host commands. A dependency can take a
`HostExec` parameter but cannot add the grant. An `Exec` declaration, an `Exec` grant or a
missing profile never authorizes a host command, and `HostExec` never opens a profile.

```sh
hirsel build app -o tool
```

The build option `--grant Exec=host` requires the declaration and leaves the root's
other grants in force.

**Authority.** A host command has the whole authority of the OS user. It can use files, the
network and services that the program's other grants exclude. EXEC-1's promises about
descriptors, run memory and new privileges hold. Its promises about the image, the inputs
and the launch group do not.

**Where it runs.** Only a standalone executable on Linux or macOS, and a program that its
operator starts with `hirsel run` or `hirsel dev`, run with `Exec=host`.
`hirsel run`, `hirsel dev`, `hirsel test` and `hirsel deploy` refuse `--grant Exec=host`. `hirsel test`
starts no program that declares `HostExec`. An embedded launch and the iOS targets refuse it.
A program that also needs a compiler worker, a sealed secret or an STS endpoint with a DNS name
does not start: only a launcher supplies those, and a program with `HostExec` takes no launcher state.
A recorded run refuses each launch, and so does every simulated provider. One executable
holds `Exec=host` or fixed profiles, not both.

**Startup.** The run binds two things before `main`: its working directory, held open, and a
copy of its environment. Nothing from the build host takes part. Under `hirsel run` the
directory is the App's workspace, or the caller's working directory for a package outside an
App, and the environment is the caller's without the names
[no `Env` grant covers](launch.md#child-environments). A start that succeeds
prints nothing. A start that cannot bind runs no part of the program, exits 103 and prints
one line on standard error, `not started: Exec=host ` followed by one of:

| Text | Cause |
| --- | --- |
| `runs only as a standalone executable, outside a launcher` | the environment or arguments carry launcher state. The option [`--hirsel-secret`<!-- doc-ref: external -->](tls.md#tls-5-secrets) is not launcher state |
| `cannot open the working directory` | the directory is gone or cannot be searched |
| `cannot read the environment` | there is no memory for the copy |
| `has a malformed binding` | the executable's grants disagree |

**Runs that launch nothing.** Every launch gives `Denied`, with no host effect, when one of
these held at startup:

- the run gained privilege: its real, effective and saved user IDs differ, or its group IDs
  do, or on Linux the kernel set `AT_SECURE`;
- the user ID is 0 and the group ID is not;
- on Linux, the user ID is not 0 and the run holds a capability;
- the Linux kernel lacks `close_range` (Linux 5.9 or later);
- descriptor 0, 1 or 2 is closed.

macOS compares only the real and effective IDs. The run itself starts and prints nothing
about the condition, so a program that launches no host command is unaffected. It binds
neither the working directory nor the environment. The answer holds for the whole run:
opening a descriptor later does not change it.

A run whose user and group IDs are all 0 launches host commands as root, as in a container.

**Operations.** `core.exec` starts each command with one of three functions. Each returns the
`Spawned` of [EXEC-3](#exec-3-spawn), whose pipes are the streams chosen as `Pipe`.

```hirsel
pub type HostStdio = Inherited | Pipe | Null | Delivery(String)

pub type HostCommand {
    args: List[Bytes],
    inherit_env: bool,
    set: List[(String, Bytes)],
    remove: List[String],
    cwd: String,
    stdin: HostStdio,
    stdout: HostStdio,
    stderr: HostStdio,
    foreground: bool
}

pub fn host_path(h: HostExec, program: String, c: HostCommand) -> Result[Spawned, ExecError] waits
pub fn host_search(h: HostExec, program: String, c: HostCommand) -> Result[Spawned, ExecError] waits
pub fn host_shell(h: HostExec, script: String, c: HostCommand) -> Result[Spawned, ExecError] waits
```

`args` leaves out `argv[0]`, and an empty `cwd` is the directory bound at startup. A failure the
kernel reports is `Other(errno)`.

**The launch mode is part of the call.** There are three:

- *Path* runs the file at the given path, taken from the child's working directory. The
  kernel runs an executable script through its `#!` line.
- *Search* takes a name without `/` and tries each directory of the child's `PATH` in order.
  An empty entry is the child's working directory. The search passes over a missing file and
  a file it may not execute. It returns `EACCES` when it found only the latter, and `ENOENT`
  when it found neither or the child has no `PATH`.
- *Shell* runs `/bin/sh -c TEXT ARG…`. The first argument is the shell's `$0`.

Path and search pass every argument literally. A file the kernel cannot run returns
`ENOEXEC`. No mode falls back to another, and only the shell mode starts a shell.

**Environment.** The call chooses the startup environment or an empty one, then names the
variables to set and to remove. Later changes inside the run do not reach a child. This is
separate from an `Env` grant, which governs what the program itself may read. The runtime
adds no variable. A repeated name, a name both set and removed, an empty name, a name with
`=` or any text with a NUL byte is refused.

**Working directory.** The child starts in the directory bound at startup, or in a path taken
from it. A change of directory inside the run has no effect.

**Streams.** Standard input, output and error are each the caller's own stream, a pipe to the
program, or discarded. The child holds no other descriptor of the run. Standard input may
instead be `Delivery(role)`, a pipe that also takes a secret under
[SECRET-7](secret.md#secret-7-plaintext-delivery). A launch with a role that no rule of the
program names, or with `Delivery` for an output, is refused.

**Process state.** The child keeps the user's `umask`. It starts with an empty signal mask
and default signal actions, except that signals ignored when the run started stay ignored
(other than `SIGCHLD`, which is reset to default so the parent can reap children); `SIGPIPE`,
which the runtime ignores for itself, is restored to its start-time disposition. On Linux it
starts with no new privileges, so a set-user-ID program such as `sudo` gains nothing. Its
soft open-file limit is the one the run started with.

**Custody.** The child leads its own process group in the caller's session. `Proc` waits,
signals and releases as in EXEC-5: a signal goes to the group, and a release kills the group
and reaps the leader. A descendant that moves itself to another group escapes. On Linux a
command launched from the main thread also dies with the run.

**Foreground.** A launch may ask for the caller's terminal. The run must have a controlling
terminal (`ENOTTY` otherwise) and be its foreground group, with no other foreground command
running (`EBUSY` otherwise). `hirsel run` starts its program in a session of its own, which
has no controlling terminal.

- The terminal's keys, such as Ctrl-C, signal the command and not the run. The wait reports
  the signal.
- When the command stops, the run takes the terminal back, restores its own terminal modes
  and stops its own process group, so the user's shell sees one stopped job. When the shell
  continues the job in the foreground, the command gets the terminal and its modes back.
- When the command ends, fails to start or is released, the run takes the terminal back and
  restores the modes it had at launch.

These steps happen while the program waits on the command. Without the foreground choice, a
command that stops to use the terminal makes the wait return `ENOTTY`. Host commands offer no
fresh session with its own pseudo-terminal; that belongs to `Exec` (EXEC-3).

Laws:

- no launch outside the shell mode starts a shell, whatever the file's contents;
- a child's environment is exactly the chosen base with the call's changes;
- a run without the `Exec=host` grant, or with only fixed profiles, starts no host command;
- a run with `Exec=host` starts no profile;
- a run that gained privilege or started with a closed standard stream starts no host command;
- the terminal's foreground group and modes after a foreground command equal those before it.

## Standalone policy

### EXEC-11: A standalone executable carries its policy record

A standalone executable holds one policy record, which states the rules it was built with.
The compiler writes the record and the startup configuration from the same checked grants.
The runtime does not read the record. A reader describes a binary with it, without running
the binary or resolving any resource. The record makes no claim that a binary is genuine.
A program assembled from a recipe that has no grants and needs no runtime carries no record.

**Placement.** A Linux executable has one non-allocated `SHT_NOTE` section named
`.note.hirsel.policy` with 4-byte alignment. It holds one note of owner `Hirsel` (name size 7
with its NUL, padded to 8) and type 1. The
descriptor is the record and its size is the record's size. Zeros after it pad the section to 4 bytes.
A macOS executable has one `__TEXT,__hirsel_policy` section that holds the record alone.

**Secret functions.** A Linux executable that links a `secret fn` has a second non-allocated
`SHT_NOTE` section, `.note.hirsel.secret-fns`, with the same alignment and owner and type 2. Its
descriptor is an unsigned 32-bit little-endian row count and then the rows. A row is the byte
length of the right as such an integer, the right in UTF-8, and the 32 bytes of the function's
[code hash](secret.md#secret-2-protected-invocation). The section is not part of the policy
record. An executable without a `secret fn` has no such section.

**Layout, version 1.** Every integer is an unsigned 32-bit little-endian word. A *string* is
an integer byte length and that many bytes of UTF-8 with no NUL. Fields follow each other
without padding.

| Field | Contents |
| --- | --- |
| magic | the 8 bytes `HRSLPOL` and NUL |
| version | 1 |
| size | the bytes of the whole record, digest included |
| target | string, the target triple, such as `linux-x86_64` |
| entry | string, the checked identity of the entry function |
| process mode | 0 no child processes, 1 fixed profiles, 2 host commands |
| grant count | the number of grants |
| grants | for each grant: origin, name, scope |
| digest | the 32-byte SHA-256 of every preceding byte |

A grant's *origin* is 1 for a build option, 2 for a declaration of the application root and 3
for a grant that a recipe publishes. A recipe does not say which of the first two it was.
Its *name* and *scope* are strings, the canonical grant text on each side of `=`. The scope is
empty for a grant without one. Environment rules, directory roots, network rules and resolver
rules are the scopes of the `Env`, `Dir`, `Net` and `Resolve` grants. Grants ascend by the
bytes of the name and then of the scope, and none repeats.

Some scopes differ from the text of the grant:

- `Exec`, `InstalledExec`, `BundledExec` and `LaunchExec` name their profiles. All but
  `LaunchExec` add a space, `sha256:` and the hex identity of the policy, and leave out the
  policy file's path. `BundledExec` is a grant whose every profile starts a bundled helper. For
  each profile that starts one behind a host launcher, the scope goes on with
  `; NAME: LAUNCHER starts bundled IMAGE`. `LAUNCHER` is the path of a host file, which the
  installation does not check.
- `Secret:NAME` and `Cred:NAME` keep the scheme of the source and the allowed uses, and leave
  out the source's location. The scope of a `Secret` built without a source is
  `unbound`, and goes on with a space and the declared uses when
  [whoever starts the program](tls.md#tls-5-secrets) can give it one.
- The `Resolve` rules of a `Net` grant are the patterns of a `Resolve` row, joined by `;`.
- `DirView` is the rights, joined by `,`, then a space and the path.
- A recipe does not publish parameter names, so an executable assembled from one names its
  `Secret:NAME` and `Cred:NAME` grants `Secret` and `Cred`. A foreign interface is `Foreign`
  with the interface as its scope.

A disclosure rule ([SECRET-7](secret.md#secret-7-plaintext-delivery)) is a row with the name
`Disclose` and the rule's text as its scope. Its origin is the root, or the recipe for an
executable assembled from one, because the manifest alone declares it.

`InstalledExec`, `BundledExec` and `LaunchExec` count as `Exec` grants for the process mode.

**Rules only.** The record and the startup configuration hold no value of a builder's
environment, no builder working directory or resolved path, no secret and no handle. A grant
that would need one is refused at build.

**Reading.** A reader refuses a record with another magic or version, a size that disagrees
with its container, bytes left over before the digest, a wrong digest, an unknown origin or
mode, misordered or repeated grants, a `Disclose` row with origin 1 or a text that is not a
rule, or more than one record. It also refuses a mode that
disagrees with the grants: mode 2 needs the `Exec` grant with scope `host` and no other
`Exec` grant, mode 1 needs `Exec` grants without that scope, and mode 0 needs none. A child's
effective authority follows from the mode: none, the named profiles, or the whole OS user.
