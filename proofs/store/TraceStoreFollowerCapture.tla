---------------------- MODULE TraceStoreFollowerCapture ----------------------
EXTENDS StoreFollowerCapture, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* The observed generation at capture is generation one. Project the
\* inventory onto the old row's pack, which survives the writer's cut.
Observed ==
    CASE step = 1 -> CapRead
      [] step = 2 -> CapSync /\ cp' = "synced"
      [] step = 3 -> CapConfirm /\ Rows[1].kind = "capture" /\ Rows[1].generation > 0
      [] step \in {4, 9} -> Begin(1)
      [] step \in {5, 10} -> Stage
      [] step = 6 -> Witness /\ Rows[1].value = Bit(out' = "value")
      [] step = 7 -> Cut(TRUE)
      [] step = 8 -> WriterSync /\ Rows[2].kind = "cut"
                     /\ Rows[2].generation - Rows[1].generation = durable'.gen - cap.gen
                     /\ Rows[2].present = Bit(1 \in files')
      [] step = 11 -> Witness /\ hit
      [] step = 12 -> WitSync /\ rd' = "witsynced"
      [] step = 13 -> WitConfirm /\ Rows[3].kind = "witness"
                      /\ Rows[3].floor = (IF out' = "reclaimed" THEN outG' ELSE 0)

TraceNext == step <= 13 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 13 THEN ENABLED TraceNext
                              ELSE out = "reclaimed" /\ floor = outG /\ hit
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
