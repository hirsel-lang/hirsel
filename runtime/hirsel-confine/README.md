# Isolating launcher for Exec helpers

`hirsel-confine` is a small static Linux program for x86-64 and ARM64. It starts one helper
that has no network, no files beyond a fixed list, no child processes and fixed limits, or
it refuses and starts nothing. It is optional. An operator names it as the image of an
ordinary `Exec` profile, and Hirsel knows nothing about it: `Exec` itself
[does not isolate a child](../../docs/spec/exec.md#exec-1-an-exec-grant-confers-what-its-programs-can-do-and-hirsel-does-not-confine-them).

```text
hirsel-confine run    --memory=BYTES --cpu=SECONDS --files=N [--read=PATH]... [--sha256=HEX] -- HELPER [ARG]...
hirsel-confine run    --memory=BYTES --cpu=SECONDS --files=N --system=NAME... [--read=PATH]... [--sha256=HEX] -- HELPER [ARG]...
hirsel-confine verify --memory=BYTES --cpu=SECONDS --files=N [--read=PATH]... [--sha256=HEX] -- HELPER [ARG]...
```

* `run` applies the isolation, checks it, then becomes the helper. It needs Linux 6.2 or
  later with Landlock enabled.
* `verify` is for isolation that the operator supplies, such as `bwrap`. It adds no Landlock
  rules or call filter. Started inside that isolation, it checks what is in force, sets the
  limits, then becomes the helper. It also works on older kernels.

There is no weaker mode. macOS has no launcher, so a host there has to refuse.

## Where it is installed

Every Linux release, x86-64 and ARM64, carries the launcher at `libexec/hirsel/hirsel-confine`.
The macOS release does not, and neither does a kit staged from a checkout, which
[builds it on request](#build). It is not on `PATH`, and no `hirsel` command starts it or looks
for it.

The standalone installer keeps each release in its own directory, so this path changes with
an upgrade. `hirsel env` prints the current one as `installed root`. Copy the launcher to a
fixed path for a profile to name:

```sh
root=$(hirsel env | sed -n 's/^installed root: //p')
sudo install -D -m755 "$root/libexec/hirsel/hirsel-confine" /usr/lib/hirsel/hirsel-confine
```

Copy it again after an upgrade, and delete the copy when you uninstall Hirsel. To try it,
start a static program, here BusyBox from the package `busybox-static`:

```sh
/usr/lib/hirsel/hirsel-confine run --memory=268435456 --cpu=10 --files=16 -- /usr/bin/busybox env
```

It prints nothing.

## What the helper gets

* **Network:** it cannot create a socket or reach one outside itself.
* **Files:** it can open for reading only itself, its ELF interpreter and the `--read`
  paths, and the `--system` libraries. It can write nothing.
* **Processes:** it can start threads but no process, cannot leave its process group and
  cannot signal another process. Under `run` it cannot execute any program. Under `verify`
  it may execute itself or the launcher again, because a fixed call filter cannot allow one
  exec and refuse the next. It then stays the same process with the same filter, limits and
  rights. Any other program is refused.
* **Rights and limits:** no capabilities, no new privileges, no core file, and the limits
  given. Memory is 16777216 to 140737488355328 bytes of address space, CPU time 1 to 86400
  seconds and open descriptors 3 to 65536, none above the caller's hard limits. Reserved
  space counts as memory: glibc can reserve 128 MiB for each thread that allocates, besides
  its stack, and a thread that no longer fits fails to start with `EAGAIN`. However, a
  helper that invokes raw `clone` with tiny or shared stacks can bypass `RLIMIT_AS` and
  create threads up to the host user's `RLIMIT_NPROC`; operators who need a hard thread
  cap must place the launcher in an external cgroup v2 with `pids.max` set.
* **Environment:** empty.
* **Descriptors:** 0, 1 and 2 only. `verify` accepts pipes and the null device. `run` also
  accepts files, other character devices and Unix sockets, which the helper can then use.

The launcher keeps the process ID and process group, so a signal or an exit code of the
helper reaches the caller unchanged. `hirsel-confine` does not set `PR_SET_PDEATHSIG`
itself: when started through Hirsel `Exec` or a supervisor such as `bwrap --die-with-parent`,
the parent's death signal stays in force (the seccomp filter prevents clearing it) and the
kernel kills the helper when the caller dies. Standalone invocations do not inherit a
parent-death signal unless the caller sets one before exec.

## Operating it

### Write the profile

Give the launcher's options and the helper as literal arguments, so that the program holding
the grant cannot change them. End the form with `Rest` only if the program may choose the
helper's own arguments.

```hirsel
exec_v1.Policy(profiles: [
    ("convert", Profile(
        image: "/usr/lib/hirsel/hirsel-confine",
        argv0: "hirsel-confine",
        args: [[
            Lit("run"), Lit("--memory=268435456"), Lit("--cpu=60"), Lit("--files=16"),
            Lit("--"), Lit("/usr/lib/convert/convert"),
        ]],
        env: [],
        dirs: [("work", "/var/empty")],
    )),
])
```

A literal is a check and not a default. The program passes the same words, in the same order,
as the arguments of its `Launch`. All three streams must be `Piped` or `Null`.

The launcher and the helper must be regular executable files that others cannot write, owned
by root or by the user of the run. `HELPER` and `PATH` are absolute. `--sha256` pins the
helper's bytes. Hashing a large helper counts towards the CPU limit.

`/`, block devices and anything in a proc filesystem are refused as read paths. Under `run`, a
character device such as `/dev/fuse` can be a read path. The helper can then open it to read,
but not to write, and it can still mount nothing. `verify` refuses any reachable device.
A dynamically linked helper needs its libraries: name them with `--system`, or list their
directory and `/etc/ld.so.cache` with `--read`, which lets it load anything found there.

### Name the system libraries

A dynamically linked helper names each library that it takes from the system, wherever the
distribution keeps it. `--system` works only with `run`, up to 32 times. With `--read` as
well, the helper can open what either names:

```text
hirsel-confine run --memory=268435456 --cpu=60 --files=16
    --system=libc.so.6 --system=libm.so.6 -- /usr/lib/convert/convert
```

* `NAME` is the plain name under which the helper needs the library. If one is left out, the
  refusal names it. Go by that for a Hirsel program with foreign code, where `readelf -d` can
  show a wrong name. The standard glibc loader, `/lib64/ld-linux-x86-64.so.2` or
  `/lib/ld-linux-aarch64.so.1`, needs no option.
* The launcher takes the first file of that name in `/lib/x86_64-linux-gnu` or
  `/lib/aarch64-linux-gnu`, `/lib64` and `/lib`, each also below `/usr`. This covers Debian,
  Ubuntu, Fedora and Arch.
* The helper can open these files, the loader, itself and the `--read` paths, and nothing
  else. Unless a read path holds them, the loader's cache, preload list and CPU-specific
  folders are out of reach, so the plain build of each library is loaded. So are name service,
  locale and character set files.
* Root must own each file and every folder and link that leads to it, and nobody else may be
  able to write to them. On a FUSE file system this is what its server reports.
* In a user namespace with `--system`, root is the root user of the host or of the namespace.
  The kernel shows every user without a number there as the same owner. If the host's root is
  one of them, the launcher cannot tell it from the others and accepts them all. Without
  `--system`, the launcher does not probe `/proc` for an unmapped root owner and accepts only
  UID 0 or the caller's effective UID.
* Without `--read`, every library that the helper or a named library needs must be named too.
  With it, the loader may find the others in a read path, and the launcher does not check them.
* A search path in a file (`DT_RPATH` or `DT_RUNPATH`) finds only what the helper can open. In
  a read path it comes before the system folders, also for a named library.
* A file with a filter or audit library of its own is refused, and so is a library that carries
  another name than the one asked for.
* It needs `/proc`.

Name `libgcc_s.so.1` as well for a helper that cancels threads or prints a backtrace, since
glibc loads it only then.

When isolation is required, grant only the launcher profile. Starting the helper
directly bypasses the launcher. An empty request can check that the helper is ready.

### Read a refusal

Before the first answer, these exit codes come from the launcher, with one line on stderr.
A session shows stderr only at `finish`. The helper must not use these codes itself.

| Code | Line | Cause |
| --- | --- | --- |
| 120 | `hirsel-confine: usage: REASON` | The command line or a limit is wrong. |
| 121 | `hirsel-confine: isolation: REASON` | The isolation is missing, incomplete or unsupported here. |
| 122 | `hirsel-confine: helper: REASON` | The helper or a system library is missing, unsafe to use, not what was named or cannot be executed. |

A helper whose limits are too low to load it ends with a signal instead, because the kernel
has already replaced the launcher by then.

### Supply the isolation yourself

Use `verify` where `run` cannot work, for example on a kernel older than 6.2. A plain Docker
container is not enough, because its `/proc`, `/dev` and `/sys` are reachable. `bwrap` can
satisfy every check:

```text
prlimit --core=1:1 bwrap --unshare-all --as-pid-1 --new-session --die-with-parent --cap-drop ALL
    --ro-bind /usr/lib/hirsel/hirsel-confine /hirsel-confine --ro-bind HELPER /helper
    --seccomp 9 --remount-ro /
    /hirsel-confine verify --memory=268435456 --cpu=60 --files=16 --read=/hirsel-confine -- /helper
```

* Descriptor 9 holds the call filter. It must refuse sockets, new processes, shared memory,
  message queues, keys, `io_uring`, namespaces and every call of a second ABI, and it must
  answer with an error. A filter that kills ends the launcher with `SIGSYS`.
  [operator.c](tests/operator.c) opens such a filter, sets the core limit and starts `bwrap`.
* A core limit of 1 byte writes no core file and, unlike 0, also stops a core pipe program.
* List the launcher as a read path, or make it unreadable.
* The helper is process 1 of its namespace. The kernel ignores signals that it raises on
  itself without a handler, and `bwrap` reports a signal as exit code 128 plus its number.
* The names in the directories above a read path can be listed.
* A dynamic helper needs its libraries bound without execute permission.

## Build

From the repository root, build it with a staged kit. Use `linux-arm64` for the other target.

```sh
tools/compiler-cycle kit target/kit
tools/compiler-cycle programs target/kit linux-x86_64 target/confine hirsel-confine
```

The [release build](../../tools/toolchain-dist/README.md) installs it in the Linux bundles.

## Test

These are bare runtime sources. From the repository root, run the
[native driver setup](../hirsel-native-tests/README.md#build) once. To check a change to the
ELF reader or syscall tables, run the [header tests](tests/header_laws.hirsel) in that shell.

```sh
"$d/launch" "$d/driver" "$d" confine-headers "$H"
```

This links a small native program with `ld`. It evaluates both the x86-64 and ARM64 filter
tables on the host. It does not launch a helper or need a container.

The three integration modes need GCC, a static C library and a user other than root.
`confine` covers `run` and needs Linux 6.2. `confine-verify` covers `verify` and needs
`/usr/bin/bwrap`. Both also run the header tests. `confine-folders` covers `--system` and
needs Linux 6.2, Docker and `/dev/fuse`. Each builds the launcher from this checkout or
tests the image passed after the CLI, where an empty argument means none.

```sh
"$d/launch" "$d/driver" "$d" confine "$H"
"$d/launch" "$d/driver" "$d" confine-verify "$H"
"$d/launch" "$d/driver" "$d" confine-folders "$H" "" fedora:43
```

[confine.c](tests/confine.c) starts [hostile.c](tests/hostile.c) alone and through the
launcher. Each forbidden action must work alone and fail through the launcher. It also
injects failures and kills the launcher at every system call. A
[Hirsel program](../hirsel-native-tests/confined/main.hirsel) then drives the same helper
through `std.exec`, with a profile that names it directly as the control.

`confine-folders` changes the system folders of a container under the launcher and expects a
refusal that names each change. It then plants libraries that [loaded.c](tests/loaded.c)
loads alone and must not load through the launcher. It also starts the launcher as root of a
user namespace and serves a library from a FUSE file system, so the container gets
`CAP_SYS_ADMIN` and `/dev/fuse`. It passes on Debian 13, Ubuntu 24.04 and
26.04, Fedora 43 and Arch.

| System | `run` | `verify` under `bwrap` |
| --- | --- | --- |
| Linux 5.15 and 6.1, x86-64 | refuses with 121 and names Linux 6.2 | passes |
| Linux 6.2, 6.12 and 7.0, x86-64 | passes | passes |
| Linux 6.12, ARM64 under full emulation | passes | passes |

`--system` has passed on every system where `run` passes, on ARM64 with the Debian 13 and
Fedora 43 layouts. ARM64 has not been run on hardware. The `std.exec` checks have run on
x86-64 only.
