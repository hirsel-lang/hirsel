# Formatting

`format.field(mut out, text, width, fill, align, units)` appends text without
truncating it. Choose `ByteWidth` for UTF-8 byte counts with an ASCII fill
or `ScalarWidth` for Unicode scalar counts with any scalar fill. Use
`Left`, `Right`, or `Center`. With an odd amount of centered padding, the
right side gets the extra fill. Scalar width counts combining marks as
scalars. CLI display width is a separate calculation.

`NonAsciiFill` and `WidthOverflow` leave the output unchanged. The operation
reserves the entire suffix under the current memory limit before appending.
For `ByteWidth` the suffix needs exactly the larger of `width` and
`string.byte_len(text)` bytes. With that much spare capacity the call uses
no additional allocation, even for centered text.

`format.write(mut w, "received \(count) rows")?` streams a text literal to an
`io.Out` without allocating a result string. Each expression is evaluated
once before output. The operation may wait. `WriteError.written` counts
bytes from the failing flush or direct write. A buffered suffix remains
available through `io.pending`. Call `io.flush` to write pending bytes.

See [SEM-3](../../../docs/spec/semantics.md#sem-3-text) for supported fields
and format specifications.

## Owned text and human units

`pad_left(s, width, fill)` and `pad_right(s, width, fill)` pad up to a
minimum scalar count. A wider string is unchanged. For fallible width
arithmetic use `field` directly. The owned helpers raise `Fail` on width
overflow and charge output growth to the current memory limit.

`truncate(s, max_scalars, suffix)` returns at most that many Unicode
scalars. When clipping is necessary it reserves room within that count
for the suffix, clipping the suffix itself if needed. These operations
count scalars, including combining marks, independently of display width.

`format_ms` uses whole milliseconds below one second, decimal seconds
below one minute and minutes with whole remaining seconds thereafter.
`format_duration_ns` also supports nanoseconds and microseconds. It uses
the largest applicable unit, keeps up to three fractional digits and
discards smaller fractions. Neither operation reads a clock.

`format_bytes` uses bytes and IEC binary units through EiB. It rounds
half up to tenths, promotes a rounded 1024 to the next unit and omits
a trailing zero. All three unit formatters use integer arithmetic across
the full u64 range.

```hirsel
fn progress(size: u64, elapsed: u64) -> String {
    let amount = std.format.pad_left(std.format.format_bytes(size), 10, ' ')
    "\(amount) in \(std.format.format_ms(elapsed))"
}
```
