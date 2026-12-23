# Third-party notices

The Hirsel source in this repository is covered by the [MIT license](LICENSE).
It contains no third-party source code, and no package links a native archive.

Some laws check the implementations against test vectors published in IETF RFCs,
including RFC 3550, RFC 3711, RFC 5769, RFC 5869, RFC 7541, RFC 7714, RFC 8489,
RFC 9204 and RFC 9605. Code components extracted from those documents are available under the
Revised BSD License described in the
[IETF Trust Legal Provisions](https://trustee.ietf.org/documents/trust-legal-provisions/tlp-5/).

The interop launchers build peers from their own upstream repositories at pinned commits:
[dimpl](dtls/interop.py) and OpenSSL for DTLS, and
[coturn and Pion](turn/interop.py) for TURN. None of their code is included here.

Some laws hold short excerpts of other projects' test data:

| Data | Origin | Licence | Where |
|---|---|---|---|
| RTP and RTCP packets with their protected forms | [libSRTP](https://github.com/cisco/libsrtp) `test/srtp_driver.c` at `fd08747f`, copyright Cisco Systems, Inc. | BSD-3-Clause | `srtp/vectors.hirsel` |
| MP4 sample entries and an Ogg Opus header | Firefox `dom/media/test`: `avc-2bytes-nalu.mp4`, `detodos.opus` | MPL-2.0 | `media_container/` |

The Chromium captures, and the media made with FFmpeg and x264, are output of those
programs from synthetic sources and hold none of their code.

## libSRTP test data

```text
Copyright (c) 2001-2017, Cisco Systems, Inc.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

  Redistributions of source code must retain the above copyright
  notice, this list of conditions and the following disclaimer.

  Redistributions in binary form must reproduce the above
  copyright notice, this list of conditions and the following
  disclaimer in the documentation and/or other materials provided
  with the distribution.

  Neither the name of the Cisco Systems, Inc. nor the names of its
  contributors may be used to endorse or promote products derived
  from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS
FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE
COPYRIGHT HOLDERS OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT,
INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT,
STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED
OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Revised BSD License for RFC code components

> Copyright (c) 2010 IETF Trust and the persons identified as authors of the code. All
> rights reserved.

> Copyright (c) 2015 IETF Trust and the persons identified as authors of the code. All
> rights reserved.

> Copyright (c) 2020 IETF Trust and the persons identified as authors of the code. All
> rights reserved.

> Copyright (c) 2022 IETF Trust and the persons identified as authors of the code. All
> rights reserved.

> Copyright (c) 2024 IETF Trust and the persons identified as authors of the code. All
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
