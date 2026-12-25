---------------------- MODULE TraceStoreJanitor ----------------------
EXTENDS StoreJanitor, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* The attached open and first two commits occupy batches 1..3.
\* After settlement the next commit triggers the index checkpoint.
Observed ==
    CASE step = 1 -> Attach /\ Rows[1].kind = "live" /\ Rows[1].from = live'
      [] step \in {2, 3, 7} -> Batch(TRUE)
      [] step = 4 -> Batch(TRUE) /\ Rows[1].low = low'
                     /\ Rows[1].held = Bit(2 \in rows' /\ low' <= 2)
      [] step = 5 -> Settle /\ Rows[2].kind = "settle" /\ Rows[2].from = live'
                     /\ Rows[2].sealed = Cardinality(sealed')
      [] step = 6 -> Report
      [] step = 8 -> RaiseLow /\ Rows[3].kind = "retire"
                     /\ Rows[3].low = low'
                     /\ Rows[3].removed = Cardinality({b \in rows' : b < low'})
                     /\ Rows[3].current = Bit(4 \in rows' /\ low' <= 4)

TraceNext == step <= 8 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 8 THEN ENABLED TraceNext
                              ELSE low = live /\ low = seq - 1
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
