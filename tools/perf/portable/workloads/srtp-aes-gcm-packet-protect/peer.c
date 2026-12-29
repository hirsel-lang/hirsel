#include <inttypes.h>
#include <openssl/evp.h>
#include <srtp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum { STREAMS = 16, RTP = 3968 * STREAMS, COUNT = 4096 * STREAMS, WINDOW = 128,
       FIRST = 0xff10, SOURCE = 0x53520000 };
typedef struct { uint8_t *data; int len; } Packet;
typedef enum { GCM128, GCM256, CM80 } Profile;
typedef enum { VOICE_PROTECT, VIDEO_PROTECT, VOICE_OPEN, VIDEO_OPEN, JITTER_OPEN,
               RTCP_PROTECT, RTCP_OPEN } Row;

static void require(int ok, const char *why)
{
    if (!ok) {
        fprintf(stderr, "%s\n", why);
        exit(1);
    }
}

static void success(srtp_err_status_t status, unsigned i)
{
    if (status != srtp_err_status_ok) {
        fprintf(stderr, "libsrtp status %d at packet %u\n", status, i);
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

static void be(uint8_t *buf, uint64_t x, unsigned width)
{
    while (width) {
        buf[--width] = x;
        x >>= 8;
    }
}

static uint32_t read32(const uint8_t *p)
{
    return (uint32_t)p[0] << 24 | (uint32_t)p[1] << 16 | (uint32_t)p[2] << 8 | p[3];
}

static int voice(unsigned i)
{
    return i / STREAMS < 1088 && (i / STREAMS) % 2 == 0;
}

static unsigned arrival(unsigned i)
{
    return i < WINDOW * STREAMS || i >= RTP ? i : i ^ ((WINDOW - 1) * STREAMS);
}

static Packet blank(int n)
{
    Packet buf = { malloc(n + SRTP_MAX_TRAILER_LEN + 4), 0 };
    require(buf.data != NULL, "packet allocation");
    memset(buf.data, 0, n + 20);
    return buf;
}

static Packet copy(Packet src)
{
    Packet dst = blank(src.len);
    memcpy(dst.data, src.data, src.len);
    dst.len = src.len;
    return dst;
}

static Packet *generate(void)
{
    uint64_t state = 0x53525450;
    Packet *plain = calloc(COUNT, sizeof *plain);
    require(plain != NULL, "corpus allocation");
    for (unsigned i = 0; i < COUNT; i++) {
        unsigned n = i / STREAMS, ssrc = SOURCE + i % STREAMS;
        int header = i >= RTP ? 8 : voice(i) ? 12 : 28;
        int len = header + (i >= RTP ? 20 : voice(i) ? 160 : 1200);
        plain[i] = blank(len);
        plain[i].len = len;
        uint8_t *p = plain[i].data;
        if (i >= RTP) {
            be(p, 0x80c80006, 4);
            be(p + 4, ssrc, 4);
        } else {
            be(p, voice(i) ? 0x806f : 0x9260, 2);
            be(p + 2, FIRST + n, 2);
            be(p + 4, n * 960, 4);
            be(p + 8, ssrc, 4);
            if (!voice(i)) {
                be(p + 12, ssrc ^ 0x01010101, 4);
                be(p + 16, ssrc ^ 0x02020202, 4);
                be(p + 20, n % 4 < 2 ? UINT64_C(0xbede000111203000)
                                     : UINT64_C(0x1000000101022030), 8);
            }
        }
        for (int j = header; j < len; j += 8) {
            uint64_t x = draw(&state);
            for (int k = 0; k < 8 && j + k < len; k++)
                p[j + k] = x >> (8 * k);
        }
    }
    return plain;
}

static srtp_t keyed(Profile profile)
{
    uint8_t key[44] = {0xe1,0xf9,0x7a,0x0d,0x3e,0x01,0x8b,0xe0,0xd6,0x4f,
                       0xa3,0x2c,0x06,0xde,0x41,0x39,0x0e,0xc6,0x75,0xad,
                       0x49,0x8a,0xfe,0xeb,0xb6,0x96,0x0b,0x3a,0xab,0xe6};
    srtp_crypto_policy_t suite = {0};
    if (profile == CM80) {
        srtp_crypto_policy_set_aes_cm_128_hmac_sha1_80(&suite);
    } else {
        unsigned width = profile == GCM128 ? 16 : 32;
        for (unsigned i = 0; i < width; i++) key[i] = i;
        for (unsigned i = 0; i < 12; i++) key[width + i] = 0xa0 + i;
        if (profile == GCM128) srtp_crypto_policy_set_aes_gcm_128_16_auth(&suite);
        else srtp_crypto_policy_set_aes_gcm_256_16_auth(&suite);
    }
    srtp_policy_t policy[STREAMS] = {0};
    for (unsigned i = 0; i < STREAMS; i++) {
        policy[i].ssrc.type = ssrc_specific;
        policy[i].ssrc.value = SOURCE + i;
        policy[i].rtp = policy[i].rtcp = suite;
        policy[i].window_size = WINDOW;
        policy[i].key = key;
        if (i + 1 < STREAMS) policy[i].next = &policy[i + 1];
    }
    srtp_t s = NULL;
    success(srtp_create(&s, policy), 0);
    return s;
}

static void digest(const Packet *packets, unsigned count, char hex[65])
{
    EVP_MD_CTX *ctx = EVP_MD_CTX_new();
    require(ctx && EVP_DigestInit_ex(ctx, EVP_sha256(), NULL), "SHA-256 init");
    for (unsigned i = 0; i < count; i++)
        require(EVP_DigestUpdate(ctx, packets[i].data, packets[i].len), "SHA-256 add");
    uint8_t buf[32];
    require(EVP_DigestFinal_ex(ctx, buf, NULL), "SHA-256 finish");
    EVP_MD_CTX_free(ctx);
    for (unsigned i = 0; i < sizeof buf; i++) sprintf(hex + i * 2, "%02x", buf[i]);
}

static void check_roc(srtp_t s, unsigned i, unsigned high)
{
    uint32_t roc;
    success(srtp_get_stream_roc(s, SOURCE + i % STREAMS, &roc), i);
    require(roc == high >> 16, "stream ROC mismatch");
}

static Packet *seal(Profile p, const Packet *plain)
{
    Packet *wires = calloc(COUNT, sizeof *wires);
    require(wires != NULL, "wire allocation");
    srtp_t tx = keyed(p);
    for (unsigned i = 0; i < COUNT; i++) {
        Packet b = copy(plain[i]);
        if (i < RTP) {
            success(srtp_protect(tx, b.data, &b.len), i);
            check_roc(tx, i, FIRST + i / STREAMS);
        } else {
            success(srtp_protect_rtcp(tx, b.data, &b.len), i);
        }
        require(b.len == plain[i].len + (i >= RTP ? 4 : 0) + (p == CM80 ? 10 : 16),
                "protected length mismatch");
        wires[i] = b;
    }
    success(srtp_dealloc(tx), 0);
    return wires;
}

static Packet *exchange(const Packet *wires, FILE *f, FILE *reply)
{
    Packet *received = calloc(COUNT, sizeof *received);
    require(received && f, "open Hirsel stream");
    for (unsigned i = 0; i < COUNT; i++) {
        received[i] = blank(wires[i].len);
        received[i].len = wires[i].len;
        require(fread(received[i].data, received[i].len, 1, f) == 1, "short Hirsel stream");
    }
    require(fgetc(f) == EOF && !ferror(f) && fclose(f) == 0, "trailing Hirsel bytes");
    f = reply;
    require(f != NULL, "open peer stream");
    for (unsigned i = 0; i < COUNT; i++)
        require(fwrite(wires[i].data, wires[i].len, 1, f) == 1, "write peer packet");
    require(fclose(f) == 0, "close peer stream");
    for (unsigned i = 0; i < COUNT; i++) {
        if (memcmp(received[i].data, wires[i].data, wires[i].len)) {
            fprintf(stderr, "different protected packet %u\n", i);
            exit(1);
        }
    }
    return received;
}

static int rejection(srtp_t rx, Packet buf, srtp_err_status_t want)
{
    srtp_err_status_t got = srtp_unprotect(rx, buf.data, &buf.len);
    free(buf.data);
    if (got != want) {
        fprintf(stderr, "rejection status %d, expected %d\n", got, want);
        exit(1);
    }
    switch (got) {
    case srtp_err_status_replay_fail: return 1;
    case srtp_err_status_replay_old: return 2;
    case srtp_err_status_auth_fail: return 3;
    case srtp_err_status_bad_param: return 4;
    default: exit(1);
    }
}

static void verify(const char *name, Profile p, const Packet *plain, const Packet *wires, FILE *input_wire, FILE *reply)
{
    Packet *received = exchange(wires, input_wire, reply);
    srtp_t rx = keyed(p);
    uint8_t events[COUNT * 8 + 512];
    int at = 0;
    for (unsigned i = 0; i < WINDOW; i++) {
        Packet bad = copy(received[i]);
        bad.data[(i < 64 ? plain[i].len : bad.len) - 1] ^= 1;
        events[at++] = rejection(rx, bad, srtp_err_status_auth_fail);
        Packet short_header = copy(received[i]);
        short_header.len = 8;
        events[at++] = rejection(rx, short_header, srtp_err_status_bad_param);
    }
    unsigned high[STREAMS] = {0};
    for (unsigned j = 0; j < COUNT; j++) {
        unsigned i = arrival(j), index;
        Packet b = copy(received[i]);
        if (i < RTP) {
            success(srtp_unprotect(rx, b.data, &b.len), i);
            unsigned *top = &high[i % STREAMS];
            if (FIRST + i / STREAMS > *top) *top = FIRST + i / STREAMS;
            check_roc(rx, i, *top);
            unsigned seq = b.data[2] * 256u + b.data[3];
            index = (*top & ~65535u) | seq;
            if (index > *top) index -= 65536;
            require(index == FIRST + i / STREAMS, "received RTP index");
        } else {
            index = read32(b.data + (p == CM80 ? plain[i].len : b.len - 4));
            require(index == (0x80000000u | (1 + (i - RTP) / STREAMS)), "SRTCP trailer");
            index &= 0x7fffffffu;
            success(srtp_unprotect_rtcp(rx, b.data, &b.len), i);
        }
        require(b.len == plain[i].len && !memcmp(b.data, plain[i].data, b.len), "plaintext");
        be(events + at, index, 8);
        at += 8;
        free(b.data);
    }
    for (unsigned i = 0; i < WINDOW; i++) {
        events[at++] = rejection(rx, copy(received[RTP - WINDOW + i]), srtp_err_status_replay_fail);
        events[at++] = rejection(rx, copy(received[i]), srtp_err_status_replay_old);
    }
    require(at == sizeof events, "state trace length");
    char input[65], output[65], trace[65];
    digest(plain, COUNT, input);
    digest(received, COUNT, output);
    digest(&(Packet){events, at}, 1, trace);
    printf("%s packets=%d rtp=%d rtcp=%d controls=%d plain=%s wire=%s state=%s\n",
           name, COUNT, RTP, COUNT - RTP, at - COUNT * 8, input, output, trace);
    success(srtp_dealloc(rx), 0);
    for (unsigned i = 0; i < COUNT; i++) free(received[i].data);
    free(received);
}

static uint64_t now(void)
{
    struct timespec t;
    require(!clock_gettime(CLOCK_MONOTONIC, &t), "clock");
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void toggle(int enabled, const char *ctl, const char *ack, const char *message)
{
    if (!enabled) return;
    FILE *f = fopen(ctl, "w");
    require(f && fputs(message, f) >= 0 && !fclose(f), "perf control");
    char response[5];
    f = fopen(ack, "r");
    require(f && fread(response, 1, 5, f) == 5 && !memcmp(response, "ack\n", 5)
            && !fclose(f), "perf acknowledgement");
}

static int selected(Row row, unsigned i)
{
    switch (row) {
    case VOICE_PROTECT: case VOICE_OPEN: return i < RTP && voice(i);
    case VIDEO_PROTECT: case VIDEO_OPEN: return i < RTP && !voice(i);
    case JITTER_OPEN: return i < RTP;
    case RTCP_PROTECT: case RTCP_OPEN: return i >= RTP;
    }
    exit(1);
}

static void run(const char *op, Profile p, const Packet *plain, const char *ctl, const char *ack)
{
    static const char *names[] = {"voice-protect", "video-protect", "voice-open", "video-open",
                                  "jitter-open", "rtcp-protect", "rtcp-open"};
    Row row = VOICE_PROTECT;
    while (row <= RTCP_OPEN && strcmp(op, names[row])) row++;
    require(row <= RTCP_OPEN, "unknown operation");
    int opening = strstr(op, "-open") != NULL;
    Packet *wires = opening ? seal(p, plain) : NULL;
    Packet *buffers = calloc(COUNT, sizeof *buffers);
    unsigned *order = calloc(COUNT, sizeof *order);
    require(buffers && order, "allocate row");
    unsigned count = 0, total = 0;
    for (unsigned j = 0; j < COUNT; j++) {
        unsigned i = row == JITTER_OPEN ? arrival(j) : j;
        if (!selected(row, i)) continue;
        order[count] = i;
        total += plain[i].len;
        buffers[count++] = opening ? copy(wires[i]) : i >= RTP ? copy(plain[i]) : blank(plain[i].len);
    }
    srtp_t s = keyed(p);
    int counted = ctl && !access(ctl, F_OK);
    toggle(counted, ctl, ack, "enable\n");
    uint64_t start = now();
    switch (row) {
    case VOICE_PROTECT: case VIDEO_PROTECT:
        for (unsigned j = 0; j < count; j++) {
            Packet src = plain[order[j]];
            buffers[j].len = src.len;
            memcpy(buffers[j].data, src.data, src.len);
            success(srtp_protect(s, buffers[j].data, &buffers[j].len), j);
        }
        break;
    case VOICE_OPEN: case VIDEO_OPEN: case JITTER_OPEN:
        for (unsigned j = 0; j < count; j++)
            success(srtp_unprotect(s, buffers[j].data, &buffers[j].len), j);
        break;
    case RTCP_PROTECT:
        for (unsigned j = 0; j < count; j++)
            success(srtp_protect_rtcp(s, buffers[j].data, &buffers[j].len), j);
        break;
    case RTCP_OPEN:
        for (unsigned j = 0; j < count; j++)
            success(srtp_unprotect_rtcp(s, buffers[j].data, &buffers[j].len), j);
        break;
    }
    uint64_t ns = now() - start;
    toggle(counted, ctl, ack, "disable\n");
    if (opening) {
        for (unsigned j = 0; j < count; j++) {
            Packet want = plain[order[j]];
            require(want.len == buffers[j].len && !memcmp(want.data, buffers[j].data, want.len),
                    "row plaintext");
        }
    }
    char hash[65];
    digest(buffers, count, hash);
    printf("{\"packets\":%u,\"bytes\":%u,\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
           count, total, hash, ns);
    success(srtp_dealloc(s), 0);
    for (unsigned j = 0; j < count; j++) free(buffers[j].data);
    if (wires) for (unsigned i = 0; i < COUNT; i++) free(wires[i].data);
    free(wires);
    free(buffers);
    free(order);
}

int main(int argc, char **argv)
{
    require(argc == 3 || argc == 5, "peer OP PROFILE [CTL ACK]");
    success(srtp_init(), 0);
    require(srtp_get_version() == 0x02080003, "expected libsrtp 2.8.3");
    Profile p = !strcmp(argv[2], "gcm128") ? GCM128 : !strcmp(argv[2], "gcm256") ? GCM256 : CM80;
    require(p != CM80 || !strcmp(argv[2], "cm80"), "unknown profile");
    int checking = !strcmp(argv[1], "check");
    FILE *reply = checking ? fopen("peer.wire", "r+b") : NULL;
    FILE *input = checking ? fopen("hirsel.wire", "rb") : NULL;
    Packet *plain = generate();
    if (checking) {
        Packet *wires = seal(p, plain);
        verify(argv[2], p, plain, wires, input, reply);
        for (unsigned i = 0; i < COUNT; i++) free(wires[i].data);
        free(wires);
    } else {
        run(argv[1], p, plain, argc == 5 ? argv[3] : NULL, argc == 5 ? argv[4] : NULL);
    }
    for (unsigned i = 0; i < COUNT; i++) free(plain[i].data);
    free(plain);
    success(srtp_shutdown(), 0);
    return 0;
}
