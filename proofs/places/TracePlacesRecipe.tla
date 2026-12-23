-------------------------- MODULE TracePlacesRecipe --------------------------
EXTENDS PlacesRecipe, FiniteSets, Sequences, Json, IOUtils

VARIABLE matched

Log == ndJsonDeserialize(IOEnv.TRACE_FILE)
Scenario == Log[1]
Row == Log[matched + 2]

SameKeys(seq, keys) ==
    /\ Len(seq) = Cardinality(keys)
    /\ {seq[k] : k \in DOMAIN seq} = keys

World ==
    /\ Scenario.events = Len(Log) - 1
    /\ Scenario.sizes = Size
    /\ SameKeys(Scenario.durable, {"shared"})
    /\ DOMAIN Scenario.closures = Clients
    /\ \A i \in Clients : SameKeys(Scenario.closures[i], Closure(i))

ClientStep(i) ==
    CASE Row.op = "Reserve" -> Reserve(i) /\ SameKeys(Row.held, attempt'[i].held)
      [] Row.op = "Lack" -> Lack(i) /\ SameKeys(Row.want, attempt'[i].want)
      [] Row.op = "Answer" ->
            /\ Answer(i) /\ attempt'[i].phase = "receive"
            /\ SameKeys(Row.want, attempt'[i].want)
      [] Row.op = "Limit" -> Answer(i) /\ attempt'[i].phase \in {"failed", "limit"}
      [] Row.op = "Receive" ->
            /\ Row.key \in Objects /\ Row.bytes = 1
            /\ Receive(i) /\ attempt'[i].bytes[Row.key] = attempt[i].bytes[Row.key] + Row.bytes
      [] Row.op = "Admit" -> Admit(i)
      [] Row.op = "Sync" -> Sync(i) /\ attempt'[i].held \ attempt[i].held = {Row.key}
      [] Row.op = "Publish" -> Publish(i)
      [] Row.op = "Ack" -> Ack(i)
      [] Row.op = "Refuse" -> Refuse(i)
      [] Row.op = "Disconnect" -> Disconnect(i)
      [] Row.op = "Retry" -> Retry(i)
      [] OTHER -> FALSE

Step ==
    CASE Row.op = "Crash" -> Crash
      [] Row.op = "Restart" -> Restart
      [] Row.op = "Collect" -> host # "down" /\ Collect /\ durable \ durable' = {Row.key}
      [] OTHER ->
            /\ host # "down" /\ "client" \in DOMAIN Row /\ Row.client \in Clients
            /\ ClientStep(Row.client)

After ==
    /\ SameKeys(Row.state.durable, durable')
    /\ SameKeys(Row.state.pins, Pins')
    /\ SameKeys(Row.state.published, published')
    /\ Row.state.used = Used'

TraceInit == Init /\ matched = 0
TraceNext ==
    /\ World /\ matched + 2 <= Len(Log) /\ Row.index = matched
    /\ Step /\ After
    /\ matched' = matched + 1
TraceSpec == TraceInit /\ [][TraceNext]_<<vars, matched>>

TraceUnfinished == matched = 0 \/ matched + 1 < Len(Log)
=============================================================================
