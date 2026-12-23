# Exec

[API overview](../API.md). [Operations and contracts](../exec.hirsel).
[Core launch and lifecycle](../../../docs/spec/exec.md).

`run_until(mut p, clock, deadline_ns, grace_ns)` waits for a natural exit until
the absolute monotonic deadline. If the child exits first, it returns the
direct child's status at once with stage `Exited` and `final_sweep: None`.
On timeout it requests group SIGTERM and sets the escalation deadline to
`deadline_ns + grace_ns`, saturating at the maximum u64.

If the leader exits during grace, the function keeps its status and waits
out the remaining grace on the supplied clock before requesting group
SIGKILL. It returns `Terminated` and puts the result of that request in
`final_sweep`. On Darwin a request can return `Other(EPERM)` even for a group
containing only its exited leader. If grace expires before observation, the
function requests group SIGKILL and waits without a deadline for the direct
child. That path returns `Killed` with `final_sweep: Some(Ok(()))` on success.
The stage describes when the leader was observed. Zero or expired grace lets
the KILL request proceed as soon as the task resumes.

Cancellation returns `Aborted` and preserves any signal that already committed.
The caller retains the Proc and its group through every outcome. The
supervisor reaps the direct child after release.

`output` spawns the supplied launch and closes any piped stdin. It drains
stdout and stderr in separate tasks, with an independent capture limit for
each. It returns the direct child's termination, each captured prefix, and whether
each pipe produced bytes past its limit. A discarded stream gives an empty
capture. A limit of zero still drains a piped stream, so a child can finish
writing. A nonzero exit status is a successful collection.

Once `output` observes the leader's status it releases its Proc before joining
the pipe readers. Release requests SIGKILL for the group while the readers drain
bytes already in the pipes. A writer outside the group can keep a pipe open.
The same `Until` applies to the wait and each read. Process, stdout, stderr, and
worker errors identify where collection failed. When collection fails, scope
cleanup closes the pipe halves and releases any remaining `Proc`.
[Child process cleanup](../../../docs/spec/exec.md#exec-6-releasing-a-proc-kills-its-childs-process-group).

Each piped stream reserves a task with its rounded capture limit plus 4096 bytes.
The task allocates scratch after filling the capture. The returned prefixes
keep their storage.

## Two-way exchange

`exchange` sends one input to a child and collects both of its outputs. Writing stdin,
reading stdout and reading stderr happen at the same time, so neither side can block the
other, whatever the order and size of the traffic. Use it when a child reads input or when
an answer cut at a limit is useless. Use `output` when the child needs no input and the
first bytes of a long output are enough.

The call ends when the child has exited and both outputs have ended. It ends early at its
deadline, and as soon as one output passes its cap. The result has:

| Field | Meaning |
|---|---|
| `termination` | The exit code or signal of the direct child. `None`: a kill was requested, but the exit was not seen within 5 seconds |
| `stop` | What ended the exchange early. `None`: everything ended by itself |
| `written`, `input` | The bytes stdin took, and whether that was all of them. `Refused`: the child closed its stdin first, which is not an error |
| `stdout`, `stderr` | The bytes read, at most the cap, and `Eof` when that is the whole output |

An early stop keeps what was read and written until then. The answer is whole when `stop`
is `None` and both outputs ended `Eof`; `termination` then says whether the child succeeded.

## Worker sessions

`open` starts a worker that stays alive and answers one request at a time. Every frame, in
both directions, is a u32 big-endian length and that many bytes. `request` sends one frame
and reads its reply. `finish` closes the worker's stdin, waits for it to exit, and reports
its termination, its first stderr bytes and the error that ended the session, if any.

- The deadline given to `open` covers the whole session, also while no request is active.
  A request's own deadline can only be earlier.
- Every error ends the session and kills the worker. Later requests are `Closed`.
- A reply's length is checked against `reply_max` before memory for it is reserved.
- Bytes already waiting when a request starts, or read past the end of a reply, are
  `Unexpected` and not returned as a reply.
- Stderr past its limit is dropped and the worker goes on. In `exchange` it stops the
  child, because there it is part of the single answer.
- A session stays in the task that opened it. Open one session for each task.

Requests are not matched to replies by content. A worker that is not trusted should repeat
an id from the request in its reply, because a reply written early can arrive just as the
next request is sent.

## Stopping a child

An early stop, a dropped session and a cancelled task all send SIGKILL to the child's
process group and then wait up to 5 seconds for the child to exit, so dropping a session can
take that long. The child has exited when the call returns; the runtime then reaps it. Only
the direct child is waited for. A process that has left the group can survive.

An `Exec` grant alone does not confine the program that it starts. The program can reach
whatever its user and its host allow.

## Freshly compiled packages

`build_program(e, dir, package, grants, arguments, until)` uses the pinned
`hirsel` profile to compile a package and returns a single-use `BuiltProgram`.
Inspect the image SHA-256 with `built_digest` and the explicit grant list with
`built_grants`. Drop the handle to cancel or call `run_program(take program, until)`
to approve it. Read the resulting stdout pipe to EOF and wait on the compiler
process for the forwarded child status. See [the profile and approval protocol](../../../docs/spec/exec.md#exec-9-running-a-freshly-compiled-program).
