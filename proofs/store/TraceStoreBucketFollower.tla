---------------------- MODULE TraceStoreBucketFollower ----------------------
EXTENDS StoreBucketFollower, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* A successful publication creates the private pack, locator, manifest
\* and checkpoint in order. Disallow the idempotent Create branches.
NewObject(c) == Create(c) /\ Cardinality(objects') = Cardinality(objects) + 1

Observed ==
    CASE step = 1 -> Begin /\ reader'.owner = "follower"
      [] step = 2 -> Bind /\ Rows[1].kind = "bind" /\ Rows[1].pack > 0
                     /\ reader'.cap.root = Private(First)
      [] step = 3 -> Warm /\ Rows[1].warm = Bit(reader'.warm)
      [] step \in 4..7 -> NewObject(Left)
      [] step = 8 -> Issue
      [] step = 9 -> Apply(Left)
      [] step = 10 -> Resolve /\ flight'.reply = "advanced"
      [] step = 11 -> ObserveHead /\ Rows[2].kind = "observe"
                      /\ Rows[2].memory = Bit(Class(seen'.tip) = "M")
                      /\ Rows[2].retained = Bit(Live(seen', reader.cap.id))
                      /\ Rows[2].readable = Bit(ColdResult(Alive(seen'), reader.warm) = "Value")
      [] step \in 12..15 -> NewObject(Child(Left))
      [] step = 16 -> Apply(Child(Left))
      [] step = 17 -> ObserveHead /\ Rows[3].kind = "expire"
                      /\ (Rows[3].pack # Rows[1].pack) = (Demand(seen'.tip) # reader.cap.root)
                      /\ Rows[3].retained = Bit(Live(seen', reader.cap.id))
      [] step = 18 -> Fetch /\ Rows[3].held = Bit(lease /\ ~Missing)
      [] step = 19 -> Finish /\ Rows[3].reclaimed = Bit(reader'.phase = "Reclaimed")

TraceNext == step <= 19 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 19 THEN ENABLED TraceNext
                              ELSE reader.phase = "Reclaimed" /\ reader.warm /\ ~Missing
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
