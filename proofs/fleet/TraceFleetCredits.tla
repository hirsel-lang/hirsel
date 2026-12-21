--------------------------- MODULE TraceFleetCredits ---------------------------
EXTENDS FleetCredits, TraceFleet

\* One warm class, first owner and desk. Serial numbers are the worker's
\* actual offers. The old withdrawal is a stutter of the second reservation.
CreditStep ==
    /\ Consume
    /\ CASE matched \in {0, 2} ->
             /\ Mint(1)
             /\ Observed("Mint", 1, <<serial'[1]>>)
         [] OTHER ->
             LET s == IF matched = 4 THEN 2 ELSE 1
             IN /\ OfferFrame(1, s, 0, 0, FALSE)
                /\ Observed("Withdraw", s, IF s = serial[1] THEN <<s>> ELSE <<>>)
    /\ UNCHANGED fund
    /\ Row.state = free'

TraceSpec ==
    /\ Init /\ fund = <<3, 5, 3, 2>> /\ matched = 0
    /\ [][CreditStep]_<<vars, matched>>
=============================================================================
