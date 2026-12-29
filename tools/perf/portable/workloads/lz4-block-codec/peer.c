#define _POSIX_C_SOURCE 200809L
#define LZ4_HC_STATIC_LINKING_ONLY
#include "lz4.h"
#include "lz4hc.h"
#include <fcntl.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum { BLOCK = 65536, COUNT = 128, ROUNDS = 16, BOUND = LZ4_COMPRESSBOUND(BLOCK) };
enum job { FAST, HC, STREAM, DECODE, CONTINUE };

static void require(int ok, const char *why) {
    if (!ok) {
        fprintf(stderr, "lz4: %s\n", why);
        exit(1);
    }
}

static void put(FILE *f, const void *buf, size_t n) {
    require(fwrite(buf, 1, n, f) == n, "write");
}

static void word(FILE *f, uint32_t v) {
    put(f, &v, 4);
}

static uint64_t now(void) {
    struct timespec t;
    require(!clock_gettime(CLOCK_MONOTONIC, &t), "clock");
    return t.tv_sec * UINT64_C(1000000000) + t.tv_nsec;
}

static void toggle(char **fifo, const char *command) {
    if (!fifo) return;
    int fd = open(fifo[0], O_WRONLY);
    require(fd >= 0 && write(fd, command, strlen(command)) == (ssize_t)strlen(command)
            && !close(fd), "perf control");
    fd = open(fifo[1], O_RDONLY);
    char ack[5];
    require(fd >= 0 && read(fd, ack, 5) == 5 && !memcmp(ack, "ack\n", 5)
            && !close(fd), "perf acknowledgement");
}

/* Parse only accepted blocks to separate the zero-distance exception. */
static int zero_offset(const unsigned char *p, int n) {
    for (int i = 0; i < n;) {
        int token = p[i++], len = token >> 4;
        if (len == 15) {
            do {
                require(i < n, "literal length");
                len += p[i++];
            } while (p[i - 1] == 255);
        }
        i += len;
        if (i == n) return 0;
        require(i + 2 <= n, "offset");
        if (!(p[i] | p[i+1])) return 1;
        i += 2;
        if ((token & 15) == 15) {
            do {
                require(i < n, "match length");
                ++i;
            } while (p[i-1] == 255);
        }
    }
    return 0;
}

static unsigned cases, refused, zero;
static void verdict(FILE *f, const char *p, int n, int cap) {
    char data[4096] = {0};
    require(cap >= 0 && cap <= (int)sizeof data, "damage capacity");
    int got = LZ4_decompress_safe(p, data, n, cap);
    int except = got >= 0 && zero_offset((const unsigned char *)p, n);
    ++cases;
    refused += got < 0;
    zero += except;
    word(f, n);
    word(f, cap);
    word(f, except ? UINT32_MAX-1 : got < 0 ? UINT32_MAX : (uint32_t)got);
    put(f, p, n);
    if (!except && got >= 0) put(f, data, got);
}

/* One match between literals, at every distance from the end of the block that
   the format's rules for the last bytes tell apart. */
static void endings(FILE *f) {
    const int firsts[] = {1, 8, 14, 15, 20};
    for (int k = 0; k < 5; ++k)
        for (int match = 4; match <= 20; ++match)
            for (int last = 0; last <= 16; ++last)
                for (int spare = 0; spare <= 2; ++spare) {
                    char p[64];
                    int n = 0, first = firsts[k], extra = match >= 19;
                    p[n++] = (char)((first < 15 ? first : 15) << 4 | (extra ? 15 : match - 4));
                    if (first >= 15) p[n++] = (char)(first - 15);
                    for (int i = 0; i < first; ++i) p[n++] = (char)('a' + i);
                    p[n++] = 1;
                    p[n++] = 0;
                    if (extra) p[n++] = (char)(match - 19);
                    p[n++] = (char)((last < 15 ? last : 15) << 4);
                    if (last >= 15) p[n++] = (char)(last - 15);
                    for (int i = 0; i < last; ++i) p[n++] = (char)('0' + i);
                    verdict(f, p, n, first + match + last + spare);
                }
}

static void damage(const char *path) {
    FILE *f = fopen(path, "wb");
    require(f != NULL, "damage open");
    verdict(f, "\xf0\xff", 2, 64);
    verdict(f, "\x1fX\x01\x00\xff", 5, 64);
    verdict(f, "\x10X\x02\x00\x50" "12345", 10, 64);
    verdict(f, "\x10X\x00\x00\x50" "12345", 10, 64);
    require(zero == 1 && refused == 3, "zero-distance policy changed");
    endings(f);
    for (int k = 0; k < 4; ++k) {
        const char *names[] = {"logs.raw", "source.raw", "columns.raw", "noise.raw"};
        FILE *in = fopen(names[k], "rb");
        char raw[1024], packed[LZ4_COMPRESSBOUND(1024)];
        require(in && fread(raw, 1, sizeof raw, in) == sizeof raw && !fclose(in), "seed");
        int n = LZ4_compress_default(raw, packed, sizeof raw, sizeof packed);
        require(n > 0, "seed compression");
        for (int i = 0; i < n; ++i) {
            verdict(f, packed, i, sizeof raw);
            for (int bit = 1; bit < 256; bit *= 2) {
                packed[i] ^= bit;
                verdict(f, packed, n, sizeof raw);
                packed[i] ^= bit;
            }
        }
        for (int cap = 0; cap <= (int)sizeof raw; ++cap) verdict(f, packed, n, cap);
    }
    require(!fclose(f), "damage close");
    printf("cases=%u refused=%u accepted-zero=%u\n", cases, refused, zero);
}

int main(int argc, char **argv) {
    require(LZ4_versionNumber() == 11000, "need liblz4 1.10.0");
    if (argc == 3 && !strcmp(argv[1], "damage")) {
        damage(argv[2]);
        return 0;
    }
    require(argc == 5 || argc == 7 || argc == 8,
            "operation input blocks rounds [--dump file | --perf-fifo ctl ack]");
    const char *names[] = {"fast", "hc", "stream", "decode", "continue"};
    int op = 0;
    while (op < 5 && strcmp(argv[1], names[op])) ++op;
    int count = atoi(argv[3]), rounds = atoi(argv[4]);
    require(op < 5 && count > 0 && count <= COUNT && rounds > 0 && rounds <= ROUNDS, "arguments");
    char **fifo = NULL;
    if (argc == 8 && !strcmp(argv[5], "--perf-fifo") && !access(argv[6], F_OK)) fifo = argv + 6;
    int decode = op >= DECODE, stride = decode ? BLOCK : BOUND;
    size_t room = COUNT * (BOUND + 4);
    char *raw = malloc(room), *dst[COUNT];
    require(raw != NULL, "alloc");
    /* Dependent blocks are decoded behind each other, all others apart. */
    for (int i = 0; i < count; ++i) {
        if (op == CONTINUE && i) {
            dst[i] = dst[0] + (size_t)i * BLOCK;
            continue;
        }
        size_t n = op == CONTINUE ? (size_t)count * BLOCK : (size_t)stride;
        dst[i] = malloc(n);
        require(dst[i] != NULL, "alloc");
        memset(dst[i], 0, n);
    }
    FILE *f = fopen(argv[2], "rb");
    require(f != NULL, "input");
    size_t bytes = fread(raw, 1, room, f), at = 0;
    require(!ferror(f) && fgetc(f) == EOF && !fclose(f), "input size");
    const char *src[COUNT];
    uint32_t sizes[COUNT], written[COUNT] = {0};
    for (int i = 0; i < count; ++i) {
        sizes[i] = BLOCK;
        if (decode) {
            require(at + 4 <= bytes, "length");
            memcpy(sizes + i, raw + at, 4);
            at += 4;
        }
        require(sizes[i] <= BOUND && at + sizes[i] <= bytes, "input block");
        src[i] = raw + at;
        at += sizes[i];
    }
    static LZ4_stream_t enc[ROUNDS];
    static LZ4_streamDecode_t dec[ROUNDS];
    static LZ4_streamHC_t hc;
    for (int k = 0; k < rounds; ++k) {
        require(LZ4_initStream(enc + k, sizeof *enc) && LZ4_setStreamDecode(dec + k, NULL, 0), "state");
    }
    require(LZ4_initStreamHC(&hc, sizeof hc) != NULL, "state");
    toggle(fifo, "enable\n");
    uint64_t start = now();
    for (int k = 0; k < rounds; ++k) {
        for (int i = 0; i < count; ++i) {
            char *out = dst[i];
            int n;
            switch (op) {
                case FAST: n = LZ4_compress_default(src[i], out, BLOCK, BOUND); break;
                case HC: n = LZ4_compress_HC_extStateHC_fastReset(&hc, src[i], out, BLOCK, BOUND, 12); break;
                case STREAM: n = LZ4_compress_fast_continue(enc + k, src[i], out, BLOCK, BOUND, 1); break;
                case DECODE: n = LZ4_decompress_safe(src[i], out, sizes[i], BLOCK); break;
                default: n = LZ4_decompress_safe_continue(dec + k, src[i], out, sizes[i], BLOCK);
            }
            require(n > 0 && (!decode || n == BLOCK), "codec");
            written[i] = n;
        }
    }
    uint64_t ns = now() - start;
    toggle(fifo, "disable\n");
    require(argc != 7 || !strcmp(argv[5], "--dump"), "arguments");
    FILE *dump = argc == 7 ? fopen(argv[6], "wb") : NULL;
    require(argc != 7 || dump, "dump");
    uint64_t digest = 1, total = 0;
    for (int i = 0; i < count; ++i) {
        const char *out = dst[i];
        uint32_t n = written[i];
        if (dump) {
            if (op == HC) {
                /* The reset between blocks must not change what the plain call returns. */
                char check[BOUND];
                int size = LZ4_compress_HC(src[i], check, BLOCK, BOUND, 12);
                require(size == (int)n && !memcmp(check, out, n), "HC fast reset differs");
            }
            if (!decode) word(dump, n);
            put(dump, out, n);
        }
        total += n;
        digest = digest * 31 + n;
        for (uint32_t j = 0; j < n; ++j) digest = digest * 31 + (uint8_t)out[j];
    }
    if (dump) require(!fclose(dump), "dump close");
    printf("{\"rounds\":%d,\"bytes\":%" PRIu64 ",\"written\":%" PRIu64 ",\"digest\":\"%" PRIu64
           "\",\"kernel_ns\":%" PRIu64 "}\n",
           rounds, (uint64_t)rounds * count * BLOCK, total, digest, ns);
    for (int i = 0; i < (op == CONTINUE ? 1 : count); ++i) free(dst[i]);
    free(raw);
    return 0;
}
