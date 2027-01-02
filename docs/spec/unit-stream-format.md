# Unit stream format

The reader admits the current format under the [replay admission rules](../recording.md#replay).

The layouts below use the encodings in `runtime/hirsel-core-rt/format.hirsel`: `u8`, `u16`,
`u32` and `u64` are little-endian fixed-width integers; `varint` is canonical unsigned LEB128
(at most 10 bytes, no overlong final `0x00`, a 10th byte of at most 1); `bytes` is a `varint`
length followed by that many bytes. A field that breaks its layout, a tag outside its table,
or a byte string with bytes left after its last field is `Corrupt`.

**Blocks.** Every block, in every stream, is:

| field | width | value |
|---|---|---|
| flags | `u8` | 0, `END` 2, `TRUNCATED` 4, `OPAQUE` 8 or `PRUNED` 16 (`OPAQUE` and `PRUNED` are single-block non-root stream tombstones); any other value is `Damaged` |
| magic | 3 bytes | `HTB` |
| stream | `u32` | the stream number: 0 for the root; `1..=u32::MAX-1` for helpers (allocated when a spawn starts, unique in the file, not part of the unit's name); `BLOB_STREAM = u32::MAX` (`0xffff_ffff`) is reserved for content-addressed deduplicated blobs |
| seq | `u64` | this block's index among its own stream's blocks, from 0 |
| len | `u32` | payload length, at most 1 MiB |
| payload | `len` bytes | |
| check | `u64` | xxh3-64, seed 0, over the 16-byte tape id, then the 20 head bytes (flags to len), then the payload |

The head is 20 bytes. The check covers the stream number, so a
block moved between streams fails its check. Each stream's block 0 is its **header block**,
with flags 0 (or `OPAQUE`/`PRUNED` for a tombstone stream); its later blocks hold frames. The
root's header block payload starts with a `u16` format word and holds the tape id every
check uses. Replay accepts 36 (`0x0024`) and 37 (`0x0025`), the Secret-envelope extension.
Other values are `UnsupportedFormat`.

A `GRANT` of kind 11 ends at the kind byte in Format 36. In Format 37 the kind is followed
by a mode (`u8`), entry parameter index (`u16`) and source length `N` (`u32`, 1–1,048,000).
Mode 1 carries a 32-byte salt, `N` encrypted bytes and a 16-byte authentication tag.
Mode 2 carries `N` plaintext bytes. Other modes are invalid. Replay validates the lengths,
index and mode, and authenticates a sealed envelope with the external key before entry.
See [Secret recording policy](../recording.md#secret-recording-policy).

**Offline verification (`hirsel tape verify`, C1–C7).** See [Offline verification](../recording.md#offline-verification) for the CLI contract, peer semantics, and redacted violation witnesses.

**Blob stream (`BLOB_STREAM = u32::MAX`).** Large content-addressed payloads (starting with
`Shared` payloads) are stored once inside the same tape file under the reserved stream
`u32::MAX`, keyed by `SHA-256(kind_byte || body_bytes)`:

- `BlobStart` (`0x01`): `digest: [u8; 32]`, `kind: u8` (`RawBytes` 0, `SharedPayload` 1),
  `total_len: varint`, `first_chunk: bytes` (up to 64 KiB).
- `BlobChunk` (`0x02`): `chunk: bytes` (continues the open blob in `BLOB_STREAM` sequence order
  until `total_len` bytes are received).

A duplicate digest in `BLOB_STREAM`, an unexpected `BlobChunk`, or a blob left incomplete when
stream 0 has ended is `Damaged`. Every blob read re-verifies its SHA-256 digest. A
`BlobKind::SharedPayload` body is self-describing: `flat_bytes: varint`,
`owner_row_count: varint`, `[offset, kind, elem_size, elem_align]` (`4 × varint` per row),
and the payload's `CanonicalValue`. Keeping per-receiver nested handle ordinals in the
referencing `Shared` snapshot means N-way fan-out writes one blob.

**Helper stream header.** A helper stream's header block payload is:

| field | width |
|---|---|
| parent | `u32`: the parent's stream number |
| spawn index | `u64`: the helper's 0-based index among its parent's `UNIT_SPAWN`s that started |
| entry | a carrier (below) holding the entry |

The length-prefixed first chunk ends the header payload. Any remaining entry bytes
occur in `DATA` frames at the start of the stream's following blocks, before any other frame. The joined entry is:

| field | width |
|---|---|
| descriptor | `bytes`: `f`'s [code identity bytes](programs.md#prog-9-code-descriptors), version byte `0x03` first |
| `n` | `u64` |
| bound | `u8` 0 when the helper received no step bound; `u8` 1 followed by the bound as a `u64` |
| `x` | a value (below) |

**Carriers.** A field that can outgrow one chunk is a **carrier**, laid out as an `Exec`
`GRANT` frame lays out its profile snapshot: a `varint` total length `T`, then a `bytes`
first chunk of 1 to `min(T, 65536)` bytes. Each `DATA` frame (head `0x09`, then a `bytes`
chunk of 1 to 65536 bytes) that follows adds its chunk, until `T` bytes are held; no other
frame comes between, and a chunk that passes `T` is `Corrupt`. The writer fills every chunk
to 64 KiB but the last. The carrier's fields are read from the joined `T` bytes, never from a
chunk. The carriers are a helper's entry, every `TAKE` body and a helper's `END` outcome. A
helper end's survivor list is inside its `TAKE` body, so it continues with the body.

**Values.** A value that crosses units, `x`, an item, a returned item, a helper's result
or a `Shared` payload, is:

| field | width |
|---|---|
| plain | `bytes`: the value's inline bytes at the receiving type's layout, with padding and every owner word (each sequence carrier, handle word, capability word and function word) written as zero bytes |
| part count | `varint` |
| parts | each a part tag `u8`, then: 0 **sequence**: `bytes`, the elements in index order at their layout, their padding and owner words zeroed; 1 **handle**: a snapshot (below); 2 **function**: `bytes`, the function's identity bytes |

Parts come in owner order: the value's owner words by ascending offset, and each sequence's
part is followed at once by the parts of the owner words inside its elements, element by
element, before the next owner word of the value that holds the sequence. Padding crosses
as zero, including any bytes outside a variant's tag and active fields. A variant is its tag,
in the plain bytes where its layout puts it, then its active case as a record of that case's
fields: each owner word of that case (a sequence, client, socket, `Shared` holder, `Secret[Bytes]`,
capability or function word) gets a part, and nothing of another case does. The `cross`
descriptor lists each case's owner words and padding behind a guard row that names the case
by its tag word, both inline and in sequence elements. A variant laid out in the niche of one
of its owner words keeps its case in the plain bytes: a sequence's capacity is written as
zero, which is outside its niche, and a `Shared` holder word of the case that holds it is
written as 1, the first value past the null niche, so that zero still names the other case.
A Media row names the owned word of a `KeyShare`, `Schedule`, `Sealer`, `Opener` or
`HeaderMask`. It gets one handle part, and the native word is zeroed in the inline bytes.
The format reads a
value without its type. Matching the parts to the receiving type's owners, their kinds and
each sequence's length as a multiple of its element size, is the replay's: a mismatch is
`Diverged(Take)` in a `TAKE` and `Diverged(Op)` at position 0 in an entry, as for a
descriptor that does not resolve.

A value's **canonical form** is its bytes as above with each snapshot's ordinal field left
out, at every depth. The sender cannot know the ordinals the receiving stream allocates, so
the arguments of `UNIT_SPAWN`, `CONN_SEND` and `CONN_TRY_SEND` hash the canonical form, and
stream-agreement checks compare a sent item with the canonical form of the item taken.

**Snapshots.** A snapshot is its kind tag `u8` (above), its object ordinal in the
receiving stream as a `varint`, then:

| tag | body |
|---|---|
| 0 `Client` | inbox stream `u32`; connection ordinal `varint`; `cap` `u64`; room `b` `u64`; item logical size `u64`; item flat bytes `u64`; owner row count `varint`, then per row its offset, kind, length and stride as 4 `varint`s |
| 1 `Shared` | home stream `u32`; node ordinal `varint`; `blob_digest` `[u8; 32]` (SHA-256 of a `BlobKind::SharedPayload` entry in `BLOB_STREAM`); outside canonical form, `nested_count` `varint` followed by `nested_count` receiver ordinals (`varint`) in canonical pre-order DFS for any handles nested inside the payload |
| 2 `Socket` | direction `u8` (0 made by `CONNECT`, 1 by `ACCEPT`); peer address, 19 bytes as a `LISTEN` delivery writes one; local port `u16` little-endian, the bound port of the listener that accepted it ([TLS-9](tls.md#tls-9-server-handshake)'s `TlsClient` rules read it), 0 for a `CONNECT`'s socket and nonzero there `Corrupt`; TLS `u8` 0, or 1 followed by the `TLS_CONNECT` success payload as `bytes`; state `u8`, bit 0 end of stream received and bit 1 reset received, as the sending unit's stream showed them (sockets that cross, above), other bits `Corrupt`; peer address for `CONNECT` the address it named |
| 3 `Listener` | direction `u8`, always 0, any other value is `Corrupt`; bound address, 19 bytes |
| 4 `UdpSocket` | direction `u8`, always 0, any other value is `Corrupt`; bound address, 19 bytes; peer `u8` 0, or 1 followed by the connected address, 19 bytes |
| 5 capability | grant kind `u8` as the `GRANT` frame writes it (`Dir` 0, `Net` 1, `Clock` 2, `Random` 3, `Stdout` 4, `Stderr` 5, `Stdin` 6, `Env` 7, `Process` 8, `Tasks` 9, `Exec` 13, `Cred` 14; a `random_tape` cell is `Random`; any other kind is `Corrupt`); then `bytes`: for `Net` its rule count `varint` and rules as the header's grant snapshot writes them after the `Net` kind byte, where the count may be 0 (a narrowing can keep no rule); for `Env` its record as the header writes it after the `Env` kind byte; for `Cred` its record after its kind byte; for `Exec` the profile snapshot; for `Dir` its read-only byte; for `Stdin`, `Stdout` and `Stderr` the terminal byte; for every other kind nothing |
| 6 virtual capability | grant kind `u8`, as for tag 5; home stream `u32` |
| 7 `Secret[Bytes]` | designation: origin kind `u8`, stream `u32`, ordinal `varint`; canonical policy text `bytes` |
| 8 `KeyShare` | media origin (below); group `u8` (`X25519` 0, `P256` 1, `P384` 2) |
| 9 `Schedule` | media origin; profile; side `u8` (`Client` 0, `Server` 1, imported send 2, imported receive 3); stage `u8` (handshake 0, `Application` 1); send generation `u64`; receive generation `u64`; retired spaces `u8`, bit `i` for space `i`; exported `u8` (1 once `srtp` was called on it); ledger count `varint`, then per issued domain of a current send epoch its space `u8` and domain `u64`, sorted by space then domain. An SFrame sending schedule continues with the first KID `u64` and the width of the KID block in bits `u8` |
| 10 `Sealer` | media origin; profile; space `u8`; domain `u64`; `floor` `u64`; sealed `u8` 0, or 1 followed by the highest sealed counter `u64` |
| 11 `Opener` | media origin; profile; space `u8` |
| 12 `HeaderMask` | media origin; profile; space `u8`; `local` `u8` |
| 13 homed capability | grant kind `u8`, currently 2 (`Clock`); home stream `u32`; nonzero home object ordinal `varint` bounded by `u32` |
| 14 served Dir | home stream `u32`; nonzero mount ordinal `varint`; name: `u8` 0 for the mount's root, 1 followed by the nonzero server handle id `varint` of a Dir the home derived through the port before the mount crossed, or 2 followed by the stream `u32` and nonzero object ordinal `varint` that derived it through a crossed Dir (`OPEN_DIR` or `MKDTEMP`), other values `Corrupt`; access byte 0 for writable or 1 for read-only |
| 15 marker capability | grant kind `u8` (`Foreign` 11 or `Telemetry` 15); entry requirement slot index `varint` |
| 16 `Publisher` (`POSTED_PUBLISHER`) | home stream `u32`; nonzero home register ordinal `varint`; nonzero `current_version` `varint`; `flat_bytes` `varint`; owner row count `varint`, then per row 4 `varint`s |
| 17 `Reader` (`POSTED_READER`) | home stream `u32`; nonzero home register ordinal `varint`; `flat_bytes` `varint`; owner row count `varint`, then per row 4 `varint`s |

A **profile** is two bytes: the family `u8` (`Quic` 0, `Dtls13` 1, `Tls13` 2,
`QuicMultipath` 3, `dtls12` 4, SRTP 5, `quic_initial` 6, SFrame 7), then the suite `u8`, the case's
index in its declared order in `Suite13`, `Suite12`, `SrtpProfile` or `SframeSuite`, and 0 for
`quic_initial`. A space is its case index in `Space`'s declared order (`Initial` 0 to
`Rtcp` 4). The stage is 0 for Initial and handshake schedules and 1 once the application
space is installed, or for SRTP and SFrame. SFrame uses the Application space and uses its
KID as the ledger domain and the sealer's domain. Its generation advances by the number
of ratchet steps, in the imported direction. The sending block is part of the schedule
snapshot because it determines which KIDs the receiver can issue.

A **media origin** is the creating stream `u32` followed by its delivery position
`varint`, counted as verdicts count it. If there was no delivery, position zero is
followed by the primary kind 3 charge ordinal `varint`. This names a virtual Random's
`KeyShare`, a `quic_initial` schedule and other locally derived objects without a made-up
delivery. For a sealer, the primary charge is the cipher charge. The object's origin
and the names of its charges remain the same across crossings.

An arriving media object gets a new object ordinal in the receiving stream. Subsequent
media capture arguments refer to it as the ordinal `u64` followed by byte 3, disjoint
from a delivery position and the two members of a sealer pair. An agreement's share
operand uses origin kind 2 and the receiving ordinal `u64`. This applies even if the
object was constructed virtually. A refused send keeps its sending unit's name. A key object made outside a recorded unit has no origin to write and cuts the recording that encounters it.

A capability (tag 5) that arrives gets its new ordinal in the receiving unit, and its later
operations there belong to that unit, on that ordinal. If the same word arrives again, the
latest ordinal is the one used. An `Env` is read through the run's own grant wherever it is
used, so it gets an ordinal but no operation names it. A `Cred` is rebound to the receiving
unit's ordinal, so a fetch through it is written in that unit's stream. A `Net` that arrives
on replay checks its operations against the rules its snapshot holds. A narrowed `Exec`,
whose profile no snapshot holds, is a capability of virtual construction (tag 6) whose home
is the unit that narrowed it; a unit it reaches keeps that home when it sends it on. The
recording unit that takes it gets its profile from the cell that recorded the narrowing,
so its spawns and further narrowings there are checked against the narrowed profile; a
`SPAWN` through it is an issue and a delivery as through any `Exec`. A narrowing is
recomputed, not written, and tag 6 holds no profile, so replay refuses an arriving
capability of virtual construction.

Each successful `provide.clock` assigns a home object ordinal to the cell generation
it created. Capture checks that generation before the Clock crosses. The first
arrival of that home identity in a Unit assigns its next object ordinal. Later
arrivals of the same identity reuse that binding, including a return to the
home Unit. The snapshot contains neither clock values nor timer tokens. During
capture every alias uses the same cell and its registration order. A replay
binds arrivals to the receiving Unit's tape provider. Reads, sleeps, channel
deadlines and the home hand's idle query use their local stream's outcomes and
ordered wakes. An uncrossed served operation with a clock made in its own Unit
recomputes its deadline arm from the local hand's advances. A wait already
parked when an alias crosses stays registered with its original task and
follows that task's stream. The snapshot grants no
`ClockHand`, OS clock or other live provider. A value holding any other
unsupported capability of virtual construction ends the stream at that value.

**`TAKE` frames.** Kind 14 uses the pump bit for the take-point kind and clears the
task bit. The head is followed by these fields in order:

| field | width |
|---|---|
| gap | `varint` event gap, as for `WAKE` |
| count | `varint`: the take point's count |
| body | a carrier holding the arrival tag `u8` and the fields below |

| tag | arrival | fields after the tag |
|---|---|---|
| 0 | item | inbox ordinal `varint`; sender stream `u32`; per-`(sender, inbox)` FIFO `send_seq` `varint`; the item as a value |
| 1 | close | inbox ordinal `varint` |
| 2 | seal answer | connection ordinal `varint` |
| 3 | settlement | the send's `ISSUE` position `varint`; outcome `u8`: 0 `Accepted` followed by `send_seq` `varint`, 1 `Closed` and the returned item as a value, 2 `Withdrawn` and nothing |
| 4 | helper end | helper ordinal `varint`; outcome `u8`: 0 a result and the result as a value, 1 `Failed` and its causes, 2 `Cancelled` and its causes; residual `varint`, at most the grant the owner took; run grants `varint`, the bytes of the helper's run grants the owner keeps charged through its own end; survivor count `varint`, then the survivors in ascending (kind, origin kind, stream, ordinal, amount) order |
| 6 | last release | making stream `u32`; connection ordinal `varint` in that stream; retained header `u64`; unused room `u64` |
| 7 | shared release | home stream `u32`; node ordinal `varint` |
| 8 | cancel | nothing |
| 9 | refund | counted `u8`: 0 a plain refund, 1 the release of a counted charge, any other `Corrupt`; limit ordinal `varint`; amount `u64` |
| 12 | posted read | nonzero reader ordinal `varint`; home stream `u32`; nonzero home register ordinal `varint`; kind `u8` (`Read` 0, `Item` 1, `Missed` 2, `Empty` 3, `Closed` 4, `Start` 5); nonzero `number` `varint`: the count of values missed for `Missed`, the newest version for `Start`, the reader's position for `Empty` and `Closed`, otherwise the version read; `blob_digest` `[u8; 32]` of the value (`Read` and `Item` only); nonzero `repeat_count` `varint`; nested handle count `varint` and receiver ordinals `varint` (`Read` and `Item` only) |
| 13 | posted release | home stream `u32`; nonzero home register ordinal `varint` |
| 14 | pool turn | home stream `u32`, the stream of the unit that first shared the pool; nonzero pool ordinal `varint` in that stream; turn `varint`, counted from 0 for each pool; items or permits available after the turn `varint` |
| 15 | posted turn | home stream `u32`, nonzero register ordinal `varint` in that stream, turn `varint` counted from 0 per register, operation `u8`, number `varint`. Reader creation (0), publish (1), read (2) and item (3) give the version. Missed (4) gives the count. Empty (5), closed (6) and publisher drop (7) give zero. |

- **Causes** are a count `varint` of at least 1, then each cause of the chain, primary
  first: its kind `u8` in `CauseKind`'s declared order (`Overflow` 0 to `Stack` 8), its
  site `u64`, then for `Fail` its message as `bytes` and the message's `String` capacity
  as a `varint` (0 for static text, which no limit pays for; the owner's join admits a
  message of that capacity, so its replay charges what the run did), for `Capacity` its requested and
  available bytes as two `u64`s, and nothing for the others.
- A **survivor** is its kind `u8` (connection 0, `Shared` node 1, `Secret[Bytes]` designation 2,
  key object 3, agreement registry entry 4, `UdpSocket` pool 5, group queue 6, sealed bytes
  7, `Posted` register root 8), then for kinds 2 and 7 the designation's origin kind `u8`, then the stream `u32` that
  names it, its ordinal `varint` and its amount `u64`. The stream is the one that made the
  survivor, or its home: for kinds 0, 1, 5, 6 and 8 the stream whose object ordinal it is, for
  kinds 2 and 7 the designation's stream, and for kinds 3 and 4 the stream of the unit that
  admitted the charge. A helper passes up charges it kept from its own helpers, so that
  stream need not be the helper's. The ordinal is the object ordinal in that stream, for
  kinds 2 and 7 the designation's ordinal there, and for kinds 3 and 4 the charge's number
  among the key object and registry entry charges that unit admitted, from 0 in its own
  order. Each charge of [packet ciphers and key
  agreement](tls.md#tls-8-packet-ciphers-and-key-agreement)'s table is numbered, so a
  sealer's cipher and domain ledger are two names, and a charge admitted for a construction
  later refused takes its number too. The count is taken in record and replay alike, as a
  unit's seal count is. A delivery position would not do: a key object of a virtual
  `Random`, a `quic_initial` schedule and every object derived from a schedule of one have
  no delivery, and one delivery can admit several charges. A later `last release`, `shared
  release`, `RETIRED` or refund then names one survivor, however many helper levels it
  passed through. Any other kind is `Corrupt`. The owner that keeps a kind 2, 3, 4 or 7
  survivor is its paying unit from then on, and takes its refund as above. Every designation
  narrowed from sealed bytes keeps their origin, so two narrowed designations of the same
  bytes are two kind 2 survivors with one name, each with its own amount. A kind 5 survivor
  is a socket's pool (a group's intake included) and a kind 6 survivor a group member's
  queue; the owner that keeps one records its later `RETIRED`. A survivor lists only the
  charges the owner took over at the end take: one released between the helper's end and the
  take is not a survivor.
- A settlement's position must name a `CONN_SEND` `ISSUE` of this stream that is still
  outstanding. The settlement completes it, as a `DONE` would, and its task may issue
  again. Any other position is `Corrupt`.

**Ordered frames.** Each unit orders `ISSUE`, `DONE`, immediate operations
(including the host-issued UDP close), `WAKE`, `CANCEL`, each expanded `CHOOSE`, `GRANT`, `OBSERVE`, `END`,
`WAIT`, `RETIRED`, `TAKE` and `TURN`. Each has its own logical position.
The [independent handle drops](../recording.md#what-a-recording-holds) are the exception among
immediate operations. Each matches once by operation, object and part.
A `DATA` chunk continues its carrier. A `REPEAT` expands only consecutive choices.

The low nibble of the frame head is the kind. Bit `0x40` marks an input applied at
a scheduler pump. It is clear on a dispatch, an independent drop, `REPEAT` or
`DATA`. Bits outside the kind, pump and task (`0x10`) fields are invalid. For
`TAKE` and `RETIRED`, a clear pump bit denotes an in-operation fold and a set bit
denotes a scheduler pump. A `RETIRED` appends the current in-operation take-point
count as a `varint` after its pool id. A `WAKE` names the task's current arm.
After its gap and optional task id it carries a reason byte, readiness 0 or
deadline 1. A deadline wake expires the arm. An operation result uses its own frame.

**`OBSERVE` frames.** Kind 8 carries an event gap `varint`, optional task id as
for `TURN`, phase `u8` (admission 0, wait 1, issue 2, resume 3, abort 4,
delivery 5, stamped entry 6), and query `u8`. Its remaining fields are below.
The task is the operation's owner, including at a pump. A pump observation on a
pending call selects that call's indicated callback at that stream position. A callback
already entered for a recorded input consumes its observations in place. A turn
observation matches only when the task reaches the read. The pump bit identifies
whether the scheduler applied the input between turns. Each observation updates
the stream's ordered-frame gap base and consumes no program event or take point.
It opens no pending issue. For a head stamp the entry descriptor is the operation
identity.

| Query | Fields in wire order | Supplied answer |
|---|---|---|
| 0, deadline | Enclosing operation code `u8`, clock object ordinal `varint`, deadline in the clock's domain `u64`, answer `u8` | 0 passed, 1 pending on a timer, 2 pending on provider readiness. Replay never converts a host epoch or polls a host clock. |
| 1, handle reservation | Enclosing operation code `u8`, requested handle count `varint`, answer `u8` | 0 exhausted, 1 reserved. Replay gives a successful reservation private handles and uses the tape's object ordinals for their recorded operations. |
| 2, buffer alignment | Enclosing operation code `u8`, required alignment in bytes `varint`, answer `u8` | 0 unaligned, 1 aligned. The tested address stays outside the tape. |
| 3, head boot stamp (PLANNED) | Entry code descriptor as `bytes`, head boot nanoseconds `u64` | The value belongs to the participating call received by this task at this position. Only phase 6 carries query 3, and phase 6 requires query 3. |
| 4, local clock registration inside a supplied provider | Enclosing operation code `u8`, clock object ordinal `varint`, deadline `u64`, action `u8` | 0 install, 1 retire. Apply the indicated change to the task's local clock arm. An implicit removal in the ordinary local clock transition consumes no frame. |

Both clock rows use the local object number allocated at construction or arrival.
A clock registration in an opaque callback can precede its enclosing `OP`, `ISSUE` or
`DONE`. Match it against the operation being evaluated or resumed. Undefined tags,
answers or phase 6 combinations are `Corrupt`.

**`TURN` frames.** Kind 15 carries the event gap as a `varint`. A block's first
task id or a changed id sets bit `0x10` and writes the task id as a `varint`
after the gap. A repeated id takes no bytes. Bit `0x20` is the **slice bit**: the task that
ran before this selection gave up its turn at a slice end. The bit on any other kind is
`Corrupt`.

**Unit operations.** `UNIT_SPAWN`, `CONN_SEND`, `CONN_TRY_SEND` and `UNIT_CANCEL` are
operation codes 164, 165, 166 and 167 of `ISSUE`, `DONE` and `OP`, in
`hirsel_core_ids::host_op`, whose table refuses a duplicate code (162 and 163 are
`SCHEDULE_SPACE_INFO` and `SCHEDULE_SEALER_PAIR`). Their frames use the standard `ISSUE` and
`OP` encoding, task bit included. Their `Out` holds only the status, which is `OK` (0), and the
`value` `varint`: no error, written count or payload. Any other status or value is
`Corrupt`.

| code | operation | frame | object | args | `Out` value |
|---|---|---|---|---|---|
| 164 | `UNIT_SPAWN` | `OP` | 0 | `Args` over the length-prefixed descriptor `bytes`, `n` as a `u64` and `x` in canonical form | the helper's stream number |
| 165 | `CONN_SEND` | `OP`, or `ISSUE` for a send that waits (followed by `inbox_stream u32` and nonzero `conn_ordinal varint`) | client ordinal | `Args` over the item in canonical form | 0 `Accepted`, 1 `Closed`, followed by `inbox_stream u32`, nonzero `conn_ordinal varint`, and `send_seq varint` (0 when value != 0) |
| 166 | `CONN_TRY_SEND` | `OP` | client ordinal | as 165 | 0 `Accepted`, 1 `Full`, 2 `Closed`, followed by `inbox_stream u32`, nonzero `conn_ordinal varint`, and `send_seq varint` (0 when value != 0) |
| 167 | `UNIT_CANCEL` | `OP` | the helper handle's ordinal | the empty literal | 0 |

A virtual clock's `CLOCK_IDLE` follows a wait for quiescence. Its `OP` outcome
stores `written` as a presence `varint`: 0 for `None` with `value` 0, or 1 for
`Some(value)` with the next monotonic deadline. A failed operation has no deadline.

A served Dir's `PORT_NEXT` is an `ISSUE` and a `DONE`. The issue's literal arguments
are empty for a parked wait and hold byte 1 for a synchronous take whose `DONE`
immediately follows. A `DONE` at quiescence holds status `OK` and zero `value`,
`written` and total payload length. Cancellation uses `ABORTED` and the same three
zeros. A withdrawn mount uses `ERROR` tag 255, code 0 and the same three zeros.
Delivery of a call or a released notice holds status `OK`, the call id as `value`,
and `written` 1. The carrier starts with nine little-endian `u64` call words.
The operation determines the lengths of its two caller input fields. The fields
follow the words in order. Rename's separator and uninitialized spare room are
absent. The carrier stores a total length `varint`, the first `bytes` chunk, and any
`DATA` continuations. The first chunk holds all nine words whenever a call is present.

Replay keeps the words and input bytes in a private held call. `CALL_WORD` reads
the words without a frame. A payload read, fill, reply or drop checks an `OBSERVE`
at its operation point, phase `Issue`. Observation kind 5 holds the mount's home
object ordinal and call id as varints, then an action byte (payload 0, fill 1,
reply 2, drop 3), `Args`, and a result. The arguments cover the payload field,
maximum and spare room, the fill input and port match, or the reply tag, six
words and port match. A drop uses empty arguments. Result 0 means settled.
Result 1 is success and carries one varint, nonzero only for the fill byte count.
Result 2 is a Capacity refusal and carries the requested and available room as
varints. Result 3 means the reply failed the server. An observation of settlement
invalidates the call's input fields and keeps its operation words until reply or
drop consumes the call.

An explicit close of a recorded served File uses `CLOSE` with literal byte
`0x70`. It stays in the sequential stream and may park. Dropping a served File
or Entries issues `RELEASE`. The mount's stream delivers its Released notice
through `PORT_NEXT` in port order.

Any Dir of a mount crosses, the root or a derived one. When the mount first
crosses, its home binds the root, then each live File, listing and derived Dir
of the port in server handle id order, each to the next object ordinal of its
stream. A Dir a Unit derives through a crossed Dir is named by that Unit's
stream and the new object's ordinal, and binds to that object, so it returns
to that Unit like any bound Dir. A Dir that arrives at its own home stream
unbound is `Layout`.

**`END`.** The root stream's `END` uses kind 10, the gap `varint`, the status `u8` 0,
the kind `u8` (`Returned` 0, `Failed` 1, `Cancelled` 2, `Deadlock` 3), the root outcome in
argument encoding, and the charge `varint`: the bytes the root unit's limit holds when it
ends (0 for `Deadlock`). A helper stream's `END` (any stream number
other than 0) uses kind 10, the gap `varint`, the status `u8` 0, the kind `u8`
(`Returned` 0, `Failed` 1, `Cancelled` 2, `Deadlock` 3), then a carrier holding, for
`Returned`, the result in canonical form (the owner's helper-end take holds it as a
value, with the owner's ordinals); for `Failed` and `Cancelled`, the causes; for `Deadlock`,
the event count `varint`; and after it, in the same carrier, the residual `varint` and the
charge `varint`: the bytes the helper's limit holds when it ends, before its owner takes
its survivors over (0 for `Deadlock`). Replay compares the whole `END` of both root and
helper streams, so a unit replay
that releases a charge the recording did not, or misses one it did, ends
`Diverged(Outcome)` there. In either kind of stream, the block that holds the frame
completing the `END`, the `END` itself or its last `DATA` frame, is flagged `END` and holds
no frame after it.

**The index.** Blocks of different streams interleave in the file in whatever order the
writer took them. A replay indexes the file in one sequential pass at open and then reads
each stream from its own blocks. Discovery never resynchronises. The reader numbers blocks
`B` = 0, 1, 2, … in file order, across all streams; `B` is the number in
`replay: Damaged at block B`: B counts the complete blocks before the faulty one, so a
trailing partial block is numbered by the complete blocks before it. Block 0 must be stream
0's header block, with flags 0; anything else there is `Damaged` at 0. Each later block is
read whole and its head and check verified; then:

- a block of `BLOB_STREAM` (`u32::MAX`) appends to the content-addressed blob index (`BlobStart`/`BlobChunk`);
- a block whose stream number is not yet indexed and whose sequence number is 0 opens a new
  stream, with a helper stream header and flags 0, or a single-block `OPAQUE`/`PRUNED` tombstone;
- a block of an indexed stream that has not ended, with that stream's next sequence number,
  continues that stream;
- anything else is `Damaged` at `B`. By name:
  - a failed check, a length over 1 MiB, a bad magic, a flags byte other than 0, `END`
    alone, `TRUNCATED` alone, or `OPAQUE`/`PRUNED` on a non-root stream block 0, or a `TRUNCATED` block with a non-empty payload;
  - a repeated sequence number: a block of an indexed stream whose number that stream already
    holds, a second header for one stream number included, stream 0's among them;
  - reordered blocks: when two blocks of one stream are swapped, the first of them in file
    order skips its stream's next number, so it is `Damaged` as a sequence gap, at its own B;
  - a sequence gap: a number above the stream's next;
  - a block of a stream that already ended, with `END` or `TRUNCATED`;
  - a helper stream's block before its header: the first block of a stream number not yet
    indexed whose sequence number is not 0;
  - a helper stream header block whose payload is shorter than the parent and spawn
    index (12 bytes). A fault in its entry carrier is `Corrupt` at 0 in that stream;
  - a helper stream header whose parent is its own stream number, or whose parent and spawn
    index equal those of a stream already indexed: the two would get one unit name.

So a stream may begin anywhere in the file before the root's `END` block, and the reader
tells a new stream from trailing bytes by these tests alone, never by position. A parent
may be indexed later than its child. A parent chain that returns to a stream already on
it is `Damaged`, at the `B` of the header of the lowest-numbered stream of the cycle, when
the pass finds no other `Damaged`; with several cycles, the least such `B`. A chain that ends at an absent stream is an orphan,
not damage.

The writer writes the block flagged `END` of stream 0 last, after every other stream's
blocks, so a partial block can follow every `END` only in a damaged file.

At the end of the file, a trailing partial block is `Truncated` for each stream without
`END` when stream 0 has no `END`. Any block or byte after stream 0's `END` block, a partial
block included, is `Damaged` at its block number. A `Damaged` index writes
its one file line and exits 1, whatever the stream verdicts. A `TRUNCATED` block, with an
empty payload, ends its own stream `Truncated` and no other. Each stream is decoded with its
own state: its previous task, its outstanding issues and its open carrier.

`tape inspect` prints the header, then each stream under its unit name, ordered by
spawn-index path, compared numerically.

**Wire example.** At its initial scheduler pump the root stream has a plain refund of
48 bytes to limit ordinal 0, with gap and count zero. Its `TURN` witnesses the
root task's first dispatch. The root returns exit status 0. The tape id is the bytes `00` to `0f`. The header has an
empty identity, a zero revision, charge policy 0, limit 65536, bound 0, the FIFO chooser,
an empty `arg` and no grants. A recorder writes the run's launch metadata in `arg`; the
example leaves it empty to stay short. Checks are xxh3-64 with seed 0, written little-endian.

Block 0 (stream 0, seq 0, flags 0, 75-byte payload), 103 bytes:

```text
00                         flags
48 54 42                   magic "HTB"
00 00 00 00                stream 0
00 00 00 00 00 00 00 00    seq 0
4b 00 00 00                len 75
23 00                      format version
01                         kind Run
00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f   tape id
00                         identity: empty bytes
00 × 32                    revision
00 00 00 00                charge policy 0
00 00 01 00 00 00 00 00    limit 65536
00 00 00 00 00 00 00 00    bound 0
00                         chooser FIFO
00                         arg: empty bytes
00                         grants: empty bytes
ac 18 f5 b8 f6 3c 1b c9    check
```

Block 1 (stream 0, seq 1, flags `END`, 29-byte payload), 57 bytes:

```text
02                         flags END
48 54 42                   magic "HTB"
00 00 00 00                stream 0
01 00 00 00 00 00 00 00    seq 1
1d 00 00 00                len 29
4e                         TAKE (kind 14, pump bit set)
00                         gap 0
00                         count 0
0b                         body carrier: total length 11
0b                         first chunk: 11 bytes
09                           arrival tag 9: refund
00                           plain
00                           limit ordinal 0
30 00 00 00 00 00 00 00      amount 48
1f 00 00                   TURN, gap 0, explicit task 0
0a                         END (kind 10)
00                         gap 0
00                         status complete
00                         kind Returned
04 00 00 00 00             outcome: literal args, 4 bytes, exit status 0 as u32
00                         charge 0
85 94 a8 3f e2 16 57 95    check
```
