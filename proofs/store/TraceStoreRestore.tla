---------------------- MODULE TraceStoreRestore ----------------------
EXTENDS StoreRestore, Sequences, Json, IOUtils

Rows == ndJsonDeserialize(IOEnv.TRACE_FILE)
VARIABLE step
Bit(b) == IF b THEN 1 ELSE 0

\* The first returned child is id 1. Compare both visible and durable
\* inventory against that identity, then retry the very same attempt.
Image(row, disk) ==
    /\ row.installed = Bit(disk.man = id[1])
    /\ row.fenced = Bit(disk.export # 0)
    /\ row.packs = Cardinality({i \in 1..Parts : disk.part[i] = id[1]})

Observed ==
    /\ ~Bucket /\ UNCHANGED pre
    /\ CASE step = 1 -> Reserve(1)
         [] step = 2 -> Fence(1)
         [] step = 3 -> FenceSync(1)
         [] step \in 4..6 -> WritePart(1, step - 3)
         [] step = 7 -> WriteMan(1)
         [] step = 8 -> SyncChild(1)
         [] step = 9 -> Unfence(1)
         [] step = 10 -> LastSync(1)
         [] step = 11 -> Return(1) /\ Rows[1].kind = "return"
                         /\ Rows[1].fresh = Bit(id[1] \in done' \ done)
                         /\ Image(Rows[1], vis')
         [] step = 12 -> Cut(FALSE, {}, FALSE) /\ Rows[2].kind = "crash"
                         /\ Image(Rows[2], vis')
         [] step = 13 -> Reserve(2)
         [] step = 14 -> LastSync(2)
         [] step = 15 -> Return(2) /\ Rows[3].kind = "retry"
                         /\ Rows[3].same = Bit(id[2] \in done)

TraceNext == step <= 15 /\ Observed /\ step' = step + 1
TraceOK == Len(Rows) = 3 /\ IF step <= 15 THEN ENABLED TraceNext
                              ELSE ids = 1 /\ done = {id[2]} /\ pc[2] = "end"
TraceSpec == (Init /\ step = 1) /\ [][TraceNext]_<<vars, step>>
=============================================================================
