----------------------- MODULE TraceStoreHorizon -----------------------
EXTENDS StoreHorizon, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step

\* Day 1 is the policy decision. The old MANIFEST is offered under both
\* a normal label and LiveRangeEntry. Either admission loses the same key.
Reclaim ==
    /\ Cut("A", TRUE, 0)
    /\ Rows[1].kind = "cut" /\ Rows[1].revision = head'.rev
    /\ Rows[1].deleted = Cardinality({p \in pending' : p.o = <<"b", 1>>})
    /\ Rows[1].skipped = (IF 1 \in head'.ret THEN 2 ELSE 0)
    /\ Rows[1].present = (IF 1 \in head'.ret THEN 1 ELSE 0)

Observed ==
    CASE step = 1 -> Decide
      [] step = 2 -> Reclaim
      [] step \in {3, 8, 10} -> Tick
      [] step = 4 -> Sign
      [] step = 5 -> Observe
      [] step = 6 -> WriteReceipt /\ Rows[2].kind = "receipt"
                      /\ Rows[2].signed = signed.at /\ Rows[2].days = signed.days
      [] step = 7 -> TerminalCAS("none", "p")
      [] step = 9 -> Pin /\ pin' = now /\ Rows[3].pin = pin'
      [] step = 11 -> Tick /\ Rows[3].kind = "early" /\ ~ENABLED Designate(pin)
                       /\ Rows[3].until = End(pin) /\ now < End(pin)
      [] step = 12 -> Rows[4].kind = "backdated" /\ Rows[4].retired < signed.at
                       /\ Rows[4].refused = (IF ENABLED Designate(Rows[4].retired) THEN 0 ELSE 1)
                       /\ Designate(pin)
      [] step = 13 -> Sweep /\ Rows[5].kind = "sweep"
                       /\ Rows[5].erased = (IF erasedAt' = now THEN 1 ELSE 0)
                       /\ Rows[5].present = (IF gone'[1] = 0 THEN 1 ELSE 0)

TraceNext == step <= 13 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 5 /\ IF step <= 13 THEN ENABLED TraceNext
                              ELSE hadReceipt /\ erasedAt = End(pin) /\ gone[1] = erasedAt
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
========================================================================
