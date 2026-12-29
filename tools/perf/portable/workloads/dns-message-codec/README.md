# DNS message codec

Run `bash hirsel-perf/run --rows dns-message-codec` with the portable bundle.
The workload pins the public `hirsel.ai/dns` package. The peer is
hickory-proto 0.26.4 at `12fd043e6b3a7d56c5a53170ed0e7c6517cb96aa`
(MIT or Apache-2.0) with its default features, so without DNSSEC types.
Setup checks the crates against [crates.sha256](crates.sha256) and
Cargo.lock, and the peer's VCS record. Both programs target x86-64-v3. The
peer has opt-level 3, fat LTO and one codegen unit, and needs Rust 1.88.

[`dns`](../dns/README.md) measures an authoritative server, whose packets
have one question. This one measures the general codec.

## Inputs

[corpus.rs](corpus.rs) writes 16,384 valid packets and 512 malformed ones
from SplitMix64 seed `0x444e5357`. [corpus.sha256](corpus.sha256) has their
digests. Each packet follows its length in two bytes, which no byte count
includes.

| Shape | Packets | Contents |
| --- | --- | --- |
| query | 6,144 | One question of eight types, in mixed case. |
| answer | 6,144 | One to four records. Each owner is a pointer to the question. |
| large | 3,072 | 48 to 55 records of twelve types, then NS, SOA and OPT. Each owner points to the owner before it. One packet in 16 has 127 A records, the last with 127 jumps. |
| distinct | 1,024 | 96 A records with 80 different owners in one zone. |
| refuse | 352 | The malformed packets that both sides refuse. |

## Rows

| Rows | Work for one packet | Peer |
| --- | --- | --- |
| decode-query, decode-answer, decode-large, decode-distinct | Decode to an owned message and drop it. | `Message::from_vec` |
| encode-query, encode-answer, encode-large, encode-distinct | Encode an owned message with name compression into a reused buffer. | `Message::emit` into a reused `Vec` |
| drop-large | Drop a decoded message. | the same |
| reject-refuse | Decode a malformed packet to an error. | `Message::from_vec` |
| scan-query, scan-answer, scan-large | Check a packet and visit all its questions and records without allocating. | none |
| get-get, post-query | Decode a DoH GET parameter or POST body. | none |

hickory-proto has no reader that borrows the packet, and its DoH code belongs
to an HTTP client. Compare the last five rows with the decode rows here.

One thread works on packets already in memory. The checks run in setup,
outside the window. Every sample must report the same packets, bytes and sum
of message IDs. The encode rows also report the encoded size.

## What the checks compare

[reference.rs](reference.rs) expands a packet by the RFCs. It shares no code
with either side. For every valid packet, setup compares the header, the
questions, every record and every RDATA field, with the case of names kept:

- the reference with hickory's reading, and with ours
- the reference with hickory's reading of what we encode
- the reference with its own reading of what each side encodes
- our reading of the packet with our reading of what hickory encodes
- our cursors with our decoded messages

The reference and our reader must refuse all 512 malformed packets.

## Where the contracts differ

These cases are in the checks and in no ratio.

- **Bytes after the last record.** hickory ignores them. Ours is `Trailing`.
- **Pointers.** hickory needs only a target before the name. Ours must also
  point to the start of an earlier label or into opaque RDATA, with at most
  127 jumps. hickory accepts a pointer into the header, and 128 jumps.
- **SVCB.** hickory reads a compressed target name, which RFC 9460 forbids. It
  also accepts `no-default-alpn` without `alpn`.
- **Empty RDATA.** hickory reads it as an update of any class. Ours accepts it
  only for the classes NONE and ANY.
- **EDNS.** hickory moves the OPT record out of the additional section, adds
  its high bits to the response code, and raises a payload size below 512. It
  accepts an option that runs past the record. The valid packets have OPT last.
- **CAA.** hickory refuses a tag of more than 15 letters.
- **Compression.** hickory remembers 64 names for a message, ours every one
  within reach of a pointer. So the distinct messages are shorter from ours.
