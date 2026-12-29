-------------------------- MODULE TracePlacesGrants --------------------------
\* Replays one recorded run of a controller and its launchers through PlacesGrants, as
\* TracePlaces does for the registry. A guest's reference holds the binding of its last
\* confirmation. A launcher admits a call only under a binding of its newest fence.
EXTENDS PlacesGrants, Sequences, Json, IOUtils

VARIABLES
    matched,    \* rows accepted
    held        \* host -> holder -> the fence of the binding a reference there holds

Log == ndJsonDeserialize(IOEnv.TRACE_FILE)
Scenario == Log[1]
Row == Log[matched + 2]
Event == Row.event
Binding == Event.binding
After == Row.state

Range(s) == {s[i] : i \in DOMAIN s}
TraceHosts == 1..Scenario.hosts
TraceInitial == Scenario.initial
TraceReplacement == Scenario.replacement
TraceValidity == Scenario.validity
Opcode == [confirm |-> 22, call |-> 23, replace |-> 0, withdraw |-> 25,
           host |-> 0, control |-> 0]

Honours(h, g) == lease[h] > 0 /\ g \in names[h]

Confirm(h, g) ==
    /\ IF Honours(h, g)
       THEN Event.answer = "confirmed" /\ held' = [held EXCEPT ![h][g] = seen[h]]
       ELSE Event.answer = "denied" /\ held' = held
    /\ Binding.fence = held'[h][g]
    /\ UNCHANGED vars

Start(h, g) ==
    /\ Binding.fence = held[h][g]
    /\ IF Honours(h, g) /\ Binding.fence = seen[h]
       THEN Event.answer = "admitted" /\ Call(h, g)
       ELSE Event.answer = "denied" /\ UNCHANGED vars

Ending ==
    /\ Binding.holder \in Dropped
    /\ CASE Event.step = "order" -> Order(Event.host, Binding.fence)
         [] Event.step = "acknowledge" -> Acknowledge(Event.host) /\ Binding.fence = seen[Event.host]
         [] Event.step = "conclude" -> Conclude /\ Binding.fence = Fence

Step ==
    CASE Event.op = "confirm" -> Confirm(Event.host, Binding.holder)
      [] OTHER ->
        /\ held' = held
        /\ CASE Event.op = "call" /\ Event.step = "start" -> Start(Event.host, Binding.holder)
             [] Event.op = "call" /\ Event.step = "finish" ->
                    Answer(Event.host, Binding.holder)
             [] Event.op = "replace" -> Event.step = "commit" /\ Replace /\ Binding.fence = mark'
             [] Event.op = "withdraw" -> Ending
             [] Event.step = "renew" -> Renew(Event.host)
             [] Event.step = "receive" -> Receive(Event.host)
             [] Event.step = "cut" -> Cut(Event.host)
             [] Event.step = "heal" -> Heal(Event.host)
             [] Event.step = "tick" -> Tick
             [] Event.step = "takeover" -> Takeover

Left ==
    /\ After.generation = Scenario.generation
    /\ After.fence = Fence' /\ After.mark = mark'
    /\ After.approval = approval' /\ After.concluded = concluded'
    /\ \A h \in Hosts :
        LET a == After.hosts[h] IN
        /\ a.link = link'[h] /\ a.lease = lease'[h] /\ a.seen = seen'[h]
        /\ a.owed = owed'[h] /\ a.acked = (h \in acked')
        /\ a.mail.left = mail'[h].left /\ a.mail.fence = mail'[h].fence
        /\ Range(a.mail.holders) = mail'[h].names
        /\ Range(a.holders) = names'[h] /\ Range(a.busy) = busy'[h]
        /\ \A i \in DOMAIN Scenario.names : a.held[i] = held'[h][Scenario.names[i]]

TraceInit == Init /\ matched = 0 /\ Range(Scenario.names) = Holders
             /\ held = [h \in Hosts |-> [g \in Holders |-> 0]]
TraceNext ==
    /\ matched + 2 <= Len(Log) /\ Row.index = matched
    /\ Event.opcode = Opcode[Event.op]
    /\ Binding.generation = Scenario.generation /\ Binding.birth = Scenario.birth
    /\ Step /\ Left
    /\ matched' = matched + 1
TraceSpec == TraceInit /\ [][TraceNext]_<<vars, matched, held>>

TraceUnfinished == matched + 1 < Len(Log)
=============================================================================
