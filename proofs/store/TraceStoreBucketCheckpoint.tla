---------------------- MODULE TraceStoreBucketCheckpoint ----------------------
EXTENDS StoreBucketCheckpoint, Naturals, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* Use the full checkpoint identity. Digests travel as decimal strings.
Ref(i) == Id(Rows[i].pos, Rows[i].epoch, Rows[i].digest)
\* Project MARK onto checkpoints from the schema cut onward.
Base == Head(Ref(1), {})
Init == authority = Base /\ seen = Base
vars == <<authority, seen>>
OrderedMark == \A c \in authority.mark : c.pos < authority.tip.pos

ObservationOrder == seen.tip.pos <= authority.tip.pos

\* The helper has no standalone Spec. Its normal matrix cell explores
\* two cuts, racing digests and lagging observations without trace input.
Origin == Head(Id(1, 1, 1), {})
Advance ==
    /\ authority.tip.pos < 3
    /\ \E d \in {2, 3} :
         CAS(seen, Id(seen.tip.pos + 1, 1, d), {seen.tip})
    /\ UNCHANGED <<seen, step>>
Poll == Observe /\ UNCHANGED <<authority, step>>
Spec == (authority = Origin /\ seen = Origin /\ step = 1)
        /\ [][Advance \/ Poll]_<<vars, step>>

Publish(i) ==
    /\ Rows[i].kind = "cut" /\ Ref(i).pos > seen.tip.pos
    /\ Ref(i).epoch = seen.tip.epoch /\ Ref(i).digest # seen.tip.digest
    /\ CAS(seen, Ref(i), {seen.tip}) /\ UNCHANGED seen
ReadBack(i) ==
    /\ Observe /\ UNCHANGED authority
    /\ Rows[i].retained = Bit(Live(seen', Ref(i-1)))
    /\ \E c \in seen'.mark : Rows[i].floor = c.pos

Observed ==
    CASE step = 1 -> Rows[1].kind = "base" /\ Publish(2)
      [] step = 2 -> ReadBack(2)
      [] step = 3 -> Publish(3)
      [] step = 4 -> ReadBack(3) /\ Rows[3].expired = Bit(~Live(seen', Ref(1)))

TraceNext == step <= 4 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 4 THEN ENABLED TraceNext
                              ELSE seen = authority /\ ~Live(seen, Ref(1))
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
