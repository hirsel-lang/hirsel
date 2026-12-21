------------------------ MODULE TraceRunnerCutGroup ------------------------
EXTENDS RunnerCutGroup, Sequences, Json, IOUtils

TraceFile == IF "TRACE_FILE" \in DOMAIN IOEnv THEN IOEnv.TRACE_FILE
             ELSE "traces/runner-cut-group-trace-green.ndjson"
Rows == ndJsonDeserialize(TraceFile)
VARIABLE i
Obs == Rows[i]
Bit(b) == IF b THEN 1 ELSE 0

\* hl_answer_code: waiting 1, complete (including replay) 2,
\* abandoned 3 and busy 10. Only the owner CAS seal is silent.
Observe ==
    CASE Obs.kind = "open" -> Open(FALSE) /\ s'.epoch = <<1,Obs.counter>>
      [] Obs.kind = "send" -> Send /\ s'.stamp[2] = Obs.stamp /\ BalanceA' = Obs.balance
      [] Obs.kind = "ask" ->
            \/ Ask /\ Obs.code = 1
            \/ s.marked /\ Collecting /\ Obs.code = 2 /\ UNCHANGED s
      [] Obs.kind = "marker_sent" -> CutSender /\ Obs.counter = s.epoch[2]
      [] Obs.kind \in {"receive","mark"} ->
            /\ IF Obs.kind = "receive" THEN Receive ELSE Mark
            /\ Obs.done = Bit(s'.marked /\ ~s.marked)
            /\ Obs.balance = BalanceB'
      [] Obs.kind = "install" ->
            /\ Install(<<1,Obs.counter>>)
            /\ Obs.next = s'.next /\ Obs.open = Bit(s'.phase # "idle")
            /\ Obs.sender = s'.sender /\ Obs.receiver = s'.receiver /\ Obs.logged = s'.logged
      [] Obs.kind = "rival" ->
            /\ Busy(Rival) /\ Obs.code = 10 /\ <<1,Obs.held>> \in s.member.active
      [] Obs.kind = "recover" ->
            /\ RecoverOwner(<<1,Obs.counter>>)
            /\ Obs.open = Bit(s'.phase # "idle" \/ s'.member.active # {})
            /\ Obs.next = s'.next /\ Obs.watermark = s'.member.high[1]
      [] Obs.kind = "retry" ->
            /\ s.abandoned = {<<1,1>>} /\ ~Fresh(s.member,<<1,1>>)
            /\ Obs.code = 3 /\ UNCHANGED s
      [] Obs.kind = "stale_clear" ->
            /\ <<1,1>> \in s.abandoned /\ ~ENABLED Clear(<<1,1>>)
            /\ Obs.applied = 0 /\ s.epoch = <<1,Obs.held>> /\ UNCHANGED s
      [] OTHER -> FALSE

TraceNext ==
    /\ UNCHANGED fenceOnly
    /\ i <= Len(Rows)
    /\ IF Obs.kind = "install" /\ Collecting
       THEN Seal(s.epoch) /\ UNCHANGED i
       ELSE Observe /\ i' = i + 1

\* Deterministic replay. A stuck prefix fails even with deadlock checking
\* disabled, and a complete trace must end at one of the tested outcomes.
TraceOK ==
    IF i <= Len(Rows) THEN ENABLED TraceNext
    ELSE \/ s.installed = {<<1,1>>} /\ s.delivered
         \/ s.epoch = <<1,2>> /\ s.abandoned = {<<1,1>>} /\ Rows[i-1].kind = "stale_clear"

TraceSpec == (Init /\ fenceOnly = FALSE /\ i = 1) /\ [][TraceNext]_<<s,i,fenceOnly>>
=============================================================================
