# Fieldless sums and numeric codes

[API overview](../API.md). [Operations](../variants.hirsel).

Use one exhaustive encoder with explicit protocol numbers. A new case then needs
an encoding, and reordering cases leaves the protocol unchanged. Build the inverse
in a [computed constant](../../../docs/spec/language.md#lang-20-constants) to
reject bad mappings during checking and keep construction off the decode path.

```hirsel
pub type State: plain + buildable = Ready | Waiting

fn code(s: State) -> u8 noalloc {
    match s {
        Ready => 17,
        Waiting => 0,
    }
}

const _: () = std.variants.assert_fieldless::[State]()
const STATES: std.variants.ByteTable[State] = std.variants.byte_table::[State](code)

fn decode(raw: u8) -> Option[State] noalloc {
    std.variants.decode_byte(STATES, raw)
}
```

## Shape and authority

`is_fieldless[T]` checks the root of `description.of[T]`. A transparent sum and
its aliases qualify exactly when every case has zero fields. `Only()` qualifies,
`Wrapped(())` has one field. Records, tuples, scalars, `Option[()]` and opaque
types fail the predicate. The check never follows an opaque representation.
`assert_fieldless[T]` fails with the type and shape or the first offending case
and field count. `count[T]` applies the same check and returns the case count
as a `u32`. These operations need no structural grants.

`all[T: buildable]` uses the caller's construction authority to return a fresh
list in declaration order. It can supply a constant initializer with temporary
values. Build tables with `byte_table`, `u64_table` or `i64_table` when the type
is also `plain`. Every builder checks the shape and rejects duplicate codes.

An owner can keep a private type without either structural grant. Pass each case
once, in any order, to `byte_table_from(cases, encode)`. The builder checks the
length against `count`. With a deterministic encoder, repeating a case repeats
its code, so these checks together ensure complete coverage. See the
[KeyUpdate mapping](../tls_record.hirsel).

## Lookups and aliases

- `ByteTable[T]` holds 256 inline optional values. `decode_byte` indexes once.
  All 256 bytes can be valid. No byte is reserved as a sentinel.
- `U64Table[T]` and `I64Table[T]` store sorted rows in `FrozenBytes`, twelve
  bytes per case or alias. Construction sorts the codes in O(n log n) time
  with O(n) scratch storage. `decode_u64` and `decode_i64` binary-search in
  O(log n) and construct the selected case. Signed keys use `order.key_i64`
  to preserve order across zero. Widen `u16` and `u32` to `u64`, or `i8`,
  `i16` and `i32` to `i64`, with `int.widen` in the encoder and at lookup.
- For wide codes without construction authority, `sparse_u64_index_from` and
  `sparse_i64_index_from` check the owner's list in the same way as
  `byte_table_from`. `lookup_u64` and `lookup_i64` return the zero-based
  position in that original list. Keep the list in the same order. Only
  the owner's encoder defines wire numbers.
- `with_byte_alias`, `with_u64_alias` and `with_i64_alias` add a decode-only
  spelling and reject every occupied code, even for the same case. Wide
  aliases copy the packed rows and require `readable` to identify the target
  case. An alias leaves the primary encoding unchanged.

All lookups are `noalloc`. They return `None` for holes. Retain the input
number to report an error or produce a protocol-specific `Unknown(raw)`.
The table format and declaration positions are private implementation details.

## Choosing a decoder

For a small hot protocol, measure the caller's actual mix. With eight sparse byte
codes, the table was faster on mostly unknown bytes, while a direct match won
on known bytes. A compact byte index followed by case construction saved space
but lost to the typed byte table on both streams. Use a wide table for checked
sparse mappings whose storage must scale with the case count.

The following medians cover a lookup and checksum on one i9-13900 P-core
in a release build. Each stream repeated a 65,536-element buffer over
16,777,216 operations in eight alternating runs. Mixed streams hit about
one time in 32. Build times cover four declaration reorderings with a shared
cache and include variable remote-cache fallback time. Sizes are byte deltas
from the corresponding match. This backend puts constants in
`.hirsel_atom_data` and emits no `.rodata` section.

| Input and decoder | Known ns/op | Mixed ns/op | Build ms | Static data Δ | Stripped Δ |
|---|---:|---:|---:|---:|---:|
| Byte match | 1.60 | 1.16 | 386 | 0 | 0 |
| ByteTable | 2.32 | 0.53 | 861 | +4104 | +4096 |
| Compact index experiment | 2.57 | 1.41 | 415 | +264 | 0 |
| Byte widened to U64Table | 4.87 | 4.12 | 392 | +104 | +40 |
| Wide match | 1.93 | 1.45 | 342 | 0 | 0 |
| Wide U64Table | 4.45 | 4.14 | 311 | +104 | +40 |
