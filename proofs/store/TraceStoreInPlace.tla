------------------------ MODULE TraceStoreInPlace ------------------------
EXTENDS StoreInPlace, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step

\* Values start at 100. Dirty image bytes above the one row charge
\* witness a copied path. The first seal holds both levels across edit 2.
AppliedRow(row, kind) ==
    /\ row.kind = kind /\ row.version = Applied'
    /\ row.value = 100 + pages'[pages'[head'].kids[1]].val
    /\ row.copied = (IF pages'[head'].kids[1] = pages[head].kids[1] THEN 0 ELSE 1)

Observed ==
    CASE step \in {1, 4} -> Stage(1)
      [] step = 2 -> InPlaceEdit /\ AppliedRow(Rows[1], "seal")
      [] step = 3 -> Seal /\ Cardinality(snaps') = 1
      [] step = 5 -> ApplyCopy /\ AppliedRow(Rows[2], "cow")
      [] step = 6 -> Seal /\ snaps' = snaps
                      /\ \E s \in snaps' : Rows[2].held = 100 + pages'[pages'[s.root].kids[1]].val

TraceNext == step <= 6 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 2 /\ IF step <= 6 THEN ENABLED TraceNext
                             ELSE Applied = 2 /\ due = 0 /\ SnapshotStable
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
==========================================================================
