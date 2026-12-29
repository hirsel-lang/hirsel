# Base64

[API overview](../API.md). [Operations and contracts](../base64.hirsel).

The sink operations append to a caller-owned buffer under the
[output-buffer rule](../API.md#output-buffers) and reserve their whole output before
the first write.

`encode(mut out: String, b: Bytes)` appends RFC 4648's standard alphabet and padding
to a `String`. `encode_bytes(mut out: Bytes, b: Bytes)` appends the same encoding
to `Bytes`.
Capacity leaves the buffer unchanged. `decode(mut out: Bytes, b: Bytes)` appends the
decoded bytes and returns `true`, or returns `false` with `out` at its entry length for
malformed input. A memory refusal can occur before malformed input is detected.
Whitespace, missing or misplaced padding, and nonzero pad bits are rejected.

Full blocks use portable SIMD vectors. The encoder writes only ASCII, so it appends
to a `String` without a UTF-8 check. Tail padding follows Goose's Base64
codec, with RFC 4648's zero pad bits required for a canonical spelling.

`encode_url(mut out: String, b: Bytes, padded: bool)` appends RFC 4648 section 5's
`-` and `_` alphabet to a `String`.
`decode_url(mut out: Bytes, b: Bytes, padded: bool)` takes that same alphabet.
Pass `true` to require canonical padding or `false` to omit it. Decoding
rejects the standard alphabet's `+` and `/`, misplaced or unexpected padding,
whitespace, and nonzero pad bits, returning `false` with `out` at its entry length.
Both operations can raise Capacity, including when a memory refusal precedes
detection of malformed input.

`encode_unpadded(mut out: String, b: Bytes)` uses the standard `+` and `/` alphabet
and omits the trailing padding. `decode_unpadded(mut out: Bytes, b: Bytes)` rejects
padding, whitespace, the URL alphabet and nonzero unused bits. Invalid
input leaves the output at its entry length.

`encode_url_unpadded(mut out, input)` and `decode_url_unpadded(mut out, input)`
select the unpadded URL alphabet. They have the same reservation and refusal
rules as `encode_url` and `decode_url` with `padded` set to `false`.

For owned results, `encode_string(input)` returns a standard padded string.
`decode_to_bytes(text)` returns its decoded bytes or a `DecodeError`.
It reports `InvalidLength` when the byte length is not divisible by four,
then `InvalidBase64` for invalid characters, padding or trailing bits.
Both allocate only the result buffer and can raise Capacity.
