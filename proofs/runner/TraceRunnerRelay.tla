------------------------ MODULE TraceRunnerRelay ------------------------
EXTENDS RunnerRelay, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step

\* Two equal attempts occupy two sends but share a single Head position.
Matches(row, kind) ==
    /\ row.kind = kind
    /\ row.owed = Cardinality(owed')
    /\ row.pending = Cardinality(pending')
    /\ row.positions = Cardinality(pending' \cup inbox')
    /\ row.replies = answers'[1] + answers'[2]

Observed ==
    CASE step = 1 -> Ask(1) /\ Matches(Rows[1], "ask")
      [] step = 2 -> Ask(2) /\ Matches(Rows[2], "join")
      [] step = 3 -> Post /\ Matches(Rows[3], "post")
      [] step = 4 -> Told /\ Matches(Rows[4], "told")

TraceNext == step <= 4 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 4 /\ IF step <= 4 THEN ENABLED TraceNext
                             ELSE owed = {} /\ inbox = {} /\ answers[1] = answers[2]
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=========================================================================
