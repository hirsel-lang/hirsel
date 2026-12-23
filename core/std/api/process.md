# Process

## Starting a child

A native CLI or served Place on Linux or macOS takes an `Exec` parameter in
`main`. The operator approves its launch profiles with
`--grant 'Exec=FILE NAME[,NAME]'` on `hirsel run`, `hirsel test` or
`hirsel deploy`. Each profile names an executable, pins its digest, and allows
specific argument forms, environment keys and working directories. A Place that
holds an `Exec` grant runs alone in its own OS process.
[Grant and profile format](../../../docs/spec/exec.md#exec-2-launch-profiles-and-narrowing).

`std.process.spawn(e, launch)` checks the supplied grant, including any
restrictions applied with `exec.narrow`. Its `Launch` argument has the following fields.

- `program` selects a profile by name. `args` holds literal argument bytes after
  the profile's fixed `argv0`.
- `env` holds caller-supplied key/value pairs. The child receives those pairs
  and the profile's fixed values. To pass a value from the parent environment,
  read it with an `Env` grant and supply it under a caller-settable key.
- `dir` selects a profile's cwd label. An empty `path` uses that directory.
  Other paths must resolve beneath it without traversing a symlink. Relative
  policy filenames use the launch working directory. Image paths and the
  directories named by cwd labels are absolute.
- `io` selects the child's I/O. Use `Streams(stdin: Discard, stdout: Piped, stderr: Discard)`
  to capture stdout alone. Each stream accepts `Piped` or `Discard`. A profile with `terminal: true` also permits `Terminal(size: TermSize(cols: 80, rows: 24))`.

Success returns `Spawned(proc, stdin, stdout, stderr)`. Piped stdin is a
`WriteHalf`. Piped stdout and stderr are separate `ReadHalf` values. Use
`host.send_pair` and `host.recv_bounded` for byte I/O. Discarded streams have
no half. Close the stdin half to deliver EOF and drain piped output while the
child runs. [Concurrent capture and bounded shutdown](exec.md).

### Confining a helper

On Linux 6.2 or later the operator can confine a helper that reads untrusted bytes. The
program's code does not change.

```hdata
exec_v1.Policy(profiles: [
    ("decode", Profile(
        image: "/opt/example/bin/decode-image",
        argv0: "decode-image",
        args: [[Lit("--stdin")]],
        env: [],
        dirs: [("work", "/")],
        confine: Some(Confine(
            read: ["/opt/example/fonts"],
            memory: 536870912,
            cpu: 60,
            files: 64,
        )),
    )),
])
```

The helper can read the `read` paths, its image and its ELF interpreter. It cannot write
files, open sockets or start another process, and it has no scratch directory. `memory` is in
bytes of address space, `cpu` in seconds and `files` in open descriptors. Its approval line
ends in `, confined`. A helper that uses up its CPU time ends as `Signalled(number)`.

- An older kernel refuses the start, and so does macOS.
- The container's or host's process limit bounds the number of threads. The profile does not.
- `stat` can still show names, sizes and times outside `read`. The contents cannot be opened.
- Prefer a static image. A dynamically linked helper also needs its libraries under `read`,
  and an installed profile needs them installed with it.
- `confine` does not combine with `terminal: true` or `LaunchExec`. An inline `Exec=` value
  and `Exec=host` cannot be confined.

[Fields and accepted values](../../../docs/spec/exec.md#exec-2-launch-profiles-and-narrowing).

### Terminal launches

A terminal launch returns an input half and a combined stdout/stderr half.
Read output while waiting for the child, especially on macOS where the last
slave close can wait for output to drain. The terminal initially echoes input
and accepts canonical lines. Send the terminal EOF character at the start of
a line to end input. Closing both halves hangs up the terminal.
`std.process.resize(mut proc, size)` changes its dimensions in cells.

A refusal returns `GrantDenied(program)` with the requested profile name. This
covers denied arguments, environment and cwd as well as an unknown program.
Other spawn errors return `Failed(error)` with the provider's `ExecError`.
A missing entry approval stops the run before `main` and names the required
grant. [Startup refusals](../../../docs/spec/exec.md#exec-1-an-exec-grant-confers-what-its-programs-can-do-and-hirsel-does-not-confine-them).

## Waiting and cleanup

`std.process.wait(mut proc, until)` returns `Exited(code)` or
`Signalled(number)` once the supervisor observes the direct child's exit. A nonzero code is a
successful wait. A timeout or cancellation leaves the handle with the caller.
`std.process.kill(mut proc)` requests SIGKILL for the original group, including
after a successful wait. It returns any error from the explicit signal request.

The linear `Proc` owns the original launch group. Dropping it requests group
SIGKILL, even after a successful wait, and transfers reaping to the supervisor. Drop returns without waiting,
and orderly run exit waits for cleanup. The pipe halves have independent
lifetimes. [Child ownership](../../../docs/spec/exec.md#exec-6-releasing-a-proc-kills-its-childs-process-group).

## Observing the CLI's stop signal

`host.stopped(p: Process) waits` returns once the current process has received
its first SIGTERM or SIGINT. If the signal arrived before the call, the call
returns with that same stop. The wait observes task cancellation. Pass the
`Process` capability through `main` to handle a stop.

A second SIGTERM or SIGINT terminates the live process immediately. The stop's
delivery passes [the replay point](../../../docs/spec/capabilities.md#cap-8-the-replay-point).

[API overview](../API.md). [Core provider signatures](../../core/host.hirsel).
