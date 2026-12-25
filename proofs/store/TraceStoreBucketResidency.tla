------------------- MODULE TraceStoreBucketResidency -------------------
EXTENDS StoreBucketResidency, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
Bit(b) == IF b THEN 1 ELSE 0

\* Rename the two observed Cold roots by order of publication. A pin
\* and a recovered pin must name precisely the first pack and stamp.
SameRoot(row, ref) ==
    /\ row.pack = Rows[1].pack /\ row.stamp = Rows[1].stamp
    /\ ref = captured.ref /\ ref.k = "C"

Observed ==
    CASE step = 1 -> Rows[1].kind = "tiered" /\ Rows[1].stamp > 0 /\ Rows[1].pack > 0
                     /\ gen'.hres = "T" /\ gen'.hrefs[1].k = "C"
                     /\ Rows[1].listed = Bit(gen'.hrefs[1].p \in gen'.listed)
      [] step = 5 -> Rows[2].kind = "pin" /\ gen.pin.on
                     /\ gen.pin.refs[1] = captured'.ref
                     /\ Rows[2].pack = Rows[1].pack /\ Rows[2].stamp = Rows[1].stamp
      [] step = 7 -> Rows[3].kind = "memory" /\ Rows[3].memory = Bit(gen.hres = "M")
                     /\ Rows[3].pack = Rows[2].pack
                     /\ Rows[3].retained = Bit(B!Live(seen', captured.id))
                     /\ Rows[3].readable = Bit(B!ColdResult(B!Live(seen', captured.id), TRUE) = "Value")
      [] step = 9 -> Rows[4].kind = "drain" /\ Rows[4].listed = Bit(captured.ref.p \in gen.listed)
                     /\ Rows[4].retained = Bit(B!Live(seen', captured.id))
      [] step = 10 -> Rows[4].reclaimed = Bit(B!ColdResult(B!Live(seen, captured.id), TRUE) = "Reclaimed")
      [] step = 11 -> Rows[5].kind = "recover" /\ gen'.pin.on /\ SameRoot(Rows[5], gen'.pin.refs[1])
      [] step = 12 -> Rows[6].kind = "unpin" /\ Rows[6].pinned = Bit(gen'.pin.on)
                      /\ Rows[6].listed = Bit(captured.ref.p \in gen'.listed)
      [] step = 13 -> Rows[7].kind = "tiered" /\ gen'.hres = "T" /\ gen'.hrefs[1].k = "C"
                      /\ (Rows[7].stamp > Rows[1].stamp) = (gen'.hrefs[1].s > captured.ref.s)
                      /\ (Rows[7].pack # Rows[1].pack) = (gen'.hrefs[1].p # captured.ref.p)
                      /\ Rows[7].listed = Bit(gen'.hrefs[1].p \in gen'.listed)
      [] OTHER -> TRUE

TraceNext == step <= 13 /\ CycleNext /\ Observed
TraceOK == Len(Rows) = 7 /\ IF step <= 13 THEN ENABLED TraceNext ELSE ~NoResidencyCycle
TraceSpec == CycleInit /\ [][TraceNext]_allVars
========================================================================
