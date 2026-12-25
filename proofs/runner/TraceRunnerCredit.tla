----------------------- MODULE TraceRunnerCredit -----------------------
EXTENDS RunnerCredit, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
TraceQueue == <<<<40>>>>
VARIABLE step

Matches(row, kind) ==
    /\ row.kind = kind
    /\ <<row.granted, row.bytes>> = G'[1]
    /\ row.arrived = A'[1][1] /\ row.returned = R'[1][1]
    /\ <<row.held, row.heldBytes>> = Owing(1)'

Observed ==
    CASE step = 1 -> SendWindow(1)
      [] step = 2 -> Arrive(1) /\ Matches(Rows[1], "grant")
      [] step = 3 -> InstallBound(1)
      [] step = 4 -> Deliver(1)
      [] step = 5 -> SendItem(1)
      [] step = 6 -> Arrive(1) /\ Matches(Rows[2], "call")
      [] step = 7 -> SendWindow(1)
      [] step = 8 -> Arrive(1)
      [] step = 9 -> Return(1) /\ Matches(Rows[3], "return")

TraceNext == step <= 9 /\ Observed /\ UNCHANGED writer /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 9 THEN ENABLED TraceNext
                             ELSE R[1] = Item(40) /\ Owing(1) = Zero
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
========================================================================
