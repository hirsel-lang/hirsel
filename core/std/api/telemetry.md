# Telemetry

[API overview](../API.md). [Operations and contracts](../telemetry.hirsel).

`telemetry` is the app surface over the telemetry sink
([CAP-11](../../../docs/spec/capabilities.md#cap-11-the-telemetry-sink)). The module extends
core's `telemetry`, so its names are written bare: `telemetry.event`. Core has the four
sink operations `emit`, `open`, `close` and `add`; this module adds trace context,
registered names, counters keyed by a closed type and point events. Every call that writes
returns `()` whatever the sink did: a program cannot tell a kept record from a dropped one,
or a present sink from an absent one.

## Types

```
pub type Level: key = Debug | Info | Warn | Error
pub type SpanKind: key = Internal | Server | Client | Producer | Consumer
pub type Status: key = Unset | Succeeded | Failed
pub opaque type Context: codec + key + send        // trace id 16, span id 8, flags 1: 25 plain bytes
pub type ContextError: key = ZeroTrace | ZeroSpan
pub opaque type Scope               // the Telemetry capability, context and four inline labels
pub opaque type Disclosed           // run-time text, made only by `disclose`
pub type Field = Bool(bool) | Int(i64) | Uint(u64) | Float(f64) | Label(telemetry.Name) | Text(Disclosed)
pub type Block { name: telemetry.Name, first: telemetry.Cell, cells: u32 }
pub opaque type Names               // registered texts and counter blocks
```

`Name`, `SpanId`, `Cell` and `Counter[D: key] { name: Name, first: Cell }` are core's. `Cell` is written `telemetry.Cell`, beside the
prelude's `Cell[T]`.

## Operations

```
pub fn context(trace_hi: u64, trace_lo: u64, span: u64, bits: u8) -> Result[Context, ContextError] noalloc
pub fn from_w3c(b: Inline[u8, 25]) -> Result[Context, ContextError] noalloc
pub fn w3c(x: Context) -> Inline[u8, 25] noalloc
pub fn trace_id(x: Context) -> (u64, u64) noalloc
pub fn span_id(x: Context) -> telemetry.SpanId noalloc
pub fn flags(x: Context) -> u8 noalloc
pub fn failed(n: telemetry.Name) -> telemetry.Name noalloc
pub fn scope(t: Telemetry, at: Option[Context]) -> Scope noalloc
pub fn sink(s: Scope) -> Telemetry noalloc
pub fn current(s: Scope) -> Option[Context] noalloc
pub fn with_label(s: Scope, key: telemetry.Name, value: telemetry.Name) -> Scope noalloc
pub fn disclose(s: View[String]) -> Disclosed
pub fn names() -> Names noalloc
pub fn name(mut r: Names, s: String) -> telemetry.Name
pub fn counter[D: key](mut r: Names, s: String) -> telemetry.Counter[D]
pub fn texts(r: Names) -> View[List[String]] in r noalloc
pub fn blocks(r: Names) -> View[List[Block]] in r noalloc
pub fn cells(r: Names) -> u32 noalloc
pub fn count[D: key](s: Scope, c: telemetry.Counter[D], dim: D, n: u64) noalloc
pub fn event(s: Scope, level: Level, id: telemetry.Name, fields: View[List[Field]]) noalloc
pub fn debug(s: Scope, id: telemetry.Name) noalloc
pub fn info(s: Scope, id: telemetry.Name) noalloc
pub fn warn(s: Scope, id: telemetry.Name) noalloc
pub fn error(s: Scope, id: telemetry.Name) noalloc
pub fn annotate(s: Scope, key: telemetry.Name, value: Field) noalloc
pub fn publish_names(s: Scope, r: Names) noalloc
```

```hirsel
type Outcome: key = Served | Refused

fn register(mut r: telemetry.Names) -> (telemetry.Name, telemetry.Counter[Outcome]) {
    (telemetry.name(mut r, "cart.checkout"), telemetry.counter(mut r, "cart.requests"))
}

fn checkout(s: telemetry.Scope, done: telemetry.Name, requests: telemetry.Counter[Outcome],
    items: u64, coupon: String) {
    telemetry.count(s, requests, Served, 1)
    let mut fields: List[telemetry.Field] = list.new()
    list.push(mut fields, Uint(items))
    list.push(mut fields, Text(telemetry.disclose(view coupon)))
    telemetry.event(s, Info, done, view fields)
}
```

## Decisions

- **Context.** A `Context` is the 25 bytes W3C Trace Context orders: the 16-byte trace id,
  the 8-byte span id and the flags byte, each id in network order. `context` builds one
  from words, the trace id as (hi, lo); `from_w3c` and `w3c` convert the whole 25 bytes.
  An all-zero trace id (`ZeroTrace`) or span id (`ZeroSpan`) is refused, so no `Context`
  holds one and 25 zero bytes can stand for "no context". Bit 0 of the flags is W3C's
  sampled flag; the other bits are carried unread. `span_id` is the span's 8 bytes read in
  network order as one word, the `SpanId` the sink's `open` and `close` take.
- **Scope.** A `Scope` is the `Telemetry` capability with the context its records carry,
  or `None` outside any trace. Context rides this value; there is no ambient state.
  `with_label` returns a value copy. Labels are ordered outer-to-inner. A duplicate key
  overwrites its value in place, preserving its original position. Four distinct keys fit.
  A fifth and later distinct key is dropped and increments the record's saturating dropped
  count. Whoever holds a `Telemetry` can make a scope, and nothing else can.
- **Names.** Use one registry per source. Register static strings at startup, then call
  `publish_names(s, r)` before emitting events. A string must occupy 1 to 64 UTF-8 bytes
  in static storage and contain no ASCII controls. A copied or constructed string needs
  `disclose` and a text field. Each distinct name takes the next id, from 0 to 255.
  Repeating a name returns the same id, even at capacity. Lookup costs O(names).
  A record carries the id. `failed(n)` sets bit 31 for admission into the failure reserve.
  A positional `Field::Label(failed(n))` preserves bit 31 in its four-byte wire id.
  `with_label` masks both the scope key and value with `& 0x7fffffff` before storing
  them, so `n` and `failed(n)` update the same scope label.
- **Counters.** `counter[D]` reserves one cell for each variant of `D`, after the cells
  already given out, and `count` adds to the cell whose ordinal is that of `dim`'s
  outermost variant in declaration order. A variant's payload does not pick the cell, so
  the block has a fixed size and no cardinality to bound; use a type whose variants hold
  nothing. A `D` with no variants has one cell. `blocks` lists each counter's name, first
  cell and cell count for whoever exports them. Up to 256 blocks fit, including repeated
  calls with one name. An update is never dropped.
- **Annotations.** `annotate` adds one keyed field to the wide record of the span the
  scope's context names: one record under `key` in the event layout, level byte 4, one
  field. The Runner's transact and query handles give a scope naming the attempt's span,
  so a rerun attempt's fields stay with that attempt and never reach the call's record.
  Nothing is buffered in the run and nothing is charged to the attempt's `n`: the record goes
  to the sink when `annotate` is called, so a reader joins it to the attempt by span id. (A
  buffer held by the transaction would put telemetry state and a `mut` borrow on every `Tx`.)
- **Events.** `event` appends one point record. There is no span call: an interval the
  runtime does not already bound is two events. There is no `enabled`: a program cannot
  ask whether anything listens.
- **Fields.** Fields are positional; the name fixes their meaning. `Field` has no case
  that holds bytes, and its only text case holds a `Disclosed`.
- **Overflow.** Scope overflow is counted before positional overflow. Labels are always
  emitted before fields. Positional fields are kept from index zero until the first value
  that cannot fit, and that value plus every later value increments the saturating dropped
  count. A text is truncated at a UTF-8 character boundary and ends the record. Positions
  therefore never shift. Packing past 64 bytes selects the full record. Only the 240-byte
  ceiling cuts fields. A cut text still counts as kept when its two-byte header fits.
- **Secrets.** A `String`, `Bytes`, `Secret[T]` or `HeaderValue` is not a `Field` and cannot
  become one by conversion: `Field` is closed and has no generic payload. Run-time text
  enters only through `disclose`, so every disclosure is one call a reader or a policy can
  find by name. `disclose` cannot know what its argument holds: a program that discloses
  an unsealed token has leaked it.

## Startup records

`publish_names` emits one event per name followed by one per counter block. These records
carry the reserved name `0x7fffffff` and never appear as log lines. The first valid
publication for an id wins within a live (slot, sink). A new transfer clears that slot.
Publishing the same registry again can fill gaps after a drop. Missing ids print as
`name.N`. No operation reports whether publication succeeded.

| Byte 0 | Byte 1 | Bytes 2–5 | From byte 6 |
|---|---|---|---|
| 255 | version 1 | name id | UTF-8 byte count in one byte, then exactly that many bytes |
| 254 | version 1 | counter name id | first cell at 6, cell count at 10 |

All ids and cell words are little-endian `u32`. The usual 64 or 240 byte envelope is
zero-padded. A counter point carries the zero-based ordinal as its `class` attribute.
A missing block leaves the cell numbered `cell.N`. A histogram's index is the name id.

## Event record

`event` passes the sink one plain record of 64 bytes when the packed event fits and 240
otherwise; unused bytes are zero. An `Error` event is emitted under `failed(name)`.

| Offset | Bytes | Meaning |
|---|---|---|
| 0 | 1 | Level: 0 `Debug`, 1 `Info`, 2 `Warn`, 3 `Error`; 4 marks an `annotate` record. |
| 1 | 1 | Fields kept. |
| 2 | 1 | Scope additions dropped plus positional fields dropped, saturating at 255. |
| 3 | 25 | The scope's context in W3C order, or zeros for `None`. |
| 28 | 1 | Scope labels kept. |
| 29 | 8 each | Key then value, each a little-endian `u32` name id, in label order. |
| ... | | The kept fields in order. |

Each field is a tag byte and a payload: 0 `Bool`, one byte 0 or 1; 1 `Int`, 2 `Uint` and
3 `Float`, eight bytes little-endian (`Float` as its IEEE 754 bits); 4 `Label`, the id in
four bytes little-endian; 5 `Text`, a length byte and that many UTF-8 bytes; 6 a `Text`
cut to fit, in the same shape. A field that does not fit whole is dropped together with
every field after it, so kept fields keep their positions. A `Text` that does not fit is
first cut at the last character boundary that fits, written with tag 6, and ends the
record. The maximum is 105 two-byte fields without labels. The developer line shows
the level (except Info), bracketed label values, the event name, numbered fields and
any dropped count. A cut text ends in an ellipsis. OTLP log attributes use resolved
label keys and values and decimal positional indices from zero. Annotations carry
`hirsel.annotation=true` and the span context. The exporter sets
`hirsel.truncated=true` on cut text and sends the dropped count in `droppedAttributesCount`.

- **Authority.** All writes use only the scope's `Telemetry` capability.
- **Failures.** `context` and `from_w3c` return `ContextError`. Registration fails for
  invalid names or exhausted name or block capacity. Cell arithmetic checks overflow.
  Registration and `disclose` can raise `Capacity` on refused allocation.
- **Charging.** `with_label`, `publish_names`, all four level helpers, `event`, `annotate`
  and `count` are `noalloc` and start no tasks. The registry admits its texts and blocks.
- **Replay.** Nothing here passes a replay point: the sink returns nothing to the run.

## Left out

Spans opened by app code and the scope an entry's handle gives (the Runner's: RUNNER-SPEC
§Telemetry), `traceparent` text, `tracestate`, sampling decisions, export.
