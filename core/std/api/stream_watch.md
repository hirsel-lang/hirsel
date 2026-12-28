# Stream monitors

`spawn_monitor` reports read failure, premature EOF, or excess pipelined input. After a complete request, clean EOF ends only the reader. Response writes and the stream lease continue.
`spawn_alarm` wakes the stream owner for promotion deadlines and heartbeats.
The owner cancels and joins both tasks when the stream ends.

A release guard sends its opaque key to a Place-owned reader. A full or closed
queue, a denial, or a reply timeout of 100 ms denies the write. `guard_first_key`
copies the first watched key for cross-Unit watch proxying. `both` combines
two single-key guards, which share one desk, and requires both readers to answer live. Guarded streams
check before releasing data. An unguarded or guarded expiry uses a single
wall-clock alarm.

`guard_alarm` watches a transport while it is idle. It puts each key on the desk
given to `release_guard`, checks it once, and then waits without a timer.
`run_desk` holds the resting keys. On `Sweep` it asks about each of them, one probe
at a time, ends the transports whose keys are not live, and answers. The owner of
the desk sends `Sweep` after the authority's state moved, and `Closing` when it will
send no more: the desk then asks each 100 ms until it is cancelled. A guard without
a desk asks each 100 ms. A blocked guarded write checks again when its
100 ms wait ends or the socket accepts a partial write.
