-------------------------- MODULE TraceFleetEvidence --------------------------
EXTENDS FleetEvidence, TraceFleet, FiniteSets

\* Carrier aliases are ordered. Include both legs and every change before the vote.
Dependencies(w) ==
    SelectSeq(<<"R", "S", "unknown">>, LAMBDA c : c \in deps[w])
Snapshot ==
    [window |-> window, dependencies |-> <<Dependencies(1), Dependencies(2)>>,
     verdict |-> <<vote[1], vote[2]>>, decision |-> assessment]

Probe ==
    \/ \E c \in Carriers :
        \/ Cut(c) /\ Observed("FixtureCut", <<c>>, <<>>)
        \/ Heal(c) /\ Observed("FixtureHeal", <<c>>, <<>>)
    \/ \E w \in Witnesses :
        \/ \E a, b \in Paths :
            /\ Arm(w, a, b)
            /\ Observed("FixtureArm", <<window, w, a, b>>, <<>>)
        \/ \E c \in Paths :
            /\ Leg(w, c)
            /\ Observed("Leg", <<w, c>>, <<>>)
        \/ /\ ProbeResult(w, window, "current")
           /\ Observed("ProbeResult", <<window, w, IF deps[w] \cap cut = {} THEN "positive" ELSE "negative",
                                        Dependencies(w)>>, <<>>)

TraceNext ==
    /\ Consume
    /\ \/ Probe
       \/ Later /\ Observed("FixtureNextWindow", <<window'>>, <<>>)
       \/ /\ Assess
          /\ Observed("FixtureAssess", <<window>>, <<Tagged("FixtureDecision", <<assessment'>>)>>)
    /\ Row.state = Snapshot'

TraceSpec == (Init /\ domain = "independent" /\ matched = 0) /\ [][TraceNext]_<<vars, matched>>

History(i) ==
    LET probe == TraceLog[i].event.value
        legs == probe[7] \o probe[8]
    IN {legs[j] : j \in 1..Len(legs)}

TransitPair(i) ==
    /\ "unknown" \notin (History(i) \cup History(i+1))
    /\ History(i) \cap History(i+1) = {}

TransitRow ==
    IF matched = 20
    THEN /\ Observed("fresh-positive", <<>>, <<>>)
         /\ Row.state = <<TraceLog[matched].state[2] - 1, 0, "true">>
    ELSE LET scene == <<"shared", "reroute", "gap", "independent">>[(matched \div 5) + 1]
             slot == matched % 5
         IN IF slot < 4
            THEN LET target == IF slot < 2 THEN "1" ELSE "2"
                     first == slot % 2 = 0
                     witness == IF first THEN "3" ELSE "4"
                     left == IF scene = "reroute" THEN <<"Relay(7)", "Relay(8)">> ELSE <<"Relay(7)">>
                     right == CASE scene = "gap" -> <<"unknown", "Overlay(7)">>
                                  [] scene = "independent" -> <<"Overlay(7)">>
                                  [] OTHER -> <<"Relay(7)">>
                 IN /\ Observed("ProbeResult", <<scene, 9, 0, <<target, "2">>, <<witness, "2">>, "TimedOut",
                                                IF first THEN left ELSE <<>>, IF first THEN <<>> ELSE right>>, <<>>)
                    /\ Row.state = <<>>
            ELSE LET count == Cardinality({i \in {matched-3, matched-1} : TransitPair(i)})
                 IN /\ Observed("Assessment", scene, <<>>)
                    /\ Row.state = <<2, count, 2-count, 2>>

TransitSpec == (Init /\ domain = "independent" /\ matched = 0)
               /\ [][Consume /\ TransitRow /\ UNCHANGED vars]_<<vars, matched>>
=============================================================================
