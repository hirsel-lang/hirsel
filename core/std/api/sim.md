# Simulation loops

[API overview](../API.md). [Operations and contracts](../sim.hirsel).

`run_until(clock, deadline, step)` reads the clock before each call and passes
the current monotonic time to `step`. It returns when the clock reaches or
passes the absolute deadline. An already expired deadline runs zero steps.
The step may wait. It controls event processing and the time it spends inside
each call.
