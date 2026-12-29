#include <immintrin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef uint64_t row __attribute__((vector_size(32)));
__attribute__((noinline)) static void pass(row *out, const row *xs) {
    row a = out[0], b = out[1];
    for (int i = 0; i < 128; i++) {
        a += xs[i];
        b = (row)_mm256_shuffle_pd((__m256d)a, (__m256d)b, 12) + (b << 5);
    }
    out[0] = a;
    out[1] = b;
}
int main(int argc, char **argv) {
    static uint64_t xs[512] __attribute__((aligned(32))), ys[512] __attribute__((aligned(32)));
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    ys[0] = 1;
    for (int i = 1; i < 512; i++) ys[i] = ys[i - 1] * 2654435761u;
    memcpy(xs, ys, sizeof xs);
    for (uint64_t k = 0; k < n; k++) pass((row *)ys, (row *)xs);
    for (int i = 0; i < 512; i++) sum = sum * 31 + ys[i];
    printf("%lu\n", (unsigned long)sum);
}
