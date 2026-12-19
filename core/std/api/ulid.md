# ULIDs

[API overview](../API.md). [Types and operations](../ulid.hirsel).

A ULID stores 48 bits of Unix milliseconds and an 80-bit suffix in network
order. `new` takes the low 16 bits of one PCG draw and all of the next.
PCG is predictable. Never use these identifiers as secrets.

`next_monotonic` draws a new suffix only on a later millisecond. Equal or
earlier times preserve the previous timestamp and increment the suffix.
An all-ones suffix returns `RandomOverflow` without advancing time or RNG.
An out-of-range timestamp returns `TimestampRange` before any draw.

`format` returns 26 uppercase Crockford Base32 digits. Byte order, comparison
and canonical string order agree. `parse` accepts either ASCII case and
rejects I, L, O and U. `parse_relaxed` also maps I and L to 1 and O to 0.
Both require a first digit of 0 through 7 to exclude 130-bit overflow.
All operations have constant bounds.

```hirsel
fn advance(text: String, ms: u64, mut rng: std.rand.Pcg) -> Result[String, std.ulid.Error] {
    let prev = std.ulid.parse(text)?
    Ok(std.ulid.format(std.ulid.next_monotonic(prev, ms, mut rng)?))
}
```
