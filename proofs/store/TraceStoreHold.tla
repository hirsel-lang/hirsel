---------------------- MODULE TraceStoreHold ----------------------
EXTENDS StoreHold, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* Member 2 is the shared payload. Export A reads it before A's
\* private root, after both holds have been released by the writer.
Retained(i) ==
    /\ Answer /\ Rows[i].kind = "retain"
    /\ Rows[i].number = cut.n /\ Rows[i].refs = mem'.refs[2]

Observed ==
    CASE step = 1 -> Retain("a")
      [] step = 2 -> Retained(1)
      [] step = 3 -> Retain("b")
      [] step = 4 -> Retained(2)
      [] step = 5 -> Acquire(1)
      [] step = 6 -> Release(1)
      [] step = 7 -> Answer /\ Rows[3].kind = "release"
                     /\ Rows[3].gone = Bit(1 \notin Live(mem'))
                     /\ Rows[3].live = Bit(2 \in Live(mem'))
                     /\ Rows[3].refs = mem'.refs[2]
      [] step = 8 -> Release(2)
      [] step = 9 -> Answer /\ Rows[4].kind = "finish" /\ Rows[4].version = mem'.ver
      [] step = 10 -> Read(2)
      [] step = 11 -> Read(1) /\ Rows[4].complete = Bit(exp'.st = "done")

TraceNext == step <= 11 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 4 /\ IF step <= 11 THEN ENABLED TraceNext
                              ELSE ~NoReleaseUnderExport /\ Live(mem) = {}
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
