-------------------------- MODULE TracePlacesGrants --------------------------
\* Replays one recorded run of a controller and its launchers through PlacesGrants, as
\* TracePlaces does for the registry. A guest's reference holds the binding of its last
\* confirmation. A launcher admits a call only under a binding of its newest fence.
EXTENDS PlacesGrants, Sequences, Json, IOUtils

VARIABLES
    matched,    \* rows accepted
    held        \* host -> grant -> the fence of the binding a reference there holds

Log == ndJsonDeserialize(IOEnv.TRACE_FILE)
Scenario == Log[1]
Row == Log[matched + 2]
Event == Row.event
Binding == Event.binding
After == Row.state

Range(s) == {s[i] : i \in DOMAIN s}
TraceHosts == 1..Scenario.hosts
TraceChain == [g \in DOMAIN Scenario.grants |-> Range(Scenario.grants[g].chain)]
TraceAbsent == {g \in DOMAIN Scenario.grants : Scenario.grants[g].absent}
TraceValidity == Scenario.validity
Grant(text) == CHOOSE g \in Grants : Scenario.grants[g].grant = text
Named(texts) == {Grant(t) : t \in Range(texts)}

Opcode == [confirm |-> 22, call |-> 23, delegate |-> 24, withdraw |-> 25,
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

Pass(h, g, d) ==
    /\ Issuer(d) = g /\ Binding.fence = seen[h]
    /\ IF phase[g] = "on" THEN Event.answer = "granted" /\ Delegate(h, d)
       ELSE Event.answer = "denied" /\ UNCHANGED vars

Ending(g) ==
    CASE Event.step = "commit" -> Withdraw(g) /\ Binding.fence = mark'
      [] Event.step = "order" -> Order(Event.host, Binding.fence)
      [] Event.step = "acknowledge" -> Acknowledge(Event.host) /\ Binding.fence = seen[Event.host]
      [] Event.step = "conclude" -> asked = {g} /\ Conclude

Step ==
    CASE Event.op = "confirm" -> Confirm(Event.host, Grant(Binding.grant))
      [] OTHER ->
        /\ held' = held
        /\ CASE Event.op = "call" /\ Event.step = "start" -> Start(Event.host, Grant(Binding.grant))
             [] Event.op = "call" /\ Event.step = "finish" ->
                    Answer(Event.host, Grant(Binding.grant))
             [] Event.op = "delegate" ->
                    Pass(Event.host, Grant(Binding.grant), Grant(Event.target))
             [] Event.op = "withdraw" -> Ending(Grant(Event.target))
             [] Event.step = "renew" -> Renew(Event.host)
             [] Event.step = "receive" -> Receive(Event.host)
             [] Event.step = "cut" -> Cut(Event.host)
             [] Event.step = "heal" -> Heal(Event.host)
             [] Event.step = "tick" -> Tick
             [] Event.step = "takeover" -> Takeover

Left ==
    /\ After.generation = Scenario.generation
    /\ After.fence = Fence' /\ After.mark = mark'
    /\ \A g \in Grants : After.grants[g].grant = Scenario.grants[g].grant
                         /\ After.grants[g].phase = phase'[g]
    /\ \A h \in Hosts :
        LET a == After.hosts[h] IN
        /\ a.link = link'[h] /\ a.lease = lease'[h] /\ a.seen = seen'[h]
        /\ a.owed = owed'[h] /\ a.acked = (h \in acked')
        /\ a.mail.left = mail'[h].left /\ a.mail.fence = mail'[h].fence
        /\ Named(a.mail.grants) = mail'[h].names
        /\ Named(a.grants) = names'[h] /\ Named(a.busy) = busy'[h]
        /\ \A g \in Grants : a.held[g] = held'[h][g]

TraceInit == Init /\ matched = 0 /\ held = [h \in Hosts |-> [g \in Grants |-> 0]]
TraceNext ==
    /\ matched + 2 <= Len(Log) /\ Row.index = matched
    /\ Event.opcode = Opcode[Event.op]
    /\ Binding.generation = Scenario.generation /\ Binding.birth = Scenario.birth
    /\ Step /\ Left
    /\ matched' = matched + 1
TraceSpec == TraceInit /\ [][TraceNext]_<<vars, matched, held>>

TraceUnfinished == matched + 1 < Len(Log)
=============================================================================
