------------------------ MODULE TraceWicketClose ------------------------
EXTENDS WicketClose, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step

\* Runner's HTTP/2 request direction, one byte per stream. Odd wire ids
\* map to consecutive opens. END_STREAM finishes the request. Releasing
\* handler credit and receiving the final response retire the two ends.
Exchange(i, offset, n) ==
    LET first == Rows[offset + 1]
        data == Rows[offset + 2]
        last == Rows[offset + 3]
    IN CASE n = 1 -> Open(i)
         [] n = 2 -> Arrive /\ first.kind = "open" /\ first.id = 2 * i - 1
                      /\ first.work = Cardinality(LiveRecvs')
                      /\ first.sending = Cardinality(LiveSends')
         [] n = 3 -> Send(i) /\ data.sent = snd'[i].sent
         [] n = 4 -> End(i, "FIN")
         [] n = 5 -> Arrive
         [] n = 6 -> Arrive /\ data.kind = "fin" /\ rcv'[i].end = "FIN"
                      /\ data.read = rcv'[i].got
         [] n = 7 -> Read(i) /\ data.read = rcv'[i].read
                      /\ data.work = Cardinality(LiveRecvs')
         [] n = 8 -> Retire(i) /\ last.kind = "retire"
                      /\ last.work = Cardinality(LiveRecvs')
         [] n = 9 -> Hear /\ last.sending = Cardinality(LiveSends')

TraceNext ==
    /\ step <= 18
    /\ IF step <= 9 THEN Exchange(1, 0, step) ELSE Exchange(2, 3, step - 9)
    /\ step' = step + 1
TraceOK == Len(Rows) = 6 /\ IF step <= 18 THEN ENABLED TraceNext
                              ELSE LiveSends = {} /\ LiveRecvs = {} /\ back = <<>>
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=========================================================================
