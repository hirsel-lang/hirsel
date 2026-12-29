--------------------------- MODULE PlacesApproval ---------------------------
EXTENDS Naturals, Sequences

CONSTANTS Initial, Replacement

Web == "group/web"
Jobs == "group/jobs"
Rooms == "configuration/rooms"

\* A single installation owns this namespace. Members and configurations
\* occupy distinct name spaces even if their text is the same.
Named(a) == {a.holders[i].name : i \in DOMAIN a.holders}
Holders == Named(Initial) \cup Named(Replacement)
Allows(a, name, bit) ==
    \E i \in DOMAIN a.holders :
        a.holders[i].name = name /\ (a.holders[i].rights \div bit) % 2 = 1

CanEnsure(a, name) == Allows(a, name, 1)
Callers(a) == {n \in Holders : Allows(a, n, 4)}
Dropped == Callers(Initial) \ Callers(Replacement)

SmallInitial ==
    [owner |-> "site", limit |-> 1, tenantLimit |-> 1,
     holders |-> <<[name |-> Web, rights |-> 7], [name |-> Jobs, rights |-> 5],
                   [name |-> Rooms, rights |-> 2]>>]
SmallReplacement ==
    [owner |-> "site", limit |-> 1, tenantLimit |-> 2,
     holders |-> <<[name |-> Jobs, rights |-> 5], [name |-> Rooms, rights |-> 4]>>]
=============================================================================
