---------------------- MODULE TraceStoreErase ----------------------
EXTENDS StoreErase, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* Follow one retired MANIFEST and one listed pack through the drain.
\* A second create of the same receipt lands after the final listing.
Observed ==
    CASE step = 1 -> Designate
      [] step \in {2, 7} -> Head(1)
      [] step = 3 -> Check(1) /\ Rows[1].kind = "early"
                     /\ Rows[1].window = Bit(run'[1].pc = "idle")
      [] step \in {4, 17} -> JHead
      [] step = 5 -> JReceipt /\ Rows[1].blocked = Bit(jan' = JIdle)
                     /\ Rows[1].gate = Bit(gate') /\ Rows[1].receipt = Bit(Rcpt \in names')
      [] step = 6 -> EndWindow
      [] step = 8 -> Check(1)
      [] step = 9 -> Gate(1) /\ Rows[2].kind = "finish" /\ Rows[2].gate = Bit(gate')
      [] step \in 10..13 -> Page(1, "drain", {Rcpt}, "receipt")
      [] step = 14 -> Receipt(1) /\ Rows[2].receipt = Bit(Rcpt \in names')
      [] step = 15 -> Page(1, "last", {}, "idle") /\ Rows[2].done = Bit(done')
                      /\ Rows[2].man = Bit(Man \in names') /\ Rows[2].pack = Bit(Pack \in names')
      [] step = 16 -> Land(Rcpt) /\ Rows[3].kind = "sweep" /\ Rows[3].late = Bit(Rcpt \in names')
      [] step = 18 -> JReceipt
      [] step = 19 -> JPage /\ Rows[3].swept = Bit(names' # names)
      [] step = 20 -> JPage /\ Rows[3].receipt = Bit(Rcpt \in names')

TraceNext == step <= 20 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 20 THEN ENABLED TraceNext
                              ELSE done /\ gate /\ jan = JIdle /\ names = {} /\ Rcpt \in again
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
