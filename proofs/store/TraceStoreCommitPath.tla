--------------------- MODULE TraceStoreCommitPath ---------------------
EXTENDS StoreCommitPath, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step

\* Acknowledgements are relative to the schema checkpoint. Each commit
\* waits for its own journal position before the next write is issued.
Observed ==
    CASE step \in {1, 7} -> Commit
      [] step \in {2, 8} -> Write
      [] step \in {3, 9} -> Durable
      [] step \in {4, 10} -> WriteEnd
      [] step \in {5, 11} ->
            LET row == Rows[IF step = 5 THEN 1 ELSE 2]
            IN Ack /\ row.kind = "ack" /\ row.version = Len(acked')
      [] step \in {6, 12} -> SyncEnd
      [] step = 13 -> PowerCut
      [] step = 14 -> Select
      [] step = 15 -> ReadJournal
      [] step = 16 -> Sweep
      [] step \in 17..21 -> Create
      [] step = 22 -> Open /\ Rows[3].kind = "reopen"
                       /\ Rows[3].version = Len(head')
                       /\ Rows[3].first = head'[1] + 9 /\ Rows[3].last = head'[2] + 9

TraceNext == step <= 22 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 22 THEN ENABLED TraceNext
                             ELSE mode = "open" /\ crashes = 1 /\ head = <<1, 2>>
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=======================================================================
