------------------------- MODULE TraceStorePurge -------------------------
EXTENDS StorePurge, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE i

\* One pack, one pinned value. Rewrite the index as a single file on
\* each cut. A pass observes both the answer and the bytes left on disk.
Advance ==
    CASE pc = "copy" -> Copy /\ Cardinality(cut'.ixs) = 1
      [] pc = "sync" -> Sync
      [] pc = "publish" -> Publish
      [] pc = "mirror" -> Mirror
      [] pc = "unlink" -> IF Extra = {} THEN Done ELSE \E f \in Extra : Unlink(f)
      [] used = 0 -> Put
      [] (i = 1 /\ pin = {}) \/ (i = 2 /\ pin # {}) -> PinCut
      [] main # {} -> Delete(1)
      [] OTHER -> PurgeStart

TraceNext ==
    /\ i <= 2
    /\ IF pc = "idle" /\ pass
       THEN /\ PurgeNext /\ Rows[i].kind = "purge" /\ Rows[i].cert = cert'
            /\ Rows[i].present = (IF 1 \in Puts(names') THEN 1 ELSE 0)
            /\ i' = i + 1
       ELSE Advance /\ UNCHANGED i

TraceOK == Len(Rows) = 2 /\ IF i <= 2 THEN ENABLED TraceNext
                             ELSE cert = "verified" /\ Puts(names) = {}
TraceSpec == (Init /\ i = 1) /\ [][TraceNext]_<<vars, i>>
=========================================================================
