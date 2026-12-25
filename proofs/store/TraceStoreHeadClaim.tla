----------------------- MODULE TraceStoreHeadClaim -----------------------
EXTENDS StoreHeadClaim, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step

\* The observed entry sequence counts the genesis base and one CLAIM
\* per successful open. Read the authority independently of both writers.
Opened(p, kind) ==
    /\ Applied(p) /\ pc'[p] = "serve" /\ Rows[p].kind = kind
    /\ Rows[p].epoch = head'.ep /\ Rows[p].progress = Len(head'.log)
    /\ Pair(my'[p]) = Pair(head')

Observed ==
    CASE step = 1 -> Start(1)
      [] step \in {2, 4} -> Land(put[1])
      [] step = 3 -> Applied(1)
      [] step = 5 -> Opened(1, "genesis")
      [] step = 6 -> Start(2)
      [] step = 7 -> FinalGet(2)
      [] step \in {8, 10} -> Land(put[2])
      [] step = 9 -> Applied(2)
      [] step = 11 -> Opened(2, "claim")
                       /\ Rows[2].changed = (IF head'.h # my[1].h THEN 1 ELSE 0)
      [] step = 12 -> FreshRead(1) /\ Rows[3].kind = "fresh"
                       /\ Rows[3].fenced = (IF out'[1] = "Fenced" THEN my[1].ep ELSE 0)

TraceNext == step <= 12 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 12 THEN ENABLED TraceNext
                              ELSE out[1] = "Fenced" /\ head.ep = 2 /\ kept
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
==========================================================================
