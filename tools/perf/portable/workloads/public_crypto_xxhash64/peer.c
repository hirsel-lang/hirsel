#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include "xxhash.h"

/* ---------- SplitMix64 deterministic PRNG ---------- */

static uint64_t splitmix64(uint64_t *state) {
    uint64_t z = (*state += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}

static inline uint64_t rotl64(uint64_t x, unsigned r) {
    return (x << r) | (x >> (64u - r));
}

static inline uint32_t load_le32(const uint8_t *p) {
    uint32_t v;
    memcpy(&v, p, sizeof(v));
    return v;
}

static inline uint64_t load_le64(const uint8_t *p) {
    uint64_t v;
    memcpy(&v, p, sizeof(v));
    return v;
}

static inline void store_le32(uint8_t *p, uint32_t v) {
    memcpy(p, &v, sizeof(v));
}

static inline void store_le64(uint8_t *p, uint64_t v) {
    memcpy(p, &v, sizeof(v));
}

/* ---------- Minimal FIPS 180-4 SHA-256 (for oracle/digest reporting only) ---------- */

typedef struct {
    uint32_t h[8];
    uint64_t total_len;
    uint8_t buf[64];
    size_t buf_len;
} Sha256;

static const uint32_t SHA256_K[64] = {
    0x428a2f98u, 0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u, 0x3956c25bu, 0x59f111f1u, 0x923f82a4u, 0xab1c5ed5u,
    0xd807aa98u, 0x12835b01u, 0x243185beu, 0x550c7dc3u, 0x72be5d74u, 0x80deb1feu, 0x9bdc06a7u, 0xc19bf174u,
    0xe49b69c1u, 0xefbe4786u, 0x0fc19dc6u, 0x240ca1ccu, 0x2de92c6fu, 0x4a7484aau, 0x5cb0a9dcu, 0x76f988dau,
    0x983e5152u, 0xa831c66du, 0xb00327c8u, 0xbf597fc7u, 0xc6e00bf3u, 0xd5a79147u, 0x06ca6351u, 0x14292967u,
    0x27b70a85u, 0x2e1b2138u, 0x4d2c6dfcu, 0x53380d13u, 0x650a7354u, 0x766a0abbu, 0x81c2c92eu, 0x92722c85u,
    0xa2bfe8a1u, 0xa81a664bu, 0xc24b8b70u, 0xc76c51a3u, 0xd192e819u, 0xd6990624u, 0xf40e3585u, 0x106aa070u,
    0x19a4c116u, 0x1e376c08u, 0x2748774cu, 0x34b0bcb5u, 0x391c0cb3u, 0x4ed8aa4au, 0x5b9cca4fu, 0x682e6ff3u,
    0x748f82eeu, 0x78a5636fu, 0x84c87814u, 0x8cc70208u, 0x90befffau, 0xa4506cebu, 0xbef9a3f7u, 0xc67178f2u,
};

static inline uint32_t rotr32(uint32_t x, unsigned n) {
    return (x >> n) | (x << (32u - n));
}

static void sha256_compress(Sha256 *s, const uint8_t block[64]) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++) {
        w[i] = ((uint32_t)block[4 * i] << 24) | ((uint32_t)block[4 * i + 1] << 16) |
               ((uint32_t)block[4 * i + 2] << 8) | (uint32_t)block[4 * i + 3];
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = rotr32(w[i - 15], 7) ^ rotr32(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = rotr32(w[i - 2], 17) ^ rotr32(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = s->h[0], b = s->h[1], c = s->h[2], d = s->h[3];
    uint32_t e = s->h[4], f = s->h[5], g = s->h[6], h = s->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t S1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t temp1 = h + S1 + ch + SHA256_K[i] + w[i];
        uint32_t S0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t temp2 = S0 + maj;
        h = g; g = f; f = e; e = d + temp1;
        d = c; c = b; b = a; a = temp1 + temp2;
    }
    s->h[0] += a; s->h[1] += b; s->h[2] += c; s->h[3] += d;
    s->h[4] += e; s->h[5] += f; s->h[6] += g; s->h[7] += h;
}

static void sha256_init(Sha256 *s) {
    s->h[0] = 0x6a09e667u; s->h[1] = 0xbb67ae85u; s->h[2] = 0x3c6ef372u; s->h[3] = 0xa54ff53au;
    s->h[4] = 0x510e527fu; s->h[5] = 0x9b05688cu; s->h[6] = 0x1f83d9abu; s->h[7] = 0x5be0cd19u;
    s->total_len = 0;
    s->buf_len = 0;
}

static void sha256_update(Sha256 *s, const uint8_t *data, size_t len) {
    s->total_len += len;
    if (s->buf_len > 0) {
        size_t take = 64 - s->buf_len;
        if (take > len) take = len;
        memcpy(s->buf + s->buf_len, data, take);
        s->buf_len += take;
        data += take;
        len -= take;
        if (s->buf_len == 64) {
            sha256_compress(s, s->buf);
            s->buf_len = 0;
        }
    }
    while (len >= 64) {
        sha256_compress(s, data);
        data += 64;
        len -= 64;
    }
    if (len > 0) {
        memcpy(s->buf, data, len);
        s->buf_len = len;
    }
}

static void sha256_hex(const uint8_t *data, size_t len, char hex[65]) {
    Sha256 s;
    sha256_init(&s);
    sha256_update(&s, data, len);
    uint64_t bit_len = s.total_len * 8ULL;
    uint8_t pad = 0x80;
    sha256_update(&s, &pad, 1);
    uint8_t zero[64] = {0};
    if (s.buf_len > 56) {
        sha256_update(&s, zero, 64 - s.buf_len);
    }
    sha256_update(&s, zero, 56 - s.buf_len);
    uint8_t len_be[8];
    for (int i = 0; i < 8; i++) len_be[i] = (uint8_t)(bit_len >> (56 - 8 * i));
    sha256_update(&s, len_be, 8);
    static const char H[] = "0123456789abcdef";
    for (int i = 0; i < 8; i++) {
        for (int j = 0; j < 8; j++) {
            hex[i * 8 + j] = H[(s.h[i] >> (28 - 4 * j)) & 0xfu];
        }
    }
    hex[64] = '\0';
}

/* ---------- Perf FIFO window ---------- */

static void perf_ctl(const char *fifo_dir, const char *cmd) {
    if (!fifo_dir) return;
    char ctl_path[512], ack_path[512];
    snprintf(ctl_path, sizeof(ctl_path), "%s/perf.ctl", fifo_dir);
    snprintf(ack_path, sizeof(ack_path), "%s/perf.ack", fifo_dir);
    struct stat st;
    if (stat(ctl_path, &st) != 0) return;

    int fd = open(ctl_path, O_WRONLY);
    if (fd < 0) { perror("open perf.ctl"); exit(1); }
    size_t len = strlen(cmd);
    if (write(fd, cmd, len) != (ssize_t)len) { perror("write perf.ctl"); exit(1); }
    close(fd);

    int afd = open(ack_path, O_RDONLY);
    if (afd < 0) { perror("open perf.ack"); exit(1); }
    char ack[5];
    size_t got = 0;
    while (got < 5) {
        ssize_t n = read(afd, ack + got, 5 - got);
        if (n <= 0) { fprintf(stderr, "perf.ack closed\n"); exit(1); }
        got += (size_t)n;
    }
    close(afd);
    if (memcmp(ack, "ack\n\0", 5) != 0) {
        fprintf(stderr, "perf did not acknowledge\n");
        exit(1);
    }
}

static uint64_t mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) { perror("clock_gettime"); exit(1); }
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

/* ---------- Corpus types & I/O ---------- */

typedef struct {
    uint32_t off;
    uint32_t len;
    uint64_t seed;
} Entry;

typedef struct {
    uint8_t *raw;
    size_t raw_size;
    const uint8_t *payload;
    uint64_t payload_bytes;
    Entry *entries;
    uint64_t count;
} Corpus;

static void write_file_all(const char *path, const uint8_t *buf, size_t len) {
    FILE *f = fopen(path, "wb");
    if (!f) { perror(path); exit(1); }
    if (len > 0 && fwrite(buf, 1, len, f) != len) { perror("fwrite"); exit(1); }
    if (fclose(f) != 0) { perror("fclose"); exit(1); }
}

static Corpus load_corpus(const char *dir, const char *tier) {
    char path[512];
    snprintf(path, sizeof(path), "%s/%s.bin", dir, tier);
    FILE *f = fopen(path, "rb");
    if (!f) { perror(path); exit(1); }
    if (fseek(f, 0, SEEK_END) != 0) { perror("fseek"); exit(1); }
    long sz = ftell(f);
    if (sz < 16) { fprintf(stderr, "short corpus %s\n", path); exit(1); }
    rewind(f);
    uint8_t *raw = (uint8_t *)malloc((size_t)sz);
    if (!raw) { fprintf(stderr, "oom\n"); exit(1); }
    if (fread(raw, 1, (size_t)sz, f) != (size_t)sz) { perror("fread"); exit(1); }
    fclose(f);

    uint64_t count = load_le64(raw);
    uint64_t payload_bytes = load_le64(raw + 8);
    uint64_t header_end = 16ULL + count * 16ULL;
    if (header_end > (uint64_t)sz || (uint64_t)sz - header_end != payload_bytes) {
        fprintf(stderr, "corrupt corpus header %s\n", path);
        exit(1);
    }
    Entry *entries = (Entry *)malloc((size_t)count * sizeof(Entry));
    if (!entries) { fprintf(stderr, "oom\n"); exit(1); }
    for (uint64_t i = 0; i < count; i++) {
        const uint8_t *p = raw + 16ULL + i * 16ULL;
        entries[i].off = load_le32(p);
        entries[i].len = load_le32(p + 4);
        entries[i].seed = load_le64(p + 8);
    }
    Corpus c = {
        .raw = raw,
        .raw_size = (size_t)sz,
        .payload = raw + header_end,
        .payload_bytes = payload_bytes,
        .entries = entries,
        .count = count,
    };
    return c;
}

static void free_corpus(Corpus *c) {
    free(c->entries);
    free(c->raw);
}

static void fill_random(uint8_t *buf, size_t n, uint64_t *rng) {
    size_t i = 0;
    while (i + 8 <= n) {
        uint64_t v = splitmix64(rng);
        store_le64(buf + i, v);
        i += 8;
    }
    if (i < n) {
        uint64_t v = splitmix64(rng);
        while (i < n) {
            buf[i++] = (uint8_t)(v & 0xffu);
            v >>= 8;
        }
    }
}

static void write_tier(
    const char *dir,
    const char *tier,
    const Entry *entries,
    uint64_t count,
    uint64_t payload_bytes,
    uint64_t *rng
) {
    uint64_t header_end = 16ULL + count * 16ULL;
    size_t total = (size_t)(header_end + payload_bytes);
    uint8_t *buf = (uint8_t *)malloc(total);
    if (!buf) { fprintf(stderr, "oom\n"); exit(1); }
    store_le64(buf, count);
    store_le64(buf + 8, payload_bytes);
    for (uint64_t i = 0; i < count; i++) {
        uint8_t *p = buf + 16ULL + i * 16ULL;
        store_le32(p, entries[i].off);
        store_le32(p + 4, entries[i].len);
        store_le64(p + 8, entries[i].seed);
    }
    fill_random(buf + header_end, (size_t)payload_bytes, rng);
    char path[512];
    snprintf(path, sizeof(path), "%s/%s.bin", dir, tier);
    write_file_all(path, buf, total);
    free(buf);
}

static void generate(const char *dir) {
    uint64_t rng = 0x58584836ULL;

    /* Tier 1: 524,288 short storage keys (0..31 B) */
    {
        const uint64_t count = 524288;
        Entry *entries = (Entry *)malloc(count * sizeof(Entry));
        if (!entries) { fprintf(stderr, "oom\n"); exit(1); }
        uint64_t cur = 0;
        for (uint64_t i = 0; i < count; i++) {
            uint32_t len = (i < 32) ? (uint32_t)i : (uint32_t)(splitmix64(&rng) & 31ULL);
            uint64_t seed;
            if (i == 0) seed = 0ULL;
            else if (i == 1) seed = 1ULL;
            else if (i == 2) seed = ~0ULL;
            else if (i == 3) seed = 0x9e3779b185ebca87ULL;
            else seed = splitmix64(&rng);
            entries[i].off = (uint32_t)cur;
            entries[i].len = len;
            entries[i].seed = seed;
            cur += len;
        }
        write_tier(dir, "short", entries, count, cur, &rng);
        free(entries);
    }

    /* Tier 2: 131,072 medium records (32..512 B, all len % 32 remainders and unaligned offsets) */
    {
        const uint64_t count = 131072;
        Entry *entries = (Entry *)malloc(count * sizeof(Entry));
        if (!entries) { fprintf(stderr, "oom\n"); exit(1); }
        uint64_t cur = 0;
        for (uint64_t i = 0; i < count; i++) {
            uint32_t len;
            uint32_t pad = 0;
            if (i < 32) {
                len = 32u + (uint32_t)i;
            } else if (i < 64) {
                len = 32u + (uint32_t)(i - 32);
                pad = (uint32_t)(i & 7u);
            } else {
                len = 32u + (uint32_t)(splitmix64(&rng) % 481ULL);
            }
            cur += pad;
            entries[i].off = (uint32_t)cur;
            entries[i].len = len;
            entries[i].seed = splitmix64(&rng);
            cur += len;
        }
        write_tier(dir, "medium", entries, count, cur, &rng);
        free(entries);
    }

    /* Tier 3: 4,096 page-sized blocks (4 KiB..16 KiB) */
    {
        const uint64_t count = 4096;
        Entry *entries = (Entry *)malloc(count * sizeof(Entry));
        if (!entries) { fprintf(stderr, "oom\n"); exit(1); }
        uint64_t cur = 0;
        for (uint64_t i = 0; i < count; i++) {
            uint32_t len;
            uint32_t pad = 0;
            if (i < 1024) {
                len = 4096u;
                if (i < 8) pad = (uint32_t)i;
            } else if (i < 1056) {
                len = 4096u + (uint32_t)(i - 1024);
            } else if (i == count - 1) {
                len = 16384u;
            } else {
                len = 4096u + (uint32_t)(splitmix64(&rng) % 12289ULL);
            }
            cur += pad;
            entries[i].off = (uint32_t)cur;
            entries[i].len = len;
            entries[i].seed = splitmix64(&rng);
            cur += len;
        }
        write_tier(dir, "page", entries, count, cur, &rng);
        free(entries);
    }

    /* Tier 4: Bulk multi-megabyte buffers (256 KiB..16 MiB) */
    {
        static const uint32_t lens[14] = {
            262144u, 262151u, 524288u, 524319u,
            1048576u, 1048576u, 1048576u, 1048576u, 1048589u,
            2097152u, 4194304u, 8388608u, 16777216u, 16777216u,
        };
        const uint64_t count = 14;
        Entry entries[14];
        uint64_t cur = 0;
        for (uint64_t i = 0; i < count; i++) {
            uint32_t pad = (uint32_t)(i & 7u);
            cur += pad;
            entries[i].off = (uint32_t)cur;
            entries[i].len = lens[i];
            entries[i].seed = splitmix64(&rng);
            cur += lens[i];
        }
        write_tier(dir, "bulk", entries, count, cur, &rng);
    }
}

/* ---------- Peer TwoX parity wrappers ---------- */

static inline void peer_twox64(const uint8_t *data, size_t len, uint8_t out[8]) {
    store_le64(out, XXH64(data, len, 0));
}

static inline void peer_twox128(const uint8_t *data, size_t len, uint8_t out[16]) {
    store_le64(out, XXH64(data, len, 0));
    store_le64(out + 8, XXH64(data, len, 1));
}

static inline void peer_twox256(const uint8_t *data, size_t len, uint8_t out[32]) {
    store_le64(out, XXH64(data, len, 0));
    store_le64(out + 8, XXH64(data, len, 1));
    store_le64(out + 16, XXH64(data, len, 2));
    store_le64(out + 24, XXH64(data, len, 3));
}

/* ---------- Full-corpus oracle check ---------- */

static void check(const char *dir) {
    static const char *tiers[4] = {"short", "medium", "page", "bulk"};
    char summary_path[512];
    snprintf(summary_path, sizeof(summary_path), "%s/peer.summary", dir);
    FILE *sf = fopen(summary_path, "wb");
    if (!sf) { perror(summary_path); exit(1); }

    for (int t = 0; t < 4; t++) {
        Corpus c = load_corpus(dir, tiers[t]);
        size_t ans_size = (size_t)c.count * 64u;
        uint8_t *answers = (uint8_t *)malloc(ans_size);
        if (!answers) { fprintf(stderr, "oom\n"); exit(1); }

        uint64_t total_bytes = 0;
        uint64_t x_xxh = 0, x_t64 = 0;
        uint64_t x_t128_0 = 0, x_t128_1 = 0;
        uint64_t x_t256_0 = 0, x_t256_1 = 0, x_t256_2 = 0, x_t256_3 = 0;

        for (uint64_t i = 0; i < c.count; i++) {
            const uint8_t *ptr = c.payload + c.entries[i].off;
            size_t len = c.entries[i].len;
            total_bytes += len;
            uint8_t *dst = answers + i * 64u;

            uint64_t h = XXH64(ptr, len, c.entries[i].seed);
            store_le64(dst, h);
            peer_twox64(ptr, len, dst + 8);
            peer_twox128(ptr, len, dst + 16);
            peer_twox256(ptr, len, dst + 32);

            x_xxh ^= h;
            x_t64 ^= load_le64(dst + 8);
            x_t128_0 ^= load_le64(dst + 16);
            x_t128_1 ^= load_le64(dst + 24);
            x_t256_0 ^= load_le64(dst + 32);
            x_t256_1 ^= load_le64(dst + 40);
            x_t256_2 ^= load_le64(dst + 48);
            x_t256_3 ^= load_le64(dst + 56);
        }

        char ans_path[512];
        snprintf(ans_path, sizeof(ans_path), "%s/peer.%s.answers", dir, tiers[t]);
        write_file_all(ans_path, answers, ans_size);

        char sha[65];
        sha256_hex(answers, ans_size, sha);
        fprintf(
            sf,
            "%s\t%" PRIu64 "\t%" PRIu64 "\t%016" PRIx64 "\t%016" PRIx64
            "\t%016" PRIx64 "%016" PRIx64
            "\t%016" PRIx64 "%016" PRIx64 "%016" PRIx64 "%016" PRIx64
            "\t%s\n",
            tiers[t], c.count, total_bytes, x_xxh, x_t64,
            x_t128_0, x_t128_1,
            x_t256_0, x_t256_1, x_t256_2, x_t256_3,
            sha
        );

        free(answers);
        free_corpus(&c);
    }

    if (fclose(sf) != 0) { perror("fclose"); exit(1); }
}

/* ---------- Timed kernels ---------- */

static void digest_u64_pair(uint64_t a, uint64_t b, char hex[65]) {
    uint8_t buf[16];
    store_le64(buf, a);
    store_le64(buf + 8, b);
    sha256_hex(buf, sizeof(buf), hex);
}

static void digest_five_u64(uint64_t a, uint64_t b, uint64_t c, uint64_t d, uint64_t e, char hex[65]) {
    uint8_t buf[40];
    store_le64(buf, a);
    store_le64(buf + 8, b);
    store_le64(buf + 16, c);
    store_le64(buf + 24, d);
    store_le64(buf + 32, e);
    sha256_hex(buf, sizeof(buf), hex);
}

static void run_xxh64(
    const uint8_t *payload,
    const Entry *entries,
    uint64_t count,
    uint64_t passes,
    uint64_t *out_sum,
    uint64_t *out_rot
) {
    uint64_t sum = 0;
    uint64_t rot = 0;
    for (uint64_t pass = 0; pass < passes; pass++) {
        for (uint64_t i = 0; i < count; i++) {
            uint64_t h = XXH64(payload + entries[i].off, entries[i].len, entries[i].seed ^ pass);
            sum += h;
            rot = rotl64(rot, 7) ^ h;
        }
    }
    *out_sum = sum;
    *out_rot = rot;
}

static void run_twox128(
    const uint8_t *payload,
    const Entry *entries,
    uint64_t count,
    uint64_t passes,
    uint64_t *out_s0,
    uint64_t *out_s1,
    uint64_t *out_rot
) {
    uint64_t s0 = 0, s1 = 0, rot = 0;
    for (uint64_t pass = 0; pass < passes; pass++) {
        __asm__ volatile("" : "+r"(payload) :: "memory");
        for (uint64_t i = 0; i < count; i++) {
            uint8_t out[16];
            peer_twox128(payload + entries[i].off, entries[i].len, out);
            uint64_t w0 = load_le64(out);
            uint64_t w1 = load_le64(out + 8);
            s0 += w0;
            s1 += w1;
            rot = rotl64(rot, 7) ^ w0 ^ w1;
        }
    }
    *out_s0 = s0;
    *out_s1 = s1;
    *out_rot = rot;
}

static void run_twox256(
    const uint8_t *payload,
    const Entry *entries,
    uint64_t count,
    uint64_t passes,
    uint64_t *out_s0,
    uint64_t *out_s1,
    uint64_t *out_s2,
    uint64_t *out_s3,
    uint64_t *out_rot
) {
    uint64_t s0 = 0, s1 = 0, s2 = 0, s3 = 0, rot = 0;
    for (uint64_t pass = 0; pass < passes; pass++) {
        __asm__ volatile("" : "+r"(payload) :: "memory");
        for (uint64_t i = 0; i < count; i++) {
            uint8_t out[32];
            peer_twox256(payload + entries[i].off, entries[i].len, out);
            uint64_t w0 = load_le64(out);
            uint64_t w1 = load_le64(out + 8);
            uint64_t w2 = load_le64(out + 16);
            uint64_t w3 = load_le64(out + 24);
            s0 += w0;
            s1 += w1;
            s2 += w2;
            s3 += w3;
            rot = rotl64(rot, 7) ^ w0 ^ w1 ^ w2 ^ w3;
        }
    }
    *out_s0 = s0;
    *out_s1 = s1;
    *out_s2 = s2;
    *out_s3 = s3;
    *out_rot = rot;
}

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: peer <dir> <generate|check|op> [fifo_dir|profile]\n");
        return 1;
    }
    const char *dir = argv[1];
    const char *op = argv[2];
    if (strcmp(op, "generate") == 0) {
        generate(dir);
        return 0;
    }
    if (strcmp(op, "check") == 0) {
        check(dir);
        return 0;
    }

    const char *arg3 = (argc >= 4) ? argv[3] : NULL;
    int prof = (arg3 && strcmp(arg3, "profile") == 0);
    const char *fifo = (arg3 && !prof) ? arg3 : NULL;
    uint64_t mult = prof ? 4ULL : 1ULL;

    uint64_t units = 0;
    uint64_t elapsed = 0;
    char digest[65];

    if (strcmp(op, "xxh64-short") == 0) {
        Corpus c = load_corpus(dir, "short");
        uint64_t passes = 16ULL * mult;
        uint64_t sum = 0, rot = 0;
        perf_ctl(fifo, "enable\n");
        uint64_t begin = mono_ns();
        run_xxh64(c.payload, c.entries, c.count, passes, &sum, &rot);
        elapsed = mono_ns() - begin;
        perf_ctl(fifo, "disable\n");
        units = c.count * passes;
        digest_u64_pair(sum, rot, digest);
        free_corpus(&c);
    } else if (strcmp(op, "xxh64-medium") == 0) {
        Corpus c = load_corpus(dir, "medium");
        uint64_t passes = 16ULL * mult;
        uint64_t slice_bytes = 0;
        for (uint64_t i = 0; i < c.count; i++) slice_bytes += c.entries[i].len;
        uint64_t sum = 0, rot = 0;
        perf_ctl(fifo, "enable\n");
        uint64_t begin = mono_ns();
        run_xxh64(c.payload, c.entries, c.count, passes, &sum, &rot);
        elapsed = mono_ns() - begin;
        perf_ctl(fifo, "disable\n");
        units = slice_bytes * passes;
        digest_u64_pair(sum, rot, digest);
        free_corpus(&c);
    } else if (strcmp(op, "xxh64-page") == 0) {
        Corpus c = load_corpus(dir, "page");
        Entry *slices = (Entry *)malloc((size_t)c.count * sizeof(Entry));
        if (!slices) { fprintf(stderr, "oom\n"); exit(1); }
        for (uint64_t i = 0; i < c.count; i++) {
            slices[i].off = c.entries[i].off;
            slices[i].len = 4096u;
            slices[i].seed = c.entries[i].seed;
        }
        uint64_t passes = 32ULL * mult;
        uint64_t sum = 0, rot = 0;
        perf_ctl(fifo, "enable\n");
        uint64_t begin = mono_ns();
        run_xxh64(c.payload, slices, c.count, passes, &sum, &rot);
        elapsed = mono_ns() - begin;
        perf_ctl(fifo, "disable\n");
        units = c.count * 4096ULL * passes;
        digest_u64_pair(sum, rot, digest);
        free(slices);
        free_corpus(&c);
    } else if (strcmp(op, "xxh64-bulk") == 0) {
        Corpus c = load_corpus(dir, "bulk");
        Entry slices[16];
        const uint32_t chunk = 1048576u;
        for (uint64_t k = 0; k < 16; k++) {
            slices[k].off = c.entries[12].off + (uint32_t)(k * chunk);
            slices[k].len = chunk;
            slices[k].seed = c.entries[12].seed ^ k;
        }
        uint64_t passes = 32ULL * mult;
        uint64_t sum = 0, rot = 0;
        perf_ctl(fifo, "enable\n");
        uint64_t begin = mono_ns();
        run_xxh64(c.payload, slices, 16, passes, &sum, &rot);
        elapsed = mono_ns() - begin;
        perf_ctl(fifo, "disable\n");
        units = 16ULL * (uint64_t)chunk * passes;
        digest_u64_pair(sum, rot, digest);
        free_corpus(&c);
    } else if (strcmp(op, "twox128") == 0) {
        Corpus c = load_corpus(dir, "medium");
        uint64_t passes = 8ULL * mult;
        uint64_t slice_bytes = 0;
        for (uint64_t i = 0; i < c.count; i++) slice_bytes += c.entries[i].len;
        uint64_t s0 = 0, s1 = 0, rot = 0;
        perf_ctl(fifo, "enable\n");
        uint64_t begin = mono_ns();
        run_twox128(c.payload, c.entries, c.count, passes, &s0, &s1, &rot);
        elapsed = mono_ns() - begin;
        perf_ctl(fifo, "disable\n");
        units = slice_bytes * passes;
        digest_five_u64(s0, s1, 0, 0, rot, digest);
        free_corpus(&c);
    } else if (strcmp(op, "twox256") == 0) {
        Corpus c = load_corpus(dir, "medium");
        uint64_t passes = 8ULL * mult;
        uint64_t slice_bytes = 0;
        for (uint64_t i = 0; i < c.count; i++) slice_bytes += c.entries[i].len;
        uint64_t s0 = 0, s1 = 0, s2 = 0, s3 = 0, rot = 0;
        perf_ctl(fifo, "enable\n");
        uint64_t begin = mono_ns();
        run_twox256(c.payload, c.entries, c.count, passes, &s0, &s1, &s2, &s3, &rot);
        elapsed = mono_ns() - begin;
        perf_ctl(fifo, "disable\n");
        units = slice_bytes * passes;
        digest_five_u64(s0, s1, s2, s3, rot, digest);
        free_corpus(&c);
    } else {
        fprintf(stderr, "unknown op %s\n", op);
        return 1;
    }

    printf("{\"op\":\"%s\",\"units\":%" PRIu64 ",\"digest\":\"%s\",\"kernel_ns\":%" PRIu64 "}\n",
           op, units, digest, elapsed);
    return 0;
}
