----------------------- MODULE TraceRunnerWindow -----------------------
EXTENDS RunnerWindow, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step

\* A unit here is a 16 KiB DATA frame. Observe the actual WINDOW_UPDATE
\* payloads, including the absence of both grants below the threshold.
Unit == 16384
Observed ==
    CASE step = 1 -> Open(1)
      [] step \in {2, 4, 7} -> Take
      [] step \in {3, 6} -> Send(1)
      [] step = 5 -> Read(1) /\ Rows[1].kind = "read"
                     /\ Rows[1].received = Unit * sent'[1]
                     /\ Rows[1].stream = 0 /\ Rows[1].connection = 0
                     /\ ~ConnDue' /\ oweStr'[1] < T \div 2
      [] step = 8 -> Read(1) /\ Rows[2].kind = "read"
                     /\ Rows[2].received = Unit * sent'[1]
      [] step = 9 -> GrantStream(1) /\ Rows[2].stream = Unit * down'[1].n
      [] step = 10 -> GrantConn /\ Rows[2].connection = Unit * down'[2].n

TraceNext == step <= 10 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 2 /\ IF step <= 10 THEN ENABLED TraceNext
                             ELSE rConn = W /\ rStr[1] = T /\ held[1] = 0
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
========================================================================
