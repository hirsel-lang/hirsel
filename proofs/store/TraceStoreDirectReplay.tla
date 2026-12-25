--------------------- MODULE TraceStoreDirectReplay ---------------------
EXTENDS StoreDirectReplay, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step

\* The fixture seals the second op at the first replay's page stamp.
\* Rename that collision to stamp 2. A withheld pack cannot move the cursor.
Observed ==
    CASE step = 1 -> Write(0)
      [] step = 2 -> Replay(1) /\ 2 \in pages' /\ Rows[1].kind = "prefix"
                     /\ Rows[1].version = at'
      [] step = 3 -> Write(2) /\ Rows[2].kind = "withheld" /\ Rows[2].version = at'
      [] step = 4 -> Replay(2) /\ Rows[3].kind = "replay" /\ Rows[3].version = at'
                     /\ Rows[3].alias = (IF 2 \in pages' THEN 1 ELSE 0)

TraceNext == step <= 4 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 4 THEN ENABLED TraceNext
                             ELSE rebased /\ blobs = {2} /\ at = 2
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<state, step>>
=========================================================================
