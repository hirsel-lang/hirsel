# Process

## Starting a child

A native CLI or served Place on Linux or macOS takes an `Exec` parameter in
`main`. The operator approves its launch profiles with
`--grant 'Exec=FILE NAME[,NAME]'` on `hirsel run`, `hirsel test` or
`hirsel deploy`. Each profile names an executable by path and allows specific
argument forms, environment keys and working directories. A Place that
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

Before the first subscription, a program granted Process catches one
SIGINT or SIGTERM on Unix or one console event on Windows. The next one
takes its default action. The first subscription inherits the pending
event. Take a subscription before announcing readiness. Keep it
through cleanup to survive further signals, or drop it before cleanup to
let another Ctrl-C interrupt the cleanup.

```hirsel
fn wait_for_stop(p: Process) -> StopSignal waits {
    let mut stops = host.stops(p)
    host.next_stop(mut stops)
}
```

`host.stops(p: Process) -> Stops waits noalloc` starts listening immediately.
`host.next_stop(mut s: Stops) -> StopSignal waits noalloc` waits for and
removes one signal. The wait observes cancellation. The same subscription
can wait again. Issue and delivery pass [the replay point](../../../docs/spec/capabilities.md#cap-8-the-replay-point).

| StopSignal | Linux and macOS | Windows console |
| --- | --- | --- |
| `Interrupt` | SIGINT | Ctrl-C |
| `Terminate` | SIGTERM | Console close, subject to the OS grace period |
| `HangUp` | SIGHUP | No corresponding event |
| `Quit` | SIGQUIT | Ctrl-Break |

One occurrence of each kind can be pending at once, including between
waits. Repetitions coalesce until read. If several kinds are pending,
the first in the table wins. A second subscription shares the queue.
One wait consumes one occurrence for all subscribers. The last drop
discards pending signals and restores the previous dispositions. Signals
inherited as ignored stay ignored. A Linux launcher that reserves SIGHUP
for Stdin reload delivers it only on Stdin.

A `provide.process()` trigger queues `Interrupt` even before the first
subscription. Calling `process.trigger(mut trigger)` after a read queues
another interrupt. Dropping the trigger alone sends nothing.

### Ending by the received signal

After cleanup a standalone program can call
`host.end_by(take stops, signal) -> Never noalloc`. This consumes the live
subscription. On Linux and macOS it restores the signal's default action,
unblocks it and sends it to the process. A parent using `waitpid` observes
death by that signal. For Quit the runtime first sets the core file size
limit to zero. Closing the process's supervisor connections releases
owned child groups as on ordinary exit.

PID 1, an ignored signal or a signal reserved for reload uses the exit
status 128 plus the signal number. Windows uses this status for every
variant. The statuses are 130 for Interrupt, 143 for Terminate, 129 for
HangUp and 131 for Quit. A virtual subscription raises `Bounds`. A packed
recipe cannot end its host process and refuses the call before launch.

[API overview](../API.md). [Core provider signatures](../../core/host.hirsel).
