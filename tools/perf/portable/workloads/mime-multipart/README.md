# MIME multipart and transfer decoding

Run `bash hirsel-perf/run --rows mime-multipart` with the portable bundle.
The workload locks the public `hirsel.ai/mime` package separately from the
platform. The peer is Stalwart mail-parser 0.11.1 at
`6c5d33028530e0ec957f3440ec2ffe65722ecc8c` (MIT or Apache-2.0).
Setup checks the crate archives against [crates.sha256](crates.sha256)
and the peer's VCS record. The Makefile builds the driver with rustc,
edition 2021, opt-level 3, fat LTO, one codegen unit and the default
full_encoding feature. Both drivers target x86-64-v3. The peer uses its
normal release checks and Hirsel retains checked indexing and arithmetic.

## Inputs and operations

[corpus.rs](corpus.rs) generates synthetic data from SplitMix64 seed
`0x4d494d45`. [corpus.sha256](corpus.sha256) covers the 128 wire inputs,
auxiliary transfers and packed files. Every pack contains little-endian
32-bit lengths followed by bytes. The word packs use the same framing
inside each record. Lengths are excluded from byte counts.

| Rows | Work in one pass |
| --- | --- |
| form | Split 48 small two-part forms with a folded disposition and binary upload. |
| lines, binary | Split 16 messages each with 76-column lines or a single long binary body. |
| tree | Read 16 nested mixed and alternative messages down to the sixth multipart level. |
| drop | Clear an already built and projected batch of the same trees. |
| whole | Read 16 messages with adjacent folded Q and B subject words, quoted-printable text, soft breaks and base64 attachments. |
| qp, words | Decode 16 text bodies or 4,096 separate UTF-8 encoded words. |
| near | Split 16 bodies with false boundary prefixes around feed edges. |
| feed-form, feed-lines, feed-binary, feed-near | Feed the same flat bodies in 256-byte blocks, then finish. |

Flat inputs have only a Content-Type envelope. Both drivers read it and
return ordered part headers and raw bodies. The peer uses MessageStream
to parse fields and scan for each boundary. Its body slices borrow input,
and it also builds a typed value for every field.
For complete buffers, Hirsel uses MIME 2.0.0 ranges into that same input
for bodies, field names and ordinary field values. It owns unfolded values.
The incremental reader owns the fields and bodies after each feed.

The tree and whole rows compare MessageParser with a driver for this
envelope built from mime and std. It unfolds the subject, decodes its words
and walks children in preorder. Each part keeps its own field ranges. The
driver passes the original multipart buffer to every `nested_parts` call.
Unencoded leaves retain their offsets and decoded leaves own their bytes.
The peer also classifies text and HTML and interprets typed fields. Hirsel
validates named form dispositions and enforces byte budgets. This is a
comparison of those public operations on common inputs, with no general
RFC 5322 reader implied for Hirsel.

One thread reads preloaded spans. Both sides retain the batch across
the end of the counter window, except for drop which times its destruction.
The drivers write full projections at zero rounds. Setup compares every
byte, including the number and order of parts, unfolded field names and
values, parsed disposition parameters, child counts and decoded leaf
contents. Values of ordinary peer fields are unfolded from their parser
offsets. The subject uses the decoded field. Projection, file I/O, digest
and comparison are outside the window. Timed runs check the ordered
base-31 digest modulo 2^64, record count and byte count for every sample.
The drop rate uses the original message bytes. Each row reports elapsed
nanoseconds per input byte from the driver's monotonic clock and user-mode
page faults for the whole batch alongside instructions and cycles. The FIFO
opens and closes the counter window around the same operation on each side.

## Where the contracts differ

Only the first eight rows have a peer. MessageStream can match the marker
in `text--run42` and in `--run42X`. The library requires a delimiter line
with the correct suffix and optional transport padding (RFC 2046 §5.1.1).
The near fixtures use an independent line reader. Streaming checks use
the same full projections because mail-parser lacks an incremental feed.

Setup checks typed failures at every split of short negative fixtures.
The library requires a closing boundary and rejects NUL and bare CR in
fields. A decoded CRLF in a word such as `=?utf-8?Q?x=0D=0ABcc=3Ay?=`
is invalid. Limits include the blank header line and exclude the newline
introducing the next delimiter from the part body. The caller allows six
levels and refuses the seventh. The peer can repair truncated mail and
does not enforce these limits. Its repairs cannot judge refusals.

The peer's standalone quoted-printable decoder can reject `=XY`, while
message parsing can return a part with an encoding problem. The library
refuses the escape at its byte offset and strips trailing spaces even at
EOF (`x ` becomes `x`), where the standalone peer keeps the space. The
library preserves mixed hard LF and CRLF endings. The peer remembers a
preceding CR. Hirsel decodes exactly one word per call and refuses unknown
charsets such as `=?unknown?Q?abc?=`. The peer can fall back to UTF-8.
The whole driver joins adjacent encoded words across a fold without the
intervening whitespace, following RFC 2047 §6.2.
