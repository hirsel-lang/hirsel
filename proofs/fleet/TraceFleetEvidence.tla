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

\* The path driver reports one local clock per directed hop. Keep the
\* first occurrence of every typed dependency, even on a zero-width leg.
RECURSIVE CollectHops(_, _)
CollectHops(spans, seen) ==
    IF spans = <<>> THEN seen
    ELSE LET keys == Head(spans)[7]
         IN IF keys = <<"unknown">> THEN keys
            ELSE CollectHops(Tail(spans), seen \o SelectSeq(keys, LAMBDA k : k \notin {seen[i] : i \in DOMAIN seen}))

HopKeys(i) ==
    LET both == TraceLog[i].state \o TraceLog[i+1].state
    IN {both[j] : j \in DOMAIN both}

HopRow ==
    LET spans == Row.event.value[2]
        slot == IF matched = 8 THEN 1 ELSE matched % 4
        w == IF slot < 2 THEN 3 ELSE 4
        win == IF matched \in 4..7 THEN 1 ELSE 0
        hop == IF slot % 2 = 0 THEN "ControllerToWitness" ELSE "WitnessToTarget"
        probe == <<9, win, 2, 7, 1, w, 7, 1, 11, 3, 10*w, 10*w+1, 1, 1, hop>>
    IN /\ Observed("Hop", <<probe, spans>>, <<>>)
       /\ Len(spans) = IF matched = 0 THEN 14 ELSE IF matched = 8 THEN 3 ELSE 1
       /\ spans[1][1] < spans[Len(spans)][2]
       /\ \A i \in DOMAIN spans :
            LET s == spans[i]
            IN /\ Len(s) = 7 /\ s[1] <= s[2] /\ Len(s[7]) <= 1
               /\ IF i = 1 THEN TRUE ELSE spans[i-1][2] = s[1]
               /\ IF matched = 0
                  THEN /\ SubSeq(s, 3, 4) = IF i <= 11 THEN <<0, 1>> ELSE <<1, 2>>
                       /\ s[5] = IF i \in {2,4,6,8,10,13} THEN "false" ELSE "true"
                       /\ (s[5] = "false" => s[1] = s[2])
                       /\ s[6] = IF (i <= 11) = (s[5] = "true") THEN "false" ELSE "true"
                       /\ s[7] = IF s[6] = "true" THEN <<"AccessPath(8)">> ELSE <<"Relay(7)">>
                  ELSE /\ SubSeq(s, 3, 5) = <<0, 1, "true">>
                       /\ s[6] = IF matched \in {3,4} THEN "false" ELSE "true"
                       /\ s[7] = IF matched = 8
                                 THEN <<<<"AccessPath(72)">>, <<"unknown">>, <<"AccessPath(73)">>>>[i]
                                 ELSE <<<<>>, <<>>, <<"Relay(7)">>, <<"Relay(7)">>, <<"AccessPath(10)">>,
                                        <<"HostDomain(11)">>, <<"Overlay(7)">>>>[matched]
       /\ Row.state = CollectHops(spans, <<>>)
       /\ IF slot = 3
          THEN LET a == HopKeys(matched-2)
                   b == HopKeys(matched)
               IN /\ "unknown" \notin (a \cup b)
                  /\ (a \cap b = {}) = (win = 1)
          ELSE TRUE

HopsSpec == (Init /\ domain = "independent" /\ matched = 0)
            /\ [][Consume /\ HopRow /\ UNCHANGED vars]_<<vars, matched>>

AnswersRow ==
    LET scene == <<"independent", "shared_relay", "earlier_relay_on_opposite_hop",
                   "missing_hop", "observation_error", "coverage_gap">>[(matched \div 5) + 1]
        slot == matched % 5
    IN IF slot < 4
       THEN LET first == slot % 2 = 0
                cross == scene = "earlier_relay_on_opposite_hop"
                control == IF first
                           THEN IF cross THEN <<"Relay(7)", "Relay(8)">> ELSE <<"AccessPath(3)">>
                           ELSE <<"AccessPath(4)">>
                target == CASE first /\ cross -> <<"Overlay(7)">>
                             [] first \/ cross \/ scene = "shared_relay" -> <<"Relay(7)">>
                             [] scene = "independent" -> <<"Overlay(7)">>
                             [] OTHER -> <<"unknown">>
            IN /\ Observed("ProbeResult", <<scene, 9, 0, <<1 + (slot \div 2), 7>>,
                          <<3 + (slot % 2), 7>>, "TimedOut", control, target>>, <<>>)
               /\ Row.state = <<>>
       ELSE LET votes == Cardinality({i \in {matched-3, matched-1} : TransitPair(i)})
            IN /\ Observed("Assessment", scene, <<>>)
               /\ Row.state = <<4, 2, votes, 2-votes, IF scene = "independent" THEN 0 ELSE 2>>

AnswersSpec == (Init /\ domain = "independent" /\ matched = 0)
               /\ [][Consume /\ AnswersRow /\ UNCHANGED vars]_<<vars, matched>>
=============================================================================
