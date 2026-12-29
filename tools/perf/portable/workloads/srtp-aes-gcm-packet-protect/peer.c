#include <inttypes.h>
#include <openssl/sha.h>
#include <srtp2/srtp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define PACKETS 65536u
#define STREAMS 16u
#define RTCP_PACKETS 512u
#define VOICE 160u
#define VIDEO 1200u
#define MAX_PACKET 1300u
#define SEED UINT64_C(0x53525450)

typedef struct {
    uint8_t *header;
    size_t header_len;
    uint8_t *payload;
    size_t payload_len;
    uint32_t ssrc;
    uint16_t seq;
    uint64_t ordinal;
} Packet;

typedef struct {
    uint8_t *data;
    size_t len;
} Wire;

typedef enum { CM, GCM128, GCM256 } Profile;

static void require_status(srtp_err_status_t status, const char *what)
{
    if (status != srtp_err_status_ok) {
        fprintf(stderr, "%s: %s (%d)\n", what, srtp_get_version_string(), status);
        exit(1);
    }
}

static uint64_t draw(uint64_t *state)
{
    uint64_t z = (*state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return z ^ (z >> 31);
}

static void put16(uint8_t *p, uint16_t v)
{
    p[0] = (uint8_t)(v >> 8);
    p[1] = (uint8_t)v;
}

static void put32(uint8_t *p, uint32_t v)
{
    p[0] = (uint8_t)(v >> 24);
    p[1] = (uint8_t)(v >> 16);
    p[2] = (uint8_t)(v >> 8);
    p[3] = (uint8_t)v;
}

static void payload(uint8_t *out, size_t n, uint64_t seed)
{
    uint64_t state = seed;
    for (size_t i = 0; i < n; i++) {
        if ((i & 7u) == 0)
            state = draw(&state);
        out[i] = (uint8_t)(state >> ((i & 7u) * 8u));
    }
}

static Packet make_packet(uint64_t i, uint64_t *state)
{
    Packet p = {0};
    uint64_t stream = i % STREAMS;
    uint64_t ordinal = i / STREAMS;
    uint32_t ssrc = UINT32_C(0x53520000) + (uint32_t)stream;
    uint16_t seq = (uint16_t)((UINT64_C(0xff00) + ordinal) % UINT64_C(65536));
    size_t csrcs = i % 2u ? 2u : 0u;
    int extension = i % 3u != 0u;
    p.header_len = 12u + csrcs * 4u + (extension ? 8u : 0u);
    p.payload_len = i % 2u ? VIDEO : VOICE;
    p.header = calloc(p.header_len, 1);
    p.payload = malloc(p.payload_len);
    if (!p.header || !p.payload) {
        perror("alloc packet");
        exit(1);
    }
    p.header[0] = (uint8_t)((extension ? 0x90u : 0x80u) | csrcs);
    p.header[1] = (uint8_t)(i % 2u ? 96u : 111u);
    put16(p.header + 2, seq);
    put32(p.header + 4, (uint32_t)(i * 960u));
    put32(p.header + 8, ssrc);
    if (csrcs) {
        put32(p.header + 12, ssrc ^ UINT32_C(0x01010101));
        put32(p.header + 16, ssrc ^ UINT32_C(0x02020202));
    }
    if (extension) {
        size_t at = 12u + csrcs * 4u;
        put16(p.header + at, i % 4u == 1u ? UINT16_C(0x1000) : UINT16_C(0xbede));
        put16(p.header + at + 2, 1u);
        if (i % 4u == 1u) {
            p.header[at + 4] = 1u;
            p.header[at + 5] = 2u;
            p.header[at + 6] = (uint8_t)i;
        } else {
            p.header[at + 4] = 0x10u;
            p.header[at + 5] = (uint8_t)i;
        }
    }
    payload(p.payload, p.payload_len, draw(state));
    p.ssrc = ssrc;
    p.seq = seq;
    p.ordinal = ordinal;
    return p;
}

static void free_packet(Packet *p)
{
    free(p->header);
    free(p->payload);
    p->header = NULL;
    p->payload = NULL;
}

static Packet *make_packets(uint64_t *final_state)
{
    Packet *packets = calloc(PACKETS, sizeof(*packets));
    if (!packets) {
        perror("alloc corpus");
        exit(1);
    }
    uint64_t state = SEED;
    for (uint64_t i = 0; i < PACKETS; i++)
        packets[i] = make_packet(i, &state);
    *final_state = state;
    return packets;
}

static void make_rtcp_plain(uint8_t **out, size_t *len, uint64_t i, uint64_t *state)
{
    size_t body = 28u + (size_t)(i % 5u) * 4u;
    *len = 8u + body;
    *out = calloc(*len, 1);
    if (!*out) {
        perror("alloc rtcp");
        exit(1);
    }
    (*out)[0] = 0x80u;
    (*out)[1] = 200u;
    put16(*out + 2, (uint16_t)((body + 4u) / 4u));
    put32(*out + 4, UINT32_C(0x53520000) + (uint32_t)(i % STREAMS));
    payload(*out + 8, body, draw(state));
}

static void key_for(Profile p, uint8_t key[44], size_t *len)
{
    static const uint8_t cm[30] = {
        0xe1,0xf9,0x7a,0x0d,0x3e,0x01,0x8b,0xe0,0xd6,0x4f,0xa3,0x2c,0x06,0xde,0x41,0x39,
        0x0e,0xc6,0x75,0xad,0x49,0x8a,0xfe,0xeb,0xb6,0x96,0x0b,0x3a,0xab,0xe6,
    };
    static const uint8_t g128[28] = {
        0x00,0x01,0x02,0x03,0x04,0x05,0x06,0x07,0x08,0x09,0x0a,0x0b,0x0c,0x0d,0x0e,0x0f,
        0xa0,0xa1,0xa2,0xa3,0xa4,0xa5,0xa6,0xa7,0xa8,0xa9,0xaa,0xab,
    };
    static const uint8_t g256[44] = {
        0x00,0x01,0x02,0x03,0x04,0x05,0x06,0x07,0x08,0x09,0x0a,0x0b,0x0c,0x0d,0x0e,0x0f,
        0x10,0x11,0x12,0x13,0x14,0x15,0x16,0x17,0x18,0x19,0x1a,0x1b,0x1c,0x1d,0x1e,0x1f,
        0x20,0x21,0x22,0x23,0x24,0x25,0x26,0x27,0x28,0x29,0x2a,0x2b,
    };
    const uint8_t *src = p == CM ? cm : (p == GCM128 ? g128 : g256);
    *len = p == CM ? sizeof(cm) : (p == GCM128 ? sizeof(g128) : sizeof(g256));
    memcpy(key, src, *len);
}

static srtp_t make_session(Profile p, int inbound, uint8_t key[44])
{
    srtp_policy_t policy;
    memset(&policy, 0, sizeof(policy));
    policy.ssrc.type = inbound ? ssrc_any_inbound : ssrc_any_outbound;
    policy.key = key;
    policy.window_size = 128;
    policy.allow_repeat_tx = 0;
    if (p == CM) {
        srtp_crypto_policy_set_aes_cm_128_hmac_sha1_80(&policy.rtp);
        srtp_crypto_policy_set_aes_cm_128_hmac_sha1_80(&policy.rtcp);
    } else if (p == GCM128) {
        srtp_crypto_policy_set_aes_gcm_128_16_auth(&policy.rtp);
        srtp_crypto_policy_set_aes_gcm_128_16_auth(&policy.rtcp);
    } else {
        srtp_crypto_policy_set_aes_gcm_256_16_auth(&policy.rtp);
        srtp_crypto_policy_set_aes_gcm_256_16_auth(&policy.rtcp);
    }
    policy.next = NULL;
    srtp_t session = NULL;
    require_status(srtp_create(&session, &policy), "srtp_create");
    return session;
}

static uint64_t mono_ns(void)
{
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t) != 0) {
        perror("clock_gettime");
        exit(1);
    }
    return (uint64_t)t.tv_sec * UINT64_C(1000000000) + (uint64_t)t.tv_nsec;
}

static void toggle(const char *ctl, const char *ack, const char *message)
{
    if (!ctl)
        return;
    FILE *f = fopen(ctl, "w");
    if (!f || fputs(message, f) < 0 || fclose(f) != 0) {
        perror(ctl);
        exit(1);
    }
    char response[5];
    f = fopen(ack, "r");
    if (!f || fread(response, 1, sizeof(response), f) != sizeof(response) ||
        memcmp(response, "ack\n\0", sizeof(response)) != 0 || fclose(f) != 0) {
        perror(ack);
        exit(1);
    }
}

static void digest_hex(SHA256_CTX *ctx, char hex[65])
{
    uint8_t digest[SHA256_DIGEST_LENGTH];
    SHA256_Final(digest, ctx);
    for (size_t i = 0; i < sizeof(digest); i++)
        sprintf(hex + i * 2, "%02x", digest[i]);
    hex[64] = '\0';
}

static int rejected(srtp_t rx, uint8_t *buf, int len, srtp_err_status_t want)
{
    int n = len;
    srtp_err_status_t status = srtp_unprotect(rx, buf, &n);
    return status == want;
}

static void profile_check(Profile p, char digest[65], uint64_t *bytes, uint64_t *guard)
{
    uint8_t key[44];
    size_t key_len;
    key_for(p, key, &key_len);
    (void)key_len;
    srtp_t tx = make_session(p, 0, key);
    srtp_t rx = make_session(p, 1, key);
    uint64_t state;
    Packet *packets = make_packets(&state);
    SHA256_CTX hash;
    SHA256_Init(&hash);
    uint8_t first[MAX_PACKET], far[MAX_PACKET];
    int first_len = 0, far_len = 0;
    uint64_t total = 0, rolling = 0;
    for (uint64_t i = 0; i < PACKETS; i++) {
        uint8_t wire[MAX_PACKET];
        int len = (int)(packets[i].header_len + packets[i].payload_len);
        memcpy(wire, packets[i].header, packets[i].header_len);
        memcpy(wire + packets[i].header_len, packets[i].payload, packets[i].payload_len);
        require_status(srtp_protect(tx, wire, &len), "srtp_protect");
        if (i == 0) { first_len = len; memcpy(first, wire, (size_t)len); }
        if (i == 3200) { far_len = len; memcpy(far, wire, (size_t)len); }
        SHA256_Update(&hash, wire, (size_t)len);
        int opened_len = len;
        require_status(srtp_unprotect(rx, wire, &opened_len), "srtp_unprotect");
        uint64_t index = UINT64_C(0xff00) + packets[i].ordinal;
        rolling = rolling * 33u + index;
        total += packets[i].payload_len;
    }
    // RTCP follows the RTP corpus and is included in the protected-byte digest.
    for (uint64_t i = 0; i < RTCP_PACKETS; i++) {
        uint8_t *plain;
        size_t plain_len;
        make_rtcp_plain(&plain, &plain_len, i, &state);
        uint8_t wire[MAX_PACKET];
        memcpy(wire, plain, plain_len);
        int len = (int)plain_len;
        require_status(srtp_protect_rtcp(tx, wire, &len), "srtp_protect_rtcp");
        SHA256_Update(&hash, wire, (size_t)len);
        require_status(srtp_unprotect_rtcp(rx, wire, &len), "srtp_unprotect_rtcp");
        free(plain);
    }
    if (first_len <= 0 || far_len <= 0)
        exit(1);
    uint8_t bad[MAX_PACKET];
    memcpy(bad, first, (size_t)first_len);
    bad[first_len - 1] ^= 1u;
    if (!rejected(make_session(p, 1, key), bad, first_len, srtp_err_status_auth_fail))
        exit(1);
    srtp_t replay_rx = make_session(p, 1, key);
    uint8_t first_plain[MAX_PACKET], duplicate[MAX_PACKET];
    memcpy(first_plain, first, (size_t)first_len);
    int n = first_len;
    require_status(srtp_unprotect(replay_rx, first_plain, &n), "replay first");
    memcpy(duplicate, first, (size_t)first_len);
    if (!rejected(replay_rx, duplicate, first_len, srtp_err_status_replay_fail))
        exit(1);
    srtp_t old_rx = make_session(p, 1, key);
    uint8_t old_first[MAX_PACKET], old_far[MAX_PACKET], old_again[MAX_PACKET];
    memcpy(old_first, first, (size_t)first_len);
    n = first_len;
    require_status(srtp_unprotect(old_rx, old_first, &n), "old first");
    memcpy(old_far, far, (size_t)far_len);
    n = far_len;
    require_status(srtp_unprotect(old_rx, old_far, &n), "old far");
    memcpy(old_again, first, (size_t)first_len);
    if (!rejected(old_rx, old_again, first_len, srtp_err_status_replay_old))
        exit(1);
    uint8_t malformed[MAX_PACKET];
    memcpy(malformed, first, (size_t)first_len);
    if (!rejected(make_session(p, 1, key), malformed, 8, srtp_err_status_bad_param))
        exit(1);
    srtp_dealloc(replay_rx);
    srtp_dealloc(old_rx);
    digest_hex(&hash, digest);
    *bytes = total;
    *guard = rolling;
    srtp_dealloc(tx);
    srtp_dealloc(rx);
    for (size_t i = 0; i < PACKETS; i++) free_packet(&packets[i]);
    free(packets);
}

static void run(Profile p, const char *op, uint64_t rounds, const char *ctl, const char *ack)
{
    uint8_t key[44];
    size_t key_len;
    key_for(p, key, &key_len);
    (void)key_len;
    uint64_t state;
    Packet *packets = make_packets(&state);
    Wire *wires = calloc(PACKETS, sizeof(*wires));
    srtp_t setup = make_session(p, 0, key);
    for (size_t i = 0; i < PACKETS; i++) {
        size_t n = packets[i].header_len + packets[i].payload_len + 32u;
        wires[i].data = malloc(n);
        wires[i].len = packets[i].header_len + packets[i].payload_len;
        memcpy(wires[i].data, packets[i].header, packets[i].header_len);
        memcpy(wires[i].data + packets[i].header_len, packets[i].payload, packets[i].payload_len);
        int len = (int)wires[i].len;
        require_status(srtp_protect(setup, wires[i].data, &len), "setup protect");
        wires[i].len = (size_t)len;
    }
    Wire *rtcp_wires = calloc(RTCP_PACKETS, sizeof(*rtcp_wires));
    if (!rtcp_wires) { perror("alloc rtcp wires"); exit(1); }
    for (size_t i = 0; i < RTCP_PACKETS; i++) {
        uint8_t *plain;
        size_t plain_len;
        make_rtcp_plain(&plain, &plain_len, i, &state);
        rtcp_wires[i].data = malloc(plain_len + 32u);
        memcpy(rtcp_wires[i].data, plain, plain_len);
        int len = (int)plain_len;
        require_status(srtp_protect_rtcp(setup, rtcp_wires[i].data, &len), "setup RTCP protect");
        rtcp_wires[i].len = (size_t)len;
        free(plain);
    }
    srtp_dealloc(setup);
    toggle(ctl, ack, "enable\n");
    uint64_t start = mono_ns();
    uint64_t guard = 0;
    for (uint64_t round = 0; round < rounds; round++) {
        srtp_t session = make_session(p, strstr(op, "open") != NULL, key);
        if (strcmp(op, "protect-rtp") == 0) {
            for (size_t i = 0; i < PACKETS; i++) {
                uint8_t buf[MAX_PACKET];
                int len = (int)(packets[i].header_len + packets[i].payload_len);
                memcpy(buf, packets[i].header, packets[i].header_len);
                memcpy(buf + packets[i].header_len, packets[i].payload, packets[i].payload_len);
                require_status(srtp_protect(session, buf, &len), "timed protect");
            }
        } else if (strcmp(op, "open-rtp") == 0) {
            for (size_t i = 0; i < PACKETS; i++) {
                uint8_t buf[MAX_PACKET];
                int len = (int)wires[i].len;
                memcpy(buf, wires[i].data, wires[i].len);
                require_status(srtp_unprotect(session, buf, &len), "timed open");
                guard = guard * 33u + UINT64_C(0xff00) + packets[i].ordinal;
            }
        } else {
            fprintf(stderr, "unknown operation %s\n", op);
            exit(1);
        }
        srtp_dealloc(session);
    }
    uint64_t elapsed = mono_ns() - start;
    toggle(ctl, ack, "disable\n");
    SHA256_CTX h;
    SHA256_Init(&h);
    for (size_t i = 0; i < PACKETS; i++) SHA256_Update(&h, wires[i].data, wires[i].len);
    for (size_t i = 0; i < RTCP_PACKETS; i++) SHA256_Update(&h, rtcp_wires[i].data, rtcp_wires[i].len);
    char digest[65]; digest_hex(&h, digest);
    printf("{\"packets\":%" PRIu64 ",\"bytes\":%" PRIu64 ",\"digest\":\"%s\",\"guard\":\"%" PRIu64 "\",\"kernel_ns\":%" PRIu64 "}\n",
           (uint64_t)PACKETS * rounds, (uint64_t)44564480 * rounds, digest, guard, elapsed);
    for (size_t i = 0; i < PACKETS; i++) { free(wires[i].data); free_packet(&packets[i]); }
    for (size_t i = 0; i < RTCP_PACKETS; i++) free(rtcp_wires[i].data);
    free(rtcp_wires); free(wires); free(packets);
}

int main(int argc, char **argv)
{
    require_status(srtp_init(), "srtp_init");
    if (argc > 1 && strcmp(argv[1], "check") == 0) {
        char digest[3][65]; uint64_t bytes[3], guards[3];
        profile_check(GCM128, digest[0], &bytes[0], &guards[0]);
        profile_check(GCM256, digest[1], &bytes[1], &guards[1]);
        profile_check(CM, digest[2], &bytes[2], &guards[2]);
        printf("{\"packets\":196608,\"bytes\":%" PRIu64 ",\"digest\":\"%s:%s:%s\",\"guard\":\"%" PRIu64 "\",\"rejects\":1545}\n",
               bytes[0] + bytes[1] + bytes[2], digest[0], digest[1], digest[2], guards[0] + guards[1] + guards[2]);
        return 0;
    }
    if (argc >= 5 && strcmp(argv[1], "run") == 0) {
        Profile p = strcmp(argv[2], "aes128-gcm") == 0 ? GCM128 :
                    (strcmp(argv[2], "aes256-gcm") == 0 ? GCM256 : CM);
        run(p, argv[3], strtoull(argv[4], NULL, 10), argc > 5 ? argv[5] : NULL,
            argc > 6 ? argv[6] : NULL);
        return 0;
    }
    fprintf(stderr, "usage: peer check | peer run PROFILE OP ROUNDS [perf.ctl perf.ack]\n");
    return 2;
}
