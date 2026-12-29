#define _POSIX_C_SOURCE 200809L

#include "corpus.h"
#include "qoi.h"

#include <fcntl.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

struct byte_buf {
    uint8_t *data;
    size_t len;
    size_t cap;
};

static void die(const char *message) {
    fprintf(stderr, "qoi peer: %s\n", message);
    exit(1);
}

static void reserve(struct byte_buf *b, size_t extra) {
    if (extra <= b->cap - b->len)
        return;
    size_t cap = b->cap ? b->cap : 65536;
    while (cap < b->len + extra)
        cap *= 2;
    uint8_t *next = realloc(b->data, cap);
    if (!next)
        die("out of memory");
    b->data = next;
    b->cap = cap;
}

static void push(struct byte_buf *b, uint8_t value) {
    reserve(b, 1);
    b->data[b->len++] = value;
}

static void append(struct byte_buf *b, const void *data, size_t len) {
    reserve(b, len);
    memcpy(b->data + b->len, data, len);
    b->len += len;
}

static void append_u32le(struct byte_buf *b, uint32_t v) {
    uint8_t bytes[4] = {(uint8_t)v, (uint8_t)(v >> 8), (uint8_t)(v >> 16), (uint8_t)(v >> 24)};
    append(b, bytes, sizeof(bytes));
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        die("clock_gettime failed");
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

static bool has_perf_ctl(const char *dir) {
    if (!dir || !dir[0])
        return false;
    char path[1024];
    struct stat st;
    snprintf(path, sizeof(path), "%s/perf.ctl", dir);
    return stat(path, &st) == 0;
}

static void perf_ctl(const char *dir, const char *command) {
    if (!dir)
        return;
    char ctl_path[1024], ack_path[1024];
    snprintf(ctl_path, sizeof(ctl_path), "%s/perf.ctl", dir);
    snprintf(ack_path, sizeof(ack_path), "%s/perf.ack", dir);
    int ctl = open(ctl_path, O_WRONLY);
    if (ctl < 0)
        die("open perf.ctl failed");
    size_t len = strlen(command), at = 0;
    while (at < len) {
        ssize_t n = write(ctl, command + at, len - at);
        if (n <= 0)
            die("write perf.ctl failed");
        at += (size_t)n;
    }
    close(ctl);
    int ack_fd = open(ack_path, O_RDONLY);
    if (ack_fd < 0)
        die("open perf.ack failed");
    char ack[5];
    at = 0;
    while (at < sizeof(ack)) {
        ssize_t n = read(ack_fd, ack + at, sizeof(ack) - at);
        if (n <= 0)
            die("read perf.ack failed");
        at += (size_t)n;
    }
    close(ack_fd);
    if (memcmp(ack, "ack\n\0", sizeof(ack)) != 0)
        die("perf did not acknowledge");
}

struct sha256_ctx {
    uint32_t h[8];
    uint64_t total;
    uint8_t block[64];
    size_t used;
};

static const uint32_t SHA_K[64] = {
    0x428a2f98U, 0x71374491U, 0xb5c0fbcfU, 0xe9b5dba5U, 0x3956c25bU, 0x59f111f1U, 0x923f82a4U, 0xab1c5ed5U,
    0xd807aa98U, 0x12835b01U, 0x243185beU, 0x550c7dc3U, 0x72be5d74U, 0x80deb1feU, 0x9bdc06a7U, 0xc19bf174U,
    0xe49b69c1U, 0xefbe4786U, 0x0fc19dc6U, 0x240ca1ccU, 0x2de92c6fU, 0x4a7484aaU, 0x5cb0a9dcU, 0x76f988daU,
    0x983e5152U, 0xa831c66dU, 0xb00327c8U, 0xbf597fc7U, 0xc6e00bf3U, 0xd5a79147U, 0x06ca6351U, 0x14292967U,
    0x27b70a85U, 0x2e1b2138U, 0x4d2c6dfcU, 0x53380d13U, 0x650a7354U, 0x766a0abbU, 0x81c2c92eU, 0x92722c85U,
    0xa2bfe8a1U, 0xa81a664bU, 0xc24b8b70U, 0xc76c51a3U, 0xd192e819U, 0xd6990624U, 0xf40e3585U, 0x106aa070U,
    0x19a4c116U, 0x1e376c08U, 0x2748774cU, 0x34b0bcb5U, 0x391c0cb3U, 0x4ed8aa4aU, 0x5b9cca4fU, 0x682e6ff3U,
    0x748f82eeU, 0x78a5636fU, 0x84c87814U, 0x8cc70208U, 0x90befffaU, 0xa4506cebU, 0xbef9a3f7U, 0xc67178f2U,
};

static uint32_t rotr(uint32_t x, uint32_t n) {
    return (x >> n) | (x << (32U - n));
}

static void sha_block(struct sha256_ctx *c, const uint8_t *p) {
    uint32_t w[64];
    for (unsigned i = 0; i < 16; i++)
        w[i] = ((uint32_t)p[4 * i] << 24) | ((uint32_t)p[4 * i + 1] << 16) |
               ((uint32_t)p[4 * i + 2] << 8) | p[4 * i + 3];
    for (unsigned i = 16; i < 64; i++) {
        uint32_t a = w[i - 15], b = w[i - 2];
        w[i] = w[i - 16] + (rotr(a, 7) ^ rotr(a, 18) ^ (a >> 3)) + w[i - 7] +
               (rotr(b, 17) ^ rotr(b, 19) ^ (b >> 10));
    }
    uint32_t a = c->h[0], b = c->h[1], d = c->h[3], e = c->h[4];
    uint32_t cc = c->h[2], f = c->h[5], g = c->h[6], h = c->h[7];
    for (unsigned i = 0; i < 64; i++) {
        uint32_t s1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
        uint32_t ch = (e & f) ^ (~e & g);
        uint32_t t1 = h + s1 + ch + SHA_K[i] + w[i];
        uint32_t s0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
        uint32_t maj = (a & b) ^ (a & cc) ^ (b & cc);
        uint32_t t2 = s0 + maj;
        h = g; g = f; f = e; e = d + t1; d = cc; cc = b; b = a; a = t1 + t2;
    }
    c->h[0] += a; c->h[1] += b; c->h[2] += cc; c->h[3] += d;
    c->h[4] += e; c->h[5] += f; c->h[6] += g; c->h[7] += h;
}

static void sha_init(struct sha256_ctx *c) {
    static const uint32_t initial[8] = {
        0x6a09e667U, 0xbb67ae85U, 0x3c6ef372U, 0xa54ff53aU,
        0x510e527fU, 0x9b05688cU, 0x1f83d9abU, 0x5be0cd19U,
    };
    memcpy(c->h, initial, sizeof(initial));
    c->total = 0;
    c->used = 0;
}

static void sha_update(struct sha256_ctx *c, const uint8_t *p, size_t n) {
    c->total += n;
    size_t at = 0;
    if (c->used) {
        size_t take = 64 - c->used;
        if (take > n)
            take = n;
        memcpy(c->block + c->used, p, take);
        c->used += take;
        at += take;
        if (c->used == 64) {
            sha_block(c, c->block);
            c->used = 0;
        }
    }
    while (at + 64 <= n) {
        sha_block(c, p + at);
        at += 64;
    }
    if (at < n) {
        memcpy(c->block, p + at, n - at);
        c->used = n - at;
    }
}

static void sha_hex(const uint8_t *data, size_t len, char out[65]) {
    struct sha256_ctx c;
    sha_init(&c);
    sha_update(&c, data, len);
    uint64_t bits = c.total * 8ULL;
    uint8_t one = 0x80;
    sha_update(&c, &one, 1);
    uint8_t zero[64] = {0};
    if (c.used > 56)
        sha_update(&c, zero, 64 - c.used);
    if (c.used < 56)
        sha_update(&c, zero, 56 - c.used);
    uint8_t length[8];
    for (unsigned i = 0; i < 8; i++)
        length[i] = (uint8_t)(bits >> (56 - 8 * i));
    sha_update(&c, length, sizeof(length));
    static const char hex[] = "0123456789abcdef";
    for (unsigned i = 0; i < 8; i++)
        for (unsigned j = 0; j < 4; j++) {
            uint8_t b = (uint8_t)(c.h[i] >> (24 - 8 * j));
            out[8 * i + 2 * j] = hex[b >> 4];
            out[8 * i + 2 * j + 1] = hex[b & 15];
        }
    out[64] = 0;
}

static void write_output(const char *path, const struct byte_buf *out) {
    FILE *f = fopen(path, "wb");
    if (!f)
        die("cannot write peer.bin");
    if (out->len && fwrite(out->data, 1, out->len, f) != out->len)
        die("short peer.bin write");
    if (fclose(f) != 0)
        die("cannot close peer.bin");
}

static void verify(const char *dir, struct qoi_corpus *corpus) {
    struct byte_buf out = {0};
    for (unsigned i = 0; i < QOI_IMAGE_COUNT; i++) {
        const struct qoi_case *c = &corpus->cases[i];
        qoi_desc desc = {c->width, c->height, 4, c->qoi[13]};
        int encoded_len = 0;
        void *encoded = qoi_encode(c->rgba, &desc, &encoded_len);
        if (!encoded || encoded_len != (int)c->qoi_len || memcmp(encoded, c->qoi, c->qoi_len) != 0)
            die("encoded QOI differs from corpus");
        qoi_desc decoded_desc = {0};
        void *decoded = qoi_decode(c->qoi, (int)c->qoi_len, &decoded_desc, 4);
        if (!decoded || decoded_desc.width != c->width || decoded_desc.height != c->height ||
            memcmp(decoded, c->rgba, c->rgba_len) != 0)
            die("decoded RGBA differs from corpus");
        if (c->source_channels == 3) {
            qoi_desc rgb_desc = {c->width, c->height, 3, c->qoi[13]};
            int rgb_qoi_len = 0;
            void *rgb_qoi = qoi_encode(c->raw, &rgb_desc, &rgb_qoi_len);
            if (!rgb_qoi || rgb_qoi_len <= 0)
                die("RGB8 QOI encode failed");
            qoi_desc rgb_dec = {0};
            void *rgb_pixels = qoi_decode(rgb_qoi, rgb_qoi_len, &rgb_dec, 3);
            if (!rgb_pixels || rgb_dec.width != c->width || rgb_dec.height != c->height ||
                memcmp(rgb_pixels, c->raw, c->raw_len) != 0)
                die("decoded RGB8 differs from corpus");
            qoi_desc rgba_dec = {0};
            void *rgba_pixels = qoi_decode(rgb_qoi, rgb_qoi_len, &rgba_dec, 4);
            if (!rgba_pixels || rgba_dec.width != c->width || rgba_dec.height != c->height ||
                memcmp(rgba_pixels, c->rgba, c->rgba_len) != 0)
                die("decoded RGB8->RGBA8 differs from corpus");
            free(rgb_qoi);
            free(rgb_pixels);
            free(rgba_pixels);
        }
        append_u32le(&out, c->qoi_len);
        append(&out, c->qoi, c->qoi_len);
        append_u32le(&out, c->rgba_len);
        append(&out, decoded, c->rgba_len);
        free(encoded);
        free(decoded);
    }
    struct qoi_negative *negative = qoi_load_negative(dir);
    for (unsigned i = 0; i < QOI_NEGATIVE_COUNT; i++) {
        qoi_desc desc = {0};
        void *pixels = qoi_decode(negative[i].bytes, (int)negative[i].len, &desc, 4);
        if (pixels)
            die("malformed QOI was accepted");
        push(&out, negative[i].class_id);
    }
    char path[1024];
    snprintf(path, sizeof(path), "%s/peer.bin", dir);
    write_output(path, &out);
    free(out.data);
    qoi_free_negative(negative);
}

static unsigned tier_from_name(const char *name) {
    if (strcmp(name, "ui") == 0) return QOI_UI;
    if (strcmp(name, "gradient") == 0) return QOI_GRADIENT;
    if (strcmp(name, "noisy") == 0) return QOI_NOISY;
    if (strcmp(name, "sprites") == 0) return QOI_SPRITES;
    die("unknown tier");
    return 0;
}

static void timed(const char *op, unsigned tier, const char *fifo, struct qoi_corpus *corpus) {
    struct qoi_case *selected[4];
    unsigned count = 0;
    size_t pass_units = 0;
    for (unsigned i = 0; i < QOI_IMAGE_COUNT; i++) {
        if (corpus->cases[i].tier == tier) {
            selected[count++] = &corpus->cases[i];
            pass_units += (size_t)corpus->cases[i].width * corpus->cases[i].height;
        }
    }
    unsigned passes = (tier == QOI_SPRITES) ? 64U : 4U;
    size_t units = pass_units * passes;
    bool is_encode = strcmp(op, "encode") == 0;
    uint8_t *slot_buf[4] = {0};
    size_t slot_len[4] = {0};

    perf_ctl(fifo, "enable\n");
    uint64_t begin = mono_ns();
    for (unsigned pass = 0; pass < passes; pass++) {
        for (unsigned i = 0; i < count; i++) {
            struct qoi_case *c = selected[i];
            if (is_encode) {
                qoi_desc desc = {c->width, c->height, 4, c->qoi[13]};
                int n = 0;
                void *encoded = qoi_encode(c->rgba, &desc, &n);
                if (!encoded)
                    die("timed encode failed");
                free(slot_buf[i]);
                slot_buf[i] = encoded;
                slot_len[i] = (size_t)n;
            } else {
                qoi_desc desc = {0};
                void *decoded = qoi_decode(c->qoi, (int)c->qoi_len, &desc, 4);
                if (!decoded)
                    die("timed decode failed");
                free(slot_buf[i]);
                slot_buf[i] = decoded;
                slot_len[i] = c->rgba_len;
            }
        }
    }
    uint64_t ns = mono_ns() - begin;
    perf_ctl(fifo, "disable\n");

    struct byte_buf out = {0};
    for (unsigned i = 0; i < count; i++) {
        append_u32le(&out, (uint32_t)slot_len[i]);
        append(&out, slot_buf[i], slot_len[i]);
        free(slot_buf[i]);
    }
    char digest[65];
    sha_hex(out.data, out.len, digest);
    printf("{\"op\":\"%s-%s\",\"units\":%zu,\"digest\":\"%s\",\"kernel_ns\":%llu}\n",
           op, tier == QOI_UI ? "ui" : tier == QOI_GRADIENT ? "gradient" : tier == QOI_NOISY ? "noisy" : "sprites",
           units, digest, (unsigned long long)ns);
    free(out.data);
}

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: peer DIR generate|verify|encode|decode [tier [fifo]]\n");
        return 2;
    }
    const char *dir = argv[1];
    const char *op = argv[2];
    if (strcmp(op, "generate") == 0) {
        qoi_generate_corpus(dir);
        return 0;
    }
    struct qoi_corpus corpus = qoi_load_corpus(dir);
    if (strcmp(op, "verify") == 0) {
        verify(dir, &corpus);
    } else if (strcmp(op, "encode") == 0 || strcmp(op, "decode") == 0) {
        if (argc < 4)
            die("timed operation needs a tier");
        const char *fifo = argc >= 5 && has_perf_ctl(argv[4]) ? argv[4] : NULL;
        timed(op, tier_from_name(argv[3]), fifo, &corpus);
    } else {
        die("unknown operation");
    }
    qoi_free_corpus(&corpus);
    return 0;
}
