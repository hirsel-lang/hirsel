---------------------- MODULE TraceStoreStreamPark ----------------------
EXTENDS StoreStreamPark, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* The two data commits are frame 1 before park and frame 2 after
\* admission. A new claimant reads the durable state after close.
Mask(fs) == Bit(1 \in fs) + 2 * Bit(2 \in fs)
Ack(i) ==
    /\ SvcGet /\ Rows[i].kind = "ack" /\ Rows[i].epoch = pEp'
    /\ Rows[i].mask = Mask(acked') /\ Rows[i].mask = Mask(pState')

Observed ==
    CASE step \in {1, 9} -> Commit
      [] step \in {2, 10} -> Batch
      [] step = 3 -> Land(1)
      [] step = 4 -> Ack(1)
      [] step = 5 -> Park /\ Rows[2].kind = "park" /\ Rows[2].epoch = pk'.ep
                     /\ Rows[2].inc = pk'.inc /\ Rows[2].sealed = Cardinality(head'.sealed)
      [] step = 6 -> WakeLease
      [] step = 7 -> WakeHead
      [] step = 8 -> WakeAdmit /\ Rows[3].kind = "wake"
                     /\ Rows[3].same = Bit(pEp' = pk.ep /\ head'.tag = pk.tag)
                     /\ Rows[3].mask = Mask(pState')
      [] step = 11 -> Land(2)
      [] step = 12 -> Ack(4)
      [] step = 13 -> Close /\ Rows[5].kind = "close"
                      /\ Rows[5].attached = Bit(head'.live # 0)
                      /\ Rows[5].mask = Mask(Durable')

TraceNext == step <= 13 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 5 /\ IF step <= 13 THEN ENABLED TraceNext
                              ELSE ~NoWakeAck /\ px = "gone" /\ Durable = acked
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
