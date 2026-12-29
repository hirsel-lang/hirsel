#include <stdbool.h>
#include <inttypes.h>
#include <lzma.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum { MiB = 1 << 20, N = 8 * MiB, WIRE_CAP = 9 * MiB };
static const char *profiles[] = {"text", "structured", "binary", "mixed"};
static const char *rejects[] = {
    "bad-0-header_magic.xz", "bad-1-check-crc32.xz", "bad-1-check-crc64.xz",
    "bad-1-lzma2-7.xz", "bad-1-lzma2-11.xz", "bad-0-empty-truncated.xz",
    "bad-range.xz", "over-limit.xz",
};
typedef struct { uint8_t *p; size_t n; } Buffer;

static void require(bool ok, const char *why) {
    if (!ok) {
        fprintf(stderr, "xz: %s\n", why);
        exit(1);
    }
}

static uint8_t *allocate(size_t n) {
    uint8_t *p = malloc(n);
    require(p != NULL, "allocation");
    return p;
}

static Buffer read_file(const char *path) {
    FILE *f = fopen(path, "rb");
    require(f != NULL, path);
    Buffer b = {allocate(WIRE_CAP), 0};
    b.n = fread(b.p, 1, WIRE_CAP, f);
    require(b.n && feof(f) && !ferror(f) && !fclose(f), path);
    return b;
}

static void save(const char *path, const uint8_t *p, size_t n) {
    FILE *f = fopen(path, "wb");
    require(f && fwrite(p, 1, n, f) == n && !fclose(f), path);
}

static uint64_t state = UINT64_C(0x585a4c5a);
static uint64_t splitmix(void) {
    uint64_t z = (state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return z ^ (z >> 31);
}

static void fill(uint8_t *p, unsigned profile) {
    if (profile < 2) {
        size_t pos = 0;
        while (N - pos > 256) {
            uint32_t i = splitmix(), j = splitmix();
            int n = snprintf((char *)p + pos, N - pos, profile == 0
                ? "pub fn lookup_%08x(key: u64) -> u64 { (key ^ 0x%08xu64) >> %u }\n"
                : "{\"module\":\"src/unit_%08x.hirsel\",\"line\":%u,\"kind\":\"definition\",\"edges\":[%u,%u]}\n",
                i, j, j % 32, i % 4096);
            require(n > 0 && n < 256, "record");
            pos += n;
        }
        memset(p + pos, ' ', N - pos);
        return;
    }
    for (size_t at = 0; at < N; at += 16) {
        uint64_t r = splitmix();
        if (profile == 3 && (at & (MiB / 2))) {
            memcpy(p + at, &r, 8);
            r = splitmix();
            memcpy(p + at + 8, &r, 8);
        } else {
            memcpy(p + at, "\x55\x48\x89\xe5\x48\x8b\x05\0\0\0\0\x48\x01\xd0\x5d\xc3", 16);
            memcpy(p + at + 7, &r, 3);
            if (at % 65536 == 0) memcpy(p + at, "\x7f" "ELF\2\1\1\0", 8);
        }
    }
}

static Buffer encode(uint8_t *p, unsigned level) {
    lzma_options_lzma opt;
    require(!lzma_lzma_preset(&opt, level), "preset");
    opt.dict_size = (level == 1 ? 4 : 8) * MiB;
    lzma_filter filters[] = {{LZMA_FILTER_LZMA2, &opt}, {LZMA_VLI_UNKNOWN, NULL}};
    lzma_stream s = LZMA_STREAM_INIT;
    require(lzma_stream_encoder(&s, filters, LZMA_CHECK_CRC64) == LZMA_OK, "encoder");
    Buffer wire = {allocate(WIRE_CAP), 0};
    s.next_in = p;
    s.avail_in = N;
    s.next_out = wire.p;
    s.avail_out = WIRE_CAP;
    require(lzma_code(&s, LZMA_FINISH) == LZMA_STREAM_END && !s.avail_in, "encode");
    wire.n = s.total_out;
    lzma_end(&s);
    require(wire.n > 36 && wire.p[12] == 2 && wire.p[13] == 0 &&
            wire.p[16] == (level == 1 ? 20 : 22), "dictionary");
    return wire;
}

static void check_mixed(Buffer b) {
    size_t i = 24;
    unsigned stored = 0, coded = 0;
    while (i + 6 < b.n && b.p[i]) {
        unsigned c = b.p[i];
        if (c <= 2) {
            i += 4 + 256 * b.p[i+1] + b.p[i+2];
            ++stored;
        } else {
            require(c >= 128, "invalid LZMA2 chunk");
            i += 6 + (c >= 192) + 256 * b.p[i+3] + b.p[i+4];
            ++coded;
        }
    }
    require(i < b.n && !b.p[i] && stored && coded, "missing mixed chunks");
}

static void generate(void) {
    uint8_t *p = allocate(N);
    for (unsigned i = 0; i < 4; ++i) {
        fill(p, i);
        char name[64];
        snprintf(name, sizeof(name), "%s.raw", profiles[i]);
        save(name, p, N);
        for (unsigned level = 1; level <= 6; level += 5) {
            Buffer b = encode(p, level);
            if (i == 3) check_mixed(b);
            snprintf(name, sizeof(name), "%s-%u.xz", profiles[i], level);
            save(name, b.p, b.n);
            if (i == 0 && level == 6) {
                require(b.p[24] >= 224 && b.p[30] == 0, "range initialization");
                b.p[30] = 1;
                save("bad-range.xz", b.p, b.n);
                b.p[30] = 0;
                b.p[16] = 23; // The next representable dictionary after 8 MiB.
                uint32_t crc = lzma_crc32(b.p + 12, 8, 0);
                memcpy(b.p + 20, &crc, 4);
                save("over-limit.xz", b.p, b.n);
            }
            free(b.p);
        }
    }
    free(p);
}

static lzma_ret decode(Buffer wire, uint8_t *out) {
    // Includes decoder state in addition to the dictionary. The next size is 12 MiB.
    uint64_t limit = 9 * MiB;
    size_t in = 0, n = 0;
    lzma_ret rc = lzma_stream_buffer_decode(&limit, LZMA_CONCATENATED, NULL,
        wire.p, &in, wire.n, out, &n, N);
    if (rc == LZMA_OK) require(in == wire.n && n == N, "decode extent");
    return rc;
}

static uint64_t now(void) {
    struct timespec t;
    require(!clock_gettime(CLOCK_MONOTONIC, &t), "clock");
    return t.tv_sec * UINT64_C(1000000000) + t.tv_nsec;
}

static void toggle(char **fifo, const char *command) {
    if (!fifo) return;
    FILE *ctl = fopen(fifo[0], "w");
    require(ctl && fputs(command, ctl) >= 0 && !fclose(ctl), "perf control");
    FILE *ack = fopen(fifo[1], "r");
    char buf[5];
    require(ack && fread(buf, 1, 5, ack) == 5 && !memcmp(buf, "ack\n", 5), "perf ack");
    fclose(ack);
}

static void run(const char *profile, bool check, char **fifo) {
    char name[64];
    snprintf(name, sizeof(name), "%s.raw", profile);
    Buffer ref = read_file(name);
    require(ref.n == N, "plaintext length");
    Buffer wire[2];
    uint8_t *out[2];
    for (unsigned i = 0; i < 2; ++i) {
        snprintf(name, sizeof(name), "%s-%u.xz", profile, 1 + 5*i);
        wire[i] = read_file(name);
        out[i] = allocate(N);
    }
    toggle(fifo, "enable\n");
    uint64_t start = check ? 0 : now();
    for (unsigned i = 0; i < 2; ++i)
        require(decode(wire[i], out[i]) == LZMA_OK, "valid stream refused");
    uint64_t elapsed = check ? 0 : now() - start;
    toggle(fifo, "disable\n");
    for (unsigned i = 0; i < 2; ++i) {
        require(!memcmp(out[i], ref.p, N), "wrong plaintext");
        if (check) {
            snprintf(name, sizeof(name), "%s-%u.ref", profile, 1 + 5*i);
            save(name, out[i], N);
            printf("%s-%u.xz %u\n", profile, 1 + 5*i, N);
        }
        free(out[i]);
        free(wire[i].p);
    }
    free(ref.p);
    if (!check)
        printf("{\"kernel_ns\":%" PRIu64 ",\"bytes\":%u,\"verified\":true}\n", elapsed, 2*N);
}

static void check_all(void) {
    for (unsigned i = 0; i < 4; ++i) run(profiles[i], true, NULL);
    uint8_t *out = allocate(N);
    for (size_t i = 0; i < sizeof(rejects)/sizeof(*rejects); ++i) {
        Buffer b = read_file(rejects[i]);
        lzma_ret rc = decode(b, out);
        if (!strcmp(rejects[i], "over-limit.xz"))
            require(rc == LZMA_MEMLIMIT_ERROR, rejects[i]);
        else
            require(rc == LZMA_DATA_ERROR || rc == LZMA_FORMAT_ERROR || rc == LZMA_BUF_ERROR,
                    rejects[i]);
        printf("%s rejected\n", rejects[i]);
        free(b.p);
    }
    free(out);
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "generate")) {
        generate();
    } else if (argc == 2 && !strcmp(argv[1], "check")) {
        check_all();
    } else {
        require((argc == 4 || argc == 7) && !strcmp(argv[1], "run"), "run ROW DIR");
        char **fifo = NULL;
        if (argc == 7) {
            require(!strcmp(argv[4], "--perf-fifo"), "expected --perf-fifo");
            if (!access(argv[5], F_OK) && !access(argv[6], F_OK)) fifo = argv + 5;
        }
        require(!chdir(argv[3]), "corpus directory");
        unsigned i = 0;
        while (i < 4 && strcmp(profiles[i], argv[2])) ++i;
        require(i < 4, "unknown profile");
        run(profiles[i], false, fifo);
    }
    return fflush(stdout) || ferror(stdout);
}
