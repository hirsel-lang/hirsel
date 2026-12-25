// Canonical served provider cell layout shared by all Direct shell translation
// units (`core`, `kernel`, `capabilities`) and Direct dispatch tests.
//
// Common provider header ABI offsets shared with Clock / Random / DirRestrict /
// ResolveGrant / PlaceLinks cells and `kernel/idle.hirsel`:
//   +0  next    (payer-owned provider list link)
//   +8  family  (0x636f7265 for served ports)
//   +56 closed  (0 open, 1 sealed, >=2 withdrawn; atomic CAS at +56)
//   +64 id      (issued provider handle)
//   +72 users   (atomic refcount)
//
// Every slotted port kind (`kind <= 7`: Dir=5, Net=6, Exec=7) shares the exact
// 112-byte `SlottedPort` prefix (`Cell` 88B + `SlotTable` 24B). `occupied_bytes`
// tracks exact live 32-byte slot occupancy (subtracted from `limit` alongside
// `staged_bytes` for O(1) capacity checks), while `extent_bytes` tracks the
// tail-shrunk high-water scan bound for interior-hole iteration.
//
// Per-kind allocation sizes:
//   TerminalPort (kind 8/9): 96 bytes  (Cell + window)
//   ExecPort     (kind 7):   112 bytes (Cell + SlotTable)
//   DirPort      (kind 5):   136 bytes (Cell + SlotTable + dir dlist + dir_rights)
//   NetPort      (kind 6):   184 bytes (Cell + SlotTable + inline 72-byte NetDenials)
struct SlotTable {
    slots: u64,
    occupied_bytes: u64,
    extent_bytes: u64,
}

struct Cell {
    next: u64,
    family: u64,
    kind: u64,
    limit: u64,
    staged_bytes: u64,
    pending: u64,
    parked: u64,
    closed: u64,
    id: u64,
    users: u64,
    held: u64,
}

struct SlottedPort {
    base: Cell,
    table: SlotTable,
}

struct TerminalPort {
    base: Cell,
    window: u64,
}

struct ExecPort {
    base: Cell,
    table: SlotTable,
}

struct DirPort {
    base: Cell,
    table: SlotTable,
    dir_next: u64,
    dir_prev: u64,
    dir_rights: u64,
}

struct NetPort {
    base: Cell,
    table: SlotTable,
    denials: Inline[u64, 9],
}
