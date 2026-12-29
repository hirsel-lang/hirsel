#define _POSIX_C_SOURCE 200809L

#include "corpus.h"
#include "qrcodegen.h"

#include <fcntl.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

/* ---- Minimal FIPS 180-4 SHA-256 ---- */

struct sha256_ctx {
    uint32_t h[8];
    uint64_t total;
    uint8_t buf[64];
    size_t used;
};

static const uint32_t SHA256_K[64] = {
    0x428a2f98U, 0x71374491U, 0xb5c0fbcfU, 0xe9b5dba5U, 0x3956c25bU, 0x59f111f1U, 0x923f82a4U, 0xab1c5ed5U,
    0xd807aa98U, 0x12835b01U, 0x243185beU, 0x550c7dc3U, 0x72be5d74U, 0x80deb1feU, 0x9bdc06a7U, 0xc19bf174U,
    0xe49b69c1U, 0xefbe4786U, 0x0fc19dc6U, 0x240ca1ccU, 0x2de92c6fU, 0x4a7484aaU, 0x5cb0a9dcU, 0x76f988daU,
    0x983e5152U, 0xa831c66dU, 0xb00327c8U, 0xbf597fc7U, 0xc6e00bf3U, 0xd5a79147U, 0x06ca6351U, 0x14292967U,
    0x27b70a85U, 0x2e1b2138U, 0x4d2c6dfcU, 0x53380d13U, 0x650a7354U, 0x766a0abbU, 0x81c2c92eU, 0x92722c85U,
    0xa2bfe8a1U, 0xa81a664bU, 0xc24b8b70U, 0xc76c51a3U, 0xd192e819U, 0xd6990624U, 0xf40e3585U, 0x106aa070U,
    0x19a4c116U, 0x1e376c08U, 0x2748774cU, 0x34b0bcb5U, 0x391c0cb3U, 0x4ed8aa4aU, 0x5b9cca4fU, 0x682e6ff3U,
    0x748f82eeU, 0x78a5636fU, 0x84c87814U, 0x8cc70208U, 0x90befffaU, 0xa4506cebU, 0xbef9a3f7U, 0xc67178f2U,
};

static uint32_t rotr32(uint32_t x, uint32_t n) {
    return (x >> n) | (x << (32U - n));
}

static void sha256_block(struct sha256_ctx *c, const uint8_t b[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = ((uint32_t)b[i * 4] << 24) | ((uint32_t)b[i * 4 + 1] << 16) |
               ((uint32_t)b[i * 4 + 2] << 8) | (uint32_t)b[i * 4 + 3];
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = c->h[0], b0 = c->h[1], c0 = c->h[2], d = c->h[3];
    uint32_t e = c->h[4], f = c->h[5], g = c->h[6], h = c->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t s1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + s1 + ch + SHA256_K[i] + w[i];
        uint32_t s0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b0) ^ (a & c0) ^ (b0 & c0);
        uint32_t t2 = s0 + maj;
        h = g; g = f; f = e; e = d + t1;
        d = c0; c0 = b0; b0 = a; a = t1 + t2;
    }
    c->h[0] += a; c->h[1] += b0; c->h[2] += c0; c->h[3] += d;
    c->h[4] += e; c->h[5] += f; c->h[6] += g; c->h[7] += h;
}

static void sha256_init(struct sha256_ctx *c) {
    c->h[0] = 0x6a09e667U; c->h[1] = 0xbb67ae85U; c->h[2] = 0x3c6ef372U; c->h[3] = 0xa54ff53aU;
    c->h[4] = 0x510e527fU; c->h[5] = 0x9b05688cU; c->h[6] = 0x1f83d9abU; c->h[7] = 0x5be0cd19U;
    c->total = 0;
    c->used = 0;
}

static void sha256_update(struct sha256_ctx *c, const uint8_t *data, size_t len) {
    c->total += len;
    size_t i = 0;
    if (c->used > 0) {
        size_t take = 64 - c->used;
        if (take > len)
            take = len;
        memcpy(c->buf + c->used, data, take);
        c->used += take;
        i += take;
        if (c->used == 64) {
            sha256_block(c, c->buf);
            c->used = 0;
        }
    }
    while (i + 64 <= len) {
        sha256_block(c, data + i);
        i += 64;
    }
    if (i < len) {
        memcpy(c->buf, data + i, len - i);
        c->used = len - i;
    }
}

static void sha256_hex(const uint8_t *data, size_t len, char out[65]) {
    struct sha256_ctx c;
    sha256_init(&c);
    sha256_update(&c, data, len);
    uint64_t bits = c.total * 8ULL;
    uint8_t pad = 0x80U;
    sha256_update(&c, &pad, 1);
    uint8_t zero[64] = {0};
    if (c.used > 56)
        sha256_update(&c, zero, 64 - c.used);
    if (c.used < 56)
        sha256_update(&c, zero, 56 - c.used);
    uint8_t len_be[8];
    for (int i = 0; i < 8; i++)
        len_be[i] = (uint8_t)((bits >> (56 - i * 8)) & 0xFFU);
    sha256_update(&c, len_be, 8);
    static const char HEX[] = "0123456789abcdef";
    for (int i = 0; i < 8; i++) {
        for (int j = 0; j < 4; j++) {
            uint8_t byte = (uint8_t)((c.h[i] >> (24 - j * 8)) & 0xFFU);
            out[i * 8 + j * 2] = HEX[byte >> 4];
            out[i * 8 + j * 2 + 1] = HEX[byte & 0x0FU];
        }
    }
    out[64] = '\0';
}

/* ---- Growable byte buffer ---- */

struct byte_buf {
    uint8_t *data;
    size_t len;
    size_t cap;
};

static void buf_reserve(struct byte_buf *b, size_t extra) {
    if (b->len + extra <= b->cap)
        return;
    size_t ncap = b->cap ? b->cap * 2 : 65536;
    while (ncap < b->len + extra)
        ncap *= 2;
    uint8_t *nd = (uint8_t *)realloc(b->data, ncap);
    if (!nd) {
        fprintf(stderr, "oom in byte_buf\n");
        exit(1);
    }
    b->data = nd;
    b->cap = ncap;
}

static void buf_push(struct byte_buf *b, uint8_t v) {
    buf_reserve(b, 1);
    b->data[b->len++] = v;
}

/* ---- perf FIFO windowing & monotonic clock ---- */

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) {
        perror("clock_gettime");
        exit(1);
    }
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

static bool has_perf_ctl(const char *fifo_dir) {
    if (!fifo_dir || !fifo_dir[0])
        return false;
    char path[1024];
    struct stat st;
    snprintf(path, sizeof(path), "%s/perf.ctl", fifo_dir);
    return stat(path, &st) == 0;
}

static void perf_ctl(const char *fifo_dir, const char *cmd) {
    if (!fifo_dir)
        return;
    char ctl_path[1024], ack_path[1024];
    snprintf(ctl_path, sizeof(ctl_path), "%s/perf.ctl", fifo_dir);
    snprintf(ack_path, sizeof(ack_path), "%s/perf.ack", fifo_dir);

    int fd = open(ctl_path, O_WRONLY);
    if (fd < 0) {
        perror("open perf.ctl");
        exit(1);
    }
    size_t clen = strlen(cmd);
    size_t written = 0;
    while (written < clen) {
        ssize_t n = write(fd, cmd + written, clen - written);
        if (n <= 0) {
            perror("write perf.ctl");
            exit(1);
        }
        written += (size_t)n;
    }
    close(fd);

    int afd = open(ack_path, O_RDONLY);
    if (afd < 0) {
        perror("open perf.ack");
        exit(1);
    }
    char ack[5];
    size_t got = 0;
    while (got < 5) {
        ssize_t n = read(afd, ack + got, 5 - got);
        if (n <= 0) {
            fprintf(stderr, "perf.ack closed\n");
            exit(1);
        }
        got += (size_t)n;
    }
    close(afd);
    if (memcmp(ack, "ack\n\0", 5) != 0) {
        fprintf(stderr, "perf did not acknowledge\n");
        exit(1);
    }
}

/* ---- Canonical QR record encoding ---- */

static void decode_format_bits(const uint8_t qrcode[], uint8_t *out_level, uint8_t *out_mask) {
    uint32_t seen = 0;
    for (int i = 0; i < 15; i++) {
        int x, y;
        if (i < 6) {
            x = 8; y = i;
        } else if (i < 8) {
            x = 8; y = i + 1;
        } else if (i == 8) {
            x = 7; y = 8;
        } else {
            x = 14 - i; y = 8;
        }
        if (qrcodegen_getModule(qrcode, x, y))
            seen |= (1U << i);
    }
    uint32_t unmasked = seen ^ 0x5412U;
    uint32_t data = unmasked >> 10;
    uint32_t ecc_code = (data >> 3) & 3U;
    static const uint8_t ECC_FROM_CODE[4] = {1, 0, 3, 2}; /* 0->M(1), 1->L(0), 2->H(3), 3->Q(2) */
    *out_level = ECC_FROM_CODE[ecc_code];
    *out_mask = (uint8_t)(data & 7U);
}

static void append_qr_record(struct byte_buf *out, const uint8_t qrcode[]) {
    int side = qrcodegen_getSize(qrcode);
    uint8_t version = (uint8_t)((side - 17) / 4);
    uint8_t level = 0, mask = 0;
    decode_format_bits(qrcode, &level, &mask);

    size_t bits = (size_t)side * (size_t)side;
    size_t packed_bytes = (bits + 7U) / 8U;
    buf_reserve(out, 4 + packed_bytes);
    out->data[out->len++] = version;
    out->data[out->len++] = level;
    out->data[out->len++] = mask;
    out->data[out->len++] = (uint8_t)side;

    uint8_t *dst = out->data + out->len;
    memset(dst, 0, packed_bytes);
    size_t idx = 0;
    for (int y = 0; y < side; y++) {
        for (int x = 0; x < side; x++, idx++) {
            if (qrcodegen_getModule(qrcode, x, y))
                dst[idx >> 3] |= (uint8_t)(1U << (idx & 7U));
        }
    }
    out->len += packed_bytes;
}

static bool encode_one(const struct qr_case *rec, const uint8_t *payload, enum qrcodegen_Mask mask,
                       uint8_t temp_buf[qrcodegen_BUFFER_LEN_MAX],
                       uint8_t qr_out[qrcodegen_BUFFER_LEN_MAX]) {
    if (rec->api == QR_API_TEXT) {
        return qrcodegen_encodeText((const char *)payload, temp_buf, qr_out,
                                    (enum qrcodegen_Ecc)rec->level,
                                    (int)rec->min_version, (int)rec->max_version,
                                    mask, rec->raise_level != 0);
    }
    if (rec->len > 0)
        memcpy(temp_buf, payload, rec->len);
    return qrcodegen_encodeBinary(temp_buf, rec->len, qr_out,
                                  (enum qrcodegen_Ecc)rec->level,
                                  (int)rec->min_version, (int)rec->max_version,
                                  mask, rec->raise_level != 0);
}

static uint8_t run_negative_case(const struct qr_case *rec, const uint8_t *payload,
                                 uint8_t temp_buf[qrcodegen_BUFFER_LEN_MAX],
                                 uint8_t qr_out[qrcodegen_BUFFER_LEN_MAX]) {
    if (rec->min_version < 1 || rec->min_version > rec->max_version || rec->max_version > 40)
        return QR_ERR_BAD_VERSIONS;
    enum qrcodegen_Mask mask;
    if (rec->fixed_mask == 255) {
        mask = qrcodegen_Mask_AUTO;
    } else if (rec->fixed_mask > 7) {
        return QR_ERR_BAD_MASK;
    } else {
        mask = (enum qrcodegen_Mask)rec->fixed_mask;
    }
    if (rec->len > 7089 || (rec->api == QR_API_BINARY && rec->len > qrcodegen_BUFFER_LEN_MAX))
        return QR_ERR_TOO_LONG;
    bool ok = encode_one(rec, payload, mask, temp_buf, qr_out);
    if (ok) {
        fprintf(stderr, "negative case unexpectedly succeeded\n");
        exit(1);
    }
    return QR_ERR_TOO_LONG;
}

static void run_multiseg_verify(struct byte_buf *out) {
    static const char *PART_BYTE = "https://example.org/join?code=";
    static const char *PART_NUM = "31415926535897932384626433832795";
    uint8_t buf0[64], buf1[64];
    uint8_t tmp[qrcodegen_BUFFER_LEN_MAX];
    uint8_t qr[qrcodegen_BUFFER_LEN_MAX];
    struct qrcodegen_Segment segs[2];
    segs[0] = qrcodegen_makeBytes((const uint8_t *)PART_BYTE, strlen(PART_BYTE), buf0);
    segs[1] = qrcodegen_makeNumeric(PART_NUM, buf1);
    bool ok = qrcodegen_encodeSegmentsAdvanced(segs, 2, qrcodegen_Ecc_MEDIUM,
                                               1, 40, qrcodegen_Mask_AUTO, true, tmp, qr);
    if (!ok) {
        fprintf(stderr, "qrcodegen_encodeSegmentsAdvanced failed\n");
        exit(1);
    }
    append_qr_record(out, qr);
}

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: peer <dir> <generate|verify|small|medium|large|fixed> [fifo_dir]\n");
        return 2;
    }
    const char *dir = argv[1];
    const char *op = argv[2];
    const char *fifo = (argc >= 4 && has_perf_ctl(argv[3])) ? argv[3] : NULL;

    if (strcmp(op, "generate") == 0) {
        qr_generate_corpus(dir);
        return 0;
    }

    struct qr_corpus corpus = qr_load_corpus(dir);
    struct byte_buf out = {0};
    uint64_t ns = 0;
    size_t units = 0;

    if (strcmp(op, "verify") == 0) {
        uint8_t temp_buf[qrcodegen_BUFFER_LEN_MAX];
        uint8_t qr_out[qrcodegen_BUFFER_LEN_MAX];

        /* 1. All 4,096 auto-mask encodes */
        for (size_t i = 0; i < corpus.count; i++) {
            const struct qr_case *rec = &corpus.cases[i];
            if (!encode_one(rec, corpus.payloads + rec->offset, qrcodegen_Mask_AUTO, temp_buf, qr_out)) {
                fprintf(stderr, "auto verify encode failed at %zu\n", i);
                return 1;
            }
            append_qr_record(&out, qr_out);
        }
        /* 2. All 4,096 fixed-mask encodes */
        for (size_t i = 0; i < corpus.count; i++) {
            const struct qr_case *rec = &corpus.cases[i];
            if (!encode_one(rec, corpus.payloads + rec->offset, (enum qrcodegen_Mask)rec->fixed_mask,
                            temp_buf, qr_out)) {
                fprintf(stderr, "fixed verify encode failed at %zu\n", i);
                return 1;
            }
            append_qr_record(&out, qr_out);
        }
        /* 3. All 64 negative cases */
        struct qr_corpus neg = qr_load_negative(dir);
        for (size_t i = 0; i < neg.count; i++) {
            const struct qr_case *rec = &neg.cases[i];
            uint8_t err = run_negative_case(rec, neg.payloads + rec->offset, temp_buf, qr_out);
            buf_push(&out, err);
        }
        qr_free_corpus(&neg);
        /* 4. Multi-segment encodeSegmentsAdvanced check */
        run_multiseg_verify(&out);

        char out_path[1024];
        snprintf(out_path, sizeof(out_path), "%s/peer.bin", dir);
        FILE *f = fopen(out_path, "wb");
        if (!f) {
            perror("fopen peer.bin");
            return 1;
        }
        if (out.len > 0 && fwrite(out.data, 1, out.len, f) != out.len) {
            perror("fwrite peer.bin");
            return 1;
        }
        fclose(f);
        units = out.len;
    } else {
        size_t from = 0, count = 0;
        bool fixed = false;
        if (strcmp(op, "small") == 0) {
            from = 0;
            count = corpus.n_small;
        } else if (strcmp(op, "medium") == 0) {
            from = corpus.n_small;
            count = corpus.n_medium;
        } else if (strcmp(op, "large") == 0) {
            from = corpus.n_small + corpus.n_medium;
            count = corpus.n_large;
        } else if (strcmp(op, "fixed") == 0) {
            from = 0;
            count = corpus.count;
            fixed = true;
        } else {
            fprintf(stderr, "unknown op: %s\n", op);
            return 2;
        }

        uint8_t temp_buf[qrcodegen_BUFFER_LEN_MAX];
        size_t total_qr_bytes = count * (size_t)qrcodegen_BUFFER_LEN_MAX;
        uint8_t *out_qrs = (uint8_t *)calloc(count, (size_t)qrcodegen_BUFFER_LEN_MAX);
        if (!out_qrs) {
            fprintf(stderr, "oom allocating %zu scratch bytes\n", total_qr_bytes);
            return 1;
        }
        memset(temp_buf, 0, sizeof(temp_buf));

        perf_ctl(fifo, "enable\n");
        uint64_t begin = mono_ns();
        for (size_t i = 0; i < count; i++) {
            const struct qr_case *rec = &corpus.cases[from + i];
            enum qrcodegen_Mask mask = fixed ? (enum qrcodegen_Mask)rec->fixed_mask : qrcodegen_Mask_AUTO;
            uint8_t *dst = out_qrs + i * (size_t)qrcodegen_BUFFER_LEN_MAX;
            if (!encode_one(rec, corpus.payloads + rec->offset, mask, temp_buf, dst)) {
                fprintf(stderr, "timed encode failed at %zu\n", from + i);
                return 1;
            }
        }
        ns = mono_ns() - begin;
        perf_ctl(fifo, "disable\n");

        for (size_t i = 0; i < count; i++) {
            append_qr_record(&out, out_qrs + i * (size_t)qrcodegen_BUFFER_LEN_MAX);
        }
        free(out_qrs);
        units = count;
    }

    char digest[65];
    sha256_hex(out.data, out.len, digest);
    printf("{\"op\":\"%s\",\"units\":%zu,\"digest\":\"%s\",\"kernel_ns\":%llu}\n",
           op, units, digest, (unsigned long long)ns);

    free(out.data);
    qr_free_corpus(&corpus);
    return 0;
}
