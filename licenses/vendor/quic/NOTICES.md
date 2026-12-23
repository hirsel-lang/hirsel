# Third-party notices

The Hirsel source in this repository is covered by the [MIT license](LICENSE).

The laws use test vectors published in IETF RFCs. Code components extracted
from those documents are available under the Revised BSD License described in the
[IETF Trust Legal Provisions](https://trustee.ietf.org/documents/trust-legal-provisions/).

The interop launchers use independently maintained peers, including quinn,
quiche and MsQuic. Their code is not included in this repository.

RFC 9000 §4.5 covers final stream size. The law `rfc9000_final_size_traces` replays all 36 two-frame histories over a live pair of in-memory endpoints.
The model in `proofs/StreamEnd.tla` emits the expected traces with TLC 1.7.4
(tla2tools.jar SHA-256 `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`).
From `proofs` run `java -cp /path/to/tla2tools.jar tlc2.TLC -workers 2 StreamEnd`.

The model in `proofs/WriterLine.tla` covers the line in `writers.hirsel`: no room is granted twice, and every
waiting stream gets its turn. From `proofs` run
`java -cp /path/to/tla2tools.jar tlc2.TLC -workers 8 -lncheck final WriterLine`.
