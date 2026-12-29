# Byte buffering

`bufio.new()` creates an empty buffer. `feed(mut buf, input)` appends bytes
after the unread suffix. `unread(buf)` borrows that suffix as a view.
`consume(mut buf, count)` advances the read position without moving the
remaining bytes. A count beyond the unread suffix raises Fail.

When an append needs room and the consumed prefix is at least as large as
the unread suffix, feed compacts the bytes before appending. Fully consuming
the buffer resets it for reuse. Only feed may allocate.

To scan a delimited decimal field without copying it, search the unread
view with `list.find_byte` and pass the delimiter offset to
`int.scan_decimal_i64`. Check the returned stop offset before consuming
the field, since scanning also stops at a non-digit. End the borrow before
calling `consume` or `feed`.
