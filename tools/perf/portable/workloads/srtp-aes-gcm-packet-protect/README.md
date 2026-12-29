# SRTP AES-GCM packet protection

This workload exercises the public `hirsel.ai/srtp@1` APIs on deterministic,
in-memory RTP and RTCP packets. SplitMix64 seed `0x53525450` creates 65,536
packets over 16 SSRCs. Voice packets carry 160-byte payloads and video packets
carry 1,200-byte payloads. Headers cover CSRC lists, RFC 8285 one-byte and
two-byte extensions, and per-SSRC sequence rollover from `0xff00`. A 128-packet
jitter burst is opened in reverse order. The check also exercises 512 tampered
packets and fixed Replayed, TooOld and Malformed controls for each profile.

Profiles are `AEAD_AES_128_GCM`, `AEAD_AES_256_GCM`, and
`AES_CM_128_HMAC_SHA1_80`. Protected RTP and RTCP bytes are hashed before any
oracle work. `peer.c` uses only the pinned public libsrtp 2.8.3 API and requires
the already-built optimized source at
`$HOME/.cache/hirsel-bench-peers/srtp_aes_gcm_packet_protect/libsrtp-2.8.3`.
The Makefile deliberately has no download step, so setup remains offline.

Timed rows preload plaintext and protected arrays and key sessions before the
clock starts. They measure only RTP protect/open for 160-byte voice and 1,200-byte
video mixtures. RTCP protect/open rows are included as functional coverage and
use a separate 512-packet timed arm. Hashing, corpus construction, key setup,
process startup, and perf control are outside the measured region.
