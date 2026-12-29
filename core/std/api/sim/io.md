# Simulation streams and process stop

Use `start_capture` or `start_capture_stderr` for synchronous writers. Each
returns a virtual stream and starts its collector task before the first write.
Join the task after all writers have finished to get the committed bytes in
order. Collection ends at run quiescence. Writes withdrawn before reply add
no bytes.

Dropping the stream does not end its collector. Joining the collector waits for
run quiescence and ends it before the served ports that no task waits to join,
so a simulated disk from `sim.fs.mount` stays open. Finish the writes of other
tasks before the join: later ones find the stream closed. To stop reading a
stream earlier, serve its port from a task that returns on a message or a known
count of writes.

Use `capture` or `capture_stderr` with `collect` only when the test controls
when service begins, for example to withhold write replies until another task
reaches a checkpoint. A synchronous write before the collector can run
deadlocks: the write waits for `collect` to reply, so that writer cannot also
be the task that starts collection after the write.

`stop_at` starts a task with a virtual clock deadline. At that deadline the
task triggers the process's sticky stop event, as either SIGTERM or SIGINT
does for a host process.
