----------------------------- MODULE TracePlaces -----------------------------
\* Replays one recorded run of a Place controller and its host through Places. The first
\* row is the scenario, and every later one is an event and the whole state it left. A
\* row is accepted only as the step of the model its event names, ending in that state.
EXTENDS Places, Json, IOUtils

VARIABLES
    matched,    \* rows accepted
    fence,      \* the controller's fence, raised by each tenure and withdrawal
    births      \* every birth's text and what it names: <<text, generation, slot>>

Log == ndJsonDeserialize(IOEnv.TRACE_FILE)
Scenario == Log[1]
Row == Log[matched + 2]
Event == Row.event
After == Row.state

Range(s) == {s[i] : i \in DOMAIN s}
TraceChain == [g \in {a \in DOMAIN Scenario.accounts : Scenario.accounts[a].grant # ""} |->
    Range(Scenario.accounts[g].chain)]
TraceLimit == [a \in DOMAIN Scenario.accounts |-> Scenario.accounts[a].limit]
Grant(text) == CHOOSE a \in DOMAIN Scenario.accounts : Scenario.accounts[a].grant = text
TraceRequests == [o \in DOMAIN Scenario.requests |->
    LET r == Scenario.requests[o] IN
    [grant |-> Grant(r.grant), key |-> r.key, seed |-> r.seed, room |-> r.room,
     fork |-> r.fork]]
TraceLater == {o \in DOMAIN Scenario.requests : Scenario.requests[o].later}

Text(o) == Scenario.requests[o].operation
Op(text) == CHOOSE o \in Ops : Text(o) = text
\* A birth by its text, 0 for none.
Slot(text) ==
    IF text = "" THEN 0 ELSE CHOOSE i \in DOMAIN After.births : After.births[i].birth = text

\* The record of an operation: the row lists only those that settled.
Receipt(o) ==
    LET at == {i \in DOMAIN After.receipts : After.receipts[i].operation = Text(o)} IN
    IF at = {} THEN <<"none", 0>>
    ELSE LET r == After.receipts[CHOOSE i \in at : TRUE] IN <<r.outcome, Slot(r.birth)>>

Opcode == [ensure |-> 1, remove |-> 2, resolve_cut |-> 7, fork |-> 8, withdraw |-> 25,
           host |-> 0, control |-> 0]

Asked(o) ==
    /\ Requests[o].fork = (Event.op = "fork") /\ Grant(Event.grant) = Requests[o].grant
    /\ Event.generation = issued[o]
    /\ CASE Event.step = "take" -> Stage(o)
         [] Event.step = "commit" -> \E t \in staged : t.on = o /\ Commit(t)
         [] Event.step = "answer" ->
                /\ Answer(store, o) = <<Event.answer, Slot(Event.birth)>>
                /\ Reply(o) \/ (known[o] = Answer(store, o) /\ UNCHANGED vars)

Removal(i) ==
    CASE Event.step = "stop" -> Stop(i)
      [] Event.step = "commit" -> Do([do |-> "retire", on |-> i])
      [] Event.step = "answer" -> Finish(i)
      [] Event.step = "wipe" -> Wipe(i)
      [] Event.step = "erase" -> Do([do |-> "erase", on |-> i])

Other ==
    /\ CASE Event.op = "remove" -> Removal(Slot(Event.birth))
         [] Event.op = "resolve_cut" -> Do([do |-> "settle", on |-> Slot(Event.birth)])
         [] Event.op = "withdraw" -> Do([do |-> "withdraw", on |-> Grant(Event.grant)])
         [] Event.step = "seat" -> Seat(Slot(Event.birth))
         [] Event.step = "lost" -> HostLost(Slot(Event.birth))
         [] Event.step = "cut" -> Cut
         [] Event.step = "heal" -> Heal
         [] Event.step = "takeover" -> Takeover
         [] Event.step = "restore" -> Restore
    /\ Event.generation = store'.gen

\* A replacement Store starts a generation, whose fences no older binding is held to.
Fenced ==
    /\ fence' = After.fence
    /\ CASE Event.op = "withdraw" \/ Event.step = "takeover" -> fence' > fence
         [] Event.step = "restore" -> fence' > 0
         [] OTHER -> fence' = fence

Named ==
    /\ births' = births \cup {<<After.births[i].birth, store'.gen, i>> : i \in DOMAIN After.births}
    /\ \A x \in births' : Len(x[1]) = 41 /\ SubSeq(x[1], 1, 1) = "c"
    /\ \A x, y \in births' : x[1] = y[1] <=> <<x[2], x[3]>> = <<y[2], y[3]>>

Left ==
    /\ After.generation = store'.gen
    /\ DOMAIN After.births = DOMAIN store'.entries
    /\ \A i \in DOMAIN After.births :
        LET b == After.births[i]
            e == store'.entries[i]
        IN /\ b.phase = e.phase /\ b.erased = e.erased /\ b.operation = Text(e.op)
           /\ b.host = host'[i] /\ b.disk = disk'[i] /\ b.confirmed = (i \in confirmed')
    /\ \A i \in DOMAIN After.receipts : \E o \in Ops : After.receipts[i].operation = Text(o)
    /\ \A o \in Ops : Receipt(o) = store'.receipts[o]
    /\ \A a \in Accounts : After.used[a] = store'.used[a]
    /\ {Grant(g) : g \in Range(After.withdrawn)} = {g \in Grants : Off(store', g)}
    /\ {Op(o) : o \in Range(After.staged)} = {t.on : t \in staged'}
    /\ After.link = link'

TraceInit == Init /\ matched = 0 /\ fence = Scenario.fence /\ births = {}
TraceNext ==
    /\ matched + 2 <= Len(Log) /\ Row.index = matched
    /\ Event.opcode = Opcode[Event.op]
    /\ IF Event.op \in {"ensure", "fork"} THEN Asked(Op(Event.operation)) ELSE Other
    /\ Left /\ Fenced /\ Named
    /\ matched' = matched + 1
TraceSpec == TraceInit /\ [][TraceNext]_<<vars, matched, fence, births>>

TraceUnfinished == matched + 1 < Len(Log)
=============================================================================
