#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static const uint64_t CORPUS_LEN = 4096ULL;
static const uint64_t SEED = 0x517cc1b727220a95ULL;

typedef struct {
    uint8_t *data;
    size_t len;
} Buf;

typedef struct {
    bool valid;
    uint64_t records;
    uint64_t payload;
    uint64_t mix;
    uint64_t at;
} ScanOutcome;

typedef struct {
    uint64_t buffers;
    uint64_t valid;
    uint64_t truncated;
    uint64_t records;
    uint64_t digest;
} ScanSummary;

static inline uint64_t rotl64(uint64_t x, unsigned n) {
    return (x << n) | (x >> (64u - n));
}

static inline uint64_t next_word(uint64_t x) {
    return x * 6364136223846793005ULL + 1442695040888963407ULL;
}

static inline ScanOutcome scan_buffer(const uint8_t *buf, size_t end) {
    size_t pos = 0;
    uint64_t records = 0;
    uint64_t payload = 0;
    uint64_t mix = 0x9e3779b97f4a7c15ULL;
    while (pos < end) {
        uint8_t b0 = buf[pos++];
        uint64_t len;
        if (b0 < 128u) {
            len = (uint64_t)b0;
        } else {
            if (pos >= end) {
                ScanOutcome out = {false, records, 0, 0, (uint64_t)(pos - 1)};
                return out;
            }
            uint8_t b1 = buf[pos++];
            len = (((uint64_t)(b0 & 127u)) << 8) | (uint64_t)b1;
        }
        if (len > (uint64_t)(end - pos)) {
            ScanOutcome out = {false, records, 0, 0, (uint64_t)pos};
            return out;
        }
        uint64_t edge = 0;
        if (len > 0) {
            edge = (uint64_t)buf[pos] | (((uint64_t)buf[pos + (size_t)len - 1]) << 8);
        }
        mix = rotl64(mix, 5u) + ((len << 16) ^ edge ^ (uint64_t)pos);
        pos += (size_t)len;
        payload += len;
        records += 1;
    }
    ScanOutcome out = {true, records, payload, mix, 0};
    return out;
}

static uint64_t fill_valid_buffer(uint8_t *buf, size_t size, uint64_t state, bool allow_two_byte) {
    size_t pos = 0;
    uint64_t rec = 0;
    while (pos < size) {
        state = next_word(state);
        size_t rem = size - pos;
        bool use_two = allow_two_byte && rem >= 3 && ((rec & 7ULL) == 3ULL);
        size_t hdr_len = use_two ? 2 : 1;
        size_t avail = rem - hdr_len;
        size_t cap = size <= 16 ? 5 : 10;
        size_t n;
        if (avail <= 3) {
            n = avail;
        } else {
            size_t bound = avail < cap ? avail : cap;
            n = (size_t)((state >> 32) % ((uint64_t)bound + 1ULL));
        }
        if (use_two) {
            buf[pos] = 0x80u;
            buf[pos + 1] = (uint8_t)n;
        } else {
            buf[pos] = (uint8_t)n;
        }
        for (size_t j = 0; j < n; ++j) {
            buf[pos + hdr_len + j] =
                (uint8_t)(((state >> 8) ^ ((uint64_t)pos * 31ULL + (uint64_t)j * 17ULL + 3ULL)) & 255ULL);
        }
        pos += hdr_len + n;
        rec += 1;
    }
    return state;
}

static uint64_t fill_truncated_16(uint8_t *buf, uint64_t kind, uint64_t state) {
    state = next_word(state);
    uint64_t variant = kind & 3ULL;
    if (variant == 0) {
        buf[0] = (uint8_t)(16ULL + ((state >> 16) & 31ULL));
        for (size_t j = 1; j < 16; ++j) {
            buf[j] = (uint8_t)(((state >> 8) + (uint64_t)j * 13ULL) & 255ULL);
        }
        return state;
    }
    if (variant == 1) {
        size_t n0 = (size_t)(1ULL + ((state >> 24) & 3ULL));
        size_t p = 0;
        buf[p++] = (uint8_t)n0;
        for (size_t j = 0; j < n0; ++j) {
            buf[p++] = (uint8_t)(((state >> 4) + (uint64_t)j * 7ULL) & 255ULL);
        }
        uint64_t rem = 16ULL - (uint64_t)p;
        buf[p++] = (uint8_t)(rem + ((state >> 32) & 15ULL));
        while (p < 16) {
            buf[p] = (uint8_t)(((state >> 12) ^ ((uint64_t)p * 29ULL)) & 255ULL);
            p++;
        }
        return state;
    }
    if (variant == 2) {
        size_t n0 = (size_t)(1ULL + ((state >> 20) & 3ULL));
        size_t n1 = (size_t)(1ULL + ((state >> 28) & 3ULL));
        size_t p = 0;
        buf[p++] = (uint8_t)n0;
        for (size_t j = 0; j < n0; ++j) {
            buf[p++] = (uint8_t)(((state >> 6) + (uint64_t)j * 11ULL) & 255ULL);
        }
        buf[p++] = (uint8_t)n1;
        for (size_t j = 0; j < n1; ++j) {
            buf[p++] = (uint8_t)(((state >> 14) + (uint64_t)j * 19ULL) & 255ULL);
        }
        uint64_t rem = 16ULL - (uint64_t)p;
        buf[p++] = (uint8_t)(rem + ((state >> 36) & 15ULL));
        while (p < 16) {
            buf[p] = (uint8_t)(((state >> 18) ^ ((uint64_t)p * 37ULL)) & 255ULL);
            p++;
        }
        return state;
    }
    state = fill_valid_buffer(buf, 15, state, false);
    buf[15] = (uint8_t)(0x80ULL | ((state >> 40) & 0x3fULL));
    return state;
}

static bool build_corpus(const char *mode, size_t count, Buf **out_bufs, uint8_t **out_arena) {
    Buf *bufs = (Buf *)malloc(count * sizeof(Buf));
    uint8_t *arena = (uint8_t *)malloc(count * 64u);
    if (!bufs || !arena) {
        free(bufs);
        free(arena);
        return false;
    }
    uint64_t state = SEED;
    size_t offset = 0;
    if (strcmp(mode, "valid-16") == 0) {
        for (size_t i = 0; i < count; ++i) {
            uint8_t *p = arena + offset;
            offset += 16;
            state = fill_valid_buffer(p, 16, state, false);
            bufs[i].data = p;
            bufs[i].len = 16;
        }
    } else if (strcmp(mode, "valid-64") == 0) {
        state ^= 0xa0761d6478bd642fULL;
        for (size_t i = 0; i < count; ++i) {
            uint8_t *p = arena + offset;
            offset += 64;
            state = fill_valid_buffer(p, 64, state, true);
            bufs[i].data = p;
            bufs[i].len = 64;
        }
    } else if (strcmp(mode, "truncated-16") == 0) {
        state ^= 0xe7037ed1a0b428dbULL;
        for (size_t i = 0; i < count; ++i) {
            uint8_t *p = arena + offset;
            offset += 16;
            state = fill_truncated_16(p, (uint64_t)i, state);
            bufs[i].data = p;
            bufs[i].len = 16;
        }
    } else if (strcmp(mode, "mixed") == 0) {
        state ^= 0x8ebc6af09c88c6e3ULL;
        for (size_t i = 0; i < count; ++i) {
            size_t slot = i % 3;
            uint8_t *p = arena + offset;
            if (slot == 0) {
                offset += 16;
                state = fill_valid_buffer(p, 16, state, false);
                bufs[i].data = p;
                bufs[i].len = 16;
            } else if (slot == 1) {
                offset += 64;
                state = fill_valid_buffer(p, 64, state, true);
                bufs[i].data = p;
                bufs[i].len = 64;
            } else {
                offset += 16;
                state = fill_truncated_16(p, (uint64_t)(i / 3), state);
                bufs[i].data = p;
                bufs[i].len = 16;
            }
        }
    } else {
        free(bufs);
        free(arena);
        return false;
    }
    *out_bufs = bufs;
    *out_arena = arena;
    return true;
}

static ScanSummary run_scan(const Buf *corpus, size_t count, uint64_t passes) {
    uint64_t valid = 0;
    uint64_t truncated = 0;
    uint64_t records = 0;
    uint64_t digest = 0;
    for (uint64_t pass = 0; pass < passes; ++pass) {
        for (size_t i = 0; i < count; ++i) {
            ScanOutcome r = scan_buffer(corpus[i].data, corpus[i].len);
            if (r.valid) {
                valid += 1;
                records += r.records;
                digest = rotl64(digest, 7u) + (r.mix ^ r.payload ^ (r.records << 32));
            } else {
                truncated += 1;
                records += r.records;
                digest = rotl64(digest, 11u) + (0x55aa000000000000ULL ^ (r.at << 16) ^ r.records);
            }
        }
    }
    ScanSummary out = {(uint64_t)count * passes, valid, truncated, records, digest};
    return out;
}

static uint64_t mono_ns(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t) != 0) {
        abort();
    }
    return (uint64_t)t.tv_sec * 1000000000ULL + (uint64_t)t.tv_nsec;
}

static void perf_toggle(int argc, char **argv, int at, const char *command) {
    if (argc != at + 2) {
        return;
    }
    if (access(argv[at], F_OK) != 0) {
        return;
    }
    int out = open(argv[at], O_WRONLY);
    int in = open(argv[at + 1], O_RDONLY);
    ssize_t size = (ssize_t)strlen(command);
    char got[5] = {0};
    if (out < 0 || in < 0 || write(out, command, (size_t)size) != size) {
        abort();
    }
    for (ssize_t n = 0; n < 5;) {
        ssize_t more = read(in, got + n, (size_t)(5 - n));
        if (more <= 0) {
            abort();
        }
        n += more;
    }
    if (memcmp(got, "ack\n", 5) != 0) {
        abort();
    }
    close(out);
    close(in);
}

int main(int argc, char **argv) {
    const char *mode = argc > 1 ? argv[1] : "";
    if (strcmp(mode, "check") == 0) {
        const char *modes[4] = {"valid-16", "valid-64", "truncated-16", "mixed"};
        for (int i = 0; i < 4; ++i) {
            Buf *corpus = NULL;
            uint8_t *arena = NULL;
            if (!build_corpus(modes[i], 256, &corpus, &arena)) {
                return 2;
            }
            ScanSummary s = run_scan(corpus, 256, 4ULL);
            printf("%s %" PRIu64 " %" PRIu64 " %" PRIu64 " %" PRIu64 " %016" PRIx64 "\n",
                   modes[i], s.buffers, s.valid, s.truncated, s.records, s.digest);
            free(corpus);
            free(arena);
        }
        return 0;
    }
    if (argc < 3) {
        return 2;
    }
    uint64_t passes = strtoull(argv[2], NULL, 10);
    if (passes == 0) {
        return 2;
    }
    Buf *corpus = NULL;
    uint8_t *arena = NULL;
    if (!build_corpus(mode, (size_t)CORPUS_LEN, &corpus, &arena)) {
        return 2;
    }
    perf_toggle(argc, argv, 3, "enable\n");
    uint64_t start = mono_ns();
    ScanSummary s = run_scan(corpus, (size_t)CORPUS_LEN, passes);
    uint64_t ns = mono_ns() - start;
    perf_toggle(argc, argv, 3, "disable\n");
    printf("{\"mode\":\"%s\",\"buffers\":%" PRIu64 ",\"valid\":%" PRIu64 ",\"truncated\":%" PRIu64
           ",\"records\":%" PRIu64 ",\"digest\":\"%016" PRIx64 "\",\"kernel_ns\":%" PRIu64 "}\n",
           mode, s.buffers, s.valid, s.truncated, s.records, s.digest, ns);
    free(corpus);
    free(arena);
    return 0;
}
