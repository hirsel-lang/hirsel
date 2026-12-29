# SRTP AES-GCM packet protection

This workload exercises the public hirsel.ai/srtp@1 APIs on deterministic,
in-memory RTP and RTCP packets. SplitMix64 seed 0x53525450 creates 65,536
packets. There are 63,488 RTP packets and 2,048 SRTCP sender reports across
16 SSRCs. Voice packets carry 160-byte payloads and video packets carry
1,200-byte payloads. Headers cover CSRC lists, RFC 8285 one-byte and two-byte
extensions, and per-SSRC sequence rollover from 0xff10. A 128-packet jitter
burst is opened in reverse order. Each profile checks 512 negative controls
covering tampered ciphertext and tags, truncated headers, replay and
stale-window packets.

Profiles are AEAD_AES_128_GCM, AEAD_AES_256_GCM, and
AES_CM_128_HMAC_SHA1_80. The pinned public sources are Hirsel realtime
e94b9e2c5228995849b169f0ba909cbd53ef9e06 and Cisco libsrtp 2.8.3
64e5ecf17f546428a3ecd23851489a959a8ba0dd. The latter is shipped as
libsrtp-2.8.3.tar.gz with SHA-256
e6255ed798236a5e65dd709741f4d647cbb19106d72720be388b778cd229734f.
The Makefile verifies that archive and builds it with its OpenSSL backend
enabled. It performs no network access and uses no credentials or media.

The functional oracle exchanges every protected packet through named local
FIFOs in both directions. It compares exact RTP and SRTCP protected bytes,
recovered plaintext, per-SSRC ROC/index state, SRTCP trailer order, and all
rejection classes. Hirsel exposes protect_rtp_into with an immutable source
and caller buffer, while libsrtp public srtp_protect mutates the caller
buffer, so the peer arm copies each preloaded source into its destination
before the call. RTCP uses the corresponding in-place public functions on
both sides. The fixed oracle digests are recorded in answers.txt.

Timed rows preload packets, protected wires, sessions and scratch buffers.
They measure equivalent public operations only, with setup, corpus
generation, key derivation, hashing, FIFO exchange, process startup and perf
control outside the clock. The portable runner has 21 rows, three samples per
engine, and a matched release x86-64-v3 build. The compact evidence files
record the 42-engine runner result, a strict ABAB pair run with raw counters,
and hirsel prof/perf samples. Measurements ran on a 13th Gen Intel Core i9-13900,
with a pinned physical P-core. cpu_atom was not counted in all strict samples,
so no E-core timing is included. The host was busy and the governor was
powersave, which limits timing precision. These are native physical-host
measurements and make no VM speed claim.
