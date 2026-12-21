--------------------------- MODULE TraceFleetControl ---------------------------
EXTENDS FleetControl, TraceFleet

\* One heartbeat per millisecond and no jitter. A Draw includes the immediate
\* zero jitter sample. Contend requests a CAS, before any PUT is applied.
WatchStep ==
    /\ Consume
    /\ LET times == <<0, 1, 4, 5, 6>>
           now == times[matched + 1]
           healthy == IF matched = 0 THEN TRUE ELSE now <= times[matched] + 2
       IN /\ Observe(2, healthy)
          /\ Observed("Observed", now,
                      <<CASE quiet'[2] = 0 -> "Draw"
                          [] quiet'[2] = Window -> "Contend"
                          [] OTHER -> "Look">>)
          /\ Row.state = <<seen'[2].epoch, seen'[2].holder, seen'[2].progress,
                           Window - quiet'[2]>>

TraceSpec == (Init /\ matched = 0) /\ [][WatchStep]_<<vars, matched>>
=============================================================================
