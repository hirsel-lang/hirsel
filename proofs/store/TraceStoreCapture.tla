---------------------- MODULE TraceStoreCapture ----------------------
EXTENDS StoreCapture, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* The fixture's empty table is the base. Each later row is one
\* acknowledged frame. The copy must stop at the captured segment end.
Observed ==
    CASE step \in {1, 4} -> Write
      [] step \in {2, 5} -> Ack
      [] step = 3 -> Begin /\ Rows[1].kind = "begin"
                     /\ Rows[1].head = Cardinality(job'.h)
                     /\ Rows[1].leased = Bit(lease' # {})
      [] step = 6 -> Cut(FALSE) /\ Rows[2].kind = "cut"
                     /\ Rows[2].head = Cardinality(state')
                     /\ Rows[2].leased = Bit(<<"j", job.term>> \in lease')
      [] step = 7 -> CopyFile(<<"x", 0>>)
      [] step \in {8, 10} -> SyncImage
      [] step = 9 -> CopyFile(<<"j", job.term>>)
      [] step = 11 -> Stamp /\ Rows[3].kind = "stamp"
                      /\ Rows[3].head = Cardinality(job'.h)
                      /\ Rows[3].image = Cardinality(img' \cap (1..MaxFrame))
                      /\ Rows[3].leased = Bit(lease' # {})
                      /\ Rows[3].first = Bit(1 \in img')
                      /\ Rows[3].later = Bit(2 \in img')

TraceNext == step <= 11 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 11 THEN ENABLED TraceNext
                              ELSE stamp /\ IndexCopied /\ job.h # state
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
