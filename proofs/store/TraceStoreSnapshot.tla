----------------------- MODULE TraceStoreSnapshot -----------------------
EXTENDS StoreSnapshot, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step

\* The byte at the key identifies the write. Physical pack numbers are
\* opaque, but the replacement root must move off the captured pack.
Observed ==
    CASE step \in {1, 4} -> Write(1)
      [] step = 2 -> Cut
      [] step = 3 -> Capture(1) /\ Rows[1].kind = "capture"
                     /\ Rows[1].value = snap'[1].root[1].s /\ Rows[1].pack > 0
      [] step = 5 -> Cut /\ Rows[2].kind = "cut" /\ Rows[2].value = head'[1].s
                     /\ Rows[2].pack > 0 /\ Rows[2].pack # Rows[1].pack
      [] step = 6 -> Resolve(1)
      [] step = 7 -> Arrive /\ ev' = "old_read" /\ Rows[3].kind = "read"
                     /\ Rows[3].value = rd.slot.s

TraceNext == step <= 7 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 7 THEN ENABLED TraceNext ELSE ev = "old_read"
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=========================================================================
