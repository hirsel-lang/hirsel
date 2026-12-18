-------------------------- MODULE TraceFleetEvidence --------------------------
EXTENDS FleetEvidence, TraceFleet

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
=============================================================================
