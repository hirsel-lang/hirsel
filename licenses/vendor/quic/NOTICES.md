# Third-party notices

The Hirsel source in this repository is covered by the [MIT license](LICENSE).

The laws use test vectors published in IETF RFCs. Code components extracted
from those documents are available under the Revised BSD License described in the
[IETF Trust Legal Provisions](https://trustee.ietf.org/documents/trust-legal-provisions/tlp-5/).

The interop launchers use independently maintained peers, including quinn,
quiche and MsQuic. Their code is not included in this repository.

RFC 9000 §4.5 covers final stream size. The law `rfc9000_final_size_traces` replays all 36 two-frame histories over a live pair of in-memory endpoints.
The model in `proofs/StreamEnd.tla` emits the expected traces with TLC 1.7.4
(tla2tools.jar SHA-256 `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`).
From `proofs` run `java -cp /path/to/tla2tools.jar tlc2.TLC -workers 2 StreamEnd`.

The model in `proofs/WriterLine.tla` covers the line in `writers.hirsel`: no room is granted twice, and every
waiting stream gets its turn. From `proofs` run
`java -cp /path/to/tla2tools.jar tlc2.TLC -workers 8 -lncheck final WriterLine`.

## Revised BSD License for RFC code components

> Copyright (c) 2017 IETF Trust and the persons identified as authors of the code. All
> rights reserved.

> Copyright (c) 2018 IETF Trust and the persons identified as authors of the code. All
> rights reserved.

> Copyright (c) 2021 IETF Trust and the persons identified as authors of the code. All
> rights reserved.

> Redistribution and use in source and binary forms, with or without modification, are
> permitted provided that the following conditions are met:

> Redistributions of source code must retain the above copyright notice, this list of
> conditions and the following disclaimer.

> Redistributions in binary form must reproduce the above copyright notice, this list
> of conditions and the following disclaimer in the documentation and/or other
> materials provided with the distribution.

> Neither the name of Internet Society, IETF or IETF Trust, nor the names of specific
> contributors, may be used to endorse or promote products derived from this software
> without specific prior written permission.

> THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS “AS IS” AND ANY
> EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
> WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
> IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT,
> INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
> NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
> PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY,
> WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
> ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
> POSSIBILITY OF SUCH DAMAGE.
