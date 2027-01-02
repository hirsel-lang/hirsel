# String

[API overview](../API.md). [Operations and contracts](../string.hirsel).

This module extends core's UTF-8 String operations. A String owns a Bytes
block; literals use static storage and copy on their first growth. Positions are
byte offsets, and equality, ordering and hashing use bytes without normalization.
Cutting helpers return anchored views without allocation and freeze their source.
Allocation and growth use the underlying list rules. Copying is explicit through
`string.from` or clone.

`string.view_utf8(b)` checks a byte span in O(len) time. It returns a borrowed
string over the same bytes on success and `None` for invalid UTF-8.

`string.try_append_utf8(mut s, b)` appends `b` and returns `true` when `b` alone is valid UTF-8.
Otherwise it returns `false` with `s` unchanged and allocates nothing. It never reads the text
already in `s`, so building a text from many chunks takes linear time. Each chunk must end at a
scalar boundary.

`string.push_utf16_le(mut s, b)` and `string.push_utf16_be` append UTF-16 as UTF-8 and return the
bytes of `b` they took, all of them for a well-formed `b`. The rest starts at a surrogate whose
partner is not in `b`, or is one odd byte: put it before the next chunk, or report it at the end.

`string.find` returns the first matching byte offset at or after the given start.
It allocates nothing and takes O(remaining bytes + pattern bytes) in the worst case.
`string.contains` uses the same search from byte zero. An empty pattern always matches.

`string.rfind(s: String, pat: String) -> Option[u64]` returns the last matching
start byte offset, including overlapping matches, or `None`. An empty pattern
returns `Some(string.byte_len(s))`. Every match starts and ends at scalar
boundaries. It allocates nothing and takes O(input bytes + pattern bytes).

`string.split_once` splits at the first match and `string.rsplit_once` at the last
matching start, including overlaps. An empty separator splits at the start or
end respectively. Both views borrow the input string. `string.trim` borrows the
span left after removing Unicode White_Space scalars from both ends.

`string.truncate_fit(mut s: String, n: u64)` keeps the longest prefix that fits
within `n` bytes. It clamps the limit to the string length and retreats to a
UTF-8 scalar boundary. `string.floor_boundary(s: String, n: u64) -> u64`
returns that offset for callers that need a view. Both take constant time and
allocate nothing. Exact `string.truncate(mut s, n)` raises Bounds when `n` is
past the end or inside a scalar.

`string.each_line` visits the same spans as `string.next_line`. LF and CRLF end a
line, a lone CR stays in its line, and a final line ending adds no empty line.
`string.lines(s)` collects those spans into an owned `List[String]`.

`string.each_split(s, sep, visit)` scans once, reusing the search state for
`sep`. Each field borrows from `s` for the duration of the call. The scan
allocates nothing. Like `string.next_split`, it consumes nonoverlapping
matches, visits a final empty field after a trailing separator and raises
Fail for an empty separator. Empty input yields one empty field.
`string.split_owned(s, sep)` collects those fields into an owned `List[String]`.
Use `next_split` to stop early and `split` for indexed access.

`string.push_char_upper` and `string.push_char_lower` append one scalar's full Unicode 18.0.0
case mapping; `string.push_upper(mut out, s)` and `string.push_lower(mut out, s)` append the
mapping of each scalar of `s`.

`string.push_case_fold(mut out, s)` appends Unicode 18.0.0 default full case folding of each scalar.
`string.eq_ignore_case` compares the resulting UTF-8 bytes. For example, `"Straße"`
and `"STRASSE"` compare equal, while `"I"` and `"ı"` compare unequal.
[Unicode text specification](../../../docs/spec/unicode.md).

`string.eq_ignore_ascii_case(a, b)` compares bytes after mapping only ASCII
`A`-`Z` to `a`-`z`, for protocol tokens such as header names and hostnames. Other
bytes, including non-ASCII UTF-8, must match exactly. It allocates nothing.
`string.trim_ascii` removes the same ASCII whitespace that `int.is_ascii_whitespace`
accepts.

```hirsel
fn is_chunked(coding: String) -> bool noalloc {
    string.eq_ignore_ascii_case(string.trim_ascii(coding), "chunked")
}
```

`string.push_normalized(mut out, s, form)` appends `s` in the chosen Unicode
normalization form. `string.NormalizationForm` has variants `NFC`, `NFD`,
`NFKC` and `NFKD`. The canonical forms can expand to three times the input's
UTF-8 byte length, and the compatibility forms to eleven times. The operation
can raise Capacity for the growth of `out` or scratch storage used to order combining marks.

`string.join(mut out, parts, sep)` measures the total UTF-8 byte length with
checked arithmetic, reserves it in `out` and appends the joined parts. It inserts
separators between adjacent parts, including empty parts. An empty
separator concatenates the parts, and an empty list contributes no bytes.
`string.joined(parts, sep)` allocates a single `String` of the exact joined
byte length and returns it.

`string.join_with` calls a scoped producer once with a scoped consumer. Each
consumer call borrows the item for that call and inserts the separator after
the first item. The destination grows as items arrive. A failure can leave an
appended prefix.

`string.push_replaced(mut out, s, pat, replacement)` appends `s` with every
leftmost non-overlapping match of `pat` replaced. An empty pattern inserts
`replacement` at every UTF-8 scalar boundary, including the start and end. It
can raise Capacity.
