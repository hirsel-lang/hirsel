---------------------- MODULE TraceStoreSecondStart ----------------------
EXTENDS StoreSecondStart, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* Row one is already in the parked base. Frames one and two write
\* rows two and three on either side of the same-stream takeover.
Mask(frames) == 1 + 2 * Bit(1 \in frames) + 4 * Bit(2 \in frames)
Ack(i) ==
    /\ RegGet /\ Rows[i].kind = "ack" /\ Rows[i].epoch = head.ep
    /\ Rows[i].mask = Mask(acked') /\ Rows[i].mask = Mask(shown'[head.ep])

Observed ==
    CASE step = 1 -> Commit(1)
      [] step = 2 -> Batch(1)
      [] step = 3 -> Land(1)
      [] step = 4 -> Ack(1)
      [] step = 5 -> CGet
      [] step = 6 -> CHold
      [] step = 7 -> CScan
      [] step = 8 -> CHead /\ Rows[2].kind = "claim" /\ Rows[2].epoch = head'.ep
                     /\ Rows[2].sealed = Cardinality(head'.sealed)
                     /\ Rows[2].prior = head.ep /\ Rows[2].same = 1
                     /\ Rows[2].mask = Mask(shown'[head'.ep])
                     /\ Rows[2].mask = Mask(SealedFrames')
      [] step = 9 -> Commit(2)
      [] step = 10 -> Batch(2)
      [] step = 11 -> Land(2)
      [] step = 12 -> Ack(3)
      [] step = 13 -> Cut /\ Rows[4].kind = "recover" /\ Rows[4].mask = Mask(Durable')

TraceNext == step <= 13 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 4 /\ IF step <= 13 THEN ENABLED TraceNext
                              ELSE ~NoBothServed /\ acked = head.hist /\ head.sealed = {}
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
