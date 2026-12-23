# Third-party notices

The Hirsel source in this repository is covered by the [MIT license](LICENSE).
It contains no third-party source code, and no package links a native archive.

Some laws check the implementations against test vectors published in IETF RFCs,
including RFC 3550, RFC 3711, RFC 5769, RFC 5869, RFC 7541, RFC 7714, RFC 8489,
RFC 9204 and RFC 9605. Code components extracted from those documents are available under the
Revised BSD License described in the
[IETF Trust Legal Provisions](https://trustee.ietf.org/documents/trust-legal-provisions/).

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
