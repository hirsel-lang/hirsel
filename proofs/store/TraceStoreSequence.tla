---------------------- MODULE TraceStoreSequence ----------------------
EXTENDS StoreSequence, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* Init includes the first issue. The conversion changes the row
\* collection while preserving the original counter and its high water.
Observed ==
    CASE step = 1 -> Write(Mine) /\ Rows[1].kind = "issue"
                     /\ Rows[1].key \in live /\ Rows[1].cell = issued[Mine]
                     /\ Rows[2].kind = "issue" /\ Rows[2].key = issued[Mine]
                     /\ Rows[2].cell = issued'[Mine]
      [] step = 2 -> Erase /\ Rows[3].kind = "erase"
                     /\ Rows[3].removed = Bit(Rows[2].key \in live \ live')
                     /\ Rows[3].cell = disk'.cells[Mine]
      [] step = 3 -> Build
      [] step = 4 -> Fence
      [] step = 5 -> Publish /\ Rows[4].kind = "publish"
                     /\ Rows[4].changed = Bit(disk'.id # head.id)
                     /\ Rows[4].owner = Bit(disk'.owner = head.owner)
      [] step = 6 -> Recover(TRUE) /\ Rows[5].kind = "recover"
                     /\ Rows[5].cell = head'.cells[Mine]
                     /\ Rows[5].first = Bit(0 \in head'.rows)
                     /\ Rows[5].last = Bit(1 \in head'.rows)
      [] step = 7 -> OldHandle /\ Rows[6].kind = "old" /\ Rows[6].stale = Bit(stale')
                     /\ Rows[6].cell = disk'.cells[Mine]

TraceNext == step <= 7 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 6 /\ IF step <= 7 THEN ENABLED TraceNext
                              ELSE recovered /\ stale /\ head.rows = {0} /\ head.cells[Mine] = 2
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
