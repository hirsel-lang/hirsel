# UTF-8

[API overview](../API.md). [Operations and contracts](../utf8.hirsel).

`std.utf8.validate(bytes)` checks a byte span without allocating. An error's
`valid_up_to` is the byte offset of the first invalid or unfinished scalar.
`error_len` is `Some(n)` for an invalid scalar. The length includes its lead
byte and any valid continuation bytes before the failure. `None` means the
span ends in a valid but unfinished scalar. A streaming caller can retain
the suffix at `valid_up_to` and resume validation with the next fragment.

The scalar ranges come from [RFC 3629 §4](https://www.rfc-editor.org/rfc/rfc3629#section-4).
The error fields follow [Rust's `Utf8Error`](https://doc.rust-lang.org/std/str/struct.Utf8Error.html).

`std.utf8.lossy(input)` returns an owned string. Valid scalars are copied
unchanged, including U+FEFF. Each maximal subpart of an ill-formed sequence
becomes one U+FFFD, following Unicode §3.9 and the WHATWG UTF-8 decoder.
For example, truncated `E2 82` becomes one replacement. In `E2 82 41` the
same replacement precedes the intact `A`. The surrogate encoding `ED A0 80`
produces three replacements because `A0` cannot follow `ED`.

`lossy_range(input, lo, hi)` treats the checked byte range `[lo, hi)` as a
complete input. Bytes outside the range never complete a partial scalar.
Both operations take linear time, produce at most three bytes per input
byte and can raise Capacity.

To reuse a string, call `string.append_utf8_lossy(mut out, input)`. It
repairs each input independently and appends the result directly to `out`.
Use `list.slice(input, lo, hi)` for a subrange. Call `string.clear(mut out)`
first to replace the previous contents while keeping the allocation.
