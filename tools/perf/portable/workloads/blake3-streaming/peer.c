// The twin of hirsel/main.hirsel over the C implementation of BLAKE3.
//   oracle | time BYTES STEP ITERS [CTL ACK] | xof BYTES OUTPUT ITERS [CTL ACK]
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include "blake3.h"

static void require(int ok, const char *what) {
    if (ok) return;
    fprintf(stderr, "%s\n", what);
    exit(1);
}

static void count(const char *ctl, const char *ack, const char *command) {
    char got[5];
    int out = open(ctl, O_WRONLY), in = open(ack, O_RDONLY);
    ssize_t n = strlen(command);
    require(out >= 0 && in >= 0 && write(out, command, n) == n, "perf.ctl");
    for (size_t at = 0; at < 5; at += n) require((n = read(in, got + at, 5 - at)) > 0, "perf.ack");
    require(!memcmp(got, "ack\n", 5), "perf.ack");
    close(out);
    close(in);
}

static uint8_t *corpus(size_t size) {
    uint64_t *out = malloc(size + 8), state = 0x243f6a88;
    require(out != 0, "memory");
    for (size_t i = 0; i * 8 < size; i++) {
        uint64_t z = state += 0x9e3779b97f4a7c15;
        z = (z ^ z >> 30) * 0xbf58476d1ce4e5b9;
        z = (z ^ z >> 27) * 0x94d049bb133111eb;
        out[i] = z ^ z >> 31;
    }
    return (uint8_t *)out;
}

static void feed(blake3_hasher *h, const uint8_t *in, size_t n, size_t step, int alternate) {
    if (!step) {
        blake3_hasher_update(h, in, n);
        return;
    }
    for (size_t at = 0; at < n;) {
        size_t k = n - at < step ? n - at : step;
        blake3_hasher_update(h, in + at, k);
        at += k;
        if (alternate) step = 4097 - step;
    }
}

static void show(const uint8_t *b, size_t n) {
    for (size_t i = 0; i < n; i++) printf("%02x", b[i]);
    putchar('\n');
}

static void oracle(void) {
    static const size_t sizes[] = {0, 1, 63, 64, 65, 1024, 4096, 65536, 1048576, 16777216};
    static const size_t steps[] = {0, 1, 7, 63, 64, 65, 4096, 65535, 1};
    static const uint64_t seeks[] = {0, 1, 31, 32, 63, 1024};
    uint8_t out[131];
    blake3_hasher h;
    for (int s = 0; s < 10; s++) {
        uint8_t *in = corpus(sizes[s]);
        for (int p = 0; p < 9; p++) {
            blake3_hasher_init(&h);
            feed(&h, in, sizes[s], steps[p], p == 8);
            blake3_hasher_finalize(&h, out, 32);
            show(out, 32);
            for (int k = 0; k < 6; k++) {
                blake3_hasher_finalize_seek(&h, seeks[k], out, 131);
                show(out, 131);
            }
            blake3_hasher_update(&h, "tail", 4);
            blake3_hasher_finalize(&h, out, 32);
            show(out, 32);
        }
        blake3_hasher_init(&h);
        blake3_hasher_update(&h, in, sizes[s]);
        blake3_hasher_finalize(&h, out, 32);
        show(out, 32);
        free(in);
    }
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "oracle")) {
        oracle();
        return 0;
    }
    require(argc == 5 || argc == 7, "oracle | time|xof BYTES STEP|OUTPUT ITERS [CTL ACK]");
    int xof = !strcmp(argv[1], "xof"), counted = argc == 7 && !access(argv[5], F_OK);
    size_t size = strtoull(argv[2], 0, 10), width = strtoull(argv[3], 0, 10);
    uint64_t iters = strtoull(argv[4], 0, 10), sum = 0;
    uint8_t *in = corpus(size), *last = calloc(xof ? width : 32, 1), digest[32];
    require(last != 0, "memory");
    blake3_hasher h;
    struct timespec a, b;
    if (xof) {
        blake3_hasher_init(&h);
        blake3_hasher_update(&h, in, size);
    }
    if (counted) count(argv[5], argv[6], "enable\n");
    clock_gettime(CLOCK_MONOTONIC, &a);
    if (xof) {
        for (uint64_t i = 0; i < iters; i++) {
            blake3_hasher_finalize_seek(&h, i % 64, last, width);
            sum += last[i % width];
        }
    } else {
        for (uint64_t i = 0; i < iters; i++) {
            blake3_hasher_init(&h);
            feed(&h, in, size, width, 0);
            blake3_hasher_finalize_seek(&h, 0, last, 32);
            sum += last[i % 32];
        }
    }
    clock_gettime(CLOCK_MONOTONIC, &b);
    if (counted) count(argv[5], argv[6], "disable\n");
    blake3_hasher_init(&h);
    blake3_hasher_update(&h, last, xof ? width : 32);
    blake3_hasher_finalize(&h, digest, 32);
    printf("{\"bytes\":%lu,\"sum\":%lu,\"digest\":\"", iters * (xof ? width : size), sum);
    for (int i = 0; i < 32; i++) printf("%02x", digest[i]);
    printf("\",\"kernel_ns\":%lu}\n", (b.tv_sec - a.tv_sec) * 1000000000 + b.tv_nsec - a.tv_nsec);
}
