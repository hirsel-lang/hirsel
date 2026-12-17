------------------------------ MODULE TraceFleet ------------------------------
EXTENDS Naturals, Sequences, Json, IOUtils

\* Capture bounds come from the scenario, independently of the observed file.
CONSTANTS TraceLength, TraceSeed
VARIABLE matched

TraceLog == ndJsonDeserialize(IOEnv.TRACE_FILE)
Row == TraceLog[matched + 1]
Tagged(kind, payload) == [tag |-> kind, value |-> payload]

\* Fixture-prefixed tags are stand-ins for unbound observer boundaries.
Observed(kind, payload, actions) ==
    /\ Row.event.tag = kind
    /\ Row.event = Tagged(kind, payload)
    /\ Row.actions = actions

Consume ==
    /\ matched < TraceLength /\ matched < Len(TraceLog)
    /\ DOMAIN Row = {"seed", "index", "event", "actions", "state"}
    /\ Row.seed = TraceSeed /\ Row.index = matched
    /\ matched' = matched + 1

TraceUnfinished == ~(matched > 0 /\ matched = TraceLength /\ matched = Len(TraceLog))
=============================================================================
