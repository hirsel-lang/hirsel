---------------------- MODULE TraceStoreDirectPack ----------------------
EXTENDS StoreDirectPack, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* The pack reserved after the fixture's base is model pack two.
\* Compare the recovered frontier relative to that exact pack.
Readable == Bit(value \in Listed \cup history[Q].packs /\ Pack(value) \in source)
Observed ==
    CASE step = 1 -> Reserve /\ Rows[1].pack > 0
      [] step = 2 -> Seal /\ Rows[1].sealed = Bit(Pack(pendingPack) \in source')
      [] step = 3 -> Commit /\ Rows[1].kind = "commit"
                     /\ Rows[1].listed = Bit(value' \in Listed')
                     /\ Pack(value') \in Journal'
      [] step = 4 -> Reopen /\ Rows[2].kind = "reopen" /\ seen' = "reopened"
                     /\ Rows[2].next - Rows[1].pack = next' - value'
                     /\ Rows[2].present = Bit(Pack(value') \in source')
                     /\ Rows[2].readable = Readable'
      [] step = 5 -> CutBegin(0)
      [] step = 6 -> CutInstall /\ Rows[3].kind = "install"
                     /\ Rows[3].readable = Readable'
                     /\ Rows[3].adopted = Bit(value' \in Listed')

TraceNext == step <= 6 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 6 THEN ENABLED TraceNext
                              ELSE seen = "adopt" /\ Journal = {} /\ value \in Listed
TraceSpec == (Start /\ step = 1) /\ [][TraceNext]_<<allVars, step>>
=============================================================================
