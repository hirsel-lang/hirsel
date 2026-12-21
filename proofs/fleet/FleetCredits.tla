---------------------------- MODULE FleetCredits ----------------------------
EXTENDS Integers
CONSTANT Fault

Jobs == 1..2
Dims == 1..4
Plus(x, y) == [d \in Dims |-> x[d] + y[d]]
Minus(x, y) == [d \in Dims |-> x[d] - y[d]]
Fits(x, y) == \A d \in Dims : x[d] <= y[d]
Zero == <<0, 0, 0, 0>>
\* CPU, memory, retained bytes, concurrent starts. Only job 1 has warm stock.
Funds == {<<3, 5, 3, 2>>, <<3, 5, 3, 1>>, <<3, 4, 3, 2>>}
Warm(i) == IF i = 1 THEN <<0, 2, 0, 0>> ELSE Zero
Live(i) == IF i = 1 THEN <<2, 1, 0, 0>> ELSE <<1, 2, 0, 0>>
Keep(i) == <<0, 0, i, 0>>
Start == <<0, 0, 0, 1>>
Hold(i) == Plus(Live(i), Plus(Keep(i), Start))

VARIABLES fund, phase, serial, owner, desk, generation, free, charged, refunded, stale
vars == <<fund, phase, serial, owner, desk, generation, free, charged, refunded, stale>>

Init ==
    /\ fund \in Funds
    /\ phase = [i \in Jobs |-> "idle"]
    /\ serial = [i \in Jobs |-> 0]
    /\ owner = 0 /\ desk = 0
    /\ generation = [i \in Jobs |-> 0]
    /\ charged = Plus(Warm(1), Warm(2))
    /\ free = Minus(fund, charged)
    /\ refunded = [i \in Jobs |-> [g \in 1..2 |-> 0]]
    /\ stale = FALSE

Return(v) ==
    /\ free' = Plus(free, v)
    /\ charged' = Minus(charged, v)

Mint(i) ==
    /\ phase[i] = "idle" /\ serial[i] < 2 /\ Fits(Hold(i), free)
    /\ serial' = [serial EXCEPT ![i] = @ + 1]
    /\ phase' = [phase EXCEPT ![i] = "held"]
    /\ free' = Minus(free, Hold(i)) /\ charged' = Plus(charged, Hold(i))
    /\ UNCHANGED <<owner, desk, generation, refunded, stale>>

OfferFrame(i, s, e, k, redeem) ==
    /\ phase[i] = "held"
    /\ LET current == s = serial[i] /\ e = owner /\ k = desk
       IN IF current THEN
            /\ phase' = [phase EXCEPT ![i] = IF redeem THEN "starting" ELSE "idle"]
            /\ IF redeem THEN
                 /\ generation' = [generation EXCEPT ![i] = @ + 1]
                 /\ UNCHANGED <<free, charged>>
               ELSE Return(Hold(i)) /\ UNCHANGED generation
            /\ stale' = (stale \/ s # serial[i] \/ e # owner \/ k # desk)
          ELSE UNCHANGED <<phase, generation, free, charged, stale>>
    /\ UNCHANGED <<serial, owner, desk, refunded>>

Unspent(i) == IF phase[i] = "held" THEN Hold(i) ELSE Zero
Fence ==
    /\ phase' = [i \in Jobs |-> IF phase[i] = "held" THEN "idle" ELSE phase[i]]
    /\ Return(Plus(Unspent(1), Unspent(2)))
    /\ UNCHANGED <<serial, generation, refunded, stale>>
Restart == desk = 0 /\ desk' = 1 /\ UNCHANGED owner /\ Fence
Handoff == owner = 0 /\ owner' = 1 /\ UNCHANGED desk /\ Fence

Started(i, g) ==
    /\ phase[i] = "starting" /\ g = generation[i]
    /\ phase' = [phase EXCEPT ![i] = "running"]
    /\ Return(Start)
    /\ UNCHANGED <<serial, owner, desk, generation, refunded, stale>>

Drained(i, g) ==
    /\ phase[i] \in {"starting", "running"} /\ g = generation[i]
    /\ phase' = [phase EXCEPT ![i] = "retained"]
    /\ Return(IF phase[i] = "starting" THEN Plus(Live(i), Start) ELSE Live(i))
    /\ UNCHANGED <<serial, owner, desk, generation, refunded, stale>>

Release(i, g) ==
    /\ phase[i] = "retained"
    /\ (Fault = "Generation" \/ g = generation[i])
    /\ phase' = [phase EXCEPT ![i] = "idle"]
    /\ free' = Plus(free, Keep(i))
    /\ charged' = IF Fault = "Debit" THEN charged ELSE Minus(charged, Keep(i))
    /\ refunded' = [refunded EXCEPT ![i][g] = @ + 1]
    /\ UNCHANGED <<serial, owner, desk, generation, stale>>

Step ==
    \/ Restart \/ Handoff
    \/ \E i \in Jobs :
         \/ Mint(i)
         \/ \E s \in 1..serial[i], e \in 0..owner, k \in 0..desk, r \in BOOLEAN :
              OfferFrame(i, s, e, k, r)
         \/ \E g \in 1..generation[i] : Started(i, g) \/ Drained(i, g) \/ Release(i, g)

\* Recompute from custody alone, independently of the incremental ledger.
Occupancy(i) == Plus(Warm(i), Plus(Live(i), Keep(i)))
Cost(i) ==
    CASE phase[i] = "idle" -> Warm(i)
      [] phase[i] = "held" -> Plus(Warm(i), Hold(i))
      [] phase[i] = "starting" -> Plus(Occupancy(i), Start)
      [] phase[i] = "running" -> Occupancy(i)
      [] phase[i] = "retained" -> Plus(Warm(i), Keep(i))
Conserved ==
    /\ charged = Plus(Cost(1), Cost(2))
    /\ Plus(free, charged) = fund /\ Fits(Zero, free)
NoDoubleRefund == \A i \in Jobs, g \in 1..2 : refunded[i][g] <= 1
EpochIsolation == ~stale
Next == Step /\ UNCHANGED fund
Spec == Init /\ [][Next]_vars
=============================================================================
