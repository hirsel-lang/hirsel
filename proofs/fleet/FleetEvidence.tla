--------------------------- MODULE FleetEvidence ----------------------------
EXTENDS Naturals
CONSTANT HostsOnly
Witnesses == {1, 2}
Carriers == {"R", "S"}
Paths == Carriers \cup {"unknown"}
\* The target and controller are fixed. The second host may share either
\* failure domain. Both legs contribute, including every mid-probe change.
VARIABLES window, domain, cut, deps, vote, assessment, tenure, frozen, stale, cancelled
vars == <<window, domain, cut, deps, vote, assessment, tenure, frozen, stale, cancelled>>
fixed == <<domain, tenure, frozen>>
Empty == [w \in Witnesses |-> {}]
Waiting == [w \in Witnesses |-> "missing"]

Init ==
    /\ window = 1 /\ cut = {} /\ deps = Empty /\ vote = Waiting
    /\ domain \in {"first", "target", "independent"}
    /\ assessment = "Pending" /\ tenure = 1 /\ frozen = TRUE /\ stale = FALSE /\ cancelled = FALSE

Arm(w, outbound, probe) ==
    /\ deps[w] = {}
    /\ deps' = [deps EXCEPT ![w] = {outbound, probe}]
    /\ UNCHANGED <<window, cut, vote, assessment, fixed, stale, cancelled>>

Leg(w, carrier) ==
    /\ deps[w] # {} /\ vote[w] = "missing"
    /\ deps' = [deps EXCEPT ![w] = @ \cup {carrier}]
    /\ UNCHANGED <<window, cut, vote, assessment, fixed, stale, cancelled>>

Cut(carrier) ==
    /\ cut' = cut \cup {carrier}
    /\ UNCHANGED <<window, deps, vote, assessment, fixed, stale, cancelled>>

Heal(carrier) ==
    /\ cut' = cut \ {carrier}
    /\ UNCHANGED <<window, deps, vote, assessment, fixed, stale, cancelled>>

\* A negative is an explicit witness report of a probe timeout. A missing
\* report never times out into a vote. A fresh success supersedes a timeout.
ProbeResult(w, observed, incarnation) ==
    /\ deps[w] # {}
    /\ LET fresh == observed = window /\ incarnation = "current"
           result == IF deps[w] \cap cut = {} THEN "positive" ELSE "negative"
           take == fresh /\ (vote[w] = "missing" \/ result = "positive")
       IN /\ vote' = [vote EXCEPT ![w] = IF take THEN result ELSE @]
          /\ assessment' = IF \E i \in Witnesses : vote'[i] = "positive"
                            THEN "Healthy" ELSE IF take THEN "Pending" ELSE assessment
          /\ cancelled' = (cancelled \/ (assessment = "Suspect" /\ assessment' = "Healthy"))
          /\ stale' = (stale \/ (take /\ (observed # window \/ incarnation # "current")))
    /\ UNCHANGED <<window, deps, cut, fixed>>

StaleVote(w) ==
    \/ window = 2 /\ ProbeResult(w, 1, "current")
    \/ ProbeResult(w, window, "former")

Later ==
    /\ window = 1 /\ window' = 2
    /\ deps' = Empty /\ vote' = Waiting /\ assessment' = "Pending"
    /\ UNCHANGED <<cut, fixed, stale, cancelled>>

Positive == \E w \in Witnesses : vote[w] = "positive"
Pair == \A w \in Witnesses : vote[w] = "negative"
Assess ==
    /\ LET known == "unknown" \notin (deps[1] \cup deps[2])
           count == Pair /\ domain = "independent" /\ known /\ (HostsOnly \/ deps[1] \cap deps[2] = {})
       IN assessment' = IF Positive THEN "Healthy" ELSE IF count THEN "Suspect" ELSE "Unknown"
    /\ UNCHANGED <<window, deps, cut, vote, fixed, stale, cancelled>>

Next ==
    \/ Later \/ Assess
    \/ \E c \in Carriers : Cut(c) \/ Heal(c)
    \/ \E w \in Witnesses :
        \/ \E a, b \in Paths : Arm(w, a, b)
        \/ \E c \in Paths : Leg(w, c)
        \/ ProbeResult(w, window, "current") \/ StaleVote(w)
Spec == Init /\ [][Next]_vars

IndependentEvidence ==
    assessment = "Suspect" =>
        /\ domain = "independent"
        /\ \A w \in Witnesses : vote[w] = "negative" /\ deps[w] # {} /\ deps[w] \subseteq Carriers
        /\ \A c \in Carriers : ~(c \in deps[1] /\ c \in deps[2])
PositiveCancels == Positive => assessment = "Healthy"
FreshVotes == ~stale
NoTransportPermit == tenure = 1 /\ frozen
NoCancellation == ~cancelled
NoIndependentPair == assessment # "Suspect"
NoSharedRefusal == ~(Pair /\ domain = "independent" /\ deps[1] = {"R"} /\ deps[2] = {"R"}
                      /\ cut = {"R"} /\ assessment = "Unknown")
=============================================================================
