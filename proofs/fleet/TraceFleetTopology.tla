-------------------------- MODULE TraceFleetTopology --------------------------
EXTENDS FleetTopology, TraceFleet

\* Two fixture correlations share the model's single reusable slot.
FixtureSwitchIntent == 1
FixtureWriteIntent == 2
Intent(r) == IF r.kind \in {"Written", "NoEffect"} THEN FixtureWriteIntent ELSE FixtureSwitchIntent

Path(id) == <<Peers, nonce, connectionGeneration, id, 1>>
Snapshot ==
    [bootNow |-> bootNow, firstSendBootNs |-> firstSendBootNs, revision |-> revision,
     deadline |-> deadline, floor |-> routeFloor["Reader"], transfer |-> transfer,
     connectionGeneration |-> connectionGeneration,
     pathId |-> IF selected = {} THEN "none" ELSE CHOOSE p \in selected : TRUE]

Authority ==
    \/ /\ Challenge
       /\ Observed("FixtureRefresh", <<bootNow>>, <<Tagged("Challenge", <<Q', firstSendBootNs'>>)>>)
    \/ \E v \in 1..2 :
        /\ BatchCommitted(v)
        /\ Observed("BatchCommitted", <<v>>, <<>>)
    \/ \E r \in delayed :
        /\ Confirmed(r)
        /\ Observed("Confirmed", <<r.q, r.revision>>, <<>>)
    \/ \E v \in 1..2 :
        /\ Withdraw("Reader", v)
        /\ Observed("Withdraw", <<"Reader", v>>, <<>>)

Network ==
    \/ /\ Connected
       /\ Observed("Connected", <<Peers, nonce, connectionGeneration'>>, <<>>)
    \/ /\ Nominated
       /\ Observed("Nominated", Path("direct"), <<>>)
    \/ /\ PathValidated
       /\ Observed("PathValidated", Path("direct"), <<>>)
    \/ /\ Queue("Reader")
       /\ Observed("FixtureSwitchQueued", <<FixtureSwitchIntent, Token("Reader", "direct")>>, <<>>)
    \/ \E r \in queued :
        IF r.kind = "pending"
        THEN /\ Switched(r.token) \/ SwitchRefused(r.token)
             /\ Observed("FixtureDrain", <<Intent(r), r.token>>,
                         <<Tagged(IF queued' = Result("Switched") THEN "Switched" ELSE "FixtureSwitchRefused",
                                  <<Intent(r)>>)>>)
        ELSE Observed("SendResult", <<Intent(r), r.kind>>, <<>>) /\ SendResult(r)
    \/ \E path \in selected :
        /\ WireWrite("Reader", path) \/ WriteRefused("Reader")
        /\ Observed("FixtureWriteGuard", <<FixtureWriteIntent, Token("Reader", path)>>,
                    <<Tagged(IF queued' = Result("Written") THEN "FixtureWireWrite" ELSE "FixtureNoEffect",
                             <<FixtureWriteIntent>>)>>)

TraceNext ==
    /\ Consume
    /\ Authority \/ Network
    /\ Row.state = Snapshot'

TraceSpec == (Init /\ matched = 0) /\ [][TraceNext]_<<vars, matched>>

\* Clock pairs are (whole seconds, nanoseconds). No batch or wire event
\* can be inferred from a local confirmation observation.
Seconds(t) == <<t, 0>>
RenewalRow ==
    IF matched < 10
    THEN LET q == matched + 1
             start == 10 * matched
         IN /\ Observed("Challenge", <<q, Seconds(start), Seconds(start + 9), 1, q>>, <<>>)
            /\ Row.state = Seconds(start + Lease)
            /\ IF matched = 0 THEN TRUE ELSE Row.event.value[3][1] < TraceLog[matched].state[1]
    ELSE /\ Observed("Expired", <<matched, matched + 1>>, <<>>)
         /\ Row.state = TraceLog[matched].state

StallRow ==
    CASE matched = 0 ->
        /\ Observed("Challenge", <<1, Seconds(0), Seconds(15), Seconds(29)>>, <<>>)
        /\ Row.state = Seconds(Lease)
    [] matched \in 1..3 ->
        LET boot == <<<<Lease - 1, 999999999>>, Seconds(Lease), <<Lease, 1>>>>[matched]
        IN /\ Observed("Sample", <<boot, <<0, 1000000>>>>, <<>>)
           /\ Row.state = IF boot[1] < Lease THEN TraceLog[1].state ELSE Seconds(0)
    [] matched \in 4..7 ->
        /\ Observed("Control", Seconds(matched - 3), <<>>)
        /\ Row.state = <<>>
    [] OTHER ->
        /\ Observed("SharedWriter", Seconds(5), <<>>)
        /\ Row.state = "ObserverLag"
        /\ \A i \in 6..8 : TraceLog[i].event.value[1] <= TraceLog[i-1].event.value[1] + 2
        /\ Row.event.value[1] <= TraceLog[8].event.value[1] + 2

RenewalsSpec == (Init /\ matched = 0) /\ [][Consume /\ RenewalRow /\ UNCHANGED vars]_<<vars, matched>>
StallSpec == (Init /\ matched = 0) /\ [][Consume /\ StallRow /\ UNCHANGED vars]_<<vars, matched>>

\* Separate process pairs per allocation and cut. Each route identifies
\* boot, mapping, owner, pair, profile and input frame size. Forward is a
\* service issue, with no inference about the downstream socket.
ServiceRoute(boot, m) == <<boot, m, 9, m, 999, 5, 37>>
SettlementRow ==
    LET pool == IF matched < 4 THEN "Relay(7)" ELSE "Transit(7)"
        returned == matched % 4 >= 2
        n == 2 * 37 * (IF returned THEN 2 ELSE 1)
        funded == <<n, n, 0, 0, 0>>
        stranded == <<n, 0, 0, 0, n>>
        hold == <<"Hold", 1, n>>
    IN IF matched % 2 = 0
       THEN /\ Observed("Writer", <<pool, IF returned THEN "return" ELSE "hold", funded,
                                   <<ServiceRoute(1, 1), ServiceRoute(1, 2)>>,
                                   <<"Denied", "Denied", "Busy", "Exhausted">>>>,
                        IF returned THEN <<hold, <<"Cancel", 1, n>>, "Stale">> ELSE <<hold>>)
            /\ Row.state = <<>>
       ELSE LET crash == IF returned THEN <<>> ELSE <<<<"Crash", 1, n>>>>
                recovery == IF returned THEN funded ELSE stranded
                issues == <<<<"Hold", 2, n>>, "Stale", <<"Forward", 2, n>>,
                             <<2, 0, 37, 37>>, <<2, 1, 37, 37>>>>
            IN /\ Observed("Successor", <<pool, "SIGKILL", "Storage", crash, recovery, ServiceRoute(2, 2)>>,
                           IF returned THEN issues ELSE <<"Exhausted", "Stale">>)
               /\ Row.state = IF returned THEN <<n, 0, 0, n, 0>> ELSE stranded

SettlementSpec == (Init /\ matched = 0) /\ [][Consume /\ SettlementRow /\ UNCHANGED vars]_<<vars, matched>>

\* Per-contact QUIC counters include validation and retransmission.
\* Offsets on the same stream are independent observations in both directions.
MigrationRow ==
    LET i == matched + 1
        counts == Row.event.value[3]
        drops == Row.event.value[2]
        offset == 4096 * <<0, 1, 1, 1, 2, 2, 2, 3>>[i]
    IN /\ Observed("Traffic", <<"true", drops, counts>>, <<>>)
       /\ Row.state = <<offset, offset>>
       /\ Len(counts) = 3
       /\ IF i < 3 THEN drops = 0 ELSE drops > 0
       /\ IF i > 3 THEN drops = TraceLog[3].event.value[2] ELSE TRUE
       /\ \A j \in 1..3 :
            LET c == counts[j]
                base == IF i = 1 THEN <<c[1], 0, 0>> ELSE TraceLog[i-1].event.value[3][j]
                active == <<2, 2, 2, 0, 1, 0, 3, 3>>[i]
            IN /\ Len(c) = 3 /\ c[1] = IF j = 1 THEN "Transit" ELSE "Direct"
               /\ c[2] >= base[2] /\ c[3] >= base[3]
               /\ (c[2] = base[2]) = (c[3] = base[3])
               /\ IF active = j
                  THEN c[3] - base[3] >= (IF i \in {2,5,8} THEN 4097 ELSE 1200)
                  ELSE IF j = 1 /\ i \in {3,6} THEN TRUE ELSE c = base

MigrationSpec == (Init /\ matched = 0) /\ [][Consume /\ MigrationRow /\ UNCHANGED vars]_<<vars, matched>>

\* Each window ends before the next hold, including any expiry at that
\* boundary. Balances follow two legs and two funded attempts per frame.
PressureRow ==
    LET shared == matched >= 7
        tick == matched % 7
        bulk == 4 * 49153
        cap == 4 * 49152
        budget == bulk + 5 * cap
        stalled(t, cells) == <<"Bulk", t, 1, cells, bulk \div 4, 2, Seconds(6), Seconds(5)>>
    IN CASE tick = 0 ->
        /\ Observed("Writers", <<IF shared THEN "true" ELSE "false", budget, 2, 2, bulk, cap,
                                 bulk, 1, "Full", "Exhausted", "Exhausted">>,
                    <<<<"Hold", Seconds(0), 1, bulk, budget-bulk, bulk, 0, 0>>, stalled(Seconds(0), 1)>>)
        /\ Row.state = <<>>
    [] tick <= 5 ->
        LET id == tick + 1
            now == Seconds(tick)
            timer == Seconds(id)
            ready == Seconds(IF shared THEN 5 ELSE 0)
            last == <<tick, 999999999>>
            retry == <<tick, 250000000>>
            used == IF shared THEN 0 ELSE (tick-1)*cap
            free == budget - bulk - cap - used
            cell(t, left) == <<"Control", t, id, 2, cap \div 4, left, timer, ready>>
            issue(t, n) == <<"Issue", t, id, n, cap \div 4>>
            paid == <<<<"Forward", now, id, cap, free, bulk, used+cap, 0>>, issue(now, 1)>>
            actions == CASE tick = 5 -> paid
                         [] shared -> <<stalled(now, 2), stalled(last, 2),
                                       <<"Cancel", timer, id, cap, free+cap, bulk, used, 0>>>>
                         [] OTHER -> paid \o <<stalled(now, 2), cell(retry, 1), issue(retry, 2),
                                        <<"Limited", last, id, 250000000, "Stale", "RateLimited">>,
                                        stalled(last, 1)>>
        IN /\ Observed("Window", <<"Hold", now, id, cap, free, bulk+cap, used, 0>>,
                       <<<<"Backpressure", now, tick, cap>>, cell(now, 2)>> \o actions)
           /\ Row.state = <<>>
    [] OTHER ->
        LET windows == SubSeq(TraceLog, matched-4, matched)
            paid == SelectSeq(windows, LAMBDA w : w.actions[3][1] = "Forward")
            beats == <<0>> \o [i \in DOMAIN paid |-> paid[i].actions[4][2][1]]
            gaps == {beats[i+1] - beats[i] : i \in DOMAIN paid}
            longest == CHOOSE g \in gaps : \A h \in gaps : h <= g
            spent == Len(paid)*cap
            refund == budget - spent
        IN /\ Observed("Shutdown", <<Len(paid), Seconds(longest), Seconds(2),
                                     IF longest > 2 THEN "true" ELSE "false">>,
                       <<<<"shutdown", Seconds(5), 2, 6, 1, 1>>,
                         <<"Cancel", Seconds(5), 1, bulk, refund, 0, spent, 0>>>>)
           /\ Row.state = <<"Ok", 2, 0, 0, "Stale", "Stale", refund, refund, 0, spent, 0>>

PressureSpec == (Init /\ matched = 0) /\ [][Consume /\ PressureRow /\ UNCHANGED vars]_<<vars, matched>>

\* Milliseconds plus residual nanoseconds, relative to validation. Each
\* promotion time is the first eligible decision on the scripted inputs.
Ms(n) == <<n, 0>>
JustBefore(n) == <<n-1, 999999>>
Measured(seed, at, path, rtt, ppm, losses) ==
    LET eligible == <<4000, 2500, 2400, 16500, 25500, 2500>>[seed-1400]
        mandatory == seed = 1402 /\ at = Ms(eligible + 15000)
        move == IF mandatory THEN <<<<"Moved", 0, 3>>>>
                ELSE IF at = Ms(eligible) THEN <<<<"Moved", path, 2>>>> ELSE <<>>
    IN /\ Observed("Progress", <<seed, at, path, rtt, ppm, losses>>, move)
       /\ Row.state = <<>>

Sample(seed, at, path, rtt) == Measured(seed, at, path, rtt*1000000, 0, 0)
StreamEcho(seed, bytes) ==
    LET at == Row.event.value[2]
        previous == TraceLog[matched]
    IN /\ Observed("Echo", <<seed, at>>, <<>>)
       /\ Len(previous.actions) = 1 /\ previous.actions[1][1] = "Moved"
       /\ at[1] > previous.event.value[2][1] /\ at[2] \in 0..999999
       /\ Row.state = <<bytes>>

SelectionRow ==
    LET i == matched
    IN CASE i = 0 -> Sample(1401, Ms(0), 0, 20)
    [] i \in 1..9 ->
        Measured(1401, Ms(500*(i-1)), 1,
                 IF i <= 2 THEN 40000000 ELSE IF i \in {4,6} THEN 14000001 ELSE 14000000, 0, 0)
    [] i = 10 -> StreamEcho(1401, 4096)
    [] i = 11 -> Sample(1402, Ms(0), 0, 20)
    [] i \in 12..18 ->
        LET at == CASE i = 17 -> JustBefore(2500) [] i = 18 -> Ms(2500) [] OTHER -> Ms(500*(i-12))
        IN Measured(1402, at, 1, IF i < 15 THEN 19000000 ELSE 18999999, 0, 0)
    [] i = 19 -> StreamEcho(1402, 4096)
    [] i \in 20..21 -> Sample(1402, IF i = 20 THEN JustBefore(17500) ELSE Ms(17500), 0, 50)
    [] i = 22 -> StreamEcho(1402, 8192) /\ Row.event.value[2] = <<17503, 145829>>
    [] i = 23 -> Sample(1403, Ms(0), 0, 700)
    [] i \in 24..25 -> Sample(1403, Ms(500*(i-24)), 1, 600)
    [] i = 26 -> Observed("Short", <<1403, Ms(750), 1, 1199>>, <<"NoProgress">>) /\ Row.state = <<>>
    [] i \in 27..31 ->
        Sample(1403, <<Ms(1200), Ms(1700), Ms(2200), JustBefore(2400), Ms(2400)>>[i-26], 1, 600)
    [] i = 32 -> Sample(1404, Ms(0), 0, 20)
    [] i \in 33..34 -> Sample(1404, Ms(14500*(i-33)), 1, 10)
    [] i = 35 -> Observed("Duplicate", <<1404, Ms(14500), 1>>, <<"Stale">>) /\ Row.state = <<>>
    [] i = 36 -> Sample(1404, JustBefore(15000), 0, 20)
    [] i \in 37..40 -> Sample(1404, Ms(15000+500*(i-37)), IF i = 37 THEN 1 ELSE 2, 10)
    [] i = 41 -> StreamEcho(1404, 4096)
    [] i = 42 -> Sample(1405, Ms(0), 0, 150)
    [] i \in 43..58 ->
        LET phase == (i-43) % 4
        IN Measured(1405, Ms(500*(i-43)), 1, 10000000,
                    IF phase = 1 THEN 100000 ELSE 99999, IF phase = 3 THEN 5 ELSE 4)
    [] i = 59 -> Sample(1405, Ms(8000), 0, 20)
    [] i \in 60..63 ->
        Measured(1405, Ms(8000+500*(i-60)), 1, 10000000, <<3999,4001,3999,4000>>[i-59], 0)
    [] i = 64 -> Observed("Expired", <<1405, Ms(24500), 1, Ms(9500)>>, <<"Stale">>) /\ Row.state = <<>>
    [] i = 65 -> Sample(1405, Ms(24500), 0, 20)
    [] i \in 66..68 -> Measured(1405, Ms(24500+500*(i-66)), 1, 10000000, 4000, 0)
    [] i = 69 -> StreamEcho(1405, 4096)
    [] i = 71 -> Observed("TransitEcho", 1406, <<>>) /\ Row.state = <<4096>>
    [] i = 70 \/ i \in 72..81 ->
        LET n == IF i = 70 THEN 1 ELSE i-70
            us == <<0,33300,66600,133200,266400,532800,1065600,2131200,4131200,6131200,10000000>>[n]
        IN /\ Observed("Attempt", <<1406, <<us \div 1000, (us % 1000)*1000>>>>, <<>>)
           /\ Row.state = IF n <= 9 THEN <<n, n, 1200*n>> ELSE <<>>
    [] i \in 82..90 ->
        LET at == <<0,0,500,600,700,1000,1500,2000,2500>>[i-81]
            incumbent == i \in {82,85,86,88}
        IN Sample(1406, Ms(at), IF incumbent THEN 0 ELSE 1,
                  IF i = 85 THEN 9 ELSE IF incumbent THEN 20 ELSE 10)
    [] i = 91 -> StreamEcho(1406, 8192)

SelectionSpec == (Init /\ matched = 0) /\ [][Consume /\ SelectionRow /\ UNCHANGED vars]_<<vars, matched>>

\* A late client verdict cannot travel back across the writer cut.
ClientsRow ==
    LET trial == matched \div 4
        relay == trial < 4
        pool == IF relay THEN "Relay(7)" ELSE "Transit(7)"
        mode == <<"accepted","wrong","late","drop">>[(trial % 4)+1]
        slot(m) == <<IF relay THEN 2 ELSE 1, 7, 1, m>>
        routes(boot) == <<ServiceRoute(boot,1),ServiceRoute(boot,2)>>
        n == 2*(37+37)
        spent == <<n,0,0,n,0>>
        verdict == IF mode = "wrong" THEN <<"BadFrame">> ELSE <<"Accepted",7,8,9>>
        stale(boot) == <<boot,1,"cancel=Stale","charge=Stale","issue=Stale">>
    IN CASE matched % 4 = 0 ->
        /\ Observed("Provision", <<pool,mode,<<n,n,0,0,0>>,routes(1)>>, <<<<1,n>>,<<slot(1),slot(2)>>>>)
        /\ Row.state = <<999, IF mode = "wrong" THEN 2 ELSE 1>>
    [] matched % 4 = 1 ->
        /\ Observed("Issue", <<<<1,n>>,<<1,1,999,0,37,37>>>>, <<"Stale">>)
        /\ Row.state = <<6,slot(1),3,<<7,8,9>>>>
    [] matched % 4 = 2 ->
        LET lost == mode \in {"late","drop"}
            packet == IF mode = "drop" THEN <<>> ELSE TraceLog[matched].state
        IN /\ Observed("Client", <<lost,packet>>, IF mode = "drop" THEN <<"Absent">> ELSE verdict)
           /\ Row.state = IF lost THEN "Unknown" ELSE verdict[1]
    [] OTHER ->
        /\ Observed("Recover", routes(2), <<stale(2),"Exhausted",stale(3)>>)
        /\ Row.state = <<spent,spent>>

ClientsSpec == (Init /\ matched = 0) /\ [][Consume /\ ClientsRow /\ UNCHANGED vars]_<<vars, matched>>

DirectedRow ==
    LET i == matched + 1
        reply == TraceSeed = 792
        now == Row.event.value[2]
        drops == Row.event.value[3]
        counts == Row.event.value[4]
        request == IF reply THEN <<0,1,1,1,1,1,2>> ELSE <<0,1,1,1,2,2,2,3>>
        response == IF reply THEN <<0,0,0,0,1,1,2>> ELSE request
        payload == CASE i = 2 -> {2}
                     [] i = 5 -> IF reply THEN {4} ELSE {1,4}
                     [] i = TraceLength -> IF reply THEN {3,6} ELSE {3,4}
                     [] OTHER -> {}
    IN /\ Observed("Traffic", <<"true",now,drops,counts>>, <<>>)
       /\ Row.state = <<4096*request[i],4096*response[i]>>
       /\ Len(counts) = 6 /\ Len(now) = 2 /\ now[2] \in 0..999999999
       /\ IF i < 3 THEN drops = 0 ELSE drops > 0 /\ drops = TraceLog[3].event.value[3]
       /\ IF i = 4 THEN LET prior == TraceLog[3].event.value[2]
                        IN now = <<prior[1]+15,prior[2]>> /\ counts = TraceLog[3].event.value[4]
          ELSE TRUE
       /\ \A j \in 1..6 :
           LET c == counts[j]
               before == IF i = 1 THEN <<0,0,FALSE,0,0>> ELSE TraceLog[matched].event.value[4][j]
               blocked == IF reply THEN 5 ELSE 2
           IN /\ Len(c) = 5 /\ SubSeq(c,1,3) = <<IF j <= 3 THEN 1 ELSE 2,1,j \notin {1,4}>>
              /\ c[4] >= before[4] /\ c[5] >= before[5] /\ (c[4] = before[4]) = (c[5] = before[5])
              /\ (j \in payload => c[5] - before[5] > 4096)
              /\ (i = 3 /\ j = blocked => c[5] - before[5] >= 1200)
              /\ (i > 3 /\ j \in {2,5} => c = before)

DirectedSpec == (Init /\ matched = 0) /\ [][Consume /\ DirectedRow /\ UNCHANGED vars]_<<vars, matched>>
OutboundSpec == DirectedSpec
ReturnSpec == DirectedSpec

SettledRow ==
    LET gain == matched < 7
        slot == IF gain THEN matched ELSE matched-7
        probe == gain /\ slot \in 1..5
        now == IF gain THEN IF slot = 6 THEN <<2,508000000>> ELSE <<slot \div 2,(slot % 2)*500000000>>
               ELSE IF slot = 0 THEN Seconds(0) ELSE <<1,20000000>>
        rtt == IF gain THEN <<20,40,40,14,14,14,8>>[slot+1] ELSE 10
        bytes == IF probe THEN 0 ELSE IF ~gain /\ slot = 1 THEN 4 ELSE 4096
        acked == IF slot = 0 THEN 3 ELSE IF slot = 6 THEN 4 ELSE 1
        lost == IF ~gain /\ slot = 1 THEN 3 ELSE 0
        prior == IF slot = 6 THEN 2 ELSE 1
        path == IF gain /\ slot > 0 THEN 1 ELSE 0
    IN /\ Observed("Settlement", <<IF gain THEN 1411 ELSE 1412,slot,now,prior,path,rtt*1000000,
                                   probe,bytes,acked,lost>>, IF slot = 5 THEN <<prior+1>> ELSE <<>>)
       /\ Row.state = IF slot >= 5 THEN 1 ELSE 0

SettledSpec == (Init /\ matched = 0) /\ [][Consume /\ SettledRow /\ UNCHANGED vars]_<<vars, matched>>
=============================================================================
