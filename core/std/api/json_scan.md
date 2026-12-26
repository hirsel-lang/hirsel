# JSON string scanning and quoting

[API overview](../API.md). [Operations and contracts](../json_scan.hirsel).

`std.json_scan.next_quote_escape(b, start, end)` returns the byte offset of the
first double quote, backslash or byte below `0x20` in `[start, end)`. It returns
`end` when the range is empty or contains none of those bytes. The caller must
supply `start <= end <= list.len(b)`. The scan allocates nothing and leaves
UTF-8 and escape validation to the caller.

`std.json_scan.push_quoted(mut out, value)` appends one JSON string, including
both double quotes. It escapes double quotes, backslashes and control bytes,
preserving all other UTF-8 bytes. Growing the output can raise `Capacity`.
